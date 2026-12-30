//! "When was the last backup?", without the model (observability 03): the stats
//! page, and one or two sentences from the copies themselves.

use jiff::{Zoned, civil};
use orb_protocol::PanelName;

use super::Notice;
use crate::features::{
    panel::PanelHandle,
    stats::backup::{BackupReader, BackupReport, CopyDay, CopyReport, NewestCopy},
};

const NOT_SET_UP: &str = "No backup is set up here, sir.";

/// The answer to "when was the last backup".
pub(crate) struct BackupAnswer {
    /// Printed and said.
    pub(crate) said: Notice,
    /// What the terminal is warned of.
    pub(crate) warning: Option<String>,
}

/// Runs `Command::Backup`: opens the stats, where the screen shows the same, and
/// reads the copies anew. Waits at most as long as that reading. No model is
/// involved.
pub(crate) async fn backup(panels: &PanelHandle, reader: Option<&BackupReader>) -> BackupAnswer {
    let Some(reader) = reader else {
        return BackupAnswer {
            said: Notice::Info(NOT_SET_UP.to_owned()),
            warning: None,
        };
    };
    let warning = panels
        .show(PanelName::Stats)
        .await
        .err()
        .map(|error| format!("could not show the stats: {error}"));
    let found = reader.read().await;
    let now = Zoned::now();
    let said = spoken(&BackupReport::of(&found, &now), now.date());
    BackupAnswer {
        said: Notice::Info(said),
        warning,
    }
}

/// One of the two sets of copies, as it is spoken of.
#[derive(Clone, Copy)]
enum Copied {
    Database,
    Files,
}

/// One or two sentences for the ear, with any trouble first.
fn spoken(report: &BackupReport, today: civil::Date) -> String {
    use CopyReport::{Fine, Missing, Old, Unreadable};
    match (report.database, report.files) {
        (Fine(database), Fine(files)) => {
            // The older: both are at least that new.
            let both = if (database.day, database.time) <= (files.day, files.time) {
                database
            } else {
                files
            };
            format!(
                "The last backup was {}, sir. Both copies are fine.",
                when(both, today)
            )
        }
        (Old(database), Old(files)) => format!(
            "Both copies are old, sir. The database was last copied {}, and your files {}.",
            when(database, today),
            when(files, today)
        ),
        (Missing, Missing) => "There is no backup yet, sir.".to_owned(),
        (Unreadable, Unreadable) => "I cannot read either copy of the backup, sir.".to_owned(),
        (database, files) => {
            let mut parts = [(Copied::Database, database), (Copied::Files, files)];
            // Stable, so the database leads where the two are as bad.
            parts.sort_by_key(|&(_, report)| match report {
                Unreadable => 0,
                Missing => 1,
                Old(_) => 2,
                Fine(_) => 3,
            });
            let [(worse, trouble), (other, rest)] = parts;
            format!(
                "{}. {}.",
                sentence(worse, trouble, today, ", sir"),
                sentence(other, rest, today, "")
            )
        }
    }
}

/// What is said of one set of copies, without its full stop. `sir` goes after
/// the first clause.
fn sentence(copied: Copied, report: CopyReport, today: civil::Date, sir: &str) -> String {
    let (of_it, it_was) = match copied {
        Copied::Database => ("the database", "The database was"),
        Copied::Files => ("your files", "Your files were"),
    };
    match report {
        CopyReport::Unreadable => format!("I cannot read the copies of {of_it}{sir}"),
        CopyReport::Missing => format!("There is no copy of {of_it} yet{sir}"),
        CopyReport::Old(newest) => format!(
            "The copy of {of_it} is old{sir}, last made {}",
            when(newest, today)
        ),
        CopyReport::Fine(newest) => format!("{it_was} copied {}{sir}", when(newest, today)),
    }
}

/// "today at 3:30 AM", "on Monday 28 December at 3:30 AM".
fn when(newest: NewestCopy, today: civil::Date) -> String {
    let day = match newest.day_seen_on(today) {
        CopyDay::Today => "today".to_owned(),
        CopyDay::Yesterday => "yesterday".to_owned(),
        CopyDay::Other(day) => format!("on {day}"),
    };
    format!("{day} at {}", newest.clock())
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/backup_tests.rs"]
mod tests;
