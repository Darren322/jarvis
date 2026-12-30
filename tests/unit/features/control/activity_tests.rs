use jiff::{civil::date, tz::TimeZone};
use orb_protocol::ToOrb;
use rig_core::serde_json::{self, Value, json};
use tokio::sync::{mpsc, watch};

use super::*;
use crate::features::panel::{PANEL_TIMEOUT, channel};
use crate::interfaces::orb::OrbHandle;
use crate::storage::{
    ArchiveOutcome, CodeRunTokens, ConversationArchive, MemoryEligibility, ModelStageReport, TurnId,
};

fn now() -> Zoned {
    date(2026, 12, 30)
        .at(14, 40, 0, 0)
        .to_zoned(TimeZone::UTC)
        .expect("the time exists")
}

fn at(month: i8, day: i8, hour: i8, minute: i8) -> i64 {
    date(2026, month, day)
        .at(hour, minute, 0, 0)
        .to_zoned(TimeZone::UTC)
        .expect("the time exists")
        .timestamp()
        .as_millisecond()
}

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

fn stage(elapsed: Option<u64>) -> ModelStageReport {
    ModelStageReport {
        elapsed: elapsed.map(ms),
        first_text: None,
        input_tokens: None,
        cached_input_tokens: None,
        output_tokens: None,
    }
}

fn tool(name: &str, outcome: ToolOutcome, elapsed: Option<u64>) -> ToolReport {
    ToolReport {
        name: name.to_owned(),
        outcome,
        elapsed: elapsed.map(ms),
    }
}

fn report(kind: TurnKind) -> TurnReport {
    TurnReport {
        kind,
        total: ms(8_727),
        searched_memory: false,
        tool: None,
        stages: Vec::new(),
    }
}

fn past(run: PastRun) -> PastAnswer {
    PastAnswer {
        id: PastAnswerId::Turn(TurnId(491)),
        at_unix_ms: at(12, 30, 14, 31),
        ending: Ending::Answered,
        asked: None,
        replied: None,
        run,
    }
}

fn home(report: TurnReport) -> PastAnswer {
    past(PastRun::Home {
        report,
        first_audio: None,
    })
}

fn code_run(files: usize) -> CodeRunReport {
    CodeRunReport {
        model: "deepseek".to_owned(),
        requests: 6,
        tokens: Some(CodeRunTokens {
            input: 45_185,
            output: 1_053,
        }),
        files: (0..files).map(|n| format!("src/{n:02}.rs")).collect(),
        elapsed: ms(21_000),
    }
}

/// The one answer of `past`, as the screen gets it.
fn sent(past: PastAnswer) -> Value {
    let activity = Activity {
        today: TodayAnswers {
            answers: 0,
            failed: 0,
            average: None,
        },
        newest: vec![past],
    };
    let panel = activity_panel(&activity, &now());
    serde_json::to_value(&panel.answers()[0]).expect("an answer encodes")
}

