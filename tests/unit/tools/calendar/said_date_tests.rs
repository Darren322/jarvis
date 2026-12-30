use super::{SaidDate, When};

#[test]
fn a_month_or_a_date_is_read_from_what_he_said() {
    use When::*;
    for (said, when, day) in [
        // Calendar 09, M1 to M5.
        ("What's on my calendar next month?", NextMonth, None),
        ("What do I have in March?", March, None),
        ("Am I free on January 5th?", January, Some(5)),
        ("What's on the 20th?", ThisMonth, Some(20)),
        ("Do I have anything on Friday the 8th?", Friday, Some(8)),
        // Other ways to say a date.
        ("Am I free on the 5th of January?", January, Some(5)),
        ("Am I free on 5 January?", January, Some(5)),
        ("What's on January the twenty first?", January, Some(21)),
        ("What's on the twenty-first of May?", May, Some(21)),
        ("What's on the thirtieth?", ThisMonth, Some(30)),
        ("What's on December 31?", December, Some(31)),
        ("What's on the first of next month?", NextMonth, Some(1)),
        ("Am I free on Friday the 8th of January?", January, Some(8)),
        ("Am I busy on Monday, January 4th at 3?", January, Some(4)),
        ("Is the 20th free?", ThisMonth, Some(20)),
        ("What does May look like?", May, None),
        ("Anything on the 5th in the evening?", ThisMonth, Some(5)),
        ("Is there a February 30th?", February, Some(30)),
    ] {
        assert_eq!(
            SaidDate::in_prompt(said),
            Some(SaidDate { when, day }),
            "{said}"
        );
    }
}

#[test]
fn nothing_is_read_where_no_single_coming_date_is_named() {
    for said in [
        "What's on today?",
        "Am I free on Friday?",
        "Am I free on Friday 8 pm?",
        "May I ask you something?",
        "What may I have on Friday?",
        "When is April's birthday?",
        "Do I have lunch with June?",
        "When is my first meeting?",
        "Where is the second meeting?",
        "Is it on the 20th floor?",
        "What's on January 32nd?",
        "What's on the 0th?",
        "What did I do last month?",
        "What did I have last March?",
        "What's on in March 2028?",
        "Am I free from January 5th to January 8th?",
        "Am I free on the 5th or the 8th?",
        "",
    ] {
        assert_eq!(SaidDate::in_prompt(said), None, "{said}");
    }
}
