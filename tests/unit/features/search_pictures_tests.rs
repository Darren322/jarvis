use std::{collections::HashMap, sync::Mutex, time::Duration};

use orb_protocol::{FromOrb, PanelName, SearchPanel, SearchResult, ToOrb};
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
    time::timeout,
};

use super::*;
use crate::clients::pictures::PictureKind;
use crate::features::panel::{PANEL_TIMEOUT, Showing, channel};
use crate::interfaces::orb::OrbHandle;

const SECOND: Duration = Duration::from_secs(1);
/// Long enough for a reply over loopback, on a busy machine.
const WAIT: Duration = Duration::from_secs(5);

/// Hands out pictures by the end of their address. One it does not have is an
/// error, and each that is asked for is counted.
#[derive(Clone, Default)]
struct Drawn {
    /// How long each takes.
    delays: Arc<Mutex<HashMap<&'static str, Duration>>>,
    asked: Arc<Mutex<usize>>,
}

impl PictureSource for Drawn {
    async fn load(&self, wanted: &PictureAddress) -> Result<Picture, PictureError> {
        *self.asked.lock().expect("not poisoned") += 1;
        let found = self
            .delays
            .lock()
            .expect("not poisoned")
            .iter()
            .find(|(name, _)| address(name).as_ref() == Some(wanted))
            .map(|(name, delay)| (*name, *delay));
        let (name, delay) = found.ok_or(PictureError::NotAPicture)?;
        tokio::time::sleep(delay).await;
        Ok(Picture {
            kind: PictureKind::Jpeg,
            bytes: jpeg(name).into(),
        })
    }
}

/// The real panel state with one screen, and pictures of its own.
struct Rig {
    panels: PanelHandle,
    feed: PictureFeed,
    from_orb: mpsc::Sender<FromOrb>,
    to_orb: mpsc::Receiver<ToOrb>,
    drawn: Drawn,
    tasks: [JoinHandle<()>; 2],
}

impl Rig {
    async fn start() -> Self {
        let drawn = Drawn::default();
        let (panels, inbox) = channel();
        let (to_orb, shown_to_orb) = mpsc::channel(16);
        let (from_orb, orb_events) = mpsc::channel(16);
        let orb = OrbHandle {
            to_orb,
            from_orb: orb_events,
            screens: watch::channel(1).1,
        };
        let inbox = tokio::spawn(async move { match inbox.run(Some(orb), PANEL_TIMEOUT).await {} });
        let (pictures, feed) = SearchPictures::new(drawn.clone(), &panels);
        Self {
            panels,
            feed,
            from_orb,
            to_orb: shown_to_orb,
            drawn,
            tasks: [inbox, tokio::spawn(pictures.run())],
        }
    }

    /// From now on there is a picture `name`, which takes `delay`.
    fn has(&self, name: &'static str, delay: Duration) {
        let mut delays = self.drawn.delays.lock().expect("not poisoned");
        delays.insert(name, delay);
    }

    /// Shows the search `id`, a result for each of `names`, and returns once the
    /// screen was told.
    async fn show(&mut self, id: u64, names: &[Option<&str>]) {
        let pictures: Arc<[_]> = names.iter().map(|name| name.and_then(address)).collect();
        let results = names
            .iter()
            .map(|name| SearchResult {
                title: "A result".to_owned(),
                site: "example.com".to_owned(),
                text: String::new(),
                picture: name.is_some(),
            })
            .collect();
        let search = SearchPanel::new(id, results).expect("within the limits");
        let showing = self.panels.show_search(search, pictures).await;
        assert_eq!(showing.expect("the panel state runs"), Showing::OnScreen);
        assert!(matches!(
            self.to_orb.recv().await,
            Some(ToOrb::ShowSearch(_))
        ));
    }

    fn asked_for(&self) -> usize {
        *self.drawn.asked.lock().expect("not poisoned")
    }

