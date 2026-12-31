use super::{
    asked_when, asks_the_calendar, is_a_kind_of_event, is_time_remark, mentions_timer,
    must_call_tool,
};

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
        "How fast are you today?",
        "Jarvis, how fast do you answer?",
        "How long do you take to answer?",
        "How long does it take you to answer?",
        "Is the Pi okay?",
        "What's your uptime?",
        "What's the Pi's uptime?",
        "How much RAM is free?",
        "How much RAM are you using right now?",
        "How much disk space is left?",
        "What's the CPU temperature?",
        "Jarvis, what is your CPU load?",
        // Timers.
        "Set a timer for 11 pm, time to sleep",
        "What time is my timer ending?",
        "how long is left",
        "Jarvis, how much time is left?",
        "How long do I have left now?",
        // A reminder after a length of time, without the word "timer".
        "In 25 minutes, time to do work",
        "in 25 minutes time to do work",
        "Jarvis, in 25 minutes, time to do work.",
        "Time to do work in 25 minutes",
        "In twenty-five minutes, it's time to do work",
        "In an hour, time for dinner",
        "In half an hour, time for bed",
        "In an hour and a half, time to go",
        "In 2 hours, time to sleep",
        "Remind me in 1 minute, time to stretch",
        // The same at a clock time.
        "At 11 pm, time to sleep",
        "At 11 p.m., time to sleep.",
        "At 7:30 A.M. it's time to wake up",
        "At eleven o'clock, time to sleep",
        "At one, time for lunch",
        "Time to sleep at noon",
        "Jarvis, at midnight, time for bed",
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
        "What does uptime mean?",
        "How much RAM do I need for a game?",
        "How much memory is left in my phone?",
        "How long is left in the game?",
        "How long is the film?",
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
        "How do I cook rice in 20 minutes?",
        "Do I have time to cook in 20 minutes",
        "In 25 minutes, time to do work?",
        "In a few minutes, time to do work",
        "The train leaves in 25 minutes",
        "The train leaves at 8 pm",
        "At 11 pm, time to sleep?",
        "Time to look at the stars",
        "Time to sleep, it's 11 pm",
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

/// Gemma answered these with "I have set a timer" and set none (timers 10).
#[test]
fn a_remark_that_it_is_time_for_something_is_only_a_remark() {
    let prompts = [
        "Time to sleep",
        "Time to sleep.",
        "It's time to go to bed",
        "It\u{2019}s time to go to bed",
        "It is time to go to bed",
        "Time to do work",
        "Time for dinner",
        "Okay, time for dinner!",
        "Right, time for a break",
        "Right time for a break",
        "Jarvis, time to wake up",
        "Chubbies, time to sleep",
        "Hey Jarvis it's about time to go",
        "I think it's time to sleep",
        "I'm tired, time to sleep",
        "Time to sleep, good night",
    ];
    for prompt in prompts {
        assert!(is_time_remark(prompt), "{prompt:?}");
        assert!(!must_call_tool(prompt), "{prompt:?}");
    }
}

/// The note sent with a remark tells the model only to chat, so a prompt that asks
/// for something, or names a time, must not get it.
#[test]
fn a_question_a_request_or_a_named_time_is_not_a_time_remark() {
    let prompts = [
        "Is it time to go",
        "Is it time to go?",
        "Time for dinner?",
        "What's the best time to visit Japan?",
        "the best time to plant tomatoes",
        "I have no time to cook",
        "What time is it?",
        "Set a timer for 11 pm, time to sleep",
        "In 25 minutes, time to do work",
        "At 11 pm, time to sleep",
        "Time to sleep, it's 11 pm",
        "Time to sleep for eight hours",
        "Time to leave in a few minutes",
        "Time to sleep, turn off the camera",
        "Time to sleep. What's the weather tomorrow?",
        "Show me the stats, time to work",
        "Good night",
        "Time",
        "Time to",
        "Bedtime for me",
        "",
    ];
    for prompt in prompts {
        assert!(!is_time_remark(prompt), "{prompt:?}");
    }
}

#[test]
fn a_time_remark_may_come_with_two_other_words_but_not_three() {
    assert!(is_time_remark("good night, time to sleep"));
    assert!(!is_time_remark("good night Jarvis, time to sleep"));
}

