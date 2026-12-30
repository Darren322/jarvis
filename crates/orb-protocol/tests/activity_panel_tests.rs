//! The activity page (observability 02): its message and its limits.

use orb_protocol::{
    ActivityAnswer, ActivityCode, ActivityKind, ActivityOutcome, ActivityPanel, ActivityPanelError,
    ActivityStep, ActivityToday, ActivityToolOutcome, FromOrb, MAX_ACTIVITY_ANSWERS,
    MAX_ACTIVITY_ASKED_CHARS, MAX_ACTIVITY_FILE_CHARS, MAX_ACTIVITY_FILES,
    MAX_ACTIVITY_LABEL_CHARS, MAX_ACTIVITY_REPLIED_CHARS, MAX_ACTIVITY_STEPS,
    MAX_TO_ORB_LINE_BYTES, MenuPanel, PanelName, ProtocolError, ToOrb,
};

/// The example of ticket 02, word for word. The UI tests the same one.
const TICKET_SHOW_ACTIVITY: &str = concat!(
    r#"{"type":"show_activity","#,
    r#""today":{"answers":12,"failed":1,"average_ms":3400},"#,
    r#""answers":["#,
    r#"{"id":491,"day":"Today","time":"2:31 PM","kind":"question","outcome":"answered","asked":"What do I have on Friday?","replied":"You have two events on Friday, sir.","total_ms":8727,"first_sound_ms":9100,"#,
    r#""steps":[{"kind":"model","ms":1200},{"kind":"tool","name":"Calendar","ms":5000,"outcome":"done"},{"kind":"model","ms":2000}]},"#,
    r#"{"id":490,"day":"Today","time":"2:28 PM","kind":"code","outcome":"answered","total_ms":21000,"#,
    r#""steps":[],"code":{"model":"deepseek","requests":6,"input_tokens":45185,"output_tokens":1053,"files":["src/features/timers/mod.rs"],"more_files":0}}]}"#,
);

fn answer(kind: ActivityKind) -> ActivityAnswer {
    ActivityAnswer {
        id: 1,
        day: "Today".to_owned(),
        time: "2:31 PM".to_owned(),
        kind,
        outcome: ActivityOutcome::Answered,
        asked: None,
        replied: None,
        total_ms: None,
        first_sound_ms: None,
        steps: Vec::new(),
        code: None,
    }
}

fn code() -> ActivityCode {
    ActivityCode {
        model: "deepseek".to_owned(),
        requests: 6,
        input_tokens: None,
        output_tokens: None,
        files: Vec::new(),
        more_files: 0,
    }
}

fn today() -> ActivityToday {
    ActivityToday {
        answers: 0,
        failed: 0,
        average_ms: None,
    }
}

fn tool(name: &str) -> ActivityStep {
    ActivityStep::Tool {
        name: name.to_owned(),
        ms: None,
        outcome: ActivityToolOutcome::Done,
    }
}

#[test]
fn the_tickets_example_is_read_and_written_as_it_stands() {
    let message = ToOrb::decode(TICKET_SHOW_ACTIVITY).expect("decodes");

    let ToOrb::ShowActivity(panel) = &message else {
        panic!("it is the activity");
    };
    assert_eq!(panel.answers().len(), 2);
    assert_eq!(panel.today().average_ms, Some(3_400));
    assert_eq!(
        message.encode().expect("encodes"),
        format!("{TICKET_SHOW_ACTIVITY}\n")
    );
}

