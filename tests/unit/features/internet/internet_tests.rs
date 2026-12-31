//! The loop on tokio's paused clock, with scripted checks and no sockets. A test
//! samples between the instants things happen at, never on one.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use tokio::{
    task::JoinHandle,
    time::{Instant, sleep},
};

use super::*;
use Reach::{Answered, Unanswered, Unreachable};

/// Gives each answer in turn, at once, and the last one from then on.
struct Repeating {
    answers: VecDeque<Reach>,
    last: Reach,
    made: Arc<AtomicUsize>,
}

impl Check for Mutex<Repeating> {
    async fn check(&self) -> Reach {
        let mut script = self.lock().expect("no test panics holding it");
        script.made.fetch_add(1, Ordering::SeqCst);
        script.answers.pop_front().unwrap_or(script.last)
    }
}

/// Handles for the tests of those who ask. No socket is opened.
impl InternetHandle {
    /// One whose first check has ended: it found `answers`' first entry, and each
    /// later check takes the next, the last one for ever. No check follows on its
    /// own, so the count is of those asked for, and the first one.
    pub(crate) async fn scripted(answers: &[Reach]) -> (Self, Arc<AtomicUsize>) {
        let (last, made) = (answers[answers.len() - 1], Arc::default());
        let (handle, monitor) = channel(Mutex::new(Repeating {
            answers: answers.iter().copied().collect(),
            last,
            made: Arc::clone(&made),
        }));
        tokio::spawn(monitor.only_when_asked().run());
        handle.check_now().await.expect("the monitor runs");
        (handle, made)
    }

    /// One whose monitor is gone after a check that found `reached`.
    pub(crate) async fn without_a_monitor(reached: Reach) -> Self {
        let (handle, monitor) = channel(Mutex::new(Repeating {
            answers: VecDeque::new(),
            last: reached,
            made: Arc::default(),
        }));
        let monitor = tokio::spawn(monitor.only_when_asked().run());
        handle.check_now().await.expect("the monitor runs");
        monitor.abort();
        let _ = monitor.await;
        handle
    }

    /// One that has not checked and never will.
    pub(crate) fn not_yet_checked() -> Self {
        channel(Scripted::new([])).0
    }
}

/// Each check takes the next entry's time and gives its answer; after the last
/// one, checks never end.
#[derive(Clone)]
struct Scripted {
    script: Arc<Mutex<VecDeque<(Duration, Reach)>>>,
    started: Arc<Mutex<Vec<Duration>>>,
    origin: Instant,
}

impl Scripted {
    fn new(script: impl IntoIterator<Item = (u64, Reach)>) -> Self {
        let script = script
            .into_iter()
            .map(|(secs, reached)| (Duration::from_secs(secs), reached))
            .collect();
        Self {
            script: Arc::new(Mutex::new(script)),
            started: Arc::default(),
            origin: Instant::now(),
        }
    }

    /// Seconds after the start at which each check began.
    fn started(&self) -> Vec<u64> {
        let started = self.started.lock().expect("no test panics holding it");
        started.iter().map(Duration::as_secs).collect()
    }
}

impl Check for Scripted {
    async fn check(&self) -> Reach {
        self.started
            .lock()
            .expect("no test panics holding it")
            .push(self.origin.elapsed());
        let next = self
            .script
            .lock()
            .expect("no test panics holding it")
            .pop_front();
        match next {
            Some((takes, reached)) => {
                sleep(takes).await;
                reached
            }
            None => std::future::pending().await,
        }
    }
}

fn run(
    script: impl IntoIterator<Item = (u64, Reach)>,
) -> (InternetHandle, Scripted, JoinHandle<Infallible>) {
    let checks = Scripted::new(script);
    let (handle, monitor) = channel(checks.clone());
    (handle, checks, tokio::spawn(monitor.run()))
}

async fn until(checks: &Scripted, secs: u64) {
    tokio::time::sleep_until(checks.origin + Duration::from_secs(secs)).await;
}

#[tokio::test(start_paused = true)]
async fn the_state_is_not_known_until_the_first_check_has_ended() {
    let (handle, checks, _monitor) = run([(2, Unreachable)]);
    until(&checks, 1).await;
    assert_eq!(checks.started(), [0], "it checks at once");
    assert_eq!(handle.state(), Connectivity::Unknown);
    until(&checks, 3).await;
    assert_eq!(handle.state(), Connectivity::NoNetwork);
}

