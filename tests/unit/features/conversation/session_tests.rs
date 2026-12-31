use std::{
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rig_agent::{
    AgentBuilder,
    prelude::{CompletionError, CompletionModel},
};
use rig_core::{
    completion::{CompletionRequest, CompletionResponse, Usage},
    message::{Message, ToolResultContent, UserContent},
    streaming::StreamingCompletionResponse,
    test_utils::{MockCompletionModel, MockStreamEvent},
};
use rusqlite::{Connection, types::Value};
use serde_json::json;
use tokio::sync::mpsc;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use crate::storage::{CodeRunReport, Speaker};
use crate::tools::calendar::{CalendarAccess, CalendarFailure};
use crate::{
    clients::google_calendar::GoogleCalendar,
    clients::remote_embeddings::RemoteEmbeddings,
    config::EmbeddingConfig,
    features::{
        assistant::{Assistant, GaveUp, LookBackReport, TitleWriter, ToolStageOutcome},
        memory::{MemoryService, RecallMode, facts_message, new_facts_message},
    },
    storage::{ArchiveOutcome, FactOrigin, MemoryEligibility, MemorySaveState, TurnId},
};

use super::{
    ConversationSession, ConversationTurn, Resumed, WhichConversation, merge_source_dependencies,
    without_searched_again,
};
use crate::features::assistant::ToolUse;
use crate::features::conversation::ConversationTitler;
use crate::storage::{EarlierExchange, SessionId, SourceId};
use crate::tools::web_search::WebSearchTool;
use rig_agent::tool::Tool;

impl ConversationSession {
    /// Drives the production `respond_stream` path with no memory and no search,
    /// draining visible deltas concurrently as the CLI would.
    async fn respond(&mut self, assistant: &Assistant, prompt: &str) -> ConversationTurn {
        self.respond_in_mode(assistant, None, RecallMode::Skip, prompt)
            .await
    }

    /// Same, with `mode` deciding whether `memory` is searched.
    async fn respond_with_memory(
        &mut self,
        assistant: &Assistant,
        memory: &MemoryService,
        mode: RecallMode,
        prompt: &str,
    ) -> ConversationTurn {
        self.respond_in_mode(assistant, Some(memory), mode, prompt)
            .await
    }

    /// A run Jarvis starts by itself, as the REPL runs a timer's reminder.
    async fn remind(&mut self, assistant: &Assistant, prompt: &str) -> ConversationTurn {
        let (deltas, mut receiver) = mpsc::channel(16);
        let drain = async { while receiver.recv().await.is_some() {} };
        let panels = crate::features::panel::channel().0;
        let (turn, ()) = tokio::join!(
            self.respond_stream(
                assistant,
                None,
                RecallMode::Skip,
                ToolUse::Forbidden,
                &panels,
                prompt,
                deltas
            ),
            drain
        );
        turn
    }

    async fn respond_in_mode(
        &mut self,
        assistant: &Assistant,
        memory: Option<&MemoryService>,
        mode: RecallMode,
        prompt: &str,
    ) -> ConversationTurn {
        let (deltas, mut receiver) = mpsc::channel(16);
        let drain = async { while receiver.recv().await.is_some() {} };
        let panels = crate::features::panel::channel().0;
        let (turn, ()) = tokio::join!(
            self.respond_stream(
                assistant,
                memory,
                mode,
                ToolUse::Offered,
                &panels,
                prompt,
                deltas
            ),
            drain
        );
        turn
    }
}

fn answer(text: &str) -> Vec<MockStreamEvent> {
    vec![
        MockStreamEvent::text(text),
        MockStreamEvent::final_response(Usage::new()),
    ]
}

fn failure(message: &str) -> Vec<MockStreamEvent> {
    vec![MockStreamEvent::error(message)]
}

static NEXT_PATH: AtomicUsize = AtomicUsize::new(0);

fn user_message(text: &str) -> Message {
    Message::User {
        content: vec![UserContent::text(text)],
    }
}

fn archive_path() -> PathBuf {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after the Unix epoch")
        .as_nanos();
    let suffix = NEXT_PATH.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "jarvis-conversation-{}-{timestamp}-{suffix}.sqlite3",
        std::process::id()
    ))
}

fn remove_archive(path: &std::path::Path) {
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn history_only_answer_keeps_recalled_source_lineage_for_forget_cascade() {
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());
    let archive = session.archive.as_ref().expect("archive is open");
    let repository = archive.memory_repository();
    let recalled = repository
        .import_source(
            "/notes/fact.txt".to_owned(),
            "fact.txt".to_owned(),
            "The workshop is on Tuesday.".to_owned(),
        )
        .await
        .expect("source should import");

    let answer_b = archive
        .append_turn(
            "When is the workshop?",
            ArchiveOutcome::Completed("It is on Tuesday.".to_owned()),
            MemoryEligibility::Eligible,
            &[recalled.source_id],
            None,
        )
        .await
        .expect("answer B should archive");
    let answer_b_source = answer_b.source_id.expect("eligible answer has a source");

    // Turn C only needs native history at inference time. Its archive lineage must
    // still include the recalled source that informed turn B, or forgetting that
    // source could leave C searchable.
    let dependencies = merge_source_dependencies(&[recalled.source_id, answer_b_source], &[]);
    let answer_c = archive
        .append_turn(
            "And when is that?",
            ArchiveOutcome::Completed("Tuesday.".to_owned()),
            MemoryEligibility::Eligible,
            &dependencies,
            None,
        )
        .await
        .expect("answer C should archive");
    let answer_c_source = answer_c.source_id.expect("eligible answer has a source");
    repository
        .forget_source(recalled.source_id)
        .await
        .expect("forget should suppress the source lineage");

    drop(repository);
    drop(session);
    let connection = Connection::open(&path).expect("archive database opens");
    let child_depends_on_recalled: bool = connection
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM source_links
                WHERE source_id = ?1 AND depends_on_source_id = ?2
            )",
            rusqlite::params![answer_c_source.0, recalled.source_id.0],
            |row| row.get(0),
        )
        .expect("C lineage is queryable");
    // C stays, with Darren's words; its exchange, which holds the answer, is gone.
    let child_memories: Vec<String> = connection
        .prepare(
            "SELECT m.text FROM memories m JOIN sources s ON s.id = m.source_id
             WHERE s.id = ?1 AND s.state = 'active' ORDER BY m.id",
        )
        .and_then(|mut statement| {
            statement
                .query_map([answer_c_source.0], |row| row.get(0))?
                .collect()
        })
        .expect("C memories are queryable");
    assert!(child_depends_on_recalled);
    assert_eq!(child_memories, ["And when is that?"]);

    drop(connection);
    remove_archive(&path);
}

#[tokio::test]
async fn history_reaches_next_request_once_and_failed_prompt_is_not_retained() {
    let model = MockCompletionModel::from_stream_turns([
        answer("first answer"),
        failure("temporary provider failure"),
        answer("third answer"),
    ]);
    let model_handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());

    let first = session.respond(&assistant, "first prompt").await;
    let first_messages = first
        .run
        .as_ref()
        .expect("first response succeeds")
        .response
        .messages()
        .expect("Rig should return the successful batch")
        .to_vec();

    let failed = session.respond(&assistant, "failed prompt").await;
    assert!(failed.run.is_err());
    assert_eq!(session.history.stored_messages(), first_messages);

    let third = session.respond(&assistant, "third prompt").await;
    assert!(third.run.is_ok());
    let requests = model_handle.requests();
    assert_eq!(model_handle.request_count(), 3);
    assert_eq!(requests[2].chat_history.len(), first_messages.len() + 1);
    assert_eq!(
        &requests[2].chat_history[..first_messages.len()],
        first_messages.as_slice()
    );
    assert_eq!(
        requests[2].chat_history.last(),
        Some(&user_message("third prompt"))
    );

    drop(session);
    let connection = Connection::open(&path).expect("archive database opens");
    let mut statement = connection
        .prepare("SELECT user_text, assistant_text, outcome FROM turns ORDER BY id")
        .expect("turn query prepares");
    let archived_turns = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .expect("turn query runs")
        .collect::<Result<Vec<_>, _>>()
        .expect("turn rows are readable");
    assert_eq!(
        archived_turns,
        vec![
            (
                "first prompt".to_owned(),
                Some("first answer".to_owned()),
                "completed".to_owned(),
            ),
            ("failed prompt".to_owned(), None, "prompt_failed".to_owned(),),
            (
                "third prompt".to_owned(),
                Some("third answer".to_owned()),
                "completed".to_owned(),
            ),
        ]
    );
    assert!(archived_turns.iter().all(|(user, answer, outcome)| {
        let assistant_text_is_safe = match answer {
            Some(answer) => !answer.contains("temporary provider failure"),
            None => true,
        };
        !user.contains("temporary provider failure")
            && assistant_text_is_safe
            && !outcome.contains("temporary provider failure")
    }));

    drop(statement);
    drop(connection);
    remove_archive(&path);
}

#[tokio::test]
async fn the_titler_outlives_a_reset_and_leaves_the_conversation_going_on() {
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    session.reset().await.expect("the archive opens");
    assert!(session.titling().is_none(), "no titler was given");
    let titles = session.titles_repository().expect("there is an archive");
    session.set_titler(ConversationTitler::new(
        TitleWriter::new(MockCompletionModel::default()),
        titles,
    ));
    let first = session.titling().expect("a titler").current;

    session.reset().await.expect("a new session");

    let second = session.titling().expect("still a titler").current;
    assert_ne!(first, second);
    remove_archive(&path);
}

#[tokio::test]
async fn reset_starts_fresh_context_and_preserves_archive_rows() {
    let path = archive_path();
    let model = MockCompletionModel::from_stream_turns([
        answer("saved answer"),
        answer("new session answer"),
    ]);
    let model_handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let mut session = ConversationSession::new(path.clone());

    assert!(session.reset().await.is_ok());
    let turn = session.respond(&assistant, "saved prompt").await;
    assert!(turn.run.is_ok());
    assert!(turn.archive_error.is_none());
    assert!(!session.history.stored_messages().is_empty());

    assert!(session.reset().await.is_ok());
    assert!(session.history.stored_messages().is_empty());
    let next = session.respond(&assistant, "new session prompt").await;
    assert!(next.run.is_ok());
    drop(session);

    let requests = model_handle.requests();
    assert_eq!(model_handle.request_count(), 2);
    assert_eq!(
        requests[1].chat_history,
        vec![user_message("new session prompt")]
    );

    let connection = Connection::open(&path).expect("archive database opens");
    let session_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
        .expect("session count is readable");
    let turn_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM turns", [], |row| row.get(0))
        .expect("turn count is readable");
    assert_eq!(session_count, 2);
    assert_eq!(turn_count, 2);

    drop(connection);
    remove_archive(&path);
}

#[tokio::test]
async fn archive_write_failure_keeps_model_result_and_allows_the_next_run() {
    let path = archive_path();
    let model =
        MockCompletionModel::from_stream_turns([answer("visible answer"), answer("next answer")]);
    let model_handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());

    let connection = Connection::open(&path).expect("archive database opens");
    connection
        .execute_batch(
            "CREATE TRIGGER fail_test_turn BEFORE INSERT ON turns \
                 BEGIN SELECT RAISE(ABORT, 'simulated archive write failure'); END;",
        )
        .expect("test trigger is created");
    drop(connection);

    let turn = session.respond(&assistant, "write will fail").await;
    let first_messages = turn
        .run
        .as_ref()
        .expect("model response remains successful")
        .response
        .messages()
        .expect("Rig should return the successful batch")
        .to_vec();
    assert_eq!(
        turn.run
            .as_ref()
            .expect("model response remains successful")
            .response
            .output(),
        "visible answer"
    );
    assert!(turn.archive_error.is_some());
    assert_eq!(model_handle.request_count(), 1);

    let connection = Connection::open(&path).expect("archive database opens");
    connection
        .execute_batch("DROP TRIGGER fail_test_turn;")
        .expect("test trigger is removed");
    drop(connection);

    let next = session.respond(&assistant, "after archive failure").await;
    assert!(next.run.is_ok());
    assert!(next.archive_error.is_none());
    let requests = model_handle.requests();
    assert_eq!(model_handle.request_count(), 2);
    assert_eq!(requests[1].chat_history.len(), first_messages.len() + 1);
    assert_eq!(
        &requests[1].chat_history[..first_messages.len()],
        first_messages.as_slice()
    );
    assert_eq!(
        requests[1].chat_history.last(),
        Some(&user_message("after archive failure"))
    );

    drop(session);
    let connection = Connection::open(&path).expect("archive database opens");
    let saved_turn_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM turns", [], |row| row.get(0))
        .expect("saved turn count is readable");
    assert_eq!(saved_turn_count, 1);
    drop(connection);
    remove_archive(&path);
}

