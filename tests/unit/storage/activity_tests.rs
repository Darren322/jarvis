use std::time::Duration;

use tempfile::TempDir;

use crate::storage::{
    Activity, ActivityRepository, ArchiveOutcome, CodeRunReport, CodeRunTokens,
    ConversationArchive, Ending, MemoryEligibility, ModelStageReport, PastAnswer, PastAnswerId,
    PastRun, TodayAnswers, ToolOutcome, ToolReport, TurnId, TurnKind, TurnReport,
};

struct Fixture {
    _directory: TempDir,
    archive: ConversationArchive,
    activity: ActivityRepository,
}

impl Fixture {
    async fn open() -> Self {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
            .await
            .expect("archive opens");
        let activity = archive.activity_repository();
        Self {
            _directory: directory,
            archive,
            activity,
        }
    }

    async fn turn(
        &self,
        asked: &str,
        outcome: ArchiveOutcome,
        eligibility: MemoryEligibility,
        report: Option<TurnReport>,
    ) -> TurnId {
        self.archive
            .append_turn(asked, outcome, eligibility, &[], report)
            .await
            .expect("turn is archived")
            .turn_id
    }

    async fn answered(&self, asked: &str) -> TurnId {
        self.turn(
            asked,
            completed(),
            MemoryEligibility::ArchiveOnly,
            Some(report(TurnKind::Prompt, 1_000)),
        )
        .await
    }

    async fn code(&self, outcome: ArchiveOutcome, run: CodeRunReport) -> TurnId {
        self.archive
            .append_code_turn("How do your timers work?", outcome, run)
            .await
            .expect("turn is archived")
            .turn_id
    }

    /// Sets when a turn, or with `None` the stopped run, was saved.
    async fn saved_at(&self, turn: Option<TurnId>, at: i64) {
        self.activity
            .connection
            .call(move |connection| match turn {
                Some(turn) => connection.execute(
                    "UPDATE turns SET created_at_unix_ms = ?2 WHERE id = ?1",
                    [turn.0, at],
                ),
                None => connection.execute(
                    "UPDATE code_runs SET created_at_unix_ms = ?1 WHERE turn_id IS NULL",
                    [at],
                ),
            })
            .await
            .expect("the time is set");
    }

    async fn read(&self) -> Activity {
        self.activity
            .activity(0, 20)
            .await
            .expect("the activity is read")
    }
}

fn completed() -> ArchiveOutcome {
    ArchiveOutcome::Completed("It is noon.".to_owned())
}

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

fn report(kind: TurnKind, total: u64) -> TurnReport {
    TurnReport {
        kind,
        total: ms(total),
        searched_memory: false,
        tool: None,
        stages: Vec::new(),
    }
}

fn code_run() -> CodeRunReport {
    CodeRunReport {
        model: "deepseek".to_owned(),
        requests: 6,
        tokens: Some(CodeRunTokens {
            input: 45_185,
            output: 1_053,
        }),
        files: vec!["src/a.rs".to_owned(), "src/b.rs".to_owned()],
        elapsed: ms(21_000),
    }
}

fn words(answer: &PastAnswer) -> (Option<&str>, Option<&str>) {
    (answer.asked.as_deref(), answer.replied.as_deref())
}

#[tokio::test]
async fn an_answer_comes_with_its_words_stages_tool_and_first_audio() {
    let fixture = Fixture::open().await;
    let saved = TurnReport {
        tool: Some(ToolReport {
            name: "current_time".to_owned(),
            outcome: ToolOutcome::Success,
            elapsed: Some(ms(12)),
        }),
        stages: vec![ModelStageReport {
            elapsed: Some(ms(900)),
            first_text: None,
            input_tokens: None,
            cached_input_tokens: None,
            output_tokens: None,
        }],
        ..report(TurnKind::Prompt, 2_500)
    };
    let turn = fixture
        .turn(
            "What time is it?",
            completed(),
            MemoryEligibility::Eligible,
            Some(saved.clone()),
        )
        .await;
    fixture
        .archive
        .turn_reports_repository()
        .set_first_audio(turn, ms(3_000))
        .await
        .expect("first audio is written");

    let [answer] = &fixture.read().await.newest[..] else {
        panic!("one answer");
    };

    assert_eq!(answer.id, PastAnswerId::Turn(turn));
    assert_eq!(answer.ending, Ending::Answered);
    assert_eq!(
        words(answer),
        (Some("What time is it?"), Some("It is noon."))
    );
    assert_eq!(
        answer.run,
        PastRun::Home {
            report: saved,
            first_audio: Some(ms(3_000)),
        }
    );
}

