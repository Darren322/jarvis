use std::time::Duration;

use tempfile::TempDir;

use super::AVERAGED_ANSWERS;
use crate::storage::{
    AnswerAverages, AnswerPeriod, ArchiveOutcome, Average, ConversationArchive, FirstSounds,
    MemoryEligibility, ModelStageReport, SavedReport, ToolOutcome, ToolReport, TurnId, TurnKind,
    TurnReport, TurnReportsRepository,
};

struct Fixture {
    _directory: TempDir,
    archive: ConversationArchive,
    reports: TurnReportsRepository,
}

impl Fixture {
    async fn open() -> Self {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
            .await
            .expect("archive opens");
        let reports = archive.turn_reports_repository();
        Self {
            _directory: directory,
            archive,
            reports,
        }
    }

    async fn save(&self, outcome: ArchiveOutcome, report: Option<TurnReport>) -> TurnId {
        self.archive
            .append_turn(
                "What time is it?",
                outcome,
                MemoryEligibility::ArchiveOnly,
                &[],
                report,
            )
            .await
            .expect("turn is archived")
            .turn_id
    }

    async fn answered(&self, report: TurnReport) -> TurnId {
        self.save(completed(), Some(report)).await
    }

    async fn latest(&self) -> Option<SavedReport> {
        self.reports
            .latest_answer()
            .await
            .expect("the latest answer is read")
    }

    async fn first_audio(&self, turn: TurnId, first_audio: Duration) {
        self.reports
            .set_first_audio(turn, first_audio)
            .await
            .expect("first audio is written");
    }

    /// An answered prompt archived at `at`, its first sound after `sound` ms.
    async fn heard_at(&self, at: i64, sound: u64) -> TurnId {
        let turn = self.answered(bare(TurnKind::Prompt)).await;
        self.first_audio(turn, ms(sound)).await;
        self.archived_at(turn, at).await;
        turn
    }

    async fn archived_at(&self, turn: TurnId, at: i64) {
        self.reports
            .connection
            .call(move |connection| {
                connection.execute(
                    "UPDATE turns SET created_at_unix_ms = ?2 WHERE id = ?1",
                    [turn.0, at],
                )
            })
            .await
            .expect("the time is set");
    }

    async fn first_sounds(&self) -> Option<FirstSounds> {
        self.reports
            .first_sounds(TODAY)
            .await
            .expect("the first sounds are read")
    }

    async fn averages(&self) -> AnswerAverages {
        self.reports
            .answer_averages()
            .await
            .expect("the averages are read")
    }
}

fn completed() -> ArchiveOutcome {
    ArchiveOutcome::Completed("It is noon.".to_owned())
}

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

/// A report with nothing observed beyond what every run has.
fn bare(kind: TurnKind) -> TurnReport {
    TurnReport {
        kind,
        total: ms(1_000),
        searched_memory: false,
        tool: None,
        stages: Vec::new(),
    }
}

fn unobserved_stage() -> ModelStageReport {
    ModelStageReport {
        elapsed: None,
        first_text: None,
        input_tokens: None,
        cached_input_tokens: None,
        output_tokens: None,
    }
}

#[tokio::test]
async fn an_answer_reads_back_as_it_was_saved() {
    let fixture = Fixture::open().await;
    let report = TurnReport {
        kind: TurnKind::Prompt,
        total: ms(2_500),
        searched_memory: true,
        tool: Some(ToolReport {
            name: "current_time".to_owned(),
            outcome: ToolOutcome::Success,
            elapsed: Some(ms(12)),
        }),
        stages: vec![
            ModelStageReport {
                elapsed: Some(ms(900)),
                first_text: None,
                input_tokens: Some(1_200),
                cached_input_tokens: Some(1_100),
                output_tokens: Some(20),
            },
            ModelStageReport {
                elapsed: Some(ms(1_400)),
                first_text: Some(ms(300)),
                input_tokens: Some(1_250),
                cached_input_tokens: Some(1_200),
                output_tokens: Some(30),
            },
        ],
    };

    let turn = fixture.answered(report.clone()).await;

    let saved = fixture.latest().await.expect("a report");
    assert_eq!(
        saved,
        SavedReport {
            turn_id: turn,
            // Its value has its own test.
            created_at_unix_ms: saved.created_at_unix_ms,
            report,
            first_audio: None,
        }
    );
}

