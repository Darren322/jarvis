use rusqlite::Connection;

use super::{
    CREATE_SCHEMA_V1, MIGRATE_V1_TO_V2, MIGRATE_V2_TO_V3, MIGRATE_V4_TO_V5, MIGRATE_V5_TO_V6,
    MIGRATE_V6_TO_V7, MIGRATE_V8_TO_V9, OpenResult, SCHEMA_VERSION, initialize,
    is_reminder_before_v8, migrate_v7_to_v8,
};
use crate::storage::sqlite_vec::vector_blob;

/// A v3 database with one of each case the migration must handle.
fn v3_database() -> Connection {
    crate::storage::sqlite_vec::register();
    let connection = Connection::open_in_memory().expect("in-memory database opens");
    connection
        .execute_batch(&format!(
            "PRAGMA foreign_keys = ON; {CREATE_SCHEMA_V1} {MIGRATE_V1_TO_V2} {MIGRATE_V2_TO_V3}"
        ))
        .expect("v3 schema builds");
    connection
        .execute_batch(
            "INSERT INTO sessions (id, started_at_unix_ms) VALUES (1, 100);
             INSERT INTO turns (id, session_id, created_at_unix_ms, user_text, assistant_text, outcome)
             VALUES
                 (1, 1, 101, 'My cat is called Miso.', 'Noted, master.', 'completed'),
                 (2, 1, 102, 'My PIN is 4321.', 'Noted.', 'completed'),
                 (3, 1, 103, 'I enjoy hiking in the alps.', 'Lovely.', 'completed'),
                 (4, 1, 104, 'Status?', NULL, 'timed_out');

             -- Turn 1 is active; turn 2 was forgotten and depended on turn 1;
             -- turn 3 was never backfilled; source 3 is an imported file.
             INSERT INTO memory_sources
                 (id, kind, source_key, revision_sha256, turn_id, created_at_unix_ms, state)
             VALUES
                 (1, 'conversation', 'turn:1', 'r1', 1, 101, 'active'),
                 (2, 'conversation', 'turn:2', 'r2', 2, 102, 'suppressed');
             INSERT INTO memory_sources
                 (id, kind, source_key, revision_sha256, display_source, created_at_unix_ms, state)
             VALUES (3, 'import', '/notes/garden.md', 'r3', 'garden.md', 105, 'active');
             INSERT INTO source_suppressions (source_id, suppressed_at_unix_ms, reason)
             VALUES (2, 106, 'forgotten_source');
             INSERT INTO source_dependencies (source_id, depends_on_source_id) VALUES (2, 1);

             INSERT INTO memory_records
                 (source_id, record_key, text, record_kind, attribution, created_at_unix_ms)
             VALUES
                 (1, 'fact:1', 'The user''s cat is named Miso.', 'preference', 'user_statement', 107),
                 (1, 'chunk:1', 'My cat is called Miso.', 'source_excerpt', 'user_statement', 107),
                 (2, 'fact:2', 'The user''s PIN is 4321.', 'other', 'user_statement', 107),
                 (3, 'chunk:3', 'Tomatoes need full sun.', 'imported_chunk', 'imported_claim', 108);",
        )
        .expect("v3 fixture rows insert");
    connection
}

fn count(connection: &Connection, sql: &str) -> i64 {
    connection
        .query_row(sql, [], |row| row.get(0))
        .expect("count query runs")
}

#[test]
fn migrates_v3_memory_into_the_v4_store() {
    let mut connection = v3_database();
    assert!(matches!(
        initialize(&mut connection, 200).expect("migration runs"),
        OpenResult::Ready(_)
    ));

    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM sqlite_master WHERE name IN (
                'memory_sources', 'source_parts', 'source_dependencies', 'source_suppressions',
                'memory_jobs', 'memory_records', 'memory_evidence', 'memory_state')"
        ),
        0
    );

    // Source ids are preserved; forgotten stays forgotten; the un-backfilled
    // turn gets a new source; the failed turn gets none.
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM sources WHERE id = 1 AND state = 'active'"
        ),
        1
    );
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM sources WHERE id = 2 AND state = 'forgotten'"
        ),
        1
    );
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM sources WHERE kind = 'import' AND display_name = 'garden.md'"
        ),
        1
    );
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM sources WHERE turn_id = 3"
        ),
        1
    );
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM sources WHERE turn_id = 4"
        ),
        0
    );
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM source_links WHERE source_id = 2 AND depends_on_source_id = 1"
        ),
        1
    );

    // One excerpt per active turn, the import chunk, and the active fact; the
    // forgotten turn's fact is dropped and v3 source excerpts are not copied.
    // v8 then adds Darren's words beside each of the two exchanges.
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM memories"), 6);
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM memories WHERE kind = 'fact'"
        ),
        1
    );
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM memories WHERE text LIKE '%4321%'"
        ),
        0
    );
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH 'miso'"
        ),
        3
    );
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH 'hiking'"
        ),
        2
    );
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM memories WHERE embedding_model IS NULL"
        ),
        6
    );
}

