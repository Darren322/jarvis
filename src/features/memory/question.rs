//! What is a question. A search passes over memories that only ask, and the noting
//! of facts reads only what is left when the asking is taken out: "anything I can do
//! in Korea" was noted as "The user can do anything in Korea." (memory-quality 12).

/// The words of `text`, split on anything that is not a letter or digit, each
/// with the byte where it starts.
pub(super) fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut next_start = 0;
    text.split_inclusive(|c: char| !c.is_alphanumeric())
        .filter_map(move |piece| {
            let start = next_start;
            next_start += piece.len();
            let word = piece.trim_end_matches(|c: char| !c.is_alphanumeric());
            (!word.is_empty()).then_some((start, word))
        })
}

/// The length in words of the longest of `phrases` that `words` starts with.
pub(super) fn longest_phrase(phrases: &[&str], words: &[String]) -> Option<usize> {
    phrases
        .iter()
        .filter_map(|phrase| {
            let mut rest = words.iter();
            phrase
                .split(' ')
                .all(|part| rest.next().is_some_and(|word| word == part))
                .then(|| words.len() - rest.len())
        })
        .max()
}

/// `words` without a leading "hey" and "jarvis".
pub(super) fn after_address(mut words: &[String]) -> &[String] {
    if let [first, tail @ ..] = words
        && first == "hey"
    {
        words = tail;
    }
    if let [first, tail @ ..] = words
        && first == "jarvis"
    {
        words = tail;
    }
    words
}

/// Words that ask for one thing. Bare at the edge of a search they are trimmed.
pub(super) const QUESTION_WORDS: &[&str] = &["what", "when", "where", "who", "why", "how", "which"];

/// Who a question asks about, as in "do you" or "where did we".
const PRONOUNS: &[&str] = &["i", "you", "we", "he", "she", "they"];
/// What else can be the subject after "is" or "can", and what, with [`PRONOUNS`],
/// makes a question word open a statement: "what a day", "where my sister lives".
const OTHER_SUBJECTS: &[&str] = &[
    "it", "this", "that", "there", "the", "my", "your", "our", "his", "her", "their",
];
/// Openers with no statement reading: a question word typed without its
/// apostrophe.
const ALWAYS_ASKING_WORDS: &[&str] = &["whats", "wheres", "whens", "whos", "hows", "whose"];
/// Also imperatives, or said with the "I" left out ("did my taxes").
const DO_AND_HAVE: &[&str] = &["do", "does", "did", "have", "has", "had"];
/// Also said with the "it" left out ("was the best day").
const PAST_BE: &[&str] = &["am", "was", "were"];
const BE_AND_MODALS: &[&str] = &[
    "is", "are", "can", "could", "will", "would", "shall", "should", "may", "might", "must",
];
/// What [`words`] leaves of "don't", "isn't" and the like before their "t".
const NEGATED_AUXILIARIES: &[&str] = &[
    "don", "doesn", "didn", "haven", "hasn", "hadn", "isn", "aren", "wasn", "weren", "can",
    "couldn", "won", "wouldn", "shouldn",
];
/// Abbreviations whose full stop ends no sentence.
const TITLES: &[&str] = &["dr", "mr", "mrs", "ms", "prof"];

/// Whether `text` asks and states nothing: every sentence ends in "?", or it is
/// one sentence that opens as a question, since typed prompts often have no "?".
/// A statement inside a question ("did you know ...?") goes with it.
pub(super) fn is_only_question(text: &str) -> bool {
    let spans = words(text).collect::<Vec<_>>();
    let lowercase = spans
        .iter()
        .map(|(_, word)| word.to_lowercase())
        .collect::<Vec<_>>();
    let unaddressed = after_address(&lowercase);
    let Some(&(start, _)) = spans.get(lowercase.len() - unaddressed.len()) else {
        return false;
    };
    let sentences = sentences(&text[start..]);
    sentences.iter().all(|sentence| ends_asking(sentence))
        || sentences.len() == 1 && opens_as_question(unaddressed)
}

