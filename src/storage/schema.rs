use rusqlite::{Transaction, TransactionBehavior, params};

use super::chunking::{MAX_CHUNK_BYTES, split};

pub(super) const SCHEMA_VERSION: i64 = 16;

const CREATE_SCHEMA_V1: &str = include_str!("migrations/v1.sql");

const MIGRATE_V1_TO_V2: &str = include_str!("migrations/v2.sql");

const MIGRATE_V2_TO_V3: &str = include_str!("migrations/v3.sql");

/// v4 replaces the extraction/projection pipeline (jobs, leases, outbox,
/// LanceDB) with one transactional store: `memories` plus an FTS5 keyword index
/// and a sqlite-vec vector table, both kept in sync by triggers.
const CREATE_V4_TABLES: &str = include_str!("migrations/v4_create_tables.sql");

const DROP_V3_TABLES: &str = include_str!("migrations/v4_drop_v3_tables.sql");

/// v5 adds the facts list: short facts about the user that go into every request.
/// Facts are their own table, never rows in `memories`, so no search returns them.
/// The per-fact byte limit and the list cap are enforced in Rust (see
/// `storage/facts.rs`), not here, so raising one never needs a table rebuild.
/// `AUTOINCREMENT` keeps a removed fact's id from ever naming a later fact.
const MIGRATE_V4_TO_V5: &str = include_str!("migrations/v5.sql");

/// v6 lets Jarvis note facts by itself while idle (fast-memory 05): each turn
/// carries whether that pass has examined it yet. Turns that exist when the
/// database is migrated are marked examined: the pass looks at what is said from
/// now on, and does not start a Gemma run for every past turn on the first idle.
/// (To read the old turns anyway: `UPDATE turns SET facts_examined = 0`.)
/// The partial index keeps "the oldest turn still to examine" cheap on a large
/// archive; the query in `storage/noting.rs` repeats its predicate.
const MIGRATE_V5_TO_V6: &str = include_str!("migrations/v6.sql");

/// v7 adds timers (timers spec D13): their own table, never rows in `memories`.
/// Times are unix milliseconds and the state is text with a CHECK. The limit on
/// pending and running timers and the label length are enforced by the callers
/// (`storage/timers/`, the timer tool), so changing one never needs a table rebuild.
const MIGRATE_V6_TO_V7: &str = include_str!("migrations/v7.sql");

/// v8 marks a conversation memory as Darren's words (`user`) or the whole
/// exchange (`exchange`); imports and extracted facts have no marker. Every
/// conversation memory that exists is a whole exchange.
const MARK_V8_EXCHANGES: &str = include_str!("migrations/v8_mark_exchanges.sql");

/// A vector search takes its nearest rows before any join, so the vector table
/// itself has to know which rows are exchanges. vec0 cannot add a column: the
/// table is rebuilt around the vectors it holds.
const REBUILD_V8_VECTORS: &str = include_str!("migrations/v8_rebuild_vectors.sql");

/// v9 adds how each turn went (turn-reports): `turn_reports`, one row per turn, and
/// `turn_report_stages`, one per model call. Times are whole milliseconds and NULL
/// means not observed. The only CHECKs are ones the Rust types cannot break, so a
/// report never fails on its own and costs Darren the turn. Older turns get none.
const MIGRATE_V8_TO_V9: &str = include_str!("migrations/v9.sql");

/// v10 keeps what Darren does to the work board (work-board 03) until the ticket
/// files say it too: `board_moves`, one row per moved card, and `board_ticks`, one
/// per ticked check. `AUTOINCREMENT` gives a card that is moved again a larger id,
/// so the ids order the moves, and deleting a row by id never takes a newer one.
const MIGRATE_V9_TO_V10: &str = include_str!("migrations/v10.sql");

/// v11 keeps what Jarvis told without being asked (speaks-first 01), `unasked_told`:
/// one row per key and way of telling, so nothing is said twice after a restart.
const MIGRATE_V10_TO_V11: &str = include_str!("migrations/v11.sql");

/// v12 keeps whether Darren wants Jarvis to listen for his name (wake-word 05),
/// `wake_word_switch`: at most one row, and without it he does.
const MIGRATE_V11_TO_V12: &str = include_str!("migrations/v12.sql");