/// A session whose archive holds "My cat is called Miso." as searchable memory,
/// with memory opened against an embedding server that always refuses (recall is
/// then keyword-only, which is enough here). The server is returned so tests can
/// count the requests it received.
async fn session_with_cat_memory() -> (ConversationSession, PathBuf, MemoryService, MockServer) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let embeddings = RemoteEmbeddings::new(&EmbeddingConfig {
        base_url: format!("{}/v1", server.uri()),
        model: "bge-test".to_owned(),
    })
    .expect("a localhost URL is allowed");
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());
    session
        .archive
        .as_ref()
        .expect("archive is open")
        .append_turn(
            "My cat is called Miso.",
            ArchiveOutcome::Completed("Noted, master.".to_owned()),
            MemoryEligibility::Eligible,
            &[],
            None,
        )
        .await
        .expect("remembered turn archives");
    let memory = MemoryService::open(
        session.memory_repository().expect("archive is open"),
        embeddings,
    );
    memory.wait_until_embedder_idle().await;
    (session, path, memory, server)
}

/// How many embedding requests the server has received.
async fn embedding_requests(server: &MockServer) -> usize {
    server
        .received_requests()
        .await
        .expect("request recording is on")
        .iter()
        .filter(|request| request.url.path() == "/v1/embeddings")
        .count()
}

#[tokio::test]
async fn recalled_memory_is_sent_with_the_run_but_never_stored_in_history() {
    let model = MockCompletionModel::from_stream_turns([
        answer("Your cat has a name."),
        answer("No further notes."),
    ]);
    let model_handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let (mut session, path, memory, server) = session_with_cat_memory().await;

    let first = session
        .respond_with_memory(
            &assistant,
            &memory,
            RecallMode::Search(Speaker::Darren),
            "What is my cat called?",
        )
        .await;
    let first_batch = first
        .run
        .as_ref()
        .expect("first response succeeds")
        .response
        .messages()
        .expect("Rig should return the successful batch")
        .to_vec();
    let second = session
        .respond_with_memory(&assistant, &memory, RecallMode::Skip, "Anything else?")
        .await;
    assert!(second.run.is_ok());

    let requests = model_handle.requests();
    assert_eq!(requests.len(), 2);
    // With no history yet, the first request carried the memory directly
    // before the prompt (with history it would sit before the last exchange)...
    assert_eq!(requests[0].chat_history.len(), 2);
    assert!(
        format!("{:?}", requests[0].chat_history[0]).contains("Miso"),
        "recalled memory should reach the model"
    );
    // The prompt is sent with a note about the one memory.
    let sent = format!("{:?}", requests[0].chat_history[1]);
    assert!(sent.contains("What is my cat called?") && sent.contains("file above"));
    // ...but the stored batch is only the prompt and the answer, so the second
    // request starts with exactly that batch and no memory message.
    assert_eq!(first_batch.len(), 2);
    assert_eq!(first_batch[0], user_message("What is my cat called?"));
    assert!(!format!("{first_batch:?}").contains("Miso"));
    assert_eq!(
        requests[1].chat_history[..first_batch.len()],
        first_batch[..]
    );
    assert_eq!(
        requests[1].chat_history.last(),
        Some(&user_message("Anything else?"))
    );
    assert!(!format!("{:?}", requests[1].chat_history).contains("Miso"));
    assert!(!format!("{:?}", session.history.stored_messages()).contains("Miso"));

    // The second run looked back by itself, so both asked the embedding server.
    assert_eq!(embedding_requests(&server).await, 2);

    drop(memory);
    drop(session);
    remove_archive(&path);
}

#[tokio::test]
async fn a_run_without_a_search_sends_no_memory_and_no_warning_but_is_still_stored() {
    let model = MockCompletionModel::from_stream_turns([answer("It is Miso.")]);
    let model_handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let (mut session, path, memory, server) = session_with_cat_memory().await;

    let turn = session
        .respond_with_memory(
            &assistant,
            &memory,
            RecallMode::Skip,
            "What is my cat called?",
        )
        .await;

    assert!(turn.run.is_ok());
    // Matching memory exists, but it was not asked for and the look back cannot
    // reach the embedder: not in the request, and no warning.
    let requests = model_handle.requests();
    assert_eq!(
        requests[0].chat_history,
        vec![user_message("What is my cat called?")]
    );
    assert_eq!(embedding_requests(&server).await, 1);
    assert_eq!(turn.context_warning, None);
    // The turn is archived, indexed (it has a source) and recorded in the history.
    assert!(turn.archive_error.is_none());
    assert_eq!(turn.memory_state, Some(MemorySaveState::Saved));
    assert!(turn.current_source_id.is_some());
    assert!(!session.history.stored_messages().is_empty());

    drop(memory);
    drop(session);
    let connection = Connection::open(&path).expect("archive database opens");
    let turns: i64 = connection
        .query_row("SELECT COUNT(*) FROM turns", [], |row| row.get(0))
        .expect("turn count is readable");
    assert_eq!(turns, 2);
    drop(connection);
    remove_archive(&path);
}

#[tokio::test]
async fn only_a_search_that_cannot_run_warns_that_memory_is_unavailable() {
    let model = MockCompletionModel::from_stream_turns([answer("one"), answer("two")]);
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());

    let skipped = session
        .respond_in_mode(&assistant, None, RecallMode::Skip, "Hello")
        .await;
    let searched = session
        .respond_in_mode(
            &assistant,
            None,
            RecallMode::Search(Speaker::Darren),
            "Do you remember me?",
        )
        .await;

    assert_eq!(skipped.context_warning, None);
    assert!(
        searched
            .context_warning
            .is_some_and(|warning| warning.contains("memory storage is unavailable"))
    );

    drop(session);
    remove_archive(&path);
}

#[tokio::test]
async fn requests_between_trims_share_their_history_and_a_trim_hands_back_the_warm_up() {
    // `MAX_EXCHANGES` and `TRIMMED_EXCHANGES` in `history.rs`.
    const UPPER: usize = 20;
    const LOWER: usize = 10;
    let trimming_turn = UPPER + 1;
    // One scripted answer per turn, one for the warm-up, and one turn after it.
    let model = MockCompletionModel::from_stream_turns(
        (1..=trimming_turn + 2).map(|number| answer(&format!("answer {number}"))),
    );
    let model_handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let mut session = ConversationSession::new(archive_path());

    for number in 1..=trimming_turn {
        let turn = session
            .respond(&assistant, &format!("question {number}"))
            .await;
        assert!(turn.run.is_ok());
        assert_eq!(
            turn.cache_warmup.is_some(),
            number == trimming_turn,
            "turn {number}"
        );
        if let Some(warmup) = turn.cache_warmup {
            assistant
                .warm_cache(warmup)
                .await
                .expect("the scripted warm-up succeeds");
        }
    }
    let after_trim = session.respond(&assistant, "question after").await;
    assert!(after_trim.run.is_ok());
    assert!(after_trim.cache_warmup.is_none());

    let requests = model_handle.requests();
    assert_eq!(requests.len(), trimming_turn + 2);
    // Up to the trim, each request is the one before it plus that turn's answer and
    // the new prompt: the model server's cached prompt stays valid.
    for pair in requests[..trimming_turn].windows(2) {
        let earlier = &pair[0].chat_history;
        assert_eq!(pair[1].chat_history.len(), earlier.len() + 2);
        assert_eq!(pair[1].chat_history[..earlier.len()], earlier[..]);
    }
    // The warm-up is the start of the first request after the trim, short of the
    // last answer: the kept exchanges, ending on the last one's prompt.
    let warm = &requests[trimming_turn].chat_history;
    let next = &requests[trimming_turn + 1].chat_history;
    assert_eq!(warm.len(), 2 * LOWER - 1);
    assert_eq!(warm.first(), Some(&user_message("question 12")));
    assert_eq!(warm.last(), Some(&user_message("question 21")));
    assert_eq!(next.len(), 2 * LOWER + 1);
    assert_eq!(next[..warm.len()], warm[..]);
    assert_eq!(next.last(), Some(&user_message("question after")));
}

fn mock_assistant(turns: usize) -> (Assistant, MockCompletionModel) {
    let model = MockCompletionModel::from_stream_turns(
        (1..=turns).map(|number| answer(&format!("answer {number}"))),
    );
    let handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    (assistant, handle)
}

/// How many messages of a request are the facts message.
fn facts_messages_in(history: &[Message]) -> usize {
    history
        .iter()
        .filter(|message| format!("{message:?}").contains("Saved facts about the user"))
        .count()
}

#[tokio::test]
async fn every_request_reads_the_facts_list_so_changes_show_in_the_next_one() {
    let (assistant, model) = mock_assistant(4);
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());
    let facts = session.facts_repository().expect("archive is open");

    let empty = session.respond(&assistant, "question 1").await;
    let sister = facts
        .insert("My sister is called Mia.", FactOrigin::Stated)
        .await
        .expect("fact is added");
    facts
        .insert("I wake at six.", FactOrigin::Noted)
        .await
        .expect("fact is added");
    let listed = facts.list().await.expect("facts list");
    let both = session.respond(&assistant, "question 2").await;
    facts.remove(sister.id).await.expect("fact is removed");
    let one = session.respond(&assistant, "question 3").await;
    let remaining = facts.list().await.expect("facts list");
    facts
        .remove(remaining[0].id)
        .await
        .expect("fact is removed");
    let none = session.respond(&assistant, "question 4").await;

    for turn in [&empty, &both, &one, &none] {
        assert!(turn.run.is_ok());
        assert_eq!(turn.context_warning, None);
    }
    let requests = model.requests();
    let first_message = |index: usize| requests[index].chat_history.first().cloned();
    // No facts: no message, and the conversation starts with the first prompt.
    assert_eq!(first_message(0), Some(user_message("question 1")));
    // Facts added after the first turn come after it in the second request, in id
    // order, so that nothing before them changes.
    let second = requests[1].chat_history.to_vec();
    assert_eq!(listed.len(), 2);
    assert_eq!(second.first(), Some(&user_message("question 1")));
    assert_eq!(second.get(2).cloned(), new_facts_message(&listed));
    assert_eq!(second.last(), Some(&user_message("question 2")));
    assert_eq!(second.len(), 4);
    // A removed fact is absent from the very next request, which tells the others
    // at the start.
    let third = requests[2].chat_history.to_vec();
    assert_eq!(third.first().cloned(), facts_message(&remaining));
    assert!(!format!("{third:?}").contains("Mia"));
    assert_eq!(format!("{third:?}").matches("I wake at six.").count(), 1);
    // Once the list is empty again no message is sent, and none was ever stored
    // in the conversation: the history in the last request holds only exchanges.
    let fourth = requests[3].chat_history.to_vec();
    assert_eq!(fourth.first(), Some(&user_message("question 1")));
    assert_eq!(fourth.len(), 7);

    drop(session);
    remove_archive(&path);
}

#[tokio::test]
async fn a_failed_facts_read_warns_and_the_turn_goes_out_without_facts() {
    let (assistant, model) = mock_assistant(1);
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());
    // Break the table from outside, as a damaged database would.
    Connection::open(&path)
        .expect("archive database opens")
        .execute_batch("DROP TABLE facts;")
        .expect("facts table is dropped");

    let turn = session.respond(&assistant, "question 1").await;

    assert!(turn.run.is_ok(), "a facts failure never fails the turn");
    assert!(
        turn.context_warning
            .is_some_and(|warning| warning.contains("facts list is unavailable"))
    );
    assert_eq!(
        model.requests()[0].chat_history.to_vec(),
        [user_message("question 1")]
    );

    drop(session);
    remove_archive(&path);
}