/// A v4 database as Jarvis has run it: the migrated v3 fixture, then more turns
/// archived and indexed the v4 way, so every memory table holds real rows.
fn v4_database() -> Connection {
    let mut connection = v3_database();
    let transaction = connection
        .transaction()
        .expect("fixture transaction starts");
    super::migrate_v3_to_v4(&transaction).expect("v3 fixture migrates to v4");
    transaction.commit().expect("v4 fixture commits");
    connection
        .execute_batch(
            "INSERT INTO sessions (id, started_at_unix_ms) VALUES (2, 200);
             INSERT INTO turns (id, session_id, created_at_unix_ms, user_text, assistant_text, outcome)
             VALUES
                 (5, 2, 201, 'My sister is called Mia.', 'Lovely name, master.', 'completed'),
                 (6, 2, 202, 'What is the time?', 'Nearly tea time.', 'completed');
             INSERT INTO sources (id, kind, turn_id, created_at_unix_ms) VALUES
                 (20, 'conversation', 5, 201),
                 (21, 'conversation', 6, 202);
             INSERT INTO source_links (source_id, depends_on_source_id) VALUES (21, 20);
             INSERT INTO memories (source_id, kind, text, created_at_unix_ms, embedding_model) VALUES
                 (20, 'excerpt', 'My sister is called Mia. Lovely name, master.', 201, 'bge-test'),
                 (21, 'excerpt', 'What is the time? Nearly tea time.', 202, NULL);
             PRAGMA user_version = 4;",
        )
        .expect("v4 fixture rows insert");
    assert_eq!(count(&connection, "PRAGMA user_version"), 4);
    connection
}

#[test]
fn migrates_v4_to_v5_keeping_every_row_and_adding_an_empty_facts_table() {
    let mut connection = v4_database();
    let before = |connection: &Connection| {
        [
            "SELECT COUNT(*) FROM sessions",
            "SELECT COUNT(*) FROM turns",
            "SELECT COUNT(*) FROM sources",
            "SELECT COUNT(*) FROM source_links",
            "SELECT COUNT(*) FROM memories",
            "SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH 'mia'",
        ]
        .map(|sql| count(connection, sql))
    };
    let rows_before = before(&connection);
    assert_eq!(rows_before, [2, 6, 6, 2, 6, 1]);

    assert!(matches!(
        initialize(&mut connection, 300).expect("migration runs"),
        OpenResult::Ready(_)
    ));

    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    // The new initialization opens one more session, and v8 adds Darren's words
    // beside each of the four exchanges (one says "Mia"); everything else is as
    // it was.
    assert_eq!(before(&connection), [3, 6, 6, 2, 10, 2]);
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM memories WHERE embedding_model = 'bge-test'"
        ),
        1
    );

    // The facts table exists, is empty, and enforces its origin and its ids.
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM facts"), 0);
    connection
        .execute(
            "INSERT INTO facts (text, origin, created_at_unix_ms) VALUES ('a fact', 'stated', 1)",
            [],
        )
        .expect("a stated fact inserts");
    assert!(
        connection
            .execute(
                "INSERT INTO facts (text, origin, created_at_unix_ms) VALUES ('a fact', 'guessed', 1)",
                [],
            )
            .is_err(),
        "origin is constrained"
    );
    assert!(
        connection
            .execute(
                "INSERT INTO facts (text, origin, created_at_unix_ms) VALUES ('', 'noted', 1)",
                [],
            )
            .is_err(),
        "an empty fact is refused"
    );
    // Facts are not memories: no search table holds them.
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH 'fact'"
        ),
        0
    );
}

/// A v5 database as Jarvis has run it: the v4 fixture, the facts table, and the facts
/// it holds (one Darren gave, one noted by a model).
fn v5_database() -> Connection {
    let connection = v4_database();
    connection
        .execute_batch(MIGRATE_V4_TO_V5)
        .expect("v5 schema builds");
    connection
        .execute_batch(
            "INSERT INTO facts (text, origin, created_at_unix_ms) VALUES
                 ('My sister is called Mia.', 'stated', 301),
                 ('Darren likes hiking.', 'noted', 302);",
        )
        .expect("v5 fixture rows insert");
    assert_eq!(count(&connection, "PRAGMA user_version"), 5);
    connection
}

#[test]
fn migrates_v5_to_v6_marking_every_existing_turn_examined_and_keeping_every_row() {
    let mut connection = v5_database();
    let before = |connection: &Connection| {
        [
            "SELECT COUNT(*) FROM turns",
            "SELECT COUNT(*) FROM sources",
            "SELECT COUNT(*) FROM memories",
            "SELECT COUNT(*) FROM facts",
            "SELECT COUNT(*) FROM facts WHERE origin = 'noted'",
        ]
        .map(|sql| count(connection, sql))
    };
    let rows_before = before(&connection);
    assert_eq!(rows_before, [6, 6, 6, 2, 1]);

    assert!(matches!(
        initialize(&mut connection, 400).expect("migration runs"),
        OpenResult::Ready(_)
    ));

    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    // v8 adds Darren's words beside each of the four exchanges.
    assert_eq!(before(&connection), [6, 6, 10, 2, 1]);
    // The turns the database already held are not mined on the first idle.
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM turns"), 6);
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM turns WHERE facts_examined = 1"
        ),
        6
    );
    assert_eq!(
        count(
            &connection,
            "SELECT user_text = 'My cat is called Miso.' FROM turns WHERE id = 1"
        ),
        1,
        "turn text is intact"
    );

    // A turn archived afterwards is waiting to be examined; the flag is 0 or 1 only.
    connection
        .execute(
            "INSERT INTO turns (session_id, created_at_unix_ms, user_text, assistant_text, outcome)
             VALUES (1, 500, 'My dog is called Rex.', 'Good boy.', 'completed')",
            [],
        )
        .expect("a new turn inserts");
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM turns WHERE facts_examined = 0"
        ),
        1
    );
    assert!(
        connection
            .execute("UPDATE turns SET facts_examined = 2 WHERE id = 1", [])
            .is_err(),
        "the flag is constrained"
    );
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM sqlite_master WHERE name = 'turns_awaiting_facts'"
        ),
        1
    );
}