#[test]
fn a_page_with_no_answer_yet_and_nothing_observed_leaves_the_values_out() {
    let line = ToOrb::ShowActivity(ActivityPanel::new(today(), Vec::new()).expect("within limits"))
        .encode()
        .expect("encodes");
    assert_eq!(
        line,
        "{\"type\":\"show_activity\",\"today\":{\"answers\":0,\"failed\":0},\"answers\":[]}\n"
    );

    let bare = ActivityAnswer {
        steps: vec![
            ActivityStep::Memory { ms: None },
            ActivityStep::Model { ms: None },
            tool("Clock"),
        ],
        code: Some(code()),
        ..answer(ActivityKind::Code)
    };
    let panel = ActivityPanel::new(today(), vec![bare]).expect("within limits");
    let line = ToOrb::ShowActivity(panel).encode().expect("encodes");
    for absent in ["_ms", "\"ms\"", "_tokens", "null", "asked", "replied"] {
        assert!(!line.contains(absent), "{absent} in {line}");
    }
    assert!(line.contains(r#"{"kind":"memory"}"#), "{line}");
}

/// Every limit at its last accepted value and its first rejected one.
#[test]
fn every_limit_accepts_its_last_value_and_refuses_the_next() {
    let text = |chars: usize| "é".repeat(chars);
    let with = |change: &dyn Fn(&mut ActivityAnswer)| {
        let mut changed = ActivityAnswer {
            code: Some(code()),
            ..answer(ActivityKind::Code)
        };
        change(&mut changed);
        ActivityPanel::new(today(), vec![changed]).map(drop)
    };
    // The limits are written out, so that a changed one is noticed here.
    let label = 40;
    type Change = Box<dyn Fn(&mut ActivityAnswer, usize)>;
    let cases: [(&str, usize, Change); 9] = [
        ("day", label, Box::new(move |a, n| a.day = text(n))),
        ("time", label, Box::new(move |a, n| a.time = text(n))),
        ("asked", 500, Box::new(move |a, n| a.asked = Some(text(n)))),
        (
            "replied",
            1_000,
            Box::new(move |a, n| a.replied = Some(text(n))),
        ),
        (
            "tool name",
            label,
            Box::new(move |a, n| a.steps = vec![tool(&text(n))]),
        ),
        (
            "model",
            label,
            Box::new(move |a, n| a.code.as_mut().expect("code").model = text(n)),
        ),
        (
            "steps",
            6,
            Box::new(|a, n| a.steps = vec![ActivityStep::Model { ms: None }; n]),
        ),
        (
            "files",
            12,
            Box::new(|a, n| a.code.as_mut().expect("code").files = vec!["a".to_owned(); n]),
        ),
        (
            "file",
            120,
            Box::new(move |a, n| a.code.as_mut().expect("code").files = vec![text(n)]),
        ),
    ];
    for (name, limit, change) in &cases {
        assert_eq!(with(&|a| change(a, *limit)), Ok(()), "{name} at its limit");
        assert!(
            with(&|a| change(a, limit + 1)).is_err(),
            "{name} over its limit"
        );
    }

    let answers =
        |count: usize| ActivityPanel::new(today(), vec![answer(ActivityKind::Question); count]);
    assert!(answers(20).is_ok());
    assert_eq!(
        answers(21),
        Err(ActivityPanelError::TooManyAnswers { answers: 21 })
    );

    let failed = |failed: u32| {
        ActivityPanel::new(
            ActivityToday {
                answers: 2,
                failed,
                average_ms: None,
            },
            Vec::new(),
        )
    };
    assert!(failed(2).is_ok());
    assert_eq!(
        failed(3),
        Err(ActivityPanelError::MoreFailedThanAnswers {
            failed: 3,
            answers: 2
        })
    );
}

/// A refusal is an error, which may be printed, so it must not repeat the words.
#[test]
fn a_refused_page_does_not_repeat_what_was_said() {
    let long = ActivityAnswer {
        asked: Some("private ".repeat(MAX_ACTIVITY_ASKED_CHARS)),
        ..answer(ActivityKind::Question)
    };
    let error = ActivityPanel::new(today(), vec![long]).expect_err("over the limit");
    assert!(!error.to_string().contains("private"), "{error}");
}

#[test]
fn only_a_code_question_carries_what_was_sent() {
    for kind in [ActivityKind::Question, ActivityKind::Reminder] {
        let wrong = ActivityAnswer {
            code: Some(code()),
            ..answer(kind)
        };
        assert_eq!(
            ActivityPanel::new(today(), vec![wrong]),
            Err(ActivityPanelError::CodeOnAnotherKind { answer: 1 })
        );
    }
}

/// The reading side holds the same limits, and takes no unknown field or value,
/// and no `null` for a value that was not observed.
#[test]
fn a_line_that_breaks_the_message_is_refused() {
    let line = |today: &str, answers: &str| {
        format!(r#"{{"type":"show_activity","today":{today},"answers":[{answers}]}}"#)
    };
    let today = r#"{"answers":1,"failed":0}"#;
    let answer = |extra: &str| {
        format!(
            r#"{{"id":1,"day":"Today","time":"2:31 PM","kind":"question","outcome":"answered","steps":[]{extra}}}"#
        )
    };
    assert!(ToOrb::decode(&line(today, &answer(""))).is_ok());

    let step = |step: &str| answer("").replace(r#""steps":[]"#, &format!(r#""steps":[{step}]"#));
    let too_many: Vec<String> = (0..=MAX_ACTIVITY_ANSWERS).map(|_| answer("")).collect();
    let long_asked = format!(r#","asked":"{}""#, "a".repeat(MAX_ACTIVITY_ASKED_CHARS + 1));
    let refused = [
        line(today, &too_many.join(",")),
        line(today, &answer(&long_asked)),
        line(r#"{"answers":1,"failed":0,"average_ms":null}"#, ""),
        line(r#"{"answers":1,"failed":0,"extra":1}"#, ""),
        line(r#"{"failed":0}"#, ""),
        line(today, &answer(r#","total_ms":null"#)),
        line(today, &answer(r#","first_sound_ms":null"#)),
        line(today, &answer(r#","asked":null"#)),
        line(today, &answer(r#","replied":null"#)),
        line(today, &answer(r#","code":null"#)),
        line(today, &answer(r#","question":"what time is it""#)),
        line(today, &answer("").replace("question", "memory")),
        line(today, &answer("").replace("answered", "done")),
        line(today, &step(r#"{"kind":"model","ms":null}"#)),
        line(today, &step(r#"{"kind":"model","name":"Clock"}"#)),
        line(today, &step(r#"{"kind":"speech"}"#)),
        line(
            today,
            &step(r#"{"kind":"tool","name":"Clock","outcome":"skipped"}"#),
        ),
        r#"{"type":"show_panel","panel":"activity"}"#.to_owned(),
        r#"{"type":"show_activity","answers":[]}"#.to_owned(),
    ];
    for line in refused {
        assert!(
            matches!(ToOrb::decode(&line), Err(ProtocolError::Invalid(_))),
            "{line}"
        );
    }
}

#[test]
fn the_menu_asks_for_the_activity_by_name() {
    let message = FromOrb::OpenPanel {
        panel: MenuPanel::Activity,
    };
    let line = message.encode().expect("encodes");
    assert_eq!(line, "{\"type\":\"open_panel\",\"panel\":\"activity\"}\n");
    assert_eq!(FromOrb::decode(&line).expect("decodes"), message);
    // The model's `show_panel` reads this type, so it must not read the name.
    assert!(matches!(
        ToOrb::decode(r#"{"type":"show_panel","panel":"activity"}"#),
        Err(ProtocolError::Invalid(_))
    ));
    let shown = ToOrb::ShowPanel {
        panel: PanelName::Activity,
    };
    assert!(shown.encode().expect("encodes").contains(r#""activity""#));
}

#[test]
fn the_widest_page_fits_the_line_to_the_orb() {
    // A control character is the widest a character gets on the wire.
    let text = |chars: usize| "\u{1}".repeat(chars);
    let widest = ActivityAnswer {
        id: u64::MAX,
        day: text(MAX_ACTIVITY_LABEL_CHARS),
        time: text(MAX_ACTIVITY_LABEL_CHARS),
        kind: ActivityKind::Code,
        outcome: ActivityOutcome::Answered,
        asked: Some(text(MAX_ACTIVITY_ASKED_CHARS)),
        replied: Some(text(MAX_ACTIVITY_REPLIED_CHARS)),
        total_ms: Some(u64::MAX),
        first_sound_ms: Some(u64::MAX),
        steps: vec![
            ActivityStep::Tool {
                name: text(MAX_ACTIVITY_LABEL_CHARS),
                ms: Some(u64::MAX),
                outcome: ActivityToolOutcome::NotFinished,
            };
            MAX_ACTIVITY_STEPS
        ],
        code: Some(ActivityCode {
            model: text(MAX_ACTIVITY_LABEL_CHARS),
            requests: u32::MAX,
            input_tokens: Some(u64::MAX),
            output_tokens: Some(u64::MAX),
            files: vec![text(MAX_ACTIVITY_FILE_CHARS); MAX_ACTIVITY_FILES],
            more_files: u32::MAX,
        }),
    };
    let panel = ActivityPanel::new(
        ActivityToday {
            answers: u32::MAX,
            failed: u32::MAX,
            average_ms: Some(u64::MAX),
        },
        vec![widest; MAX_ACTIVITY_ANSWERS],
    )
    .expect("within every limit");
    let message = ToOrb::ShowActivity(panel);

    let line = message.encode().expect("fits the line");

    assert!(line.len() - 1 <= MAX_TO_ORB_LINE_BYTES);
    assert_eq!(ToOrb::decode(&line).expect("decodes"), message);
}
