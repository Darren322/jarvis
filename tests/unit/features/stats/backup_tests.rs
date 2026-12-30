use std::time::Duration;

use jiff::{Zoned, civil::date, civil::time};
use orb_protocol::{BackupCopies, BackupStatus, MAX_BACKUP_LAST_CHARS};

use super::{report::judge, *};

/// The morning of 30 December 2026, in a zone of its own so that no test depends
/// on the machine's.
fn now() -> Zoned {
    "2026-12-30T09:00:00+08:00[+08:00]"
        .parse()
        .expect("a fixed moment")
}

/// An entry written at `local`, a wall time in the zone of [`now`].
fn entry(name: &str, local: &str) -> Entry {
    let at: Zoned = format!("{local}+08:00[+08:00]")
        .parse()
        .expect("a fixed moment");
    Entry {
        name: name.to_owned(),
        written: at.timestamp(),
    }
}

/// A database copy named for `day` and written `age` before [`now`].
fn aged(age: Duration) -> Entry {
    Entry {
        name: "jarvis-2026-12-29.sqlite3".to_owned(),
        written: now().timestamp() - age,
    }
}

/// A database copy written `ahead` of [`now`].
fn ahead(ahead: Duration) -> Entry {
    Entry {
        name: "jarvis-2026-12-30.sqlite3".to_owned(),
        written: now().timestamp() + ahead,
    }
}

const HOUR: Duration = Duration::from_secs(60 * 60);
const SECOND: Duration = Duration::from_secs(1);

/// The state alone, as one word.
fn word(report: CopyReport) -> &'static str {
    match report {
        CopyReport::Fine(_) => "fine",
        CopyReport::Old(_) => "old",
        CopyReport::Missing => "none",
        CopyReport::Unreadable => "unreadable",
    }
}

#[test]
fn a_copy_is_fine_for_26_hours_from_when_it_was_written() {
    let cases = [
        (vec![aged(Duration::ZERO)], "fine"),
        (vec![aged(26 * HOUR)], "fine"),
        (vec![aged(26 * HOUR + SECOND)], "old"),
        // The newest decides, wherever it is listed.
        (vec![aged(50 * HOUR), aged(HOUR), aged(74 * HOUR)], "fine"),
        (vec![], "none"),
    ];
    for (entries, expected) in cases {
        let listed = Listing::Entries(entries);
        let report = judge(CopyKind::Database, &listed, &now());
        assert_eq!(word(report), expected, "{listed:?}");
    }
    let gone = judge(CopyKind::Database, &Listing::Unreadable, &now());
    assert_eq!(gone, CopyReport::Unreadable);
}

#[test]
fn a_copy_written_after_now_never_reads_as_fine_for_ever() {
    // A clock set back by five minutes, and not a second more.
    let slack = Duration::from_secs(5 * 60);
    let cases = [
        (vec![ahead(slack)], "fine"),
        (vec![ahead(slack + SECOND)], "old"),
        (vec![ahead(1000 * HOUR)], "old"),
        // A copy from a sound clock decides over one from a wrong clock.
        (vec![ahead(1000 * HOUR), aged(HOUR)], "fine"),
        (vec![ahead(1000 * HOUR), aged(27 * HOUR)], "old"),
    ];
    for (entries, expected) in cases {
        let listed = Listing::Entries(entries);
        let report = judge(CopyKind::Database, &listed, &now());
        assert_eq!(word(report), expected, "{listed:?}");
    }
}

#[test]
fn only_the_names_the_backup_gives_count() {
    // (kind, name, whether it is a copy)
    let cases = [
        (CopyKind::Database, "jarvis-2026-12-30.sqlite3", true),
        (CopyKind::Database, "database.part", false),
        (CopyKind::Database, "jarvis-2026-12-30.sqlite3.part", false),
        (CopyKind::Database, "jarvis-2026-12-30.sqlite3-wal", false),
        (CopyKind::Database, "Jarvis-2026-12-30.sqlite3", false),
        (CopyKind::Database, "jarvis-2026-12-30.db", false),
        (CopyKind::Database, "jarvis-2026-13-01.sqlite3", false),
        (CopyKind::Database, "jarvis-2026-1-30.sqlite3", false),
        (CopyKind::Database, "jarvis-20261230.sqlite3", false),
        (CopyKind::Database, "2026-12-30", false),
        (CopyKind::Files, "2026-12-30", true),
        (CopyKind::Files, "files.part", false),
        (CopyKind::Files, "2026-12-30.part", false),
        (CopyKind::Files, "2026-02-30", false),
        (CopyKind::Files, "2026-12-3", false),
        (CopyKind::Files, "+002026-12-30", false),
        (CopyKind::Files, "2026-12-30T00", false),
        (CopyKind::Files, "notes", false),
    ];
    for (kind, name, counts) in cases {
        let listed = Listing::Entries(vec![entry(name, "2026-12-30T03:30:00")]);
        let expected = if counts { "fine" } else { "none" };
        let report = judge(kind, &listed, &now());
        assert_eq!(word(report), expected, "{kind:?} {name}");
    }
}