/// A v6 database as Jarvis has run it: the v5 fixture plus the examined flag.
fn v6_database() -> Connection {
    let connection = v5_database();
    connection
        .execute_batch(MIGRATE_V5_TO_V6)
        .expect("v6 schema builds");
    assert_eq!(count(&connection, "PRAGMA user_version"), 6);
    connection
}

#[test]
fn migrates_v6_to_v7_keeping_every_row_and_adding_an_empty_timers_table() {
    let mut connection = v6_database();
    let tables = [
        "SELECT COUNT(*) FROM sessions",
        "SELECT COUNT(*) FROM turns",
        "SELECT COUNT(*) FROM sources",
        "SELECT COUNT(*) FROM memories",
        "SELECT COUNT(*) FROM facts",
        "SELECT COUNT(*) FROM turns WHERE facts_examined = 1",
    ];
    let before = tables.map(|sql| count(&connection, sql));
    assert_eq!(before, [2, 6, 6, 6, 2, 6]);
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM sqlite_master WHERE name = 'timers'"
        ),
        0
    );

    assert!(matches!(
        initialize(&mut connection, 600).expect("migration runs"),
        OpenResult::Ready(_)
    ));

    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    // The migration's own session, and v8's copy of Darren's words beside each of
    // the four exchanges, are the only new rows.
    let after = tables.map(|sql| count(&connection, sql));
    assert_eq!(after, [3, 6, 6, 10, 2, 6]);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM timers"), 0);
    assert_eq!(
        count(
            &connection,
            "SELECT user_text = 'My cat is called Miso.' FROM turns WHERE id = 1"
        ),
        1,
        "turn text is intact"
    );

    // The state is constrained to the four timer states.
    connection
        .execute(
            "INSERT INTO timers (label, ends_at_unix_ms, created_at_unix_ms, state)
             VALUES ('Tea', 700, 600, 'pending')",
            [],
        )
        .expect("a pending timer inserts");
    assert!(
        connection
            .execute(
                "INSERT INTO timers (ends_at_unix_ms, created_at_unix_ms, state)
                 VALUES (700, 600, 'paused')",
                [],
            )
            .is_err(),
        "the state is constrained"
    );
}

#[test]
fn a_database_from_a_newer_version_is_unsupported() {
    crate::storage::sqlite_vec::register();
    let mut connection = Connection::open_in_memory().expect("in-memory database opens");
    // The first version this build does not know, and one far beyond it.
    for version in [SCHEMA_VERSION + 1, SCHEMA_VERSION + 100] {
        connection
            .execute_batch(&format!("PRAGMA user_version = {version};"))
            .expect("version is set");
        assert!(matches!(
            initialize(&mut connection, 1).expect("initialize runs"),
            OpenResult::Unsupported(found) if found == version
        ));
    }
    assert_eq!(SCHEMA_VERSION + 1, 17);
}

#[test]
fn fresh_databases_start_at_the_current_version() {
    crate::storage::sqlite_vec::register();
    let mut connection = Connection::open_in_memory().expect("in-memory database opens");
    assert!(matches!(
        initialize(&mut connection, 1).expect("schema initializes"),
        OpenResult::Ready(1)
    ));
    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM memories"), 0);
}

/// Every row `sql` returns, its columns joined by `|`, so a test can compare whole
/// tables before and after a migration.
fn rows(connection: &Connection, sql: &str) -> Vec<String> {
    let mut statement = connection.prepare(sql).expect("row query prepares");
    let columns = statement.column_count();
    statement
        .query_map([], |row| {
            (0..columns)
                .map(|column| {
                    row.get::<_, rusqlite::types::Value>(column)
                        .map(|value| match value {
                            rusqlite::types::Value::Null => "-".to_owned(),
                            rusqlite::types::Value::Integer(value) => value.to_string(),
                            rusqlite::types::Value::Real(value) => value.to_string(),
                            rusqlite::types::Value::Text(value) => value,
                            rusqlite::types::Value::Blob(value) => format!("{value:?}"),
                        })
                })
                .collect::<rusqlite::Result<Vec<_>>>()
                .map(|columns| columns.join("|"))
        })
        .expect("row query runs")
        .collect::<rusqlite::Result<Vec<_>>>()
        .expect("rows read")
}