    /// Waits until nothing is held.
    async fn is_emptied(&self) {
        let mut held = self.feed.held.clone();
        let emptied = timeout(WAIT, held.wait_for(Option::is_none)).await;
        assert!(matches!(emptied, Ok(Ok(_))), "pictures are still held");
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

fn jpeg(name: &str) -> Vec<u8> {
    [b"\xFF\xD8\xFF", name.as_bytes()].concat()
}

fn address(name: &str) -> Option<PictureAddress> {
    PictureAddress::parse(&format!("https://encrypted-tbn0.gstatic.com/{name}"))
}

async fn picture(feed: &PictureFeed, search: u64, index: usize) -> Option<Vec<u8>> {
    let picture = timeout(WAIT, feed.picture(search, index))
        .await
        .expect("an answer in time")?;
    assert_eq!(picture.kind, PictureKind::Jpeg);
    Some(picture.bytes.to_vec())
}

#[tokio::test]
async fn each_result_has_its_own_picture_and_the_others_have_none() {
    let mut rig = Rig::start().await;
    rig.has("palace", Duration::ZERO);
    rig.has("market", Duration::from_millis(50));
    rig.show(7, &[Some("palace"), None, Some("gone"), Some("market")])
        .await;

    // Asked for at once, as the page does, some before they are there.
    for (index, expected) in [
        (3, Some(jpeg("market"))),
        (0, Some(jpeg("palace"))),
        (1, None),
        (2, None),
        // The last result, and one that is not there.
        (4, None),
        (usize::MAX, None),
    ] {
        assert_eq!(picture(&rig.feed, 7, index).await, expected, "{index}");
    }
    assert_eq!(picture(&rig.feed, 6, 0).await, None, "another search");
    assert_eq!(rig.asked_for(), 3, "each once");
}

#[tokio::test]
async fn a_picture_that_does_not_come_keeps_nothing_else_waiting() {
    let mut rig = Rig::start().await;
    rig.has("slow", Duration::from_secs(3600));
    rig.has("fast", Duration::ZERO);

    // `show` returns once the screen was told, with the slow one on its way.
    timeout(SECOND, rig.show(1, &[Some("slow"), Some("fast")]))
        .await
        .expect("the Panel waits for no picture");

    assert_eq!(picture(&rig.feed, 1, 1).await, Some(jpeg("fast")));
    let slow = timeout(Duration::from_millis(50), rig.feed.picture(1, 0));
    assert!(slow.await.is_err(), "it is still loading");
}

#[tokio::test]
async fn the_pictures_go_with_their_panel_however_it_goes() {
    for how in ["closed", "touched away", "another panel"] {
        let mut rig = Rig::start().await;
        rig.has("palace", Duration::ZERO);
        rig.has("slow", Duration::from_secs(3600));
        rig.show(1, &[Some("palace"), Some("slow")]).await;
        assert!(picture(&rig.feed, 1, 0).await.is_some());
        let feed = rig.feed.clone();
        let waiting = tokio::spawn(async move { feed.picture(1, 1).await });

        match how {
            "closed" => rig.panels.close().await.expect("the panel state runs"),
            "touched away" => rig
                .from_orb
                .send(FromOrb::PanelClosed {})
                .await
                .expect("the panel state runs"),
            _ => {
                let showing = rig.panels.show(PanelName::Stats).await;
                assert_eq!(showing.expect("the panel state runs"), Showing::OnScreen);
            }
        }

        rig.is_emptied().await;
        assert_eq!(picture(&rig.feed, 1, 0).await, None, "{how}");
        let released = timeout(WAIT, waiting).await.expect("not left waiting");
        assert_eq!(released.expect("it ran"), None, "{how}");
    }
}

#[tokio::test]
async fn another_search_replaces_the_pictures_of_the_one_before() {
    let mut rig = Rig::start().await;
    rig.has("palace", Duration::ZERO);
    rig.has("ramen", Duration::ZERO);
    rig.show(1, &[Some("palace"), None]).await;
    assert!(picture(&rig.feed, 1, 0).await.is_some());

    rig.show(2, &[Some("ramen")]).await;

    assert_eq!(picture(&rig.feed, 2, 0).await, Some(jpeg("ramen")));
    assert_eq!(picture(&rig.feed, 1, 0).await, None);
    let held = rig.feed.held.borrow();
    let held = held.as_ref().expect("the second search shows");
    assert_eq!((held.search, held.slots.len()), (2, 1));
}

#[tokio::test]
async fn without_a_screen_nothing_is_loaded() {
    let (panels, inbox) = channel();
    let inbox = tokio::spawn(async move { match inbox.run(None, PANEL_TIMEOUT).await {} });
    let drawn = Drawn::default();
    let (pictures, feed) = SearchPictures::new(drawn.clone(), &panels);
    let result = SearchResult {
        title: "A result".to_owned(),
        site: "example.com".to_owned(),
        text: String::new(),
        picture: true,
    };
    let search = SearchPanel::new(1, vec![result]).expect("within the limits");

    let shown = async {
        let showing = panels
            .show_search(search, Arc::new([address("palace")]))
            .await;
        assert_eq!(showing.expect("the panel state runs"), Showing::NoScreen);
        assert_eq!(picture(&feed, 1, 0).await, None);
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    tokio::select! {
        biased;
        () = pictures.run() => panic!("the panel state is still there"),
        () = shown => {}
    }

    assert_eq!(*drawn.asked.lock().expect("not poisoned"), 0);
    inbox.abort();
}

#[tokio::test]
async fn it_ends_with_the_panel_state() {
    let (panels, inbox) = channel();
    let (pictures, _feed) = SearchPictures::new(Drawn::default(), &panels);
    drop(inbox);
    timeout(WAIT, pictures.run()).await.expect("it ends");
}

#[tokio::test]
async fn it_ends_with_the_panel_state_also_while_a_search_shows() {
    let mut rig = Rig::start().await;
    rig.has("slow", Duration::from_secs(3600));
    rig.show(1, &[Some("slow")]).await;
    let feed = rig.feed.clone();
    let waiting = tokio::spawn(async move { feed.picture(1, 0).await });

    rig.tasks[0].abort();

    timeout(WAIT, async {
        while !rig.tasks[1].is_finished() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .expect("it ends");
    let released = timeout(WAIT, waiting).await.expect("not left waiting");
    assert_eq!(released.expect("it ran"), None);
}