/// The example of the ticket's message, from what storage holds.
#[test]
fn the_tickets_example_is_built_from_what_was_kept() {
    let question = PastAnswer {
        asked: Some("What do I have on Friday?".to_owned()),
        replied: Some("You have two events on Friday, sir.".to_owned()),
        run: PastRun::Home {
            report: TurnReport {
                tool: Some(tool("calendar", ToolOutcome::Success, Some(5_000))),
                stages: vec![stage(Some(1_200)), stage(Some(2_000))],
                ..report(TurnKind::Prompt)
            },
            first_audio: Some(ms(9_100)),
        },
        ..past(PastRun::CutOff)
    };
    let code = PastAnswer {
        id: PastAnswerId::Turn(TurnId(490)),
        at_unix_ms: at(12, 30, 14, 28),
        ..past(PastRun::Cloud(Some(CodeRunReport {
            files: vec!["src/features/timers/mod.rs".to_owned()],
            ..code_run(0)
        })))
    };
    let activity = Activity {
        today: TodayAnswers {
            answers: 12,
            failed: 1,
            average: Some(ms(3_400)),
        },
        newest: vec![question, code],
    };

    let message = ToOrb::ShowActivity(activity_panel(&activity, &now()));

    assert_eq!(
        serde_json::to_value(&message).expect("the page encodes"),
        json!({"type":"show_activity",
         "today":{"answers":12,"failed":1,"average_ms":3400},
         "answers":[
          {"id":491,"day":"Today","time":"2:31 PM","kind":"question","outcome":"answered",
           "asked":"What do I have on Friday?",
           "replied":"You have two events on Friday, sir.",
           "total_ms":8727,"first_sound_ms":9100,
           "steps":[{"kind":"model","ms":1200},
                    {"kind":"tool","name":"Calendar","ms":5000,"outcome":"done"},
                    {"kind":"model","ms":2000}]},
          {"id":490,"day":"Today","time":"2:28 PM","kind":"code","outcome":"answered",
           "total_ms":21000,"steps":[],
           "code":{"model":"deepseek","requests":6,"input_tokens":45185,"output_tokens":1053,
                   "files":["src/features/timers/mod.rs"],"more_files":0}}]})
    );
}

#[test]
fn what_was_not_observed_is_left_out() {
    let cut_off = past(PastRun::CutOff);
    let old_code = past(PastRun::Cloud(None));
    let uncounted = past(PastRun::Cloud(Some(CodeRunReport {
        tokens: None,
        ..code_run(0)
    })));
    let unmeasured = home(TurnReport {
        searched_memory: true,
        tool: Some(tool("current_time", ToolOutcome::Incomplete, None)),
        stages: vec![stage(None)],
        ..report(TurnKind::Reminder)
    });
    let cases = [
        (cut_off, "question", json!({"steps": []})),
        (old_code, "code", json!({"steps": []})),
        (
            uncounted,
            "code",
            json!({"steps": [], "total_ms": 21_000,
                   "code": {"model": "deepseek", "requests": 6, "files": [], "more_files": 0}}),
        ),
        (
            unmeasured,
            "reminder",
            json!({"total_ms": 8_727,
                   "steps": [{"kind": "memory"}, {"kind": "model"},
                             {"kind": "tool", "name": "Clock", "outcome": "not_finished"}]}),
        ),
    ];
    for (past, kind, rest) in cases {
        let mut expected = json!({"id": 491, "day": "Today", "time": "2:31 PM", "kind": kind,
                                  "outcome": "answered"});
        expected
            .as_object_mut()
            .expect("an object")
            .extend(rest.as_object().expect("an object").clone());

        assert_eq!(sent(past), expected);
    }
}

#[test]
fn each_ending_and_day_has_its_word() {
    let cases = [
        (
            Ending::Answered,
            "answered",
            at(12, 30, 0, 0),
            "Today",
            "12:00 AM",
        ),
        (
            Ending::Failed,
            "failed",
            at(12, 29, 23, 59),
            "Yesterday",
            "11:59 PM",
        ),
        (
            Ending::Stopped,
            "stopped",
            at(12, 28, 9, 5),
            "Monday 28 December",
            "9:05 AM",
        ),
    ];
    for (ending, word, at_unix_ms, day, time) in cases {
        let answer = sent(PastAnswer {
            ending,
            at_unix_ms,
            ..past(PastRun::CutOff)
        });

        assert_eq!(answer["outcome"], word);
        assert_eq!(
            (&answer["day"], &answer["time"]),
            (&json!(day), &json!(time))
        );
    }
}

/// A stopped code question has no turn; its id cannot meet a turn's, and the
/// screen's numbers hold it exactly.
#[test]
fn a_stopped_question_gets_an_id_no_turn_has() {
    let answer = sent(PastAnswer {
        id: PastAnswerId::Unarchived(1),
        ..past(PastRun::Cloud(None))
    });

    assert_eq!(answer["id"], 4_503_599_627_370_497_u64);
}

