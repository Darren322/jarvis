use std::path::PathBuf;

use tempfile::TempDir;

use super::erase_rows;
use crate::storage::sqlite_vec::{EMBEDDING_DIMENSIONS, vector_blob};
use crate::storage::{
    ArchiveOutcome, CodeRunReport, ConversationArchive, FactOrigin, Marking, MarkingAll,
    MemoryEligibility, MemoryId, MemoryRepository, ModelStageReport, SessionId, SourceId, Speaker,
    StorageError, ToolOutcome, ToolReport, TurnKind, TurnReport,
};

const MODEL: &str = "test-model";
/// A made-up word the porter stemmer leaves alone, sharing no start with another
/// word here: FTS5 keeps only the end of a term that starts like its neighbour.
const RARE: &str = "qxvorpal";
/// The one value of the deleted conversation's vectors, found again as bytes.
const MARKER: f32 = 0.123_456_79;

const MARKED: &str = "SELECT COUNT(*) FROM sessions WHERE deleted_at_unix_ms IS NOT NULL";

struct Fixture {
    _directory: TempDir,
    path: PathBuf,
    archive: ConversationArchive,
    memory: MemoryRepository,
}

/// One archived turn: its session, its id and its source.
#[derive(Clone, Copy)]
struct Said {
    session: SessionId,
    turn: i64,
    source: SourceId,
}

impl Fixture {
    async fn open() -> Self {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let path = directory.path().join("jarvis.sqlite3");
        let archive = ConversationArchive::open(&path)
            .await
            .expect("archive opens");
        let memory = archive.memory_repository();
        Self {
            _directory: directory,
            path,
            archive,
            memory,
        }
    }

    async fn new_conversation(&mut self) {
        self.archive = self.archive.next_session().await.expect("a new session");
    }

    async fn say(&self, said: &str, answered: &str, recalled: &[SourceId]) -> Said {
        let receipt = self
            .archive
            .append_turn(
                said,
                ArchiveOutcome::Completed(answered.to_owned()),
                MemoryEligibility::Eligible,
                recalled,
                Some(report()),
            )
            .await
            .expect("turn is archived");
        let turn = receipt.turn_id.0;
        let session = self
            .sql(move |connection| {
                connection.query_row(
                    "SELECT session_id FROM turns WHERE id = ?1",
                    [turn],
                    |row| row.get(0),
                )
            })
            .await;
        Said {
            session: SessionId(session),
            turn,
            source: receipt.source_id.expect("an eligible turn has a source"),
        }
    }

