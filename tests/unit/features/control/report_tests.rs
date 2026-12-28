use std::time::Duration;

use jiff::tz::{self, TimeZone};
use tempfile::TempDir;

use super::{report_lines, show_report};
use crate::features::{control::Notice, conversation::ConversationSession};
use crate::storage::{
    AnswerAverages, ArchiveOutcome, Average, ConversationArchive, MemoryEligibility,
    ModelStageReport, SavedReport, ToolOutcome, ToolReport, TurnId, TurnKind, TurnReport,
};

/// 2026-12-28 14:05:30 UTC.
const ANSWERED_AT_UNIX_MS: i64 = 1_798_466_730_000;

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

fn stage(first_text: Option<u64>, tokens: Option<[u64; 3]>) -> ModelStageReport {
    ModelStageReport {
        elapsed: None,
        first_text: first_text.map(ms),
        input_tokens: tokens.map(|[input, _, _]| input),
        cached_input_tokens: tokens.map(|[_, cached, _]| cached),
        output_tokens: tokens.map(|[_, _, output]| output),
    }
}

/// A two-call tool run with everything observed.
fn saved() -> SavedReport {
    SavedReport {
        turn_id: TurnId(1),
        created_at_unix_ms: ANSWERED_AT_UNIX_MS,
        report: TurnReport {
            kind: TurnKind::Prompt,
            total: ms(4_213),
            searched_memory: false,
            tool: Some(ToolReport {
                name: "current_time".to_owned(),
                outcome: ToolOutcome::Success,
                elapsed: Some(ms(12)),
            }),
            stages: vec![
                stage(None, Some([1_200, 1_100, 20])),
                stage(Some(340), Some([1_250, 1_200, 30])),
            ],
        },
        first_audio: Some(ms(2_960)),
    }
}

fn average(milliseconds: u64, counted: u32) -> Option<Average> {
    Some(Average {
        mean: ms(milliseconds),
        counted,
    })
}

fn averages() -> AnswerAverages {
    AnswerAverages {
        total: average(3_840, 50),
        first_text: average(520, 42),
        first_audio: average(1_130, 40),
    }
}

fn lines(saved: &SavedReport) -> Vec<String> {
    report_lines(saved, &averages(), &TimeZone::UTC)
}

#[test]
fn a_tool_run_shows_the_last_answer_every_model_call_and_the_averages() {
    assert_eq!(
        lines(&saved()).join("\n"),
        "Last answer:
Answered: 2026-12-28 14:05
Memory searched: no
Tool: current_time, succeeded, under 0.1 s
First text: 0.3 s
First audio: 3.0 s
Total: 4.2 s
Model call 1: input tokens 1200, cached 1100, output tokens 20
Model call 2: input tokens 1250, cached 1200, output tokens 30
Averages of the last 50 answers at most:
First text: 0.5 s over 42 answers
First audio: 1.1 s over 40 answers
Total: 3.8 s over 50 answers
First audio counts from your prompt, total from the model run (after the memory search), first text from the model call that wrote the answer."
    );
}

#[test]
fn a_run_that_could_not_be_observed_says_unknown_for_what_it_lacks() {
    let mut unobserved = saved();
    unobserved.report.tool = None;
    unobserved.report.stages = Vec::new();
    unobserved.first_audio = None;
    let averages = AnswerAverages {
        total: average(4_213, 1),
        first_text: None,
        first_audio: None,
    };

    assert_eq!(
        report_lines(&unobserved, &averages, &TimeZone::UTC).join("\n"),
        "Last answer:
Answered: 2026-12-28 14:05
Memory searched: no
Tool: unknown
First text: unknown
First audio: unknown
Total: 4.2 s
Model calls: unknown
Averages of the last 50 answers at most:
First text: unknown over 0 answers
First audio: unknown over 0 answers
Total: 4.2 s over 1 answer
First audio counts from your prompt, total from the model run (after the memory search), first text from the model call that wrote the answer."
    );
}

#[test]
fn an_observed_call_without_usage_or_text_is_unknown_and_an_unused_tool_is_none() {
    let mut saved = saved();
    saved.report.tool = None;
    // An earlier call's first text is not the answer's.
    saved.report.stages = vec![stage(Some(100), None), stage(None, None)];

    let lines = lines(&saved);

    for expected in [
        "Tool: none",
        "First text: unknown",
        "Model call 1: input tokens unknown, cached unknown, output tokens unknown",
        "Model call 2: input tokens unknown, cached unknown, output tokens unknown",
    ] {
        assert!(lines.iter().any(|line| line == expected), "{expected}");
    }
}

