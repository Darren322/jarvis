use std::{error::Error, path::PathBuf};

use crate::storage::{
    ArchiveOutcome, ConversationArchive, ForgetReceipt, ImportState, MemoryEligibility, MemoryId,
    MemoryKind, MemoryRepository, MemorySaveState, SourceId, Speaker, StorageError,
};

const MODEL: &str = "test-model";
const OTHER_MODEL: &str = "other-model";

fn database_path(label: &str) -> PathBuf {
    let name = format!(
        "jarvis-storage-memory-{label}-{}-{}.sqlite3",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock is after Unix epoch")
            .as_nanos()
    );
    std::env::temp_dir().join(name)
}

struct Fixture {
    path: PathBuf,
    archive: ConversationArchive,
    repository: MemoryRepository,
}

impl Fixture {
    async fn open(label: &str) -> Self {
        let path = database_path(label);
        let archive = ConversationArchive::open(&path)
            .await
            .expect("archive opens");
        let repository = archive.memory_repository();
        Self {
            path,
            archive,
            repository,
        }
    }

    async fn remember(&self, user: &str, answer: &str, recalled: &[SourceId]) -> SourceId {
        let receipt = self
            .archive
            .append_turn(
                user,
                ArchiveOutcome::Completed(answer.to_owned()),
                MemoryEligibility::Eligible,
                recalled,
                None,
            )
            .await
            .expect("turn is archived");
        assert_eq!(receipt.memory, MemorySaveState::Saved);
        receipt.source_id.expect("eligible turn has a source")
    }

    /// Saves a turn that keeps Darren's words and not the answer.
    async fn remember_words_only(&self, user: &str, recalled: &[SourceId]) -> SourceId {
        let receipt = self
            .archive
            .append_turn(
                user,
                ArchiveOutcome::Completed("The dentist is at 2 pm.".to_owned()),
                MemoryEligibility::WordsOnly,
                recalled,
                None,
            )
            .await
            .expect("turn is archived");
        assert_eq!(receipt.memory, MemorySaveState::Saved);
        receipt.source_id.expect("a words-only turn has a source")
    }

    async fn keyword(&self, query: &str) -> Vec<MemoryId> {
        self.repository
            .search_keyword(query.to_owned(), Speaker::Darren, 10)
            .await
            .expect("keyword search runs")
    }

    /// The stored text of each of `ids`, in the order given.
    async fn texts(&self, ids: Vec<MemoryId>) -> Vec<String> {
        let memories = self
            .repository
            .hydrate(ids.clone())
            .await
            .expect("memories hydrate");
        ids.iter()
            .filter_map(|id| memories.iter().find(|memory| memory.id == *id))
            .map(|memory| memory.text.clone())
            .collect()
    }

    /// Every row waiting for a vector, oldest first.
    async fn pending(&self) -> Vec<(MemoryId, String)> {
        self.repository
            .pending_embeddings(MODEL, 32)
            .await
            .expect("pending memories load")
    }

    async fn embed(&self, id: MemoryId, vector: Vec<f32>) {
        assert!(
            self.repository
                .store_embedding(id, MODEL, vector)
                .await
                .expect("vector stores")
        );
    }

    async fn listed(&self, query: Option<&str>) -> Vec<(SourceId, String)> {
        self.repository
            .list_memories(query.map(str::to_owned), 50)
            .await
            .expect("memories list")
            .into_iter()
            .map(|memory| (memory.source_id, memory.text))
            .collect()
    }

