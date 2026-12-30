//! The two messages of the microphone button (wake-word 05).

use orb_protocol::{FromOrb, ProtocolError, ToOrb, WakeWordStatus};

#[test]
fn every_wake_word_status_has_its_documented_line_and_round_trips() {
    let cases = [
        (WakeWordStatus::On, r#"{"type":"wake_word","status":"on"}"#),
        (
            WakeWordStatus::Off,
            r#"{"type":"wake_word","status":"off"}"#,
        ),
        (
            WakeWordStatus::Failed,
            r#"{"type":"wake_word","status":"failed"}"#,
        ),
    ];
    for (status, wire) in cases {
        let message = ToOrb::WakeWord { status };
        assert_eq!(message.encode().expect("encodes"), format!("{wire}\n"));
        assert_eq!(ToOrb::decode(wire).expect("decodes"), message);
    }
}

#[test]
fn set_wake_word_has_its_documented_line_and_round_trips() {
    let cases = [
        (true, r#"{"type":"set_wake_word","on":true}"#),
        (false, r#"{"type":"set_wake_word","on":false}"#),
    ];
    for (on, wire) in cases {
        let message = FromOrb::SetWakeWord { on };
        assert_eq!(message.encode().expect("encodes"), format!("{wire}\n"));
        assert_eq!(FromOrb::decode(wire).expect("decodes"), message);
    }
}

#[test]
fn unknown_fields_and_values_of_the_wake_word_messages_are_refused() {
    let to_orb = [
        r#"{"type":"wake_word","status":"on","extra":1}"#,
        r#"{"type":"wake_word","status":"loading"}"#,
        r#"{"type":"wake_word","status":"On"}"#,
        r#"{"type":"wake_word","status":true}"#,
        r#"{"type":"wake_word"}"#,
        r#"{"type":"set_wake_word","on":true}"#,
    ];
    for line in to_orb {
        assert!(
            matches!(ToOrb::decode(line), Err(ProtocolError::Invalid(_))),
            "{line}"
        );
    }

    let from_orb = [
        r#"{"type":"set_wake_word","on":true,"extra":1}"#,
        r#"{"type":"set_wake_word","on":"false"}"#,
        r#"{"type":"set_wake_word","on":0}"#,
        r#"{"type":"set_wake_word","on":null}"#,
        r#"{"type":"set_wake_word"}"#,
        r#"{"type":"wake_word","status":"off"}"#,
    ];
    for line in from_orb {
        assert!(
            matches!(FromOrb::decode(line), Err(ProtocolError::Invalid(_))),
            "{line}"
        );
    }
}