/// The sentences of `text` that have a word, each with what ends it. A sentence
/// ends at a run of ".", "!" and "?" or at a line break. A full stop ends none
/// between two digits ("3.30") or after a title ("Dr. Lee").
fn sentences(text: &str) -> Vec<&str> {
    let mut sentences = Vec::new();
    let mut start = 0;
    for (at, mark) in text.match_indices(['.', '!', '?', '\n']) {
        let end = at + mark.len();
        let next = text[end..].chars().next();
        let ends_here = match mark {
            "\n" => true,
            // Only the last of a run such as "?!" ends the sentence.
            _ if matches!(next, Some('.' | '!' | '?')) => false,
            "." => {
                let in_number = text[..at].ends_with(|c: char| c.is_ascii_digit())
                    && next.is_some_and(|next| next.is_ascii_digit());
                !in_number && !ends_in_title(&text[start..at])
            }
            _ => true,
        };
        if ends_here {
            sentences.push(&text[start..end]);
            start = end;
        }
    }
    sentences.push(&text[start..]);
    sentences.retain(|sentence| sentence.contains(char::is_alphanumeric));
    sentences
}

fn ends_in_title(text: &str) -> bool {
    words(text)
        .last()
        .is_some_and(|(_, word)| TITLES.contains(&word.to_lowercase().as_str()))
}

/// Whether a "?" follows the last word of `sentence`.
fn ends_asking(sentence: &str) -> bool {
    sentence
        .rsplit(char::is_alphanumeric)
        .next()
        .is_some_and(|end| end.contains('?'))
}

/// Whether `words` open a question rather than a statement. Where both could,
/// this says no: a kept question costs a place, a skipped statement loses what
/// Darren said.
fn opens_as_question(words: &[String]) -> bool {
    let word = |at: usize| words.get(at).map_or("", String::as_str);
    let (first, second) = (word(0), word(1));
    let is_pronoun = |word: &str| PRONOUNS.contains(&word);
    let is_subject = |word: &str| is_pronoun(word) || OTHER_SUBJECTS.contains(&word);

    if second == "t" {
        let subject = word(2);
        return NEGATED_AUXILIARIES.contains(&first) && (is_pronoun(subject) || subject == "it");
    }
    let is_auxiliary = |word: &str| {
        [DO_AND_HAVE, PAST_BE, BE_AND_MODALS]
            .iter()
            .any(|auxiliaries| auxiliaries.contains(&word))
    };
    let asks_at_once = second == "s" || is_auxiliary(second);
    if first == "when" {
        // "when I was ..." tells; "when is ..." asks.
        return asks_at_once;
    }
    if QUESTION_WORDS.contains(&first) {
        if is_subject(second) || matches!(second, "a" | "an") {
            return false;
        }
        // These words open statements too ("what great news"), so one needs a
        // verb that asks: next to it ("where is"; not "which is why"), or later,
        // before who is asked about ("what film did you").
        return first != "which" && asks_at_once
            || words
                .windows(2)
                .any(|pair| is_auxiliary(&pair[0]) && (is_pronoun(&pair[1]) || pair[1] == "it"));
    }
    if DO_AND_HAVE.contains(&first) {
        return is_pronoun(second) || second == "it" && matches!(first, "does" | "has");
    }
    if PAST_BE.contains(&first) {
        return is_pronoun(second) || second == "it";
    }
    if BE_AND_MODALS.contains(&first) {
        return is_subject(second);
    }
    ALWAYS_ASKING_WORDS.contains(&first)
}

