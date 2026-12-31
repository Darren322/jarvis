use std::path::PathBuf;

use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use crate::clients::remote_embeddings::RemoteEmbeddings;
use crate::config::EmbeddingConfig;
use crate::storage::{
    ArchiveOutcome, ConversationArchive, FactOrigin, MemoryEligibility, SourceId, Speaker,
};

use super::{EmbedderState, MemoryService, RecallMode};

fn database_path(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "jarvis-memory-service-{label}-{}-{}.sqlite3",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock is after Unix epoch")
            .as_nanos()
    ))
}

/// An embedding server whose health check fails; `/v1/embeddings` answers
/// with `embeddings_status` and a unit vector.
async fn embedding_server(embeddings_status: u16) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let mut vector = vec![0.0_f32; 384];
    vector[0] = 1.0;
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .respond_with(
            ResponseTemplate::new(embeddings_status)
                .set_body_json(json!({"data": [{"embedding": vector}]})),
        )
        .mount(&server)
        .await;
    server
}

/// Archives one remembered turn and opens memory against the server at `server_uri`.
async fn open_with_one_memory(
    label: &str,
    server_uri: &str,
) -> (PathBuf, ConversationArchive, MemoryService, SourceId) {
    open_with_statement(label, server_uri, "My cat is called Miso.").await
}

/// [`open_with_one_memory`] with the words Darren said.
async fn open_with_statement(
    label: &str,
    server_uri: &str,
    statement: &str,
) -> (PathBuf, ConversationArchive, MemoryService, SourceId) {
    let path = database_path(label);
    let archive = ConversationArchive::open(&path)
        .await
        .expect("archive opens");
    let receipt = archive
        .append_turn(
            statement,
            ArchiveOutcome::Completed("Noted, master.".to_owned()),
            MemoryEligibility::Eligible,
            &[],
            None,
        )
        .await
        .expect("turn is archived");
    let source = receipt.source_id.expect("eligible turn has a source");
    let embeddings = RemoteEmbeddings::new(&EmbeddingConfig {
        base_url: format!("{server_uri}/v1"),
        model: "bge-test".to_owned(),
    })
    .expect("a localhost URL is allowed");
    let memory = MemoryService::open(archive.memory_repository(), embeddings);
    memory.wait_until_embedder_idle().await;
    (path, archive, memory, source)
}