/// v13 keeps what each code question sent (observability 02): `code_runs`, one row
/// per question, and `code_run_files`, one per file read. A stopped question has
/// no turn. The code questions already archived get a row that says only that they
/// were ones: the turns without a report after the first with one (a turn whose
/// run was cut off is one too, and cannot be told apart). No CHECK: a row must
/// never fail on its own and cost Darren the turn.
const MIGRATE_V12_TO_V13: &str = include_str!("migrations/v13.sql");

/// v14 keeps the words of what Jarvis told by himself (speaks-first 07), `alerts`,
/// for some days. It is its own table: `unasked_told` keeps keys for good, so that
/// nothing is said twice. What was told before has no words, so none is made up.
const MIGRATE_V13_TO_V14: &str = include_str!("migrations/v14.sql");

/// v15 lets a conversation have a title and be deleted (sessions 04 and 05), all in
/// `sessions`: `title` is null until one is made, `title_failures` counts the runs
/// that made none, and `deleted_at_unix_ms` is set from the tap on the bin until the
/// conversation is erased or put back.
const MIGRATE_V14_TO_V15: &str = include_str!("migrations/v15.sql");
const MIGRATE_V15_TO_V16: &str = include_str!("migrations/v16.sql");

pub(super) enum OpenResult {
    Ready(i64),
    Unsupported(i64),
}

pub(super) fn initialize(
    connection: &mut rusqlite::Connection,
    started_at_unix_ms: i64,
) -> Result<OpenResult, rusqlite::Error> {
    connection.busy_timeout(std::time::Duration::from_secs(1))?;
    connection.execute_batch("PRAGMA foreign_keys = ON;")?;

    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: i64 = transaction.query_row("PRAGMA user_version", [], |row| row.get(0))?;

    // LEARNING: each arm falls through the remaining migrations in order, so a
    // database at any older version reaches the current schema in one commit.
    if !(0..=SCHEMA_VERSION).contains(&version) {
        return Ok(OpenResult::Unsupported(version));
    }
    if version < 1 {
        transaction.execute_batch(CREATE_SCHEMA_V1)?;
    }
    if version < 2 {
        transaction.execute_batch(MIGRATE_V1_TO_V2)?;
    }
    if version < 3 {
        transaction.execute_batch(MIGRATE_V2_TO_V3)?;
    }
    if version < 4 {
        migrate_v3_to_v4(&transaction)?;
    }
    if version < 5 {
        transaction.execute_batch(MIGRATE_V4_TO_V5)?;
    }
    if version < 6 {
        transaction.execute_batch(MIGRATE_V5_TO_V6)?;
    }
    if version < 7 {
        transaction.execute_batch(MIGRATE_V6_TO_V7)?;
    }
    if version < 8 {
        migrate_v7_to_v8(&transaction)?;
    }
    if version < 9 {
        transaction.execute_batch(MIGRATE_V8_TO_V9)?;
    }
    if version < 10 {
        transaction.execute_batch(MIGRATE_V9_TO_V10)?;
    }
    if version < 11 {
        transaction.execute_batch(MIGRATE_V10_TO_V11)?;
    }
    if version < 12 {
        transaction.execute_batch(MIGRATE_V11_TO_V12)?;
    }
    if version < 13 {
        transaction.execute_batch(MIGRATE_V12_TO_V13)?;
    }
    if version < 14 {
        transaction.execute_batch(MIGRATE_V13_TO_V14)?;
    }
    if version < 15 {
        transaction.execute_batch(MIGRATE_V14_TO_V15)?;
    }
    if version < 16 {
        transaction.execute_batch(MIGRATE_V15_TO_V16)?;
    }
    let session_id = create_session(&transaction, started_at_unix_ms)?;

    transaction.commit()?;
    Ok(OpenResult::Ready(session_id))
}

