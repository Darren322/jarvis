//! The nightly copies `scripts/pi/backup.py` makes (observability 03): whether
//! they really happened, read from the copies themselves.

mod folders;
mod report;

use std::{sync::Arc, time::Duration};

use jiff::Timestamp;
use orb_protocol::StorageUsage;
use tokio::sync::{Semaphore, watch};

use crate::config::BackupConfig;
use folders::SystemDisks;
pub(crate) use report::{BackupReport, CopyDay, CopyKind, CopyReport, NewestCopy};

/// One thing in a folder of copies: its name and when it was written.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) written: Timestamp,
}

/// A folder of copies, as far as it could be read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Listing {
    /// The disk is gone, or the folder cannot be read.
    Unreadable,
    Entries(Vec<Entry>),
}

/// What one reading of the two disks found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Found {
    pub(crate) database: Listing,
    pub(crate) files: Listing,
    /// The space on the other disk; `None` when it cannot be read.
    pub(crate) space: Option<StorageUsage>,
}

/// What a reading of the USB disk found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct UsbDisk {
    pub(crate) database: Listing,
    pub(crate) space: Option<StorageUsage>,
}

impl UsbDisk {
    fn unreadable() -> Self {
        Self {
            database: Listing::Unreadable,
            space: None,
        }
    }
}

/// The most either disk's reading is waited for, its turn included. A dying USB
/// disk can hang one for good.
pub(crate) const BACKUP_READ_TIMEOUT: Duration = Duration::from_secs(5);

/// The two places the copies are in. Both calls block, and either may never
/// return.
pub(crate) trait BackupDisks: Send + Sync + 'static {
    fn usb(&self) -> UsbDisk;
    fn files(&self) -> Listing;
}

/// The one reader of the copies, shared by the stats page and the question. Each
/// disk is read at most once at a time, off the async threads: a reading that
/// hangs keeps its turn until it ends, so none is piled upon it.
#[derive(Clone)]
pub(crate) struct BackupReader {
    disks: Arc<dyn BackupDisks>,
    usb_turn: Arc<Semaphore>,
    files_turn: Arc<Semaphore>,
    /// The newest reading that has ended: what was found, to be judged when it
    /// is told. `None` until the first ends.
    latest: watch::Sender<Option<Found>>,
}

impl BackupReader {
    pub(crate) fn new(disks: impl BackupDisks) -> Self {
        Self {
            disks: Arc::new(disks),
            usb_turn: Arc::new(Semaphore::new(1)),
            files_turn: Arc::new(Semaphore::new(1)),
            latest: watch::Sender::new(None),
        }
    }

    /// The reader of the real disks. It touches neither until it is asked.
    pub(crate) fn open(config: &BackupConfig) -> Self {
        Self::new(SystemDisks::new(config))
    }

    /// The newest reading that has ended, whoever asked for it.
    pub(crate) fn latest(&self) -> Option<Found> {
        self.latest.borrow().clone()
    }

    /// Reads on a task of its own, so that [`Self::latest`] is newer once it
    /// ends. Must be called inside the runtime.
    pub(crate) fn refresh(&self) {
        let reader = self.clone();
        tokio::spawn(async move { reader.read().await });
    }

    /// Reads both places and keeps what it found. One that does not answer
    /// within [`BACKUP_READ_TIMEOUT`] is unreadable. Safe to drop at any
    /// `.await`: nothing is then kept.
    pub(crate) async fn read(&self) -> Found {
        // One after the other, so that the files' copies, on the home disk, are
        // read before the USB disk can hang.
        let disks = Arc::clone(&self.disks);
        let files = in_turn(&self.files_turn, move || disks.files()).await;
        let disks = Arc::clone(&self.disks);
        let usb = in_turn(&self.usb_turn, move || disks.usb()).await;
        let usb = usb.unwrap_or_else(UsbDisk::unreadable);
        let found = Found {
            database: usb.database,
            files: files.unwrap_or(Listing::Unreadable),
            space: usb.space,
        };
        self.latest.send_replace(Some(found.clone()));
        found
    }
}

/// Runs `read` on a blocking thread once `turn` is free. `None` when that took
/// over [`BACKUP_READ_TIMEOUT`] or the reading panicked. The thread keeps the
/// turn until `read` returns, whether or not anybody still waits.
async fn in_turn<T: Send + 'static>(
    turn: &Arc<Semaphore>,
    read: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let turn = Arc::clone(turn);
    let reading = async move {
        // Never closed, so this only waits.
        let permit = turn.acquire_owned().await.ok()?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            read()
        })
        .await
        .ok()
    };
    tokio::time::timeout(BACKUP_READ_TIMEOUT, reading)
        .await
        .ok()
        .flatten()
}

#[cfg(test)]
#[path = "../../../../tests/unit/features/stats/backup_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/unit/features/stats/backup_reader_tests.rs"]
mod reader_tests;