#[tokio::test]
async fn a_trim_warm_up_carries_the_facts_the_next_request_starts_with() {
    const UPPER: usize = 20;
    let trimming_turn = UPPER + 1;
    let (assistant, model) = mock_assistant(trimming_turn + 2);
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());
    session
        .facts_repository()
        .expect("archive is open")
        .insert("My sister is called Mia.", FactOrigin::Stated)
        .await
        .expect("fact is added");

    for number in 1..=trimming_turn {
        let turn = session
            .respond(&assistant, &format!("question {number}"))
            .await;
        assert!(turn.run.is_ok());
        if let Some(warmup) = turn.cache_warmup {
            assistant
                .warm_cache(warmup)
                .await
                .expect("the scripted warm-up succeeds");
        }
    }
    let after_trim = session.respond(&assistant, "question after").await;
    assert!(after_trim.run.is_ok());

    let requests = model.requests();
    let warm = requests[trimming_turn].chat_history.to_vec();
    let next = requests[trimming_turn + 1].chat_history.to_vec();
    assert_eq!(facts_messages_in(&warm), 1);
    assert!(format!("{:?}", warm[0]).contains("My sister is called Mia."));
    assert_eq!(
        next[..warm.len()],
        warm[..],
        "the warm-up is byte-identical to the start of the next request, facts included"
    );
    // Before the trim, every request began with the same facts message.
    for request in &requests[..trimming_turn] {
        assert_eq!(request.chat_history[0], warm[0]);
    }

    drop(session);
    remove_archive(&path);
}

/// The note is for the model: the archive, which memories and facts are read from,
/// keeps only what Darren said.
#[tokio::test]
async fn a_remark_is_archived_without_the_note_the_model_was_sent() {
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());
    let model = MockCompletionModel::from_stream_turns([answer("Sleep well.")]);
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let (deltas, mut receiver) = mpsc::channel(16);
    let drain = async { while receiver.recv().await.is_some() {} };
    let panels = crate::features::panel::channel().0;

    let (turn, ()) = tokio::join!(
        session.respond_stream(
            &assistant,
            None,
            RecallMode::Skip,
            ToolUse::Remark,
            &panels,
            "Time to sleep",
            deltas
        ),
        drain
    );

    assert!(turn.run.is_ok());
    assert!(turn.archive_error.is_none());
    // The conversation keeps the text the model saw, so the server's cache holds.
    let sent = session.history.stored_messages();
    assert_ne!(sent.first(), Some(&user_message("Time to sleep")));
    drop(session);
    let connection = Connection::open(&path).expect("archive database opens");
    let prompt: String = connection
        .query_row("SELECT user_text FROM turns", [], |row| row.get(0))
        .expect("the turn is readable");
    assert_eq!(prompt, "Time to sleep");
    drop(connection);
    remove_archive(&path);
}

const REMINDER: &str = "My timer has just ended. Tell me now that it is up, in a sentence or two.";

fn assistant_answering(answers: usize) -> (Assistant, MockCompletionModel) {
    let model = MockCompletionModel::from_stream_turns(
        (0..answers).map(|index| answer(&format!("answer {index}"))),
    );
    let handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    (assistant, handle)
}

#[tokio::test]
async fn a_reminder_is_archived_and_joins_the_history_but_is_no_memory() {
    let (assistant, model) = assistant_answering(2);
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());

    let reminder = session.remind(&assistant, REMINDER).await;
    assert!(reminder.run.is_ok());
    assert_eq!(reminder.memory_state, Some(MemorySaveState::NotEligible));
    assert_eq!(reminder.current_source_id, None);
    let facts = session.facts_repository().expect("archive is open");
    assert_eq!(
        facts
            .next_unexamined_turn(&[])
            .await
            .expect("turns are readable"),
        None
    );
    session.respond(&assistant, "what was that?").await;
    let next_request = serde_json::to_string(
        &model
            .requests()
            .last()
            .expect("a second request")
            .chat_history,
    )
    .expect("history serializes");
    assert!(next_request.contains(REMINDER));

    drop(facts);
    drop(session);
    let connection = Connection::open(&path).expect("archive database opens");
    let count = |sql: &str| -> i64 {
        connection
            .query_row(sql, [], |row| row.get(0))
            .expect("count query runs")
    };
    assert_eq!(count("SELECT COUNT(*) FROM turns"), 2);
    assert_eq!(
        count("SELECT COUNT(*) FROM sources WHERE turn_id = 1"),
        0,
        "the reminder has no source"
    );
    assert_eq!(count("SELECT COUNT(DISTINCT source_id) FROM memories"), 1);

    drop(connection);
    remove_archive(&path);
}

fn sent_to_the_cloud() -> CodeRunReport {
    CodeRunReport {
        model: "deepseek".to_owned(),
        requests: 1,
        tokens: None,
        files: Vec::new(),
        elapsed: std::time::Duration::from_secs(1),
    }
}

/// Code-questions S7: kept in the archive and in the conversation, no memory.
#[tokio::test]
async fn a_cloud_models_answer_is_archived_and_joins_the_history_but_is_no_memory() {
    let (assistant, model) = assistant_answering(1);
    let (mut session, path) = open_session().await;

    let turn = session
        .record_cloud_turn(
            "How does your code handle timers?",
            ArchiveOutcome::Completed("In src/features/timers.".to_owned()),
            sent_to_the_cloud(),
        )
        .await;

    assert!(turn.archive_error.is_none() && turn.context_warning.is_none());
    assert!(turn.cache_warmup.is_none());
    assert!(
        session.quiet_for().is_some(),
        "the 30-minute rule counts it"
    );
    session.respond(&assistant, "what was that?").await;
    let history = model.requests()[0].chat_history.clone();
    assert_eq!(history.len(), 3, "{history:?}");
    assert_eq!(
        history[0],
        user_message("How does your code handle timers?")
    );
    assert_eq!(history[1], Message::assistant("In src/features/timers."));

    drop(session);
    assert_eq!(
        saved_rows(&path, "SELECT user_text, outcome FROM turns ORDER BY id")[0],
        ["How does your code handle timers?", "completed"]
    );
    // The follow-up may repeat the cloud's answer, so only Darren's words are saved.
    assert_eq!(
        saved_rows(
            &path,
            "SELECT t.user_text, m.conversation_text FROM memories m
             JOIN sources s ON s.id = m.source_id JOIN turns t ON t.id = s.turn_id
             ORDER BY m.id",
        ),
        [["what was that?", "user"]]
    );
    assert_eq!(
        saved_rows(&path, "SELECT COUNT(*) FROM sources WHERE turn_id = 1"),
        [["0"]]
    );
    assert_eq!(
        saved_rows(&path, "SELECT COUNT(*) FROM turn_reports WHERE turn_id = 1"),
        [["0"]]
    );
    remove_archive(&path);
}

#[tokio::test]
async fn a_cloud_question_without_an_answer_is_archived_only() {
    let (assistant, model) = assistant_answering(1);
    let (mut session, path) = open_session().await;

    session
        .record_cloud_turn(
            "question one",
            ArchiveOutcome::PromptFailed,
            sent_to_the_cloud(),
        )
        .await;
    session
        .record_cloud_turn(
            "question two",
            ArchiveOutcome::TimedOut,
            sent_to_the_cloud(),
        )
        .await;

    assert!(session.quiet_for().is_none());
    session.respond(&assistant, "hello").await;
    assert_eq!(model.requests()[0].chat_history, [user_message("hello")]);
    drop(session);
    assert_eq!(
        saved_rows(&path, "SELECT user_text, outcome FROM turns ORDER BY id")[..2],
        [
            ["question one", "prompt_failed"],
            ["question two", "timed_out"]
        ]
    );
    remove_archive(&path);
}

#[tokio::test]
async fn a_cloud_turn_that_trims_the_history_hands_back_the_warm_up() {
    // `MAX_EXCHANGES` in `history.rs`.
    let (mut session, path) = open_session().await;

    for number in 1..=21 {
        let turn = session
            .record_cloud_turn(
                &format!("question {number}"),
                ArchiveOutcome::Completed("answer".to_owned()),
                sent_to_the_cloud(),
            )
            .await;

        assert_eq!(turn.cache_warmup.is_some(), number == 21, "turn {number}");
    }
    remove_archive(&path);
}

/// Calendar P4: the answer is kept in the archive and in this conversation, but
/// an old appointment must never be recalled as current.
#[tokio::test]
async fn an_answer_from_the_calendar_is_archived_but_makes_no_memory_and_no_fact() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"access_token": "token", "expires_in": 3600})),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"items": []})))
        .mount(&server)
        .await;

    // A call that succeeds and one that fails are treated alike.
    for access in [
        CalendarAccess::Ready(std::sync::Arc::new(GoogleCalendar::against(&server))),
        CalendarAccess::Unusable(CalendarFailure::SignIn),
    ] {
        let model = MockCompletionModel::from_stream_turns([
            vec![
                MockStreamEvent::tool_call("call-1", "calendar", json!({"when": "today"})),
                MockStreamEvent::final_response(Usage::new()),
            ],
            answer("You are free today."),
        ]);
        let builder = crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        );
        let builder = crate::tools::register_calendar(
            builder,
            access,
            crate::features::panel::channel().0,
            tokio::sync::watch::channel(None).1,
        );
        let assistant = Assistant::new(builder.build()).with_calendar();
        let path = archive_path();
        let mut session = ConversationSession::new(path.clone());
        assert!(session.reset().await.is_ok());

        let turn = session.respond(&assistant, "What's on today?").await;

        assert!(turn.run.is_ok());
        assert_eq!(turn.memory_state, Some(MemorySaveState::NotEligible));
        assert_eq!(turn.current_source_id, None);
        let facts = session.facts_repository().expect("archive is open");
        assert_eq!(
            facts
                .next_unexamined_turn(&[])
                .await
                .expect("turns are readable"),
            None
        );

        drop(facts);
        drop(session);
        let connection = Connection::open(&path).expect("archive database opens");
        let count = |sql: &str| -> i64 {
            connection
                .query_row(sql, [], |row| row.get(0))
                .expect("count query runs")
        };
        assert_eq!(count("SELECT COUNT(*) FROM turns"), 1);
        assert_eq!(count("SELECT COUNT(*) FROM sources"), 0);
        assert_eq!(count("SELECT COUNT(*) FROM memories"), 0);
        drop(connection);
        remove_archive(&path);
    }
}

/// Calendar 05: "Say that again?" is answered from the conversation, so its
/// answer can repeat an appointment. Only Darren's words are saved.
#[tokio::test]
async fn a_follow_up_to_a_calendar_answer_saves_only_darrens_words() {
    let model = MockCompletionModel::from_stream_turns([
        vec![
            MockStreamEvent::tool_call("call-1", "calendar", json!({"when": "today"})),
            MockStreamEvent::final_response(Usage::new()),
        ],
        answer("Your dentist is at 2 pm."),
        answer("Your dentist is at 2 pm."),
        answer("Perth is lovely."),
    ]);
    let builder = crate::tools::register(
        AgentBuilder::new(model),
        crate::features::panel::channel().0,
        crate::features::timers::channel().0,
        Default::default(),
    );
    let builder = crate::tools::register_calendar(
        builder,
        CalendarAccess::Unusable(CalendarFailure::SignIn),
        crate::features::panel::channel().0,
        tokio::sync::watch::channel(None).1,
    );
    let assistant = Assistant::new(builder.build()).with_calendar();
    let (mut session, path) = open_session().await;

    session.respond(&assistant, "What's on today?").await;
    let follow_up = session.respond(&assistant, "Say that again?").await;
    assert_eq!(follow_up.memory_state, Some(MemorySaveState::Saved));
    assert!(follow_up.current_source_id.is_some());
    session.reset().await.expect("the archive opens");
    session
        .respond(&assistant, "My sister is moving to Perth.")
        .await;

    drop(session);
    assert_eq!(
        saved_rows(
            &path,
            "SELECT t.user_text, m.conversation_text FROM memories m
             JOIN sources s ON s.id = m.source_id JOIN turns t ON t.id = s.turn_id
             ORDER BY m.id",
        ),
        [
            ["Say that again?", "user"],
            ["My sister is moving to Perth.", "user"],
            ["My sister is moving to Perth.", "exchange"],
        ]
    );
    remove_archive(&path);
}