#[test]
fn a_v3_database_still_migrates_to_the_same_v4_text() {
    let mut connection = v3_database();
    let transaction = connection
        .transaction()
        .expect("fixture transaction starts");
    super::migrate_v3_to_v4(&transaction).expect("v3 fixture migrates to v4");
    transaction.commit().expect("v4 fixture commits");

    assert_eq!(
        rows(
            &connection,
            "SELECT source_id, kind, text FROM memories ORDER BY id"
        ),
        [
            "1|excerpt|User: My cat is called Miso.\nJarvis: Noted, master.",
            "4|excerpt|User: I enjoy hiking in the alps.\nJarvis: Lovely.",
            "3|excerpt|Tomatoes need full sun.",
            "1|fact|The user's cat is named Miso.",
        ]
    );
}

fn vector(axis: usize) -> Vec<u8> {
    let mut vector = vec![0.0; 384];
    vector[axis] = 1.0;
    vector_blob(&vector)
}

/// A v7 database as Jarvis has run it: the v6 fixture (exchanges, a forgotten
/// source, an import, a fact-kind memory, links, facts) plus a timer's reminder in
/// today's form, one in the older form, and a sentence of Darren's that looks like
/// one. Four memories have vectors.
fn v7_database() -> Connection {
    let connection = v6_database();
    connection
        .execute_batch(MIGRATE_V6_TO_V7)
        .expect("v7 schema builds");
    connection
        .execute_batch(
            "INSERT INTO turns (id, session_id, created_at_unix_ms, user_text, assistant_text, outcome)
             VALUES
                 (7, 2, 701, 'My timer ''Tea'', set at 3:05 pm, has just ended. Tell me now that it is up and what it was for, in a sentence or two.', 'Your tea is ready.', 'completed'),
                 (8, 2, 702, 'My timer ended 40 minutes ago, while you were off. Remind me in a sentence or two.', 'A timer ended.', 'completed'),
                 (9, 2, 703, 'My timer has just ended, what was it for?', 'For the pasta.', 'completed');
             INSERT INTO sources (id, kind, turn_id, created_at_unix_ms) VALUES
                 (30, 'conversation', 7, 701),
                 (31, 'conversation', 8, 702),
                 (32, 'conversation', 9, 703);
             INSERT INTO source_links (source_id, depends_on_source_id) VALUES
                 (30, 20),
                 (32, 30);
             INSERT INTO memories (id, source_id, kind, text, created_at_unix_ms, embedding_model) VALUES
                 (100, 30, 'excerpt', 'User: My timer ''Tea'' has just ended.\nJarvis: Your tea is ready.', 701, 'bge-test'),
                 (101, 31, 'excerpt', 'User: My timer ended.\nJarvis: A timer ended.', 702, NULL),
                 (102, 32, 'excerpt', 'User: My timer has just ended, what was it for?\nJarvis: For the pasta.', 703, 'bge-test');
             UPDATE memories SET embedding_model = 'bge-test'
                 WHERE source_id IN (SELECT id FROM sources WHERE kind = 'import');",
        )
        .expect("v7 fixture rows insert");
    for (axis, sql) in [
        "SELECT id FROM memories WHERE source_id = 20",
        "SELECT id FROM memories WHERE text = 'Tomatoes need full sun.'",
        "SELECT 100",
        "SELECT 102",
    ]
    .into_iter()
    .enumerate()
    {
        let id = count(&connection, sql);
        connection
            .execute(
                "INSERT INTO memory_vectors (rowid, embedding) VALUES (?1, ?2)",
                rusqlite::params![id, vector(axis)],
            )
            .expect("v7 vector inserts");
    }
    assert_eq!(count(&connection, "PRAGMA user_version"), 7);
    connection
}

