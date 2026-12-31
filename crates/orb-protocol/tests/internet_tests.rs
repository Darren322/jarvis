//! The message of the sign for no internet (offline 02).

use orb_protocol::{FromOrb, MAX_LINE_BYTES, MAX_TO_ORB_LINE_BYTES, ProtocolError, ToOrb};

#[test]
fn whether_the_internet_is_gone_has_its_documented_line_and_round_trips() {
    for (gone, wire) in [
        (true, r#"{"type":"internet","gone":true}"#),
        (false, r#"{"type":"internet","gone":false}"#),
    ] {
        let message = ToOrb::Internet { gone };
        assert_eq!(message.encode().expect("encodes"), format!("{wire}\n"));
        assert_eq!(ToOrb::decode(wire).expect("decodes"), message);
        assert!(wire.len() <= MAX_LINE_BYTES.min(MAX_TO_ORB_LINE_BYTES));
    }
}

#[test]
fn anything_else_in_the_message_is_refused() {
    for line in [
        r#"{"type":"internet"}"#,
        r#"{"type":"internet","gone":null}"#,
        r#"{"type":"internet","gone":"true"}"#,
        r#"{"type":"internet","gone":1}"#,
        r#"{"type":"internet","gone":true,"since":5}"#,
        r#"{"type":"internet","gone":true,"gone":false}"#,
    ] {
        assert!(
            matches!(ToOrb::decode(line), Err(ProtocolError::Invalid(_))),
            "{line}"
        );
    }
    // The screen has no say in it.
    assert!(FromOrb::decode(r#"{"type":"internet","gone":true}"#).is_err());
}