/// Web-search 01: a price or an opening hour is out of date soon, and a stranger
/// wrote it. Neither the answer nor one that may repeat it is saved.
#[tokio::test]
async fn an_answer_from_the_web_and_its_follow_up_save_only_darrens_words() {
    let model = MockCompletionModel::from_stream_turns([
        vec![
            MockStreamEvent::tool_call("call-1", "web_search", json!({})),
            MockStreamEvent::final_response(Usage::new()),
        ],
        answer("The palace costs 3,000 won."),
        answer("3,000 won, sir."),
    ]);
    let builder = crate::tools::register(
        AgentBuilder::new(model),
        crate::features::panel::channel().0,
        crate::features::timers::channel().0,
        Default::default(),
    );
    let search = crate::clients::web_search::WebSearch::new(&crate::config::SearchConfig {
        url: "http://127.0.0.1:9".to_owned(),
    })
    .expect("a local address");
    let builder = crate::tools::register_web_search(
        builder,
        search,
        crate::features::panel::channel().0,
        crate::features::internet::InternetHandle::without_a_monitor(
            crate::clients::internet::Reach::Answered,
        )
        .await,
    );
    let assistant = Assistant::new(builder.build()).with_web_search();
    let (mut session, path) = open_session().await;

    // No sentence is given to this run, so nothing is searched for.
    session
        .respond(&assistant, "What does the palace cost?")
        .await;
    session.respond(&assistant, "How much was that?").await;

    drop(session);
    assert_eq!(
        saved_rows(
            &path,
            "SELECT t.user_text, m.conversation_text FROM memories m
             JOIN sources s ON s.id = m.source_id JOIN turns t ON t.id = s.turn_id
             ORDER BY m.id",
        ),
        [
            ["What does the palace cost?", "user"],
            ["How much was that?", "user"],
        ]
    );
    remove_archive(&path);
}

/// A reminder has no source to carry its links, so its place in the history has
/// to remember what its answer was built on.
#[tokio::test]
async fn what_informed_a_reminder_is_still_linked_after_its_exchange_is_trimmed() {
    let (assistant, _model) = assistant_answering(14);
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());

    let first = session.respond(&assistant, "my cat is Miso").await;
    let first_source = first.current_source_id.expect("first turn has a source");
    for turn in 0..6 {
        session.respond(&assistant, &format!("filler {turn}")).await;
    }
    session.remind(&assistant, REMINDER).await;
    // The thirteenth exchange trims the history to its newest six: the first is
    // dropped and the reminder stays.
    for turn in 0..5 {
        session.respond(&assistant, &format!("later {turn}")).await;
    }
    let last = session.respond(&assistant, "and then?").await;
    let last_source = last.current_source_id.expect("last turn has a source");

    drop(session);
    let connection = Connection::open(&path).expect("archive database opens");
    let linked: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM source_links
             WHERE source_id = ?1 AND depends_on_source_id = ?2)",
            rusqlite::params![last_source.0, first_source.0],
            |row| row.get(0),
        )
        .expect("lineage is queryable");
    assert!(linked);

    drop(connection);
    remove_archive(&path);
}

/// Darren's words are saved even when the exchange is not, so "forget that" has
/// to reach them.
#[tokio::test]
async fn a_suppressed_turn_clears_the_history_and_still_names_its_source() {
    let (assistant, _model) = assistant_answering(2);
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());

    let first = session.respond(&assistant, "my cat is Miso").await;
    let first_source = first.current_source_id.expect("first turn has a source");
    // Forgotten behind the session's back, so its history still depends on it.
    session
        .memory_repository()
        .expect("archive is open")
        .forget_source(first_source)
        .await
        .expect("forget runs");
    let second = session.respond(&assistant, "what is my cat called?").await;

    assert_eq!(second.memory_state, Some(MemorySaveState::Suppressed));
    assert!(second.context_warning.is_some());
    assert!(session.history.source_ids().is_empty());
    let source = second.current_source_id.expect("Darren's words are saved");
    let memories = session
        .memory_repository()
        .expect("archive is open")
        .list_memories(None, 10)
        .await
        .expect("memories list");
    assert_eq!(
        memories
            .into_iter()
            .map(|memory| (memory.source_id, memory.text))
            .collect::<Vec<_>>(),
        [(source, "what is my cat called?".to_owned())]
    );

    drop(session);
    remove_archive(&path);
}

// ---- turn reports (turn-reports 02) ----------------------------------------------------

/// Every row `sql` returns, column by column, with NULL spelled out.
fn saved_rows(path: &std::path::Path, sql: &str) -> Vec<Vec<String>> {
    let connection = Connection::open(path).expect("archive database opens");
    let mut statement = connection.prepare(sql).expect("the query prepares");
    let columns = statement.column_count();
    statement
        .query_map([], |row| {
            (0..columns)
                .map(|column| {
                    Ok(match row.get::<_, Value>(column)? {
                        Value::Null => "NULL".to_owned(),
                        Value::Integer(number) => number.to_string(),
                        Value::Real(number) => number.to_string(),
                        Value::Text(text) => text,
                        Value::Blob(bytes) => format!("{bytes:?}"),
                    })
                })
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .expect("the query runs")
        .collect::<rusqlite::Result<_>>()
        .expect("the rows are readable")
}

/// The reports in turn order. Times are only whether they were saved: a mocked run
/// can take under a millisecond.
const REPORT_ROWS: &str = "SELECT t.outcome, r.kind, r.total_ms IS NOT NULL, r.searched_memory,
        r.tool_name, r.tool_outcome, r.tool_ms IS NOT NULL, r.first_audio_ms
     FROM turns t JOIN turn_reports r ON r.turn_id = t.id ORDER BY t.id";

const STAGE_ROWS: &str = "SELECT turn_id, stage, elapsed_ms IS NOT NULL,
        first_text_ms IS NOT NULL, input_tokens, cached_input_tokens, output_tokens
     FROM turn_report_stages ORDER BY turn_id, stage";

fn scripted_assistant<M>(model: M) -> Assistant
where
    M: CompletionModel + 'static,
{
    Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    )
}

async fn open_session() -> (ConversationSession, PathBuf) {
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    session.reset().await.expect("the archive opens");
    (session, path)
}

/// The id of each archived turn, in order.
fn turn_ids(path: &std::path::Path) -> Vec<Option<TurnId>> {
    saved_rows(path, "SELECT id FROM turns ORDER BY id")
        .iter()
        .map(|row| Some(TurnId(row[0].parse().expect("an id is a number"))))
        .collect()
}

#[tokio::test]
async fn an_answered_prompt_leaves_a_prompt_report_with_its_model_call() {
    let usage = Usage {
        input_tokens: 10,
        output_tokens: 5,
        total_tokens: 15,
        cached_input_tokens: 3,
        ..Usage::new()
    };
    let assistant = scripted_assistant(MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("the answer"),
        MockStreamEvent::final_response(usage),
    ]]));
    let (mut session, path) = open_session().await;

    let turn = session.respond(&assistant, "a question").await;
    drop(session);

    assert_eq!(turn_ids(&path), [turn.turn_id]);
    assert_eq!(
        saved_rows(&path, REPORT_ROWS),
        [["completed", "prompt", "1", "0", "NULL", "NULL", "0", "NULL"]]
    );
    let id = turn.turn_id.expect("the turn was archived").0.to_string();
    assert_eq!(
        saved_rows(&path, STAGE_ROWS),
        [[id.as_str(), "1", "1", "1", "10", "3", "5"]]
    );
    remove_archive(&path);
}

#[tokio::test]
async fn a_failed_run_leaves_a_prompt_report_with_unobserved_values_as_null() {
    let assistant = scripted_assistant(MockCompletionModel::from_stream_turns([failure(
        "provider failed",
    )]));
    let (mut session, path) = open_session().await;

    let turn = session.respond(&assistant, "a question").await;
    drop(session);

    assert!(turn.run.is_err());
    assert_eq!(turn_ids(&path), [turn.turn_id]);
    assert_eq!(
        saved_rows(&path, REPORT_ROWS),
        [[
            "prompt_failed",
            "prompt",
            "1",
            "0",
            "NULL",
            "NULL",
            "0",
            "NULL"
        ]]
    );
    let id = turn.turn_id.expect("the turn was archived").0.to_string();
    assert_eq!(
        saved_rows(&path, STAGE_ROWS),
        [[id.as_str(), "1", "0", "0", "NULL", "NULL", "NULL"]]
    );
    remove_archive(&path);
}

/// A provider that accepts the request and never streams.
#[derive(Clone)]
struct PendingModel;

impl CompletionModel for PendingModel {
    async fn completion(
        &self,
        _request: CompletionRequest,
    ) -> Result<CompletionResponse, CompletionError> {
        unreachable!("Assistant uses the streaming path")
    }

    async fn stream(
        &self,
        _request: CompletionRequest,
    ) -> Result<StreamingCompletionResponse, CompletionError> {
        std::future::pending().await
    }
}

#[tokio::test(start_paused = true)]
async fn a_timed_out_run_leaves_a_prompt_report() {
    let assistant = scripted_assistant(PendingModel);
    let (mut session, path) = open_session().await;

    let turn = session.respond(&assistant, "a question").await;
    drop(session);

    assert_eq!(turn_ids(&path), [turn.turn_id]);
    assert_eq!(
        saved_rows(&path, REPORT_ROWS),
        [["timed_out", "prompt", "1", "0", "NULL", "NULL", "0", "NULL"]]
    );
    remove_archive(&path);
}

#[tokio::test]
async fn a_reminder_leaves_a_reminder_report() {
    let assistant = scripted_assistant(MockCompletionModel::from_stream_turns([answer(
        "Time to sleep.",
    )]));
    let (mut session, path) = open_session().await;

    let turn = session.remind(&assistant, "a timer ended").await;
    drop(session);

    assert_eq!(turn_ids(&path), [turn.turn_id]);
    assert_eq!(
        saved_rows(&path, REPORT_ROWS),
        [[
            "completed",
            "reminder",
            "1",
            "0",
            "NULL",
            "NULL",
            "0",
            "NULL"
        ]]
    );
    remove_archive(&path);
}

#[tokio::test]
async fn a_report_says_memory_was_searched_only_when_a_search_ran() {
    let assistant = scripted_assistant(MockCompletionModel::from_stream_turns([
        answer("skipped"),
        answer("searched"),
        answer("no memory to search"),
    ]));
    let (mut session, path, memory, _server) = session_with_cat_memory().await;

    session
        .respond_with_memory(&assistant, &memory, RecallMode::Skip, "hello")
        .await;
    session
        .respond_with_memory(
            &assistant,
            &memory,
            RecallMode::Search(Speaker::Darren),
            "my cat",
        )
        .await;
    session
        .respond_in_mode(
            &assistant,
            None,
            RecallMode::Search(Speaker::Darren),
            "my cat",
        )
        .await;
    drop(session);
    drop(memory);

    assert_eq!(
        saved_rows(
            &path,
            "SELECT searched_memory FROM turn_reports ORDER BY turn_id"
        ),
        [["0"], ["1"], ["0"]]
    );
    remove_archive(&path);
}

#[tokio::test]
async fn a_saved_report_holds_no_tool_arguments_result_or_reasoning() {
    const REASONING: &str = "REASONING_SENTINEL";
    const ARGUMENT: &str = "ARGUMENT_SENTINEL";
    let call = |name, arguments| {
        vec![
            MockStreamEvent::reasoning_delta(REASONING),
            MockStreamEvent::tool_call("call-1", name, arguments),
            MockStreamEvent::final_response(Usage::new()),
        ]
    };
    let model = MockCompletionModel::from_stream_turns([
        call("system_status", json!({})),
        answer("All good."),
        // No screen is running here, so showing the panel fails.
        call(
            "build_panel",
            json!({ "title": ARGUMENT, "items": [ARGUMENT] }),
        ),
        answer("That did not work."),
    ]);
    let model_handle = model.clone();
    let assistant = scripted_assistant(model);
    let (mut session, path) = open_session().await;

    for prompt in ["how is the Pi", "and now"] {
        let turn = session.respond(&assistant, prompt).await;
        assert!(turn.run.is_ok(), "{prompt}");
        session.clear_history();
    }
    drop(session);

    // What the model was given back by each tool call.
    let results: Vec<String> = model_handle
        .requests()
        .iter()
        .flat_map(|request| request.chat_history.iter())
        .filter_map(|message| match message {
            Message::User { content } => Some(content),
            _ => None,
        })
        .flatten()
        .filter_map(|content| match content {
            UserContent::ToolResult(result) => Some(result),
            _ => None,
        })
        .flat_map(|result| result.content.iter())
        .map(|content| match content {
            ToolResultContent::Text(text) => text.text.clone(),
            ToolResultContent::Json { value } => value.to_string(),
            other => panic!("unexpected tool result: {other:?}"),
        })
        .collect();
    assert_eq!(results.len(), 2, "{results:?}");

    let saved = format!(
        "{:?}{:?}",
        saved_rows(&path, "SELECT * FROM turn_reports ORDER BY turn_id"),
        saved_rows(
            &path,
            "SELECT * FROM turn_report_stages ORDER BY turn_id, stage"
        ),
    );
    for secret in [REASONING, ARGUMENT]
        .into_iter()
        .chain(results.iter().map(String::as_str))
    {
        assert!(!saved.contains(secret), "{secret:?} in {saved}");
    }
    assert_eq!(
        saved_rows(&path, REPORT_ROWS),
        [
            [
                "completed",
                "prompt",
                "1",
                "0",
                "system_status",
                "success",
                "1",
                "NULL"
            ],
            [
                "completed",
                "prompt",
                "1",
                "0",
                "build_panel",
                "error",
                "1",
                "NULL"
            ],
        ]
    );
    assert_eq!(
        saved_rows(&path, STAGE_ROWS).len(),
        4,
        "two model calls each"
    );
    remove_archive(&path);
}