#[test]
fn each_tool_outcome_has_plain_words() {
    let cases = [
        (ToolOutcome::Success, Some(1_250), "succeeded, 1.2 s"),
        (ToolOutcome::Error, Some(99), "failed, under 0.1 s"),
        (ToolOutcome::Error, Some(100), "failed, 0.1 s"),
        (ToolOutcome::Refused, None, "refused, time unknown"),
        (ToolOutcome::Skipped, None, "skipped, time unknown"),
        (
            ToolOutcome::Incomplete,
            None,
            "did not finish, time unknown",
        ),
    ];
    for (outcome, elapsed, words) in cases {
        let mut saved = saved();
        saved.report.tool = Some(ToolReport {
            name: "set_timer".to_owned(),
            outcome,
            elapsed: elapsed.map(ms),
        });

        assert_eq!(lines(&saved)[3], format!("Tool: set_timer, {words}"));
    }
}

#[test]
fn a_memory_search_is_said_with_what_it_means_for_first_audio() {
    let mut saved = saved();
    saved.report.searched_memory = true;

    let lines = lines(&saved);

    assert_eq!(lines[2], "Memory searched: yes");
    assert_eq!(
        lines.last().map(String::as_str),
        Some("After a memory search, first audio is usually the filler line.")
    );
}

#[test]
fn the_answer_time_is_in_the_given_zone_and_unknown_when_out_of_range() {
    let mut saved = saved();
    let ten_hours_ahead = TimeZone::fixed(tz::offset(10));
    assert_eq!(
        report_lines(&saved, &averages(), &ten_hours_ahead)[1],
        "Answered: 2026-12-29 00:05"
    );

    saved.created_at_unix_ms = i64::MAX;
    assert_eq!(lines(&saved)[1], "Answered: unknown");
}

struct Fixture {
    directory: TempDir,
    session: ConversationSession,
}

impl Fixture {
    async fn open() -> Self {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let mut session = ConversationSession::new(directory.path().join("jarvis.sqlite3"));
        session.reset().await.expect("session archive opens");
        Self { directory, session }
    }

    async fn archive(&self) -> ConversationArchive {
        ConversationArchive::open(self.directory.path().join("jarvis.sqlite3"))
            .await
            .expect("archive opens")
    }
}

#[tokio::test]
async fn without_an_archive_it_warns_once() {
    let session = ConversationSession::new("never-opened.sqlite3");

    assert_eq!(
        show_report(&session).await,
        [Notice::Warning(
            "there is no report: local memory storage is unavailable".to_owned()
        )]
    );
}

#[tokio::test]
async fn with_no_answered_prompt_it_says_so() {
    let fixture = Fixture::open().await;

    assert_eq!(
        show_report(&fixture.session).await,
        [Notice::Info("No answers have a report yet.".to_owned())]
    );
}

#[tokio::test]
async fn a_saved_answer_is_read_and_shown() {
    let fixture = Fixture::open().await;
    let archive = fixture.archive().await;
    let turn = archive
        .append_turn(
            "What time is it?",
            ArchiveOutcome::Completed("Noon.".to_owned()),
            MemoryEligibility::ArchiveOnly,
            &[],
            Some(saved().report),
        )
        .await
        .expect("turn is archived")
        .turn_id;
    archive
        .turn_reports_repository()
        .set_first_audio(turn, ms(2_960))
        .await
        .expect("first audio is written");

    let notices = show_report(&fixture.session).await;

    let lines: Vec<&str> = notices.iter().map(Notice::text).collect();
    assert!(
        notices
            .iter()
            .all(|notice| matches!(notice, Notice::Info(_)))
    );
    for expected in [
        "Tool: current_time, succeeded, under 0.1 s",
        "First audio: 3.0 s",
        "Model call 2: input tokens 1250, cached 1200, output tokens 30",
        "Total: 4.2 s over 1 answer",
    ] {
        assert!(lines.contains(&expected), "{expected}: {lines:?}");
    }
}

#[tokio::test]
async fn a_failed_read_warns_once() {
    let fixture = Fixture::open().await;
    rusqlite::Connection::open(fixture.directory.path().join("jarvis.sqlite3"))
        .expect("database opens")
        .execute_batch("ALTER TABLE turn_reports RENAME TO gone")
        .expect("the table is renamed");

    let notices = show_report(&fixture.session).await;

    let [Notice::Warning(warning)] = notices.as_slice() else {
        panic!("one warning, not {notices:?}");
    };
    assert!(
        warning.starts_with("the report could not be read: "),
        "{warning}"
    );
}
