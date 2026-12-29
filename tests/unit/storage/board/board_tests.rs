use std::path::Path;

use tempfile::TempDir;

use super::*;
use crate::storage::{schema, sqlite_vec};

/// Opens the file the way `ConversationArchive::open` does.
async fn open(path: &Path) -> BoardRepository {
    sqlite_vec::register();
    let connection = tokio_rusqlite::Connection::open(path)
        .await
        .expect("database opens");
    connection
        .call(|connection| schema::initialize(connection, 1))
        .await
        .expect("schema initializes");
    BoardRepository { connection }
}

struct Fixture {
    board: BoardRepository,
    _dir: TempDir,
}

impl Fixture {
    async fn new() -> Self {
        let dir = TempDir::new().expect("a directory");
        let board = open(&dir.path().join("board.sqlite3")).await;
        Self { board, _dir: dir }
    }

    async fn edit(&self, edit: BoardEdit) -> KeptChanges {
        self.board
            .edit(edit, FinishedRows::default())
            .await
            .expect("the edit is kept")
    }
}

fn move_card(card: &str, to: KeptPlace, file_said: &str) -> BoardEdit {
    BoardEdit::KeepMove {
        card: card.to_owned(),
        to,
        file_said: file_said.to_owned(),
    }
}

fn tick(card: &str, check_text: &str, met: bool) -> BoardEdit {
    BoardEdit::KeepTick {
        card: card.to_owned(),
        check_text: check_text.to_owned(),
        met,
    }
}

/// The moves without their ids, oldest first.
fn moves(kept: &KeptChanges) -> Vec<(&str, KeptPlace, &str)> {
    let mut moves: Vec<&KeptMove> = kept.moves.iter().collect();
    moves.sort_by_key(|row| row.id);
    moves
        .into_iter()
        .map(|row| (row.card.as_str(), row.to, row.file_said.as_str()))
        .collect()
}

fn ticks(kept: &KeptChanges) -> Vec<(&str, &str, bool)> {
    kept.ticks
        .iter()
        .map(|row| (row.card.as_str(), row.check_text.as_str(), row.met))
        .collect()
}

#[tokio::test]
async fn every_place_is_kept_and_read_back() {
    use KeptPlace::{Bin, Doing, Done, Todo, Waiting};
    let fixture = Fixture::new().await;
    for (card, to) in [
        ("a", Todo),
        ("b", Doing),
        ("c", Waiting),
        ("d", Done),
        ("e", Bin),
    ] {
        fixture.edit(move_card(card, to, "planned")).await;
    }

    let kept = fixture.board.kept().await.expect("reads");

    assert_eq!(
        moves(&kept),
        [
            ("a", Todo, "planned"),
            ("b", Doing, "planned"),
            ("c", Waiting, "planned"),
            ("d", Done, "planned"),
            ("e", Bin, "planned"),
        ]
    );
    assert!(kept.ticks.is_empty());
}

#[tokio::test]
async fn a_card_moved_again_has_one_row_and_counts_as_the_newest_move() {
    let fixture = Fixture::new().await;
    fixture
        .edit(move_card("a", KeptPlace::Doing, "ready-for-agent"))
        .await;
    fixture
        .edit(move_card("b", KeptPlace::Doing, "ready-for-agent"))
        .await;

    let kept = fixture
        .edit(move_card("a", KeptPlace::Bin, "ready-for-agent"))
        .await;

    assert_eq!(
        moves(&kept),
        [
            ("b", KeptPlace::Doing, "ready-for-agent"),
            ("a", KeptPlace::Bin, "ready-for-agent"),
        ]
    );
}

#[tokio::test]
async fn a_tick_is_kept_by_card_and_text_and_the_last_wish_wins() {
    let fixture = Fixture::new().await;
    fixture.edit(tick("a", "It opens", true)).await;
    fixture.edit(tick("a", "It closes", true)).await;
    fixture.edit(tick("b", "It opens", true)).await;

    let kept = fixture.edit(tick("a", "It opens", false)).await;

    assert_eq!(
        ticks(&kept),
        [
            ("a", "It closes", true),
            ("b", "It opens", true),
            ("a", "It opens", false),
        ]
    );
}

#[tokio::test]
async fn a_dropped_move_or_tick_takes_only_its_own_row() {
    let fixture = Fixture::new().await;
    fixture.edit(move_card("a", KeptPlace::Bin, "done")).await;
    fixture.edit(move_card("b", KeptPlace::Bin, "done")).await;
    fixture.edit(tick("a", "x", true)).await;
    fixture.edit(tick("a", "y", true)).await;

    fixture
        .edit(BoardEdit::DropMove {
            card: "a".to_owned(),
        })
        .await;
    let kept = fixture
        .edit(BoardEdit::DropTick {
            card: "a".to_owned(),
            check_text: "x".to_owned(),
        })
        .await;

    assert_eq!(moves(&kept), [("b", KeptPlace::Bin, "done")]);
    assert_eq!(ticks(&kept), [("a", "y", true)]);
}

#[tokio::test]
async fn finished_rows_go_by_id_so_a_newer_one_stays() {
    let fixture = Fixture::new().await;
    let kept = fixture.edit(move_card("a", KeptPlace::Bin, "done")).await;
    let old_move = kept.moves[0].id;
    let kept = fixture.edit(tick("a", "x", true)).await;
    let old_tick = kept.ticks[0].id;
    // Both are changed again after they were read.
    fixture.edit(move_card("a", KeptPlace::Doing, "done")).await;
    fixture.edit(tick("a", "x", false)).await;
    let finished = FinishedRows {
        moves: vec![old_move],
        ticks: vec![old_tick],
    };

    fixture
        .board
        .forget(finished.clone())
        .await
        .expect("forgets");
    let kept = fixture.board.kept().await.expect("reads");
    assert_eq!(moves(&kept), [("a", KeptPlace::Doing, "done")]);
    assert_eq!(ticks(&kept), [("a", "x", false)]);

    // The ids of the rows as they are now do delete them, in the edit too.
    let finished = FinishedRows {
        moves: vec![kept.moves[0].id],
        ticks: vec![kept.ticks[0].id],
    };
    let kept = fixture
        .board
        .edit(move_card("b", KeptPlace::Bin, "done"), finished)
        .await
        .expect("the edit is kept");
    assert_eq!(moves(&kept), [("b", KeptPlace::Bin, "done")]);
    assert!(kept.ticks.is_empty());
}

#[tokio::test]
async fn what_was_kept_is_there_after_the_database_is_opened_again() {
    let dir = TempDir::new().expect("a directory");
    let path = dir.path().join("board.sqlite3");
    let board = open(&path).await;
    board
        .edit(
            move_card("a", KeptPlace::Waiting, "in-progress"),
            FinishedRows::default(),
        )
        .await
        .expect("keeps");
    board
        .edit(tick("a", "x", true), FinishedRows::default())
        .await
        .expect("keeps");
    board.connection.close().await.expect("closes");

    let kept = open(&path).await.kept().await.expect("reads");

    assert_eq!(moves(&kept), [("a", KeptPlace::Waiting, "in-progress")]);
    assert_eq!(ticks(&kept), [("a", "x", true)]);
}
