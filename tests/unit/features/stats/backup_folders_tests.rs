//! The real reading, on temporary folders.

use std::{
    fs::{self, File},
    os::unix::fs::MetadataExt,
    time::{Duration, SystemTime},
};

use jiff::Zoned;
use tempfile::{TempDir, tempdir};

use super::*;
use crate::features::stats::backup::{CopyReport, report::judge};

/// Longer ago than a copy stays fine.
const TWO_DAYS: Duration = Duration::from_secs(48 * 60 * 60);
/// A device that is not the one temporary folders are on, on macOS and Linux.
const ANOTHER_DISK: &str = "/dev";

fn folder() -> TempDir {
    tempdir().expect("a temporary folder")
}

fn set_modified(path: &Path, ago: Duration) {
    File::open(path)
        .expect("opens")
        .set_modified(SystemTime::now() - ago)
        .expect("the time is set");
}

fn names(listing: &Listing) -> Vec<&str> {
    let Listing::Entries(entries) = listing else {
        panic!("expected a readable folder: {listing:?}");
    };
    let mut names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    names.sort_unstable();
    names
}

fn device(path: &str) -> u64 {
    fs::metadata(path).expect("reads").dev()
}

fn disks(disk: &Path, home: &Path) -> SystemDisks {
    SystemDisks {
        disk: disk.to_owned(),
        home: home.to_owned(),
    }
}

#[test]
fn a_folder_on_the_same_disk_as_the_home_folder_is_not_the_backup() {
    // With the USB disk unplugged, its folder may still be there on the SSD.
    let (disk, home) = (folder(), folder());
    let backups = disk.path().join(DATABASE_FOLDER);
    fs::create_dir_all(&backups).expect("creates");
    File::create(backups.join("jarvis-2026-12-30.sqlite3")).expect("creates");

    for disk in [disk.path(), &disk.path().join("not there")] {
        let found = disks(disk, home.path()).usb();
        assert_eq!(found.database, Listing::Unreadable, "{disk:?}");
        assert_eq!(found.space, None, "the SSD's space is not the disk's");
    }
}

#[test]
fn another_disk_with_no_folder_yet_has_no_copy() {
    let home = folder();
    let found = disks(Path::new(ANOTHER_DISK), home.path()).usb();
    assert_eq!(found.database, Listing::Entries(vec![]));
}

#[test]
fn space_is_that_of_the_disk_the_folder_is_on() {
    let dir = folder();
    let other = device(ANOTHER_DISK);
    let space = space_of(dir.path(), other).expect("the disk of a temporary folder");
    assert!(space.total_bytes > 0 && space.available_bytes <= space.total_bytes);
    assert_eq!(space_of(&dir.path().join("not there"), other), None);
    // Never the home disk's figures.
    assert_eq!(space_of(Path::new("/"), device("/")), None);
}

#[test]
fn a_database_copy_is_a_file_and_a_copy_of_the_files_is_a_folder() {
    let dir = folder();
    File::create(dir.path().join("jarvis-2026-12-30.sqlite3")).expect("creates");
    File::create(dir.path().join("database.part")).expect("creates");
    fs::create_dir(dir.path().join("2026-12-30")).expect("creates");

    let database = list(dir.path(), CopyKind::Database);
    assert_eq!(
        names(&database),
        ["database.part", "jarvis-2026-12-30.sqlite3"]
    );
    assert_eq!(names(&list(dir.path(), CopyKind::Files)), ["2026-12-30"]);
}

#[test]
fn a_folder_that_is_not_there_has_no_copy_and_one_that_cannot_be_read_is_unreadable() {
    let dir = folder();
    let file = dir.path().join("file");
    File::create(&file).expect("creates");
    for kind in [CopyKind::Database, CopyKind::Files] {
        assert_eq!(
            list(&dir.path().join("not there"), kind),
            Listing::Entries(vec![])
        );
        assert_eq!(list(&file, kind), Listing::Unreadable);
    }
}

#[test]
fn a_database_copy_was_written_when_its_file_was() {
    let dir = folder();
    let copy = dir.path().join("jarvis-2026-12-30.sqlite3");
    File::create(&copy).expect("creates");
    set_modified(&copy, TWO_DAYS);
    let listed = list(dir.path(), CopyKind::Database);
    let report = judge(CopyKind::Database, &listed, &Zoned::now());
    assert!(matches!(report, CopyReport::Old(_)), "{report:?}");
}

/// `rsync -a` gives the copy's folder the times of the folder it copied, which
/// may not have changed for weeks.
#[test]
fn a_copy_of_the_files_was_written_when_it_was_made_not_when_the_files_changed() {
    let dir = folder();
    let copy = dir.path().join("2026-12-30");
    fs::create_dir(&copy).expect("creates");
    set_modified(&copy, TWO_DAYS * 30);
    let listed = list(dir.path(), CopyKind::Files);
    let report = judge(CopyKind::Files, &listed, &Zoned::now());
    assert!(matches!(report, CopyReport::Fine(_)), "{report:?}");
}