/// Words before a sentence that change nothing about whether it asks. A sentence
/// of these alone says nothing.
const LEAD_INS: &[&str] = &[
    "hey", "hi", "hello", "jarvis", "ok", "okay", "so", "and", "oh", "um", "well", "right",
    "alright", "please",
];
/// Ways of asking Jarvis to do something, before what he is to do.
const REQUEST_LEADS: &[&str] = &[
    "can you",
    "could you",
    "will you",
    "would you",
    "i want you to",
    "i need you to",
];
/// After one of [`REQUEST_LEADS`], these tell Jarvis something to keep.
const TELLS_AFTER_A_LEAD: &[&str] = &[
    "call me",
    "remember that",
    "remember i",
    "remember my",
    "note that",
    "keep in mind",
    "know",
];
/// Sentences that ask or command, by how they start. At least two words where one
/// could start a statement: "play tennis on Mondays".
const ASKING_OPENERS: &[&str] = &[
    // Questions.
    "what to",
    "what about",
    "where to",
    "when to",
    "how to",
    "how about",
    "how come",
    "anything on",
    "anything new",
    "anything else",
    "anything fun",
    "anything interesting",
    "anything happening",
    "anything planned",
    "any news",
    "any idea",
    "any ideas",
    "any chance",
    "any plans",
    "any tips",
    "any suggestions",
    "any recommendations",
    "i wonder",
    "i was wondering",
    "i want to know",
    "i d like to know",
    // Commands.
    "tell me",
    "show me",
    "read me",
    "give me",
    "remind me",
    "wake me",
    "find me",
    "find out",
    "help me",
    "make me a",
    "make me some",
    "set a",
    "set an",
    "set the",
    "set my",
    "start a timer",
    "stop the",
    "cancel the",
    "cancel my",
    "play some",
    "play the",
    "turn on",
    "turn off",
    "turn the",
    "open the",
    "open my",
    "close the",
    "look up",
    "search the web",
    "search online",
    "search for",
    "recommend",
    "suggest",
    "explain",
];
/// With "I can" and the like after them these ask for ideas: "anything I can do in
/// Korea".
const OPEN_WORDS: &[&str] = &[
    "anything",
    "something",
    "anywhere",
    "somewhere",
    "things",
    "places",
    "stuff",
];
/// A verb that makes a statement of it after all: "anything I can cook is spicy".
const STATING_VERBS: &[&str] = &[
    "is", "are", "was", "were", "makes", "make", "has", "have", "includes",
];
/// Measures after "how", which ask unless he goes on about himself ("how much I
/// love my sister").
const MEASURES: &[&str] = &["much", "many", "long", "far", "often"];
/// How a clause about his own life starts.
const HIS_OWN: &[&str] = &["i", "my", "we", "our"];
/// Words that start a clause with no comma before them.
const CLAUSE_JOINTS: &[&str] = &["because", "but"];
/// A statement that starts with one of these needs the sentence before it: "Do you
/// know Mia? She's my sister."
const POINTS_BACK: &[&str] = &["she", "he", "they", "it", "that"];

