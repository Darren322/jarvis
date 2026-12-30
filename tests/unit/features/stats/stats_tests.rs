use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use orb_protocol::{BackupCopies, StorageUsage};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use super::{
    backup::{BackupDisks, Listing, UsbDisk},
    machine::MachineError,
    *,
};

/// Nothing listens here, so a health check is refused at once.
const DEAD_SERVER: &str = "http://127.0.0.1:1";

struct Scripted(MachineReading);

impl Machine for Scripted {
    async fn read(&mut self) -> Result<MachineReading, MachineError> {
        Ok(self.0)
    }
}

fn reading() -> MachineReading {
    MachineReading {
        cpu_percent: 12.5,
        temperature_c: Some(55.0),
        ram_used_bytes: 2,
        ram_total_bytes: 8,
        storage: Some(StorageUsage {
            available_bytes: 5,
            total_bytes: 9,
        }),
    }
}

fn check(url: &str) -> HealthCheck {
    HealthCheck::new(url).expect("a localhost URL is allowed")
}

struct Running {
    visibility: watch::Sender<StatsVisibility>,
    messages: mpsc::Receiver<ToOrb>,
    task: JoinHandle<()>,
}

impl Running {
    fn start(llama: &str, bge: &str, initial: StatsVisibility) -> Self {
        let (visibility, shown) = watch::channel(initial);
        let (to_orb, messages) = mpsc::channel(16);
        let source = StatsSource::new(Scripted(reading()), check(llama), check(bge));
        let task = tokio::spawn(source.run(shown, to_orb));
        Self {
            visibility,
            messages,
            task,
        }
    }

    fn show(&self) {
        self.visibility
            .send(StatsVisibility::Shown)
            .expect("the source is running");
    }

    fn hide(&self) {
        self.visibility
            .send(StatsVisibility::Hidden)
            .expect("the source is running");
    }

    fn received(&mut self) -> Vec<ToOrb> {
        std::iter::from_fn(|| self.messages.try_recv().ok()).collect()
    }
}

fn cpu(value: f32) -> ToOrb {
    stats_message(
        MachineReading {
            cpu_percent: value,
            ..reading()
        },
        HealthStatus::Up,
        HealthStatus::Up,
        None,
        None,
    )
}

#[test]
fn cpu_percent_is_held_between_0_and_100() {
    let cases = [(-0.1, 0.0), (0.0, 0.0), (100.0, 100.0), (100.1, 100.0)];
    for (raw, expected) in cases {
        let ToOrb::Stats { cpu_percent, .. } = cpu(raw) else {
            panic!("expected Stats");
        };
        assert_eq!(cpu_percent.value(), expected, "raw {raw}");
    }
}

#[test]
fn a_missing_temperature_sensor_is_absent_never_zero() {
    for temperature_c in [None, Some(f32::NAN), Some(f32::INFINITY)] {
        let message = stats_message(
            MachineReading {
                temperature_c,
                ..reading()
            },
            HealthStatus::Up,
            HealthStatus::Up,
            None,
            None,
        );
        let ToOrb::Stats { temperature_c, .. } = message else {
            panic!("expected Stats");
        };
        assert_eq!(temperature_c, None);
        let line = message.encode().expect("fits the line limit");
        assert!(!line.contains("temperature_c"), "{line}");
    }
}

#[test]
fn a_real_temperature_of_zero_is_kept() {
    let message = stats_message(
        MachineReading {
            temperature_c: Some(0.0),
            ..reading()
        },
        HealthStatus::Up,
        HealthStatus::Up,
        None,
        None,
    );
    let ToOrb::Stats { temperature_c, .. } = message else {
        panic!("expected Stats");
    };
    assert_eq!(temperature_c, Some(0.0));
}

#[test]
fn storage_reaches_the_wire_unchanged_and_absent_storage_sends_none() {
    let storage = StorageUsage {
        available_bytes: 207_517_036_544,
        total_bytes: 251_416_899_584,
    };
    for expected in [Some(storage), None] {
        let message = stats_message(
            MachineReading {
                storage: expected,
                ..reading()
            },
            HealthStatus::Up,
            HealthStatus::Up,
            None,
            None,
        );
        let ToOrb::Stats { storage, .. } = message else {
            panic!("expected Stats");
        };
        assert_eq!(storage, expected);
    }
}