#[tokio::test]
async fn a_turn_recorded_as_interrupted_has_no_report() {
    let (session, path) = open_session().await;

    session
        .record_interrupted("a question")
        .await
        .expect("the turn is saved");
    drop(session);

    assert_eq!(saved_rows(&path, "SELECT COUNT(*) FROM turns"), [["1"]]);
    assert_eq!(
        saved_rows(&path, "SELECT COUNT(*) FROM turn_reports"),
        [["0"]]
    );
    remove_archive(&path);
}

#[tokio::test]
async fn the_model_is_told_what_is_on_screen_and_the_conversation_is_not() {
    let (panels, inbox) = crate::features::panel::channel();
    let (to_orb, _shown_to_orb) = mpsc::channel(16);
    let (_events, from_orb) = mpsc::channel(16);
    let orb = crate::interfaces::orb::OrbHandle {
        to_orb,
        from_orb,
        screens: tokio::sync::watch::channel(1).1,
    };
    let service = tokio::spawn(async move {
        match inbox
            .run(Some(orb), crate::features::panel::PANEL_TIMEOUT)
            .await {}
    });
    let model = MockCompletionModel::from_stream_turns([
        vec![
            MockStreamEvent::tool_call("call_close", "close_panel", json!({})),
            MockStreamEvent::final_response(Usage::new()),
        ],
        answer("Closed."),
        answer("Nothing is."),
    ]);
    let model_handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            panels.clone(),
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());
    let showing = panels.show(orb_protocol::PanelName::Stats).await;
    assert!(showing.is_ok());

    for prompt in ["Close that.", "What is on the screen?"] {
        let (deltas, mut receiver) = mpsc::channel(16);
        let drain = async { while receiver.recv().await.is_some() {} };
        let (turn, ()) = tokio::join!(
            session.respond_stream(
                &assistant,
                None,
                RecallMode::Skip,
                ToolUse::Offered,
                &panels,
                prompt,
                deltas
            ),
            drain
        );
        assert!(turn.run.is_ok(), "{prompt}");
    }

    let requests = model_handle.requests();
    let last_of = |index: usize| requests[index].chat_history.iter().last().cloned();
    assert_eq!(
        last_of(0),
        Some(Message::user(
            "Close that.\n\n(On your screen now: the stats.)"
        ))
    );
    // The panel closed during the first run, and the next one says nothing of it.
    assert_eq!(panels.shown(), None);
    let next: Vec<Message> = requests[2].chat_history.to_vec();
    assert_eq!(next[0], Message::user("Close that."));
    assert_eq!(last_of(2), Some(Message::user("What is on the screen?")));
    service.abort();
    drop(session);
    remove_archive(&path);
}

/// Observability 02: the page holds what was asked and answered, not what a tool
/// was given or gave back, and no model request changes because of it.
#[tokio::test]
async fn the_activity_page_tells_no_tool_argument_and_the_model_is_not_told_of_it() {
    const ARGUMENT: &str = "ARGUMENT_SENTINEL";
    let (panels, inbox) = crate::features::panel::channel();
    let (to_orb, mut screen) = mpsc::channel(16);
    let (_events, from_orb) = mpsc::channel(16);
    let orb = crate::interfaces::orb::OrbHandle {
        to_orb,
        from_orb,
        screens: tokio::sync::watch::channel(1).1,
    };
    let service = tokio::spawn(async move {
        match inbox
            .run(Some(orb), crate::features::panel::PANEL_TIMEOUT)
            .await {}
    });
    let model = MockCompletionModel::from_stream_turns([
        vec![
            MockStreamEvent::tool_call(
                "call-1",
                "build_panel",
                json!({ "title": ARGUMENT, "items": [ARGUMENT] }),
            ),
            MockStreamEvent::final_response(Usage::new()),
        ],
        answer("It is up."),
        answer("Hello."),
    ]);
    let requests = model.clone();
    let assistant = scripted_assistant(model);
    let (mut session, path) = open_session().await;

    session.respond(&assistant, "make me a list").await;
    let activity = session.activity_repository();
    let shown = crate::features::control::show_activity(&panels, activity.as_ref()).await;
    assert_eq!(shown.said().text(), "Showing the activity.");
    let message = screen.recv().await.expect("the screen is sent the page");
    let line = serde_json::to_string(&message).expect("the page encodes");
    assert!(
        line.contains("make me a list") && line.contains("It is up.") && line.contains("New panel"),
        "{line}"
    );
    assert!(!line.contains(ARGUMENT), "{line}");

    let (deltas, mut receiver) = mpsc::channel(16);
    let drain = async { while receiver.recv().await.is_some() {} };
    let (turn, ()) = tokio::join!(
        session.respond_stream(
            &assistant,
            None,
            RecallMode::Skip,
            ToolUse::Offered,
            &panels,
            "hello",
            deltas
        ),
        drain
    );

    assert!(turn.run.is_ok());
    let last = requests.requests()[2].chat_history.iter().last().cloned();
    assert_eq!(last, Some(user_message("hello")));
    service.abort();
    remove_archive(&path);
}

/// Memory-quality 11: what the screen deletes and puts back.
#[tokio::test]
async fn a_deleted_fact_is_out_of_the_next_request_and_a_restored_one_is_back() {
    let (assistant, model) = mock_assistant(3);
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());
    let facts = session.facts_repository().expect("archive is open");
    let mut ids = Vec::new();
    for text in ["I wake at six.", "The user is weak.", "I like oolong tea."] {
        let added = facts.insert(text, FactOrigin::Noted).await.expect("added");
        ids.push(added.id);
    }

    session.respond(&assistant, "question 1").await;
    let removed = facts
        .remove(ids[1])
        .await
        .expect("removed")
        .expect("it was there");
    session.respond(&assistant, "question 2").await;
    facts.restore(removed).await.expect("restored");
    session.respond(&assistant, "question 3").await;

    let requests = model.requests();
    let times_told = |index: usize| {
        format!("{:?}", requests[index].chat_history)
            .matches("The user is weak.")
            .count()
    };
    assert_eq!([times_told(0), times_told(1), times_told(2)], [1, 0, 1]);

    drop(session);
    remove_archive(&path);
}

/// A tap deletes while the model is still answering; the warm-up that a trim
/// sends ahead is the next request.
#[tokio::test]
async fn a_fact_deleted_while_a_turn_runs_is_not_sent_ahead_after_it() {
    // `MAX_EXCHANGES` in `history.rs`: one turn more trims.
    let trimming_turn = 21;
    let (assistant, model) = mock_assistant(trimming_turn + 1);
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    assert!(session.reset().await.is_ok());
    let facts = session.facts_repository().expect("archive is open");
    let weak = facts
        .insert("The user is weak.", FactOrigin::Noted)
        .await
        .expect("added");
    for number in 1..trimming_turn {
        session
            .respond(&assistant, &format!("question {number}"))
            .await;
    }

    let (deltas, mut receiver) = mpsc::channel(16);
    let delete = async {
        receiver.recv().await.expect("the answer begins");
        facts.remove(weak.id).await.expect("removed");
        while receiver.recv().await.is_some() {}
    };
    let panels = crate::features::panel::channel().0;
    let (turn, ()) = tokio::join!(
        session.respond_stream(
            &assistant,
            None,
            RecallMode::Skip,
            ToolUse::Offered,
            &panels,
            "question 21",
            deltas
        ),
        delete
    );
    assistant
        .warm_cache(turn.cache_warmup.expect("the turn trimmed"))
        .await
        .expect("the scripted warm-up succeeds");

    let requests = model.requests();
    let sent = |index: usize| format!("{:?}", requests[index].chat_history);
    assert!(
        sent(trimming_turn - 1).contains("weak"),
        "read at the start"
    );
    assert!(!sent(trimming_turn).contains("weak"), "the warm-up");

    drop(session);
    remove_archive(&path);
}

// ---- going back to a conversation (sessions 03) ----------------------------------------

const OVER_AFTER: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// A session with one earlier conversation of `said`, and a new one going on.
async fn with_an_earlier_conversation(
    assistant: &Assistant,
    said: &[&str],
) -> (ConversationSession, PathBuf, SessionId) {
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    session.reset().await.expect("the archive opens");
    for prompt in said {
        session.respond(assistant, prompt).await;
    }
    let earlier = session.archive.as_ref().expect("open").session_id();
    session.reset().await.expect("a new session");
    (session, path, earlier)
}

/// The words and the session of every archived turn.
fn turns_of(path: &std::path::Path) -> Vec<(String, i64)> {
    let connection = Connection::open(path).expect("the archive opens");
    let mut statement = connection
        .prepare("SELECT user_text, session_id FROM turns ORDER BY id")
        .expect("prepared");
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("queried")
        .collect::<rusqlite::Result<_>>()
        .expect("read")
}

fn last_request(model: &MockCompletionModel) -> Vec<Message> {
    let requests = model.requests();
    let request = requests.last().expect("a request");
    request.chat_history.to_vec()
}

#[tokio::test]
async fn going_back_brings_the_old_exchanges_and_the_next_turn_lands_there() {
    let (assistant, model) = mock_assistant(4);
    let (mut session, path, earlier) =
        with_an_earlier_conversation(&assistant, &["old question"]).await;

    let back = session
        .resume(WhichConversation::Last, OVER_AFTER)
        .await
        .expect("readable");
    let Resumed::Back {
        title,
        cache_warmup,
    } = back
    else {
        panic!("it went back");
    };
    assert_eq!(title, None);
    assistant
        .warm_cache(cache_warmup)
        .await
        .expect("the scripted warm-up succeeds");
    let warmed = last_request(&model);
    session.respond(&assistant, "new question").await;

    assert_eq!(warmed, [user_message("old question")]);
    assert_eq!(last_request(&model)[..warmed.len()], warmed[..]);
    let sent = format!("{:?}", last_request(&model));
    assert!(sent.contains("old question"), "{sent}");
    assert!(sent.contains("answer 1"), "{sent}");
    assert_eq!(last_request(&model).len(), 3);
    assert_eq!(
        turns_of(&path),
        [
            ("old question".to_owned(), earlier.0),
            ("new question".to_owned(), earlier.0),
        ]
    );
    remove_archive(&path);
}

#[tokio::test]
async fn going_back_to_the_one_going_on_changes_nothing() {
    let (assistant, _model) = mock_assistant(2);
    let (mut session, path, _earlier) =
        with_an_earlier_conversation(&assistant, &["old question"]).await;
    session.respond(&assistant, "present question").await;
    let present = session.archive.as_ref().expect("open").session_id();
    let before = session.history.stored_messages();

    let back = session
        .resume(WhichConversation::Chosen(present), OVER_AFTER)
        .await
        .expect("readable");

    assert!(matches!(back, Resumed::AlreadyThere));
    assert_eq!(session.history.stored_messages(), before);
    remove_archive(&path);
}