#[test]
fn every_tool_has_a_word_and_a_made_up_one_is_not_repeated() {
    let words: Vec<(&str, &str)> = crate::tools::ALLOWED_TOOLS
        .iter()
        .map(|rule| (rule.name, tool_word(rule.name)))
        .collect();

    assert_eq!(
        words,
        [
            ("system_status", "Pi status"),
            ("show_panel", "Open panel"),
            ("close_panel", "Close panel"),
            ("current_time", "Clock"),
            ("build_panel", "New panel"),
            ("set_timer", "Set timer"),
            ("cancel_timer", "Cancel timer"),
            ("list_timers", "Timers"),
            ("calendar", "Calendar"),
            ("web_search", "Web search"),
        ]
    );
    assert_eq!(tool_word("delete_everything"), "Unknown tool");
}

#[test]
fn each_tool_outcome_has_its_word() {
    let cases = [
        (ToolOutcome::Success, "done"),
        (ToolOutcome::Error, "failed"),
        (ToolOutcome::Refused, "refused"),
        (ToolOutcome::Skipped, "refused"),
        (ToolOutcome::Incomplete, "not_finished"),
    ];
    for (outcome, word) in cases {
        let answer = sent(home(TurnReport {
            tool: Some(tool("calendar", outcome, None)),
            ..report(TurnKind::Prompt)
        }));

        assert_eq!(answer["steps"][0]["outcome"], word, "{outcome:?}");
    }
}

#[test]
fn at_most_six_steps_are_sent() {
    for (stages, steps) in [(5, 6), (6, 6), (7, 6), (4, 5)] {
        let answer = sent(home(TurnReport {
            tool: Some(tool("calendar", ToolOutcome::Success, None)),
            stages: vec![stage(None); stages],
            ..report(TurnKind::Prompt)
        }));

        let sent_steps = answer["steps"].as_array().expect("steps");
        assert_eq!(sent_steps.len(), steps, "{stages} stages");
    }
}

#[test]
fn the_words_are_cut_and_cleaned_for_the_screen() {
    let answer = sent(PastAnswer {
        asked: Some("one\ntwo\tthree\u{7}".to_owned()),
        replied: Some("one\ntwo\r\n\u{1b}[31m".to_owned()),
        ..past(PastRun::CutOff)
    });

    assert_eq!(answer["asked"], "one two three ");
    // Line breaks stay in a reply.
    assert_eq!(answer["replied"], "one\ntwo \n [31m");

    for (limit, field) in [(500, "asked"), (1_000, "replied")] {
        for (chars, cut) in [(limit, false), (limit + 1, true)] {
            let text = Some("é".repeat(chars));
            let answer = sent(PastAnswer {
                asked: text.clone(),
                replied: text,
                ..past(PastRun::CutOff)
            });

            let kept = answer[field].as_str().expect("the words are sent");
            assert_eq!(kept.chars().count(), limit, "{field} of {chars}");
            assert_eq!(kept.ends_with('…'), cut, "{field} of {chars}");
        }
    }
}

#[test]
fn twelve_files_are_named_and_the_rest_counted() {
    for (read, named, more) in [(12, 12, 0), (13, 12, 1), (40, 12, 28)] {
        let answer = sent(past(PastRun::Cloud(Some(code_run(read)))));

        let files = answer["code"]["files"].as_array().expect("files");
        assert_eq!(files.len(), named, "{read} read");
        assert_eq!(answer["code"]["more_files"], more, "{read} read");
    }
}

#[test]
fn a_long_path_and_model_name_are_cut() {
    let answer = sent(past(PastRun::Cloud(Some(CodeRunReport {
        model: "m".repeat(41),
        files: vec!["p".repeat(121)],
        ..code_run(0)
    }))));

    assert_eq!(answer["code"]["model"], format!("{}…", "m".repeat(39)));
    assert_eq!(answer["code"]["files"][0], format!("{}…", "p".repeat(119)));
}