#[test]
fn ram_used_is_at_most_ram_total() {
    // (used, total, used sent)
    let cases = [(0, 0, 0), (8, 8, 8), (9, 8, 8), (7, 8, 7), (1, 0, 0)];
    for (used, total, expected) in cases {
        let message = stats_message(
            MachineReading {
                ram_used_bytes: used,
                ram_total_bytes: total,
                ..reading()
            },
            HealthStatus::Up,
            HealthStatus::Up,
            None,
            None,
        );
        let ToOrb::Stats {
            ram_used_bytes,
            ram_total_bytes,
            ..
        } = message
        else {
            panic!("expected Stats");
        };
        assert_eq!(ram_used_bytes, expected, "used {used} of {total}");
        assert_eq!(ram_total_bytes, total);
    }
}

#[test]
fn each_service_reports_its_own_health() {
    let ToOrb::Stats { llama, bge, .. } =
        stats_message(reading(), HealthStatus::Up, HealthStatus::Down, None, None)
    else {
        panic!("expected Stats");
    };
    assert_eq!((llama, bge), (ServiceHealth::Up, ServiceHealth::Down));
}

// Five ticks (1 s to 5 s) fall inside 5.5 s, and the sixth does not.
const FIVE_TICKS: Duration = Duration::from_millis(5_500);

#[tokio::test(start_paused = true)]
async fn five_seconds_shown_sends_exactly_five_stats_messages() {
    let mut running = Running::start(DEAD_SERVER, DEAD_SERVER, StatsVisibility::Shown);
    tokio::time::sleep(FIVE_TICKS).await;
    let messages = running.received();
    assert_eq!(messages.len(), 5);
    assert!(
        messages
            .iter()
            .all(|message| matches!(message, ToOrb::Stats { .. }))
    );
}

#[tokio::test(start_paused = true)]
async fn five_seconds_hidden_sends_nothing() {
    let mut running = Running::start(DEAD_SERVER, DEAD_SERVER, StatsVisibility::Hidden);
    tokio::time::sleep(FIVE_TICKS).await;
    assert!(running.received().is_empty());
}

#[tokio::test(start_paused = true)]
async fn hiding_stops_the_messages_and_showing_again_resumes_at_the_next_tick() {
    let mut running = Running::start(DEAD_SERVER, DEAD_SERVER, StatsVisibility::Shown);
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    assert_eq!(running.received().len(), 2);

    running.hide();
    tokio::time::sleep(FIVE_TICKS).await;
    assert!(running.received().is_empty());

    running.show();
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert!(running.received().is_empty(), "no tick before one interval");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(running.received().len(), 1, "the first tick after showing");
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(running.received().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_server_that_never_answers_does_not_slow_the_cadence() {
    // The delay is on the mock server's own real clock, far longer than the test.
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(60)))
        .mount(&server)
        .await;
    let mut running = Running::start(&server.uri(), &server.uri(), StatsVisibility::Shown);
    tokio::time::sleep(FIVE_TICKS).await;
    let messages = running.received();
    assert_eq!(messages.len(), 5);
    for message in messages {
        let ToOrb::Stats { llama, bge, .. } = message else {
            panic!("expected Stats");
        };
        assert_eq!((llama, bge), (ServiceHealth::Down, ServiceHealth::Down));
    }
}

// Real time: the reply must arrive over a real socket before the first tick.
#[tokio::test]
async fn services_that_answer_are_reported_up() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let mut running = Running::start(&server.uri(), DEAD_SERVER, StatsVisibility::Shown);
    let message = tokio::time::timeout(2 * STATS_INTERVAL, running.messages.recv())
        .await
        .expect("a message within two intervals")
        .expect("the source is running");
    let ToOrb::Stats { llama, bge, .. } = message else {
        panic!("expected Stats");
    };
    assert_eq!((llama, bge), (ServiceHealth::Up, ServiceHealth::Down));
}

#[tokio::test(start_paused = true)]
async fn the_source_ends_when_nobody_can_change_visibility_or_hear_it() {
    let running = Running::start(DEAD_SERVER, DEAD_SERVER, StatsVisibility::Shown);
    let Running {
        visibility,
        messages,
        task,
    } = running;
    drop(messages);
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert!(task.is_finished(), "a closed orb queue ends the source");
    drop(visibility);
}

/// The real panel state, with the stats visibility following it.
struct Panels {
    panels: crate::features::panel::PanelHandle,
    visibility: watch::Receiver<StatsVisibility>,
    closed_by_orb: mpsc::Sender<orb_protocol::FromOrb>,
    _hide_messages: mpsc::Receiver<ToOrb>,
}

const PANEL_TIME: Duration = Duration::from_secs(5);

