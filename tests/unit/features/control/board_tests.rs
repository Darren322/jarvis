use std::{fs, num::NonZeroU32, path::Path, time::Duration};

use orb_protocol::{BoardCardId, BoardColumn, BoardColumnName, BoardPanel, PanelName, ToOrb};
use tempfile::TempDir;
use tokio::{
    sync::{mpsc, watch},
    time::timeout,
};

use super::*;
use crate::features::{
    control::what_is_shown,
    panel::{PANEL_TIMEOUT, channel},
};
use crate::interfaces::orb::OrbHandle;
use crate::storage::{ConversationArchive, KeptChanges};

/// The archive of a test, and the board on `files` that keeps its changes there.
async fn kept_board(files: &Path) -> (Board, ConversationArchive, TempDir) {
    let dir = TempDir::new().expect("a directory");
    let archive = ConversationArchive::open(dir.path().join("jarvis.sqlite3"))
        .await
        .expect("the archive opens");
    let board = Board::new(files.to_owned(), Some(archive.board_repository()));
    (board, archive, dir)
}

/// A directory with one ticket to do and one file that is no ticket.
fn specs() -> TempDir {
    let dir = TempDir::new().expect("a directory");
    let issues = dir.path().join("e/issues");
    fs::create_dir_all(&issues).expect("directories");
    fs::write(
        issues.join("01-a.md"),
        "# 01: A\n\nStatus: ready-for-agent\n",
    )
    .expect("writes");
    fs::write(issues.join("02-b.md"), "# 02: B\n").expect("writes");
    dir
}

/// A running panel state with `screens` screens, and what it sends to the orb.
fn panels(screens: usize) -> (PanelHandle, mpsc::Receiver<ToOrb>) {
    let (panels, inbox) = channel();
    let (to_orb, shown_to_orb) = mpsc::channel(16);
    let (events, from_orb) = mpsc::channel(16);
    let orb = OrbHandle {
        to_orb,
        from_orb,
        screens: watch::channel(screens).1,
    };
    tokio::spawn(async move {
        // Held so that the orb's side of the channel stays open.
        let _events = events;
        match inbox.run(Some(orb), PANEL_TIMEOUT).await {}
    });
    (panels, shown_to_orb)
}

fn texts(notices: &[Notice]) -> Vec<String> {
    notices
        .iter()
        .map(|notice| notice.text().to_owned())
        .collect()
}

#[tokio::test]
async fn the_board_is_put_on_the_screen_and_a_file_left_out_is_one_warning() {
    let dir = specs();
    let (panels, mut shown_to_orb) = panels(1);
    let (board, _archive, _dir) = kept_board(dir.path()).await;

    let reply = show_board(&panels, &board).await;

    let left_out = format!(
        "the board left out {}: it has no Status line",
        dir.path().join("e/issues/02-b.md").display()
    );
    assert_eq!(
        reply.printed,
        [
            Notice::Warning(left_out),
            Notice::Info("Showing the board.".to_owned()),
        ]
    );
    assert_eq!(reply.said, None);
    let Some(ToOrb::ShowBoard(board)) = shown_to_orb.recv().await else {
        panic!("the board is sent");
    };
    assert_eq!(board.todo().cards[0].title, "A");
    assert_eq!(panels.shown(), Some(PanelName::Board));
    assert_eq!(
        what_is_shown(&panels),
        Notice::Info("On the screen: the work board.".to_owned())
    );
}

#[tokio::test]
async fn with_no_files_nothing_opens_and_jarvis_says_it_cannot_find_them() {
    let empty = TempDir::new().expect("a directory");
    for dir in [empty.path().to_owned(), empty.path().join("nowhere")] {
        let (panels, mut shown_to_orb) = panels(1);
        let (board, _archive, _kept) = kept_board(&dir).await;

        let reply = show_board(&panels, &board).await;

        assert_eq!(
            reply.said,
            Some(Notice::Info("I cannot find the board's files.".to_owned())),
        );
        assert_eq!(
            texts(&reply.printed),
            [format!("no ticket could be read in {}", dir.display())]
        );
        assert_eq!(panels.shown(), None);
        assert!(shown_to_orb.try_recv().is_err());
    }
}

#[tokio::test]
async fn with_no_screen_it_says_so_in_print() {
    let dir = specs();
    let (panels, _shown_to_orb) = panels(0);
    let (board, _archive, _dir) = kept_board(dir.path()).await;

    let reply = show_board(&panels, &board).await;

    assert_eq!(
        reply.printed.last(),
        Some(&Notice::Info(
            "No screen is connected to show it on.".to_owned()
        ))
    );
    assert_eq!(reply.said, None);
    assert_eq!(panels.shown(), None);
}

