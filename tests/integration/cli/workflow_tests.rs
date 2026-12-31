use std::{process::Stdio, time::Duration};

use tokio::{io::AsyncWriteExt, process::Command};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

#[tokio::test]
async fn binary_runs_help_reset_exit_with_local_health_and_no_model_request() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;

    // No routes: the embedder reports unavailable and memory stays keyword-only.
    let embedding_server = MockServer::start().await;

    let directory = tempfile::tempdir().expect("temporary integration directory opens");
    let archive_path = directory.path().join("archive.sqlite3");

    let mut child = Command::new(env!("CARGO_BIN_EXE_jarvis"))
        .env_clear()
        .current_dir(directory.path())
        .env("LOCAL_LLM_BASE_URL", server.uri() + "/v1")
        .env("LOCAL_LLM_HEALTH_URL", server.uri() + "/health")
        .env("LOCAL_LLM_MODEL", "integration-model")
        .env("JARVIS_ARCHIVE_PATH", &archive_path)
        .env("JARVIS_EMBEDDING_BASE_URL", embedding_server.uri() + "/v1")
        .env("JARVIS_EMBEDDING_MODEL", "integration-embedding-model")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("Jarvis binary starts");

    let mut stdin = child.stdin.take().expect("child stdin is piped");
    stdin
        .write_all(b"/help\n/reset\n/exit\n")
        .await
        .expect("workflow commands reach the child");
    drop(stdin);

    let output = tokio::time::timeout(Duration::from_secs(30), child.wait_with_output())
        .await
        .expect("Jarvis command workflow finishes within its bound")
        .expect("Jarvis child process exits");
    assert!(
        output.status.success(),
        "Jarvis failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Enter a message"),
        "startup guide: {stdout}"
    );
    assert!(stdout.contains("Commands:"), "help output: {stdout}");
    assert!(
        stdout.contains("Conversation context reset."),
        "reset output: {stdout}"
    );

    let requests = server
        .received_requests()
        .await
        .expect("local mock recorded requests");
    assert_eq!(
        requests
            .iter()
            .filter(|request| {
                request.method.as_str() == "GET" && request.url.path() == "/health"
            })
            .count(),
        1,
        "startup performs one local health check"
    );
    // The start-up cache warm-up (fast-memory 13) may reach the server before
    // `/exit`: it asks for one token and is no answer. Nothing else may.
    let completions: Vec<serde_json::Value> = requests
        .iter()
        .filter(|request| request.method.as_str() == "POST")
        // Loading or saving what the server has read asks the model nothing.
        .filter(|request| !request.url.path().starts_with("/slots/"))
        .map(|request| serde_json::from_slice(&request.body).expect("a JSON request body"))
        .collect();
    let (warmups, answers): (Vec<_>, Vec<_>) = completions
        .iter()
        .partition(|body| body["max_tokens"] == serde_json::json!(1));
    assert!(warmups.len() <= 1, "at most the one start-up warm-up");
    assert!(
        answers.is_empty(),
        "help/reset/exit must not request a model answer: {answers:?}"
    );

    let connection = rusqlite::Connection::open(&archive_path).expect("temporary archive opens");
    let session_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
        .expect("session rows are queryable");
    assert_eq!(
        session_count, 2,
        "startup and reset each create one session"
    );
}

#[tokio::test]
async fn binary_erases_at_startup_what_was_marked_deleted_before_it_stopped() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let embedding_server = MockServer::start().await;
    let directory = tempfile::tempdir().expect("temporary integration directory opens");
    let archive_path = directory.path().join("archive.sqlite3");
    let start_and_exit = || async {
        let mut child = Command::new(env!("CARGO_BIN_EXE_jarvis"))
            .env_clear()
            .current_dir(directory.path())
            .env("LOCAL_LLM_BASE_URL", server.uri() + "/v1")
            .env("LOCAL_LLM_HEALTH_URL", server.uri() + "/health")
            .env("LOCAL_LLM_MODEL", "integration-model")
            .env("JARVIS_ARCHIVE_PATH", &archive_path)
            .env("JARVIS_EMBEDDING_BASE_URL", embedding_server.uri() + "/v1")
            .env("JARVIS_EMBEDDING_MODEL", "integration-embedding-model")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("Jarvis binary starts");
        let mut stdin = child.stdin.take().expect("child stdin is piped");
        stdin
            .write_all(b"/exit\n")
            .await
            .expect("the exit command reaches the child");
        drop(stdin);
        let output = tokio::time::timeout(Duration::from_secs(30), child.wait_with_output())
            .await
            .expect("Jarvis exits within its bound")
            .expect("Jarvis child process exits");
        assert!(
            output.status.success(),
            "Jarvis failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    };

    start_and_exit().await;
    rusqlite::Connection::open(&archive_path)
        .expect("temporary archive opens")
        .execute_batch(
            "INSERT INTO turns (session_id, created_at_unix_ms, user_text, outcome)
                 VALUES (1, 1, 'something said', 'prompt_failed');
             UPDATE sessions SET deleted_at_unix_ms = 2 WHERE id = 1;",
        )
        .expect("a conversation is marked as deleted");
    start_and_exit().await;

    let left: (i64, i64) = rusqlite::Connection::open(&archive_path)
        .expect("temporary archive opens")
        .query_row(
            "SELECT (SELECT COUNT(*) FROM turns),
                    (SELECT COUNT(*) FROM sessions WHERE deleted_at_unix_ms IS NOT NULL)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("the archive is queryable");
    assert_eq!(left, (0, 0), "the marked conversation is erased");
}