    async fn sql<T: Send + 'static>(
        &self,
        run: impl FnOnce(&mut rusqlite::Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> T {
        self.memory
            .connection
            .call(run)
            .await
            .expect("the test's SQL runs")
    }

    /// Gives every memory a vector: the marker direction for those of `marked`,
    /// which is also the one the tests search near.
    async fn embed_all(&self, marked: &[SourceId]) {
        loop {
            let pending = self
                .memory
                .pending_embeddings(MODEL, 32)
                .await
                .expect("pending rows are read");
            if pending.is_empty() {
                return;
            }
            for (id, _) in pending {
                let source = self.source_of(id).await;
                let vector = if marked.contains(&source) {
                    marker_vector()
                } else {
                    other_vector()
                };
                self.memory
                    .store_embedding(id, MODEL, vector)
                    .await
                    .expect("vector is stored");
            }
        }
    }

    async fn source_of(&self, id: MemoryId) -> SourceId {
        self.sql(move |connection| {
            connection.query_row(
                "SELECT source_id FROM memories WHERE id = ?1",
                [id.0],
                |row| row.get(0).map(SourceId),
            )
        })
        .await
    }

    async fn keyword(&self, word: &str, speaker: Speaker) -> Vec<MemoryId> {
        self.memory
            .search_keyword(word.to_owned(), speaker, 50)
            .await
            .expect("keyword search runs")
    }

    async fn nearest(&self, speaker: Speaker, limit: usize) -> Vec<MemoryId> {
        self.memory
            .search_vector(marker_vector(), MODEL, speaker, limit)
            .await
            .expect("vector search runs")
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    }

    /// Everything a reader of the archive can see, to compare before and after.
    async fn seen(&self) -> String {
        let every_id: Vec<MemoryId> = self
            .sql(|connection| {
                connection
                    .prepare("SELECT id FROM memories ORDER BY id")?
                    .query_map([], |row| row.get(0).map(MemoryId))?
                    .collect()
            })
            .await;
        let facts = self.archive.facts_repository();
        format!(
            "{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}",
            self.keyword(RARE, Speaker::Darren).await,
            self.keyword(RARE, Speaker::Jarvis).await,
            self.nearest(Speaker::Darren, 50).await,
            self.nearest(Speaker::Jarvis, 50).await,
            self.memory.hydrate(every_id).await,
            self.memory.list_memories(None, 50).await,
            self.memory.stats(MODEL).await,
            facts.next_unexamined_turn(&[]).await,
            self.archive.activity_repository().activity(0, 50).await,
        )
    }

    /// Marks it as if nothing were going on, whatever was opened here last.
    async fn mark(&self, session: SessionId) -> Marking {
        self.memory
            .mark_conversation_deleted(session, tokio::sync::watch::channel(None).1)
            .await
            .expect("the mark is asked for")
    }

    async fn restore(&self, session: SessionId) -> bool {
        self.memory
            .restore_conversations(vec![session])
            .await
            .expect("the mark is taken away")
    }

    async fn erase(&self) {
        self.memory
            .erase_deleted_conversations()
            .await
            .expect("the marked conversations are erased");
    }

    async fn count(&self, sql: &'static str) -> i64 {
        self.sql(move |connection| connection.query_row(sql, [], |row| row.get(0)))
            .await
    }

    /// The tables and indexed words that still hold `word`, whatever its case.
    async fn places_holding(&self, word: &'static str) -> Vec<String> {
        self.sql(move |connection| {
            let tables: Vec<String> = connection
                .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut holding = Vec::new();
            for table in tables {
                let mut statement = connection.prepare(&format!("SELECT * FROM \"{table}\""))?;
                let columns = statement.column_count();
                let mut rows = statement.query([])?;
                while let Some(row) = rows.next()? {
                    for column in 0..columns {
                        let bytes = match row.get_ref(column)? {
                            rusqlite::types::ValueRef::Text(bytes)
                            | rusqlite::types::ValueRef::Blob(bytes) => bytes,
                            _ => continue,
                        };
                        if holds(bytes, word.as_bytes()) {
                            holding.push(table.clone());
                        }
                    }
                }
            }
            connection.execute_batch(
                "CREATE VIRTUAL TABLE temp.terms USING fts5vocab(main, memories_fts, 'row')",
            )?;
            let terms: i64 = connection.query_row(
                "SELECT COUNT(*) FROM temp.terms WHERE instr(term, ?1) > 0",
                [word],
                |row| row.get(0),
            )?;
            connection.execute_batch("DROP TABLE temp.terms")?;
            if terms > 0 {
                holding.push("the full-text terms".to_owned());
            }
            holding.dedup();
            Ok(holding)
        })
        .await
    }

    /// Whether the database file, or its write-ahead log, holds `needle`.
    fn file_holds(&self, needle: &[u8]) -> bool {
        let mut wal = self.path.clone().into_os_string();
        wal.push("-wal");
        [self.path.clone(), PathBuf::from(wal)]
            .iter()
            .filter_map(|file| std::fs::read(file).ok())
            .any(|bytes| holds(&bytes, needle))
    }
}

fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

fn marker_vector() -> Vec<f32> {
    let mut vector = vec![0.0; EMBEDDING_DIMENSIONS];
    vector[..16].fill(MARKER);
    vector
}

fn other_vector() -> Vec<f32> {
    let mut vector = vec![0.0; EMBEDDING_DIMENSIONS];
    vector[100] = 1.0;
    vector
}

/// Eight of the marker's values, as they lie in a stored vector.
fn marker_bytes() -> Vec<u8> {
    vector_blob(&[MARKER; 8])
}

fn report() -> TurnReport {
    TurnReport {
        kind: TurnKind::Prompt,
        total: std::time::Duration::from_secs(1),
        searched_memory: false,
        tool: Some(ToolReport {
            name: "current_time".to_owned(),
            outcome: ToolOutcome::Success,
            elapsed: None,
        }),
        stages: vec![ModelStageReport {
            elapsed: None,
            first_text: None,
            input_tokens: Some(1),
            cached_input_tokens: None,
            output_tokens: None,
        }],
    }
}

/// An older conversation that stays, the one to delete, and a later one that
/// recalled it and another that recalled the later one.
struct Story {
    fixture: Fixture,
    kept: Said,
    deleted: Said,
    recalling: Said,
    recalling_that: Said,
}

impl Story {
    async fn told() -> Self {
        let mut fixture = Fixture::open().await;
        let kept = fixture
            .say("I water the fern on Mondays", "Noted.", &[])
            .await;
        fixture.new_conversation().await;
        let deleted = fixture
            .say(
                &format!("my secret word is {RARE}"),
                &format!("{RARE} it is."),
                &[],
            )
            .await;
        fixture
            .archive
            .append_code_turn(
                &format!("where is {RARE} in your code"),
                ArchiveOutcome::Completed(format!("{RARE} is nowhere.")),
                CodeRunReport {
                    model: "a-model".to_owned(),
                    requests: 1,
                    tokens: None,
                    files: vec!["src/lib.rs".to_owned()],
                    elapsed: std::time::Duration::from_secs(1),
                },
            )
            .await
            .expect("code turn is archived");
        // As the titles of sessions 04 would.
        let (session, title) = (deleted.session.0, format!("The {RARE} word"));
        fixture
            .sql(move |connection| {
                connection.execute(
                    "UPDATE sessions SET title = ?2 WHERE id = ?1",
                    rusqlite::params![session, title],
                )
            })
            .await;
        fixture.new_conversation().await;
        let recalling = fixture
            .say("tell me more", "Something about ferns.", &[deleted.source])
            .await;
        let recalling_that = fixture
            .say("and again", "Still ferns.", &[recalling.source])
            .await;
        fixture.embed_all(&[deleted.source]).await;
        // As a new embedder would: the first vectors stay behind in free slots.
        fixture
            .memory
            .reset_embeddings()
            .await
            .expect("vectors are dropped");
        fixture.embed_all(&[deleted.source]).await;
        fixture
            .archive
            .facts_repository()
            .insert("Darren likes ferns", FactOrigin::Stated)
            .await
            .expect("the fact is added");
        Self {
            fixture,
            kept,
            deleted,
            recalling,
            recalling_that,
        }
    }
}

#[tokio::test]
async fn a_marked_conversation_is_hidden_from_every_read() {
    let story = Story::told().await;
    let fixture = &story.fixture;
    assert!(!fixture.keyword(RARE, Speaker::Darren).await.is_empty());
    assert!(!fixture.keyword(RARE, Speaker::Jarvis).await.is_empty());

    fixture.mark(story.deleted.session).await;

    let seen = fixture.seen().await;
    assert!(!seen.contains(RARE), "{seen}");
    assert_eq!(fixture.keyword(RARE, Speaker::Darren).await, []);
    assert_eq!(fixture.keyword(RARE, Speaker::Jarvis).await, []);
    for speaker in [Speaker::Darren, Speaker::Jarvis] {
        for id in fixture.nearest(speaker, 50).await {
            assert_ne!(fixture.source_of(id).await, story.deleted.source);
        }
    }
    let stats = fixture.memory.stats(MODEL).await.expect("stats are read");
    assert_eq!((stats.memories, stats.conversation_sources), (3, 3));
}

#[tokio::test]
async fn a_marked_conversation_takes_none_of_a_vector_searchs_places() {
    let story = Story::told().await;
    let fixture = &story.fixture;
    assert_eq!(fixture.nearest(Speaker::Darren, 1).await.len(), 1);

    fixture.mark(story.deleted.session).await;

    // Its memory is the nearest of all, and one place was asked for.
    let found = fixture.nearest(Speaker::Darren, 1).await;
    assert_eq!(found.len(), 1);
    assert_ne!(fixture.source_of(found[0]).await, story.deleted.source);
}

#[tokio::test]
async fn a_vector_search_never_asks_for_more_neighbours_than_sqlite_vec_takes() {
    let story = Story::told().await;
    let fixture = &story.fixture;
    let source = story.deleted.source.0;
    // As many hidden rows as the largest `k`, so one more would be refused.
    fixture
        .sql(move |connection| {
            connection.execute(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 4096)
                 INSERT INTO memories (source_id, kind, text, created_at_unix_ms)
                 SELECT ?1, 'excerpt', 'filler', 0 FROM n",
                [source],
            )
        })
        .await;

