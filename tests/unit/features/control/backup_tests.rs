use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use jiff::civil::{date, time};
use orb_protocol::{FromOrb, PanelName, ToOrb};
use tokio::sync::{mpsc, watch};

use super::*;
use crate::features::{
    panel::{PANEL_TIMEOUT, channel},
    stats::backup::{BackupDisks, Listing, NewestCopy, UsbDisk},
};
use crate::interfaces::orb::OrbHandle;

/// Wednesday.
const TODAY: (i16, i8, i8) = (2026, 12, 30);

fn copy(day: i8, hour: i8) -> NewestCopy {
    NewestCopy {
        day: date(2026, 12, day),
        time: time(hour, 30, 0, 0),
        copies: 12,
    }
}

fn said(database: CopyReport, files: CopyReport) -> String {
    let (year, month, day) = TODAY;
    spoken(&BackupReport { database, files }, date(year, month, day))
}

#[test]
fn what_is_said_is_short_and_has_the_trouble_first() {
    use CopyReport::{Fine, Missing, Old, Unreadable};
    let today = copy(30, 3);
    let yesterday = copy(29, 3);
    let monday = copy(28, 3);
    let cases = [
        (
            Fine(today),
            Fine(today),
            "The last backup was today at 3:30 AM, sir. Both copies are fine.",
        ),
        // Where the two differ, the older one: both are at least that new.
        (
            Fine(today),
            Fine(yesterday),
            "The last backup was yesterday at 3:30 AM, sir. Both copies are fine.",
        ),
        (
            Fine(copy(30, 1)),
            Fine(today),
            "The last backup was today at 1:30 AM, sir. Both copies are fine.",
        ),
        (
            Old(monday),
            Old(yesterday),
            "Both copies are old, sir. The database was last copied on Monday 28 December at \
             3:30 AM, and your files yesterday at 3:30 AM.",
        ),
        (Missing, Missing, "There is no backup yet, sir."),
        (
            Unreadable,
            Unreadable,
            "I cannot read either copy of the backup, sir.",
        ),
        (
            Old(monday),
            Fine(today),
            "The copy of the database is old, sir, last made on Monday 28 December at 3:30 AM. \
             Your files were copied today at 3:30 AM.",
        ),
        (
            Fine(today),
            Old(monday),
            "The copy of your files is old, sir, last made on Monday 28 December at 3:30 AM. \
             The database was copied today at 3:30 AM.",
        ),
        (
            Missing,
            Fine(today),
            "There is no copy of the database yet, sir. Your files were copied today at 3:30 AM.",
        ),
        (
            Fine(today),
            Missing,
            "There is no copy of your files yet, sir. The database was copied today at 3:30 AM.",
        ),
        (
            Unreadable,
            Fine(today),
            "I cannot read the copies of the database, sir. Your files were copied today at \
             3:30 AM.",
        ),
        (
            Fine(today),
            Unreadable,
            "I cannot read the copies of your files, sir. The database was copied today at \
             3:30 AM.",
        ),
        // Two troubles: unreadable, then none, then old.
        (
            Old(monday),
            Unreadable,
            "I cannot read the copies of your files, sir. The copy of the database is old, last \
             made on Monday 28 December at 3:30 AM.",
        ),
        (
            Old(monday),
            Missing,
            "There is no copy of your files yet, sir. The copy of the database is old, last made \
             on Monday 28 December at 3:30 AM.",
        ),
        (
            Unreadable,
            Missing,
            "I cannot read the copies of the database, sir. There is no copy of your files yet.",
        ),
        (
            Missing,
            Old(yesterday),
            "There is no copy of the database yet, sir. The copy of your files is old, last made \
             yesterday at 3:30 AM.",
        ),
    ];
    for (database, files, expected) in cases {
        assert_eq!(said(database, files), expected, "{database:?} {files:?}");
    }
}

/// Disks with no copy of the database and files that cannot be read.
struct Counted(Arc<AtomicUsize>);

impl BackupDisks for Counted {
    fn usb(&self) -> UsbDisk {
        self.0.fetch_add(1, Ordering::SeqCst);
        UsbDisk {
            database: Listing::Entries(vec![]),
            space: None,
        }
    }

    fn files(&self) -> Listing {
        Listing::Unreadable
    }
}

const ANSWER: &str =
    "I cannot read the copies of your files, sir. There is no copy of the database yet.";

#[tokio::test]
async fn asking_opens_the_stats_and_says_what_a_new_reading_found() {
    let (panels, inbox) = channel();
    let (to_orb, mut shown_to_orb) = mpsc::channel(16);
    let (_events, from_orb) = mpsc::channel::<FromOrb>(16);
    let orb = OrbHandle {
        to_orb,
        from_orb,
        screens: watch::channel(1).1,
    };
    tokio::spawn(async move { match inbox.run(Some(orb), PANEL_TIMEOUT).await {} });
    let reads = Arc::new(AtomicUsize::new(0));
    let reader = BackupReader::new(Counted(Arc::clone(&reads)));

    let answer = backup(&panels, Some(&reader)).await;

    assert_eq!(answer.said, Notice::Info(ANSWER.to_owned()));
    assert_eq!(answer.warning, None);
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert_eq!(
        shown_to_orb.recv().await,
        Some(ToOrb::ShowPanel {
            panel: PanelName::Stats
        })
    );
}

#[tokio::test]
async fn with_no_screen_it_is_only_said() {
    let (panels, inbox) = channel();
    tokio::spawn(async move { match inbox.run(None, PANEL_TIMEOUT).await {} });
    let reader = BackupReader::new(Counted(Arc::default()));

    let answer = backup(&panels, Some(&reader)).await;

    assert_eq!(answer.said, Notice::Info(ANSWER.to_owned()));
    assert_eq!(answer.warning, None);
}

#[tokio::test]
async fn without_the_setting_he_says_so_and_opens_nothing() {
    let (panels, _inbox) = channel();

    let answer = backup(&panels, None).await;

    assert_eq!(
        answer.said,
        Notice::Info("No backup is set up here, sir.".to_owned())
    );
    // The panel service is not running: nothing was asked of it.
    assert_eq!(answer.warning, None);
}

#[tokio::test]
async fn a_page_that_cannot_open_is_warned_of_and_the_answer_still_said() {
    let (panels, inbox) = channel();
    drop(inbox);
    let reader = BackupReader::new(Counted(Arc::default()));

    let answer = backup(&panels, Some(&reader)).await;

    assert_eq!(answer.said, Notice::Info(ANSWER.to_owned()));
    assert!(answer.warning.is_some());
}
