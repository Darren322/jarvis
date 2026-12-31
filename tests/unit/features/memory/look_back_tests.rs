use jiff::{
    Timestamp,
    tz::{self, TimeZone},
};

use crate::features::assistant::LookBackCandidate;
use crate::storage::{MemoryId, MemoryKind, RecalledMemory, SourceId, SourceKind};

use super::{Bar, Candidates, Looked, UNASKED_BAR, day_said, judge, query};

const UTC: TimeZone = TimeZone::UTC;

fn at(text: &str) -> Timestamp {
    text.parse().expect("a test time parses")
}

/// Thursday, 31 December 2026, noon.
fn now() -> Timestamp {
    at("2026-12-31T12:00:00Z")
}

/// Darren's own words, said three days before [`now`], as storage hydrates them.
fn told(id: i64, text: &str) -> RecalledMemory {
    RecalledMemory {
        id: MemoryId(id),
        source_id: SourceId(id),
        source_kind: SourceKind::Conversation,
        source_name: None,
        source_created_at_unix_ms: at("2026-12-28T09:00:00Z").as_millisecond(),
        kind: MemoryKind::Excerpt,
        text: text.to_owned(),
        exchange_user_text: None,
    }
}

/// Each memory with its cosine and whether it holds every word of the prompt.
fn judged(
    prompt: &str,
    memories: Vec<(RecalledMemory, f32, bool)>,
    excluded: &[SourceId],
) -> Looked {
    let candidates = Candidates {
        keyword: memories
            .iter()
            .filter(|(_, _, has_words)| *has_words)
            .map(|(memory, _, _)| memory.id)
            .collect(),
        semantic: memories
            .iter()
            .map(|(memory, cosine, _)| (memory.id, *cosine))
            .collect(),
    };
    let hydrated = memories.into_iter().map(|(memory, _, _)| memory).collect();
    judge(
        UNASKED_BAR,
        prompt,
        now(),
        &UTC,
        &candidates,
        hydrated,
        excluded,
    )
}

fn texts(looked: &Looked) -> Vec<&str> {
    looked
        .documents
        .iter()
        .map(|document| document.text.as_str())
        .collect()
}

const RAMEN: &str = "I liked that ramen place in Hapjeong.";
const ASKED: &str = "Which ramen place was it?";

#[test]
fn a_match_is_strong_from_the_cosine_floor_with_or_without_the_words() {
    let floor = UNASKED_BAR.cosine_with_words;
    // (cosine, every word of the prompt is in it, brought up)
    let cases = [
        (floor, true, true),
        (floor - 0.0001, true, false),
        (floor, false, true),
        (floor - 0.0001, false, false),
    ];
    for (cosine, has_words, is_brought_up) in cases {
        let looked = judged(ASKED, vec![(told(1, RAMEN), cosine, has_words)], &[]);
        assert_eq!(
            looked.documents.len(),
            usize::from(is_brought_up),
            "cosine {cosine}, words {has_words}"
        );
        assert_eq!(looked.source_ids.len(), looked.documents.len());
        assert_eq!(
            looked.candidates,
            vec![LookBackCandidate {
                source: SourceId(1),
                cosine,
                has_all_words: has_words,
                is_strong: is_brought_up,
            }]
        );
    }
}

#[test]
fn a_bar_may_let_a_near_enough_cosine_stand_alone() {
    let bar = Bar {
        cosine_with_words: 0.75,
        cosine_alone: Some(0.9),
    };
    let cases = [(0.9, true), (0.8999, false)];
    for (cosine, is_strong) in cases {
        assert_eq!(
            bar.strong(MemoryId(1), cosine, false).is_some(),
            is_strong,
            "cosine {cosine}"
        );
    }
}

#[test]
fn only_what_darren_himself_told_is_brought_up() {
    let import = RecalledMemory {
        source_kind: SourceKind::Import,
        source_name: Some("food.md".to_owned()),
        ..told(1, RAMEN)
    };
    let extracted = RecalledMemory {
        kind: MemoryKind::Fact,
        ..told(1, RAMEN)
    };
    let exchange = RecalledMemory {
        exchange_user_text: Some("I liked a ramen place.".to_owned()),
        ..told(1, RAMEN)
    };
    let cases = [
        ("an import", import),
        ("an extracted fact", extracted),
        ("an exchange", exchange),
        ("a question", told(1, "Where is that ramen place?")),
        ("a request", told(1, "Tell me about a ramen place")),
        ("the prompt again", told(1, "which ramen place was it")),
    ];
    for (label, memory) in cases {
        let looked = judged(ASKED, vec![(memory, 0.95, true)], &[]);
        assert!(looked.documents.is_empty(), "{label}");
        assert!(looked.candidates.is_empty(), "{label}");
    }
}

#[test]
fn what_the_conversation_holds_is_not_brought_up_again() {
    let looked = judged(ASKED, vec![(told(4, RAMEN), 0.95, true)], &[SourceId(4)]);
    assert!(looked.documents.is_empty());
    assert!(looked.candidates.is_empty());
}

