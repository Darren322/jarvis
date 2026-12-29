//! The published code, read through `git` at one commit of `origin/dev`
//! (code-questions S5). The working tree is never read, so `.env`, `notes/`,
//! `data/` and unpushed work cannot be sent.
//!
//! Text written by the cloud model reaches `git` in one place only: as the value
//! of `grep`'s `-e`, which is always a pattern. A file is read by the object id
//! that the commit's own listing gives for its path, so a path the model wrote is
//! only ever compared with that list.

use std::{
    collections::HashMap,
    env,
    ffi::{OsStr, OsString},
    io,
    path::PathBuf,
    process::Stdio,
    time::Duration,
};

use tokio::{io::AsyncReadExt, process::Command};

/// The published branch, by its full name: a local branch or tag that is also
/// called `origin/dev` would win over the short one, and publish unpushed work.
const PUBLISHED_REF: &str = "refs/remotes/origin/dev";

const GIT_PROGRAM: &str = "git";
/// How long one `git` command may take. A search of the whole repository takes
/// well under a second.
const GIT_TIMEOUT: Duration = Duration::from_secs(5);
/// The most of the file list that is read: about ten thousand files.
const MAX_LIST_BYTES: usize = 1024 * 1024;
/// The most of a search's output that is read, whatever the lines hold.
const MAX_SEARCH_BYTES: usize = 256 * 1024;
/// The most of one file that is read.
pub(super) const MAX_FILE_BYTES: usize = 512 * 1024;
/// Short outputs: a commit and its date.
const MAX_REVISION_BYTES: usize = 256;

/// The most lines one search gives (code-questions S8).
pub(super) const MAX_SEARCH_HITS: usize = 50;
/// The most lines one read gives (code-questions S8).
pub(super) const MAX_READ_LINES: usize = 100;
/// The most characters of one line that are sent; the rest is cut.
pub(super) const MAX_LINE_CHARS: usize = 200;
/// The most a search may look for.
pub(super) const MAX_SEARCH_WORDS_BYTES: usize = 200;

/// Why the published code could not be read. It stays on this machine: what the
/// model is told is in [`LookupError`].
#[derive(Debug, thiserror::Error)]
pub(crate) enum RepoError {
    #[error("the folder Jarvis runs from is not a git checkout")]
    NotACheckout,
    #[error("origin/dev was not found")]
    NotPublished,
    #[error("git could not be run")]
    Run(#[source] io::Error),
    #[error("git took too long")]
    TimedOut,
    #[error("git failed with exit code {0:?}")]
    Failed(Option<i32>),
    #[error("git's answer could not be read")]
    Unreadable,
}

/// Why a search or a read was refused. Each message is sent to the cloud model,
/// so none holds a path on this machine or anything git or the system said.
#[derive(Debug, thiserror::Error)]
pub(super) enum LookupError {
    #[error(
        "the words must be one line of 1 to {MAX_SEARCH_WORDS_BYTES} bytes and not only spaces"
    )]
    Words,
    #[error("that path is not a file of the published repository")]
    NotAPublishedFile,
    #[error("that file is not text")]
    NotText,
    #[error("the repository could not be read")]
    Repo(#[from] RepoError),
}

/// The checkout Jarvis runs from.
pub(crate) struct PublishedRepo {
    checkout: PathBuf,
    program: OsString,
    timeout: Duration,
}

/// The published code at one commit: every read of a question uses this one.
pub(crate) struct Snapshot {
    repo: PublishedRepo,
    commit: String,
    /// The commit as git abbreviates it, and the day it was committed, so an old
    /// published revision can be seen.
    pub(super) short_commit: String,
    pub(super) date: String,
    /// Every published file, with the object id of its content. Links and
    /// submodules are not files.
    files: HashMap<String, String>,
}

/// One line a search found.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Hit {
    pub(super) path: String,
    pub(super) line: u64,
    pub(super) text: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Matches {
    pub(super) hits: Vec<Hit>,
    /// There were more than are given.
    pub(super) more: bool,
}

/// Part of one file.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Excerpt {
    /// The number of the first line in `lines`, from 1.
    pub(super) first_line: usize,
    pub(super) lines: Vec<String>,
    /// The lines of what was read of the file.
    pub(super) total_lines: usize,
    /// The file is longer than [`MAX_FILE_BYTES`]: its end was not read.
    pub(super) file_cut: bool,
}