    fixture.mark(story.deleted.session).await;

    assert_eq!(fixture.nearest(Speaker::Darren, 1).await.len(), 1);
}

#[tokio::test]
async fn a_marked_conversation_is_neither_embedded_nor_examined() {
    let mut fixture = Fixture::open().await;
    let said = fixture.say("remember the blue door", "Fine.", &[]).await;
    fixture.new_conversation().await;
    let facts = fixture.archive.facts_repository();
    let pending = fixture
        .memory
        .pending_embeddings(MODEL, 32)
        .await
        .expect("pending rows are read");
    assert_eq!(pending.len(), 2);

    fixture.mark(said.session).await;

    assert_eq!(
        fixture.memory.pending_embeddings(MODEL, 32).await.ok(),
        Some(Vec::new())
    );
    // Asked for before the tap, and back after it.
    let stored = fixture
        .memory
        .store_embedding(pending[0].0, MODEL, other_vector())
        .await
        .expect("the store runs");
    assert!(!stored);
    assert_eq!(
        fixture.count("SELECT COUNT(*) FROM memory_vectors").await,
        0
    );
    let examined = facts
        .finish_examination(crate::storage::TurnId(said.turn), vec!["A door".to_owned()])
        .await
        .expect("the examination runs");
    assert!(examined.noted.is_empty());
    assert_eq!(facts.next_unexamined_turn(&[]).await.ok(), Some(None));

    fixture.restore(said.session).await;

    assert!(
        facts
            .next_unexamined_turn(&[])
            .await
            .expect("the next turn is read")
            .is_some()
    );
}