#[test]
fn the_second_memory_must_be_strong_too_and_a_third_is_left_out() {
    let weak = judged(
        ASKED,
        vec![
            (told(1, RAMEN), 0.9, true),
            (told(2, "The ramen queue was long."), 0.7, true),
        ],
        &[],
    );
    assert_eq!(texts(&weak), [RAMEN]);

    let three = judged(
        ASKED,
        vec![
            (told(1, "The ramen place was Ichiran."), 0.90, true),
            (told(2, "The ramen place is in Hapjeong."), 0.85, true),
            (told(3, "The ramen place was closed."), 0.80, true),
        ],
        &[],
    );
    assert_eq!(three.documents.len(), 2);
    assert_eq!(three.source_ids.len(), 2);
    assert_eq!(three.candidates.len(), 3);
}

#[test]
fn the_nearest_five_are_reported() {
    let memories = (1..=6)
        .map(|id| {
            let cosine = 0.5 + id as f32 / 100.0;
            (told(id, &format!("I saw film {id}.")), cosine, false)
        })
        .collect();
    let looked = judged("Which film did I see?", memories, &[]);
    let sources: Vec<i64> = looked.candidates.iter().map(|one| one.source.0).collect();
    assert_eq!(sources, [6, 5, 4, 3, 2]);
}

#[test]
fn what_is_brought_up_says_when_he_told_it() {
    let looked = judged(ASKED, vec![(told(7, RAMEN), 0.9, true)], &[]);
    assert_eq!(
        looked.documents[0].to_string(),
        "<file id: 7>\n<metadata note: \"the user told you this\" start: \"On Monday you told \
         me\" />\nI liked that ramen place in Hapjeong.\n</file>\n"
    );
}

#[test]
fn a_memory_that_does_not_fit_1024_bytes_is_left_out() {
    let overhead = judged(ASKED, vec![(told(1, "I ate ramen."), 0.9, true)], &[]).documents[0]
        .to_string()
        .len()
        - "I ate ramen.".len();
    for (bytes, is_kept) in [(1024, true), (1025, false)] {
        let text = format!("I ate {}", "r".repeat(bytes - overhead - "I ate ".len()));
        let looked = judged(ASKED, vec![(told(1, &text), 0.9, true)], &[]);
        assert_eq!(looked.documents.len(), usize::from(is_kept), "{bytes}");
    }
}

#[test]
fn the_day_is_worded_from_the_stored_time() {
    // Now is Thursday, 31 December 2026.
    let cases = [
        ("2026-12-31T00:00:00Z", "Today"),
        ("2026-12-30T23:59:59Z", "Yesterday"),
        ("2026-12-30T00:00:00Z", "Yesterday"),
        ("2026-12-29T23:59:59Z", "On Tuesday"),
        ("2026-12-25T00:00:00Z", "On Friday"),
        ("2026-12-24T23:59:59Z", "On 24 December"),
        ("2026-01-02T12:00:00Z", "On 2 January"),
        ("2025-12-31T12:00:00Z", "On 31 December 2025"),
        // The Pi has no battery clock: a time ahead of now is still worded.
        ("2027-01-01T12:00:00Z", "On 1 January 2027"),
    ];
    for (said_at, expected) in cases {
        assert_eq!(day_said(at(said_at), now(), &UTC), expected, "{said_at}");
    }
}

#[test]
fn the_day_is_the_day_where_darren_is() {
    let singapore = TimeZone::fixed(tz::offset(8));
    // 17:00 UTC on Wednesday is already Thursday there, which is today.
    assert_eq!(
        day_said(at("2026-12-30T17:00:00Z"), now(), &singapore),
        "Today"
    );
}

#[test]
fn only_a_question_is_looked_back_on_and_the_weather_is_the_webs() {
    let cases = [
        (ASKED, true),
        ("Where does my sister live?", true),
        ("What's the weather tomorrow?", false),
        ("Is there a forecast for Sunday?", false),
        ("Will it rain today?", false),
        ("Is it going to snow?", false),
        // "train" and "Rainer" are not rain.
        ("When is my train?", true),
        ("Where does Rainer live?", true),
        // Told or ordered, not asked.
        ("I parked on level 2 today.", false),
        ("Tell me a joke about plumbers", false),
        // No word to look for.
        ("What is it?", false),
        ("Jarvis, again please", false),
    ];
    for (prompt, is_searched) in cases {
        assert_eq!(query(prompt).is_some(), is_searched, "{prompt}");
    }
}

#[test]
fn a_look_back_requires_the_subject_words_and_not_the_call_by_name() {
    let asked = query("Hey Jarvis, which ramen place was it?").expect("there are words");
    assert_eq!(asked.keywords, "\"ramen\" \"place\"");
    assert_eq!(asked.topic, "which ramen place was it");
}
