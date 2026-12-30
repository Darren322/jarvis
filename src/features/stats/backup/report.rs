//! What the copies show: the pure half of the backup reading. The names are
//! those `scripts/pi/backup.py` gives; nothing else counts.

use std::time::Duration;

use jiff::{Timestamp, Zoned, civil};
use orb_protocol::{BackupCopies, BackupStatus, MAX_BACKUP_COPIES};

use super::{Found, Listing};

/// A copy is fine until this long after it was written: a night and two hours.
pub(crate) const BACKUP_FRESH_FOR: Duration = Duration::from_secs(26 * 60 * 60);
/// How far ahead of now a copy may be written and still count as written: a
/// clock that was set back a little. One further ahead is from a clock that was
/// wrong, and would read as fine for ever.
pub(crate) const BACKUP_CLOCK_SLACK: Duration = Duration::from_secs(5 * 60);

const DAY_FORMAT: &str = "%A %-d %B";
const TIME_FORMAT: &str = "%-I:%M %p";

/// Which of the two sets of copies.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CopyKind {
    /// `jarvis-YYYY-MM-DD.sqlite3` on the other disk.
    Database,
    /// The folders `YYYY-MM-DD` in the home folder.
    Files,
}

/// What is known of one set of copies.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CopyReport {
    Fine(NewestCopy),
    Old(NewestCopy),
    /// No copy yet.
    Missing,
    Unreadable,
}

/// The newest copy, and how many there are.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct NewestCopy {
    /// The day in its name.
    pub(crate) day: civil::Date,
    /// The local time it was written.
    pub(crate) time: civil::Time,
    /// From 1 to [`MAX_BACKUP_COPIES`].
    pub(crate) copies: u8,
}

/// Both sets of copies, judged at one moment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BackupReport {
    pub(crate) database: CopyReport,
    pub(crate) files: CopyReport,
}

/// Judges the copies of `kind` among what was `listed`, as seen at `now`.
///
/// The newest is the one written last among those not written after `now`
/// (beyond [`BACKUP_CLOCK_SLACK`]). A copy from a clock that was ahead says
/// nothing about this night, so where there is no other it is [`CopyReport::Old`].
pub(crate) fn judge(kind: CopyKind, listed: &Listing, now: &Zoned) -> CopyReport {
    let Listing::Entries(entries) = listed else {
        return CopyReport::Unreadable;
    };
    let copies: Vec<(civil::Date, Timestamp)> = entries
        .iter()
        .filter_map(|entry| Some((kind.day_of(&entry.name)?, entry.written)))
        .collect();
    let latest = now.timestamp() + BACKUP_CLOCK_SLACK;
    let newest = copies
        .iter()
        .copied()
        .max_by_key(|&(day, written)| (written <= latest, written, day));
    let Some((day, written)) = newest else {
        return CopyReport::Missing;
    };
    let counted =
        u8::try_from(copies.len()).map_or(MAX_BACKUP_COPIES, |count| count.min(MAX_BACKUP_COPIES));
    let newest = NewestCopy {
        day,
        time: written.to_zoned(now.time_zone().clone()).time(),
        copies: counted,
    };
    if written <= latest && written >= now.timestamp() - BACKUP_FRESH_FOR {
        CopyReport::Fine(newest)
    } else {
        CopyReport::Old(newest)
    }
}

impl CopyKind {
    /// The day `name` is a copy of, if it is a name the backup gives.
    fn day_of(self, name: &str) -> Option<civil::Date> {
        let day = match self {
            Self::Database => name.strip_prefix("jarvis-")?.strip_suffix(".sqlite3")?,
            Self::Files => name,
        };
        // Parsing alone also takes other forms of a date, and a time after one.
        let is_shaped = day.len() == 10
            && day.bytes().enumerate().all(|(at, byte)| match at {
                4 | 7 => byte == b'-',
                _ => byte.is_ascii_digit(),
            });
        is_shaped.then(|| day.parse().ok()).flatten()
    }
}

/// A copy's day as said of it: "Today", "Yesterday" or "Monday 28 December".
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum CopyDay {
    Today,
    Yesterday,
    Other(String),
}

impl NewestCopy {
    pub(crate) fn day_seen_on(&self, today: civil::Date) -> CopyDay {
        if self.day == today {
            CopyDay::Today
        } else if self.day.tomorrow().is_ok_and(|next| next == today) {
            CopyDay::Yesterday
        } else {
            CopyDay::Other(self.day.strftime(DAY_FORMAT).to_string())
        }
    }

    /// "3:30 AM".
    pub(crate) fn clock(&self) -> String {
        self.time.strftime(TIME_FORMAT).to_string()
    }

    /// The `last` of the screen: "Today, 3:30 AM".
    fn on_screen(&self, today: civil::Date) -> String {
        let day = match self.day_seen_on(today) {
            CopyDay::Today => "Today".to_owned(),
            CopyDay::Yesterday => "Yesterday".to_owned(),
            CopyDay::Other(day) => day,
        };
        format!("{day}, {}", self.clock())
    }
}

impl CopyReport {
    fn to_wire(self, today: civil::Date) -> BackupCopies {
        match self {
            Self::Fine(newest) => BackupCopies::Fine {
                last: newest.on_screen(today),
                copies: newest.copies,
            },
            Self::Old(newest) => BackupCopies::Old {
                last: newest.on_screen(today),
                copies: newest.copies,
            },
            Self::Missing => BackupCopies::Missing { copies: 0 },
            Self::Unreadable => BackupCopies::Unreadable {},
        }
    }
}

impl BackupReport {
    pub(crate) fn of(found: &Found, now: &Zoned) -> Self {
        Self {
            database: judge(CopyKind::Database, &found.database, now),
            files: judge(CopyKind::Files, &found.files, now),
        }
    }

    /// The `backup` of a `stats` message, its days named as seen on `today`.
    pub(crate) fn to_wire(self, today: civil::Date) -> BackupStatus {
        BackupStatus {
            database: self.database.to_wire(today),
            files: self.files.to_wire(today),
        }
    }
}