#[tokio::test]
async fn taking_the_mark_away_puts_everything_back() {
    let story = Story::told().await;
    let fixture = &story.fixture;
    let before = fixture.seen().await;

    fixture.mark(story.deleted.session).await;
    fixture.mark(story.deleted.session).await;
    assert_ne!(fixture.seen().await, before);
    fixture.restore(story.deleted.session).await;
    fixture.restore(story.deleted.session).await;

    assert_eq!(fixture.seen().await, before);
    fixture.erase().await;
    assert_eq!(fixture.seen().await, before);
}

#[tokio::test]
async fn an_erased_conversation_leaves_no_word_and_no_vector_anywhere() {
    let story = Story::told().await;
    let fixture = &story.fixture;
    // The controls: each of these looks can find what it looks for.
    let holding = fixture.places_holding(RARE).await;
    for place in [
        "sessions",
        "turns",
        "memories",
        "memories_fts_data",
        "the full-text terms",
    ] {
        assert!(holding.iter().any(|held| held == place), "{holding:?}");
    }
    assert!(fixture.file_holds(RARE.as_bytes()));
    assert!(fixture.file_holds(&marker_bytes()));

    fixture.mark(story.deleted.session).await;
    fixture.erase().await;

    assert_eq!(fixture.places_holding(RARE).await, Vec::<String>::new());
    assert!(!fixture.file_holds(RARE.as_bytes()));
    assert!(!fixture.file_holds(&marker_bytes()));
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM sessions WHERE deleted_at_unix_ms IS NOT NULL")
            .await,
        0
    );
    assert_eq!(fixture.count("SELECT COUNT(*) FROM code_runs").await, 0);
    assert_eq!(
        fixture.count("SELECT COUNT(*) FROM code_run_files").await,
        0
    );
    assert_eq!(fixture.count("SELECT COUNT(*) FROM turns").await, 3);
    assert_eq!(fixture.count("SELECT COUNT(*) FROM turn_reports").await, 3);
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM turn_report_stages")
            .await,
        3
    );
    let facts = fixture
        .archive
        .facts_repository()
        .list()
        .await
        .expect("facts are listed");
    assert_eq!(facts.len(), 1);
}

