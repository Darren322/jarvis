//! The stats Dashboard's data: this Pi's CPU, temperature, RAM and root-disk space, whether
//! llama and BGE on the 16 GB Pi answer their health checks, and when the backup was made.
//!
//! [`StatsSource::run`] pushes one `ToOrb::Stats` every [`STATS_INTERVAL`] while
//! the Dashboard or a built Panel is shown and nothing while neither is. The UI
//! never polls.

pub(crate) mod backup;
pub(crate) mod machine;

use std::time::Duration;

use jiff::Zoned;
use orb_protocol::{BackupStatus, CpuPercent, PanelName, ServiceHealth, StorageUsage, ToOrb};
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
    time::{Instant, MissedTickBehavior},
};

use crate::{
    clients::health::{HealthCheck, HealthStatus},
    features::panel::ShownPanel,
};
use backup::{BackupReader, BackupReport};
use machine::{Machine, MachineReading};

/// Time between two Stats messages while the Dashboard is shown.
pub(crate) const STATS_INTERVAL: Duration = Duration::from_secs(1);
/// Time between two readings of the backup's copies while the stats are shown.
pub(crate) const BACKUP_INTERVAL: Duration = Duration::from_secs(60);

/// Whether a panel that reads the stats is on screen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StatsVisibility {
    Shown,
    Hidden,
}

impl StatsVisibility {
    /// Stats are wanted exactly while the stats panel or a built one shows: a
    /// built Panel's gauges read the same `Stats` messages as the Dashboard
    /// (jarvis-ui 12, G5), whichever parts it has.
    /// Exhaustive on purpose: a new panel must say whether it needs these stats.
    pub(crate) fn of_panel(shown: Option<PanelName>) -> Self {
        match shown {
            Some(PanelName::Stats | PanelName::Built) => Self::Shown,
            Some(
                PanelName::Camera
                | PanelName::Calendar
                | PanelName::Board
                | PanelName::Activity
                | PanelName::Memory
                | PanelName::Alerts
                | PanelName::Conversations
                | PanelName::Search,
            )
            | None => Self::Hidden,
        }
    }
}

/// Mirrors the panel state into `visibility` until the panel state is gone. The
/// panel state publishes what is shown; this is where that becomes "stats are
/// wanted". A change that leaves the answer the same wakes nobody.
pub(crate) async fn mirror_panel(
    mut shown: watch::Receiver<Option<ShownPanel>>,
    visibility: watch::Sender<StatsVisibility>,
) {
    loop {
        let name = shown.borrow_and_update().as_ref().map(ShownPanel::name);
        let wanted = StatsVisibility::of_panel(name);
        visibility.send_if_modified(|current| {
            let changed = *current != wanted;
            *current = wanted;
            changed
        });
        if shown.changed().await.is_err() {
            return;
        }
    }
}

/// One server's last known health, and the check that will refresh it. At most
/// one check is in flight, and none ever blocks a tick: a tick collects a
/// finished check, starts the next, and reports what it knows.
struct Probe {
    check: HealthCheck,
    latest: HealthStatus,
    in_flight: Option<JoinHandle<HealthStatus>>,
}

impl Probe {
    fn new(check: HealthCheck) -> Self {
        Self {
            check,
            // Down until a check says otherwise: nothing has answered yet.
            latest: HealthStatus::Down,
            in_flight: None,
        }
    }

    /// Takes the answer of a finished check (never waits for an unfinished one),
    /// then starts a new check if none is running.
    async fn refresh(&mut self) {
        if let Some(handle) = self.in_flight.take_if(|handle| handle.is_finished()) {
            // A finished handle resolves at once. A panicked check is Down.
            self.latest = handle.await.unwrap_or(HealthStatus::Down);
        }
        if self.in_flight.is_none() {
            let check = self.check.clone();
            self.in_flight = Some(tokio::spawn(async move { check.check().await }));
        }
    }

    /// Abandons a running check (the Dashboard was hidden); `latest` is kept.
    fn stop(&mut self) {
        if let Some(handle) = self.in_flight.take() {
            handle.abort();
        }
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.stop();
    }
}

/// When the backup's copies are read for the Dashboard. The reader keeps what
/// was found, so no tick waits for a disk.
struct BackupProbe {
    reader: BackupReader,
    read_at: Instant,
}

impl BackupProbe {
    fn new(reader: BackupReader) -> Self {
        Self {
            reader,
            read_at: Instant::now(),
        }
    }

    /// Starts a reading and does not wait for it.
    fn read(&mut self) {
        self.read_at = Instant::now();
        self.reader.refresh();
    }

    /// Reads again once [`BACKUP_INTERVAL`] has passed since the last began.
    fn read_if_due(&mut self) {
        if self.read_at.elapsed() >= BACKUP_INTERVAL {
            self.read();
        }
    }

