use super::*;
use crate::storage::SessionId;

#[test]
fn a_title_is_named_only_when_it_is_one_short_line() {
    let longest = "é".repeat(MAX_SAID_TITLE_CHARS);
    let too_long = "é".repeat(MAX_SAID_TITLE_CHARS + 1);
    let chosen = WhichConversation::Chosen(SessionId(3));
    assert_eq!(MAX_SAID_TITLE_CHARS, 60);
    for which in [WhichConversation::Last, chosen] {
        assert_eq!(back_to(which, Some("Korea")), "Back to Korea, sir.");
        assert_eq!(back_to(which, Some(" Korea ")), "Back to Korea, sir.");
        assert_eq!(
            back_to(which, Some(&longest)),
            format!("Back to {longest}, sir.")
        );
    }
    for title in [
        None,
        Some(""),
        Some("   "),
        Some(too_long.as_str()),
        Some("Korea\nand more"),
        Some("Korea\rand more"),
        Some("Korea\u{2028}and more"),
        Some("Korea\tand more"),
        Some("Korea\u{7}"),
    ] {
        assert_eq!(
            back_to(WhichConversation::Last, title),
            "Back to our last conversation, sir.",
            "{title:?}"
        );
        assert_eq!(
            back_to(chosen, title),
            "Back to that conversation, sir.",
            "{title:?}"
        );
    }
}