    fn sql_count(&self, sql: &str) -> i64 {
        let connection = rusqlite::Connection::open(&self.path).expect("fixture database opens");
        connection
            .query_row(sql, [], |row| row.get(0))
            .expect("count query runs")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn unit_vector(axis: usize) -> Vec<f32> {
    let mut vector = vec![0.0; 384];
    vector[axis] = 1.0;
    vector
}

#[tokio::test]
async fn completed_turns_become_keyword_searchable_and_failed_turns_do_not() {
    let fixture = Fixture::open("keyword").await;
    fixture
        .remember("My cat is called Miso.", "Noted, master.", &[])
        .await;
    let failed = fixture
        .archive
        .append_turn(
            "Remember the gate code 1234",
            ArchiveOutcome::TimedOut,
            MemoryEligibility::Eligible,
            &[],
            None,
        )
        .await
        .expect("failed turn is archived");
    assert_eq!(failed.memory, MemorySaveState::NotEligible);
    assert_eq!(failed.source_id, None);

    // Porter stemming matches "cats" to "cat".
    assert_eq!(fixture.keyword("\"cats\"").await.len(), 1);
    assert!(fixture.keyword("\"gate\"").await.is_empty());

    let stats = fixture.repository.stats(MODEL).await.expect("stats load");
    assert_eq!(stats.memories, 1);
    assert_eq!(stats.pending_embeddings, 2);
    assert_eq!(stats.conversation_sources, 1);
}

#[tokio::test]
async fn long_turns_are_split_into_bounded_chunks() {
    let fixture = Fixture::open("chunks").await;
    let answer = "This sentence fills the answer. ".repeat(120);
    let source = fixture
        .remember("Tell me a long story.", &answer, &[])
        .await;

    let chunks = fixture.pending().await;
    assert!(chunks.len() >= 4);
    assert!(chunks.iter().all(|(_, text)| text.len() <= 1500));
    assert_eq!(chunks[0].1, "Tell me a long story.");
    // The exchange is cut at its own line break first.
    assert_eq!(chunks[1].1, "User: Tell me a long story.");
    assert!(chunks[2].1.starts_with("Jarvis: This"));
    assert_eq!(
        fixture.sql_count("SELECT COUNT(DISTINCT source_id) FROM memories"),
        1
    );
    let memories = fixture
        .repository
        .list_memories(None, 50)
        .await
        .expect("memories list");
    assert_eq!(memories.len(), 1);
    assert_eq!(memories[0].source_id, source);
    assert_eq!(memories[0].kind, MemoryKind::Excerpt);
}

#[tokio::test]
async fn vectors_are_stored_searched_and_scoped_to_their_model() {
    let fixture = Fixture::open("vectors").await;
    fixture.remember("I like hiking.", "Noted.", &[]).await;
    fixture.remember("My cat is Miso.", "Noted.", &[]).await;
    let pending = fixture
        .repository
        .pending_embeddings(MODEL, 10)
        .await
        .expect("pending memories load");
    assert_eq!(pending.len(), 4);
    for (axis, (id, _)) in pending.iter().enumerate() {
        assert!(
            fixture
                .repository
                .store_embedding(*id, MODEL, unit_vector(axis))
                .await
                .expect("vector stores")
        );
    }
    assert!(
        fixture
            .repository
            .pending_embeddings(MODEL, 10)
            .await
            .expect("pending memories load")
            .is_empty()
    );

    // Rows 0 and 2 are Darren's words; 1 and 3 are the exchanges, which an
    // ordinary search never returns, however near.
    let hits = fixture
        .repository
        .search_vector(unit_vector(2), MODEL, Speaker::Darren, 10)
        .await
        .expect("vector search runs");
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].0, pending[2].0);
    assert!((hits[0].1 - 1.0).abs() < 1e-5);
    assert!(hits[1].1.abs() < 1e-5);

    // Another model's vectors are not comparable and count as pending.
    assert!(
        fixture
            .repository
            .search_vector(unit_vector(1), OTHER_MODEL, Speaker::Darren, 10)
            .await
            .expect("vector search runs")
            .is_empty()
    );
    assert_eq!(
        fixture
            .repository
            .stats(OTHER_MODEL)
            .await
            .expect("stats load")
            .pending_embeddings,
        4
    );

    assert_eq!(
        fixture.repository.reset_embeddings().await.expect("reset"),
        4
    );
    assert_eq!(fixture.sql_count("SELECT COUNT(*) FROM memory_vectors"), 0);
}

