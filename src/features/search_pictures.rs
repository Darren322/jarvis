//! The pictures of the search Panel (web-search 04).
//!
//! [`SearchPictures::run`] follows the shown Panel, as the camera does: while a
//! search shows, it loads that search's pictures, all at once, and keeps them in
//! memory; when the Panel goes or another search replaces it, it stops loading
//! and drops them. A [`PictureFeed`] hands them to the orb's `/picture` route,
//! only while that search shows.
//!
//! Nothing waits for a picture but the picture's own request: the Panel shows
//! and Jarvis answers without them. One that does not come is a card without a
//! picture. No picture and no address is stored or logged.

use std::sync::Arc;

use futures_util::future::join_all;
use tokio::sync::watch;

use crate::clients::pictures::{Picture, PictureAddress, PictureClient, PictureError};
use crate::error_chain::error_chain;
use crate::features::panel::{PanelHandle, ShownPanel};

/// Where the pictures come from: Google, or what a test hands out.
pub(crate) trait PictureSource: Send + Sync + 'static {
    /// Must give up by itself after a time.
    fn load(
        &self,
        address: &PictureAddress,
    ) -> impl Future<Output = Result<Picture, PictureError>> + Send;
}

impl PictureSource for PictureClient {
    async fn load(&self, address: &PictureAddress) -> Result<Picture, PictureError> {
        PictureClient::load(self, address).await
    }
}

/// Where one result's picture is.
enum Slot {
    Coming,
    Here(Picture),
    /// It has none, or it did not come.
    Missing,
}

/// The pictures of the search that shows, in the order of its results.
struct Held {
    search: u64,
    slots: Vec<Slot>,
}

impl Held {
    fn new(search: u64, addresses: &[Option<PictureAddress>]) -> Self {
        let slots = addresses
            .iter()
            .map(|address| match address {
                Some(_) => Slot::Coming,
                None => Slot::Missing,
            })
            .collect();
        Self { search, slots }
    }
}

/// Loads the pictures while a search shows.
pub(crate) struct SearchPictures<S> {
    source: S,
    shown: watch::Receiver<Option<ShownPanel>>,
    /// `None` while no search shows.
    held: watch::Sender<Option<Held>>,
}

impl<S: PictureSource> SearchPictures<S> {
    /// The feed reads what this loads.
    pub(crate) fn new(source: S, panels: &PanelHandle) -> (Self, PictureFeed) {
        let (held, held_receiver) = watch::channel(None);
        let shown = panels.watch_shown();
        let feed = PictureFeed {
            held: held_receiver,
            shown: shown.clone(),
        };
        let pictures = Self {
            source,
            shown,
            held,
        };
        (pictures, feed)
    }

    /// Runs until the panel state is gone.
    ///
    /// Safe to drop at any `.await`: what is loading belongs to this future.
    pub(crate) async fn run(self) {
        let mut shown = self.shown.clone();
        loop {
            let search = shown.borrow_and_update().as_ref().and_then(search_of);
            let Some((search, addresses)) = search else {
                if shown.changed().await.is_err() {
                    return;
                }
                continue;
            };
            self.held.send_replace(Some(Held::new(search, &addresses)));
            let is_panel_state_gone = tokio::select! {
                biased;
                left = shown.wait_for(|panel| !shows(panel, search)) => left.is_err(),
                // Loaded, they stay until the Panel goes.
                never = async {
                    self.load(&addresses).await;
                    std::future::pending::<std::convert::Infallible>().await
                } => match never {},
            };
            self.held.send_replace(None);
            if is_panel_state_gone {
                return;
            }
        }
    }

    /// Loads every picture at once, and hands each out as soon as it is there.
    async fn load(&self, addresses: &[Option<PictureAddress>]) {
        let loads = addresses.iter().enumerate().filter_map(|(index, address)| {
            let address = address.as_ref()?;
            Some(async move {
                let loaded = self.source.load(address).await;
                let (slot, error) = match loaded {
                    Ok(picture) => (Slot::Here(picture), None),
                    Err(error) => (Slot::Missing, Some(error)),
                };
                self.held.send_modify(|held| {
                    if let Some(place) = held.as_mut().and_then(|held| held.slots.get_mut(index)) {
                        *place = slot;
                    }
                });
                error
            })
        });
        let errors = join_all(loads).await;
        // Some always fail; all of them is a fault to look into.
        if let Some(Some(error)) = errors.first()
            && errors.iter().all(Option::is_some)
        {
            eprintln!(
                "Warning: no picture of the search results could be loaded: {}",
                error_chain(error)
            );
        }
    }
}

/// The search `panel` shows, if it shows one: its id and where its pictures are.
fn search_of(panel: &ShownPanel) -> Option<(u64, Arc<[Option<PictureAddress>]>)> {
    let ShownPanel::Search { id, pictures } = panel else {
        return None;
    };
    Some((*id, Arc::clone(pictures)))
}

fn shows(panel: &Option<ShownPanel>, search: u64) -> bool {
    matches!(panel, Some(ShownPanel::Search { id, .. }) if *id == search)
}

/// What the `/picture` route reads. Cheap to clone.
#[derive(Clone)]
pub(crate) struct PictureFeed {
    held: watch::Receiver<Option<Held>>,
    shown: watch::Receiver<Option<ShownPanel>>,
}

impl PictureFeed {
    /// The picture of the result at `index`, from 0, of `search`. It waits while
    /// that picture is loading, which has a time limit. `None` when there is
    /// none, and as soon as `search` does not show.
    ///
    /// Safe to drop at any `.await`.
    pub(crate) async fn picture(&self, search: u64, index: usize) -> Option<Picture> {
        let mut shown = self.shown.clone();
        let mut held = self.held.clone();
        // The Panel may show before its pictures are begun, so an older search's
        // or none at all is waited out.
        let is_settled = |held: &Option<Held>| {
            held.as_ref().is_some_and(|held| {
                held.search == search && !matches!(held.slots.get(index), Some(Slot::Coming))
            })
        };
        tokio::select! {
            biased;
            _ = shown.wait_for(|panel| !shows(panel, search)) => None,
            settled = held.wait_for(is_settled) => match settled.ok()?.as_ref()?.slots.get(index)? {
                Slot::Here(picture) => Some(picture.clone()),
                Slot::Coming | Slot::Missing => None,
            },
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/features/search_pictures_tests.rs"]
mod tests;
