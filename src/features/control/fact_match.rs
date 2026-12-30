//! The rule "forget <detail>" uses to find a fact by what Darren said.
//!
//! Speech is transcribed loosely ("my sister name is Mia" for "has a sister named
//! Mia"), so a whole-phrase match is too strict. Instead each meaningful word of the
//! detail must begin a word of the fact.

/// Words that carry no meaning in a "forget" request and are dropped from the detail.
const FILLER_WORDS: &[&str] = &[
    "that", "my", "me", "i", "the", "a", "an", "is", "are", "was", "of", "about", "please",
    "called", "named", "you", "fact", "i'm", "im", "am", "i've", "have", "has", "had", "got",
];

/// Whether `fact` is what `detail` points at: after dropping filler words from
/// `detail`, at least one word remains and each begins some word of `fact`, ignoring
/// case and punctuation ("name" matches "named"). Speech-to-text writes a compound as
/// one word or as two, so two neighbours also count as one word, on either side
/// ("nightowl" matches "night owl"). A detail of only filler matches nothing.
pub(super) fn detail_matches_fact(detail: &str, fact: &str) -> bool {
    let mut fact_words = words(fact);
    let compounds = joined_neighbours(&fact_words);
    fact_words.extend(compounds);
    let begins_a_word = |wanted: &str| fact_words.iter().any(|word| word.starts_with(wanted));

    let wanted: Vec<String> = words(detail)
        .into_iter()
        .filter(|word| !FILLER_WORDS.contains(&word.as_str()))
        .collect();
    let compounds = joined_neighbours(&wanted);
    !wanted.is_empty()
        && wanted.iter().enumerate().all(|(index, word)| {
            let with_previous = index
                .checked_sub(1)
                .and_then(|before| compounds.get(before));
            let with_next = compounds.get(index);
            begins_a_word(word)
                || with_previous.is_some_and(|word| begins_a_word(word))
                || with_next.is_some_and(|word| begins_a_word(word))
        })
}

/// Each word written together with the one after it.
fn joined_neighbours(words: &[String]) -> Vec<String> {
    words.windows(2).map(|pair| pair.concat()).collect()
}

/// Lowercase words with punctuation removed; a possessive "'s" is dropped so
/// "sister's" and "sister" agree.
pub(crate) fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('\u{2019}', "'")
        .split(|character: char| !(character.is_alphanumeric() || character == '\''))
        .map(|word| {
            word.strip_suffix("'s")
                .unwrap_or(word)
                .trim_matches('\'')
                .to_owned()
        })
        .filter(|word| !word.is_empty())
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/fact_match_tests.rs"]
mod tests;