#[tokio::test]
async fn rejects_wrong_dimensions_and_skips_deleted_memories() {
    let fixture = Fixture::open("dimensions").await;
    let source = fixture.remember("Remember this.", "Done.", &[]).await;
    let (id, _) = fixture
        .repository
        .pending_embeddings(MODEL, 1)
        .await
        .expect("pending")[0]
        .clone();
    assert!(matches!(
        fixture
            .repository
            .store_embedding(id, MODEL, vec![1.0; 383])
            .await,
        Err(StorageError::InvalidInput(_))
    ));

    fixture
        .repository
        .forget_source(source)
        .await
        .expect("forget runs");
    assert!(
        !fixture
            .repository
            .store_embedding(id, MODEL, unit_vector(0))
            .await
            .expect("store runs")
    );
    assert_eq!(fixture.sql_count("SELECT COUNT(*) FROM memory_vectors"), 0);
}

#[tokio::test]
async fn forgetting_an_exchange_keeps_darrens_words_in_those_that_recalled_it() {
    let fixture = Fixture::open("cascade").await;
    let cat = fixture.remember("My cat is Miso.", "Noted.", &[]).await;
    let derived = fixture
        .remember("What is my cat called?", "Your cat Miso.", &[cat])
        .await;
    let second_hand = fixture
        .remember("Say it again.", "Still Miso.", &[derived])
        .await;
    let unrelated = fixture.remember("I like hiking.", "Noted.", &[]).await;
    for (axis, (id, _)) in fixture.pending().await.into_iter().enumerate() {
        fixture.embed(id, unit_vector(axis)).await;
    }
    let cat_memory = fixture.keyword("\"miso\"").await[0];

    let receipt = fixture
        .repository
        .forget_memory(cat_memory)
        .await
        .expect("forget runs");
    assert_eq!(receipt.forgotten_sources, 1);
    assert_eq!(receipt.forgotten_memories, 1);
    assert_eq!(receipt.affected_turns, 3);

    // The forgotten exchange keeps nothing. Those built on it lose Jarvis's
    // replies, which could repeat it, and keep what Darren said.
    assert_eq!(
        fixture.listed(None).await,
        [
            (unrelated, "User: I like hiking.\nJarvis: Noted.".to_owned()),
            (second_hand, "Say it again.".to_owned()),
            (derived, "What is my cat called?".to_owned()),
        ]
    );
    assert!(fixture.listed(Some("miso")).await.is_empty());
    assert_eq!(fixture.keyword("\"again\"").await.len(), 1);
    // Two rows of `unrelated`, and Darren's words in the two that depended on it.
    assert_eq!(fixture.sql_count("SELECT COUNT(*) FROM memory_vectors"), 4);
    assert_eq!(
        fixture.sql_count("SELECT COUNT(*) FROM sources WHERE state = 'forgotten'"),
        1
    );
    assert_eq!(fixture.sql_count("SELECT COUNT(*) FROM source_links"), 2);
    // Archived turns themselves are kept.
    assert_eq!(fixture.sql_count("SELECT COUNT(*) FROM turns"), 4);

    let again = fixture
        .repository
        .forget_source(cat)
        .await
        .expect("forget runs");
    assert!(again.is_empty());
}

#[tokio::test]
async fn a_words_only_turn_saves_darrens_words_and_is_forgotten_like_any_other() {
    let fixture = Fixture::open("words-only").await;
    let said = "My sister is moving to Perth.";
    let source = fixture.remember_words_only(said, &[]).await;

    assert_eq!(fixture.listed(None).await, [(source, said.to_owned())]);
    let pending = fixture.pending().await;
    assert_eq!(pending.len(), 1, "one row waits for a vector");
    fixture.embed(pending[0].0, unit_vector(0)).await;
    assert!(fixture.pending().await.is_empty());

    let receipt = fixture
        .repository
        .forget_source(source)
        .await
        .expect("forget runs");
    assert_eq!(
        receipt,
        ForgetReceipt {
            forgotten_memories: 1,
            forgotten_sources: 1,
            affected_turns: 1,
        }
    );
    assert!(fixture.listed(None).await.is_empty());
    assert_eq!(fixture.sql_count("SELECT COUNT(*) FROM memory_vectors"), 0);
}

