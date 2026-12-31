//! The conversations page (sessions 02): its messages and their limits.

use orb_protocol::{
    Conversation, ConversationsPanel, ConversationsPanelError, Exchange, FromOrb,
    MAX_CONVERSATION_EXCHANGES, MAX_CONVERSATION_REASON_CHARS, MAX_CONVERSATION_TITLE_CHARS,
    MAX_CONVERSATION_WHEN_CHARS, MAX_CONVERSATIONS, MAX_EXCHANGE_ASKED_CHARS,
    MAX_EXCHANGE_REPLIED_CHARS, MAX_LINE_BYTES, MAX_TO_ORB_LINE_BYTES, MenuPanel,
    OpenedConversation, OpenedConversationError, PanelName, RemovedConversations, ToOrb,
};
use std::num::NonZeroU32;

/// The UI reads the same lines.
const SHOW_CONVERSATIONS: &str = concat!(
    r#"{"type":"show_conversations","conversations":[{"id":41,"#,
    r#""title":"what should i pack for korea","day":"Yesterday","time":"9:12 PM","present":false}],"#,
    r#""total":118}"#,
);
const SHOW_AFTER_A_DELETE: &str = concat!(
    r#"{"type":"show_conversations","conversations":[],"total":0,"#,
    r#""removed":{"kind":"one","id":41,"title":"what should i pack for korea"}}"#,
);
const SHOW_AFTER_A_DELETE_OF_ALL: &str = concat!(
    r#"{"type":"show_conversations","conversations":[],"total":0,"#,
    r#""removed":{"kind":"all","count":118}}"#,
);
const SHOW_CONVERSATION: &str = concat!(
    r#"{"type":"show_conversation","id":41,"exchanges":["#,
    r#"{"asked":"what should i pack for korea","replied":"A warm coat, sir."},"#,
    r#"{"replied":"Your timer is up, sir."},{"asked":"are you there"}],"has_more":true}"#,
);

fn conversation() -> Conversation {
    Conversation {
        id: 41,
        title: "what should i pack for korea".to_owned(),
        day: "Yesterday".to_owned(),
        time: "9:12 PM".to_owned(),
        present: false,
    }
}

/// The conversation above once it is deleted, its title cut or padded to `chars`.
fn removed(chars: usize) -> RemovedConversations {
    let title = format!("{:é<chars$}", conversation().title);
    RemovedConversations::One {
        id: 41,
        title: title.chars().take(chars).collect(),
    }
}

fn exchange(asked: Option<&str>, replied: Option<&str>) -> Exchange {
    Exchange {
        asked: asked.map(str::to_owned),
        replied: replied.map(str::to_owned),
    }
}

#[test]
fn the_messages_are_read_and_written_as_they_stand() {
    let list = ConversationsPanel::new(vec![conversation()], 118, None).expect("within limits");
    let after_a_delete =
        ConversationsPanel::new(Vec::new(), 0, Some(removed(28))).expect("within limits");
    let all = RemovedConversations::All {
        count: NonZeroU32::new(118).expect("not zero"),
    };
    let after_a_delete_of_all =
        ConversationsPanel::new(Vec::new(), 0, Some(all)).expect("within limits");
    let opened = OpenedConversation::new(
        41,
        vec![
            exchange(
                Some("what should i pack for korea"),
                Some("A warm coat, sir."),
            ),
            exchange(None, Some("Your timer is up, sir.")),
            exchange(Some("are you there"), None),
        ],
        true,
    )
    .expect("within limits");
    for (line, message) in [
        (SHOW_CONVERSATIONS, ToOrb::ShowConversations(list)),
        (
            SHOW_AFTER_A_DELETE,
            ToOrb::ShowConversations(after_a_delete),
        ),
        (
            SHOW_AFTER_A_DELETE_OF_ALL,
            ToOrb::ShowConversations(after_a_delete_of_all),
        ),
        (SHOW_CONVERSATION, ToOrb::ShowConversation(opened)),
        (
            r#"{"type":"conversation_refused","id":41,"reason":"That conversation is gone."}"#,
            ToOrb::ConversationRefused {
                id: Some(41),
                reason: "That conversation is gone.".to_owned(),
            },
        ),
        (
            r#"{"type":"conversation_refused","reason":"I cannot save that right now."}"#,
            ToOrb::ConversationRefused {
                id: None,
                reason: "I cannot save that right now.".to_owned(),
            },
        ),
    ] {
        assert_eq!(ToOrb::decode(line).expect("decodes"), message);
        assert_eq!(message.encode().expect("encodes"), format!("{line}\n"));
    }
    for (line, message) in [
        (
            r#"{"type":"open_panel","panel":"conversations"}"#,
            FromOrb::OpenPanel {
                panel: MenuPanel::Conversations,
            },
        ),
        (
            r#"{"type":"open_conversation","id":41}"#,
            FromOrb::OpenConversation { id: 41 },
        ),
        (
            r#"{"type":"continue_conversation","id":41}"#,
            FromOrb::ContinueConversation { id: 41 },
        ),
        (
            r#"{"type":"delete_conversation","id":41}"#,
            FromOrb::DeleteConversation { id: 41 },
        ),
        (
            r#"{"type":"restore_conversation","id":41}"#,
            FromOrb::RestoreConversation { id: 41 },
        ),
        (
            r#"{"type":"delete_all_conversations"}"#,
            FromOrb::DeleteAllConversations {},
        ),
        (
            r#"{"type":"restore_all_conversations"}"#,
            FromOrb::RestoreAllConversations {},
        ),
    ] {
        assert_eq!(FromOrb::decode(line).expect("decodes"), message);
        assert_eq!(message.encode().expect("encodes"), format!("{line}\n"));
    }
    let widest = FromOrb::ContinueConversation { id: u64::MAX };
    assert!(widest.encode().expect("it fits").len() <= MAX_LINE_BYTES + 1);
}