impl Panels {
    fn start() -> Self {
        let (panels, inbox) = crate::features::panel::channel();
        let (to_orb, hide_messages) = mpsc::channel(16);
        let (closed_by_orb, from_orb) = mpsc::channel(16);
        let orb = crate::interfaces::orb::OrbHandle {
            to_orb,
            from_orb,
            screens: tokio::sync::watch::channel(1).1,
        };
        let (visibility_sender, visibility) = watch::channel(StatsVisibility::Hidden);
        tokio::spawn(async move { match inbox.run(Some(orb), PANEL_TIME).await {} });
        tokio::spawn(mirror_panel(panels.watch_shown(), visibility_sender));
        Self {
            panels,
            visibility,
            closed_by_orb,
            _hide_messages: hide_messages,
        }
    }

    async fn settle(&self) {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
    }

    async fn show_stats(&self) {
        let _ = self
            .panels
            .show(PanelName::Stats)
            .await
            .expect("the panel state is running");
        self.settle().await;
    }

    fn visibility(&mut self) -> StatsVisibility {
        *self.visibility.borrow_and_update()
    }
}

#[test]
fn the_dashboard_is_visible_exactly_while_the_stats_panel_is_shown() {
    assert_eq!(
        StatsVisibility::of_panel(Some(PanelName::Stats)),
        StatsVisibility::Shown
    );
    assert_eq!(StatsVisibility::of_panel(None), StatsVisibility::Hidden);
    assert_eq!(
        StatsVisibility::of_panel(Some(PanelName::Camera)),
        StatsVisibility::Hidden
    );
    assert_eq!(
        StatsVisibility::of_panel(Some(PanelName::Calendar)),
        StatsVisibility::Hidden
    );
    assert_eq!(
        StatsVisibility::of_panel(Some(PanelName::Board)),
        StatsVisibility::Hidden
    );
}

#[test]
fn a_built_panel_wants_the_stats_its_gauges_read() {
    assert_eq!(
        StatsVisibility::of_panel(Some(PanelName::Built)),
        StatsVisibility::Shown
    );
}

/// A built Panel with one gauge, as the `build_panel` tool would show it.
fn a_built_panel() -> orb_protocol::BuiltPanel {
    orb_protocol::BuiltPanel::new(
        "Pi".to_owned(),
        vec![orb_protocol::PanelPart::Gauge {
            source: orb_protocol::GaugeSource::Cpu,
        }],
    )
    .expect("within the limits")
}