#[tokio::test]
async fn a_reminders_prompt_and_a_failed_answers_reply_are_not_read() {
    let fixture = Fixture::open().await;
    fixture
        .turn(
            "My timer has just ended. Tell me.",
            completed(),
            MemoryEligibility::ArchiveOnly,
            Some(report(TurnKind::Reminder, 500)),
        )
        .await;
    fixture
        .turn(
            "Are you there?",
            ArchiveOutcome::TimedOut,
            MemoryEligibility::ArchiveOnly,
            Some(report(TurnKind::Prompt, 60_000)),
        )
        .await;

    let newest = fixture.read().await.newest;

    assert_eq!(words(&newest[0]), (Some("Are you there?"), None));
    assert_eq!(newest[0].ending, Ending::Failed);
    assert_eq!(words(&newest[1]), (None, Some("It is noon.")));
    assert_eq!(newest[1].ending, Ending::Answered);
}

#[tokio::test]
async fn the_words_of_a_forgotten_conversation_are_not_read() {
    let fixture = Fixture::open().await;
    let receipt = fixture
        .archive
        .append_turn(
            "My PIN is 4321.",
            completed(),
            MemoryEligibility::Eligible,
            &[],
            Some(report(TurnKind::Prompt, 1_000)),
        )
        .await
        .expect("turn is archived");
    let kept = fixture.answered("What time is it?").await;
    let source = receipt.source_id.expect("it is a memory");
    fixture
        .archive
        .memory_repository()
        .forget_source(source)
        .await
        .expect("it is forgotten");

    let newest = fixture.read().await.newest;

    assert_eq!(newest[0].id, PastAnswerId::Turn(kept));
    assert_eq!(words(&newest[0]).0, Some("What time is it?"));
    // The answer is still listed, with its times.
    assert_eq!(newest[1].id, PastAnswerId::Turn(receipt.turn_id));
    assert_eq!(words(&newest[1]), (None, None));
}

#[tokio::test]
async fn a_code_question_is_read_with_what_it_sent_however_it_ended() {
    let fixture = Fixture::open().await;
    let hello = fixture.answered("Hello.").await;
    let answered = fixture.code(completed(), code_run()).await;
    let failed = fixture
        .code(
            ArchiveOutcome::PromptFailed,
            CodeRunReport {
                tokens: None,
                files: Vec::new(),
                ..code_run()
            },
        )
        .await;
    fixture
        .archive
        .save_stopped_code_run(code_run())
        .await
        .expect("the run is saved");
    // It has no turn, so only the time it was saved puts it first.
    fixture.saved_at(Some(hello), 0).await;
    fixture.saved_at(Some(answered), 1_000).await;
    fixture.saved_at(Some(failed), 2_000).await;
    fixture.saved_at(None, i64::MAX).await;

    let newest = fixture.read().await.newest;

    let PastAnswerId::Unarchived(_) = newest[0].id else {
        panic!("a stopped question has no turn: {:?}", newest[0]);
    };
    assert_eq!(newest[0].ending, Ending::Stopped);
    assert_eq!(words(&newest[0]), (None, None));
    assert_eq!(newest[0].run, PastRun::Cloud(Some(code_run())));
    assert_eq!(newest[1].id, PastAnswerId::Turn(failed));
    assert_eq!(newest[1].ending, Ending::Failed);
    assert_eq!(words(&newest[1]), (Some("How do your timers work?"), None));
    assert_eq!(
        newest[1].run,
        PastRun::Cloud(Some(CodeRunReport {
            tokens: None,
            files: Vec::new(),
            ..code_run()
        }))
    );
    assert_eq!(newest[2].id, PastAnswerId::Turn(answered));
    assert_eq!(newest[2].ending, Ending::Answered);
    assert_eq!(newest[2].run, PastRun::Cloud(Some(code_run())));
}