/// A words-only turn keeps its links: what is built on it is still built on
/// what it was built on.
#[tokio::test]
async fn forgetting_reaches_through_a_words_only_turn() {
    let fixture = Fixture::open("words-only-links").await;
    let cat = fixture.remember("My cat is Miso.", "Noted.", &[]).await;
    let words = fixture.remember_words_only("Say that again?", &[cat]).await;
    let later = fixture.remember("And then?", "Still Miso.", &[words]).await;

    let receipt = fixture
        .repository
        .forget_source(cat)
        .await
        .expect("forget runs");

    // The words-only turn had no reply to lose, so it is not counted.
    assert_eq!(receipt.affected_turns, 2);
    assert_eq!(
        fixture.listed(None).await,
        [
            (later, "And then?".to_owned()),
            (words, "Say that again?".to_owned()),
        ]
    );
}

#[tokio::test]
async fn replacing_an_import_keeps_darrens_words_in_what_recalled_it() {
    let fixture = Fixture::open("replace").await;
    let import = |text: &str| {
        fixture.repository.import_source(
            "/notes/garden.md".to_owned(),
            "garden.md".to_owned(),
            text.to_owned(),
        )
    };
    let first = import("Tomatoes need sun.").await.expect("import runs");
    let asked = fixture
        .remember(
            "What do tomatoes need?",
            "Full sunshine.",
            &[first.source_id],
        )
        .await;

    import("Tomatoes need shade.").await.expect("import runs");

    assert!(fixture.keyword("\"sunshine\"").await.is_empty());
    assert!(fixture.listed(Some("sunshine")).await.is_empty());
    assert_eq!(
        fixture.listed(Some("what do")).await,
        [(asked, "What do tomatoes need?".to_owned())]
    );
    assert_eq!(
        fixture.sql_count("SELECT COUNT(*) FROM sources WHERE state = 'active'"),
        2
    );
}

#[tokio::test]
async fn an_answer_built_on_a_forgotten_source_keeps_only_darrens_words() {
    let fixture = Fixture::open("suppressed").await;
    let cat = fixture.remember("My cat is Miso.", "Noted.", &[]).await;
    fixture
        .repository
        .forget_source(cat)
        .await
        .expect("forget runs");

    for (prompt, eligibility, dependency) in [
        ("What is my cat called?", MemoryEligibility::Eligible, cat),
        ("Hello", MemoryEligibility::Eligible, SourceId(9_999)),
        ("Say that again?", MemoryEligibility::WordsOnly, cat),
    ] {
        let receipt = fixture
            .archive
            .append_turn(
                prompt,
                ArchiveOutcome::Completed("Miso.".to_owned()),
                eligibility,
                &[dependency],
                None,
            )
            .await
            .expect("turn is archived");
        assert_eq!(receipt.memory, MemorySaveState::Suppressed);
        let source = receipt.source_id.expect("an eligible turn has a source");
        let listed = fixture.listed(None).await;
        assert_eq!(listed.first(), Some(&(source, prompt.to_owned())));
    }
    assert_eq!(fixture.listed(None).await.len(), 3);
    assert_eq!(
        fixture.sql_count("SELECT COUNT(*) FROM memories WHERE conversation_text = 'exchange'"),
        0
    );
    assert_eq!(
        fixture.sql_count("SELECT COUNT(*) FROM sources WHERE state = 'active'"),
        3
    );
}