struct Output {
    bytes: Vec<u8>,
    /// There was more than was asked for; `git` was stopped.
    cut: bool,
    code: Option<i32>,
}

impl PublishedRepo {
    pub(crate) fn new(checkout: PathBuf) -> Self {
        Self {
            checkout,
            program: GIT_PROGRAM.into(),
            timeout: GIT_TIMEOUT,
        }
    }

    /// Finds the published commit and its files. Nothing is fetched: it is what
    /// this checkout last heard of.
    pub(crate) async fn published(&self) -> Result<Snapshot, RepoError> {
        // Without this, git would climb to a repository around the folder and
        // read that one.
        if !self.checkout.join(".git").exists() {
            return Err(RepoError::NotACheckout);
        }
        let revision = self
            .run(
                &[
                    "log",
                    "-1",
                    "--no-show-signature",
                    "--format=%H%x00%h%x00%cs",
                    PUBLISHED_REF,
                    "--",
                ],
                MAX_REVISION_BYTES,
            )
            .await?;
        if revision.code != Some(0) {
            return Err(RepoError::NotPublished);
        }
        let revision = String::from_utf8(revision.bytes).map_err(|_| RepoError::Unreadable)?;
        let mut fields = revision.trim_end().split('\0');
        let (Some(commit), Some(short_commit), Some(date)) =
            (fields.next(), fields.next(), fields.next())
        else {
            return Err(RepoError::Unreadable);
        };
        if commit.is_empty() || !commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(RepoError::Unreadable);
        }

        let listing = self
            .run(
                &["ls-tree", "-r", "-z", "--full-tree", commit],
                MAX_LIST_BYTES,
            )
            .await?;
        if !listing.cut && listing.code != Some(0) {
            return Err(RepoError::Failed(listing.code));
        }
        Ok(Snapshot {
            repo: Self {
                checkout: self.checkout.clone(),
                program: self.program.clone(),
                timeout: self.timeout,
            },
            commit: commit.to_owned(),
            short_commit: short_commit.to_owned(),
            date: date.to_owned(),
            files: parse_listing(&listing.bytes),
        })
    }

    /// Runs one `git` command in the checkout and reads at most `cap` bytes of
    /// its output. No shell is involved, and dropping the future kills the
    /// process.
    async fn run<A: AsRef<OsStr>>(&self, args: &[A], cap: usize) -> Result<Output, RepoError> {
        let mut command = Command::new(&self.program);
        command
            .arg("-C")
            .arg(&self.checkout)
            // A replace ref would swap a published object for a local one.
            .arg("--no-replace-objects")
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        // `GIT_DIR` and its kin would point git at another repository.
        for (name, _) in env::vars_os() {
            if name.to_str().is_some_and(|name| name.starts_with("GIT_")) {
                command.env_remove(name);
            }
        }
        // A partial clone must not fetch while Jarvis reads.
        command.env("GIT_NO_LAZY_FETCH", "1");

        let read = async {
            let mut child = command.spawn().map_err(RepoError::Run)?;
            let Some(stdout) = child.stdout.take() else {
                return Err(RepoError::Unreadable);
            };
            let mut bytes = Vec::new();
            let limit = u64::try_from(cap).unwrap_or(u64::MAX).saturating_add(1);
            stdout
                .take(limit)
                .read_to_end(&mut bytes)
                .await
                .map_err(RepoError::Run)?;
            let cut = bytes.len() > cap;
            let code = if cut {
                bytes.truncate(cap);
                // It may still be writing; stopping it is not a failure.
                child.kill().await.map_err(RepoError::Run)?;
                None
            } else {
                child.wait().await.map_err(RepoError::Run)?.code()
            };
            Ok(Output { bytes, cut, code })
        };
        match tokio::time::timeout(self.timeout, read).await {
            Ok(output) => output,
            Err(_) => Err(RepoError::TimedOut),
        }
    }
}

