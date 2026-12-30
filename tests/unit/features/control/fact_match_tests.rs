use super::detail_matches_fact;

const SISTER: &str = "The user has a sister named Mia.";
const NIGHT_OWL: &str = "The user is a night owl.";

#[rustfmt::skip]
#[test]
fn a_detail_matches_when_each_meaningful_word_starts_a_word_of_the_fact() {
    let cases: &[(&str, &str, bool)] = &[
        // The transcribed sentence from the Pi.
        ("that my sister name is Mia.", SISTER, true),
        // Whisper added a stray "you" on the Pi.
        ("that my sister's name is Mia? you", SISTER, true),
        ("my sister name is Maya please", SISTER, false),
        // Prefixes, case and punctuation.
        ("name", SISTER, true),
        ("sis", SISTER, true),
        ("MIA!", SISTER, true),
        ("mia's sister", SISTER, true),
        ("sister's mia", "The user's sister is called Mia.", true),
        ("naming", SISTER, false),
        // A word must start a fact word, not sit inside one.
        ("ister", SISTER, false),
        // Every word must match.
        ("sister brother", SISTER, false),
        // Filler words are dropped, so they neither help nor hurt.
        ("that the sister of me", SISTER, true),
        ("called", "The user lives in Leeds.", false),
        // Heard as one word on the Pi, while the fact had been written as two.
        ("that I'm a nightowl?", NIGHT_OWL, true),
        ("that I\u{2019}m a night owl", NIGHT_OWL, true),
        ("the fact im nightowl", NIGHT_OWL, true),
        ("that I am a night owl", "The user is a nightowl.", true),
        ("that I'm a nightingale", NIGHT_OWL, false),
        ("nightuser", NIGHT_OWL, false),
        // He says "I have", the fact says "has".
        ("that I have a job", "The user has a job.", true),
        ("that I've got a job", "The user has a job.", true),
        // Nothing left after the filler: no match.
        ("that I'm", NIGHT_OWL, false),
        ("the fact that I have", NIGHT_OWL, false),
        ("that", SISTER, false),
        ("that my is a please", SISTER, false),
        ("", SISTER, false),
        ("...", SISTER, false),
        // Unmatched details.
        ("parrot", SISTER, false),
    ];
    for (detail, fact, expected) in cases {
        assert_eq!(detail_matches_fact(detail, fact), *expected, "{detail:?} vs {fact:?}");
    }
}