#[tokio::test]
async fn imports_track_revisions_and_forgotten_revisions_stay_forgotten() {
    let fixture = Fixture::open("imports").await;
    let import = |text: &str| {
        fixture.repository.import_source(
            "/notes/garden.md".to_owned(),
            "garden.md".to_owned(),
            text.to_owned(),
        )
    };

    let first = import("Tomatoes need sun.").await.expect("import runs");
    assert_eq!(first.state, ImportState::Created);
    assert_eq!(first.chunks, 1);
    assert_eq!(
        import("Tomatoes need sun.")
            .await
            .expect("import runs")
            .state,
        ImportState::AlreadyCurrent
    );

    let second = import("Basil needs water.").await.expect("import runs");
    assert_eq!(second.state, ImportState::Created);
    assert!(fixture.keyword("\"tomatoes\"").await.is_empty());
    assert_eq!(fixture.keyword("\"basil\"").await.len(), 1);

    let back = import("Tomatoes need sun.").await.expect("import runs");
    assert_eq!(back.state, ImportState::Reactivated);
    assert_eq!(back.source_id, first.source_id);
    assert_eq!(fixture.keyword("\"tomatoes\"").await.len(), 1);
    assert!(fixture.keyword("\"basil\"").await.is_empty());

    fixture
        .repository
        .forget_source(first.source_id)
        .await
        .expect("forget runs");
    assert_eq!(
        import("Tomatoes need sun.")
            .await
            .expect("import runs")
            .state,
        ImportState::Forgotten
    );
    assert!(fixture.keyword("\"tomatoes\"").await.is_empty());
    assert!(matches!(
        import("   ").await,
        Err(StorageError::InvalidInput(_))
    ));
}

#[tokio::test]
async fn memory_text_is_immutable() -> Result<(), Box<dyn Error>> {
    let fixture = Fixture::open("immutable").await;
    fixture.remember("Remember this.", "Done.", &[]).await;
    let connection = rusqlite::Connection::open(&fixture.path)?;
    let update = connection.execute("UPDATE memories SET text = 'changed'", []);
    assert!(update.is_err());
    Ok(())
}

#[tokio::test]
async fn embeddings_must_have_exactly_384_dimensions() {
    let fixture = Fixture::open("dimension-boundary").await;
    fixture.remember("Remember this.", "Done.", &[]).await;
    let (id, _) = fixture
        .repository
        .pending_embeddings(MODEL, 1)
        .await
        .expect("pending")[0]
        .clone();
    for (dimensions, accepted) in [(383, false), (384, true), (385, false)] {
        let mut vector = vec![0.0; dimensions];
        vector[0] = 1.0;
        let result = fixture
            .repository
            .store_embedding(id, MODEL, vector.clone())
            .await;
        assert_eq!(result.is_ok(), accepted, "{dimensions} dimensions");
        let search = fixture
            .repository
            .search_vector(vector, MODEL, Speaker::Darren, 1)
            .await;
        assert_eq!(search.is_ok(), accepted, "{dimensions} dimensions");
    }
}

#[tokio::test]
async fn a_turn_may_depend_on_at_most_32_recalled_sources() {
    let fixture = Fixture::open("dependency-boundary").await;
    let mut sources = Vec::new();
    for index in 0..=super::MAX_RECALLED_SOURCES {
        sources.push(
            fixture
                .remember(&format!("fact {index}"), "Noted.", &[])
                .await,
        );
    }
    assert_eq!(sources.len(), 33);

    let at_limit = fixture
        .archive
        .append_turn(
            "q",
            ArchiveOutcome::Completed("a".to_owned()),
            MemoryEligibility::Eligible,
            &sources[..32],
            None,
        )
        .await
        .expect("turn is archived");
    assert_eq!(at_limit.memory, MemorySaveState::Saved);

    let over_limit = fixture
        .archive
        .append_turn(
            "q",
            ArchiveOutcome::Completed("a".to_owned()),
            MemoryEligibility::Eligible,
            &sources,
            None,
        )
        .await
        .expect("turn is archived");
    assert_eq!(over_limit.memory, MemorySaveState::Suppressed);
}

#[tokio::test]
async fn imports_may_be_at_most_one_mebibyte() {
    let fixture = Fixture::open("import-boundary").await;
    let words = "word ".repeat(200_000);
    let one_mib = format!("{words}{}", "x".repeat(1024 * 1024 - words.len()));
    assert_eq!(one_mib.len(), 1024 * 1024);

    let receipt = fixture
        .repository
        .import_source("/a.md".to_owned(), "a.md".to_owned(), one_mib.clone())
        .await
        .expect("a 1 MiB import is accepted");
    assert!(receipt.chunks > 1);

    assert!(matches!(
        fixture
            .repository
            .import_source("/b.md".to_owned(), "b.md".to_owned(), one_mib + "x")
            .await,
        Err(StorageError::SourceTooLarge(_))
    ));
}