#[tokio::test(start_paused = true)]
async fn a_check_follows_30_seconds_after_an_answer_and_10_after_a_failure() {
    let (_handle, checks, _monitor) = run([
        (0, Answered),
        (0, Unanswered),
        (0, Unreachable),
        (0, Answered),
        (0, Answered),
    ]);
    until(&checks, 81).await;
    assert_eq!(checks.started(), [0, 30, 40, 50, 80]);
}

#[tokio::test(start_paused = true)]
async fn the_interval_starts_when_a_check_ends() {
    let (_handle, checks, _monitor) = run([(2, Answered), (2, Unanswered)]);
    until(&checks, 45).await;
    assert_eq!(checks.started(), [0, 32, 44]);
}

#[tokio::test(start_paused = true)]
async fn a_second_failure_in_a_row_ends_online_and_one_answer_brings_it_back() {
    let (handle, checks, _monitor) = run([
        (0, Answered),
        (0, Answered),
        (0, Unanswered),
        (0, Unanswered),
        (0, Answered),
    ]);
    until(&checks, 1).await;
    assert_eq!(handle.state(), Connectivity::Online);
    // At 30 it answers again and at 60 it fails once.
    until(&checks, 61).await;
    assert_eq!(handle.state(), Connectivity::Online);
    until(&checks, 71).await;
    assert_eq!(handle.state(), Connectivity::NoInternet);
    until(&checks, 81).await;
    assert_eq!(handle.state(), Connectivity::Online);
}

#[tokio::test(start_paused = true)]
async fn the_failing_began_when_the_first_failed_check_ended() {
    let (handle, checks, _monitor) = run([
        (0, Answered),
        (2, Unanswered),
        (0, Unreachable),
        (0, Answered),
        (0, Unanswered),
    ]);
    let failing = || handle.follow().borrow().failing_since;
    let at = |secs| checks.origin + Duration::from_secs(secs);
    until(&checks, 1).await;
    assert_eq!(failing(), None);
    // The check at 30 takes 2 s. It is not proven yet, but it is the first.
    until(&checks, 33).await;
    assert_eq!(
        (handle.state(), failing()),
        (Connectivity::Online, Some(at(32)))
    );
    // The second failure proves it and does not move the start.
    until(&checks, 43).await;
    assert_eq!(
        (handle.state(), failing()),
        (Connectivity::NoNetwork, Some(at(32)))
    );
    until(&checks, 53).await;
    assert_eq!(failing(), None);
    until(&checks, 83).await;
    assert_eq!(failing(), Some(at(82)));
}

#[tokio::test(start_paused = true)]
async fn without_checks_of_its_own_no_failing_is_dated() {
    let (handle, monitor) = channel(Scripted::new([(0, Unanswered), (0, Unanswered)]));
    let _monitor = tokio::spawn(monitor.only_when_asked().run());
    for _ in 0..2 {
        handle.check_now().await.expect("the monitor runs");
    }
    assert_eq!(handle.state(), Connectivity::NoInternet);
    assert_eq!(handle.follow().borrow().failing_since, None);
}

#[tokio::test(start_paused = true)]
async fn check_now_checks_at_once_and_says_what_that_check_found() {
    let (handle, checks, _monitor) = run([(0, Answered), (1, Unreachable)]);
    until(&checks, 5).await;
    let reached = handle.check_now().await.expect("the monitor runs");
    assert_eq!(reached, Unreachable);
    assert_eq!(checks.started(), [0, 5]);
    assert_eq!(checks.origin.elapsed(), Duration::from_secs(6));
    // One failure: the state keeps saying online.
    assert_eq!(handle.state(), Connectivity::Online);
}

#[tokio::test(start_paused = true)]
async fn whoever_asks_during_a_check_gets_that_check_and_it_counts_once() {
    let (handle, checks, _monitor) = run([(0, Answered), (2, Unanswered), (0, Answered)]);
    until(&checks, 31).await;
    // Bounded: an ask that missed this check would wait on one that never ends.
    let both = async { tokio::join!(handle.check_now(), handle.check_now()) };
    let (first, second) = tokio::time::timeout(Duration::from_secs(5), both)
        .await
        .expect("both are answered by the check under way");
    assert_eq!(first.expect("the monitor runs"), Unanswered);
    assert_eq!(second.expect("the monitor runs"), Unanswered);
    assert_eq!(checks.origin.elapsed(), Duration::from_secs(32));
    assert_eq!(checks.started(), [0, 30]);
    assert_eq!(handle.state(), Connectivity::Online);
}