#[test]
fn unknown_fields_and_values_are_refused() {
    let to_orb = [
        r#"{"type":"show_conversations","conversations":[],"total":0,"x":1}"#,
        r#"{"type":"show_conversations","conversations":[]}"#,
        r#"{"type":"show_conversations","conversations":[],"has_more":false}"#,
        r#"{"type":"show_conversations","conversations":[],"total":1.5}"#,
        r#"{"type":"show_conversations","conversations":[],"total":-1}"#,
        r#"{"type":"show_conversations","conversations":[{"id":1,"title":"a","day":"d","time":"t","present":true}],"total":0}"#,
        r#"{"type":"show_conversations","conversations":[{"id":1,"title":"a","day":"d","time":"t"}],"total":1}"#,
        r#"{"type":"show_conversations","conversations":[{"id":-1,"title":"a","day":"d","time":"t","present":true}],"total":1}"#,
        r#"{"type":"show_conversations","conversations":[],"total":0,"removed":null}"#,
        r#"{"type":"show_conversations","conversations":[],"total":0,"removed":{"id":1,"title":"a"}}"#,
        r#"{"type":"show_conversations","conversations":[],"total":0,"removed":{"kind":"one","id":1}}"#,
        r#"{"type":"show_conversations","conversations":[],"total":0,"removed":{"kind":"one","id":1,"title":"a","count":1}}"#,
        r#"{"type":"show_conversations","conversations":[],"total":0,"removed":{"kind":"all","count":0}}"#,
        r#"{"type":"show_conversations","conversations":[],"total":0,"removed":{"kind":"all","count":1,"id":1}}"#,
        r#"{"type":"show_conversations","conversations":[],"total":0,"removed":{"kind":"some","count":1}}"#,
        r#"{"type":"show_conversation","id":1,"exchanges":[]}"#,
        r#"{"type":"show_conversation","id":1,"exchanges":[{"asked":null}],"has_more":false}"#,
        r#"{"type":"show_conversation","id":1,"exchanges":[{"asked":"a","x":1}],"has_more":false}"#,
        r#"{"type":"conversation_refused","id":null,"reason":"Gone."}"#,
        r#"{"type":"show_panel","panel":"conversations"}"#,
    ];
    for line in to_orb {
        assert!(ToOrb::decode(line).is_err(), "{line}");
    }
    assert!(FromOrb::decode(r#"{"type":"open_conversation","id":-1}"#).is_err());
    // It opens with its list, never by name.
    assert!(serde_json::from_str::<PanelName>(r#""conversations""#).is_err());
}

#[test]
fn a_page_lists_at_most_50_conversations() {
    assert_eq!(MAX_CONVERSATIONS, 50);
    assert!(ConversationsPanel::new(vec![conversation(); 50], 118, None).is_ok());
    assert_eq!(
        ConversationsPanel::new(vec![conversation(); 51], 118, None),
        Err(ConversationsPanelError::TooManyConversations { conversations: 51 })
    );
}

#[test]
fn the_total_counts_at_least_the_conversations_that_are_sent() {
    let page = |total| ConversationsPanel::new(vec![conversation(); 2], total, None);
    assert_eq!(page(2).map(|page| page.total()), Ok(2));
    assert_eq!(
        page(1),
        Err(ConversationsPanelError::TotalTooSmall { total: 1, sent: 2 })
    );
}

#[test]
fn a_title_a_day_and_a_time_have_their_limits() {
    assert_eq!(
        (MAX_CONVERSATION_TITLE_CHARS, MAX_CONVERSATION_WHEN_CHARS),
        (120, 40)
    );
    let with = |title: usize, day: usize, time: usize| {
        let row = Conversation {
            title: "é".repeat(title),
            day: "é".repeat(day),
            time: "é".repeat(time),
            ..conversation()
        };
        ConversationsPanel::new(vec![conversation(), row], 2, None).map(|_| ())
    };
    let conversation = 2;
    for (sent, answer) in [
        (with(120, 40, 40), Ok(())),
        (
            with(121, 40, 40),
            Err(ConversationsPanelError::TitleTooLong {
                conversation,
                chars: 121,
            }),
        ),
        (
            with(120, 41, 40),
            Err(ConversationsPanelError::DayTooLong {
                conversation,
                chars: 41,
            }),
        ),
        (
            with(120, 40, 41),
            Err(ConversationsPanelError::TimeTooLong {
                conversation,
                chars: 41,
            }),
        ),
    ] {
        assert_eq!(sent, answer);
    }
    for (chars, answer) in [
        (120, Ok(())),
        (
            121,
            Err(ConversationsPanelError::RemovedTooLong { chars: 121 }),
        ),
    ] {
        let page = ConversationsPanel::new(Vec::new(), 0, Some(removed(chars)));
        assert_eq!(page.map(|_| ()), answer);
    }
}

#[test]
fn a_conversation_opens_with_at_most_30_exchanges() {
    assert_eq!(MAX_CONVERSATION_EXCHANGES, 30);
    let said = exchange(Some("a"), Some("b"));
    assert!(OpenedConversation::new(1, vec![said.clone(); 30], true).is_ok());
    assert_eq!(
        OpenedConversation::new(1, vec![said; 31], true),
        Err(OpenedConversationError::TooManyExchanges { exchanges: 31 })
    );
}

#[test]
fn what_was_said_has_its_limits() {
    assert_eq!(
        (MAX_EXCHANGE_ASKED_CHARS, MAX_EXCHANGE_REPLIED_CHARS),
        (1_000, 4_000)
    );
    let with = |asked: usize, replied: usize| {
        let said = exchange(Some(&"é".repeat(asked)), Some(&"é".repeat(replied)));
        OpenedConversation::new(1, vec![exchange(None, None), said], false).map(|_| ())
    };
    assert_eq!(with(1_000, 4_000), Ok(()));
    assert_eq!(
        with(1_001, 4_000),
        Err(OpenedConversationError::AskedTooLong {
            exchange: 2,
            chars: 1_001
        })
    );
    assert_eq!(
        with(1_000, 4_001),
        Err(OpenedConversationError::RepliedTooLong {
            exchange: 2,
            chars: 4_001
        })
    );
    // Decoding checks the same limits, and the reason's.
    let line = |asked: usize| {
        let asked = "x".repeat(asked);
        format!(
            r#"{{"type":"show_conversation","id":1,"exchanges":[{{"asked":"{asked}"}}],"has_more":false}}"#
        )
    };
    assert!(ToOrb::decode(&line(1_000)).is_ok());
    assert!(ToOrb::decode(&line(1_001)).is_err());
    assert_eq!(MAX_CONVERSATION_REASON_CHARS, 120);
    let refusal = |chars: usize| {
        let reason = "x".repeat(chars);
        format!(r#"{{"type":"conversation_refused","id":1,"reason":"{reason}"}}"#)
    };
    assert!(ToOrb::decode(&refusal(MAX_CONVERSATION_REASON_CHARS)).is_ok());
    assert!(ToOrb::decode(&refusal(MAX_CONVERSATION_REASON_CHARS + 1)).is_err());
}

/// Every character is one that JSON writes with six bytes.
#[test]
fn the_widest_list_and_the_widest_conversation_fit_in_a_line() {
    let wide = |chars: usize| "\u{1}".repeat(chars);
    let row = Conversation {
        id: u64::MAX,
        title: wide(MAX_CONVERSATION_TITLE_CHARS),
        day: wide(MAX_CONVERSATION_WHEN_CHARS),
        time: wide(MAX_CONVERSATION_WHEN_CHARS),
        present: false,
    };
    let removed = RemovedConversations::One {
        id: u64::MAX,
        title: wide(MAX_CONVERSATION_TITLE_CHARS),
    };
    let list = ConversationsPanel::new(vec![row; MAX_CONVERSATIONS], u32::MAX, Some(removed))
        .expect("in limits");
    let line = ToOrb::ShowConversations(list).encode().expect("it fits");
    assert!(line.len() <= MAX_TO_ORB_LINE_BYTES + 1);

    let said = Exchange {
        asked: Some(wide(MAX_EXCHANGE_ASKED_CHARS)),
        replied: Some(wide(MAX_EXCHANGE_REPLIED_CHARS)),
    };
    let opened = OpenedConversation::new(u64::MAX, vec![said; MAX_CONVERSATION_EXCHANGES], false)
        .expect("in limits");
    let line = ToOrb::ShowConversation(opened).encode().expect("it fits");
    assert!(line.len() <= MAX_TO_ORB_LINE_BYTES + 1);
}
