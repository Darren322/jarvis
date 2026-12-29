use std::sync::Arc;

use rig_agent::tool::{Tool, ToolContext};
use serde_json::json;

use super::{ReadCode, SearchCode};
use crate::features::code_questions::{
    record::RunRecord, repo::PublishedRepo, tests::TestCheckout,
};

struct Tools {
    search: SearchCode,
    read: ReadCode,
    record: RunRecord,
    _checkout: TestCheckout,
}

async fn tools(files: &[(&str, &str)]) -> Tools {
    let checkout = TestCheckout::new(files);
    let snapshot = Arc::new(
        PublishedRepo::new(checkout.path().to_path_buf())
            .published()
            .await
            .expect("origin/dev is published"),
    );
    let record = RunRecord::new("small");
    Tools {
        search: SearchCode {
            snapshot: Arc::clone(&snapshot),
            record: record.clone(),
        },
        read: ReadCode {
            snapshot,
            record: record.clone(),
        },
        record,
        _checkout: checkout,
    }
}

async fn call<T: Tool>(tool: &T, args: serde_json::Value) -> Result<T::Output, T::Error> {
    let args = serde_json::from_value(args).expect("the arguments parse");
    tool.call(&mut ToolContext::default(), args).await
}

#[tokio::test]
async fn a_search_answers_with_path_line_and_text_and_notes_the_files() {
    let tools = tools(&[("src/a.rs", "one\nfn timer() {}\n"), ("b.md", "Timer\n")]).await;

    let found = call(&tools.search, json!({"words": "timer"}))
        .await
        .expect("the search runs");
    let none = call(&tools.search, json!({"words": "absent"}))
        .await
        .expect("the search runs");

    assert_eq!(found, "b.md:1: Timer\nsrc/a.rs:2: fn timer() {}\n");
    assert_eq!(none, "No lines hold those words.");
    assert!(
        tools
            .record
            .summary()
            .ends_with("Files read: none. Lines found in: b.md, src/a.rs.")
    );
}

#[tokio::test]
async fn a_search_with_more_lines_than_it_gives_says_so() {
    let tools = tools(&[("a.rs", &"hit\n".repeat(51))]).await;

    let found = call(&tools.search, json!({"words": "hit"}))
        .await
        .expect("the search runs");

    assert!(
        found.ends_with(
            "a.rs:50: hit\nMore lines match. Search for more exact words to see them.\n"
        )
    );
}

#[tokio::test]
async fn a_read_answers_with_the_lines_and_notes_the_file() {
    let tools = tools(&[("src/a.rs", "one\ntwo\nthree\n")]).await;

    let read = call(&tools.read, json!({"path": "src/a.rs", "first_line": 2}))
        .await
        .expect("the read runs");
    let past = call(&tools.read, json!({"path": "src/a.rs", "first_line": 9}))
        .await
        .expect("the read runs");

    assert_eq!(read, "src/a.rs, lines 2 to 3 of 3:\ntwo\nthree\n");
    assert_eq!(past, "The file has 3 lines.");
    assert!(tools.record.summary().ends_with("Files read: src/a.rs."));
}

#[tokio::test]
async fn a_file_too_large_to_read_whole_does_not_claim_a_total() {
    let tools = tools(&[("a.rs", &"line\n".repeat(200_000))]).await;

    let read = call(&tools.read, json!({"path": "a.rs"}))
        .await
        .expect("the read runs");

    let header = read.lines().next().expect("a header");
    assert!(
        header.ends_with("read; the rest of the file is too large:"),
        "{header}"
    );
}

#[tokio::test]
async fn a_refusal_tells_the_model_why_and_nothing_about_this_machine() {
    let tools = tools(&[("a.rs", "a\n")]).await;

    let error = call(&tools.read, json!({"path": "/etc/passwd"}))
        .await
        .expect_err("refused");
    let feedback = tools.read.map_error(error);

    assert_eq!(
        feedback.model_feedback(),
        Some("that path is not a file of the published repository")
    );
    assert!(tools.record.summary().ends_with("Files read: none."));
}

#[test]
fn an_argument_the_tools_do_not_have_is_refused() {
    assert!(
        serde_json::from_value::<<SearchCode as Tool>::Args>(
            json!({"words": "a", "revision": "HEAD"})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<<ReadCode as Tool>::Args>(
            json!({"path": "a", "revision": "HEAD"})
        )
        .is_err()
    );
}