#[test]
fn migrates_v7_to_v8_keeping_what_was_there_and_adding_darrens_words() {
    let mut connection = v7_database();
    let untouched = [
        "SELECT * FROM sources ORDER BY id",
        "SELECT * FROM source_links ORDER BY source_id, depends_on_source_id",
        "SELECT * FROM facts ORDER BY id",
        "SELECT * FROM timers ORDER BY id",
        "SELECT id, session_id, created_at_unix_ms, user_text, assistant_text, outcome
         FROM turns ORDER BY id",
        // Imports, extracted facts, and every exchange that is not a reminder.
        "SELECT id, source_id, kind, text, created_at_unix_ms, embedding_model
         FROM memories WHERE source_id NOT IN (30, 31) AND id <= 102 ORDER BY id",
        "SELECT rowid, embedding FROM memory_vectors WHERE rowid <> 100 ORDER BY rowid",
    ];
    let before = untouched.map(|sql| rows(&connection, sql));

    assert!(matches!(
        initialize(&mut connection, 800).expect("migration runs"),
        OpenResult::Ready(_)
    ));

    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(untouched.map(|sql| rows(&connection, sql)), before);

    // Each active conversation memory is an exchange; imports and facts are neither.
    assert_eq!(
        rows(
            &connection,
            "SELECT source_id FROM memories WHERE conversation_text = 'exchange' ORDER BY source_id"
        ),
        ["1", "4", "20", "21", "32"]
    );
    assert_eq!(
        rows(
            &connection,
            "SELECT s.kind, m.kind FROM memories m JOIN sources s ON s.id = m.source_id
             WHERE m.conversation_text IS NULL ORDER BY m.id"
        ),
        ["import|excerpt", "conversation|fact"]
    );
    // Darren's side of each, from the turn, waiting for a vector.
    assert_eq!(
        rows(
            &connection,
            "SELECT source_id, text, created_at_unix_ms, embedding_model FROM memories
             WHERE conversation_text = 'user' ORDER BY source_id"
        ),
        [
            "1|My cat is called Miso.|101|-",
            "4|I enjoy hiking in the alps.|103|-",
            "20|My sister is called Mia.|201|-",
            "21|What is the time?|202|-",
            "32|My timer has just ended, what was it for?|703|-",
        ]
    );
    // Both reminders are gone and the noting pass will not read them; Darren's
    // lookalike is still to be examined.
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM memories WHERE source_id IN (30, 31)"
        ),
        0
    );
    assert_eq!(
        rows(
            &connection,
            "SELECT id, facts_examined FROM turns WHERE id >= 7 ORDER BY id"
        ),
        ["7|1", "8|1", "9|0"]
    );
    // Only the new rows wait for a vector beyond those that already did.
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM memories m WHERE m.embedding_model IS NOT NULL
             AND NOT EXISTS (SELECT 1 FROM memory_vectors v WHERE v.rowid = m.id)"
        ),
        0
    );
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM memory_vectors"), 3);
    // Deleting a memory still removes its vector.
    connection
        .execute("DELETE FROM memories WHERE id = 102", [])
        .expect("a memory deletes");
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM memory_vectors"), 2);
    assert!(
        connection
            .execute(
                "UPDATE memories SET conversation_text = 'assistant' WHERE id = 1",
                []
            )
            .is_err(),
        "the marker is constrained"
    );
}

/// A v8 database as Jarvis has run it: the v7 fixture after memory-quality's
/// migration, so it has exchanges, Darren's words, vectors, facts and turns that
/// failed or were answered.
fn v8_database() -> Connection {
    let mut connection = v7_database();
    let transaction = connection.transaction().expect("a transaction opens");
    migrate_v7_to_v8(&transaction).expect("v8 schema builds");
    transaction.commit().expect("v8 commits");
    connection
        .execute(
            "INSERT INTO turns (id, session_id, created_at_unix_ms, user_text, outcome)
             VALUES (10, 2, 704, 'A request that timed out.', 'timed_out')",
            [],
        )
        .expect("a failed turn inserts");
    assert_eq!(count(&connection, "PRAGMA user_version"), 8);
    connection
}

#[test]
fn migrates_v8_to_v9_keeping_every_row_and_adding_empty_report_tables() {
    let mut connection = v8_database();
    let tables = [
        "SELECT * FROM turns ORDER BY id",
        "SELECT * FROM sources ORDER BY id",
        "SELECT * FROM source_links ORDER BY source_id, depends_on_source_id",
        "SELECT * FROM memories ORDER BY id",
        "SELECT rowid, embedding FROM memory_vectors ORDER BY rowid",
        "SELECT * FROM facts ORDER BY id",
        "SELECT * FROM timers ORDER BY id",
    ];
    let before = tables.map(|sql| rows(&connection, sql));
    let sessions = rows(
        &connection,
        "SELECT id, started_at_unix_ms FROM sessions ORDER BY id",
    );

    assert!(matches!(
        initialize(&mut connection, 900).expect("migration runs"),
        OpenResult::Ready(_)
    ));

    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(tables.map(|sql| rows(&connection, sql)), before);
    // The migration's own session is the only new row, and no old turn gets a report.
    let after = rows(
        &connection,
        "SELECT id, started_at_unix_ms FROM sessions ORDER BY id",
    );
    assert_eq!(after.len(), sessions.len() + 1);
    assert_eq!(after[..sessions.len()], sessions[..]);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM turn_reports"), 0);
    assert_eq!(
        count(&connection, "SELECT COUNT(*) FROM turn_report_stages"),
        0
    );
}

/// A v9 database as Jarvis has run it: the v8 fixture after turn-reports'
/// migration, with a report of one answer and its two model calls.
fn v9_database() -> Connection {
    let connection = v8_database();
    connection
        .execute_batch(MIGRATE_V8_TO_V9)
        .expect("v9 schema builds");
    connection
        .execute_batch(
            "INSERT INTO turn_reports (
                 turn_id, kind, total_ms, searched_memory, tool_name, tool_outcome, tool_ms,
                 first_audio_ms
             ) VALUES (7, 'prompt', 1800, 0, 'current_time', 'success', 12, 900);
             INSERT INTO turn_report_stages (
                 turn_id, stage, elapsed_ms, first_text_ms, input_tokens, cached_input_tokens,
                 output_tokens
             ) VALUES (7, 1, 700, NULL, 1500, 1400, 20), (7, 2, 1000, 300, 1600, 1500, 30);",
        )
        .expect("v9 fixture rows insert");
    assert_eq!(count(&connection, "PRAGMA user_version"), 9);
    connection
}

