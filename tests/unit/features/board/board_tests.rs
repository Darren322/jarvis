use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use std::num::NonZeroU32;

use orb_protocol::{BoardCardId, BoardColumn, BoardColumnName, ToOrb};
use tempfile::TempDir;

use super::*;
use crate::storage::ConversationArchive;

/// The board of the files alone.
async fn read(dir: PathBuf) -> Result<BoardRead, JoinError> {
    Board::new(dir, None).read().await
}

/// Writes `text` at `path` under `dir`, making the directories.
fn write(dir: &Path, path: &str, text: &str) -> PathBuf {
    let path = dir.join(path);
    fs::create_dir_all(path.parent().expect("a file in a directory")).expect("directories");
    fs::write(&path, text).expect("writes");
    path
}

/// Sets when `path` changed, in seconds after 1970.
fn changed_at(path: &Path, seconds: u64) {
    fs::File::options()
        .write(true)
        .open(path)
        .expect("opens")
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
        .expect("sets the time");
}

fn spec_file(title: &str, status: &str) -> String {
    format!("# {title}\n\nStatus: {status}\n\n## Problem Statement\n\nWhy {title}.\n")
}

fn ticket_file(number: &str, title: &str, status: &str) -> String {
    format!("# {number}: {title}\n\nStatus: {status}\n")
}

fn titles(column: &BoardColumn) -> Vec<&str> {
    column
        .cards
        .iter()
        .map(|card| card.title.as_str())
        .collect()
}

