//! The real disks. Everything here blocks, and a dying USB disk can hang any of
//! it. The USB disk itself is never listed, nor anything in it but the copies'
//! own folder: the photos beside are Immich's.

use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use jiff::Timestamp;
use orb_protocol::StorageUsage;
use sysinfo::{DiskRefreshKind, Disks};

use super::{BackupDisks, CopyKind, Entry, Listing, UsbDisk};
use crate::config::BackupConfig;
use crate::features::stats::machine::{storage_refresh, storage_usage};

/// Where `scripts/pi/backup.py` puts the database's copies, under the disk.
const DATABASE_FOLDER: &str = "jarvis/backups";
/// Where it puts the copies of the private files, under the home folder.
const FILES_FOLDER: &str = "jarvis-files-backup";

pub(super) struct SystemDisks {
    disk: PathBuf,
    home: PathBuf,
}

impl SystemDisks {
    pub(super) fn new(config: &BackupConfig) -> Self {
        Self {
            disk: config.disk.clone(),
            home: config.home.clone(),
        }
    }
}

impl BackupDisks for SystemDisks {
    fn usb(&self) -> UsbDisk {
        // As `backup.py` checks it: with the USB disk gone, the folder is on the
        // home disk, and what is in it is no backup.
        let (Ok(disk), Ok(home)) = (fs::metadata(&self.disk), fs::metadata(&self.home)) else {
            return UsbDisk::unreadable();
        };
        if disk.dev() == home.dev() {
            return UsbDisk::unreadable();
        }
        UsbDisk {
            database: list(&self.disk.join(DATABASE_FOLDER), CopyKind::Database),
            space: space_of(&self.disk, home.dev()),
        }
    }

    fn files(&self) -> Listing {
        list(&self.home.join(FILES_FOLDER), CopyKind::Files)
    }
}

/// What is in `folder` that is of the sort a copy of `kind` is: a file for the
/// database, a folder for the files. A folder not there yet has nothing.
fn list(folder: &Path, kind: CopyKind) -> Listing {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Listing::Entries(Vec::new());
        }
        Err(_) => return Listing::Unreadable,
    };
    let mut listed = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            return Listing::Unreadable;
        };
        // No name the backup gives is other than plain text.
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            // Dropped as an old copy while the folder was read.
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => return Listing::Unreadable,
        };
        let is_of_the_sort = match kind {
            CopyKind::Database => metadata.is_file(),
            CopyKind::Files => metadata.is_dir(),
        };
        if is_of_the_sort && let Some(written) = written(&metadata, kind) {
            listed.push(Entry { name, written });
        }
    }
    Listing::Entries(listed)
}

/// When the copy was made. A database copy is a file written then. A copy of the
/// files is a folder to which `rsync -a` gives the times of the folder it
/// copied, so only its change time, which setting those and renaming it set,
/// says when it was made.
fn written(metadata: &fs::Metadata, kind: CopyKind) -> Option<Timestamp> {
    match kind {
        CopyKind::Database => Timestamp::try_from(metadata.modified().ok()?).ok(),
        CopyKind::Files => {
            let nanoseconds = i32::try_from(metadata.ctime_nsec()).ok()?;
            Timestamp::new(metadata.ctime(), nanoseconds).ok()
        }
    }
}

/// The space on the disk `folder` is on, asking no other disk for its figures.
/// `None` rather than the space of the home disk, which is what the mount above
/// would give for a disk of a sort that is not listed.
fn space_of(folder: &Path, home_device: u64) -> Option<StorageUsage> {
    let folder = fs::canonicalize(folder).ok()?;
    let mut disks = Disks::new_with_refreshed_list_specifics(DiskRefreshKind::nothing());
    let disk = disks
        .list_mut()
        .iter_mut()
        .filter(|disk| folder.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().as_os_str().len())?;
    if fs::metadata(disk.mount_point()).ok()?.dev() == home_device {
        return None;
    }
    disk.refresh_specifics(storage_refresh());
    storage_usage(disk.available_space(), disk.total_space())
}

#[cfg(test)]
#[path = "../../../../tests/unit/features/stats/backup_folders_tests.rs"]
mod tests;