#[test]
fn a_question_about_the_calendar_is_one() {
    for prompt in [
        // Darren's example sentences (calendar C1 to C6).
        "What's on my calendar today?",
        "Do I have anything tomorrow morning?",
        "When is my next meeting?",
        "What does my week look like?",
        "Am I free on Friday afternoon?",
        "Where is my dentist appointment?",
        // More of the same.
        "Anything on tonight?",
        "What am I doing next week?",
        "When is mum's birthday dinner?",
        "What time is my flight?",
        "Do I have a haircut this week?",
        "What's on this weekend?",
        "What's on next weekend?",
        "Am I free next weekend?",
        "What's on next week?",
        "Do I have a meeting at 3 pm?",
        // An ordinal that is no date.
        "When is my first meeting tomorrow?",
        // As speech-to-text and a person may put them.
        "Hey Jarvis, what's on today?",
        "whats on tomorrow",
        "When's my next appointment?",
        "Wheres my dentist appointment",
        "What is on on Friday?",
        "Is there anything on Saturday evening?",
        "What have I got on tomorrow?",
        "What do I have today, Jarvis?",
        "Am I busy this weekend?",
        "Do I have any meetings?",
        "Do you know when my dentist appointment is?",
        "Can you tell me what's on my schedule?",
        "Is there anything in my diary?",
        "What's my day like?",
        "When do I have my haircut?",
        "What's my next meeting?",
        "Good morning. What's on today?",
    ] {
        assert!(asks_the_calendar(prompt), "{prompt}");
    }
}

#[test]
fn a_question_that_names_no_event_noun_or_day_may_still_be_one() {
    for prompt in [
        // A visit, said without "appointment".
        "When do I see the doctor?",
        "When do I see my optician?",
        "When is the dentist?",
        "When's the dentist?",
        "Jarvis, when is my next dentist?",
        "When is the doctor, please?",
        "When do I see the doctor again?",
        "When do I see the vet on Friday morning?",
        "Where's my car service on Friday?",
        "Where is my next haircut?",
        "Where is my barber tomorrow?",
        // Complete with no day.
        "Am I free?",
        "Am I free later?",
        "Am I busy now, Jarvis?",
        "What have I got on?",
        "What have I got on later?",
        "What do I have on?",
    ] {
        assert!(asks_the_calendar(prompt), "{prompt}");
    }
}

/// The tool answers these, or says what it can look at, in place of Gemma saying
/// that it has no calendar.
#[test]
fn a_question_about_yesterday_a_month_or_a_year_is_one() {
    for prompt in [
        "What was on my calendar yesterday?",
        "What time was my meeting yesterday?",
        "What's on my calendar next month?",
        "Do I have anything next month?",
        "Am I free this month?",
        "What does my month look like?",
        "Do I have any meetings next year?",
        // "May" that is no month.
        "What's on my calendar, if I may ask?",
    ] {
        assert!(asks_the_calendar(prompt), "{prompt}");
    }
}

/// The tool reads any month or date from today on (calendar 09, M1 to M5).
#[test]
fn a_question_about_a_month_or_a_date_is_one() {
    for prompt in [
        "What's on my calendar next month?",
        "What do I have in March?",
        "Am I free on January 5th?",
        "What's on the 20th?",
        "Do I have anything on Friday the 8th?",
        // A month.
        "What's on in December?",
        "What am I doing this month?",
        "What does my December look like?",
        "Do I have any appointments in January?",
        "Do I have any appointments in May?",
        "What's on my calendar for March?",
        "What's on for May?",
        // A date with a number, as speech-to-text may put it.
        "Am I free on May 5?",
        "Am I free on 5 May?",
        "Anything on 5 January?",
        "What's on January the 5th?",
        "What do I have on the 5th of January?",
        "Do I have a meeting on the 5th of January?",
        "Do I have a meeting on 5 January?",
        "What's on my calendar on the 22nd?",
        "When is my meeting on the 1st?",
        "When is my meeting on the 3rd?",
        "Do I have a meeting on the fifth?",
        "Do I have a meeting on the thirtieth?",
        "Do I have a meeting on the 5?",
        "What's on the twentieth?",
        "Is there anything on the twenty-first?",
        "Am I free on the 31st of December?",
        "What's on the 5?",
        "When is the dentist in March?",
        "Where is my car service on the 20th?",
        // A clock time, not a year.
        "Do I have a meeting at 1900?",
    ] {
        assert!(asks_the_calendar(prompt), "{prompt}");
    }
}

/// A forced call here could answer about another day, or give a next event for
/// a past one. "Did" asks what was said, which memory answers.
#[test]
fn a_question_about_the_past_is_left_to_the_model() {
    for prompt in [
        // With no "yesterday" to hand on.
        "When was my last meeting?",
        "What was my week like?",
        "When were my exams?",
        "When did I mention the party?",
        "When did I say my meeting was yesterday?",
        "What did I do last month?",
        // The tool reads from today on, so it would answer about the coming one.
        "What's on my schedule last week?",
        "What's on my calendar last weekend?",
        "Am I free last weekend?",
        "What's on my calendar last month?",
        "Do I have any meetings last year?",
        "What's on my calendar last March?",
        "Do I have any appointments last May?",
    ] {
        assert!(!asks_the_calendar(prompt), "{prompt}");
    }
}