#[test]
fn migrates_v9_to_v10_keeping_every_row_and_adding_empty_board_tables() {
    let mut connection = v9_database();
    let tables = [
        "SELECT * FROM turns ORDER BY id",
        "SELECT * FROM sources ORDER BY id",
        "SELECT * FROM source_links ORDER BY source_id, depends_on_source_id",
        "SELECT * FROM memories ORDER BY id",
        "SELECT rowid, embedding FROM memory_vectors ORDER BY rowid",
        "SELECT * FROM facts ORDER BY id",
        "SELECT * FROM timers ORDER BY id",
        "SELECT * FROM turn_reports ORDER BY turn_id",
        "SELECT * FROM turn_report_stages ORDER BY turn_id, stage",
    ];
    let before = tables.map(|sql| rows(&connection, sql));
    let sessions = rows(
        &connection,
        "SELECT id, started_at_unix_ms FROM sessions ORDER BY id",
    );

    assert!(matches!(
        initialize(&mut connection, 1_000).expect("migration runs"),
        OpenResult::Ready(_)
    ));

    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(tables.map(|sql| rows(&connection, sql)), before);
    let after = rows(
        &connection,
        "SELECT id, started_at_unix_ms FROM sessions ORDER BY id",
    );
    assert_eq!(after[..sessions.len()], sessions[..]);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM board_moves"), 0);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM board_ticks"), 0);
}

#[test]
fn only_the_exact_reminder_prompts_count_as_old_reminders() {
    let cases = [
        // Today's form, labelled and not, on time and late, with and without "set at".
        (
            "My timer 'Tea', set at 3:05 pm, has just ended. Tell me now that it is up and what it was for, in a sentence or two.",
            true,
        ),
        (
            "My timer, set at 11:59 am, has just ended. Tell me now that it is up, in a sentence or two.",
            true,
        ),
        (
            "My timer 'Tea' has just ended. Tell me now that it is up and what it was for, in a sentence or two.",
            true,
        ),
        (
            "My timer has just ended. Tell me now that it is up, in a sentence or two.",
            true,
        ),
        (
            "My timer 'Mum's pills', set at 6:00 pm, ended 40 minutes ago, while you were off. Tell me now that it is up and what it was for, in a sentence or two.",
            true,
        ),
        (
            "My timer ended 1 minute ago, while you were off. Tell me now that it is up, in a sentence or two.",
            true,
        ),
        (
            "My timer, set at 6:00 pm, ended less than a minute ago, while you were off. Tell me now that it is up, in a sentence or two.",
            true,
        ),
        // The form before aa2dba8 asked the same way with and without a label.
        (
            "My timer 'Tea', set at 3:05 pm, has just ended. Remind me in a sentence or two.",
            true,
        ),
        (
            "My timer has just ended. Remind me in a sentence or two.",
            true,
        ),
        (
            "My timer ended 125 minutes ago, while you were off. Remind me in a sentence or two.",
            true,
        ),
        // Darren's own sentences, and near misses.
        ("My timer has just ended, what was it for?", false),
        ("My timer has just ended.", false),
        (
            "My timer for tea has just ended. Remind me in a sentence or two.",
            false,
        ),
        (
            "My timer has just ended. Remind me in a sentence or two. Thanks.",
            false,
        ),
        (
            "Set a timer. My timer has just ended. Remind me in a sentence or two.",
            false,
        ),
        (
            "My timer ended ages ago, while you were off. Remind me in a sentence or two.",
            false,
        ),
        (
            "My timer, set at teatime, has just ended. Remind me in a sentence or two.",
            false,
        ),
        (
            "My timer '' has just ended. Remind me in a sentence or two.",
            false,
        ),
        // The new ask names a label only when there is one.
        (
            "My timer 'Tea' has just ended. Tell me now that it is up, in a sentence or two.",
            false,
        ),
        (
            "My timer has just ended. Tell me now that it is up and what it was for, in a sentence or two.",
            false,
        ),
        ("Remind me in a sentence or two.", false),
    ];
    for (prompt, expected) in cases {
        assert_eq!(is_reminder_before_v8(prompt), expected, "{prompt}");
    }
}

#[test]
fn migrates_v10_to_v11_keeping_every_row_and_adding_what_was_told() {
    let mut connection = v9_database();
    connection
        .execute_batch(super::MIGRATE_V9_TO_V10)
        .expect("v10 schema builds");
    connection
        .execute_batch(
            "INSERT INTO board_moves (card, place, file_said)
             VALUES ('calendar/06-adding', 'doing', 'todo');
             INSERT INTO timers (label, ends_at_unix_ms, created_at_unix_ms, state)
             VALUES ('Tea', 700, 600, 'running');",
        )
        .expect("rows of version 10");
    assert_eq!(count(&connection, "PRAGMA user_version"), 10);
    let tables = [
        "SELECT * FROM board_moves",
        "SELECT * FROM timers",
        "SELECT * FROM turns",
        "SELECT * FROM memories",
        "SELECT * FROM facts",
        "SELECT * FROM turn_reports",
    ];
    let before = tables.map(|sql| rows(&connection, sql));
    assert!(before.iter().all(|table| !table.is_empty()));

    assert!(matches!(
        initialize(&mut connection, 800).expect("migration runs"),
        OpenResult::Ready(_)
    ));

    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(tables.map(|sql| rows(&connection, sql)), before);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM unasked_told"), 0);
    assert!(
        connection
            .execute(
                "INSERT INTO unasked_told (key, how, at_unix_ms) VALUES ('a', 'sung', 1)",
                [],
            )
            .is_err(),
        "how it was told is constrained"
    );
}