#[tokio::test(start_paused = true)]
async fn the_state_is_already_new_when_check_now_answers() {
    let (handle, checks, _monitor) = run([(0, Unanswered), (0, Answered)]);
    until(&checks, 5).await;
    let reached = handle.check_now().await.expect("the monitor runs");
    assert_eq!((reached, handle.state()), (Answered, Connectivity::Online));
}

#[tokio::test(start_paused = true)]
async fn check_now_without_a_monitor_is_refused_and_the_last_state_stays() {
    let (handle, checks, monitor) = run([(0, Answered)]);
    until(&checks, 1).await;
    monitor.abort();
    let _ = monitor.await;
    assert!(matches!(
        handle.check_now().await,
        Err(InternetError::Unavailable)
    ));
    assert_eq!(handle.state(), Connectivity::Online);
}

#[tokio::test(start_paused = true)]
async fn dropping_the_monitor_during_a_check_publishes_nothing_and_frees_who_asked() {
    let (handle, _checks, monitor) = run([(2, Unreachable)]);
    let asking = tokio::spawn({
        let handle = handle.clone();
        async move { handle.check_now().await }
    });
    sleep(Duration::from_secs(1)).await;
    monitor.abort();
    let _ = monitor.await;
    let answer = asking.await.expect("asking does not panic");
    assert!(matches!(answer, Err(InternetError::Unavailable)));
    assert_eq!(handle.state(), Connectivity::Unknown);
}

#[tokio::test(start_paused = true)]
async fn the_monitor_goes_on_when_every_handle_is_gone() {
    let (handle, checks, monitor) = run([(0, Answered), (0, Answered)]);
    drop(handle);
    until(&checks, 31).await;
    assert_eq!(checks.started(), [0, 30]);
    assert!(!monitor.is_finished());
}

#[tokio::test(start_paused = true)]
async fn when_asked_only_it_checks_for_nobody_else() {
    let checks = Scripted::new([(0, Unanswered), (0, Answered)]);
    let (handle, monitor) = channel(checks.clone());
    let _monitor = tokio::spawn(monitor.only_when_asked().run());
    until(&checks, 600).await;
    assert_eq!(checks.started(), [0_u64; 0]);
    assert_eq!(handle.state(), Connectivity::Unknown);

    assert_eq!(
        handle.check_now().await.expect("the monitor runs"),
        Unanswered
    );
    // Nor does a failed one bring another.
    until(&checks, 1200).await;
    assert_eq!(checks.started(), [600]);
    assert_eq!(handle.check_now().await.expect("it runs"), Answered);
    assert_eq!(checks.started(), [600, 1200]);
}

#[tokio::test(start_paused = true)]
async fn when_asked_only_it_outlives_every_handle() {
    let (handle, monitor) = channel(Scripted::new([]));
    let monitor = tokio::spawn(monitor.only_when_asked().run());
    drop(handle);
    sleep(Duration::from_secs(60)).await;
    assert!(!monitor.is_finished());
}

// Nothing promises that the monitor is ever polled, so asking gives up by itself.
#[tokio::test(start_paused = true)]
async fn an_ask_that_no_monitor_takes_up_is_given_up_after_3_seconds() {
    let (handle, _not_run) = channel(Scripted::new([(0, Answered)]));
    let began = Instant::now();
    let answer = handle.check_now().await;
    assert!(matches!(answer, Err(InternetError::Unavailable)));
    assert_eq!(began.elapsed(), Duration::from_secs(3));
}

/// The longest a real check takes is well within what an ask waits.
#[tokio::test(start_paused = true)]
async fn a_check_that_takes_its_whole_2_seconds_is_still_answered() {
    let (handle, checks, _monitor) = run([(0, Answered), (2, Unanswered)]);
    until(&checks, 5).await;
    assert_eq!(handle.check_now().await.expect("it runs"), Unanswered);
}

// Real time and real sockets, on localhost: the one test that joins the two halves.
#[tokio::test]
async fn the_monitor_learns_it_is_online_from_the_real_check() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a localhost port is free");
    let listening = listener.local_addr().expect("a bound listener has one");
    let (handle, monitor) = channel(InternetCheck::new([listening, listening]));
    let monitor = tokio::spawn(monitor.run());
    let reached = handle.check_now().await.expect("the monitor runs");
    assert_eq!((reached, handle.state()), (Answered, Connectivity::Online));
    monitor.abort();
}
