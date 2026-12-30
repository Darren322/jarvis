use rig_core::message::Message;

use super::{TurnText, remove_from_messages, remove_from_text};

/// What is shown of one turn that came as `parts`, piece by piece.
fn shown(parts: &[&str]) -> Vec<String> {
    let mut turn = TurnText::default();
    let mut shown: Vec<String> = parts
        .iter()
        .filter_map(|part| turn.push((*part).to_owned()))
        .collect();
    shown.extend(turn.end());
    shown
}

#[test]
fn the_label_goes_however_the_text_is_cut() {
    for parts in [
        &["Jarvis: You could go."][..],
        &["Jarvis", ":", " ", "You could go."],
        &["Jar", "vis: You could go."],
        &[" Jarvis:", "You could go."],
    ] {
        assert_eq!(shown(parts), ["You could go."], "{parts:?}");
    }
}

#[test]
fn other_text_passes_unchanged_and_at_once() {
    for parts in [
        &["You", " could go."][..],
        &["J", "ust go."],
        &["Jarvis", " is my name, sir."],
        &["My name is ", "Jarvis: a butler."],
        &["Jarvis"],
    ] {
        assert_eq!(shown(parts).concat(), parts.concat(), "{parts:?}");
    }
    let mut turn = TurnText::default();
    assert_eq!(turn.push("You".to_owned()).as_deref(), Some("You"));
}

#[test]
fn a_label_alone_shows_nothing_and_each_turn_starts_again() {
    assert!(shown(&["Jarvis:", " "]).is_empty());
    let mut turn = TurnText::default();
    assert_eq!(turn.push("One".to_owned()).as_deref(), Some("One"));
    assert_eq!(turn.end(), None);
    assert_eq!(turn.push("Jarvis: Two".to_owned()).as_deref(), Some("Two"));
}

#[test]
fn the_kept_answer_loses_it_and_what_he_said_does_not() {
    let mut text = "Jarvis: Yes.".to_owned();
    remove_from_text(&mut text);
    assert_eq!(text, "Yes.");

    let mut messages = [
        Message::user("Jarvis: hello"),
        Message::assistant("Jarvis: Hello, sir."),
    ];
    remove_from_messages(&mut messages);
    assert_eq!(
        messages,
        [
            Message::user("Jarvis: hello"),
            Message::assistant("Hello, sir.")
        ]
    );
}
