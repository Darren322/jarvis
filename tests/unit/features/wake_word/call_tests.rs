use std::time::Duration;

use super::*;

#[test]
fn how_a_call_goes_on_follows_from_what_each_recording_came_to() {
    use CallRecording::{Question, WithTheName};
    use Came::{NoSpeech, Transcript};
    use NextStep::{AskForTheQuestion, Rest, Send};
    let cases = [
        // One breath.
        (
            WithTheName,
            Transcript("Hey Jarvis, what's the time?"),
            Send("what's the time?"),
        ),
        // What came before the name was for somebody else.
        (
            WithTheName,
            Transcript("so I told her. Hey Jarvis, what's the time?"),
            Send("what's the time?"),
        ),
        (
            WithTheName,
            Transcript("I told her. Hey Jarvis."),
            AskForTheQuestion,
        ),
        // The detector was wrong: this was not for him.
        (WithTheName, Transcript("Hey Travis, are you coming?"), Rest),
        (
            WithTheName,
            Transcript("And now the weather for tomorrow."),
            Rest,
        ),
        (WithTheName, Transcript("Jarvis is slow today."), Rest),
        // Asked for, the question needs no name.
        (
            Question,
            Transcript("Hey Travis, are you coming?"),
            Send("Hey Travis, are you coming?"),
        ),
        // A question may speak of the name.
        (
            Question,
            Transcript("Who made hey Jarvis up?"),
            Send("Who made hey Jarvis up?"),
        ),
        // Two breaths.
        (WithTheName, NoSpeech, AskForTheQuestion),
        // Only the name was heard: as for two breaths.
        (WithTheName, Transcript("Hey Jarvis."), AskForTheQuestion),
        (
            Question,
            Transcript("What's the time?"),
            Send("What's the time?"),
        ),
        (
            Question,
            Transcript("Hey Jarvis, close it."),
            Send("close it."),
        ),
        // Nothing follows.
        (Question, NoSpeech, Rest),
        // The name again: he is not asked a second time, so this cannot go round.
        (Question, Transcript("Jarvis."), Rest),
    ];
    for (recording, came, next) in cases {
        assert_eq!(recording.then(came), next, "{recording:?} {came:?}");
    }
}

#[test]
fn only_the_recording_with_the_name_begins_in_the_past() {
    assert_eq!(CallRecording::WithTheName.past(), Duration::from_secs(2));
    assert_eq!(CallRecording::Question.past(), Duration::ZERO);
}