#[tokio::test]
async fn recall_falls_back_to_keywords_when_the_embedder_is_unavailable() {
    let server = embedding_server(503).await;
    let (path, archive, memory, cat) =
        open_with_one_memory("keyword-fallback", &server.uri()).await;
    assert_eq!(
        memory.status().await.expect("status").embedder,
        EmbedderState::Unavailable
    );

    let recall = memory
        .recall("What is my cat called?", Speaker::Darren, &[])
        .await;
    assert_eq!(recall.documents.len(), 1);
    assert!(recall.documents[0].text.contains("Miso"));
    assert_eq!(recall.source_ids, vec![cat]);
    assert!(
        recall
            .warning
            .expect("degraded recall warns")
            .contains("keyword-only")
    );
    assert_eq!(
        memory.status().await.expect("status").embedder,
        EmbedderState::Unavailable
    );

    let excluded = memory
        .recall("What is my cat called?", Speaker::Darren, &[cat])
        .await;
    assert!(excluded.documents.is_empty());

    let pass = memory.run_idle_pass().await.expect("idle pass runs");
    assert!(!pass.has_made_progress());

    drop(memory);
    drop(archive);
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_keyword_only_warning_names_why_the_connection_failed() {
    // Bind to get a free port, then close it. Wiremock pools its servers, so
    // dropping one does not guarantee the port is closed.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
    let address = listener.local_addr().expect("bound address");
    drop(listener);
    let (path, archive, memory, _) =
        open_with_one_memory("refused-connection", &format!("http://{address}")).await;

    let warning = memory
        .recall("What is my cat called?", Speaker::Darren, &[])
        .await
        .warning
        .expect("degraded recall warns");
    assert!(
        warning.starts_with(
            "memory recall is keyword-only because the embedding server is unavailable: "
        ),
        "{warning}"
    );
    assert!(warning.contains("Connection refused"), "{warning}");

    drop(memory);
    drop(archive);
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_recall_search_never_returns_a_fact() {
    let server = embedding_server(503).await;
    let (path, archive, memory, cat) =
        open_with_one_memory("facts-not-recalled", &server.uri()).await;
    archive
        .facts_repository()
        .insert("My dog is called Rex.", FactOrigin::Stated)
        .await
        .expect("fact is added");

    let dog = memory
        .recall("What is my dog called Rex?", Speaker::Darren, &[])
        .await;
    assert!(dog.documents.is_empty());
    assert!(dog.source_ids.is_empty());

    // The same search still finds a conversation memory.
    let cat_recall = memory
        .recall("What is my cat called?", Speaker::Darren, &[])
        .await;
    assert_eq!(cat_recall.source_ids, vec![cat]);

    drop(memory);
    drop(archive);
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_question_about_something_darren_said_finds_the_statement_by_keyword() {
    let server = embedding_server(503).await;
    let cases = [
        (
            "sister",
            "My sister is moving to Perth in March",
            "Do you remember what I said about my sister?",
        ),
        (
            "parked",
            "I parked on level 4",
            "Where did I say I parked, do you remember?",
        ),
    ];
    for (label, statement, question) in cases {
        let (path, archive, memory, source) =
            open_with_statement(label, &server.uri(), statement).await;

        let recall = memory.recall(question, Speaker::Darren, &[]).await;
        assert_eq!(recall.source_ids, vec![source], "{question:?}");

        drop(memory);
        drop(archive);
        let _ = std::fs::remove_file(&path);
    }
}

#[tokio::test]
async fn the_newest_statement_is_recalled_beside_the_best_match() {
    let server = embedding_server(503).await;
    // With no vectors the order is BM25's, which puts the shorter first.
    let (path, archive, memory, best) =
        open_with_statement("newest-statement", &server.uri(), "My sister, my sister").await;
    let older = remember(&archive, "My sister is called Mei", "Noted, master.").await;
    let newest = remember(
        &archive,
        "My sister told me over dinner that she is moving to Perth some time in March",
        "Noted, master.",
    )
    .await;
    // Turns can be archived within one millisecond, so the times are set here.
    let connection = rusqlite::Connection::open(&path).expect("database opens");
    for (source, said_at) in [(best, 1_000), (older, 2_000), (newest, 3_000)] {
        connection
            .execute(
                "UPDATE sources SET created_at_unix_ms = ?2 WHERE id = ?1",
                [source.0, said_at],
            )
            .expect("time is set");
    }
    drop(connection);

    let recall = memory
        .recall(
            "Do you remember what I said about my sister?",
            Speaker::Darren,
            &[],
        )
        .await;
    assert_eq!(recall.source_ids, vec![best, newest]);

    drop(memory);
    drop(archive);
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn yesterdays_question_is_not_handed_back_as_an_answer() {
    let server = embedding_server(503).await;
    let (path, archive, memory, _) =
        open_with_statement("old-question", &server.uri(), "Where did I say I parked?").await;

    let recall = memory
        .recall("Do you remember where I parked?", Speaker::Darren, &[])
        .await;
    assert!(recall.documents.is_empty());
    assert!(recall.source_ids.is_empty());

    drop(memory);
    drop(archive);
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_search_passes_over_a_repeat_of_the_whole_prompt() {
    let server = embedding_server(503).await;
    let (path, archive, memory, cat) = open_with_statement(
        "repeated-prompt",
        &server.uri(),
        "tell me about my cat, remember",
    )
    .await;

    // Not a question, and not the same words as the topic that is searched for.
    let repeat = memory
        .recall("Tell me about my cat. Remember!", Speaker::Darren, &[])
        .await;
    assert!(repeat.documents.is_empty());

    let other = memory
        .recall("Remember my cat?", Speaker::Darren, &[])
        .await;
    assert_eq!(other.source_ids, vec![cat]);

    drop(memory);
    drop(archive);
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn the_query_embedding_is_made_from_the_topic() {
    let server = embedding_server(200).await;
    let (path, archive, memory, _) = open_with_one_memory("topic-embedded", &server.uri()).await;

    memory
        .recall(
            "Do you remember what I said about my cat?",
            Speaker::Darren,
            &[],
        )
        .await;

    let inputs = server
        .received_requests()
        .await
        .expect("requests are recorded")
        .iter()
        .filter(|request| request.url.path() == "/v1/embeddings")
        .map(|request| String::from_utf8_lossy(&request.body).into_owned())
        .collect::<Vec<_>>();
    assert_eq!(inputs.len(), 1);
    assert!(inputs[0].contains("my cat"), "{}", inputs[0]);
    assert!(!inputs[0].contains("remember"), "{}", inputs[0]);

    drop(memory);
    drop(archive);
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_successful_recall_marks_the_server_ready_and_resumes_idle_embedding() {
    let server = embedding_server(200).await;
    let (path, archive, memory, cat) = open_with_one_memory("server-recovers", &server.uri()).await;
    assert_eq!(
        memory.status().await.expect("status").embedder,
        EmbedderState::Unavailable
    );

    let recall = memory
        .recall("What is my cat called?", Speaker::Darren, &[])
        .await;
    assert_eq!(recall.warning, None);
    assert_eq!(recall.source_ids, vec![cat]);
    assert_eq!(
        memory.status().await.expect("status").embedder,
        EmbedderState::Ready
    );

    let pass = memory.run_idle_pass().await.expect("idle pass runs");
    assert!(pass.has_made_progress());
    assert_eq!(
        memory
            .status()
            .await
            .expect("status")
            .stats
            .pending_embeddings,
        0
    );

    drop(memory);
    drop(archive);
    let _ = std::fs::remove_file(&path);
}

/// Archives one more remembered turn.
async fn remember(archive: &ConversationArchive, user: &str, reply: &str) -> SourceId {
    archive
        .append_turn(
            user,
            ArchiveOutcome::Completed(reply.to_owned()),
            MemoryEligibility::Eligible,
            &[],
            None,
        )
        .await
        .expect("turn is archived")
        .source_id
        .expect("eligible turn has a source")
}

#[tokio::test]
async fn what_jarvis_recommended_is_found_by_keyword() {
    let server = embedding_server(503).await;
    let (path, archive, memory, _) = open_with_one_memory("m4", &server.uri()).await;
    let film = remember(&archive, "What's a good film?", "Try Arrival, master.").await;
    memory
        .repository
        .import_source(
            "/notes/films.md".to_owned(),
            "films.md".to_owned(),
            "A film list: Heat.".to_owned(),
        )
        .await
        .expect("import runs");

    let prompt = "What film did you recommend last time?";
    let recall = memory.recall(prompt, Speaker::Jarvis, &[]).await;
    assert_eq!(recall.source_ids, vec![film]);
    assert!(
        recall.documents[0]
            .text
            .ends_with("Jarvis: Try Arrival, master.")
    );

    // Darren's words hold the import, and no reply of Jarvis's.
    let darrens = memory.recall(prompt, Speaker::Darren, &[]).await;
    let texts = darrens
        .documents
        .iter()
        .map(|document| document.text.as_str())
        .collect::<Vec<_>>();
    assert_eq!(texts, ["A film list: Heat."]);

    drop(memory);
    drop(archive);
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn a_long_reply_keeps_the_film_it_names_early_and_loses_one_it_names_late() {
    let server = embedding_server(503).await;
    // Long enough that the exchange is stored in chunks, the first of which is
    // Darren's question alone and the only one the keyword matches.
    let filler = "It has plenty to say for itself. ".repeat(50);
    let cases = [
        ("early", format!("Try Arrival. {filler}"), true),
        // Accepted loss: it falls past the 1,024 bytes.
        ("late", format!("{filler}Try Arrival."), false),
    ];
    for (label, reply, is_named) in cases {
        let (path, archive, memory, _) = open_with_one_memory(label, &server.uri()).await;
        let film = remember(&archive, "What's a good film?", &reply).await;

        let recall = memory
            .recall(
                "What film did you recommend last time?",
                Speaker::Jarvis,
                &[],
            )
            .await;

        assert_eq!(recall.source_ids, vec![film], "{label}");
        let text = &recall.documents[0].text;
        assert!(
            text.starts_with("User: What's a good film?\nJarvis: "),
            "{text}"
        );
        assert!(text.ends_with(" [cut]"), "{text}");
        assert_eq!(text.contains("Arrival"), is_named, "{label}");

        drop(memory);
        drop(archive);
        let _ = std::fs::remove_file(&path);
    }
}

#[tokio::test]
async fn filler_around_the_subject_is_not_required_of_jarviss_reply() {
    let server = embedding_server(503).await;
    let (path, archive, memory, _) = open_with_one_memory("filler", &server.uri()).await;
    let film = remember(&archive, "What's a good film?", "Try Arrival, master.").await;

    for prompt in [
        "What film did you recommend again?",
        "What was that film you recommended earlier, Jarvis?",
        "You have suggested a film before",
        "You've said something about a film",
        "Remind me what film you recommended",
        "Can you tell me what film you recommended?",
        "Do you know what film you recommended?",
    ] {
        assert_eq!(
            RecallMode::for_prompt(prompt),
            RecallMode::Search(Speaker::Jarvis),
            "{prompt:?}"
        );
        let recall = memory.recall(prompt, Speaker::Jarvis, &[]).await;
        assert_eq!(recall.source_ids, vec![film], "{prompt:?}");
    }

    drop(memory);
    drop(archive);
    let _ = std::fs::remove_file(&path);
}

/// Every vector is the same, so only the words and what may be read decide.
#[tokio::test]
async fn a_look_back_finds_a_statement_by_its_words_and_never_a_forgotten_one() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let mut vector = vec![0.0_f32; 384];
    vector[0] = 1.0;
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"data": [{"embedding": vector}]})),
        )
        .mount(&server)
        .await;
    let (database, archive, memory, parked) =
        open_with_statement("look-back", &server.uri(), "I parked on level 4.").await;
    memory.run_idle_pass().await.expect("memories embed");

    // The keyword search stems, so "park" finds "parked".
    let (found, _) = memory.look_back("Where did I park?", &[]).await;
    assert_eq!(found.source_ids, vec![parked]);
    assert_eq!(found.documents[0].text, "I parked on level 4.");
    // A word the memory lacks, and no cosine alone is enough.
    let (other, _) = memory.look_back("Where did I park the bike?", &[]).await;
    assert!(other.documents.is_empty());

    memory.forget_source(parked).await.expect("forgets");
    let (forgotten, _) = memory.look_back("Where did I park?", &[]).await;
    assert!(forgotten.documents.is_empty());

    drop((memory, archive));
    let _ = std::fs::remove_file(database);
}
