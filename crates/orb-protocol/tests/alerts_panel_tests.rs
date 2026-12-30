//! The Alerts page (speaks-first 07): its messages and their limits.

use orb_protocol::{
    Alert, AlertKind, AlertsPanel, AlertsPanelError, FromOrb, MAX_ALERT_TEXT_CHARS,
    MAX_ALERT_WHEN_CHARS, MAX_ALERTS, MAX_ALERTS_UNSEEN, MAX_TO_ORB_LINE_BYTES, MenuPanel,
    PanelName, ToOrb,
};

/// The example of ticket 07. The UI is built from the same one.
const TICKET_SHOW_ALERTS: &str = concat!(
    r#"{"type":"show_alerts","#,
    r#""alerts":[{"kind":"event","text":"Dentist, 2:00 PM","day":"Today","time":"1:30 PM","new":true}],"#,
    r#""has_more":false}"#,
);

fn alert(text: String, day: String, time: String) -> Alert {
    Alert {
        kind: AlertKind::Event,
        text,
        day,
        time,
        new: true,
    }
}

fn plain() -> Alert {
    alert(
        "Dentist, 2:00 PM".to_owned(),
        "Today".to_owned(),
        "1:30 PM".to_owned(),
    )
}

#[test]
fn the_tickets_messages_are_read_and_written_as_they_stand() {
    let message = ToOrb::decode(TICKET_SHOW_ALERTS).expect("decodes");
    let ToOrb::ShowAlerts(panel) = &message else {
        panic!("it is the alerts page");
    };
    assert_eq!(panel.alerts(), [plain()]);
    assert!(!panel.has_more());
    assert_eq!(
        message.encode().expect("encodes"),
        format!("{TICKET_SHOW_ALERTS}\n")
    );

    let line = r#"{"type":"alerts_unseen","count":2}"#;
    let unseen = ToOrb::AlertsUnseen { count: 2 };
    assert_eq!(ToOrb::decode(line).expect("decodes"), unseen);
    assert_eq!(unseen.encode().expect("encodes"), format!("{line}\n"));

    let line = r#"{"type":"open_panel","panel":"alerts"}"#;
    let open = FromOrb::OpenPanel {
        panel: MenuPanel::Alerts,
    };
    assert_eq!(FromOrb::decode(line).expect("decodes"), open);
    assert_eq!(open.encode().expect("encodes"), format!("{line}\n"));
}

#[test]
fn every_kind_has_its_word() {
    for (kind, word) in [
        (AlertKind::Event, "event"),
        (AlertKind::Summary, "summary"),
        (AlertKind::Timer, "timer"),
        (AlertKind::Notice, "notice"),
    ] {
        assert_eq!(
            serde_json::to_string(&kind).expect("encodes"),
            format!("\"{word}\"")
        );
    }
}

#[test]
fn unknown_fields_and_values_are_refused() {
    let to_orb = [
        r#"{"type":"show_alerts","alerts":[],"has_more":false,"x":1}"#,
        r#"{"type":"show_alerts","alerts":[]}"#,
        r#"{"type":"show_alerts","alerts":[{"kind":"answer","text":"a","day":"d","time":"t","new":true}],"has_more":false}"#,
        r#"{"type":"show_alerts","alerts":[{"kind":"event","text":"a","day":"d","time":"t","new":true,"x":1}],"has_more":false}"#,
        r#"{"type":"show_alerts","alerts":[{"kind":"event","text":"a","day":"d","time":"t"}],"has_more":false}"#,
        r#"{"type":"alerts_unseen","count":-1}"#,
        r#"{"type":"alerts_unseen","count":1,"x":1}"#,
        r#"{"type":"show_panel","panel":"alerts"}"#,
    ];
    for line in to_orb {
        assert!(ToOrb::decode(line).is_err(), "{line}");
    }
    // It opens with its alerts, never by name.
    assert!(serde_json::from_str::<PanelName>(r#""alerts""#).is_err());
}

#[test]
fn the_count_is_at_most_99() {
    assert_eq!(MAX_ALERTS_UNSEEN, 99);
    assert!(ToOrb::decode(r#"{"type":"alerts_unseen","count":99}"#).is_ok());
    assert!(ToOrb::decode(r#"{"type":"alerts_unseen","count":100}"#).is_err());
}

#[test]
fn a_page_holds_at_most_50_alerts() {
    assert_eq!(MAX_ALERTS, 50);
    assert!(AlertsPanel::new(vec![plain(); MAX_ALERTS], true).is_ok());
    assert_eq!(
        AlertsPanel::new(vec![plain(); MAX_ALERTS + 1], true),
        Err(AlertsPanelError::TooManyAlerts {
            alerts: MAX_ALERTS + 1
        })
    );
}

#[test]
fn a_text_a_day_and_a_time_have_their_limits() {
    assert_eq!((MAX_ALERT_TEXT_CHARS, MAX_ALERT_WHEN_CHARS), (200, 40));
    let text = "é".repeat(MAX_ALERT_TEXT_CHARS);
    let when = "é".repeat(MAX_ALERT_WHEN_CHARS);
    let widest = alert(text.clone(), when.clone(), when.clone());
    assert!(AlertsPanel::new(vec![widest], false).is_ok());

    let refused = |alert| AlertsPanel::new(vec![plain(), alert], false);
    assert_eq!(
        refused(alert(format!("{text}x"), when.clone(), when.clone())),
        Err(AlertsPanelError::TextTooLong {
            alert: 2,
            chars: MAX_ALERT_TEXT_CHARS + 1
        })
    );
    assert_eq!(
        refused(alert(text.clone(), format!("{when}x"), when.clone())),
        Err(AlertsPanelError::DayTooLong {
            alert: 2,
            chars: MAX_ALERT_WHEN_CHARS + 1
        })
    );
    assert_eq!(
        refused(alert(text, when.clone(), format!("{when}x"))),
        Err(AlertsPanelError::TimeTooLong {
            alert: 2,
            chars: MAX_ALERT_WHEN_CHARS + 1
        })
    );
    // Decoding checks the same limits.
    let long = "x".repeat(MAX_ALERT_TEXT_CHARS + 1);
    let line = format!(
        r#"{{"type":"show_alerts","alerts":[{{"kind":"event","text":"{long}","day":"d","time":"t","new":true}}],"has_more":false}}"#
    );
    assert!(ToOrb::decode(&line).is_err());
}

#[test]
fn the_widest_page_fits_in_a_line() {
    let widest = alert(
        "\u{1}".repeat(MAX_ALERT_TEXT_CHARS),
        "\u{1}".repeat(MAX_ALERT_WHEN_CHARS),
        "\u{1}".repeat(MAX_ALERT_WHEN_CHARS),
    );
    let widest = Alert {
        kind: AlertKind::Summary,
        new: false,
        ..widest
    };
    let page = AlertsPanel::new(vec![widest; MAX_ALERTS], false).expect("within limits");
    let line = ToOrb::ShowAlerts(page).encode().expect("it fits");
    assert!(line.len() <= MAX_TO_ORB_LINE_BYTES + 1);
}
