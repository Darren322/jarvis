//! The sign on tokio's paused clock, with no sockets.

use std::time::Duration;

use tokio::{
    task::JoinHandle,
    time::{sleep, timeout},
};

use super::super::{Check, channel};
use super::*;
use crate::clients::internet::Reach;

const COMES: Option<ToOrb> = Some(ToOrb::Internet { gone: true });
const GOES: Option<ToOrb> = Some(ToOrb::Internet { gone: false });
/// Long after anything here could still be due.
const A_DAY: Duration = Duration::from_secs(24 * 60 * 60);

fn secs(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

struct Sign {
    proven: watch::Sender<Proven>,
    sent: mpsc::Receiver<ToOrb>,
    task: JoinHandle<Infallible>,
}

impl Drop for Sign {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Sign {
    fn new() -> Self {
        let (proven, follows) = watch::channel(Proven {
            connectivity: Connectivity::Unknown,
            failing_since: None,
        });
        let (to_orb, sent) = mpsc::channel(8);
        Self {
            proven,
            sent,
            task: tokio::spawn(serve_internet_sign(follows, to_orb)),
        }
    }

    fn prove(&self, connectivity: Connectivity, failing_since: Option<Instant>) {
        self.proven.send_replace(Proven {
            connectivity,
            failing_since,
        });
    }

    /// What is sent before `wait` is over, or `None`.
    async fn within(&mut self, wait: Duration) -> Option<ToOrb> {
        timeout(wait, self.sent.recv()).await.unwrap_or_default()
    }
}

#[tokio::test(start_paused = true)]
async fn it_comes_60_seconds_after_the_first_failed_check_without_waiting_for_another() {
    for connectivity in [Connectivity::NoInternet, Connectivity::NoNetwork] {
        let mut sign = Sign::new();
        let first_failed = Instant::now();
        sleep(secs(10)).await;
        sign.prove(connectivity, Some(first_failed));

        assert_eq!(sign.within(secs(49)).await, None, "59 s: {connectivity:?}");
        assert_eq!(sign.within(secs(2)).await, COMES);
        assert_eq!(first_failed.elapsed(), secs(60));
        assert_eq!(sign.within(A_DAY).await, None, "it is told once");
    }
}

#[tokio::test(start_paused = true)]
async fn what_is_not_proven_shows_nothing_however_long_a_check_has_failed() {
    let failing_since = Instant::now();
    sleep(secs(3600)).await;
    for connectivity in [Connectivity::Unknown, Connectivity::Online] {
        let mut sign = Sign::new();
        assert_eq!(sign.within(A_DAY).await, None, "not yet checked");
        sign.prove(connectivity, Some(failing_since));
        assert_eq!(sign.within(A_DAY).await, None, "{connectivity:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn it_goes_at_once_with_the_return_and_another_outage_has_its_own_minute() {
    let mut sign = Sign::new();
    sign.prove(Connectivity::NoInternet, Some(Instant::now()));
    assert_eq!(sign.within(secs(61)).await, COMES);

    let returned = Instant::now();
    sign.prove(Connectivity::Online, None);
    assert_eq!(sign.within(A_DAY).await, GOES);
    assert_eq!(returned.elapsed(), Duration::ZERO);

    // Well inside the ten minutes in which another outage is not said.
    sign.prove(Connectivity::NoNetwork, Some(Instant::now()));
    assert_eq!(sign.within(secs(59)).await, None);
    assert_eq!(sign.within(secs(2)).await, COMES);
}

#[tokio::test(start_paused = true)]
async fn an_outage_of_under_a_minute_shows_nothing() {
    let mut sign = Sign::new();
    sign.prove(Connectivity::NoInternet, Some(Instant::now()));
    assert_eq!(sign.within(secs(59)).await, None);
    sign.prove(Connectivity::Online, None);
    assert_eq!(sign.within(A_DAY).await, None);
}

/// An internet that does not answer in the seconds from the first number until
/// just before the second.
struct Outage(Instant, std::ops::Range<u64>);

impl Check for Outage {
    async fn check(&self) -> Reach {
        if self.1.contains(&self.0.elapsed().as_secs()) {
            Reach::Unanswered
        } else {
            Reach::Answered
        }
    }
}

#[tokio::test(start_paused = true)]
async fn behind_the_real_checks_it_lasts_from_the_minute_to_the_first_answer() {
    let start = Instant::now();
    // Checks at 0 and 30, then every 10 s from the first that fails.
    let (internet, monitor) = channel(Outage(start, 5..125));
    let (to_orb, mut sent) = mpsc::channel(8);
    let tasks = [
        tokio::spawn(monitor.run()),
        tokio::spawn(serve_internet_sign(internet.follow(), to_orb)),
    ];

    assert_eq!(sent.recv().await, COMES);
    assert_eq!(start.elapsed(), secs(30 + 60));
    assert_eq!(sent.recv().await, GOES);
    assert_eq!(start.elapsed(), secs(130));
    for task in tasks {
        task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn with_nothing_that_needs_the_internet_nothing_shows_even_after_a_question() {
    let (internet, monitor) = channel(Outage(Instant::now(), 0..u64::MAX));
    let (to_orb, mut sent) = mpsc::channel(8);
    let tasks = [
        tokio::spawn(monitor.only_when_asked().run()),
        tokio::spawn(serve_internet_sign(internet.follow(), to_orb)),
    ];

    // "Are you online?", twice.
    for _ in 0..2 {
        internet.check_now().await.expect("the monitor runs");
    }
    assert_eq!(internet.state(), Connectivity::NoInternet);
    assert!(timeout(A_DAY, sent.recv()).await.is_err());
    for task in tasks {
        task.abort();
    }
}
