use std::time::Duration;

use super::super::search_request::{needs_the_web, only_the_web_knows};
use super::{ANSWER_WINDOW, SearchConsent, WaitingSearch, promises_a_search, search_consent};

const FACTS: &[&str] = &[
    "My sister is called Mara",
    "I work at the lighthouse in Port Wicken",
    "My favourite drink is oolong tea",
    "The user's cat is called Biscuit.",
    "Theo is my flatmate",
    "My boss is Al and his office is in block B",
    "The user can do anything in Korea.",
];

#[test]
fn a_search_is_sent_asked_about_or_kept_at_home() {
    use SearchConsent::{AskFirst, Send, StayHome};
    for (prompt, expected) in [
        ("What are some things that I can do in Korea?", Send),
        ("What's the capital of France?", Send),
        ("What can I eat in Seoul?", Send),
        // A place in no fact does not ask; a name in one does.
        ("Where is the Louvre?", Send),
        ("Where does Mara live?", AskFirst),
        ("where does mara live", AskFirst),
        ("What is Mara's job?", AskFirst),
        ("Hey Jarvis, how old is Theo?", AskFirst),
        ("Is there a ferry from Port Wicken?", AskFirst),
        ("How much does Biscuit food cost?", AskFirst),
        // The words of a fact that are no name.
        (
            "I work on a user interface, is that my favourite drink?",
            AskFirst,
        ),
        ("What is the best user interface drink?", Send),
        ("How much is a present for mum?", AskFirst),
        ("When do the shops open on my birthday?", AskFirst),
        // A place he once spoke of, as Jarvis noted it on 2026-12-30, is no friend.
        ("Hey Jarvis, is there anything I can do in Korea?", Send),
        ("Is it cold near Korea in winter?", Send),
        ("Is Mara in Korea?", AskFirst),
        ("Is there a market in Korea that Mara likes?", AskFirst),
        ("What did they eat in Korea, and is Korea cold?", AskFirst),
        // Two letters are a name; one is none.
        ("Is Al a short name?", AskFirst),
        ("What is vitamin B?", Send),
        // What the web does not hold is not asked about either.
        ("What's on my calendar today?", StayHome),
        ("When is mum's birthday dinner?", StayHome),
        // In so many words: never asks.
        ("Search the web for Mara Wilson", Send),
        ("Google my mum's favourite flowers", Send),
    ] {
        assert_eq!(search_consent(prompt, Some(FACTS)), expected, "{prompt}");
    }
}

#[test]
fn with_facts_that_could_not_be_read_a_search_is_asked_about() {
    for (prompt, expected) in [
        ("What can I eat in Seoul?", SearchConsent::AskFirst),
        ("Search the web for ramen", SearchConsent::Send),
        ("What's on my calendar today?", SearchConsent::StayHome),
    ] {
        assert_eq!(search_consent(prompt, None), expected, "{prompt}");
    }
}

#[test]
fn a_private_search_is_not_forced_but_its_words_still_call_for_one() {
    let private = "How much is a present for my mum?";
    assert!(!needs_the_web(private));
    assert!(only_the_web_knows(private));
    assert!(!only_the_web_knows("Where does Mara live?"));
}

#[tokio::test(start_paused = true)]
async fn a_yes_sends_the_search_for_just_under_two_minutes() {
    assert_eq!(ANSWER_WINDOW, Duration::from_secs(120));
    for (waited, sent) in [
        (
            ANSWER_WINDOW - Duration::from_millis(1),
            Some("the sentence"),
        ),
        (ANSWER_WINDOW, None),
    ] {
        let waiting = WaitingSearch::new("the sentence".to_owned());
        tokio::time::advance(waited).await;
        assert_eq!(waiting.answered().as_deref(), sent, "{waited:?}");
    }
}

#[test]
fn a_promise_to_search_is_recognised() {
    for reply in [
        // Gemma's own words on Darren's first try.
        "I can search the web for things you can do in Korea, sir.",
        "I can certainly look that up for you, sir. Let me see what the current rates are.",
        "I will check the Louvre's opening hours for you.",
        "I can certainly look that up for you, sir. I will search the web for things you can do \
         in Korea.",
        "I can certainly look that up for you, sir. I will search the web for the ramen contest \
         winner from last week.",
        "I'll search for that now.",
        "I\u{2019}ll just check that for you, sir.",
        "Let me look it up.",
        "Let me quickly find out.",
        "I am going to look into the ferry times.",
        "I can look up the opening hours for you.",
        "I could check that for you, sir.",
    ] {
        assert!(promises_a_search(reply), "{reply}");
    }
}

#[test]
fn other_replies_promise_no_search() {
    for reply in [
        // It asks him something, so it is a question.
        "I can certainly look that up for you, sir. What exactly is her job?",
        "Shall I look that up, sir?",
        "I don't know where Mara lives, sir.",
        "I can't search right now.",
        "I will not search for that.",
        "I can search the web for you, sir.",
        "I can search the web for your questions when you ask.",
        "I can look up anything on the web.",
        "If you like, I will look it up.",
        "I will look forward to it, sir.",
        "I'll check in with you later.",
        "Let me check your calendar.",
        "I will check the timer.",
        "I have searched for it and found nothing.",
        "",
    ] {
        assert!(!promises_a_search(reply), "{reply}");
    }
}