#[tokio::test]
async fn a_stopped_panel_service_is_a_warning_not_a_crash() {
    let dir = specs();
    let (panels, inbox) = channel();
    drop(inbox);
    let (board, _archive, _dir) = kept_board(dir.path()).await;

    let reply = show_board(&panels, &board).await;

    assert!(matches!(reply.printed.last(), Some(Notice::Warning(_))));
    assert_eq!(reply.said, None);
}

/// "e/01-a" to do with two open checks, "e/02-b" in progress with none.
fn two_tickets() -> TempDir {
    let dir = TempDir::new().expect("a directory");
    let issues = dir.path().join("e/issues");
    fs::create_dir_all(&issues).expect("directories");
    fs::write(
        issues.join("01-a.md"),
        "# 01: A\n\nStatus: ready-for-agent\n\n## Acceptance criteria\n- [ ] one\n- [ ] two\n",
    )
    .expect("writes");
    fs::write(issues.join("02-b.md"), "# 02: B\n\nStatus: in-progress\n").expect("writes");
    dir
}

fn id(text: &str) -> BoardCardId {
    BoardCardId::try_from(text.to_owned()).expect("a card's id")
}

fn move_card(card: &str, to: BoardColumnName) -> BoardChange {
    BoardChange::Move { card: id(card), to }
}

fn tick(card: &str, number: u32, met: bool) -> BoardChange {
    BoardChange::Tick {
        card: id(card),
        number: NonZeroU32::new(number).expect("counted from 1"),
        met,
    }
}

fn titles(column: &BoardColumn) -> Vec<&str> {
    column
        .cards
        .iter()
        .map(|card| card.title.as_str())
        .collect()
}

async fn next(shown: &mut mpsc::Receiver<ToOrb>) -> ToOrb {
    timeout(Duration::from_secs(5), shown.recv())
        .await
        .expect("the screen is sent something")
        .expect("the panels run")
}

async fn next_board(shown: &mut mpsc::Receiver<ToOrb>) -> BoardPanel {
    match next(shown).await {
        ToOrb::ShowBoard(board) => board,
        other => panic!("not the board: {other:?}"),
    }
}

async fn kept(archive: &ConversationArchive) -> KeptChanges {
    archive.board_repository().kept().await.expect("reads")
}

/// The board on the screen over [`two_tickets`].
struct OnScreen {
    panels: PanelHandle,
    shown: mpsc::Receiver<ToOrb>,
    board: Board,
    archive: ConversationArchive,
    _files: TempDir,
    _dir: TempDir,
}

async fn on_screen() -> OnScreen {
    let files = two_tickets();
    let (board, archive, dir) = kept_board(files.path()).await;
    let (panels, mut shown) = panels(1);
    show_board(&panels, &board).await;
    next_board(&mut shown).await;
    OnScreen {
        panels,
        shown,
        board,
        archive,
        _files: files,
        _dir: dir,
    }
}

impl OnScreen {
    async fn change(&self, change: BoardChange) -> Option<Notice> {
        change_board(&self.panels, &self.board, &change).await
    }
}

#[tokio::test]
async fn every_accepted_change_is_answered_with_the_new_board() {
    let mut rig = on_screen().await;

    assert_eq!(rig.change(tick("e/01-a", 2, true)).await, None);
    let board = next_board(&mut rig.shown).await;
    let card = &board.todo().cards[0];
    assert_eq!((card.met, card.total), (1, 2));
    // Open ones first, each with its number in the file.
    let checks: Vec<(u32, &str, bool)> = card
        .checks
        .iter()
        .map(|check| (check.number.get(), check.text.as_str(), check.met))
        .collect();
    assert_eq!(checks, [(1, "one", false), (2, "two", true)]);

    // The newest move comes first in its column.
    rig.change(move_card("e/01-a", BoardColumnName::Doing))
        .await;
    assert_eq!(titles(next_board(&mut rig.shown).await.doing()), ["A", "B"]);
    rig.change(move_card("e/02-b", BoardColumnName::Bin)).await;
    let board = next_board(&mut rig.shown).await;
    assert_eq!(titles(board.doing()), ["A"]);
    assert_eq!(titles(board.bin()), ["B"]);
    // Undo.
    rig.change(move_card("e/02-b", BoardColumnName::Doing))
        .await;
    let board = next_board(&mut rig.shown).await;
    assert_eq!(titles(board.doing()), ["A", "B"]);
    assert_eq!(titles(board.bin()), [""; 0]);
    assert_eq!(kept(&rig.archive).await.moves.len(), 1);

    // Where it already is: nothing more is kept, and the board is sent.
    let before = kept(&rig.archive).await;
    rig.change(move_card("e/01-a", BoardColumnName::Doing))
        .await;
    next_board(&mut rig.shown).await;
    assert_eq!(kept(&rig.archive).await, before);

    // With both checks ticked it can be done.
    rig.change(tick("e/01-a", 1, true)).await;
    next_board(&mut rig.shown).await;
    rig.change(move_card("e/01-a", BoardColumnName::Done)).await;
    assert_eq!(titles(next_board(&mut rig.shown).await.done()), ["A"]);
}