/// Moves v3 memory into the v4 tables, keeping source ids so lineage links map
/// one-to-one. Suppressed sources become `forgotten` and keep no memories.
fn migrate_v3_to_v4(transaction: &Transaction<'_>) -> Result<(), rusqlite::Error> {
    transaction.execute_batch(CREATE_V4_TABLES)?;

    transaction.execute(
        "INSERT OR IGNORE INTO sources (
            id, kind, turn_id, path_key, display_name, revision_sha256, state,
            created_at_unix_ms
         )
         SELECT s.id, s.kind,
                CASE WHEN s.kind = 'conversation' THEN s.turn_id END,
                CASE WHEN s.kind = 'import' THEN s.source_key END,
                CASE WHEN s.kind = 'import' THEN COALESCE(s.display_source, s.source_key) END,
                CASE WHEN s.kind = 'import' THEN s.revision_sha256 END,
                CASE
                    WHEN s.state = 'suppressed' OR EXISTS (
                        SELECT 1 FROM source_suppressions ss WHERE ss.source_id = s.id
                    ) THEN 'forgotten'
                    WHEN s.state = 'superseded' THEN 'superseded'
                    ELSE 'active'
                END,
                s.created_at_unix_ms
         FROM memory_sources s
         WHERE s.kind IN ('conversation', 'import')
         ORDER BY s.id",
        [],
    )?;
    transaction.execute(
        "INSERT OR IGNORE INTO source_links (source_id, depends_on_source_id)
         SELECT d.source_id, d.depends_on_source_id FROM source_dependencies d
         WHERE d.source_id IN (SELECT id FROM sources)
           AND d.depends_on_source_id IN (SELECT id FROM sources)",
        [],
    )?;

    // Completed, eligible turns that were never backfilled get a source now.
    transaction.execute(
        "INSERT INTO sources (kind, turn_id, created_at_unix_ms)
         SELECT 'conversation', t.id, t.created_at_unix_ms FROM turns t
         WHERE t.outcome = 'completed' AND t.memory_eligible = 1
           AND NOT EXISTS (SELECT 1 FROM sources s WHERE s.turn_id = t.id)
         ORDER BY t.id",
        [],
    )?;

    // Conversations are re-chunked from the archived turn text.
    let turns = {
        let mut statement = transaction.prepare(
            "SELECT s.id, s.created_at_unix_ms, t.user_text, t.assistant_text
             FROM sources s JOIN turns t ON t.id = s.turn_id
             WHERE s.kind = 'conversation' AND s.state = 'active'
               AND t.assistant_text IS NOT NULL
             ORDER BY s.id",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (source_id, created_at, user_text, assistant_text) in turns {
        for chunk in split(
            &conversation_text_v4(&user_text, &assistant_text),
            MAX_CHUNK_BYTES,
        ) {
            transaction.execute(
                "INSERT INTO memories (source_id, kind, text, created_at_unix_ms)
                 VALUES (?1, 'excerpt', ?2, ?3)",
                params![source_id, chunk, created_at],
            )?;
        }
    }

    // Imported chunks and extracted facts keep their v3 text.
    transaction.execute(
        "INSERT INTO memories (source_id, kind, text, created_at_unix_ms)
         SELECT r.source_id, 'excerpt', r.text, r.created_at_unix_ms
         FROM memory_records r JOIN sources s ON s.id = r.source_id
         WHERE r.record_kind = 'imported_chunk' AND r.status = 'active'
           AND s.kind = 'import' AND s.state = 'active'
         ORDER BY r.id",
        [],
    )?;
    transaction.execute(
        "INSERT INTO memories (source_id, kind, text, created_at_unix_ms)
         SELECT r.source_id, 'fact', r.text, r.created_at_unix_ms
         FROM memory_records r JOIN sources s ON s.id = r.source_id
         WHERE r.record_kind NOT IN ('source_excerpt', 'imported_chunk')
           AND r.status = 'active' AND s.state = 'active'
         ORDER BY r.id",
        [],
    )?;

    transaction.execute_batch(DROP_V3_TABLES)
}

/// `chunking::conversation_text` as it was when v4 was written. Frozen, so that
/// an old migration keeps its output.
fn conversation_text_v4(user_text: &str, assistant_text: &str) -> String {
    format!(
        "User: {}\nJarvis: {}",
        user_text.trim(),
        assistant_text.trim()
    )
}

/// Keeps Darren's words as a memory of their own beside each exchange, so that an
/// ordinary search never reads what Jarvis said (memory-quality D1), and stops
/// old timer reminders from being memories (D2).
fn migrate_v7_to_v8(transaction: &Transaction<'_>) -> Result<(), rusqlite::Error> {
    transaction.execute_batch(MARK_V8_EXCHANGES)?;
    // Before the vector table is rebuilt: the delete trigger removes their vectors.
    drop_reminder_memories(transaction)?;
    transaction.execute_batch(REBUILD_V8_VECTORS)?;
    add_user_words(transaction)
}

