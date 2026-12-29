use super::{asks_about_the_code, code_model};
use crate::features::{code_questions::CodeQuestions, control::Notice};

#[test]
fn the_specs_example_sentences_go_where_the_table_says() {
    // (sentence, goes to the cloud). Q4 is `/code`, tested with the commands.
    let cases = [
        ("How does your code handle timers?", true),
        ("Why does your code force a tool call for the time?", true),
        ("Where in your code is the calendar read?", true),
        ("How do you set a timer?", false),
        ("What did I say about your code?", false),
        (
            "How does your code read my calendar, and what's on today?",
            true,
        ),
    ];
    for (sentence, cloud) in cases {
        assert_eq!(asks_about_the_code(sentence), cloud, "{sentence}");
    }
}

#[test]
fn a_question_or_a_request_to_explain_that_names_the_code_is_one() {
    for prompt in [
        "how does your code handle timers",
        "Hey Jarvis, how does your own source code work?",
        "Hey Jarvis. Explain your codebase.",
        "Can you tell me how your repo is laid out?",
        "Walk me through your source code.",
        "Please describe how your code starts.",
        "In your code, how are timers handled?",
        "Could you show me where your code reads the microphone?",
        "Is your code written in Rust?",
        "What does your code do with src/main.rs?",
        "When does your code warm the prompt cache?",
    ] {
        assert!(asks_about_the_code(prompt), "{prompt}");
    }
}

#[test]
fn everything_else_stays_at_home() {
    for prompt in [
        // The code is not named.
        "How does the code handle timers?",
        "Where is my code?",
        "How does your timer work?",
        "Explain the codebase.",
        // Another kind of code.
        "What's your code for the door?",
        "What is your code of conduct?",
        "What's your code name?",
        "What is your code word?",
        // Not a question.
        "Your code is nice.",
        "I love your code!",
        "What a lovely repo your repo is.",
        "How nice your code is!",
        "When I read your code I was surprised.",
        "Delete your code.",
        // About what was said, told or remembered.
        "Do you remember how your code works?",
        "What have I told you about your code?",
        "What was it I asked about your code?",
        "Did you change your code?",
        "What does Sam say about your code?",
        "Tell Sam how your code works.",
        "Remind me how your code works.",
        "How does your code work, like we talked about?",
        // Asks to store or forget.
        "Remember that your code is in Rust.",
        "Save this: how does your code work?",
        "Can you note that your code handles timers?",
        "How does your code work, and write that down?",
        "Forget what your code does.",
        // More than the question would be sent.
        "My door number is 12. How does your code work?",
        "How does your code work? My name is Sam.",
        "",
    ] {
        assert!(!asks_about_the_code(prompt), "{prompt}");
    }
}

#[tokio::test]
async fn code_model_lists_the_models_or_switches() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    let code = cloud.code_questions(&checkout);
    let info = |text: &str| Notice::Info(text.to_owned());

    assert_eq!(
        code_model(&code, None),
        info("Cloud models: first (in use), second. Switch with /code-model <name>.")
    );
    assert_eq!(
        code_model(&code, Some("Second")),
        info("/code now asks second (vendor/second-2) until the next start.")
    );
    assert_eq!(
        code_model(&code, Some("third")),
        info(
            "No model is called third. Cloud models: first, second (in use). \
             Switch with /code-model <name>."
        )
    );
}

#[test]
fn code_model_says_so_when_code_questions_are_off() {
    for name in [None, Some("first")] {
        assert_eq!(
            code_model(&CodeQuestions::off(), name),
            Notice::Warning(
                "Code questions are off: set OPENROUTER_API_KEY and restart me.".to_owned()
            )
        );
    }
}