#[tokio::test]
async fn a_change_that_is_not_taken_is_refused_in_words_and_nothing_is_kept() {
    let mut rig = on_screen().await;
    let gone = "That card is no longer there.";
    let cases = [
        (
            move_card("e/01-a", BoardColumnName::Done),
            "Not done yet. 2 checks are still open.",
        ),
        (move_card("e/09-z", BoardColumnName::Bin), gone),
        (tick("e/09-z", 1, true), gone),
        (tick("e/01-a", 3, true), gone),
    ];
    for (change, reason) in cases {
        assert_eq!(rig.change(change.clone()).await, None, "{change:?}");

        assert_eq!(
            next(&mut rig.shown).await,
            ToOrb::BoardRefused {
                card: change.card().clone(),
                reason: reason.to_owned(),
            }
        );
        assert_eq!(kept(&rig.archive).await, KeptChanges::default());
    }

    rig.change(tick("e/01-a", 1, true)).await;
    next_board(&mut rig.shown).await;
    rig.change(move_card("e/01-a", BoardColumnName::Done)).await;
    assert_eq!(
        next(&mut rig.shown).await,
        ToOrb::BoardRefused {
            card: id("e/01-a"),
            reason: "Not done yet. 1 check is still open.".to_owned(),
        }
    );
}

/// Without the archive, or with rows that cannot be read, the files still show.
#[tokio::test]
async fn without_its_rows_the_board_shows_the_files_and_refuses_changes() {
    let files = two_tickets();
    let (broken, _archive, dir) = kept_board(files.path()).await;
    rusqlite::Connection::open(dir.path().join("jarvis.sqlite3"))
        .and_then(|connection| connection.execute_batch("DROP TABLE board_moves"))
        .expect("the table goes");
    let cases = [
        (
            Board::new(files.path().to_owned(), None),
            "the archive is not open",
        ),
        (broken, "no such table: board_moves"),
    ];
    for (board, cause) in cases {
        let (panels, mut shown) = panels(1);

        let reply = show_board(&panels, &board).await;

        let printed = texts(&reply.printed);
        assert_eq!(printed.len(), 2, "{printed:?}");
        assert!(printed[0].contains(cause), "{printed:?}");
        assert_eq!(printed[1], "Showing the board.");
        assert_eq!(titles(next_board(&mut shown).await.todo()), ["A"]);

        let change = move_card("e/01-a", BoardColumnName::Doing);
        let warning = change_board(&panels, &board, &change).await;

        assert_eq!(
            next(&mut shown).await,
            ToOrb::BoardRefused {
                card: id("e/01-a"),
                reason: "I cannot save that right now.".to_owned(),
            }
        );
        let Some(Notice::Warning(warning)) = warning else {
            panic!("the terminal is warned: {warning:?}");
        };
        assert!(warning.contains(cause), "{warning}");
    }
}

#[tokio::test]
async fn a_change_after_the_board_was_closed_is_kept_and_opens_nothing() {
    let mut rig = on_screen().await;
    rig.panels.close().await.expect("the panels run");
    assert_eq!(next(&mut rig.shown).await, ToOrb::HidePanel {});

    for change in [
        move_card("e/02-b", BoardColumnName::Bin),
        move_card("e/01-a", BoardColumnName::Done),
    ] {
        assert_eq!(rig.change(change).await, None);
    }

    // The next thing the screen is sent is the board asked for now.
    show_board(&rig.panels, &rig.board).await;
    let board = next_board(&mut rig.shown).await;
    assert_eq!(titles(board.bin()), ["B"]);
    assert!(rig.shown.try_recv().is_err());
}

#[tokio::test]
async fn changes_are_taken_one_after_the_other_and_none_replaces_another() {
    let mut rig = on_screen().await;
    let (changes, queue) = mpsc::channel(8);
    for change in [
        tick("e/01-a", 1, true),
        tick("e/01-a", 2, true),
        move_card("e/01-a", BoardColumnName::Done),
        move_card("e/02-b", BoardColumnName::Waiting),
    ] {
        changes.send(change).await.expect("has room");
    }
    drop(changes);

    // Returns once the queue is closed and empty.
    serve_board(queue, &rig.panels, &rig.board).await;

    let mut boards = Vec::new();
    for _ in 0..4 {
        boards.push(next_board(&mut rig.shown).await);
    }
    assert_eq!(titles(boards[3].done()), ["A"]);
    assert_eq!(titles(boards[3].waiting()), ["B"]);
    assert_eq!(boards[0].todo().cards[0].met, 1);
}