#[tokio::test]
async fn an_ordinary_search_reads_only_what_darren_said() {
    let fixture = Fixture::open("darrens-words").await;
    fixture
        .remember(
            "  Which film should I watch?  ",
            "I recommend Casablanca.",
            &[],
        )
        .await;
    for (axis, (id, _)) in fixture.pending().await.into_iter().enumerate() {
        fixture.embed(id, unit_vector(axis)).await;
    }

    assert!(fixture.keyword("\"casablanca\"").await.is_empty());
    let by_word = fixture.keyword("\"film\"").await;
    assert_eq!(fixture.texts(by_word).await, ["Which film should I watch?"]);
    // The query is the exchange's own vector.
    let by_meaning = fixture
        .repository
        .search_vector(unit_vector(1), MODEL, Speaker::Darren, 10)
        .await
        .expect("vector search runs")
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(
        fixture.texts(by_meaning).await,
        ["Which film should I watch?"]
    );
}

#[tokio::test]
async fn exchanges_never_take_the_places_of_darrens_words_in_a_search() {
    let fixture = Fixture::open("places").await;
    let sister = "My sister is moving to Perth in March.";
    fixture.remember(sister, "Noted.", &[]).await;
    // Darren's vector is the farther one: cosine 0 to the query.
    let darrens = fixture.pending().await[0].0;
    fixture.embed(darrens, unit_vector(1)).await;
    // More exchanges than a search returns, each nearer by both measures.
    for _ in 0..25 {
        fixture
            .remember("Tell me something.", "Perth Perth Perth Perth.", &[])
            .await;
        let newest_exchange =
            fixture.sql_count("SELECT MAX(id) FROM memories WHERE conversation_text = 'exchange'");
        fixture
            .embed(MemoryId(newest_exchange), unit_vector(0))
            .await;
    }

    let by_word = fixture
        .repository
        .search_keyword("\"perth\"".to_owned(), Speaker::Darren, 20)
        .await
        .expect("keyword search runs");
    assert_eq!(by_word, [darrens]);
    let by_meaning = fixture
        .repository
        .search_vector(unit_vector(0), MODEL, Speaker::Darren, 20)
        .await
        .expect("vector search runs");
    assert_eq!(
        by_meaning.into_iter().map(|(id, _)| id).collect::<Vec<_>>(),
        [darrens]
    );
}

#[tokio::test]
async fn the_vector_filter_holds_past_one_chunk_of_the_vector_table() {
    let fixture = Fixture::open("vector-chunks").await;
    let source = fixture.remember("Seed.", "Noted.", &[]).await;
    // vec0 keeps 1,024 vectors to a chunk: fill one with nearer exchanges, so
    // that Darren's words land in the next.
    let connection = rusqlite::Connection::open(&fixture.path).expect("fixture database opens");
    let near = crate::storage::sqlite_vec::vector_blob(&unit_vector(0));
    let transaction = connection
        .unchecked_transaction()
        .expect("transaction starts");
    for _ in 0..1_030 {
        transaction
            .execute(
                "INSERT INTO memories
                     (source_id, kind, text, created_at_unix_ms, embedding_model,
                      conversation_text)
                 VALUES (?1, 'excerpt', 'filler', 1, ?2, 'exchange')",
                rusqlite::params![source.0, MODEL],
            )
            .expect("filler inserts");
        transaction
            .execute(
                "INSERT INTO memory_vectors (rowid, embedding, is_exchange) VALUES (?1, ?2, 1)",
                rusqlite::params![transaction.last_insert_rowid(), near],
            )
            .expect("filler vector inserts");
    }
    transaction.commit().expect("filler commits");
    let darrens = fixture.pending().await[0].0;
    fixture.embed(darrens, unit_vector(1)).await;

    let hits = fixture
        .repository
        .search_vector(unit_vector(0), MODEL, Speaker::Darren, 20)
        .await
        .expect("vector search runs");
    assert_eq!(
        hits.into_iter().map(|(id, _)| id).collect::<Vec<_>>(),
        [darrens]
    );
}