#[tokio::test]
async fn an_unknown_conversation_and_an_unreadable_one_change_nothing() {
    let (assistant, _model) = mock_assistant(3);
    let (mut session, path, _earlier) =
        with_an_earlier_conversation(&assistant, &["old question"]).await;
    session.respond(&assistant, "present question").await;
    let present = session.archive.as_ref().expect("open").session_id();
    let before = session.history.stored_messages();

    let unknown = WhichConversation::Chosen(SessionId(9_999));
    let back = session.resume(unknown, OVER_AFTER).await;
    assert!(matches!(back, Ok(Resumed::NotFound)));

    Connection::open(&path)
        .expect("the archive opens")
        .execute_batch("ALTER TABLE turn_reports RENAME TO gone")
        .expect("renamed");
    let back = session.resume(WhichConversation::Last, OVER_AFTER).await;
    assert!(back.is_err());

    assert_eq!(session.history.stored_messages(), before);
    assert_eq!(
        session.archive.as_ref().expect("open").session_id(),
        present
    );
    remove_archive(&path);
}

#[tokio::test]
async fn leaving_that_fails_changes_nothing_and_leaving_starts_a_new_conversation() {
    let (assistant, model) = mock_assistant(3);
    let (mut session, path, _earlier) =
        with_an_earlier_conversation(&assistant, &["old question"]).await;
    session.respond(&assistant, "present question").await;
    let going_on = session.archive.as_ref().expect("open").session_id();
    let present = session.conversations_repository().expect("open").present();
    let sql = |sql: &str| {
        Connection::open(&path)
            .and_then(|file| file.execute_batch(sql))
            .expect("the archive can be changed");
    };

    sql("CREATE TRIGGER full BEFORE INSERT ON sessions
         BEGIN SELECT RAISE(ABORT, 'full'); END;");
    assert!(session.leave().await.is_err());
    assert_eq!(*present.borrow(), Some(going_on));
    session.respond(&assistant, "next question").await;
    assert_eq!(turns_of(&path)[2], ("next question".to_owned(), going_on.0));
    assert!(format!("{:?}", last_request(&model)).contains("present question"));

    sql("DROP TRIGGER full");
    session.leave().await.expect("a new conversation starts");
    let new = session.archive.as_ref().expect("open").session_id();
    assert_ne!(new, going_on);
    assert_eq!(*present.borrow(), Some(new));
    assert!(session.history.stored_messages().is_empty());
    assert_eq!(session.quiet_for(), None);
    remove_archive(&path);
}

#[tokio::test]
async fn a_reset_that_cannot_be_archived_leaves_no_present_conversation() {
    let mut session = ConversationSession::new(archive_path());
    session.reset().await.expect("the archive opens");
    let present = session.conversations_repository().expect("open").present();
    Connection::open(&session.archive_path)
        .and_then(|file| {
            file.execute_batch(
                "CREATE TRIGGER full BEFORE INSERT ON sessions
                 BEGIN SELECT RAISE(ABORT, 'full'); END;",
            )
        })
        .expect("the archive can be changed");

    assert!(session.reset().await.is_err());

    assert_eq!(*present.borrow(), None);
    remove_archive(&session.archive_path);
}

#[tokio::test]
async fn without_an_archive_there_is_nothing_to_read() {
    let mut session = ConversationSession::new(archive_path());

    let back = session.resume(WhichConversation::Last, OVER_AFTER).await;

    assert!(matches!(back, Ok(Resumed::NoArchive)));
}

#[tokio::test(start_paused = true)]
async fn a_conversation_that_has_gone_quiet_is_the_last_one() {
    for (quiet, expected) in [
        (OVER_AFTER - std::time::Duration::from_millis(1), "old"),
        (OVER_AFTER, "present"),
    ] {
        let (assistant, _model) = mock_assistant(2);
        let (mut session, path, _earlier) =
            with_an_earlier_conversation(&assistant, &["old"]).await;
        session.respond(&assistant, "present").await;
        tokio::time::advance(quiet).await;

        let back = session.resume(WhichConversation::Last, OVER_AFTER).await;

        assert!(matches!(back, Ok(Resumed::Back { .. })), "{quiet:?}");
        assert_eq!(
            session.history.stored_messages().first(),
            Some(&Message::user(expected)),
            "{quiet:?}"
        );
        assert!(session.quiet_for() < Some(OVER_AFTER), "it starts again");
        remove_archive(&path);
    }
}

#[tokio::test]
async fn a_promise_that_a_search_answered_does_not_come_back() {
    let searched = |name: &str, words: &str| EarlierExchange {
        words: words.to_owned(),
        answer: name.to_owned(),
        source: None,
        answer_is_a_memory: false,
        tool_name: (name == "found").then(|| WebSearchTool::NAME.to_owned()),
    };
    let exchanges = vec![
        searched("first", "tell me more"),
        searched("second", "tell me more"),
        searched("promise", "where is it"),
        searched("found", "where is it"),
        searched("found", "and there"),
    ];

    let kept: Vec<String> = without_searched_again(exchanges)
        .into_iter()
        .map(|exchange| exchange.answer)
        .collect();

    assert_eq!(kept, ["first", "second", "found", "found"]);
}

/// An earlier conversation of three answers, each built on twenty imported notes
/// of its own, and a new one going on.
async fn with_a_well_recalled_conversation() -> (ConversationSession, PathBuf, Vec<SourceId>) {
    let path = archive_path();
    let mut session = ConversationSession::new(path.clone());
    session.reset().await.expect("the archive opens");
    let archive = session.archive.as_ref().expect("open");
    let repository = archive.memory_repository();
    let mut notes = Vec::new();
    for turn in 0..3 {
        let mut built_on = Vec::new();
        for number in 0..20 {
            let name = format!("note-{turn}-{number}.txt");
            let imported = repository
                .import_source(format!("/notes/{name}"), name.clone(), name)
                .await
                .expect("imports");
            built_on.push(imported.source_id);
        }
        archive
            .append_turn(
                &format!("old question {turn}"),
                ArchiveOutcome::Completed("Noted.".to_owned()),
                MemoryEligibility::Eligible,
                &built_on,
                None,
            )
            .await
            .expect("archived");
        notes.extend(built_on);
    }
    session.reset().await.expect("a new session");
    (session, path, notes)
}

#[tokio::test]
async fn what_the_old_turns_recalled_is_not_carried_along() {
    let (assistant, model) = mock_assistant(2);
    let (mut session, path, notes) = with_a_well_recalled_conversation().await;

    let back = session.resume(WhichConversation::Last, OVER_AFTER).await;
    assert!(matches!(back, Ok(Resumed::Back { .. })));
    let first = session.respond(&assistant, "new question").await;
    session.respond(&assistant, "and another").await;

    assert_eq!(first.memory_state, Some(MemorySaveState::Saved));
    let sent = format!("{:?}", last_request(&model));
    assert!(sent.contains("old question 0"), "{sent}");

    // Forgetting a note an old turn recalled still reaches what follows it.
    let repository = session.memory_repository().expect("open");
    repository.forget_source(notes[0]).await.expect("forgotten");
    let exchanges: i64 = Connection::open(&path)
        .expect("the archive opens")
        .query_row(
            "SELECT COUNT(*) FROM memories m
             JOIN sources s ON s.id = m.source_id
             JOIN turns t ON t.id = s.turn_id
             WHERE m.conversation_text = 'exchange' AND t.user_text = 'new question'",
            [],
            |row| row.get(0),
        )
        .expect("counted");
    assert_eq!(exchanges, 0);
    remove_archive(&path);
}

// Looking back without being asked (memory-quality 13).

const RAMEN: &str = "I liked that ramen place in Hapjeong.";
const WHICH_RAMEN: &str = "Which ramen place was it?";

/// How the embedding server answers a question: `cosine` away from every stored
/// memory, after `delay`, with `status`.
#[derive(Clone, Copy)]
struct Looking {
    cosine: f32,
    status: u16,
    delay: Duration,
}

impl Looking {
    fn scoring(cosine: f32) -> Self {
        Self {
            cosine,
            status: 200,
            delay: Duration::ZERO,
        }
    }
}

/// A session whose archive holds `statement` as searchable, embedded memory,
/// talked to an embedding server that answers questions as `looking` says.
async fn session_remembering(
    statement: &str,
    looking: Looking,
) -> (ConversationSession, PathBuf, MemoryService, MockServer) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .respond_with(move |request: &wiremock::Request| {
            let body = String::from_utf8_lossy(&request.body);
            let is_question = body.contains("Represent this sentence");
            let cosine = if is_question { looking.cosine } else { 1.0 };
            let mut vector = vec![0.0_f32; 384];
            vector[0] = cosine;
            vector[1] = (1.0 - cosine * cosine).sqrt();
            let status = if is_question { looking.status } else { 200 };
            let delay = if is_question {
                looking.delay
            } else {
                Duration::ZERO
            };
            ResponseTemplate::new(status)
                .set_body_json(json!({"data": [{"embedding": vector}]}))
                .set_delay(delay)
        })
        .mount(&server)
        .await;
    let embeddings = RemoteEmbeddings::new(&EmbeddingConfig {
        base_url: format!("{}/v1", server.uri()),
        model: "bge-test".to_owned(),
    })
    .expect("a localhost URL is allowed");
    let (mut session, path) = open_session().await;
    session
        .archive
        .as_ref()
        .expect("archive is open")
        .append_turn(
            statement,
            ArchiveOutcome::Completed("Very good, sir.".to_owned()),
            MemoryEligibility::Eligible,
            &[],
            None,
        )
        .await
        .expect("remembered turn archives");
    session.clear_history();
    let memory = MemoryService::open(
        session.memory_repository().expect("archive is open"),
        embeddings,
    );
    memory.wait_until_embedder_idle().await;
    memory.run_idle_pass().await.expect("memories embed");
    (session, path, memory, server)
}

async fn questions_embedded(server: &MockServer) -> usize {
    server
        .received_requests()
        .await
        .expect("request recording is on")
        .iter()
        .filter(|request| {
            String::from_utf8_lossy(&request.body).contains("Represent this sentence")
        })
        .count()
}

/// A model server that answers every request with the same streamed text, and the
/// production assistant talking to it.
async fn wire_assistant() -> (Assistant, MockServer) {
    let server = MockServer::start().await;
    let chunks = [
        json!({"id": "c", "object": "chat.completion.chunk", "created": 0, "model": "m",
            "choices": [{"index": 0, "delta": {"role": "assistant", "content": "Ichiran, sir."},
                "finish_reason": null}]}),
        json!({"id": "c", "object": "chat.completion.chunk", "created": 0, "model": "m",
            "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]}),
    ];
    let body: String = chunks
        .iter()
        .map(|chunk| format!("data: {chunk}\n\n"))
        .chain(["data: [DONE]\n\n".to_owned()])
        .collect();
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "text/event-stream"))
        .mount(&server)
        .await;
    let local_llm = crate::clients::local_llm::LocalLlm::new(&crate::config::LocalLlmConfig {
        base_url: format!("{}/v1", server.uri()),
        health_url: format!("{}/health", server.uri()),
        model: "test-model".to_owned(),
    })
    .expect("a localhost URL is allowed");
    let assistant = scripted_assistant(local_llm.model());
    (assistant, server)
}

async fn request_bodies(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .expect("request recording is on")
        .into_iter()
        .map(|request| String::from_utf8(request.body).expect("a JSON body"))
        .collect()
}

#[tokio::test]
async fn without_a_strong_match_the_request_is_byte_for_byte_the_one_with_no_memory() {
    let cases = [
        ("a match just under the bar", Looking::scoring(0.7199)),
        (
            "an embedder that fails",
            Looking {
                status: 503,
                ..Looking::scoring(0.9)
            },
        ),
        (
            "an embedder that is too slow",
            Looking {
                delay: Duration::from_secs(5),
                ..Looking::scoring(0.9)
            },
        ),
    ];
    for (label, looking) in cases {
        let (assistant, model_server) = wire_assistant().await;
        let prompts = [WHICH_RAMEN, "Was that ramen place busy?"];

        let (mut looked, looked_path, memory, _server) = session_remembering(RAMEN, looking).await;
        for prompt in prompts {
            let turn = looked
                .respond_with_memory(&assistant, &memory, RecallMode::Skip, prompt)
                .await;
            assert!(turn.run.is_ok(), "{label}");
            assert_eq!(turn.context_warning, None, "{label}: nothing is warned of");
        }
        let (mut plain, plain_path) = open_session().await;
        for prompt in prompts {
            plain.respond(&assistant, prompt).await;
        }

        let bodies = request_bodies(&model_server).await;
        assert_eq!(bodies.len(), 4, "{label}");
        assert_eq!(bodies[..2], bodies[2..], "{label}");
        drop((memory, looked, plain));
        remove_archive(&looked_path);
        remove_archive(&plain_path);
    }
}