#[tokio::test]
async fn a_conversation_that_recalled_the_erased_one_keeps_its_turns_and_words() {
    let story = Story::told().await;
    let fixture = &story.fixture;

    fixture.mark(story.deleted.session).await;
    fixture.erase().await;

    let turns: Vec<i64> = fixture
        .sql(|connection| {
            connection
                .prepare("SELECT id FROM turns ORDER BY id")?
                .query_map([], |row| row.get(0))?
                .collect()
        })
        .await;
    assert_eq!(
        turns,
        [
            story.kept.turn,
            story.recalling.turn,
            story.recalling_that.turn
        ]
    );
    // Only the link to what is gone is lost.
    let links: Vec<(i64, i64)> = fixture
        .sql(|connection| {
            connection
                .prepare("SELECT source_id, depends_on_source_id FROM source_links")?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect()
        })
        .await;
    assert_eq!(
        links,
        [(story.recalling_that.source.0, story.recalling.source.0)]
    );
    // Their exchanges could repeat it, as with a forgotten source; his words stay.
    let kinds: Vec<(i64, String)> = fixture
        .sql(|connection| {
            connection
                .prepare("SELECT source_id, conversation_text FROM memories ORDER BY id")?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect()
        })
        .await;
    assert_eq!(
        kinds,
        [
            (story.kept.source.0, "user".to_owned()),
            (story.kept.source.0, "exchange".to_owned()),
            (story.recalling.source.0, "user".to_owned()),
            (story.recalling_that.source.0, "user".to_owned()),
        ]
    );
    // What is left is still searched, by word and by meaning, in the new file.
    assert_eq!(fixture.keyword("fern", Speaker::Darren).await.len(), 1);
    assert_eq!(fixture.nearest(Speaker::Darren, 50).await.len(), 3);
    assert_eq!(fixture.nearest(Speaker::Jarvis, 50).await.len(), 1);
}

#[tokio::test]
async fn what_was_marked_before_a_stop_is_erased_after_it() {
    let story = Story::told().await;
    story.fixture.mark(story.deleted.session).await;
    let Story { fixture, .. } = story;
    fixture
        .memory
        .connection
        .clone()
        .close()
        .await
        .expect("the archive closes");
    let archive = ConversationArchive::open(&fixture.path)
        .await
        .expect("archive opens again");
    let fixture = Fixture {
        memory: archive.memory_repository(),
        archive,
        ..fixture
    };

    fixture.erase().await;

    assert_eq!(fixture.places_holding(RARE).await, Vec::<String>::new());
    assert!(!fixture.file_holds(RARE.as_bytes()));
}

#[tokio::test]
async fn a_stop_after_the_rows_are_gone_still_rewrites_the_file() {
    let story = Story::told().await;
    let fixture = &story.fixture;
    fixture.mark(story.deleted.session).await;
    fixture.sql(erase_rows).await;
    assert!(
        fixture.file_holds(RARE.as_bytes()),
        "deleted rows leave their words in the file"
    );

    // Too late for an undo: it must not drop what is left to do.
    fixture.restore(story.deleted.session).await;
    fixture.erase().await;

    assert!(!fixture.file_holds(RARE.as_bytes()));
    assert!(!fixture.file_holds(&marker_bytes()));
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM sessions WHERE deleted_at_unix_ms IS NOT NULL")
            .await,
        0
    );
}

#[tokio::test]
async fn a_write_ahead_log_keeps_no_word_either() {
    let story = Story::told().await;
    let fixture = &story.fixture;
    fixture
        .sql(|connection| {
            connection.query_row("PRAGMA journal_mode = WAL", [], |row| {
                row.get::<_, String>(0)
            })
        })
        .await;
    fixture.say("something after the switch", "Yes.", &[]).await;
    fixture.mark(story.deleted.session).await;

    fixture.erase().await;

    assert!(!fixture.file_holds(RARE.as_bytes()));
    assert!(!fixture.file_holds(&marker_bytes()));
}

#[tokio::test]
async fn unknown_ids_and_repeats_change_nothing() {
    let story = Story::told().await;
    let fixture = &story.fixture;
    let before = fixture.seen().await;

    assert_eq!(fixture.mark(SessionId(9_999)).await, Marking::Gone);
    assert!(!fixture.restore(SessionId(9_999)).await);
    fixture.erase().await;
    assert_eq!(fixture.seen().await, before);

    fixture.mark(story.deleted.session).await;
    fixture.erase().await;
    let after = fixture.seen().await;
    assert_eq!(fixture.mark(story.deleted.session).await, Marking::Gone);
    fixture.erase().await;
    assert!(!fixture.restore(story.deleted.session).await);

    assert_eq!(fixture.seen().await, after);
}