#[test]
fn migrates_v11_to_v12_keeping_every_row_and_adding_an_empty_wake_word_switch() {
    let mut connection = v9_database();
    connection
        .execute_batch(super::MIGRATE_V9_TO_V10)
        .expect("v10 schema builds");
    connection
        .execute_batch(super::MIGRATE_V10_TO_V11)
        .expect("v11 schema builds");
    connection
        .execute_batch(
            "INSERT INTO unasked_told (key, how, at_unix_ms) VALUES ('event/1', 'said', 650);
             INSERT INTO board_moves (card, place, file_said)
             VALUES ('calendar/06-adding', 'doing', 'todo');
             INSERT INTO timers (label, ends_at_unix_ms, created_at_unix_ms, state)
             VALUES ('Tea', 700, 600, 'running');",
        )
        .expect("rows of version 11");
    assert_eq!(count(&connection, "PRAGMA user_version"), 11);
    let tables = [
        "SELECT * FROM unasked_told",
        "SELECT * FROM board_moves",
        "SELECT * FROM timers",
        "SELECT * FROM turns",
        "SELECT * FROM memories",
        "SELECT * FROM facts",
        "SELECT * FROM turn_reports",
    ];
    let before = tables.map(|sql| rows(&connection, sql));
    assert!(before.iter().all(|table| !table.is_empty()));

    assert!(matches!(
        initialize(&mut connection, 800).expect("migration runs"),
        OpenResult::Ready(_)
    ));

    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(tables.map(|sql| rows(&connection, sql)), before);
    assert_eq!(
        count(&connection, "SELECT COUNT(*) FROM wake_word_switch"),
        0
    );
    let insert = |id: i64, is_on: i64| {
        connection.execute(
            "INSERT INTO wake_word_switch (id, is_on) VALUES (?1, ?2)",
            [id, is_on],
        )
    };
    assert!(insert(2, 1).is_err(), "there is one row");
    assert!(insert(1, 2).is_err(), "it is on or off");
    assert!(insert(1, 0).is_ok());
}

/// A v12 database as Jarvis has run it: ten turns from before there were reports,
/// then two questions with one, and between and after them code questions, which
/// have none.
fn v12_database() -> Connection {
    let connection = v9_database();
    for migration in [
        super::MIGRATE_V9_TO_V10,
        super::MIGRATE_V10_TO_V11,
        super::MIGRATE_V11_TO_V12,
    ] {
        connection.execute_batch(migration).expect("schema builds");
    }
    connection
        .execute_batch(
            "DELETE FROM turn_report_stages;
             DELETE FROM turn_reports;
             INSERT INTO turns (id, session_id, created_at_unix_ms, user_text, assistant_text, outcome)
             VALUES
                 (11, 2, 711, 'What time is it?', 'Noon.', 'completed'),
                 (12, 2, 712, 'How does your code handle timers?', 'By a task.', 'completed'),
                 (13, 2, 713, 'And your code for the board?', NULL, 'prompt_failed'),
                 (14, 2, 714, 'Thanks.', 'Sir.', 'completed');
             INSERT INTO turn_reports (turn_id, kind, total_ms, searched_memory)
             VALUES (11, 'prompt', 800, 0), (14, 'prompt', 900, 0);
             INSERT INTO wake_word_switch (id, is_on) VALUES (1, 0);",
        )
        .expect("rows of version 12");
    assert_eq!(count(&connection, "PRAGMA user_version"), 12);
    connection
}

#[test]
fn migrates_v12_to_v13_keeping_every_row_and_marking_the_code_questions_asked_before() {
    let mut connection = v12_database();
    let tables = [
        "SELECT * FROM turns ORDER BY id",
        "SELECT * FROM turn_reports ORDER BY turn_id",
        "SELECT * FROM sources ORDER BY id",
        "SELECT * FROM memories ORDER BY id",
        "SELECT * FROM facts ORDER BY id",
        "SELECT * FROM wake_word_switch",
    ];
    let before = tables.map(|sql| rows(&connection, sql));
    assert!(before.iter().all(|table| !table.is_empty()));

    assert!(matches!(
        initialize(&mut connection, 800).expect("migration runs"),
        OpenResult::Ready(_)
    ));

    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(tables.map(|sql| rows(&connection, sql)), before);
    // What they sent was not kept, so it is not made up.
    assert_eq!(
        rows(
            &connection,
            "SELECT turn_id, created_at_unix_ms, model, requests, elapsed_ms, input_tokens,
                    output_tokens
             FROM code_runs ORDER BY id"
        ),
        ["12|712|-|-|-|-|-", "13|713|-|-|-|-|-"]
    );
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM code_run_files"), 0);
}