#[tokio::test]
async fn a_slow_embedder_is_given_up_on_and_the_report_says_so() {
    let looking = Looking {
        delay: Duration::from_secs(5),
        ..Looking::scoring(0.9)
    };
    let (mut session, path, memory, _server) = session_remembering(RAMEN, looking).await;
    let (assistant, _model) = mock_assistant(1);

    let turn = session
        .respond_with_memory(&assistant, &memory, RecallMode::Skip, WHICH_RAMEN)
        .await;

    let report = turn.run.expect("the run goes on").report;
    let Some(LookBackReport::GaveUp { why, elapsed }) = report.look_back else {
        panic!("expected a look back that gave up: {:?}", report.look_back);
    };
    assert_eq!(why, GaveUp::NoAnswer);
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
    drop((memory, session));
    remove_archive(&path);
}

#[tokio::test]
async fn a_strong_match_is_brought_up_with_its_day_and_only_then_stays_off_the_web() {
    // (cosine, the sentence reaches the search server)
    for (cosine, is_sent_to_the_web) in [(0.9, false), (0.5, true)] {
        let web = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"results": []})))
            .mount(&web)
            .await;
        let model = MockCompletionModel::from_stream_turns([
            vec![
                MockStreamEvent::tool_call("call-1", "web_search", json!({})),
                MockStreamEvent::final_response(Usage::new()),
            ],
            answer("You told me today, sir."),
            answer("It was, sir."),
        ]);
        let requests = model.clone();
        let search = crate::clients::web_search::WebSearch::new(&crate::config::SearchConfig {
            url: web.uri(),
        })
        .expect("a local address");
        let builder = crate::tools::register_web_search(
            crate::tools::register(
                AgentBuilder::new(model),
                crate::features::panel::channel().0,
                crate::features::timers::channel().0,
                Default::default(),
            ),
            search,
            crate::features::panel::channel().0,
            crate::features::internet::InternetHandle::without_a_monitor(
                crate::clients::internet::Reach::Answered,
            )
            .await,
        );
        let assistant = Assistant::new(builder.build()).with_web_search();
        // As the REPL gives it a prompt whose words may be sent.
        let may_send = assistant.for_search(WHICH_RAMEN).expect("there are words");
        let (mut session, path, memory, _server) =
            session_remembering(RAMEN, Looking::scoring(cosine)).await;

        let turn = session
            .respond_with_memory(&may_send, &memory, RecallMode::Skip, WHICH_RAMEN)
            .await;

        assert!(turn.run.is_ok(), "cosine {cosine}");
        let searches = web
            .received_requests()
            .await
            .expect("recording is on")
            .len();
        assert_eq!(searches, usize::from(is_sent_to_the_web), "cosine {cosine}");
        let sent = requests.requests();
        assert!(sent[0].tools.iter().any(|tool| tool.name == "web_search"));
        // With this tool there is a system message before the conversation.
        let conversation = &sent[0].chat_history[1..];
        if is_sent_to_the_web {
            assert_eq!(conversation, [user_message(WHICH_RAMEN)]);
        } else {
            // The memory, then the question with the note about it.
            assert_eq!(conversation.len(), 2);
            let brought_up = format!("{:?}", conversation[0]);
            assert!(brought_up.contains(RAMEN), "{brought_up}");
            assert!(brought_up.contains("Today you told me"), "{brought_up}");
            let asked = format!("{:?}", conversation[1]);
            assert!(
                asked.contains("start with the words in its start field"),
                "{asked}"
            );
        }
        // Neither the memory nor the note stays in the conversation, and what it
        // holds is not brought up again.
        session
            .respond_with_memory(&assistant, &memory, RecallMode::Skip, "Was the ramen good?")
            .await;
        let history = format!(
            "{:?}",
            requests.requests().last().expect("asked").chat_history
        );
        assert!(!history.contains(RAMEN), "{history}");
        assert!(!history.contains("start field"), "{history}");
        drop((memory, session));
        assert_eq!(
            saved_rows(
                &path,
                "SELECT searched_memory FROM turn_reports ORDER BY turn_id",
            ),
            [["0"], ["0"]],
            "no search was asked for"
        );
        remove_archive(&path);
    }
}

#[tokio::test]
async fn a_run_only_a_tool_or_the_web_can_answer_does_not_look_back() {
    let cases = [
        (ToolUse::Required, "What time is it at the ramen place?"),
        (ToolUse::Search, "Search for that ramen place"),
        (ToolUse::Remark, "Time for ramen"),
        (ToolUse::Forbidden, "Remind him of the ramen place"),
        // The weather is the web's, whatever was said of it.
        (ToolUse::Offered, "What's the weather at the ramen place?"),
    ];
    for (tools, prompt) in cases {
        let (mut session, path, memory, server) =
            session_remembering(RAMEN, Looking::scoring(0.99)).await;
        let (assistant, model) = mock_assistant(1);
        let (deltas, mut receiver) = mpsc::channel(16);
        let drain = async { while receiver.recv().await.is_some() {} };
        let panels = crate::features::panel::channel().0;

        tokio::join!(
            session.respond_stream(
                &assistant,
                Some(&memory),
                RecallMode::Skip,
                tools,
                &panels,
                prompt,
                deltas,
            ),
            drain
        );

        assert_eq!(questions_embedded(&server).await, 0, "{tools:?}");
        let sent = format!("{:?}", model.requests()[0].chat_history);
        assert!(!sent.contains(RAMEN), "{tools:?}: {sent}");
        drop((memory, session));
        remove_archive(&path);
    }
}

// The calendar before an old chat (memory-quality 16).

const FLYING: &str = "I'm flying to Osaka in April.";
const WHEN_FLIGHT: &str = "When is my flight to Osaka?";
/// As the REPL gives it: an event noun forces the call by itself, the other not.
const WHEN_ROUTES: [(ToolUse, &str); 2] = [
    (ToolUse::Required, WHEN_FLIGHT),
    (ToolUse::Offered, "When am I flying to Osaka?"),
];
const CALENDAR_NOTE: &str = "(Call calendar for this.)";

/// A Google whose one list of events is `titles`, each a year's read away.
async fn calendar_holding(titles: &[&str]) -> (CalendarAccess, MockServer) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"access_token": "token", "expires_in": 3600})),
        )
        .mount(&server)
        .await;
    let items: Vec<_> = titles
        .iter()
        .map(|title| {
            json!({"summary": title, "start": {"dateTime": "2027-04-14T09:40:00+08:00"},
                "end": {"dateTime": "2027-04-14T16:00:00+08:00"}})
        })
        .collect();
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"items": items})))
        .mount(&server)
        .await;
    let access = CalendarAccess::Ready(std::sync::Arc::new(GoogleCalendar::against(&server)));
    (access, server)
}

fn calendar_assistant<M>(model: M, access: CalendarAccess) -> Assistant
where
    M: CompletionModel + 'static,
{
    let builder = crate::tools::register(
        AgentBuilder::new(model),
        crate::features::panel::channel().0,
        crate::features::timers::channel().0,
        Default::default(),
    );
    let builder = crate::tools::register_calendar(
        builder,
        access,
        crate::features::panel::channel().0,
        tokio::sync::watch::channel(None).1,
    );
    Assistant::new(builder.build()).with_calendar()
}

/// A model that calls `tool` and then answers.
fn calling(tool: &str, arguments: serde_json::Value) -> MockCompletionModel {
    MockCompletionModel::from_stream_turns([
        vec![
            MockStreamEvent::tool_call("call-1", tool, arguments),
            MockStreamEvent::final_response(Usage::new()),
        ],
        answer("Done, sir."),
        answer("It was, sir."),
    ])
}

async fn respond_as(
    session: &mut ConversationSession,
    assistant: &Assistant,
    memory: &MemoryService,
    tools: ToolUse,
    prompt: &str,
) -> ConversationTurn {
    let (deltas, mut receiver) = mpsc::channel(16);
    let drain = async { while receiver.recv().await.is_some() {} };
    let panels = crate::features::panel::channel().0;
    let (turn, ()) = tokio::join!(
        session.respond_stream(
            assistant,
            Some(memory),
            RecallMode::Skip,
            tools,
            &panels,
            prompt,
            deltas,
        ),
        drain
    );
    turn
}

/// Each request's conversation, as text.
fn conversations(model: &MockCompletionModel) -> Vec<String> {
    model
        .requests()
        .iter()
        .map(|request| format!("{:?}", request.chat_history))
        .collect()
}

#[tokio::test]
async fn the_calendar_wins_and_what_he_said_is_sent_only_without_the_event() {
    for (tools, prompt) in WHEN_ROUTES {
        for (title, has_event) in [("Flight to Osaka", true), ("Flight to Oslo", false)] {
            let label = format!("{prompt} {title}");
            let (access, _google) = calendar_holding(&[title]).await;
            let model = calling("calendar", json!({"when": "next_event"}));
            let assistant = calendar_assistant(model.clone(), access);
            let (mut session, path, memory, _server) =
                session_remembering(FLYING, Looking::scoring(0.9)).await;

            let turn = respond_as(&mut session, &assistant, &memory, tools, prompt).await;

            assert!(turn.run.is_ok(), "{label}");
            let requests = model.requests();
            assert_eq!(requests.len(), 2, "{label}");
            assert_eq!(
                requests[0].tool_choice,
                Some(rig_core::message::ToolChoice::Required),
                "{label}"
            );
            let sent = conversations(&model);
            // The first request is the question and the note, with nothing he said.
            assert_eq!(
                requests[0].chat_history.iter().last(),
                Some(&user_message(&format!("{prompt}\n\n{CALENDAR_NOTE}"))),
                "{label}"
            );
            assert!(!sent[0].contains(FLYING), "{label}: {}", sent[0]);
            assert!(!sent[0].contains("you told me"), "{label}: {}", sent[0]);
            assert_eq!(sent[1].contains(FLYING), !has_event, "{label}: {}", sent[1]);
            assert_eq!(
                sent[1].contains("today you told me"),
                !has_event,
                "{label}: {}",
                sent[1]
            );
            // An answer that read the calendar is no memory (calendar 05).
            assert_eq!(
                turn.memory_state,
                Some(MemorySaveState::NotEligible),
                "{label}"
            );
            // Only what was sent is what the answer was built on.
            assert_eq!(
                session.history.source_ids().len(),
                usize::from(!has_event),
                "{label}"
            );
            drop((memory, session));
            remove_archive(&path);
        }
    }
}

/// Should the model call another tool, the calendar did not have the event, so
/// what he said is sent with that tool's result. Nothing goes to the web (W4).
#[tokio::test]
async fn another_tool_in_its_place_gets_what_he_said_and_sends_nothing_to_the_web() {
    for tool in ["current_time", "web_search"] {
        let web = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"results": []})))
            .mount(&web)
            .await;
        let (access, _google) = calendar_holding(&[]).await;
        let model = calling(tool, json!({}));
        let search = crate::clients::web_search::WebSearch::new(&crate::config::SearchConfig {
            url: web.uri(),
        })
        .expect("a local address");
        let builder = crate::tools::register(
            AgentBuilder::new(model.clone()),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        );
        let builder = crate::tools::register_calendar(
            builder,
            access,
            crate::features::panel::channel().0,
            tokio::sync::watch::channel(None).1,
        );
        let builder = crate::tools::register_web_search(
            builder,
            search,
            crate::features::panel::channel().0,
            crate::features::internet::InternetHandle::without_a_monitor(
                crate::clients::internet::Reach::Answered,
            )
            .await,
        );
        let assistant = Assistant::new(builder.build())
            .with_calendar()
            .with_web_search();
        // As the REPL gives it a prompt whose words may be sent.
        let may_send = assistant.for_search(WHEN_FLIGHT).expect("there are words");
        let (mut session, path, memory, _server) =
            session_remembering(FLYING, Looking::scoring(0.9)).await;

        let turn = respond_as(
            &mut session,
            &may_send,
            &memory,
            ToolUse::Required,
            WHEN_FLIGHT,
        )
        .await;

        assert!(turn.run.is_ok(), "{tool}");
        let sent = conversations(&model);
        assert!(!sent[0].contains(FLYING), "{tool}: {}", sent[0]);
        assert!(sent[1].contains(FLYING), "{tool}: {}", sent[1]);
        // What was sent, and this turn's own source: no calendar was read.
        assert_eq!(session.history.source_ids().len(), 2, "{tool}");
        assert!(
            web.received_requests()
                .await
                .expect("recording is on")
                .is_empty(),
            "{tool}"
        );
        drop((memory, session));
        remove_archive(&path);
    }
}