#[tokio::test]
async fn what_was_not_observed_reads_back_as_unobserved_and_an_observed_zero_as_zero() {
    let fixture = Fixture::open().await;
    let tool = |elapsed| {
        Some(ToolReport {
            name: "current_time".to_owned(),
            outcome: ToolOutcome::Incomplete,
            elapsed,
        })
    };
    let zero_stage = ModelStageReport {
        elapsed: Some(Duration::ZERO),
        first_text: Some(Duration::ZERO),
        input_tokens: Some(0),
        cached_input_tokens: Some(0),
        output_tokens: Some(0),
    };
    let cases = [
        bare(TurnKind::Prompt),
        TurnReport {
            tool: tool(None),
            stages: vec![unobserved_stage()],
            ..bare(TurnKind::Prompt)
        },
        TurnReport {
            total: Duration::ZERO,
            tool: tool(Some(Duration::ZERO)),
            stages: vec![zero_stage],
            ..bare(TurnKind::Prompt)
        },
    ];
    for report in cases {
        fixture.answered(report.clone()).await;
        let saved = fixture.latest().await.expect("a report");
        assert_eq!(saved.report, report);
        assert_eq!(saved.first_audio, None);
    }
}

#[tokio::test]
async fn every_tool_outcome_reads_back() {
    let fixture = Fixture::open().await;
    for outcome in [
        ToolOutcome::Incomplete,
        ToolOutcome::Success,
        ToolOutcome::Error,
        ToolOutcome::Refused,
        ToolOutcome::Skipped,
    ] {
        fixture
            .answered(TurnReport {
                tool: Some(ToolReport {
                    name: "set_timer".to_owned(),
                    outcome,
                    elapsed: None,
                }),
                ..bare(TurnKind::Prompt)
            })
            .await;
        let saved = fixture.latest().await.expect("a report");
        assert_eq!(saved.report.tool.map(|tool| tool.outcome), Some(outcome));
    }
}

#[tokio::test]
async fn the_latest_answer_is_the_newest_completed_prompt() {
    let fixture = Fixture::open().await;
    assert_eq!(fixture.latest().await, None);
    // A turn without a report, a reminder and a failed prompt are no answers.
    fixture.save(completed(), None).await;
    fixture.answered(bare(TurnKind::Reminder)).await;
    for outcome in [
        ArchiveOutcome::PromptFailed,
        ArchiveOutcome::TimedOut,
        ArchiveOutcome::InvalidResponse,
    ] {
        fixture.save(outcome, Some(bare(TurnKind::Prompt))).await;
    }
    assert_eq!(fixture.latest().await, None);

    let answered = fixture.answered(bare(TurnKind::Prompt)).await;
    fixture.answered(bare(TurnKind::Reminder)).await;
    fixture
        .save(ArchiveOutcome::TimedOut, Some(bare(TurnKind::Prompt)))
        .await;
    fixture.save(completed(), None).await;

    assert_eq!(
        fixture.latest().await.map(|saved| saved.turn_id),
        Some(answered)
    );
}

#[tokio::test]
async fn the_latest_answer_says_when_its_turn_was_archived() {
    let fixture = Fixture::open().await;
    fixture.answered(bare(TurnKind::Prompt)).await;
    fixture
        .reports
        .connection
        .call(|connection| connection.execute("UPDATE turns SET created_at_unix_ms = 1234567", []))
        .await
        .expect("the time is set");

    let saved = fixture.latest().await.expect("a report");

    assert_eq!(saved.created_at_unix_ms, 1_234_567);
}