#[tokio::test]
async fn the_mark_names_what_it_hid_and_the_present_conversation_takes_none() {
    let mut fixture = Fixture::open().await;
    let said = fixture.say("hello there", "Hello.", &[]).await;
    let present = fixture.archive.conversations_repository().present();
    let before = fixture.seen().await;
    let mark = async |fixture: &Fixture| {
        fixture
            .memory
            .mark_conversation_deleted(said.session, present.clone())
            .await
            .expect("the mark is asked for")
    };

    assert_eq!(mark(&fixture).await, Marking::Present);
    assert_eq!(fixture.seen().await, before);

    fixture.new_conversation().await;
    let title = "hello there".to_owned();
    assert_eq!(mark(&fixture).await, Marking::Marked { title });
    assert_eq!(mark(&fixture).await, Marking::Gone);
    assert!(fixture.restore(said.session).await);
}

#[tokio::test]
async fn nothing_can_be_added_to_a_marked_or_erased_conversation() {
    let fixture = Fixture::open().await;
    let said = fixture.say("hello there", "Hello.", &[]).await;
    let append = || {
        fixture.archive.append_turn(
            "one more thing",
            ArchiveOutcome::Completed("Yes?".to_owned()),
            MemoryEligibility::Eligible,
            &[],
            None,
        )
    };

    fixture.mark(said.session).await;
    assert!(matches!(
        append().await,
        Err(StorageError::ConversationDeleted)
    ));
    assert_eq!(fixture.count("SELECT COUNT(*) FROM turns").await, 1);

    fixture.restore(said.session).await;
    assert!(append().await.is_ok());

    fixture.mark(said.session).await;
    fixture.erase().await;
    assert!(matches!(
        append().await,
        Err(StorageError::ConversationDeleted)
    ));
    assert_eq!(fixture.count("SELECT COUNT(*) FROM turns").await, 0);
}

/// The ids marked, of those asked for, with nothing going on.
async fn mark_all(fixture: &Fixture, ids: &[SessionId]) -> MarkingAll {
    fixture
        .memory
        .mark_conversations_deleted(ids.to_vec(), tokio::sync::watch::channel(None).1)
        .await
        .expect("the marks are asked for")
}

/// `ids` were marked, and the list had each of them.
fn all_listed(ids: Vec<SessionId>) -> MarkingAll {
    let listed = ids.len();
    MarkingAll::Marked { ids, listed }
}

async fn listed(fixture: &Fixture) -> Vec<SessionId> {
    let mut ids = fixture
        .archive
        .conversations_repository()
        .listed_ids()
        .await
        .expect("the list is read");
    ids.sort_by_key(|id| id.0);
    ids
}

#[tokio::test]
async fn marking_several_takes_those_still_listed_and_the_undo_puts_back_only_them() {
    let story = Story::told().await;
    let fixture = &story.fixture;
    let (kept, deleted, recalling) = (
        story.kept.session,
        story.deleted.session,
        story.recalling.session,
    );
    assert_eq!(listed(fixture).await, [kept, deleted, recalling]);
    // One deleted before, whose erase has not happened yet.
    fixture.mark(deleted).await;

    let marked = mark_all(fixture, &[kept, deleted, recalling, SessionId(9_999)]).await;

    assert_eq!(marked, all_listed(vec![kept, recalling]));
    assert_eq!(listed(fixture).await, []);
    let back = fixture
        .memory
        .restore_conversations(vec![kept, recalling])
        .await;
    assert!(back.expect("the marks are taken away"));
    assert_eq!(
        listed(fixture).await,
        [kept, recalling],
        "not the earlier one"
    );
    assert_eq!(mark_all(fixture, &[]).await, all_listed(Vec::new()));
}

#[tokio::test]
async fn none_of_several_is_marked_when_one_is_the_present_one() {
    let mut fixture = Fixture::open().await;
    let older = fixture.say("an older one", "Yes.", &[]).await;
    fixture.new_conversation().await;
    let going_on = fixture.say("this one", "Yes.", &[]).await;
    let present = fixture.archive.conversations_repository().present();
    let ids = vec![older.session, going_on.session];
    let mark = async |fixture: &Fixture| {
        fixture
            .memory
            .mark_conversations_deleted(ids.clone(), present.clone())
            .await
            .expect("the marks are asked for")
    };

    assert_eq!(mark(&fixture).await, MarkingAll::Present);
    assert_eq!(listed(&fixture).await, ids);

    fixture.new_conversation().await;
    let newer = fixture.say("said since", "Yes.", &[]).await;
    assert_eq!(mark(&fixture).await, all_listed(ids.clone()));
    assert_eq!(
        listed(&fixture).await,
        [newer.session],
        "it was not asked for"
    );
}

