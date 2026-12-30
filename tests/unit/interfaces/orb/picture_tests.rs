use std::{net::SocketAddr, time::Duration};

use orb_protocol::{SearchPanel, SearchResult};
use tokio::{
    sync::{mpsc, watch},
    time::timeout,
};

use crate::clients::pictures::{Picture, PictureAddress, PictureError, PictureKind};
use crate::features::{
    panel::{PANEL_TIMEOUT, Showing, channel},
    search_pictures::{PictureSource, SearchPictures},
};
use crate::interfaces::orb::{
    OrbHandle,
    tests::{serving, serving_pictures},
};

const WAIT: Duration = Duration::from_secs(5);
const JPEG: &[u8] = b"\xFF\xD8\xFF a drawn picture";

/// One picture for every address, a moment later.
struct Drawn;

impl PictureSource for Drawn {
    async fn load(&self, _address: &PictureAddress) -> Result<Picture, PictureError> {
        tokio::time::sleep(Duration::from_millis(50)).await;
        Ok(Picture {
            kind: PictureKind::Jpeg,
            bytes: JPEG.into(),
        })
    }
}

async fn get(address: SocketAddr, path: &str) -> reqwest::Response {
    timeout(WAIT, reqwest::get(format!("http://{address}{path}")))
        .await
        .expect("an answer in time")
        .expect("an answer")
}

#[tokio::test]
async fn while_a_search_shows_its_pictures_are_there_and_afterwards_they_are_not() {
    let (panels, inbox) = channel();
    let (to_orb, _sent) = mpsc::channel(16);
    let (_from_orb, orb_events) = mpsc::channel(1);
    let orb = OrbHandle {
        to_orb,
        from_orb: orb_events,
        screens: watch::channel(1).1,
    };
    let (pictures, feed) = SearchPictures::new(Drawn, &panels);
    let running = [
        tokio::spawn(async move { match inbox.run(Some(orb), PANEL_TIMEOUT).await {} }),
        tokio::spawn(pictures.run()),
    ];
    let result = |picture| SearchResult {
        title: "A result".to_owned(),
        site: "example.com".to_owned(),
        text: String::new(),
        picture,
    };
    let search = SearchPanel::new(1_767_100_000_000, vec![result(false), result(true)]);
    let address = PictureAddress::parse("https://encrypted-tbn0.gstatic.com/images");
    let showing = panels
        .show_search(search.expect("within the limits"), [None, address].into())
        .await;
    assert_eq!(showing.expect("the panel state runs"), Showing::OnScreen);

    serving_pictures(feed, async |served| {
        let palace = "/picture/1767100000000/1";
        let response = get(served.address, palace).await;
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "image/jpeg");
        assert_eq!(response.headers()["cache-control"], "no-store");
        assert_eq!(response.bytes().await.expect("a body"), JPEG);

        let none = get(served.address, "/picture/1767100000000/0").await;
        assert_eq!(none.status(), 404);

        panels.close().await.expect("the panel state runs");
        timeout(WAIT, async {
            while panels.shown().is_some() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("it closes");
        assert_eq!(get(served.address, palace).await.status(), 404);
    })
    .await;
    running.iter().for_each(|task| task.abort());
}

#[tokio::test]
async fn what_names_no_picture_gets_none() {
    serving(async |served| {
        for (path, status) in [
            ("/picture/1/0", 404),
            ("/picture/1", 404),
            ("/picture/x/0", 400),
            ("/picture/1/-1", 400),
            ("/picture/1/https%3A%2F%2Fexample.com", 400),
        ] {
            assert_eq!(get(served.address, path).await.status(), status, "{path}");
        }
    })
    .await;
}