impl Snapshot {
    /// The lines that hold `words` as they are written, in any letter case.
    pub(super) async fn search(&self, words: &str) -> Result<Matches, LookupError> {
        // A new line would make git look for either line, and an empty one is in
        // every line.
        if words.trim().is_empty()
            || words.len() > MAX_SEARCH_WORDS_BYTES
            || words.chars().any(|c| c.is_control() && c != '\t')
        {
            return Err(LookupError::Words);
        }
        let output = self
            .repo
            .run(
                &[
                    "grep",
                    "--no-color",
                    "--full-name",
                    "--no-textconv",
                    "--no-recurse-submodules",
                    "--no-column",
                    "--fixed-strings",
                    "--ignore-case",
                    "--line-number",
                    "-I",
                    "--null",
                    "-e",
                    words,
                    &self.commit,
                    "--",
                ],
                MAX_SEARCH_BYTES,
            )
            .await?;
        // git answers 1 when nothing matches.
        if !output.cut && !matches!(output.code, Some(0 | 1)) {
            return Err(RepoError::Failed(output.code).into());
        }
        let mut hits = output
            .bytes
            .split(|byte| *byte == b'\n')
            .filter_map(|record| self.parse_hit(record));
        let found: Vec<Hit> = hits.by_ref().take(MAX_SEARCH_HITS).collect();
        let more = output.cut || hits.next().is_some();
        Ok(Matches { hits: found, more })
    }

    /// One record of `grep --null`: `<commit>:<path>\0<line>\0<text>`.
    fn parse_hit(&self, record: &[u8]) -> Option<Hit> {
        let mut fields = record.splitn(3, |byte| *byte == 0);
        let name = std::str::from_utf8(fields.next()?).ok()?;
        let path = name.strip_prefix(&self.commit)?.strip_prefix(':')?;
        let line = std::str::from_utf8(fields.next()?).ok()?.parse().ok()?;
        let text = cut_line(&String::from_utf8_lossy(fields.next()?));
        self.files.contains_key(path).then(|| Hit {
            path: path.to_owned(),
            line,
            text,
        })
    }

    /// At most [`MAX_READ_LINES`] lines of the published file `path`, from
    /// `first_line` on. Line 0 is read as line 1.
    pub(super) async fn read(&self, path: &str, first_line: u64) -> Result<Excerpt, LookupError> {
        let Some(object) = self.files.get(path) else {
            return Err(LookupError::NotAPublishedFile);
        };
        let output = self
            .repo
            .run(&["cat-file", "blob", object], MAX_FILE_BYTES)
            .await?;
        if !output.cut && output.code != Some(0) {
            return Err(RepoError::Failed(output.code).into());
        }
        if output.bytes.contains(&0) {
            return Err(LookupError::NotText);
        }
        let text = String::from_utf8_lossy(&output.bytes);
        let total_lines = text.lines().count();
        let first_line = usize::try_from(first_line).unwrap_or(usize::MAX).max(1);
        let lines = text
            .lines()
            .skip(first_line - 1)
            .take(MAX_READ_LINES)
            .map(cut_line)
            .collect();
        Ok(Excerpt {
            first_line,
            lines,
            total_lines,
            file_cut: output.cut,
        })
    }
}

/// The files of `ls-tree -r -z`: `<mode> <type> <object>\t<path>\0` records. A
/// record the output was cut in has no closing NUL and is left out.
fn parse_listing(listing: &[u8]) -> HashMap<String, String> {
    listing
        .split_inclusive(|byte| *byte == 0)
        .filter_map(|record| {
            let record = std::str::from_utf8(record.strip_suffix(&[0])?).ok()?;
            let (entry, path) = record.split_once('\t')?;
            let mut entry = entry.split(' ');
            let (mode, _kind, object) = (entry.next()?, entry.next()?, entry.next()?);
            // Regular files only: not links (120000) or submodules (160000).
            mode.starts_with("100")
                .then(|| (path.to_owned(), object.to_owned()))
        })
        .collect()
}

/// `line`, cut after [`MAX_LINE_CHARS`] characters and marked as cut.
fn cut_line(line: &str) -> String {
    let line = line.trim_end_matches('\r');
    match line.char_indices().nth(MAX_LINE_CHARS) {
        Some((end, _)) => format!("{}...", &line[..end]),
        None => line.to_owned(),
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/code_questions/repo_tests.rs"]
mod tests;
