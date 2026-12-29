//! The work board (work-board 01): the ticket files as cards in three columns.
//! Nothing here writes, and nothing asks the model.

mod columns;
mod parse;
mod text;

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use jiff::{Timestamp, tz::TimeZone};
use orb_protocol::BoardPanel;
use thiserror::Error;
use tokio::task::{JoinError, spawn_blocking};

use self::{
    columns::{Epic, TicketFile, as_of, sort},
    parse::TicketError,
};

/// What reading the board's directory gave.
pub(crate) struct BoardRead {
    /// `None` when there is no ticket to show: no directory, or no ticket file
    /// in it that could be read.
    pub(crate) panel: Option<BoardPanel>,
    /// The files that were left out, in the order of the board.
    pub(crate) unread: Vec<Unread>,
}

/// A file or directory the board had to leave out.
pub(crate) struct Unread {
    pub(crate) path: PathBuf,
    pub(crate) reason: UnreadReason,
}

#[derive(Debug, Error)]
pub(crate) enum UnreadReason {
    #[error("it could not be read")]
    Io(#[source] io::Error),
    #[error(transparent)]
    Ticket(#[from] TicketError),
}

/// Reads `<dir>/<epic>/spec.md` and `<dir>/<epic>/issues/*.md` and sorts them
/// into the board. It reads the files anew each time, off the async threads, and
/// fails only when that work did not finish.
pub(crate) async fn read(dir: PathBuf) -> Result<BoardRead, JoinError> {
    spawn_blocking(move || read_files(&dir)).await
}

/// What has been read so far.
#[derive(Default)]
struct Reader {
    unread: Vec<Unread>,
    /// When the newest of the files read was changed.
    newest: Option<SystemTime>,
}

impl Reader {
    /// The text of the file at `path`, noting when it changed.
    fn text(&mut self, path: &Path) -> io::Result<String> {
        let text = fs::read_to_string(path)?;
        let changed = fs::metadata(path).and_then(|metadata| metadata.modified());
        self.newest = self.newest.max(changed.ok());
        Ok(text)
    }

    fn leave_out(&mut self, path: PathBuf, reason: UnreadReason) {
        self.unread.push(Unread { path, reason });
    }

    /// What `dir` holds, by name. A directory that is not there holds nothing.
    fn entries(&mut self, dir: &Path) -> Vec<PathBuf> {
        let listed = fs::read_dir(dir).and_then(|entries| {
            entries
                .map(|entry| entry.map(|entry| entry.path()))
                .collect::<io::Result<Vec<_>>>()
        });
        match listed {
            Ok(mut paths) => {
                paths.sort();
                paths
            }
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    self.leave_out(dir.to_owned(), UnreadReason::Io(error));
                }
                Vec::new()
            }
        }
    }

    /// The spec and the tickets of the directory `path`.
    fn epic(&mut self, path: &Path) -> Epic {
        let spec_path = path.join("spec.md");
        let spec = match self.text(&spec_path) {
            Ok(text) => parse::spec(&text),
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    self.leave_out(spec_path, UnreadReason::Io(error));
                }
                parse::Spec::default()
            }
        };
        let files: Vec<PathBuf> = self
            .entries(&path.join("issues"))
            .into_iter()
            .filter(|file| is_ticket_file(file))
            .collect();
        let has_ticket_files = !files.is_empty();
        let mut tickets = Vec::with_capacity(files.len());
        for file in files {
            let ticket = match self.text(&file) {
                Ok(text) => parse::ticket(&text).map_err(UnreadReason::from),
                Err(error) => Err(UnreadReason::Io(error)),
            };
            match ticket {
                Ok(ticket) => tickets.push(TicketFile {
                    name: name_of(file.file_stem()),
                    ticket,
                }),
                Err(reason) => self.leave_out(file, reason),
            }
        }
        Epic {
            slug: name_of(path.file_name()),
            spec,
            tickets,
            has_ticket_files,
        }
    }
}

/// A `.md` file that is not hidden, as `issues/*.md` reads: a copy from a Mac can
/// leave `._` files beside the tickets.
fn is_ticket_file(path: &Path) -> bool {
    path.is_file()
        && path.extension().is_some_and(|extension| extension == "md")
        && !name_of(path.file_name()).starts_with('.')
}

fn name_of(name: Option<&std::ffi::OsStr>) -> String {
    name.unwrap_or_default().to_string_lossy().into_owned()
}

fn read_files(dir: &Path) -> BoardRead {
    let mut reader = Reader::default();
    let epics: Vec<Epic> = reader
        .entries(dir)
        .into_iter()
        .filter(|path| path.is_dir())
        .map(|path| reader.epic(&path))
        .collect();
    let has_ticket = epics.iter().any(|epic| !epic.tickets.is_empty());
    let panel = has_ticket.then(|| {
        let newest = reader
            .newest
            .and_then(|changed| Timestamp::try_from(changed).ok());
        sort(epics, as_of(newest, TimeZone::system()))
    });
    BoardRead {
        panel,
        unread: reader.unread,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/board/board_tests.rs"]
mod tests;
