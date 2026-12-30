use super::{asks_to_search, may_search_for, needs_the_web};

#[test]
fn a_request_to_search_in_so_many_words_is_one() {
    for prompt in [
        "Search the web for a good ramen place in Seoul",
        "search online for cheap flights to Busan.",
        "Look up the opening hours of Gyeongbokgung online",
        "Look up ramen in Seoul online, please",
        "look up the weather in Busan online Jarvis",
        "Google ramen places in Seoul",
        "Jarvis, search the web for things to do in Korea.",
        "Hey Jarvis, google the news",
        "Okay, can you please search online for Korean visas?",
        "Could you look up the price of a rail pass online?",
        "I am bored. Google things to do in Seoul.",
    ] {
        assert!(asks_to_search(prompt), "{prompt}");
    }
}

#[test]
fn anything_else_is_left_to_the_model() {
    for prompt in [
        // A question that needs the web, but asks in no such words.
        "What are some things that I can do in Korea?",
        "What's the capital of France?",
        // Nothing to search for.
        "Search the web for",
        "Google",
        "Look up online",
        "Look it up",
        // Not a request.
        "Did I ask you to search the web for ramen?",
        "I will search online for it later",
        "Remind me to google ramen places",
        "Google is down again",
        "Look up at the sky",
        "Look up the word in the dictionary",
        "Are you online?",
        // His calendar is not on the web.
        "What's on my Google calendar?",
        "Google Calendar is being slow",
        "Google my calendar",
        "Search the web for what is on my schedule",
    ] {
        assert!(!asks_to_search(prompt), "{prompt}");
    }
}

#[test]
fn a_sentence_about_his_own_life_is_never_sent_unless_he_asks_for_a_search() {
    for prompt in [
        "When is mum's birthday dinner?",
        "Where is my dentist appointment?",
        "What's on tomorrow?",
        "When is Mara's birthday?",
        "What did our landlord say?",
        "Is Dad coming on Friday?",
    ] {
        assert!(!may_search_for(prompt), "{prompt}");
    }
    for prompt in [
        "What are some things that I can do in Korea?",
        "Is the Louvre open on Mondays?",
        "How much is a room at the Trap Street hotel?",
        "Search the web for a birthday present for my mum",
    ] {
        assert!(may_search_for(prompt), "{prompt}");
    }
}

#[test]
fn prices_opening_hours_and_news_need_the_web() {
    for prompt in [
        "How much is a room at the Trap Street hotel?",
        "Jarvis, how much does the Louvre cost?",
        "Is the Louvre open on Mondays?",
        "Are the shops open tomorrow?",
        "What are the opening hours of the Louvre?",
        "What time does the Louvre close?",
        "What does a rail pass cost?",
        "What's the news about ramen?",
        "Any news from Seoul?",
        "Who won the ramen contest last week?",
        "What are some things I can do in Korea?",
        "What are some things that I can do in Korea?",
        "anything I can do in Korea",
        "What can I eat in Seoul?",
        "Where should we stay near Busan?",
        "Things to do in Korea",
        "tell me what's fun in Korea",
        "What's popular near Busan?",
        "Is there anything fun in Korea?",
        "Hey Jarvis, is there anything I can do in Korea?",
        "Hey Jarvis, can you show me what to do in Korea?",
        "Show me where to eat near Busan",
    ] {
        assert!(needs_the_web(prompt), "{prompt}");
    }
    for prompt in [
        "How much is my rent?",
        "Any news from my sister?",
        "How much memory is used?",
        "How much is two plus two?",
        "How much time is left?",
        "How much is that?",
        "How much do you know?",
        "Is the door to the garage red?",
        "Is it open?",
        "What can you do?",
        "What can I do?",
        "I had fun in Korea",
        "Tell me something fun",
        "Tell me what to do in the meeting",
        "Show me what you can do",
        "Is my sister popular in Korea?",
        "What should I do in the meeting?",
        "What can I do for my mum in Korea?",
        "I can do anything in Korea",
        "Open the calendar",
        "Tell me a joke",
        "",
    ] {
        assert!(!needs_the_web(prompt), "{prompt}");
    }
}