/// Deletes the memories of every archived timer reminder and marks its turn
/// examined, or the noting pass would still read Jarvis's line as Darren's. The
/// source and its links stay as they are.
fn drop_reminder_memories(transaction: &Transaction<'_>) -> Result<(), rusqlite::Error> {
    let turns = {
        let mut statement = transaction.prepare("SELECT id, user_text FROM turns")?;
        statement
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (turn_id, user_text) in turns {
        if !is_reminder_before_v8(&user_text) {
            continue;
        }
        transaction.execute(
            "DELETE FROM memories WHERE source_id IN (SELECT id FROM sources WHERE turn_id = ?1)",
            [turn_id],
        )?;
        transaction.execute(
            "UPDATE turns SET facts_examined = 1 WHERE id = ?1",
            [turn_id],
        )?;
    }
    Ok(())
}

/// Adds the `user` memory of every exchange, from the archived turn. The new rows
/// have no vector yet; idle passes embed them.
fn add_user_words(transaction: &Transaction<'_>) -> Result<(), rusqlite::Error> {
    let turns = {
        let mut statement = transaction.prepare(
            "SELECT s.id, s.created_at_unix_ms, t.user_text
             FROM sources s JOIN turns t ON t.id = s.turn_id
             WHERE EXISTS (SELECT 1 FROM memories m
                           WHERE m.source_id = s.id AND m.conversation_text = 'exchange')
             ORDER BY s.id",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (source_id, created_at, user_text) in turns {
        for chunk in split(&user_text, MAX_CHUNK_BYTES) {
            transaction.execute(
                "INSERT INTO memories
                     (source_id, kind, text, created_at_unix_ms, conversation_text)
                 VALUES (?1, 'excerpt', ?2, ?3, 'user')",
                params![source_id, chunk, created_at],
            )?;
        }
    }
    Ok(())
}

/// Whether `prompt` is a timer reminder that was archived before v8. These are the
/// forms `reminder_prompt` has had, frozen here (storage cannot import from
/// features): `My timer['<label>'][, set at 3:05 pm,] <ended>. <ask>`. The whole
/// prompt has to match, so a sentence of Darren's that starts alike is kept.
fn is_reminder_before_v8(prompt: &str) -> bool {
    // Since `aa2dba8` the ask tells whether there was a label; before it, it did not.
    let asks = [
        (
            ". Tell me now that it is up and what it was for, in a sentence or two.",
            Some(true),
        ),
        (
            ". Tell me now that it is up, in a sentence or two.",
            Some(false),
        ),
        (". Remind me in a sentence or two.", None),
    ];
    let Some((rest, has_label)) = asks
        .into_iter()
        .find_map(|(ask, has_label)| Some((prompt.strip_suffix(ask)?, has_label)))
    else {
        return false;
    };
    let Some(rest) = without_ending(rest) else {
        return false;
    };
    match without_set_time(rest)
        .unwrap_or(rest)
        .strip_prefix("My timer")
    {
        Some("") => has_label != Some(true),
        Some(tail) => {
            has_label != Some(false)
                && tail
                    .strip_prefix(" '")
                    .and_then(|tail| tail.strip_suffix('\''))
                    .is_some_and(|label| !label.is_empty())
        }
        None => false,
    }
}

/// `text` without "has just ended" or "ended <how long> ago, while you were off".
fn without_ending(text: &str) -> Option<&str> {
    if let Some(rest) = text.strip_suffix(" has just ended") {
        return Some(rest);
    }
    let late = text.strip_suffix(" ago, while you were off")?;
    let rest = if let Some(rest) = late
        .strip_suffix(" less than a minute")
        .or_else(|| late.strip_suffix(" 1 minute"))
    {
        rest
    } else {
        let (rest, minutes) = late.strip_suffix(" minutes")?.rsplit_once(' ')?;
        if !is_number(minutes) {
            return None;
        }
        rest
    };
    rest.strip_suffix(" ended")
}

/// `text` without a trailing ", set at 3:05 pm,".
fn without_set_time(text: &str) -> Option<&str> {
    let text = text
        .strip_suffix(" am,")
        .or_else(|| text.strip_suffix(" pm,"))?;
    let (rest, clock) = text.rsplit_once(", set at ")?;
    let (hour, minute) = clock.split_once(':')?;
    (is_number(hour) && is_number(minute)).then_some(rest)
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

pub(super) fn create_session(
    transaction: &Transaction<'_>,
    started_at_unix_ms: i64,
) -> Result<i64, rusqlite::Error> {
    transaction.execute(
        "INSERT INTO sessions (started_at_unix_ms) VALUES (?1)",
        [started_at_unix_ms],
    )?;
    Ok(transaction.last_insert_rowid())
}

#[cfg(test)]
#[path = "../../tests/unit/storage/schema_tests.rs"]
mod tests;
