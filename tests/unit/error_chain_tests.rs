use super::error_chain;

#[derive(Debug, thiserror::Error)]
enum Outer {
    #[error("speech synthesis failed")]
    Synthesis(#[source] Inner),
    #[error("speech is unavailable")]
    Plain,
}

#[derive(Debug, thiserror::Error)]
#[error("tts synthesis timed out")]
struct Inner;

#[test]
fn a_warning_names_every_cause_in_the_error_chain() {
    let cases = [
        (
            Outer::Synthesis(Inner),
            "speech synthesis failed: tts synthesis timed out",
        ),
        (Outer::Plain, "speech is unavailable"),
    ];
    for (error, expected) in cases {
        assert_eq!(error_chain(&error), expected);
    }
}