/// "Which ramen place was it?" never reads the calendar, and without a calendar
/// every question is looked back on as before.
#[tokio::test]
async fn only_a_question_about_when_with_a_calendar_asks_it_first() {
    let cases = [
        (true, "Which airline was it to Osaka?"),
        (false, WHEN_FLIGHT),
        (false, "When am I flying to Osaka?"),
    ];
    for (has_calendar, prompt) in cases {
        let (access, google) = calendar_holding(&["Flight to Osaka"]).await;
        let model = MockCompletionModel::from_stream_turns([answer("In April, sir.")]);
        let assistant = if has_calendar {
            calendar_assistant(model.clone(), access)
        } else {
            scripted_assistant(model.clone())
        };
        let (mut session, path, memory, _server) =
            session_remembering(FLYING, Looking::scoring(0.9)).await;

        let turn = respond_as(&mut session, &assistant, &memory, ToolUse::Offered, prompt).await;

        assert!(turn.run.is_ok(), "{prompt}");
        let request = &model.requests()[0];
        assert_eq!(
            request.tool_choice,
            Some(rig_core::message::ToolChoice::Auto),
            "{prompt}"
        );
        let sent = format!("{:?}", request.chat_history);
        assert!(sent.contains(FLYING), "{prompt}: {sent}");
        assert!(
            sent.contains("start with the words in its start field"),
            "{sent}"
        );
        assert!(!sent.contains(CALENDAR_NOTE), "{prompt}: {sent}");
        assert!(
            google
                .received_requests()
                .await
                .expect("recording is on")
                .is_empty()
        );
        drop((memory, session));
        remove_archive(&path);
    }
}

/// A question the calendar is forced for anyway costs nothing without a strong
/// match, and neither does one that names no time.
#[tokio::test]
async fn without_a_strong_match_a_forced_calendar_question_is_byte_for_byte_as_it_was() {
    let (access, _google) = calendar_holding(&["Flight to Osaka"]).await;
    let model = MockCompletionModel::from_stream_turns([
        answer("In April, sir."),
        answer("In April, sir."),
    ]);
    let assistant = calendar_assistant(model.clone(), access);
    let (mut looked, looked_path, memory, _server) =
        session_remembering(FLYING, Looking::scoring(0.7199)).await;
    let (mut plain, plain_path) = open_session().await;

    respond_as(
        &mut looked,
        &assistant,
        &memory,
        ToolUse::Required,
        WHEN_FLIGHT,
    )
    .await;
    let (deltas, mut receiver) = mpsc::channel(16);
    let drain = async { while receiver.recv().await.is_some() {} };
    let panels = crate::features::panel::channel().0;
    tokio::join!(
        plain.respond_stream(
            &assistant,
            None,
            RecallMode::Skip,
            ToolUse::Required,
            &panels,
            WHEN_FLIGHT,
            deltas,
        ),
        drain
    );

    let requests = model.requests();
    assert_eq!(requests[0].chat_history, requests[1].chat_history);
    assert_eq!(requests[0].tool_choice, requests[1].tool_choice);
    drop((memory, looked, plain));
    remove_archive(&looked_path);
    remove_archive(&plain_path);
}

/// Today's forced questions that name no event, such as Darren's "When is my
/// next meeting?", are not looked back on: the request is as it was.
#[tokio::test]
async fn a_forced_question_that_names_no_event_is_byte_for_byte_as_it_was() {
    for prompt in [
        "When is my next meeting?",
        "Where is my dentist appointment?",
    ] {
        let (access, _google) = calendar_holding(&[]).await;
        let model = MockCompletionModel::from_stream_turns([answer("At nine, sir.")]);
        let assistant = calendar_assistant(model.clone(), access);
        let (mut session, path, memory, server) =
            session_remembering(FLYING, Looking::scoring(0.9)).await;

        respond_as(&mut session, &assistant, &memory, ToolUse::Required, prompt).await;

        assert_eq!(questions_embedded(&server).await, 0, "{prompt}");
        assert_eq!(
            model.requests()[0].chat_history.iter().collect::<Vec<_>>(),
            [&user_message(prompt)],
            "{prompt}"
        );
        drop((memory, session));
        remove_archive(&path);
    }
}

#[tokio::test]
async fn a_calendar_that_needs_signing_in_is_said_and_then_what_he_told() {
    let model = calling("calendar", json!({"when": "next_event"}));
    let assistant = calendar_assistant(
        model.clone(),
        CalendarAccess::Unusable(CalendarFailure::SignIn),
    );
    let (mut session, path, memory, _server) =
        session_remembering(FLYING, Looking::scoring(0.9)).await;

    let turn = respond_as(
        &mut session,
        &assistant,
        &memory,
        ToolUse::Required,
        WHEN_FLIGHT,
    )
    .await;

    let report = &turn.run.expect("the run answers").report;
    assert_eq!(report.tool_stages[0].outcome, ToolStageOutcome::Error);
    let sent = conversations(&model);
    assert!(!sent[0].contains(FLYING), "{}", sent[0]);
    assert!(sent[1].contains(FLYING), "{}", sent[1]);
    assert!(sent[1].contains("needs signing in again"), "{}", sent[1]);
    assert_eq!(turn.memory_state, Some(MemorySaveState::NotEligible));
    assert_eq!(session.history.source_ids().len(), 1);
    drop((memory, session));
    remove_archive(&path);
}

/// Gemma called mayonnaise fine though it was on his list (2026-12-31).
#[tokio::test]
async fn the_warning_is_said_before_a_wrong_answer_and_archived_with_it() {
    const WARNING: &str = "Careful, sir, mayonnaise is on the list of things you should avoid.";
    let (mut session, path) = open_session().await;
    let facts = session.facts_repository().expect("archive is open");
    facts
        .insert("Eggs make me sick", FactOrigin::Stated)
        .await
        .expect("fact is saved");
    let fact = facts.list().await.expect("facts are read").remove(0);
    let note = crate::storage::LimitNote {
        avoid: vec!["mayonnaise".to_owned()],
        remind: vec!["eat".to_owned()],
    };
    facts
        .save_limit_note(fact.id, &note)
        .await
        .expect("note is saved");
    let model = MockCompletionModel::from_stream_turns([answer("It is fine.")]);
    let assistant = scripted_assistant(model);

    let (deltas, mut receiver) = mpsc::channel(16);
    let panels = crate::features::panel::channel().0;
    let (turn, heard) = tokio::join!(
        session.respond_stream(
            &assistant,
            None,
            RecallMode::Skip,
            ToolUse::Offered,
            &panels,
            "Is mayonnaise okay for me?",
            deltas
        ),
        async {
            let mut heard = String::new();
            while let Some(delta) = receiver.recv().await {
                heard.push_str(&delta.text);
            }
            heard
        }
    );

    let said = format!("{WARNING} It is fine.");
    assert_eq!(heard, said);
    let run = turn.run.expect("the run succeeds");
    assert_eq!(run.response.output(), said);
    let archived = saved_rows(&path, "SELECT assistant_text FROM turns");
    assert!(archived[0][0].contains(&said), "{archived:?}");
    drop(session);
    remove_archive(&path);
}

/// What the model server at home was asked: each load and save with its slot, and each
/// request with its slot and the last thing it asks.
async fn asked_of(server: &MockServer) -> Vec<String> {
    let requests = server.received_requests().await.expect("recorded");
    let asked = requests.iter().map(|request| {
        let body: serde_json::Value = request.body_json().expect("JSON");
        match body["filename"].as_str() {
            Some(name) => {
                let action = request.url.query().unwrap_or_default();
                format!("{} {action} {name}", request.url.path())
            }
            None => {
                let messages = body["messages"].as_array().expect("messages");
                let last = messages.last().expect("one")["content"].to_string();
                format!("{} {last}", body["id_slot"])
            }
        }
    });
    asked.collect()
}

#[tokio::test]
async fn a_conversation_is_read_ahead_beside_the_one_going_on_and_loaded_on_going_back() {
    let (assistant, server) = wire_assistant().await;
    Mock::given(method("POST"))
        .and(wiremock::matchers::path_regex("^/slots/"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let store = crate::clients::prompt_store::PromptStore::new(&server.uri());
    let assistant = assistant.with_saved_prompts(store.expect("a local URL"));
    let (mut session, path, _earlier) =
        with_an_earlier_conversation(&assistant, &["older question", "old question"]).await;
    for _ in 0..2 {
        let next = session.next_to_read_ahead().await.expect("readable");
        let next = next.expect("the start, then the earlier one");
        let saving = next.saving;
        let reading = assistant.read_ahead(next.warmup, saving.save_as);
        reading.await.expect("read");
        session.has_read_ahead(saving);
    }
    let back = session.resume(WhichConversation::Last, OVER_AFTER).await;
    let Ok(Resumed::Back { cache_warmup, .. }) = back else {
        panic!("it went back");
    };
    assistant.warm_cache(cache_warmup).await.expect("read");

    let asked = asked_of(&server).await;
    assert_eq!(
        asked[2..],
        [
            "/slots/1 action=restore start.bin",
            "1 \"Hello.\"",
            "/slots/1 action=save start.bin",
            "/slots/1 action=restore start.bin",
            "1 \"older question\"",
            "1 \"old question\"",
            "/slots/1 action=save conversation-0.bin",
            "/slots/0 action=restore conversation-0.bin",
            "0 \"old question\"",
        ]
    );
    remove_archive(&path);
}

/// A load that fails empties the slot, and an empty start was once loaded over a
/// conversation the server still held (2027-01-01).
#[tokio::test]
async fn a_start_that_was_not_there_is_loaded_again_only_after_it_was_saved() {
    let (assistant, server) = wire_assistant().await;
    let store = crate::clients::prompt_store::PromptStore::new(&server.uri());
    let assistant = assistant.with_saved_prompts(store.expect("a local URL"));
    let mut session = ConversationSession::new(archive_path());
    session.reset().await.expect("the archive opens");
    let warm = async |session: &mut ConversationSession| {
        let warmup = session.present_warmup().await;
        assistant.warm_cache(warmup).await.expect("read");
    };

    warm(&mut session).await;
    warm(&mut session).await;
    let load = "/slots/0 action=restore start.bin";
    let save = "/slots/0 action=save start.bin";
    let read = "0 \"Hello.\"";
    // The server has no such path yet: the load and the saves fail.
    assert_eq!(asked_of(&server).await, [load, read, save, read, save]);

    Mock::given(method("POST"))
        .and(wiremock::matchers::path_regex("^/slots/"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    warm(&mut session).await;
    warm(&mut session).await;
    assert_eq!(asked_of(&server).await[5..], [read, save, load, read, save]);
}

/// Seen on the Pi (2027-01-01): the one token asked for began a tool call, so nothing
/// came back, and the conversation counted as not read.
#[tokio::test]
async fn a_request_whose_only_token_begins_a_tool_call_was_read() {
    let server = MockServer::start().await;
    let body = [
        json!({"id": "c", "object": "chat.completion.chunk", "created": 0, "model": "m",
            "choices": [{"index": 0, "delta": {"role": "assistant", "content": null},
                "finish_reason": null}]}),
        json!({"id": "c", "object": "chat.completion.chunk", "created": 0, "model": "m",
            "choices": [{"index": 0, "delta": {}, "finish_reason": "length"}]}),
    ]
    .map(|chunk| format!("data: {chunk}\n\n"))
    .concat()
        + "data: [DONE]\n\n";
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "text/event-stream"))
        .mount(&server)
        .await;
    let local_llm = crate::clients::local_llm::LocalLlm::new(&crate::config::LocalLlmConfig {
        base_url: format!("{}/v1", server.uri()),
        health_url: format!("{}/health", server.uri()),
        model: "test-model".to_owned(),
    })
    .expect("a localhost URL is allowed");
    let assistant = scripted_assistant(local_llm.model());
    let warmup =
        crate::features::assistant::CacheWarmup::new(Vec::new(), Message::user("What time is it?"));
    assistant.warm_cache(warmup).await.expect("read");
}