#[tokio::test]
async fn the_list_and_the_counts_show_each_exchange_once() {
    let fixture = Fixture::open("once").await;
    let long_reply = format!(
        "{}The last word is zebra.",
        "This sentence fills the answer. ".repeat(60)
    );
    let story = fixture
        .remember("Tell me a story about a zoo.", &long_reply, &[])
        .await;
    let cat = fixture.remember("My cat is Miso.", "Noted.", &[]).await;
    let import = fixture
        .repository
        .import_source(
            "/notes/long.md".to_owned(),
            "long.md".to_owned(),
            "A line of the zoo notes. ".repeat(80),
        )
        .await
        .expect("import runs");
    assert_eq!(import.chunks, 2);

    // Newest first; the import keeps one row per chunk.
    let listed = fixture.listed(None).await;
    assert_eq!(
        listed.iter().map(|(source, _)| *source).collect::<Vec<_>>(),
        [import.source_id, import.source_id, cat, story]
    );
    assert_eq!(listed[2].1, "User: My cat is Miso.\nJarvis: Noted.");
    assert!(listed[3].1.starts_with("User: Tell me a story"));
    // A filter shows the chunk that matches, so what only Jarvis said is found.
    let zebra = fixture.listed(Some("ZEBRA")).await;
    assert_eq!(zebra.len(), 1);
    assert_eq!(zebra[0].0, story);
    assert!(zebra[0].1.ends_with("The last word is zebra."));
    assert_eq!(fixture.listed(Some("miso")).await.len(), 1);

    let stats = fixture.repository.stats(MODEL).await.expect("stats load");
    assert_eq!(stats.memories, 4);
    assert_eq!(stats.conversation_sources, 2);
    assert_eq!(stats.import_sources, 1);
    assert_eq!(
        stats.pending_embeddings as i64,
        fixture.sql_count("SELECT COUNT(*) FROM memories")
    );

    let receipt = fixture
        .repository
        .forget_source(story)
        .await
        .expect("forget runs");
    assert_eq!(receipt.forgotten_memories, 1);
}

#[tokio::test]
async fn a_source_with_no_memory_is_not_counted_as_a_conversation() {
    let fixture = Fixture::open("empty-source").await;
    fixture.remember("My cat is Miso.", "Noted.", &[]).await;
    // What v8 leaves of an old timer reminder.
    rusqlite::Connection::open(&fixture.path)
        .expect("fixture database opens")
        .execute("DELETE FROM memories", [])
        .expect("memories delete");

    let stats = fixture.repository.stats(MODEL).await.expect("stats load");
    assert_eq!(stats.memories, 0);
    assert_eq!(stats.conversation_sources, 0);
}

#[tokio::test]
async fn a_re_embedded_memory_stays_out_of_or_in_ordinary_search() {
    let fixture = Fixture::open("re-embed").await;
    fixture.remember("I like hiking.", "Noted.", &[]).await;
    for round in 0..2 {
        let pending = fixture.pending().await;
        assert_eq!(pending.len(), 2, "round {round}");
        for (id, _) in &pending {
            fixture.embed(*id, unit_vector(0)).await;
            // Storing over an existing vector replaces it.
            fixture.embed(*id, unit_vector(0)).await;
        }
        let hits = fixture
            .repository
            .search_vector(unit_vector(0), MODEL, Speaker::Darren, 10)
            .await
            .expect("vector search runs");
        assert_eq!(
            hits.into_iter().map(|(id, _)| id).collect::<Vec<_>>(),
            [pending[0].0],
            "round {round}"
        );
        fixture.repository.reset_embeddings().await.expect("reset");
    }
}