/// A turn without a report was either cut off, or is older than the reports.
#[tokio::test]
async fn a_cut_off_turn_is_read_as_stopped_and_one_older_than_the_reports_not_at_all() {
    let fixture = Fixture::open().await;
    let cut_off = || {
        fixture.turn(
            "Tell me a story.",
            ArchiveOutcome::PromptFailed,
            MemoryEligibility::ArchiveOnly,
            None,
        )
    };
    cut_off().await;
    fixture.answered("Hello.").await;
    let later = cut_off().await;

    let newest = fixture.read().await.newest;

    assert_eq!(newest.len(), 2);
    assert_eq!(newest[0].id, PastAnswerId::Turn(later));
    assert_eq!(newest[0].ending, Ending::Stopped);
    assert_eq!(newest[0].run, PastRun::CutOff);
    assert_eq!(words(&newest[0]), (Some("Tell me a story."), None));
}

#[tokio::test]
async fn the_newest_are_read_by_the_time_they_were_saved_up_to_the_limit() {
    let fixture = Fixture::open().await;
    let older = fixture.answered("one").await;
    fixture
        .archive
        .save_stopped_code_run(code_run())
        .await
        .expect("the run is saved");
    let newer = fixture.answered("two").await;
    fixture.saved_at(Some(older), 1_000).await;
    fixture.saved_at(None, 2_000).await;
    fixture.saved_at(Some(newer), 3_000).await;

    let read = async |limit| {
        fixture
            .activity
            .activity(0, limit)
            .await
            .expect("the activity is read")
            .newest
            .into_iter()
            .map(|answer| answer.at_unix_ms)
            .collect::<Vec<_>>()
    };

    assert_eq!(read(3).await, [3_000, 2_000, 1_000]);
    assert_eq!(read(2).await, [3_000, 2_000]);
}

#[tokio::test]
async fn today_counts_every_answer_from_its_start_and_averages_the_answered_questions() {
    let fixture = Fixture::open().await;
    let today = 10_000;
    let cases = [
        // (kind, outcome, total, saved at)
        (TurnKind::Prompt, completed(), 90_000, today - 1),
        (TurnKind::Prompt, completed(), 1_000, today),
        (TurnKind::Prompt, completed(), 2_001, today + 1),
        (
            TurnKind::Prompt,
            ArchiveOutcome::PromptFailed,
            60_000,
            today + 2,
        ),
        (TurnKind::Reminder, completed(), 50_000, today + 3),
    ];
    for (kind, outcome, total, at) in cases {
        let turn = fixture
            .turn(
                "Hello.",
                outcome,
                MemoryEligibility::ArchiveOnly,
                Some(report(kind, total)),
            )
            .await;
        fixture.saved_at(Some(turn), at).await;
    }
    // A code question and a stopped one count as answers, not in the average.
    let code = fixture.code(ArchiveOutcome::TimedOut, code_run()).await;
    fixture.saved_at(Some(code), today + 4).await;
    fixture
        .archive
        .save_stopped_code_run(code_run())
        .await
        .expect("the run is saved");
    fixture.saved_at(None, today + 5).await;

    let activity = fixture
        .activity
        .activity(today, 1)
        .await
        .expect("the activity is read");

    assert_eq!(
        activity.today,
        TodayAnswers {
            answers: 6,
            failed: 2,
            average: Some(ms(1_501)),
        }
    );
}

#[tokio::test]
async fn with_no_turn_there_is_nothing_and_no_average() {
    let fixture = Fixture::open().await;

    assert_eq!(
        fixture.read().await,
        Activity {
            today: TodayAnswers {
                answers: 0,
                failed: 0,
                average: None,
            },
            newest: Vec::new(),
        }
    );
}
