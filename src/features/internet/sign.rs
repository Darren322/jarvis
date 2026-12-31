//! The sign on the screen while the internet is gone (offline 02).
//!
//! It follows only what the monitor proves: whether it was said, the time between
//! two outages and the quiet hours are about what is said, not about the sign.

use std::{convert::Infallible, future};

use orb_protocol::ToOrb;
use tokio::{
    sync::{mpsc, watch},
    time::{Instant, sleep_until},
};

use super::{Connectivity, Proven, notices::GONE_AFTER};

/// From when the sign shows: [`GONE_AFTER`] after the first failed check, once
/// it is proven that there is no internet. `None` while that is not proven, and
/// without checks of its own, where nothing would see the return.
fn shows_from(proven: Proven) -> Option<Instant> {
    match proven.connectivity {
        Connectivity::NoInternet | Connectivity::NoNetwork => {
            proven.failing_since.map(|since| since + GONE_AFTER)
        }
        Connectivity::Unknown | Connectivity::Online => None,
    }
}

/// Tells the screen when the sign comes and when it goes, until the screen's
/// server is gone. Nothing is sent before the first time it comes.
///
/// Never returns; safe to drop at any `.await`.
pub(crate) async fn serve_internet_sign(
    mut proven: watch::Receiver<Proven>,
    to_orb: mpsc::Sender<ToOrb>,
) -> Infallible {
    let mut told = false;
    loop {
        let from = shows_from(*proven.borrow_and_update());
        let gone = from.is_some_and(|from| from <= Instant::now());
        if gone != told {
            if to_orb.send(ToOrb::Internet { gone }).await.is_err() {
                match future::pending::<Infallible>().await {}
            }
            told = gone;
        }
        tokio::select! {
            // An error means the monitor is gone, and its branch stays off.
            Ok(()) = proven.changed() => {}
            // Once it shows, only a check can end it.
            () = reached(from.filter(|_| !gone)) => {}
        }
    }
}

/// Ends at `at`, and never without one.
async fn reached(at: Option<Instant>) {
    match at {
        Some(at) => sleep_until(at).await,
        None => future::pending().await,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/internet/sign_tests.rs"]
mod tests;