#[test]
fn migrating_a_database_with_no_report_marks_no_code_question() {
    let mut connection = v12_database();
    connection
        .execute_batch("DELETE FROM turn_reports;")
        .expect("no report is left");

    initialize(&mut connection, 800).expect("migration runs");

    assert_eq!(count(&connection, "SELECT COUNT(*) FROM code_runs"), 0);
}

/// A v13 database as Jarvis has run it, with what he told unasked, a timer and a
/// code question.
fn v13_database() -> Connection {
    let connection = v12_database();
    connection
        .execute_batch(super::MIGRATE_V12_TO_V13)
        .expect("schema builds");
    connection
        .execute_batch(
            "INSERT INTO unasked_told (key, how, at_unix_ms)
             VALUES ('event:1798610400000', 'shown', 720),
                    ('event:1798610400000', 'said', 730),
                    ('summary:2026-12-30', 'said', 740);
             INSERT INTO timers (label, ends_at_unix_ms, created_at_unix_ms, state)
             VALUES ('Tea', 760, 750, 'ended');",
        )
        .expect("rows of version 13");
    assert_eq!(count(&connection, "PRAGMA user_version"), 13);
    connection
}

#[test]
fn migrates_v13_to_v14_keeping_every_row_and_making_up_no_alert() {
    let mut connection = v13_database();
    let tables = [
        "SELECT * FROM turns ORDER BY id",
        "SELECT * FROM unasked_told ORDER BY key, how",
        "SELECT * FROM timers ORDER BY id",
        "SELECT * FROM code_runs ORDER BY id",
        "SELECT * FROM facts ORDER BY id",
    ];
    let before = tables.map(|sql| rows(&connection, sql));
    assert!(before.iter().all(|table| !table.is_empty()));

    assert!(matches!(
        initialize(&mut connection, 800).expect("migration runs"),
        OpenResult::Ready(_)
    ));

    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(tables.map(|sql| rows(&connection, sql)), before);
    // An event told before has no words to show.
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM alerts"), 0);

    let insert = |key: &str, kind: &str| {
        connection.execute(
            "INSERT INTO alerts (key, kind, text, aloud, at_unix_ms) VALUES (?1, ?2, 't', 'a', 1)",
            [key, kind],
        )
    };
    assert!(insert("k", "timer").is_ok());
    assert!(insert("k", "timer").is_err(), "a key is kept once");
    assert!(insert("l", "answer").is_err(), "there are four kinds");
}

#[test]
fn migrates_v14_to_v15_keeping_every_row_with_no_title_and_nothing_deleted() {
    let mut connection = v13_database();
    connection
        .execute_batch(super::MIGRATE_V13_TO_V14)
        .expect("schema builds");
    connection
        .execute_batch(
            "INSERT INTO alerts (key, kind, text, aloud, at_unix_ms)
             VALUES ('timer:1', 'timer', 'Tea is ready.', 'Tea is ready, sir.', 760);",
        )
        .expect("a row of version 14");
    assert_eq!(count(&connection, "PRAGMA user_version"), 14);
    let tables = [
        "SELECT * FROM turns ORDER BY id",
        "SELECT * FROM sources ORDER BY id",
        "SELECT * FROM facts ORDER BY id",
        "SELECT * FROM alerts ORDER BY id",
    ];
    let before = tables.map(|sql| rows(&connection, sql));
    let sessions = "SELECT id, started_at_unix_ms FROM sessions ORDER BY id";
    let sessions_before = rows(&connection, sessions);
    assert!(before.iter().all(|table| !table.is_empty()));
    assert!(!sessions_before.is_empty());

    let OpenResult::Ready(session) = initialize(&mut connection, 800).expect("migration runs")
    else {
        panic!("version 14 is supported");
    };

    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(tables.map(|sql| rows(&connection, sql)), before);
    // Every old conversation, and the one of this start.
    let mut sessions_after = rows(&connection, sessions);
    assert_eq!(sessions_after.pop(), Some(format!("{session}|800")));
    assert_eq!(sessions_after, sessions_before);
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM sessions
             WHERE title IS NOT NULL OR title_failures <> 0 OR deleted_at_unix_ms IS NOT NULL"
        ),
        0
    );
}

#[test]
fn migrates_v15_to_v16_keeping_every_fact_with_nothing_said_of_it_yet() {
    let mut connection = v13_database();
    for step in [super::MIGRATE_V13_TO_V14, super::MIGRATE_V14_TO_V15] {
        connection.execute_batch(step).expect("schema builds");
    }
    assert_eq!(count(&connection, "PRAGMA user_version"), 15);
    let tables = [
        "SELECT * FROM turns ORDER BY id",
        "SELECT * FROM facts ORDER BY id",
    ];
    let before = tables.map(|sql| rows(&connection, sql));
    assert!(before.iter().all(|table| !table.is_empty()));

    let OpenResult::Ready(_) = initialize(&mut connection, 800).expect("migration runs") else {
        panic!("version 15 is supported");
    };

    assert_eq!(count(&connection, "PRAGMA user_version"), SCHEMA_VERSION);
    assert_eq!(tables.map(|sql| rows(&connection, sql)), before);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM limit_notes"), 0);
}