#[tokio::test]
async fn a_search_for_jarviss_words_reads_only_exchanges() {
    let fixture = Fixture::open("jarviss-words").await;
    fixture
        .remember("Which film should I watch?", "Try Arrival.", &[])
        .await;
    fixture
        .repository
        .import_source(
            "/notes/films.md".to_owned(),
            "films.md".to_owned(),
            "Arrival is a film.".to_owned(),
        )
        .await
        .expect("import runs");
    for (axis, (id, _)) in fixture.pending().await.into_iter().enumerate() {
        fixture.embed(id, unit_vector(axis)).await;
    }

    for speaker in [Speaker::Darren, Speaker::Jarvis] {
        let by_word = fixture
            .repository
            .search_keyword("\"film\"".to_owned(), speaker, 10)
            .await
            .expect("keyword search runs");
        let by_meaning = fixture
            .repository
            .search_vector(unit_vector(0), MODEL, speaker, 10)
            .await
            .expect("vector search runs")
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>();
        for ids in [by_word, by_meaning] {
            let memories = fixture
                .repository
                .hydrate(ids)
                .await
                .expect("memories hydrate");
            let mut found = memories
                .iter()
                .map(|memory| (memory.text.as_str(), memory.exchange_user_text.as_deref()))
                .collect::<Vec<_>>();
            found.sort_unstable();
            let expected: &[_] = match speaker {
                Speaker::Darren => &[
                    ("Arrival is a film.", None),
                    ("Which film should I watch?", None),
                ],
                Speaker::Jarvis => &[(
                    "User: Which film should I watch?\nJarvis: Try Arrival.",
                    Some("Which film should I watch?"),
                )],
            };
            assert_eq!(found, expected, "{speaker:?}");
        }
    }
}

#[tokio::test]
async fn darrens_words_never_take_the_places_of_exchanges_in_a_search() {
    let fixture = Fixture::open("exchange-places").await;
    fixture.remember("Which film?", "Try Arrival.", &[]).await;
    // The exchange's vector is the farther one: cosine 0 to the query.
    let exchange =
        MemoryId(fixture.sql_count("SELECT id FROM memories WHERE conversation_text = 'exchange'"));
    fixture.embed(exchange, unit_vector(1)).await;
    // More rows of Darren's than the search asks for, each nearer by both measures.
    for _ in 0..3 {
        fixture
            .remember("Arrival Arrival Arrival.", "Noted.", &[])
            .await;
        let newest =
            fixture.sql_count("SELECT MAX(id) FROM memories WHERE conversation_text = 'user'");
        fixture.embed(MemoryId(newest), unit_vector(0)).await;
    }

    let by_meaning = fixture
        .repository
        .search_vector(unit_vector(0), MODEL, Speaker::Jarvis, 1)
        .await
        .expect("vector search runs");
    assert_eq!(
        by_meaning.into_iter().map(|(id, _)| id).collect::<Vec<_>>(),
        [exchange]
    );
    let by_word = fixture
        .repository
        .search_keyword("\"film\"".to_owned(), Speaker::Jarvis, 1)
        .await
        .expect("keyword search runs");
    assert_eq!(by_word, [exchange]);
}

#[tokio::test]
async fn every_chunk_of_a_long_exchange_hydrates_as_the_whole_exchange() {
    let fixture = Fixture::open("whole-exchange").await;
    let reply = format!("{}Try Arrival.", "This fills the answer. ".repeat(80));
    fixture.remember("Which film?", &reply, &[]).await;

    let ids = fixture
        .pending()
        .await
        .into_iter()
        .map(|(id, _)| id)
        .skip(1)
        .collect::<Vec<_>>();
    assert!(ids.len() > 1, "the exchange is stored in chunks");

    let whole = format!("User: Which film?\nJarvis: {reply}");
    let memories = fixture
        .repository
        .hydrate(ids.clone())
        .await
        .expect("memories hydrate");
    assert_eq!(memories.len(), ids.len());
    for memory in memories {
        assert_eq!(memory.text, whole);
        assert_eq!(memory.exchange_user_text.as_deref(), Some("Which film?"));
    }
}