#[tokio::test(start_paused = true)]
async fn stats_flow_while_a_built_panel_is_shown_and_stop_when_it_closes() {
    let rig = Panels::start();
    let (to_orb, mut messages) = mpsc::channel(16);
    let (visibility, shown) = watch::channel(StatsVisibility::Hidden);
    let source = StatsSource::new(Scripted(reading()), check(DEAD_SERVER), check(DEAD_SERVER));
    tokio::spawn(source.run(shown, to_orb));
    tokio::spawn(mirror_panel(rig.panels.watch_shown(), visibility));
    rig.settle().await;
    assert!(messages.try_recv().is_err());

    let _ = rig
        .panels
        .show_built(a_built_panel())
        .await
        .expect("the panel state is running");
    rig.settle().await;
    tokio::time::advance(STATS_INTERVAL * 2).await;
    rig.settle().await;
    assert!(matches!(messages.try_recv(), Ok(ToOrb::Stats { .. })));

    rig.panels
        .close()
        .await
        .expect("the panel state is running");
    rig.settle().await;
    while messages.try_recv().is_ok() {}
    tokio::time::advance(STATS_INTERVAL * 5).await;
    rig.settle().await;
    assert!(messages.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn showing_the_stats_panel_shows_the_dashboard_and_closing_it_hides_it() {
    let mut rig = Panels::start();
    rig.settle().await;
    assert_eq!(rig.visibility(), StatsVisibility::Hidden);

    rig.show_stats().await;
    assert_eq!(rig.visibility(), StatsVisibility::Shown);

    rig.panels
        .close()
        .await
        .expect("the panel state is running");
    rig.settle().await;
    assert_eq!(rig.visibility(), StatsVisibility::Hidden);
}

#[tokio::test(start_paused = true)]
async fn replacing_the_stats_panel_does_not_wake_the_stats_source() {
    let mut rig = Panels::start();
    rig.show_stats().await;
    assert_eq!(rig.visibility(), StatsVisibility::Shown);

    rig.show_stats().await;
    assert!(
        !rig.visibility.has_changed().expect("the mirror is running"),
        "the answer did not change"
    );
    assert_eq!(rig.visibility(), StatsVisibility::Shown);
}

#[tokio::test(start_paused = true)]
async fn the_orb_closing_the_panel_hides_the_dashboard() {
    let mut rig = Panels::start();
    rig.show_stats().await;
    assert_eq!(rig.visibility(), StatsVisibility::Shown);

    rig.closed_by_orb
        .send(orb_protocol::FromOrb::PanelClosed {})
        .await
        .expect("the panel state is running");
    rig.settle().await;
    assert_eq!(rig.visibility(), StatsVisibility::Hidden);
}

#[tokio::test(start_paused = true)]
async fn the_dashboard_hides_when_the_panel_times_out_and_not_before() {
    let mut rig = Panels::start();
    rig.show_stats().await;

    tokio::time::advance(PANEL_TIME - Duration::from_millis(1)).await;
    rig.settle().await;
    assert_eq!(rig.visibility(), StatsVisibility::Shown);

    tokio::time::advance(Duration::from_millis(1)).await;
    rig.settle().await;
    assert_eq!(rig.visibility(), StatsVisibility::Hidden);
}

#[tokio::test(start_paused = true)]
async fn stats_flow_while_the_panel_is_shown_and_stop_when_it_closes() {
    let rig = Panels::start();
    let (to_orb, mut messages) = mpsc::channel(16);
    let (visibility, shown) = watch::channel(StatsVisibility::Hidden);
    let source = StatsSource::new(Scripted(reading()), check(DEAD_SERVER), check(DEAD_SERVER));
    tokio::spawn(source.run(shown, to_orb));
    tokio::spawn(mirror_panel(rig.panels.watch_shown(), visibility));
    rig.settle().await;
    assert!(messages.try_recv().is_err());

    rig.show_stats().await;
    tokio::time::advance(STATS_INTERVAL * 2).await;
    rig.settle().await;
    assert!(messages.try_recv().is_ok());

    rig.panels
        .close()
        .await
        .expect("the panel state is running");
    rig.settle().await;
    while messages.try_recv().is_ok() {}
    tokio::time::advance(STATS_INTERVAL * 5).await;
    rig.settle().await;
    assert!(messages.try_recv().is_err());
}

/// Disks that count their readings of the USB disk.
struct CountedDisks {
    usb_reads: Arc<AtomicUsize>,
    started: tokio::sync::mpsc::UnboundedSender<()>,
    /// The first reading that hangs, counting from 1.
    hangs_from: usize,
    held: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
}

impl BackupDisks for CountedDisks {
    fn usb(&self) -> UsbDisk {
        let reading = self.usb_reads.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.started.send(());
        if reading >= self.hangs_from {
            // Ends when the test has gone.
            let _ = self.held.lock().expect("one reading at a time").recv();
        }
        UsbDisk {
            database: Listing::Entries(vec![]),
            space: Some(StorageUsage {
                available_bytes: 3,
                total_bytes: 4,
            }),
        }
    }

    fn files(&self) -> Listing {
        Listing::Unreadable
    }
}

/// A running source with a backup on [`CountedDisks`].
struct WithBackup {
    visibility: watch::Sender<StatsVisibility>,
    messages: mpsc::Receiver<ToOrb>,
    usb_reads: Arc<AtomicUsize>,
    started: tokio::sync::mpsc::UnboundedReceiver<()>,
    /// Dropping it lets a hung reading go.
    _held: std::sync::mpsc::Sender<()>,
}

impl WithBackup {
    fn start(hangs_from: usize) -> Self {
        let usb_reads = Arc::new(AtomicUsize::new(0));
        let (started_sender, started) = tokio::sync::mpsc::unbounded_channel();
        let (release, held) = std::sync::mpsc::channel();
        let reader = BackupReader::new(CountedDisks {
            usb_reads: Arc::clone(&usb_reads),
            started: started_sender,
            hangs_from,
            held: std::sync::Mutex::new(held),
        });
        let (visibility, shown) = watch::channel(StatsVisibility::Hidden);
        let (to_orb, messages) = mpsc::channel(128);
        let source = StatsSource::new(Scripted(reading()), check(DEAD_SERVER), check(DEAD_SERVER))
            .with_backup(Some(reader));
        tokio::spawn(source.run(shown, to_orb));
        Self {
            visibility,
            messages,
            usb_reads,
            started,
            _held: release,
        }
    }

    fn set(&self, visibility: StatsVisibility) {
        self.visibility.send(visibility).expect("running");
    }

    /// Waits for the next reading of the USB disk to start.
    async fn next_reading(&mut self) {
        tokio::time::timeout(Duration::from_secs(10), self.started.recv())
            .await
            .expect("a reading starts")
            .expect("the source is running");
    }

    fn reads(&self) -> usize {
        self.usb_reads.load(Ordering::SeqCst)
    }

    /// The next second's message. The paused clock does not move by itself
    /// while a reading hangs, so this moves it.
    async fn after_a_second(&mut self) -> Told {
        tokio::time::advance(STATS_INTERVAL).await;
        told(self.messages.recv().await.expect("a message every second"))
    }
}

async fn settle() {
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
}

/// The `backup` and `disk` of a `stats` message.
type Told = (Option<BackupStatus>, Option<StorageUsage>);

fn told(message: ToOrb) -> Told {
    let ToOrb::Stats { backup, disk, .. } = message else {
        panic!("expected Stats");
    };
    (backup, disk)
}

/// What a reading of [`CountedDisks`] that ends tells.
fn read_disks() -> Told {
    (
        Some(BackupStatus {
            database: BackupCopies::Missing { copies: 0 },
            files: BackupCopies::Unreadable {},
        }),
        Some(StorageUsage {
            available_bytes: 3,
            total_bytes: 4,
        }),
    )
}

/// What a reading of [`CountedDisks`] that hangs tells.
fn hung_disks() -> Told {
    (
        Some(BackupStatus {
            database: BackupCopies::Unreadable {},
            files: BackupCopies::Unreadable {},
        }),
        None,
    )
}

#[tokio::test(start_paused = true)]
async fn the_backup_is_read_at_the_start_when_the_stats_open_and_once_a_minute_while_they_show() {
    let minute = Duration::from_secs(60);
    let mut rig = WithBackup::start(usize::MAX);
    tokio::time::sleep(minute * 2).await;
    assert_eq!(
        rig.reads(),
        1,
        "at the start, and no more while nothing shows"
    );

    rig.set(StatsVisibility::Shown);
    tokio::time::sleep(minute - Duration::from_millis(500)).await;
    assert_eq!(rig.reads(), 2);
    assert_eq!(
        told(rig.messages.try_recv().expect("a message")),
        read_disks()
    );
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(rig.reads(), 3, "a minute after the last");

    rig.set(StatsVisibility::Hidden);
    tokio::time::sleep(minute * 2).await;
    assert_eq!(rig.reads(), 3);
    rig.set(StatsVisibility::Shown);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(rig.reads(), 4, "at once when they open again");
}

#[tokio::test(start_paused = true)]
async fn each_opening_starts_with_the_last_reading_until_the_new_one_ends() {
    let mut rig = WithBackup::start(2);
    rig.next_reading().await;
    // Long enough for that reading to be kept.
    tokio::time::sleep(Duration::from_secs(1)).await;

    rig.set(StatsVisibility::Shown);
    rig.next_reading().await;
    assert_eq!(
        rig.after_a_second().await,
        read_disks(),
        "the first message"
    );
    for _ in 0..6 {
        rig.after_a_second().await;
    }
    // The new reading was given up, and that replaces the kept one.
    assert_eq!(rig.after_a_second().await, hung_disks());

    // The source has to see each change before the clock moves again.
    rig.set(StatsVisibility::Hidden);
    settle().await;
    while rig.messages.try_recv().is_ok() {}
    rig.set(StatsVisibility::Shown);
    settle().await;
    assert_eq!(rig.after_a_second().await, hung_disks(), "kept as well");
    assert_eq!(rig.reads(), 2, "nothing is piled on the hung reading");
}

#[tokio::test(start_paused = true)]
async fn a_backup_disk_that_hangs_leaves_the_stats_coming_and_reads_as_unreadable() {
    let mut rig = WithBackup::start(1);
    rig.set(StatsVisibility::Shown);
    rig.next_reading().await;

    let mut told_by_second = Vec::new();
    for _ in 0..8 {
        told_by_second.push(rig.after_a_second().await);
    }

    assert_eq!(told_by_second.first(), Some(&(None, None)), "not read yet");
    assert_eq!(told_by_second.last(), Some(&hung_disks()));
    assert_eq!(rig.reads(), 1);
}

#[tokio::test(start_paused = true)]
async fn without_a_backup_the_stats_say_nothing_of_one() {
    let mut running = Running::start(DEAD_SERVER, DEAD_SERVER, StatsVisibility::Shown);
    tokio::time::sleep(FIVE_TICKS).await;
    for message in running.received() {
        assert_eq!(told(message), (None, None));
    }
}
