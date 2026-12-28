use super::{mentions_timer, must_call_tool};

/// Prompts whose answer Gemma made up while facts were saved, and their variants.
#[test]
fn a_question_only_a_tool_can_answer_must_call_one() {
    let prompts = [
        // The clock.
        "What time is it?",
        "what's the time",
        "What\u{2019}s the time?",
        "whats the time",
        "Jarvis, what time is it now?",
        "Chubbies, what time is it right now, please?",
        "What time is it, Jarvis?",
        "Tell me the time.",
        "Do you know what time it is?",
        "What's the current time?",
        "Do you have the time?",
        "Good morning. What time is it? I'm late.",
        // The date.
        "What day is it today?",
        "What day is today?",
        "What day of the week is it?",
        "What's the date?",
        "What's today's date?",
        "What is the date today?",
        "Tell me today's date",
        "What date is it?",
        "What month is it?",
        "What year is it?",
        "What's the date and time?",
        // Tomorrow's date.
        "What day is it tomorrow?",
        "What day is tomorrow?",
        "Jarvis, what day is it tomorrow, please?",
        "What day of the week is it tomorrow?",
        "What day will it be tomorrow?",
        "What's the date tomorrow?",
        "What is the date tomorrow?",
        "What date is it tomorrow?",
        "What's tomorrow's date?",
        "Tell me tomorrow\u{2019}s date",
        // The Pi.
        "How is the Pi doing?",
        "How's the Pi?",
        "How is the Raspberry Pi doing today?",
        "How hot is the Pi?",
        "Is the Pi okay?",
        // Timers.
        "Set a timer for 11 pm, time to sleep",
        "What time is my timer ending?",
    ];
    for prompt in prompts {
        assert!(must_call_tool(prompt), "{prompt:?}");
    }
}

/// A forced call on these does something nobody asked for: "It's time to go to
/// bed" proposed a timer and "Tell me a joke" opened a panel.
#[test]
fn any_other_prompt_leaves_the_choice_to_the_model() {
    let prompts = [
        "It's time to go to bed",
        "Time to sleep",
        "Tell me a joke",
        "What time is it in Tokyo?",
        "What time does the sun set?",
        "What time is it going to rain?",
        "What time is it tomorrow?",
        "What's the weather tomorrow?",
        "What day is it the day after tomorrow?",
        "How is the Pi tomorrow?",
        "What am I doing tomorrow?",
        "What day is Christmas?",
        "What's the date of Easter?",
        "What's the time complexity of quicksort?",
        "I had a great day today",
        "See you tomorrow",
        "How are you doing today?",
        "How is the pie?",
        "What is pi?",
        "How does the Pi work?",
        "What do you remember about the Pi?",
        "today",
        "now, please",
        "?!",
        "",
    ];
    for prompt in prompts {
        assert!(!must_call_tool(prompt), "{prompt:?}");
    }
}

#[test]
fn a_prompt_mentions_a_timer_when_timer_or_timers_is_a_whole_word() {
    let mentions = [
        "Jarvis, set a timer for 2 minutes",
        "Chubbies, set a timer for 2 minutes.",
        "put a 10-minute TIMER on the screen",
        "what timers do I have?",
        "cancel the timer",
        "Timer: 5 minutes",
        "the egg-timers",
    ];
    let does_not = [
        "What time is it?",
        "set an alarm",
        "timeranger is a word",
        "",
    ];
    for text in mentions {
        assert!(mentions_timer(text), "{text:?}");
    }
    for text in does_not {
        assert!(!mentions_timer(text), "{text:?}");
    }
}