#[test]
fn at_most_twenty_answers_are_sent() {
    for (kept, sent) in [(20, 20), (21, 20)] {
        let activity = Activity {
            today: TodayAnswers {
                answers: 0,
                failed: 0,
                average: None,
            },
            newest: vec![past(PastRun::CutOff); kept],
        };

        assert_eq!(activity_panel(&activity, &now()).answers().len(), sent);
    }
}

/// The panel state with one screen, and what that screen is sent.
fn screen() -> (PanelHandle, mpsc::Receiver<ToOrb>) {
    let (panels, inbox) = channel();
    let (to_orb, shown) = mpsc::channel(4);
    let (events, from_orb) = mpsc::channel(4);
    let orb = OrbHandle {
        to_orb,
        from_orb,
        screens: watch::channel(1).1,
    };
    tokio::spawn(async move {
        // Held so that the orb's side of the channel stays open.
        let _events = events;
        match inbox.run(Some(orb), PANEL_TIMEOUT).await {}
    });
    (panels, shown)
}

#[tokio::test]
async fn the_page_holds_the_words_but_no_reminder_prompt_and_nothing_forgotten() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
        .await
        .expect("archive opens");
    let mut forgotten = None;
    for (asked, replied, kind, eligibility) in [
        (
            "SECRET-QUESTION",
            "SECRET-REPLY",
            TurnKind::Prompt,
            MemoryEligibility::Eligible,
        ),
        (
            "SECRET-REMINDER-PROMPT",
            "Your tea is ready.",
            TurnKind::Reminder,
            MemoryEligibility::ArchiveOnly,
        ),
        (
            "What time is it?",
            "Noon.",
            TurnKind::Prompt,
            MemoryEligibility::Eligible,
        ),
    ] {
        let receipt = archive
            .append_turn(
                asked,
                ArchiveOutcome::Completed(replied.to_owned()),
                eligibility,
                &[],
                Some(report(kind)),
            )
            .await
            .expect("turn is archived");
        forgotten = forgotten.or(receipt.source_id);
    }
    archive
        .memory_repository()
        .forget_source(forgotten.expect("the first turn is a memory"))
        .await
        .expect("it is forgotten");
    let (panels, mut screen) = screen();

    let shown = show_activity(&panels, Some(&archive.activity_repository())).await;

    assert_eq!(shown.said().text(), "Showing the activity.");
    assert!(shown.warning().is_none());
    let message = screen.recv().await.expect("the screen is sent the page");
    let line = serde_json::to_string(&message).expect("the page encodes");
    for present in ["What time is it?", "Noon.", "Your tea is ready."] {
        assert!(line.contains(present), "{present}: {line}");
    }
    assert!(!line.contains("SECRET"), "{line}");
}

#[tokio::test]
async fn with_no_answer_yet_the_page_opens_empty() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
        .await
        .expect("archive opens");
    let (panels, mut screen) = screen();

    let shown = show_activity(&panels, Some(&archive.activity_repository())).await;

    assert!(matches!(shown, ActivityShown::Opened));
    let message = screen.recv().await.expect("the screen is sent the page");
    assert_eq!(
        serde_json::to_value(&message).expect("the page encodes"),
        json!({"type": "show_activity", "today": {"answers": 0, "failed": 0}, "answers": []})
    );
}

#[tokio::test]
async fn without_a_screen_or_an_archive_it_says_so_in_one_sentence() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
        .await
        .expect("archive opens");
    let (panels, inbox) = channel();
    tokio::spawn(async move { match inbox.run(None, PANEL_TIMEOUT).await {} });

    let no_screen = show_activity(&panels, Some(&archive.activity_repository())).await;
    let no_archive = show_activity(&panels, None).await;

    assert_eq!(
        no_screen.said().text(),
        "No screen is connected to show it on."
    );
    assert!(no_screen.warning().is_none());
    assert_eq!(no_archive.said().text(), "I cannot read the activity.");
    assert!(no_archive.warning().is_some());
}