/// The tool takes no year, so it would answer about the coming month or date.
#[test]
fn a_question_that_says_a_year_is_left_to_the_model() {
    for prompt in [
        "What's on my calendar in March 2025?",
        "Do I have a meeting on 5 January 2028?",
        "What's on in March 2028?",
        "Am I free in 1999?",
    ] {
        assert!(!asks_the_calendar(prompt), "{prompt}");
    }
}

#[test]
fn a_prompt_that_only_sounds_like_one_is_not_a_calendar_question() {
    for prompt in [
        "I have a meeting at three, wish me luck",
        "Set a timer for my meeting",
        "When is my meeting timer ending?",
        "What's the date?",
        "What day is it tomorrow?",
        "See you tomorrow",
        "What's on the screen?",
        "What's on TV tonight?",
        "Did I tell you when my dentist appointment is?",
        "Do you remember when my dentist appointment is?",
        "What's the weather this week?",
        "Am I tall?",
        // Facts, not events.
        "When is my birthday?",
        "When is mum's birthday?",
        "Where is my phone?",
        "What time is dinner?",
        "Do I have a dog?",
        "What time is it?",
        "Put dinner in my calendar",
        "How is my day going to be",
        "What's on your mind?",
        "Do I have anything in the fridge?",
        // Near misses of the ways of asking without an event noun.
        "When is Christmas?",
        "When is the next bus?",
        "When is the best time to visit Japan?",
        "When do I need to change the oil?",
        "When is the kettle done?",
        "Am I free to go?",
        "What have I got on my list?",
        "What have I got on my screen?",
        "What have I got on the go?",
        "What do I have on my list?",
        // A doctor or a dentist is not always an appointment.
        "Do I have a doctor?",
        "Where is the dentist?",
        "Where is my dentist?",
        "Where is the nearest dentist?",
        "Where is the doctor on Friday?",
        "Where is my parcel today?",
        "What time does the doctor open?",
        "When is the dentist open?",
        "When is the doctor in?",
        "When is Doctor Who on?",
        // M7, and other words that are a month or a date only elsewhere.
        "May I ask you something?",
        "Am I free, may I ask?",
        "What do I have to march for?",
        "What's on the second floor?",
        "What's on the first channel?",
        "What's on the 5 o'clock news?",
        "Do I have anything in the second drawer?",
        "What's on channel 5?",
        // No opening asks it this way.
        "Is my exam on May 5?",
        "Do I have the first one?",
    ] {
        assert!(!asks_the_calendar(prompt), "{prompt}");
    }
}

/// memory-quality 16: the program, not Gemma, says whether a prompt asks when
/// something is, and which of its words name the event.
#[test]
fn a_question_about_when_names_its_event_with_its_own_words() {
    for (prompt, event) in [
        ("When is my flight to Osaka?", &["flight", "osaka"][..]),
        ("When am I flying to Osaka?", &["flight", "osaka"]),
        ("What day is the plumber coming?", &["plumber"]),
        ("When is Jun getting married?", &["jun", "wedding"]),
        // A time is no part of a name, nor is what an event does.
        ("What time is my meeting on Friday?", &["meeting"]),
        ("When's my flight tomorrow?", &["flight"]),
        ("What time is dinner tonight?", &["dinner"]),
        ("Can you tell me what time my flight leaves?", &["flight"]),
        ("When does my flight land?", &["flight"]),
        (
            "What day is the boiler check booked for?",
            &["boiler", "check"],
        ),
        ("When's Jun's wedding?", &["jun", "wedding"]),
        ("Jarvis, what time is my flight?", &["flight"]),
        (
            "Can you tell me when the boiler check is?",
            &["boiler", "check"],
        ),
        ("Which day do I see the dentist?", &["dentist"]),
        // It asks when, but names nothing to search for.
        ("When is the next one?", &[]),
    ] {
        let event: Vec<String> = event.iter().map(|&word| word.to_owned()).collect();
        assert_eq!(asked_when(prompt), Some(event), "{prompt}");
    }
}

#[test]
fn what_does_not_ask_when_something_to_come_is_has_no_event() {
    for prompt in [
        "Which ramen place was it?",
        "Where is my flight from?",
        "Who is coming to the wedding?",
        // About the past, or a year the calendar is not searched to.
        "When did I fly to Osaka?",
        "When was the wedding?",
        "When is the flight in 2028?",
        // Only a tool can answer these.
        "What time is it?",
        "What day is it today?",
        "When does my timer end?",
        "How long is left?",
        // It only mentions a time.
        "I was there when it rained",
    ] {
        assert_eq!(asked_when(prompt), None, "{prompt}");
    }
}

/// A word for a kind of event is not enough to say that an event is the one.
#[test]
fn a_kind_of_event_is_not_what_names_one() {
    for word in ["flight", "wedding", "dinner", "meeting", "birthday", "trip"] {
        assert!(is_a_kind_of_event(word), "{word}");
    }
    for word in ["osaka", "jun", "plumber", "dentist"] {
        assert!(!is_a_kind_of_event(word), "{word}");
    }
}