fn unread_names(read: &BoardRead) -> Vec<String> {
    read.unread
        .iter()
        .map(|unread| {
            unread
                .path
                .file_name()
                .expect("a name")
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[tokio::test]
async fn the_files_of_every_epic_become_the_board() {
    let dir = TempDir::new().expect("a directory");
    let root = dir.path();
    write(root, "calendar/spec.md", &spec_file("Calendar", "active"));
    write(
        root,
        "calendar/issues/02-b.md",
        &ticket_file("02", "B", "ready-for-agent"),
    );
    write(
        root,
        "calendar/issues/01-a.md",
        &ticket_file("01", "A", "done"),
    );
    write(
        root,
        "calendar/issues/03-c.md",
        &ticket_file("03", "C", "in-progress"),
    );
    write(
        root,
        "panel-touch/spec.md",
        &spec_file("Touching", "parked"),
    );
    // An epic without a spec still has its tickets.
    write(
        root,
        "loose/issues/01-d.md",
        &ticket_file("01", "D", "in-review"),
    );
    // None of these is a ticket or a spec.
    write(root, "push-to-talk.md", "# Push to talk\n");
    write(root, "calendar/notes.md", "# Notes\n");
    write(root, "calendar/issues/sketch.txt", "no ticket");
    write(root, "calendar/issues/._02-b.md", "\u{0}\u{1}");
    write(
        root,
        "calendar/issues/old.md/readme",
        "a directory, not a ticket",
    );
    // 2026-12-29 12:00 UTC is the newest; noon is the same day in every zone near it.
    for path in [
        "calendar/spec.md",
        "calendar/issues/01-a.md",
        "calendar/issues/02-b.md",
    ] {
        changed_at(&root.join(path), 1_000_000);
    }
    changed_at(&root.join("calendar/issues/03-c.md"), 1_798_545_600);
    changed_at(&root.join("panel-touch/spec.md"), 2_000_000);
    changed_at(&root.join("loose/issues/01-d.md"), 3_000_000);

    let read = read(root.to_owned()).await.expect("reading finishes");

    assert_eq!(unread_names(&read), Vec::<String>::new());
    let board = read.panel.expect("there are tickets");
    assert_eq!(titles(board.todo()), ["B", "Touching"]);
    assert_eq!(titles(board.doing()), ["C"]);
    assert_eq!(titles(board.waiting()), ["D"]);
    assert_eq!(titles(board.done()), ["A"]);
    assert_eq!(board.waiting().cards[0].area, "loose 01");
    assert_eq!(board.as_of(), "Files of 29 December");
}

#[tokio::test]
async fn a_ticket_that_cannot_be_read_is_left_out_and_named() {
    let dir = TempDir::new().expect("a directory");
    let root = dir.path();
    write(root, "e/spec.md", &spec_file("E", "parked"));
    write(
        root,
        "e/issues/01-good.md",
        &ticket_file("01", "Good", "in-progress"),
    );
    write(
        root,
        "e/issues/02-odd.md",
        &ticket_file("02", "Odd", "nearly"),
    );
    write(root, "e/issues/03-none.md", "# 03: None\n");
    fs::write(root.join("e/issues/04-bytes.md"), [0xff, 0xfe, 0x00]).expect("writes");

    let read = read(root.to_owned()).await.expect("reading finishes");

    assert_eq!(
        unread_names(&read),
        ["02-odd.md", "03-none.md", "04-bytes.md"]
    );
    let reasons: Vec<String> = read
        .unread
        .iter()
        .map(|unread| unread.reason.to_string())
        .collect();
    assert_eq!(
        reasons,
        [
            "its status \"nearly\" is not one the board knows",
            "it has no Status line",
            "it could not be read",
        ]
    );
    let board = read.panel.expect("one ticket is readable");
    assert_eq!(titles(board.doing()), ["Good"]);
    // A parked spec with ticket files is no planned card.
    assert_eq!(board.todo().total, 0);
}

#[tokio::test]
async fn a_spec_that_cannot_be_read_is_named_and_its_tickets_stay() {
    let dir = TempDir::new().expect("a directory");
    let root = dir.path();
    write(
        root,
        "e/issues/01-good.md",
        &ticket_file("01", "Good", "in-progress"),
    );
    fs::write(root.join("e/spec.md"), [0xff]).expect("writes");

    let read = read(root.to_owned()).await.expect("reading finishes");

    assert_eq!(unread_names(&read), ["spec.md"]);
    let board = read.panel.expect("the ticket is readable");
    assert_eq!(board.doing().cards[0].area, "e 01");
}

#[tokio::test]
async fn with_no_readable_ticket_there_is_no_board() {
    let dir = TempDir::new().expect("a directory");
    let root = dir.path();
    let missing = read(root.join("nowhere")).await.expect("reading finishes");
    assert!(missing.panel.is_none() && missing.unread.is_empty());

    // A planned spec alone is no board: there is no ticket.
    write(root, "e/spec.md", &spec_file("E", "parked"));
    let planned_only = read(root.to_owned()).await.expect("reading finishes");
    assert!(planned_only.panel.is_none());

    write(
        root,
        "e/issues/01-odd.md",
        &ticket_file("01", "Odd", "nearly"),
    );
    let broken_only = read(root.to_owned()).await.expect("reading finishes");
    assert!(broken_only.panel.is_none());
    assert_eq!(unread_names(&broken_only), ["01-odd.md"]);

    // A file where the directory should be is named: something is wrong there.
    let file = write(root, "not-a-directory", "");
    let not_a_directory = read(file).await.expect("reading finishes");
    assert!(not_a_directory.panel.is_none());
    assert_eq!(unread_names(&not_a_directory), ["not-a-directory"]);
}

#[tokio::test]
async fn a_board_whose_tickets_are_all_done_still_opens() {
    let dir = TempDir::new().expect("a directory");
    write(
        dir.path(),
        "e/issues/01-a.md",
        &ticket_file("01", "A", "done"),
    );
    write(
        dir.path(),
        "e/issues/02-b.md",
        &ticket_file("02", "B", "wontfix"),
    );

    let read = read(dir.path().to_owned()).await.expect("reading finishes");

    let board = read.panel.expect("there are tickets");
    assert_eq!(board.done().total, 1);
    assert_eq!(
        board.todo().total + board.doing().total + board.waiting().total,
        0
    );
}

/// Ids as the screen gets them, and what a name that is none leaves out.
#[tokio::test]
async fn a_file_whose_name_is_no_card_id_is_left_out_and_named() {
    let dir = TempDir::new().expect("a directory");
    let root = dir.path();
    // "e/" and 118 more make 120 characters, the most an id has.
    let longest = format!("01-{}", "a".repeat(115));
    let too_long = format!("02-{}", "a".repeat(116));
    for name in [&longest, &too_long, &"03 with a space".to_owned()] {
        write(
            root,
            &format!("e/issues/{name}.md"),
            &ticket_file("01", "T", "in-progress"),
        );
    }

    let read = read(root.to_owned()).await.expect("reading finishes");

    assert_eq!(
        unread_names(&read),
        [format!("{too_long}.md"), "03 with a space.md".to_owned()]
    );
    assert_eq!(
        read.unread[0].reason.to_string(),
        "its name does not make a card's id"
    );
    let board = read.panel.expect("one ticket has an id");
    let ids: Vec<&str> = board
        .doing()
        .cards
        .iter()
        .map(|card| card.id.as_str())
        .collect();
    assert_eq!(ids, [format!("e/{longest}")]);
}

#[tokio::test]
async fn a_planned_spec_in_a_directory_that_is_no_card_id_is_left_out_and_named() {
    let dir = TempDir::new().expect("a directory");
    let root = dir.path();
    write(root, "my epic/spec.md", &spec_file("Mine", "parked"));
    write(
        root,
        "e/issues/01-a.md",
        &ticket_file("01", "A", "ready-for-agent"),
    );
    write(
        root,
        "panel-touch/spec.md",
        &spec_file("Touching", "parked"),
    );

    let read = read(root.to_owned()).await.expect("reading finishes");

    assert_eq!(unread_names(&read), ["spec.md"]);
    let board = read.panel.expect("there is a ticket");
    let ids: Vec<&str> = board
        .todo()
        .cards
        .iter()
        .map(|card| card.id.as_str())
        .collect();
    assert_eq!(ids, ["e/01-a", "panel-touch"]);
}

/// Work-board 01: every ticket file of this repo has to be readable. The files
/// change daily, so nothing here counts on what they say.
#[tokio::test]
async fn every_ticket_of_this_repo_can_be_read() {
    let specs = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/specs");
    let mut files = Vec::new();
    for epic in fs::read_dir(&specs).expect("the specs are there") {
        let issues = epic.expect("an entry").path().join("issues");
        let Ok(entries) = fs::read_dir(issues) else {
            continue;
        };
        for entry in entries {
            let path = entry.expect("an entry").path();
            if path.extension().is_some_and(|extension| extension == "md") {
                files.push(path);
            }
        }
    }
    assert!(!files.is_empty());

    let read = read(specs).await.expect("reading finishes");

    let unread: Vec<String> = read
        .unread
        .iter()
        .map(|unread| format!("{}: {}", unread.path.display(), unread.reason))
        .collect();
    assert_eq!(unread, Vec::<String>::new());
    let board = read.panel.expect("there are tickets");
    let line = ToOrb::ShowBoard(board).encode().expect("fits in a line");
    assert!(line.starts_with(r#"{"type":"show_board""#), "{line}");
}

/// A board over `files` whose changes are kept in a database of its own.
async fn kept_board(files: &Path) -> (Board, BoardRepository, TempDir) {
    let dir = TempDir::new().expect("a directory");
    let archive = ConversationArchive::open(dir.path().join("jarvis.sqlite3"))
        .await
        .expect("the archive opens");
    let repository = archive.board_repository();
    let board = Board::new(files.to_owned(), Some(repository.clone()));
    (board, repository, dir)
}

const WITH_A_CHECK: &str =
    "# 01: A\n\nStatus: ready-for-agent\n\n## Acceptance criteria\n- [ ] It opens\n";

/// Moves "e/01-a" to "In progress" and ticks its check.
async fn move_and_tick(board: &Board) {
    let card = BoardCardId::try_from("e/01-a".to_owned()).expect("a card's id");
    for change in [
        BoardChange::Move {
            card: card.clone(),
            to: BoardColumnName::Doing,
        },
        BoardChange::Tick {
            card,
            number: NonZeroU32::MIN,
            met: true,
        },
    ] {
        board.apply(&change).await.expect("the change is taken");
    }
}

#[tokio::test]
async fn a_changed_ticket_file_wins_over_an_older_move_and_tick_and_their_rows_go() {
    let dir = TempDir::new().expect("a directory");
    write(dir.path(), "e/issues/01-a.md", WITH_A_CHECK);
    let (board, repository, _data) = kept_board(dir.path()).await;
    move_and_tick(&board).await;
    let kept = repository.kept().await.expect("reads");
    assert_eq!((kept.moves.len(), kept.ticks.len()), (1, 1));

    // A deploy brings the file with a new status and the box ticked.
    write(
        dir.path(),
        "e/issues/01-a.md",
        &WITH_A_CHECK
            .replace("ready-for-agent", "ready-for-human")
            .replace("[ ]", "[x]"),
    );
    let read = board.read().await.expect("reading finishes");

    let shown = read.panel.expect("there is a ticket");
    assert_eq!(titles(shown.waiting()), ["A"]);
    assert_eq!(shown.waiting().cards[0].met, 1);
    assert!(read.unkept.is_none());
    assert_eq!(
        repository.kept().await.expect("reads"),
        KeptChanges::default()
    );
}

#[tokio::test]
async fn a_file_or_directory_that_cannot_be_read_never_takes_a_row_away() {
    let dir = TempDir::new().expect("a directory");
    write(dir.path(), "e/issues/01-a.md", WITH_A_CHECK);
    let (board, repository, _data) = kept_board(dir.path()).await;
    move_and_tick(&board).await;
    let kept = repository.kept().await.expect("reads");

    // Not a ticket for now, then not there, then no directory at all.
    write(dir.path(), "e/issues/01-a.md", "# 01: A\n");
    board.read().await.expect("reading finishes");
    fs::remove_file(dir.path().join("e/issues/01-a.md")).expect("removes");
    board.read().await.expect("reading finishes");
    let nowhere = Board::new(dir.path().join("nowhere"), Some(repository.clone()));
    nowhere.read().await.expect("reading finishes");

    assert_eq!(repository.kept().await.expect("reads"), kept);

    // And it all holds again once the file is back.
    write(dir.path(), "e/issues/01-a.md", WITH_A_CHECK);
    let shown = board.read().await.expect("reading finishes").panel;
    let shown = shown.expect("there is a ticket");
    assert_eq!(titles(shown.doing()), ["A"]);
    assert_eq!(shown.doing().cards[0].met, 1);
}
