//! Whether there is internet (offline 01): one place checks, and every feature
//! that needs the cloud asks it.
//!
//! One task, [`InternetMonitor::run`], owns every check, so the state has one
//! writer and two checks never run at once. Others use an [`InternetHandle`]:
//! the proven state and "check now". What Jarvis says of it by himself is in
//! `notices`, and the sign on the screen in `sign` (offline 02).

mod notices;
mod sign;
mod standing;

use std::{convert::Infallible, future::Future, pin::pin, time::Duration};

use thiserror::Error;
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::Instant,
};

use crate::clients::internet::{CONNECT_TIMEOUT, InternetCheck, Reach};
use standing::Standing;

pub(crate) use notices::tell_of_internet;
pub(crate) use sign::serve_internet_sign;
pub(crate) use standing::Connectivity;

/// From the end of a check that answered to the next one.
const CHECK_INTERVAL: Duration = Duration::from_secs(30);

/// From the end of a check that failed to the next one.
const RECHECK_AFTER_FAILURE: Duration = Duration::from_secs(10);

/// The longest an ask waits for its answer. A check ends within
/// [`CONNECT_TIMEOUT`]; the second on top is for a busy machine. It is reached
/// only when nothing runs the monitor.
const ANSWER_TIMEOUT: Duration = CONNECT_TIMEOUT.saturating_add(Duration::from_secs(1));

/// Asks the monitor has not taken yet. Asking waits when it is full.
const REQUEST_QUEUE: usize = 4;

/// Where an answer comes from. The real one is [`InternetCheck`]; tests script
/// one, so that only the timing and the counting are under test.
pub(crate) trait Check: Send + 'static {
    fn check(&self) -> impl Future<Output = Reach> + Send;
}

impl Check for InternetCheck {
    fn check(&self) -> impl Future<Output = Reach> + Send {
        InternetCheck::check(self)
    }
}

/// What the monitor publishes after every check.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Proven {
    pub(crate) connectivity: Connectivity,
    /// When the first of the failed checks since the last answer ended. It is
    /// there before the failure is proven. `None` when the last check answered,
    /// and always without checks of its own, where nothing would see the return.
    pub(crate) failing_since: Option<Instant>,
}

#[derive(Debug, Error)]
pub(crate) enum InternetError {
    #[error("the internet check is not running")]
    Unavailable,
}

/// How features ask about the internet. Cheap to clone.
#[derive(Clone)]
pub(crate) struct InternetHandle {
    asks: mpsc::Sender<oneshot::Sender<Reach>>,
    state: watch::Receiver<Proven>,
}

impl InternetHandle {
    /// What the checks so far prove, without waiting.
    pub(crate) fn state(&self) -> Connectivity {
        self.state.borrow().connectivity
    }

    /// Follows what the checks prove.
    pub(crate) fn follow(&self) -> watch::Receiver<Proven> {
        self.state.clone()
    }

    /// Checks now, or joins the check under way, and returns what **that check**
    /// found. [`Self::state`] may still say online after a failed one, because
    /// one failure is no proof; a caller whose own request just failed should go
    /// by this answer.
    ///
    /// # Errors
    ///
    /// [`InternetError::Unavailable`] when the monitor is gone, or gave no
    /// answer within [`ANSWER_TIMEOUT`].
    pub(crate) async fn check_now(&self) -> Result<Reach, InternetError> {
        let (reply, answer) = oneshot::channel();
        let ask = async {
            self.asks.send(reply).await.ok()?;
            answer.await.ok()
        };
        tokio::time::timeout(ANSWER_TIMEOUT, ask)
            .await
            .ok()
            .flatten()
            .ok_or(InternetError::Unavailable)
    }
}

/// The checking loop, waiting to be run.
pub(crate) struct InternetMonitor<C> {
    check: C,
    asks: mpsc::Receiver<oneshot::Sender<Reach>>,
    state: watch::Sender<Proven>,
    /// Whether checks also follow each other on their own.
    polls: bool,
}

/// A handle for features, and the monitor that serves it. Nothing is checked
/// until the monitor runs.
pub(crate) fn channel<C: Check>(check: C) -> (InternetHandle, InternetMonitor<C>) {
    let (ask_sender, asks) = mpsc::channel(REQUEST_QUEUE);
    let (state, state_receiver) = watch::channel(Proven {
        connectivity: Connectivity::Unknown,
        failing_since: None,
    });
    (
        InternetHandle {
            asks: ask_sender,
            state: state_receiver,
        },
        InternetMonitor {
            check,
            asks,
            state,
            polls: true,
        },
    )
}

impl<C: Check> InternetMonitor<C> {
    /// Checks only when asked, for a Jarvis with nothing that needs the cloud:
    /// it then sends nothing out of the house unless Darren asks whether he is
    /// online.
    pub(crate) fn only_when_asked(mut self) -> Self {
        self.polls = false;
        self
    }

    /// Checks at once, then again after each interval or when asked, until
    /// dropped; see [`Self::only_when_asked`]. Safe to drop at any `.await`: a
    /// check changes nothing until it has ended, and whoever waits for one is
    /// told the monitor is gone.
    pub(crate) async fn run(mut self) -> Infallible {
        let mut standing = Standing::Unknown;
        let mut failing_since = None;
        let mut waiting = Vec::new();
        // `None`: nothing but an ask starts the next check.
        let mut pause = self.polls.then_some(Duration::ZERO);
        loop {
            tokio::select! {
                // `None` means every handle is gone; the branch then stays off.
                // Asks first: one already sent belongs to the check about to start.
                biased;
                Some(reply) = self.asks.recv() => waiting.push(reply),
                () = due(pause) => {}
            }
            let reached = {
                let mut check = pin!(self.check.check());
                loop {
                    tokio::select! {
                        // Asks first: one already sent belongs to this check, and
                        // must not start another that counts a second failure.
                        biased;
                        Some(reply) = self.asks.recv() => waiting.push(reply),
                        reached = &mut check => break reached,
                    }
                }
            };
            standing = standing.after(reached);
            failing_since = match reached {
                Reach::Answered => None,
                Reach::Unanswered | Reach::Unreachable => self
                    .polls
                    .then(|| failing_since.unwrap_or_else(Instant::now)),
            };
            // Published before anyone is answered, so they read the new state.
            self.state.send_replace(Proven {
                connectivity: standing.internet(),
                failing_since,
            });
            for reply in waiting.drain(..) {
                // An asker that stopped waiting is no matter.
                let _ = reply.send(reached);
            }
            pause = self.polls.then_some(match reached {
                Reach::Answered => CHECK_INTERVAL,
                Reach::Unanswered | Reach::Unreachable => RECHECK_AFTER_FAILURE,
            });
        }
    }
}

/// Ends after `pause`, and never without one.
async fn due(pause: Option<Duration>) {
    match pause {
        Some(pause) => tokio::time::sleep(pause).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/internet/internet_tests.rs"]
mod tests;