    /// The `backup` and `disk` of a message sent now.
    fn told(&self) -> (Option<BackupStatus>, Option<StorageUsage>) {
        let Some(found) = self.reader.latest() else {
            return (None, None);
        };
        // Judged anew each time: a kept reading grows old, and its "today"
        // becomes "yesterday".
        let now = Zoned::now();
        let status = BackupReport::of(&found, &now).to_wire(now.date());
        (Some(status), found.space)
    }
}

/// Reads this machine and the model servers, and feeds the orb's Dashboard.
pub(crate) struct StatsSource<M> {
    machine: M,
    llama: Probe,
    bge: Probe,
    /// `None` where no backup is set up.
    backup: Option<BackupProbe>,
}

impl<M: Machine> StatsSource<M> {
    pub(crate) fn new(machine: M, llama: HealthCheck, bge: HealthCheck) -> Self {
        Self {
            machine,
            llama: Probe::new(llama),
            bge: Probe::new(bge),
            backup: None,
        }
    }

    /// Tells of the backup too, read when [`Self::run`] starts, when the
    /// Dashboard is shown and every [`BACKUP_INTERVAL`] while it is.
    pub(crate) fn with_backup(mut self, reader: Option<BackupReader>) -> Self {
        self.backup = reader.map(BackupProbe::new);
        self
    }

    /// Runs until `visibility`'s sender is dropped or `to_orb` is closed.
    ///
    /// A full `to_orb` queue drops that reading: the next one is a second away
    /// and a stale one is worth nothing. Every await is safe to drop.
    pub(crate) async fn run(
        mut self,
        mut visibility: watch::Receiver<StatsVisibility>,
        to_orb: mpsc::Sender<ToOrb>,
    ) {
        // So that the first opening already has a reading to show.
        if let Some(backup) = &mut self.backup {
            backup.read();
        }
        loop {
            while *visibility.borrow_and_update() == StatsVisibility::Hidden {
                if visibility.changed().await.is_err() {
                    return;
                }
            }
            if !self.show(&mut visibility, &to_orb).await {
                return;
            }
        }
    }

    /// One stretch of the Dashboard being shown. `false` means stop for good.
    async fn show(
        &mut self,
        visibility: &mut watch::Receiver<StatsVisibility>,
        to_orb: &mpsc::Sender<ToOrb>,
    ) -> bool {
        // Warm-up: CPU usage is a difference between readings, so one taken now
        // (and dropped) makes the first tick's reading cover just the last
        // interval, not the whole time the Dashboard was hidden. Checks start now
        // so the first tick, one interval away, already has answers.
        let _ = self.machine.read().await;
        self.llama.refresh().await;
        self.bge.refresh().await;
        if let Some(backup) = &mut self.backup {
            backup.read();
        }
        let mut ticks = tokio::time::interval_at(Instant::now() + STATS_INTERVAL, STATS_INTERVAL);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let keep_running = loop {
            tokio::select! {
                // Hiding wins over a tick that is due at the same moment.
                biased;
                changed = visibility.changed() => {
                    if changed.is_err() {
                        break false;
                    }
                    if *visibility.borrow_and_update() == StatsVisibility::Hidden {
                        break true;
                    }
                }
                _ = ticks.tick() => {
                    if !self.publish(to_orb).await {
                        break false;
                    }
                }
            }
        };
        self.llama.stop();
        self.bge.stop();
        keep_running
    }

    /// Sends one reading. `false` means the orb side is gone.
    async fn publish(&mut self, to_orb: &mpsc::Sender<ToOrb>) -> bool {
        self.llama.refresh().await;
        self.bge.refresh().await;
        if let Some(backup) = &mut self.backup {
            backup.read_if_due();
        }
        // A failed reading skips this tick; a made-up one would be shown as fact.
        let Ok(reading) = self.machine.read().await else {
            return true;
        };
        let (backup, disk) = self.backup.as_ref().map_or((None, None), BackupProbe::told);
        let message = stats_message(reading, self.llama.latest, self.bge.latest, backup, disk);
        !matches!(
            to_orb.try_send(message),
            Err(mpsc::error::TrySendError::Closed(_))
        )
    }
}

/// Makes a raw reading valid for the wire: CPU within 0 to 100, no temperature
/// instead of a bad one, storage only when read, RAM used never above RAM total.
fn stats_message(
    reading: MachineReading,
    llama: HealthStatus,
    bge: HealthStatus,
    backup: Option<BackupStatus>,
    disk: Option<StorageUsage>,
) -> ToOrb {
    ToOrb::Stats {
        cpu_percent: CpuPercent::clamped(reading.cpu_percent),
        temperature_c: reading.temperature_c.filter(|celsius| celsius.is_finite()),
        ram_used_bytes: reading.ram_used_bytes.min(reading.ram_total_bytes),
        ram_total_bytes: reading.ram_total_bytes,
        storage: reading.storage,
        llama: service_health(llama),
        bge: service_health(bge),
        backup,
        disk,
    }
}

fn service_health(status: HealthStatus) -> ServiceHealth {
    match status {
        HealthStatus::Up => ServiceHealth::Up,
        HealthStatus::Down => ServiceHealth::Down,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/stats/stats_tests.rs"]
mod tests;