/// A conversation he had forgotten is on no list, and its words are still archived.
#[tokio::test]
async fn marking_all_takes_older_ones_that_are_not_listed_and_the_undo_puts_them_back() {
    let mut fixture = Fixture::open().await;
    let forgotten = fixture.say("a word: qxvorpal", "Yes.", &[]).await;
    fixture.new_conversation().await;
    let shown = fixture.say("an older one", "Yes.", &[]).await;
    fixture.new_conversation().await;
    let since = fixture.say("forgotten since", "Yes.", &[]).await;
    for source in [forgotten.source, since.source] {
        fixture
            .memory
            .forget_source(source)
            .await
            .expect("it is forgotten");
    }
    assert_eq!(listed(&fixture).await, [shown.session]);
    let both = MarkingAll::Marked {
        ids: vec![shown.session, forgotten.session],
        listed: 1,
    };

    assert_eq!(mark_all(&fixture, &[shown.session]).await, both);
    let back = fixture
        .memory
        .restore_conversations(vec![shown.session, forgotten.session])
        .await;
    assert!(back.expect("the marks are taken away"));
    assert_eq!(fixture.count(MARKED).await, 0);

    let going_on = tokio::sync::watch::channel(Some(forgotten.session)).1;
    let marked = fixture
        .memory
        .mark_conversations_deleted(vec![shown.session], going_on)
        .await
        .expect("the marks are asked for");
    assert_eq!(
        marked,
        all_listed(vec![shown.session]),
        "not the present one"
    );

    assert_eq!(
        mark_all(&fixture, &[shown.session]).await,
        all_listed(vec![])
    );
    fixture
        .memory
        .restore_conversations(vec![shown.session])
        .await
        .expect("it is back");
    assert_eq!(mark_all(&fixture, &[shown.session]).await, both);
    fixture.erase().await;
    assert!(!fixture.file_holds(RARE.as_bytes()));
    assert_eq!(
        fixture.count("SELECT COUNT(*) FROM turns").await,
        1,
        "the one said since"
    );
}

#[tokio::test]
async fn when_one_mark_fails_none_is_kept() {
    let story = Story::told().await;
    let fixture = &story.fixture;
    let before = listed(fixture).await;
    let last = story.recalling.session.0;
    fixture
        .sql(move |connection| {
            connection.execute_batch(&format!(
                "CREATE TRIGGER no_last BEFORE UPDATE OF deleted_at_unix_ms ON sessions
                 WHEN old.id = {last} BEGIN SELECT RAISE(ABORT, 'full'); END;"
            ))
        })
        .await;

    let marked = fixture
        .memory
        .mark_conversations_deleted(before.clone(), tokio::sync::watch::channel(None).1)
        .await;

    assert!(marked.is_err(), "{marked:?}");
    assert_eq!(listed(fixture).await, before);
}

#[tokio::test]
async fn when_all_are_marked_and_erased_after_a_stop_only_the_facts_are_left() {
    let story = Story::told().await;
    let all = listed(&story.fixture).await;
    mark_all(&story.fixture, &all).await;
    let Story { fixture, .. } = story;
    fixture
        .memory
        .connection
        .clone()
        .close()
        .await
        .expect("the archive closes");
    let archive = ConversationArchive::open(&fixture.path)
        .await
        .expect("archive opens again");
    let fixture = Fixture {
        memory: archive.memory_repository(),
        archive,
        ..fixture
    };

    fixture.erase().await;

    for word in [RARE, "fern on Mondays", "tell me more"] {
        assert!(!fixture.file_holds(word.as_bytes()), "{word}");
    }
    assert_eq!(fixture.count("SELECT COUNT(*) FROM turns").await, 0);
    assert_eq!(fixture.count("SELECT COUNT(*) FROM memories").await, 0);
    assert_eq!(fixture.count("SELECT COUNT(*) FROM facts").await, 1);
}