/// What `text` states, for the noting of facts: its sentences without those that
/// only ask or command. Empty when nothing is left. A statement dropped here is
/// lost, so where a sentence could be either it stays, for the model to judge.
/// Wider than [`is_only_question`], which a search uses.
pub(super) fn stated(text: &str) -> String {
    let sentences = sentences(text);
    let mut kept = vec![false; sentences.len()];
    let mut next_points_back = false;
    for (at, sentence) in sentences.iter().enumerate().rev() {
        let words = lowercase_words(sentence);
        let words = after_lead_ins(&words);
        let is_stated = states(sentence);
        kept[at] = is_stated || next_points_back && !words.is_empty();
        next_points_back = is_stated
            && words
                .first()
                .is_some_and(|word| POINTS_BACK.contains(&word.as_str()));
    }
    sentences
        .iter()
        .zip(kept)
        .filter_map(|(sentence, is_kept)| is_kept.then_some(*sentence))
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Whether `sentence` tells something, if only in one of its clauses: "what can I
/// cook, I'm vegetarian".
fn states(sentence: &str) -> bool {
    let words = lowercase_words(sentence);
    let words = after_lead_ins(&words);
    if words.is_empty() {
        return false;
    }
    let tells = match longest_phrase(REQUEST_LEADS, words) {
        Some(length) => {
            longest_phrase(TELLS_AFTER_A_LEAD, after_lead_ins(&words[length..])).is_some()
        }
        None => longest_phrase(&["did you know"], words).is_some(),
    };
    // A sentence of one clause is judged whole: its "?" decides.
    let clauses = clauses(sentence);
    tells
        || !(ends_asking(sentence) || asks_or_commands(sentence))
        || clauses.len() > 1 && clauses.into_iter().any(tells_of_himself)
}

fn lowercase_words(text: &str) -> Vec<String> {
    words(text).map(|(_, word)| word.to_lowercase()).collect()
}

fn after_lead_ins(words: &[String]) -> &[String] {
    let first = words
        .iter()
        .position(|word| !LEAD_INS.contains(&word.as_str()))
        .unwrap_or(words.len());
    &words[first..]
}

/// The clauses of `sentence`, without leading ones that are only [`LEAD_INS`].
fn clauses(sentence: &str) -> Vec<&str> {
    sentence
        .split([',', ';', ':', '\u{2013}', '\u{2014}'])
        .flat_map(|part| {
            let joint = words(part)
                .find(|(_, word)| CLAUSE_JOINTS.contains(&word.to_lowercase().as_str()))
                .map_or(part.len(), |(start, _)| start);
            let (before, after) = part.split_at(joint);
            // The joint itself is no part of the clause it starts.
            [before, after.trim_start_matches(char::is_alphanumeric)]
        })
        .filter(|clause| clause.contains(char::is_alphanumeric))
        .skip_while(|clause| after_lead_ins(&lowercase_words(clause)).is_empty())
        .collect()
}

fn tells_of_himself(clause: &str) -> bool {
    let words = lowercase_words(clause);
    after_lead_ins(&words)
        .first()
        .is_some_and(|word| HIS_OWN.contains(&word.as_str()))
        && !asks_or_commands(clause)
}

/// Whether `sentence` opens as a question or a command, whatever ends it.
fn asks_or_commands(sentence: &str) -> bool {
    let lowercase = lowercase_words(sentence);
    let opening = after_lead_ins(&lowercase);
    let word = |at: usize| opening.get(at).map_or("", String::as_str);
    let is_subject = |word: &str| PRONOUNS.contains(&word) || OTHER_SUBJECTS.contains(&word);
    let is_auxiliary = |word: &str| {
        [DO_AND_HAVE, PAST_BE, BE_AND_MODALS]
            .iter()
            .any(|auxiliaries| auxiliaries.contains(&word))
    };
    if opens_as_question(opening)
        || longest_phrase(ASKING_OPENERS, opening).is_some()
        || longest_phrase(REQUEST_LEADS, opening).is_some()
    {
        return true;
    }
    match word(0) {
        first if OPEN_WORDS.contains(&first) => {
            matches!(word(1), "i" | "we")
                && BE_AND_MODALS.contains(&word(2))
                && !opening
                    .iter()
                    .any(|word| STATING_VERBS.contains(&word.as_str()))
        }
        // "how old is my sister", "how much is a present", "how many people ..."
        "how" => {
            is_auxiliary(word(2)) || MEASURES.contains(&word(1)) && !HIS_OWN.contains(&word(2))
        }
        // "who won the match", but not "who I like is Sam".
        "who" => !word(1).is_empty() && !is_subject(word(1)),
        // "what time is my flight"
        "what" | "which" => !is_subject(word(1)) && is_auxiliary(word(2)) && is_subject(word(3)),
        // "is Mia coming": only the capital tells a name from "is allergic to nuts".
        "is" | "are" | "does" | "can" | "could" | "would" | "should" => words(sentence)
            .nth(lowercase.len() - opening.len() + 1)
            .is_some_and(|(_, word)| word.starts_with(char::is_uppercase)),
        _ => false,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/memory/question_tests.rs"]
mod tests;
