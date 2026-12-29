//! The work board (work-board 01, 03): the ticket files as cards in columns, with
//! what Darren moved, binned and ticked on the screen. No ticket file is ever
//! written: the changes are kept in the database until the files say them too.
//! Nothing here asks the model.

mod change;
mod columns;
mod merge;
mod parse;
mod text;

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use jiff::{Timestamp, tz::TimeZone};
use orb_protocol::{BoardCardId, BoardCardIdError, BoardPanel};
use thiserror::Error;
use tokio::task::{JoinError, spawn_blocking};

pub(crate) use self::change::BoardChange;
use self::{
    change::{Refusal, decide},
    columns::{as_of, panel},
    merge::{Epic, TicketFile, merge},
    parse::TicketError,
};
use crate::storage::{BoardRepository, KeptChanges, StorageError};

/// The work board: where its ticket files are and where Darren's changes are
/// kept.
pub(crate) struct Board {
    dir: PathBuf,
    /// `None` without the archive: the board shows the files and takes no change.
    kept: Option<BoardRepository>,
}

/// Why the kept changes cannot be read or written.
#[derive(Debug, Error)]
pub(crate) enum Unkept {
    #[error("the archive is not open")]
    NoArchive,
    #[error("the database failed")]
    Storage(#[from] StorageError),
}

/// Why a change from the screen was not taken.
#[derive(Debug, Error)]
pub(crate) enum ChangeError {
    #[error("the card or the check is not on the board")]
    Gone,
    #[error("{open} checks are still open")]
    NotDone { open: usize },
    #[error("the change could not be kept")]
    Unkept(#[from] Unkept),
    #[error("reading the board's files did not finish")]
    Read(#[from] JoinError),
}

impl From<Refusal> for ChangeError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Gone => Self::Gone,
            Refusal::NotDone { open } => Self::NotDone { open },
        }
    }
}

/// What reading the board's directory gave.
pub(crate) struct BoardRead {
    /// `None` when there is no ticket to show: no directory, or no ticket file
    /// in it that could be read.
    pub(crate) panel: Option<BoardPanel>,
    /// The files that were left out, in the order of the board.
    pub(crate) unread: Vec<Unread>,
    /// Why the board misses kept changes, or keeps rows it is done with.
    pub(crate) unkept: Option<Unkept>,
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
    #[error("its name does not make a card's id")]
    Id(#[from] BoardCardIdError),
}

impl Board {
    pub(crate) fn new(dir: PathBuf, kept: Option<BoardRepository>) -> Self {
        Self { dir, kept }
    }

    /// The directory of the ticket files.
    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Reads `<dir>/<epic>/spec.md` and `<dir>/<epic>/issues/*.md`, merges them
    /// with the kept changes into the board, and drops the rows the files have
    /// overtaken. It reads the files anew each time, off the async threads, and
    /// fails only when that work did not finish: without the kept changes the
    /// board is that of the files.
    pub(crate) async fn read(&self) -> Result<BoardRead, JoinError> {
        // The rows before the files: a row read here was written before the files
        // are read, so a file that says something else has changed since.
        let kept = self.kept_changes().await;
        let files = self.files().await?;
        let (kept, mut unkept) = match kept {
            Ok(kept) => (kept, None),
            Err(error) => (KeptChanges::default(), Some(error)),
        };
        let merged = merge(&files.epics, &kept);
        let board = files
            .has_ticket()
            .then(|| panel(&merged.cards, files.as_of()));
        if let Some(repository) = &self.kept
            && !merged.finished.is_empty()
            && let Err(error) = repository.forget(merged.finished).await
        {
            unkept = Some(error.into());
        }
        Ok(BoardRead {
            panel: board,
            unread: files.unread,
            unkept,
        })
    }

    /// Takes one change from the screen and returns the board after it. The
    /// write is one transaction, so dropping this loses nothing half done.
    pub(crate) async fn apply(&self, change: &BoardChange) -> Result<BoardPanel, ChangeError> {
        let repository = self.kept.as_ref().ok_or(Unkept::NoArchive)?;
        let mut kept = self.kept_changes().await?;
        let files = self.files().await?;
        let merged = merge(&files.epics, &kept);
        if let Some(edit) = decide(&merged.cards, change)? {
            kept = repository
                .edit(edit, merged.finished)
                .await
                .map_err(Unkept::from)?;
        }
        Ok(panel(&merge(&files.epics, &kept).cards, files.as_of()))
    }

    async fn kept_changes(&self) -> Result<KeptChanges, Unkept> {
        let repository = self.kept.as_ref().ok_or(Unkept::NoArchive)?;
        Ok(repository.kept().await?)
    }

    async fn files(&self) -> Result<Files, JoinError> {
        let dir = self.dir.clone();
        spawn_blocking(move || read_files(&dir)).await
    }
}

/// What the files say.
struct Files {
    epics: Vec<Epic>,
    unread: Vec<Unread>,
    /// When the newest of the files read was changed.
    newest: Option<SystemTime>,
}

impl Files {
    /// With no ticket there is no board to open.
    fn has_ticket(&self) -> bool {
        self.epics.iter().any(|epic| !epic.tickets.is_empty())
    }

    fn as_of(&self) -> String {
        let newest = self
            .newest
            .and_then(|changed| Timestamp::try_from(changed).ok());
        as_of(newest, TimeZone::system())
    }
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
        let slug = name_of(path.file_name());
        let spec_path = path.join("spec.md");
        let spec = match self.text(&spec_path) {
            Ok(text) => Some(parse::spec(&text)),
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    self.leave_out(spec_path.clone(), UnreadReason::Io(error));
                }
                None
            }
        };
        let files: Vec<PathBuf> = self
            .entries(&path.join("issues"))
            .into_iter()
            .filter(|file| is_ticket_file(file))
            .collect();
        let has_ticket_files = !files.is_empty();
        let id = BoardCardId::try_from(slug.clone());
        let mut tickets = Vec::with_capacity(files.len());
        for file in files {
            match self.ticket(&slug, &file) {
                Ok(ticket) => tickets.push(ticket),
                Err(reason) => self.leave_out(file, reason),
            }
        }
        let mut epic = Epic {
            slug,
            id: None,
            spec,
            tickets,
            has_ticket_files,
        };
        match id {
            Ok(id) => epic.id = Some(id),
            // Only a planned spec needs a card of its own.
            Err(error) if epic.planned().is_some() => self.leave_out(spec_path, error.into()),
            Err(_) => {}
        }
        epic
    }

    fn ticket(&mut self, epic: &str, path: &Path) -> Result<TicketFile, UnreadReason> {
        let name = name_of(path.file_stem());
        let id = BoardCardId::try_from(format!("{epic}/{name}"))?;
        let text = self.text(path).map_err(UnreadReason::Io)?;
        let ticket = parse::ticket(&text)?;
        Ok(TicketFile { id, name, ticket })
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

fn read_files(dir: &Path) -> Files {
    let mut reader = Reader::default();
    let epics: Vec<Epic> = reader
        .entries(dir)
        .into_iter()
        .filter(|path| path.is_dir())
        .map(|path| reader.epic(&path))
        .collect();
    Files {
        epics,
        unread: reader.unread,
        newest: reader.newest,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/board/board_tests.rs"]
mod tests;
