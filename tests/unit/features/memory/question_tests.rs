use super::{is_only_question, stated};

#[rustfmt::skip]
#[test]
fn a_memory_is_only_a_question_when_it_states_nothing() {
    let cases: &[(&str, bool)] = &[
        // Questions, typed with and without "?".
        ("Where did I park?", true),
        ("where did I park", true),
        ("Where did I park.", true),
        ("what's my sister's name", true),
        ("whats the time", true),
        ("what film did you recommend", true),
        ("which film did you say", true),
        ("what time is it", true),
        ("when is my dentist appointment", true),
        ("when's my dentist appointment", true),
        ("do you remember where I parked", true),
        ("don't you remember my sister", true),
        ("can you name a good film", true),
        ("is the oven on", true),
        ("does it rain in Perth", true),
        ("Hey Jarvis, where did I park", true),
        ("Hey Jarvis. Where did I park?", true),
        ("Where did I park? Did I say?", true),
        ("Really?! Are you sure??", true),
        ("Really!? Are you sure?", true),
        ("\"Where did I park?\"", true),
        // A full stop inside a time or after a title ends no sentence.
        ("Is the call at 3.30 pm?", true),
        ("Did I see Dr. Lee on Monday?", true),
        // Accepted losses: the statement is inside the question.
        ("Did you know my sister moved to Perth?", true),
        ("My sister moved to Perth, right?", true),
        ("What's the weather, I'm off to Perth tomorrow", true),
        // Statements.
        ("I parked on level 4", false),
        ("My sister is moving to Perth in March.", false),
        // A statement beside a question is kept.
        ("I parked on level 4. Where is my car?", false),
        ("Where did I park? Level 4", false),
        ("I parked on level 4.Where is my car?", false),
        ("Where is it?I parked on level 4", false),
        ("Where did I park?\nI parked on level 4", false),
        ("where did I park\nI parked on level 4", false),
        ("I parked on level B. Where is it?", false),
        // Statements that open like a question.
        ("When I was in Tokyo I lost my wallet", false),
        ("When Mei was little she hated peas", false),
        ("What a great day", false),
        ("Where I parked is level 4", false),
        ("What I want is a red bike", false),
        ("Which reminds me, my sister is moving to Perth", false),
        ("Which means I can't come on Friday", false),
        ("Which is why I sold the bike", false),
        ("What great news, Mei passed her exam", false),
        ("How lovely that Mei is visiting", false),
        ("Where Mei lives is Perth", false),
        ("Don't forget my sister's birthday", false),
        ("Can't wait to see Mei", false),
        ("Did my taxes yesterday", false),
        ("Had lunch with Mei", false),
        ("Have a meeting at 3", false),
        ("Do it before Friday", false),
        ("Won the quiz last night", false),
        ("Will is my brother", false),
        ("May is my birthday month", false),
        ("Was the best day of my life", false),
        ("remember that I like tea", false),
        ("", false),
        ("Hey Jarvis", false),
        // Questions that are kept, at the cost of one place.
        ("so where did I park", false),
        ("tell me where I parked", false),
        ("did my sister call", false),
        ("who called yesterday", false),
        ("how old is my sister", false),
        ("Can I come at 3 p.m. tomorrow?", false),
    ];
    for (text, expected) in cases {
        assert_eq!(is_only_question(text), *expected, "{text:?}");
    }
}

#[rustfmt::skip]
#[test]
fn what_only_asks_or_commands_states_nothing() {
    let cases = [
        // R1 and R2, and how he really asked (web-search 01 and 03).
        "anything I can do in Korea",
        "Is my sister's birthday in May?",
        "What are some things I can do in Korea?",
        "Hey Jarvis, is there anything I can do in Korea",
        "Hey Jarvis, can you show me what to do in Korea",
        "Tell me what's fun in Korea.",
        "Is the Louvre open on Mondays",
        "How much is a present for my mum",
        "Where does Mara live",
        "When is mum's birthday dinner",
        "What did I miss",
        "Give me my summary.",
        "Are you online",
        "Search the web for ramen near my flat",
        // Kept by a search, but no statement.
        "so where did I park",
        "tell me where I parked",
        "how old is my sister",
        "who called yesterday",
        "what time is my flight",
        "Is Mia coming on Friday",
        "What to do in Korea",
        "Any ideas for dinner",
        "I wonder if it will rain",
        "I want you to set a timer",
        "Set a timer for ten minutes.",
        "Remind me to call my sister",
        // Only his name, or nothing, beside the question.
        "Hey Jarvis. Where did I park?",
        "Hi Jarvis",
        "Okay. Please show me the calendar. Is it warm there?",
        "",
        "...",
    ];
    for said in cases {
        assert_eq!(stated(said), "", "{said:?}");
    }
}

#[test]
fn what_he_states_is_kept_whole() {
    let cases = [
        "When I was ten I lived in Penang",
        "What great news, I got the job",
        "I parked on level 4",
        "Hey Jarvis, I like jazz.",
        "Just call me Sam",
        "Can you call me Sam?",
        "Can you please remember that I'm allergic to nuts?",
        "I want you to know I'm a nurse.",
        "Did you know my sister moved to Perth?",
        "My sister moved to Perth, right?",
        "I can't eat nuts, what can I order in Korea?",
        "What can I cook, I'm vegetarian",
        "Can you find a restaurant because I don't eat meat?",
        "Tell me what to cook, my sister is vegan.",
        "Anything spicy makes me ill",
        "Anything I can cook is spicy",
        "Things I can eat are rice and fish",
        "Play tennis on Mondays",
        "Google is where I work",
        "How much I love my sister",
        "Who I like is Sam",
        "Is allergic to nuts",
        "Did my taxes yesterday",
        "Will is my brother",
        "I moved here on the 3.5 bus with Dr. Lee. It was fun!",
    ];
    for said in cases {
        assert_eq!(stated(said), said);
    }
}

#[test]
fn only_the_asking_is_taken_out_of_what_he_says() {
    let cases = [
        // R3.
        (
            "My sister moved to Perth. Is it warm there?",
            "My sister moved to Perth.",
        ),
        (
            "Where is Perth? My sister lives there.",
            "My sister lives there.",
        ),
        (
            "I like tea. Set a timer for tea. I hate coffee.",
            "I like tea. I hate coffee.",
        ),
        (
            "where did I park\nI parked on level 4",
            "I parked on level 4",
        ),
        // The statement needs the name in the question before it, and only that one.
        (
            "What time is it? Do you know Mia? She's my sister.",
            "Do you know Mia? She's my sister.",
        ),
    ];
    for (said, expected) in cases {
        assert_eq!(stated(said), expected, "{said:?}");
    }
}