#[tokio::test]
async fn a_turn_and_its_report_are_saved_together_or_not_at_all() {
    // Each table of the report failing in turn, after the turn is already inserted.
    for table in ["turn_reports", "turn_report_stages"] {
        let fixture = Fixture::open().await;
        let fail = format!(
            "CREATE TRIGGER refuse BEFORE INSERT ON {table}
             BEGIN SELECT RAISE(ABORT, 'the disk is full'); END;"
        );
        fixture
            .reports
            .connection
            .call(move |connection| connection.execute_batch(&fail))
            .await
            .expect("the trigger is added");

        let saved = fixture
            .archive
            .append_turn(
                "My cat is called Miso.",
                completed(),
                MemoryEligibility::Eligible,
                &[],
                Some(TurnReport {
                    stages: vec![unobserved_stage()],
                    ..bare(TurnKind::Prompt)
                }),
            )
            .await;

        assert!(saved.is_err(), "{table}");
        let rows: i64 = fixture
            .reports
            .connection
            .call(|connection| {
                connection.query_row(
                    "SELECT (SELECT COUNT(*) FROM turns)
                          + (SELECT COUNT(*) FROM sources)
                          + (SELECT COUNT(*) FROM memories)
                          + (SELECT COUNT(*) FROM turn_reports)
                          + (SELECT COUNT(*) FROM turn_report_stages)",
                    [],
                    |row| row.get(0),
                )
            })
            .await
            .expect("rows are counted");
        assert_eq!(rows, 0, "{table}");
    }
}

#[tokio::test]
async fn a_number_too_large_for_sqlite_is_saved_as_its_largest_and_keeps_the_turn() {
    let largest = i64::MAX.unsigned_abs();
    // (given, read back)
    let cases = [
        (largest - 1, largest - 1),
        (largest, largest),
        (largest + 1, largest),
        (u64::MAX, largest),
    ];
    let fixture = Fixture::open().await;
    for (given, read) in cases {
        let stage = |tokens| ModelStageReport {
            input_tokens: Some(tokens),
            cached_input_tokens: Some(tokens),
            output_tokens: Some(tokens),
            ..unobserved_stage()
        };
        fixture
            .answered(TurnReport {
                stages: vec![stage(given)],
                ..bare(TurnKind::Prompt)
            })
            .await;
        let saved = fixture.latest().await.expect("a report");
        assert_eq!(saved.report.stages, [stage(read)], "{given} tokens");
    }

    let report = |duration| TurnReport {
        total: duration,
        tool: Some(ToolReport {
            name: "current_time".to_owned(),
            outcome: ToolOutcome::Success,
            elapsed: Some(duration),
        }),
        stages: vec![ModelStageReport {
            elapsed: Some(duration),
            first_text: Some(duration),
            ..unobserved_stage()
        }],
        ..bare(TurnKind::Prompt)
    };
    fixture.answered(report(Duration::MAX)).await;
    let saved = fixture.latest().await.expect("a report");
    assert_eq!(saved.report, report(ms(largest)));
}

#[tokio::test]
async fn first_audio_is_written_once() {
    let fixture = Fixture::open().await;
    let report = TurnReport {
        stages: vec![unobserved_stage()],
        ..bare(TurnKind::Prompt)
    };
    // An observed zero is a value too, so it is not overwritten either.
    for first in [Duration::ZERO, ms(700)] {
        let turn = fixture.answered(report.clone()).await;
        fixture.first_audio(turn, first).await;
        fixture.first_audio(turn, ms(9_000)).await;

        let saved = fixture.latest().await.expect("a report");
        assert_eq!(
            saved,
            SavedReport {
                turn_id: turn,
                created_at_unix_ms: saved.created_at_unix_ms,
                report: report.clone(),
                first_audio: Some(first),
            }
        );
    }
}

#[tokio::test]
async fn first_audio_for_a_turn_without_a_report_changes_nothing() {
    let fixture = Fixture::open().await;
    let reported = fixture.answered(bare(TurnKind::Prompt)).await;
    let unreported = fixture.save(completed(), None).await;
    let before = fixture.latest().await;

    fixture.first_audio(unreported, ms(700)).await;
    fixture.first_audio(TurnId(unreported.0 + 1), ms(700)).await;

    assert_eq!(fixture.latest().await, before);
    assert_eq!(before.map(|saved| saved.turn_id), Some(reported));
}

fn average(milliseconds: u64, counted: u32) -> Option<Average> {
    Some(Average {
        mean: ms(milliseconds),
        counted,
    })
}

/// An answer whose last stage gave its first text after `first_text` ms.
fn answer(total: u64, first_text: Option<u64>) -> TurnReport {
    TurnReport {
        total: ms(total),
        stages: vec![ModelStageReport {
            first_text: first_text.map(ms),
            ..unobserved_stage()
        }],
        ..bare(TurnKind::Prompt)
    }
}

