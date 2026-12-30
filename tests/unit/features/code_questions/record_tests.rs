use rig_core::completion::Usage;

use super::RunRecord;
use crate::storage::{CodeRunReport, CodeRunTokens};

fn usage(input_tokens: u64, output_tokens: u64) -> Usage {
    let mut usage = Usage::new();
    usage.input_tokens = input_tokens;
    usage.output_tokens = output_tokens;
    usage
}

#[test]
fn a_question_that_sent_nothing_says_so() {
    let record = RunRecord::new("small");

    assert!(!record.sent_anything());
    assert_eq!(
        record.summary(),
        "small: 0 steps, tokens unavailable, published code not read. Files read: none."
    );
}

#[test]
fn the_summary_names_the_model_steps_tokens_revision_and_files() {
    let record = RunRecord::new("small");
    record.published("abc1234", "2026-11-21");
    record.step();
    record.usage(usage(100, 5));
    record.matched_file("src/b.rs");
    record.step();
    record.usage(usage(200, 30));
    record.read_file("src/b.rs");
    record.read_file("src/a.rs");
    record.read_file("src/b.rs");

    assert!(record.sent_anything());
    assert_eq!(
        record.summary(),
        "small: 2 steps, 300 tokens in and 35 out, published code abc1234 of 2026-11-21. \
         Files read: src/a.rs, src/b.rs. Lines found in: src/b.rs."
    );
}

#[test]
fn a_total_with_a_request_that_reported_no_tokens_is_not_given() {
    let record = RunRecord::new("small");
    record.step();
    record.usage(usage(100, 5));
    record.step();
    record.usage(Usage::new());

    assert!(record.summary().contains("2 steps, tokens unavailable,"));
}

#[test]
fn a_file_name_cannot_move_the_cursor() {
    let record = RunRecord::new("small");
    record.read_file("a\n\u{1b}[2J.rs");

    assert!(record.summary().ends_with("Files read: a??[2J.rs."));
}

/// Observability 02: what is kept of a question, by the same token rule as the
/// summary.
#[test]
fn the_report_holds_the_model_requests_files_time_and_tokens_only_when_all_counted() {
    let record = RunRecord::new("deepseek");
    record.step();
    record.usage(usage(100, 10));
    record.read_file("src/b.rs");
    record.read_file("src/a.rs");
    record.read_file("src/b.rs");
    record.matched_file("src/only_lines.rs");
    let elapsed = std::time::Duration::from_secs(3);

    assert_eq!(
        record.report(elapsed),
        CodeRunReport {
            model: "deepseek".to_owned(),
            requests: 1,
            tokens: Some(CodeRunTokens {
                input: 100,
                output: 10,
            }),
            files: vec!["src/a.rs".to_owned(), "src/b.rs".to_owned()],
            elapsed,
        }
    );

    record.step();

    let report = record.report(elapsed);
    assert_eq!((report.requests, report.tokens), (2, None));
}
