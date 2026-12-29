use orb_protocol::{PanelPart, ToOrb};
use tokio::sync::mpsc;

use super::{SwitchedOn, show_abilities};
use crate::features::{
    control::{Command, MemoryCommand, Notice, asks_the_calendar, must_call_tool, parse},
    memory::RecallMode,
    panel::{PANEL_TIMEOUT, channel},
};
use crate::interfaces::orb::OrbHandle;
use crate::storage::Speaker;

const EVERYTHING: SwitchedOn = SwitchedOn {
    calendar: true,
    push_to_talk: true,
};

const ALWAYS: [&str; 6] = [
    r#"Time and date: "what time is it?""#,
    r#"Timers: "set a timer for ten minutes""#,
    r#"About you: "remember that I like jazz" or "forget jazz""#,
    r#"Past talks: "what did I say about holidays?""#,
    r#"Lists and notes: "make me a shopping list: milk and eggs""#,
    r#"See: "show the stats", "show the camera", "show the board""#,
];
const CALENDAR: &str = r#"Calendar: "what's on today?""#;
const TALKING: &str = "Talking: tap the screen or type /listen, then speak";

fn texts(notices: &[Notice]) -> Vec<&str> {
    notices.iter().map(Notice::text).collect()
}

/// The list shown for `switched_on`, as printed.
async fn listed(switched_on: SwitchedOn) -> Vec<String> {
    let (panels, inbox) = channel();
    let task = tokio::spawn(async move { match inbox.run(None, PANEL_TIMEOUT).await {} });
    let abilities = show_abilities(&panels, switched_on).await;
    task.abort();
    texts(&abilities.listed)
        .into_iter()
        .map(str::to_owned)
        .collect()
}

#[tokio::test]
async fn the_list_holds_only_what_is_switched_on_and_fits_eight_short_lines() {
    let cases = [
        (false, false, vec![]),
        (true, false, vec![CALENDAR]),
        (false, true, vec![TALKING]),
        (true, true, vec![CALENDAR, TALKING]),
    ];
    for (calendar, push_to_talk, optional) in cases {
        let list = listed(SwitchedOn {
            calendar,
            push_to_talk,
        })
        .await;

        assert_eq!(list.len(), ALWAYS.len() + optional.len(), "{list:?}");
        assert!(list.len() <= 8, "{list:?}");
        for line in ALWAYS.iter().chain(&optional) {
            assert!(list.iter().any(|shown| shown == line), "{line}");
        }
        for line in &list {
            assert!(line.chars().count() <= 60, "{line}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_screen_gets_the_list_that_is_printed() {
    let (panels, inbox) = channel();
    let (to_orb, mut shown_to_orb) = mpsc::channel(16);
    let (_events, from_orb) = mpsc::channel(16);
    let task = tokio::spawn(async move {
        match inbox
            .run(
                Some(OrbHandle {
                    to_orb,
                    from_orb,
                    screens: tokio::sync::watch::channel(1).1,
                }),
                PANEL_TIMEOUT,
            )
            .await {}
    });

    let abilities = show_abilities(&panels, EVERYTHING).await;

    let Some(ToOrb::ShowBuiltPanel(panel)) = shown_to_orb.recv().await else {
        panic!("a built panel is sent");
    };
    let [PanelPart::List { items, .. }] = panel.parts() else {
        panic!("the panel is one list");
    };
    assert_eq!(*items, texts(&abilities.listed));
    assert_eq!(
        texts(&abilities.said),
        [
            "I tell the time, run timers and remember what you tell me, master.",
            "The full list is on the screen, should you doubt me.",
        ]
    );
    task.abort();
}

#[tokio::test]
async fn a_refused_panel_is_never_said_to_be_on_the_screen() {
    let (panels, inbox) = channel();
    drop(inbox);

    let abilities = show_abilities(&panels, EVERYTHING).await;

    assert_eq!(
        texts(&abilities.said),
        [
            "I tell the time, run timers and remember what you tell me, master.",
            "Ask away, and try not to look so impressed.",
        ]
    );
    // The list is still printed, with the reason it is not on the screen after it.
    assert_eq!(abilities.listed.len(), 9);
    assert!(matches!(abilities.listed.last(), Some(Notice::Warning(_))));
}

/// Each example in the list has to work when it is said word for word. The list
/// example is the `build_panel` description's own, and only the model can read it.
#[tokio::test]
async fn the_examples_do_what_the_list_says() {
    let list = listed(EVERYTHING).await;
    // What stands between quotation marks, in the order shown.
    let quoted: Vec<&str> = list
        .iter()
        .flat_map(|line| line.split('"').skip(1).step_by(2))
        .collect();
    assert_eq!(
        quoted,
        [
            "what time is it?",
            "set a timer for ten minutes",
            "what's on today?",
            "remember that I like jazz",
            "forget jazz",
            "what did I say about holidays?",
            "make me a shopping list: milk and eggs",
            "show the stats",
            "show the camera",
            "show the board",
        ]
    );

    assert!(must_call_tool("what time is it?"));
    assert!(must_call_tool("set a timer for ten minutes"));
    assert!(asks_the_calendar("what's on today?"));
    assert_eq!(
        parse("remember that I like jazz".to_owned()),
        Command::Remember("I like jazz".to_owned())
    );
    assert_eq!(
        parse("forget jazz".to_owned()),
        Command::Memory(MemoryCommand::ForgetDetail("jazz".to_owned()))
    );
    assert_eq!(
        RecallMode::for_prompt("what did I say about holidays?"),
        RecallMode::Search(Speaker::Darren)
    );
    for line in ["show the camera", "show the stats"] {
        assert!(matches!(parse(line.to_owned()), Command::Show(_)), "{line}");
    }
    assert_eq!(parse("show the board".to_owned()), Command::ShowBoard);
    assert_eq!(parse("/listen".to_owned()), Command::Listen);
}

#[tokio::test]
async fn with_no_screen_the_list_is_only_printed_and_nothing_is_wrong() {
    let (panels, inbox) = channel();
    let task = tokio::spawn(async move { match inbox.run(None, PANEL_TIMEOUT).await {} });

    let abilities = show_abilities(&panels, EVERYTHING).await;

    assert_eq!(
        texts(&abilities.said),
        [
            "I tell the time, run timers and remember what you tell me, master.",
            "Ask away, and try not to look so impressed.",
        ]
    );
    assert_eq!(abilities.listed.len(), 8);
    assert!(
        abilities
            .listed
            .iter()
            .all(|line| matches!(line, Notice::Info(_)))
    );
    task.abort();
}