/// Newer turns that are not answered prompts, so they take none of the places.
async fn save_turns_that_are_no_answers(fixture: &Fixture) {
    let reminder = fixture
        .answered(TurnReport {
            kind: TurnKind::Reminder,
            ..answer(900_000, Some(900_000))
        })
        .await;
    fixture.first_audio(reminder, ms(900_000)).await;
    let failed = fixture
        .save(
            ArchiveOutcome::PromptFailed,
            Some(answer(900_000, Some(900_000))),
        )
        .await;
    fixture.first_audio(failed, ms(900_000)).await;
    fixture.save(completed(), None).await;
}

#[tokio::test]
async fn with_no_answer_there_is_no_average() {
    let none = AnswerAverages {
        total: None,
        first_text: None,
        first_audio: None,
    };
    let fixture = Fixture::open().await;
    assert_eq!(fixture.averages().await, none);
    save_turns_that_are_no_answers(&fixture).await;
    assert_eq!(fixture.averages().await, none);
}

#[tokio::test]
async fn the_averages_cover_the_newest_50_answered_prompts() {
    assert_eq!(AVERAGED_ANSWERS, 50);
    // The oldest answer is far slower than the rest, so the mean shows whether it
    // is still counted: (51,000 + 49 * 1,000) / 50 = 2,000.
    // (answers, mean, counted)
    let cases = [(1, 51_000, 1), (50, 2_000, 50), (51, 1_000, 50)];
    for (answers, mean, counted) in cases {
        let fixture = Fixture::open().await;
        for number in 0..answers {
            let time = if number == 0 { 51_000 } else { 1_000 };
            let turn = fixture.answered(answer(time, Some(time))).await;
            fixture.first_audio(turn, ms(time)).await;
        }
        save_turns_that_are_no_answers(&fixture).await;

        assert_eq!(
            fixture.averages().await,
            AnswerAverages {
                total: average(mean, counted),
                first_text: average(mean, counted),
                first_audio: average(mean, counted),
            },
            "{answers} answers"
        );
    }
}

#[tokio::test]
async fn an_unobserved_value_is_left_out_but_its_answer_keeps_its_place() {
    let fixture = Fixture::open().await;
    // The oldest answer has both values, but 50 newer ones push it out.
    let oldest = fixture.answered(answer(1_000, Some(90_000))).await;
    fixture.first_audio(oldest, ms(90_000)).await;
    fixture.answered(answer(1_000, None)).await;
    for _ in 0..49 {
        let turn = fixture.answered(answer(1_000, Some(200))).await;
        fixture.first_audio(turn, ms(500)).await;
    }

    assert_eq!(
        fixture.averages().await,
        AnswerAverages {
            total: average(1_000, 50),
            first_text: average(200, 49),
            first_audio: average(500, 49),
        }
    );
}

#[tokio::test]
async fn first_text_is_taken_from_the_stage_that_gave_the_answer() {
    let fixture = Fixture::open().await;
    let two_stages = |first: Option<u64>, last: Option<u64>| TurnReport {
        stages: [first, last]
            .map(|first_text| ModelStageReport {
                first_text: first_text.map(ms),
                ..unobserved_stage()
            })
            .to_vec(),
        ..bare(TurnKind::Prompt)
    };
    fixture.answered(two_stages(Some(100), Some(400))).await;
    fixture.answered(two_stages(None, Some(600))).await;
    // An earlier stage's text is not the answer's.
    fixture.answered(two_stages(Some(100), None)).await;
    // A run whose stages were not observed at all.
    fixture.answered(bare(TurnKind::Prompt)).await;

    let averages = fixture.averages().await;

    assert_eq!(averages.first_text, average(500, 2));
    assert_eq!(averages.total, average(1_000, 4));
    assert_eq!(averages.first_audio, None);
}

#[tokio::test]
async fn the_mean_is_rounded_to_whole_milliseconds_and_takes_the_largest_times() {
    let largest = i64::MAX.unsigned_abs();
    let cases = [
        ([ms(1), ms(2)], 2),
        ([ms(1), ms(1)], 1),
        ([Duration::MAX, Duration::MAX], largest),
    ];
    for (times, mean) in cases {
        let fixture = Fixture::open().await;
        for time in times {
            let turn = fixture
                .answered(TurnReport {
                    total: time,
                    ..bare(TurnKind::Prompt)
                })
                .await;
            fixture.first_audio(turn, time).await;
        }

        let averages = fixture.averages().await;

        assert_eq!(averages.total, average(mean, 2), "{times:?}");
        assert_eq!(averages.first_audio, average(mean, 2), "{times:?}");
    }
}