#[test]
fn the_newest_copy_has_the_day_of_its_name_and_the_time_it_was_written() {
    let listed = Listing::Entries(vec![
        entry("2026-12-28", "2026-12-28T03:30:00"),
        // Begun before midnight and written after it.
        entry("2026-12-29", "2026-12-30T00:01:00"),
        entry("files.part", "2026-12-30T08:00:00"),
    ]);
    assert_eq!(
        judge(CopyKind::Files, &listed, &now()),
        CopyReport::Fine(NewestCopy {
            day: date(2026, 12, 29),
            time: time(0, 1, 0, 0),
            copies: 2,
        })
    );
}

#[test]
fn at_most_30_copies_are_counted() {
    // The newest is in place a moment before the oldest is dropped.
    for (there, counted) in [(29, 29), (30, 30), (31, 30), (400, 30)] {
        let entries = (0..there)
            .map(|_| entry("2026-12-30", "2026-12-30T03:30:00"))
            .collect();
        let CopyReport::Fine(newest) = judge(CopyKind::Files, &Listing::Entries(entries), &now())
        else {
            panic!("expected a fine copy");
        };
        assert_eq!(newest.copies, counted, "{there} there");
    }
}

#[test]
fn the_screen_names_today_yesterday_and_older_days() {
    let cases = [
        ("2026-12-30", "Today, 3:30 AM"),
        ("2026-12-29", "Yesterday, 3:30 AM"),
        ("2026-12-28", "Monday 28 December, 3:30 AM"),
        // The longest day and time a name and a clock can give.
        ("2026-09-30", "Wednesday 30 September, 3:30 AM"),
    ];
    for (day, expected) in cases {
        let found = Found {
            database: Listing::Unreadable,
            files: Listing::Entries(vec![entry(day, "2026-12-30T03:30:00")]),
            space: None,
        };
        let status = BackupReport::of(&found, &now()).to_wire(now().date());
        assert_eq!(status.database, BackupCopies::Unreadable {});
        assert_eq!(
            status.files,
            BackupCopies::Fine {
                last: expected.to_owned(),
                copies: 1
            },
            "{day}"
        );
        assert!(expected.chars().count() <= MAX_BACKUP_LAST_CHARS);
    }
    let none = Found {
        database: Listing::Entries(vec![]),
        files: Listing::Entries(vec![entry("2026-12-27", "2026-12-27T15:05:00")]),
        space: None,
    };
    assert_eq!(
        BackupReport::of(&none, &now()).to_wire(now().date()),
        BackupStatus {
            database: BackupCopies::Missing { copies: 0 },
            files: BackupCopies::Old {
                last: "Sunday 27 December, 3:05 PM".to_owned(),
                copies: 1
            },
        }
    );
}

/// A reading is kept between openings of the stats, and judged for each message.
#[test]
fn a_kept_reading_is_judged_anew_and_never_says_today_of_yesterday() {
    let found = Found {
        database: Listing::Entries(vec![entry(
            "jarvis-2026-12-30.sqlite3",
            "2026-12-30T03:30:00",
        )]),
        files: Listing::Unreadable,
        space: None,
    };
    let seen_after = |later: Duration| {
        let at = now()
            .checked_add(later)
            .expect("a moment within the calendar");
        BackupReport::of(&found, &at).to_wire(at.date()).database
    };
    let last = |day: &str| format!("{day}, 3:30 AM");
    assert_eq!(
        seen_after(Duration::ZERO),
        BackupCopies::Fine {
            last: last("Today"),
            copies: 1
        }
    );
    assert_eq!(
        seen_after(18 * HOUR),
        BackupCopies::Fine {
            last: last("Yesterday"),
            copies: 1
        }
    );
    assert_eq!(
        seen_after(24 * HOUR),
        BackupCopies::Old {
            last: last("Yesterday"),
            copies: 1
        }
    );
}
