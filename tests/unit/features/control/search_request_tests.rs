use super::asks_to_search;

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