/// Where today starts in the tests of the first sound.
const TODAY: i64 = 1_000_000;

fn sounds(mean: u64, counted: u32, last: u64, period: AnswerPeriod) -> Option<FirstSounds> {
    Some(FirstSounds {
        average: Average {
            mean: ms(mean),
            counted,
        },
        last: ms(last),
        period,
    })
}

#[tokio::test]
async fn todays_first_sounds_start_with_the_first_millisecond_of_the_day() {
    let fixture = Fixture::open().await;
    fixture.heard_at(TODAY - 1, 9_000).await;
    assert_eq!(
        fixture.first_sounds().await,
        sounds(9_000, 1, 9_000, AnswerPeriod::Latest)
    );

    fixture.heard_at(TODAY, 2_000).await;
    assert_eq!(
        fixture.first_sounds().await,
        sounds(2_000, 1, 2_000, AnswerPeriod::Today)
    );

    fixture.heard_at(TODAY + 1, 3_000).await;
    assert_eq!(
        fixture.first_sounds().await,
        sounds(2_500, 2, 3_000, AnswerPeriod::Today)
    );
}

#[tokio::test]
async fn only_an_answer_with_a_measured_sound_and_no_search_has_a_first_sound() {
    let fixture = Fixture::open().await;
    assert_eq!(fixture.first_sounds().await, None);

    // No report, no sound, the filler line's sound, a reminder and a failed prompt.
    fixture.save(completed(), None).await;
    fixture.answered(bare(TurnKind::Prompt)).await;
    let searched = fixture
        .answered(TurnReport {
            searched_memory: true,
            ..bare(TurnKind::Prompt)
        })
        .await;
    fixture.first_audio(searched, ms(900)).await;
    let reminder = fixture.answered(bare(TurnKind::Reminder)).await;
    fixture.first_audio(reminder, ms(900)).await;
    let failed = fixture
        .save(ArchiveOutcome::PromptFailed, Some(bare(TurnKind::Prompt)))
        .await;
    fixture.first_audio(failed, ms(900)).await;
    for turn in [searched, reminder, failed] {
        fixture.archived_at(turn, TODAY).await;
    }
    assert_eq!(fixture.first_sounds().await, None);

    // Answers without a measured sound today do not hide the older ones.
    fixture.heard_at(TODAY - 1, 4_000).await;
    let unheard = fixture.answered(bare(TurnKind::Prompt)).await;
    fixture.archived_at(unheard, TODAY).await;
    assert_eq!(
        fixture.first_sounds().await,
        sounds(4_000, 1, 4_000, AnswerPeriod::Latest)
    );
}

#[tokio::test]
async fn without_an_answer_today_the_first_sounds_cover_the_newest_50() {
    // The oldest answer is far slower than the rest, so the mean shows whether it
    // is still counted: (51,000 + 49 * 1,000) / 50 = 2,000.
    // (answers, mean, counted, last)
    let cases = [
        (1, 51_000, 1, 51_000),
        (50, 2_000, 50, 1_000),
        (51, 1_000, 50, 1_000),
    ];
    for (answers, mean, counted, last) in cases {
        let fixture = Fixture::open().await;
        for number in 0..answers {
            let sound = if number == 0 { 51_000 } else { 1_000 };
            fixture.heard_at(TODAY - 1, sound).await;
        }

        assert_eq!(
            fixture.first_sounds().await,
            sounds(mean, counted, last, AnswerPeriod::Latest),
            "{answers} answers"
        );
    }
}

#[tokio::test]
async fn todays_first_sounds_cover_every_answer_of_the_day() {
    let fixture = Fixture::open().await;
    for _ in 0..=AVERAGED_ANSWERS {
        fixture.heard_at(TODAY, 1_000).await;
    }

    assert_eq!(
        fixture.first_sounds().await,
        sounds(1_000, 51, 1_000, AnswerPeriod::Today)
    );
}
