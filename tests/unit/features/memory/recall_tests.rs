use jiff::tz::{self, TimeZone};

use crate::storage::{MemoryId, MemoryKind, RecalledMemory, SourceId, SourceKind, Speaker};

use super::{
    BGE_MIN_COSINE, Candidates, RecallMode, is_only_question, keyword_query, select_context, topic,
};

const UTC: TimeZone = TimeZone::UTC;
/// 14 December 2026, 23:30 UTC.
const SAID_AT_UNIX_MS: i64 = 1_797_291_000_000;

/// An exchange memory, as storage hydrates it.
fn exchange(id: i64, asked: &str, reply: &str) -> RecalledMemory {
    RecalledMemory {
        source_created_at_unix_ms: SAID_AT_UNIX_MS,
        exchange_user_text: Some(asked.to_owned()),
        ..memory(id, id, &format!("User: {asked}\nJarvis: {reply}"))
    }
}

/// The documents for exchanges whose replies are `replies`, rendered.
fn rendered_exchanges(replies: &[&str]) -> Vec<String> {
    let hydrated = (1..)
        .zip(replies)
        .map(|(id, reply)| exchange(id, "Which film?", reply))
        .collect::<Vec<_>>();
    let ordered = hydrated.iter().map(|memory| memory.id).collect::<Vec<_>>();
    let (documents, _) = select_context("", &UTC, &ordered, &[], hydrated, &[]);
    documents.iter().map(ToString::to_string).collect()
}

fn memory(id: i64, source: i64, text: &str) -> RecalledMemory {
    RecalledMemory {
        id: MemoryId(id),
        source_id: SourceId(source),
        source_kind: SourceKind::Conversation,
        source_name: None,
        source_created_at_unix_ms: 1_000,
        kind: MemoryKind::Excerpt,
        text: text.to_owned(),
        exchange_user_text: None,
    }
}

#[test]
fn keyword_query_quotes_substantive_terms_only() {
    assert_eq!(
        keyword_query("What is my cat's name?").as_deref(),
        Some("\"cat\" \"name\"")
    );
    assert_eq!(keyword_query("what is it?"), None);
    // One-character terms are dropped; two characters are the shortest kept.
    assert_eq!(keyword_query("x go").as_deref(), Some("\"go\""));
    assert_eq!(keyword_query("   "), None);
}

#[test]
fn keyword_query_cannot_inject_fts_syntax() {
    let query = keyword_query("cat\" OR NEAR(dog*) -x").expect("terms remain");
    assert_eq!(query, "\"cat\" \"near\" \"dog\"");
    assert!(!query.contains('*') && !query.contains('('));
}

#[test]
fn fusion_rewards_agreement_and_drops_weak_semantic_matches() {
    let candidates = Candidates {
        keyword: vec![MemoryId(1), MemoryId(2)],
        semantic: vec![
            (MemoryId(2), 0.9),
            (MemoryId(3), BGE_MIN_COSINE),
            (MemoryId(4), BGE_MIN_COSINE - 0.01),
        ],
    };
    assert_eq!(
        candidates.fused(),
        vec![MemoryId(2), MemoryId(1), MemoryId(3)]
    );
}

#[test]
fn context_follows_fused_order_and_skips_excluded_and_duplicate_text() {
    let ordered = [MemoryId(3), MemoryId(1), MemoryId(2), MemoryId(4)];
    let hydrated = vec![
        memory(1, 10, "My cat is Miso."),
        memory(2, 20, "my   CAT is miso."),
        memory(3, 30, "Already in history."),
        // Memory 4 was forgotten after search, so it is missing here.
    ];

    let (documents, sources) = select_context("", &UTC, &ordered, &[], hydrated, &[SourceId(30)]);

    assert_eq!(documents.len(), 1);
    assert_eq!(documents[0].id, "1");
    assert_eq!(documents[0].additional_props["source"], "conversation");
    assert_eq!(sources, vec![SourceId(10)]);
}

#[test]
fn the_kept_memories_come_out_oldest_first_whichever_matched_best() {
    // (said at, by the best match and by the other one) -> the ids in order
    for (best_said_at, other_said_at, order) in [
        (10, 20, ["1", "2"]),
        (20, 10, ["2", "1"]),
        (10, 10, ["1", "2"]),
    ] {
        let said = |id, said_at| RecalledMemory {
            source_created_at_unix_ms: said_at,
            ..memory(id, id, &format!("I parked on level {id}"))
        };
        let hydrated = vec![said(1, best_said_at), said(2, other_said_at)];
        let ordered = [MemoryId(1), MemoryId(2)];

        let (documents, _) = select_context("", &UTC, &ordered, &ordered, hydrated, &[]);

        let ids = documents
            .iter()
            .map(|document| document.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(ids, order, "best {best_said_at}, other {other_said_at}");
    }
}

#[test]
fn a_search_keeps_at_most_two_memories() {
    // The last accepted count (2) and the first rejected one (3), plus fewer.
    for (available, kept) in [(1, 1), (2, 2), (3, 2), (6, 2)] {
        let ordered = (1..=available).map(MemoryId).collect::<Vec<_>>();
        let hydrated = (1..=available)
            .map(|id| memory(id, id, &format!("memory number {id}")))
            .collect();
        let (documents, sources) = select_context("", &UTC, &ordered, &[], hydrated, &[]);
        assert_eq!(documents.len(), kept, "{available} available");
        assert_eq!(sources.len(), kept, "{available} available");
    }
}

#[test]
fn a_search_keeps_at_most_1024_bytes_of_documents() {
    // The bytes counted are the rendered document, so measure its fixed overhead.
    let (probe, _) = select_context("", &UTC, &[MemoryId(1)], &[], vec![memory(1, 1, "x")], &[]);
    let overhead = probe[0].to_string().len() - 1;
    // Two documents of 512 bytes each: 1,024 in total.
    let text_of = |letter: &str, extra: usize| letter.repeat(512 - overhead + extra);
    let ordered = [MemoryId(1), MemoryId(2)];

    let exactly = vec![
        memory(1, 1, &text_of("a", 0)),
        memory(2, 2, &text_of("b", 0)),
    ];
    let (documents, _) = select_context("", &UTC, &ordered, &[], exactly, &[]);
    assert_eq!(documents.len(), 2);
    assert_eq!(
        documents.iter().map(|d| d.to_string().len()).sum::<usize>(),
        1024
    );

    // One byte more: the second no longer fits.
    let one_over = vec![
        memory(1, 1, &text_of("a", 0)),
        memory(2, 2, &text_of("b", 1)),
    ];
    let (documents, _) = select_context("", &UTC, &ordered, &[], one_over, &[]);
    assert_eq!(documents.len(), 1);

    // A document too big for the budget is skipped, and a smaller one after it still fits.
    let oversized = vec![memory(1, 1, &text_of("a", 600)), memory(2, 2, "small")];
    let (documents, _) = select_context("", &UTC, &ordered, &[], oversized, &[]);
    assert_eq!(documents.len(), 1);
    assert_eq!(documents[0].id, "2");
}

#[rustfmt::skip]
#[test]
fn the_second_place_goes_to_the_newest_other_keyword_match() {
    const STATED: &str = "statement";
    const ASKED: &str = "Where did I park?";
    // (case, memories in fused order as (id, said at, text), keyword matches, kept)
    type Case = (&'static str, &'static [(i64, i64, &'static str)], &'static [i64], [i64; 2]);
    let cases: &[Case] = &[
        ("the best match, then the newest over an older one ranked higher",
            &[(1, 20, STATED), (2, 10, STATED), (3, 30, STATED)], &[1, 2, 3], [1, 3]),
        ("an older best match is kept beside two newer ones",
            &[(1, 10, STATED), (2, 20, STATED), (3, 30, STATED)], &[1, 2, 3], [1, 3]),
        ("a newer match by meaning alone takes no keyword match's place",
            &[(1, 20, STATED), (2, 30, STATED), (3, 10, STATED)], &[1, 3], [1, 3]),
        ("with no other keyword match the fused order stands",
            &[(1, 20, STATED), (2, 10, STATED), (3, 30, STATED)], &[1], [1, 2]),
        ("equal times keep the fused order",
            &[(1, 10, STATED), (3, 20, STATED), (2, 20, STATED)], &[2, 1, 3], [1, 3]),
        ("a question ranked first is not the best match",
            &[(1, 40, ASKED), (2, 10, STATED), (3, 20, STATED), (4, 30, STATED)], &[1, 2, 3, 4], [2, 4]),
    ];
    let ids = |ids: &[i64]| ids.iter().copied().map(MemoryId).collect::<Vec<_>>();
    for (case, fused, keyword, kept) in cases {
        let hydrated = fused
            .iter()
            .map(|&(id, said_at, text)| {
                // Statements differ, so none is skipped as a repeat of another.
                let text = if text == STATED { format!("{STATED} {id}") } else { text.to_owned() };
                RecalledMemory { source_created_at_unix_ms: said_at, ..memory(id, id, &text) }
            })
            .collect();
        let ordered = fused.iter().map(|&(id, ..)| MemoryId(id)).collect::<Vec<_>>();

        let (_, sources) = select_context("", &UTC, &ordered, &ids(keyword), hydrated, &[]);

        assert_eq!(sources, kept.map(SourceId), "{case}");
    }
}

#[rustfmt::skip]
#[test]
fn a_prompt_asks_for_a_search_only_by_a_whole_word_trigger_phrase() {
    let cases: &[(&str, bool)] = &[
        // Every trigger phrase.
        ("Do you remember my cat?", true),
        ("recall my cat's name", true),
        ("What did we decide last time?", true),
        ("what did I tell you about Tokyo", true),
        ("What did I say about the budget?", true),
        ("Did I tell you where I parked?", true),
        // Case does not matter.
        ("REMEMBER the cat", true),
        ("LaSt TiMe we spoke", true),
        ("WHAT DID I TELL YOU", true),
        // Punctuation and extra spaces between the words of a phrase do not defeat it.
        ("Last  time, we met", true),
        ("last-time", true),
        ("what did I tell... you?", true),
        ("what   did I\tsay", true),
        ("(remember)", true),
        // A phrase inside a longer word is not a match.
        ("I am remembering the cat", false),
        ("It was recalled last week", false),
        ("Remembrance Day", false),
        ("the recaller", false),
        ("blast times are long", false),
        ("what did I tell your friend", false),
        // "remember that ..." is a save, reserved for a later ticket: no search.
        ("remember that I like tea", false),
        ("Remember that my sister is called Mei", false),
        ("remember that", false),
        // ...unless it points back at an occasion, which is a search.
        ("Remember that time we talked about Tokyo?", true),
        ("remember that day at the beach", true),
        ("remember that night", true),
        ("remember that one time in Kyoto", true),
        // A greeting before the phrase changes nothing.
        ("Hey Jarvis, remember that time we went to Tokyo", true),
        ("Jarvis, remember that I like tea", false),
        ("hey, Jarvis: remember that I like tea", false),
        ("Hey Jarvis, do you remember my cat?", true),
        // Only a leading "remember that" is a save.
        ("I will remember that I like tea", true),
        // Plain prompts and nothing at all.
        ("Hello", false),
        ("How's the weather?", false),
        ("What time is it?", false),
        ("", false),
        ("   ", false),
    ];
    for (prompt, expected) in cases {
        let mode = if *expected {
            RecallMode::Search(Speaker::Darren)
        } else {
            RecallMode::Skip
        };
        assert_eq!(RecallMode::for_prompt(prompt), mode, "{prompt:?}");
    }
}

#[rustfmt::skip]
#[test]
fn a_search_looks_for_the_topic_of_a_prompt() {
    let cases: &[(&str, &str)] = &[
        // M1, M2, M3 and M5 of the spec's example sentences.
        ("Do you remember what I said about my sister?", "my sister"),
        ("Where did I say I parked, do you remember?", "Where I parked"),
        ("Did I tell you when my dentist appointment is?", "when my dentist appointment is"),
        ("Do you remember where I parked?", "where I parked"),
        // "/recall my sister" hands the search the words after the command.
        ("my sister", "my sister"),
        // Nothing with content is left, so the prompt is searched as it is.
        ("Do you remember?", "Do you remember?"),
        ("What did I tell you?", "What did I tell you?"),
        ("What did I say about her?", "What did I say about her?"),
        ("", ""),
        // A question word or "about" left bare at an edge goes.
        ("What did I tell you about the car?", "the car"),
        ("Remember when I told you about the car?", "the car"),
        ("What's the thing I told you about?", "What's the thing"),
        ("My sister, what did I say?", "My sister"),
        // A verb whose subject is not "I", or said to someone else, stays.
        ("Do you remember what my teacher said about the exam?", "what my teacher said about the exam"),
        ("Do you remember what I told my sister?", "what I told my sister"),
        ("what did I tell my sister", "what did I tell my sister"),
        ("what did I say to my sister", "what did I say to my sister"),
        ("Did I say anything to my boss?", "Did I say anything to my boss"),
        ("Have I mentioned to Sam the trip?", "Have I mentioned to Sam the trip"),
        // Said to Jarvis, or "to" that belongs to what was told.
        ("What did I say to you about the budget?", "the budget"),
        ("I told you to buy milk, remember?", "to buy milk"),
        // Close forms, contractions and "anything".
        ("I've told you about my knee, do you remember?", "my knee"),
        ("Didn't I tell you about the leak?", "the leak"),
        ("Did I say anything about the budget?", "the budget"),
        ("Have I ever mentioned my allergy?", "my allergy"),
        ("Did I ever mention my allergy?", "my allergy"),
        ("I can't remember where I put the keys", "where I put the keys"),
        ("What did we decide last time?", "What did we decide"),
        ("Do you remember anything about my sister?", "my sister"),
        ("Do you remember anything I said about my sister?", "my sister"),
        ("Don't you remember my sister?", "my sister"),
        ("Didn't I mention the leak?", "the leak"),
        ("I don't recall where I put the keys", "where I put the keys"),
        ("Do you remember me telling you about my sister?", "my sister"),
        // Only a leading address goes, and words inside the topic are left alone.
        ("Hey Jarvis, do you remember my cat?", "my cat"),
        ("jarvis recall the film about Jarvis", "the film about Jarvis"),
        // What was between neighbouring words is kept as written.
        ("Do you remember my sister's dog, Max-Two?", "my sister's dog, Max-Two"),
        ("do you remember the café’s name", "the café’s name"),
    ];
    for (prompt, expected) in cases {
        assert_eq!(topic(prompt), *expected, "{prompt:?}");
    }
    let car = topic("What did I tell you about the car?");
    assert_eq!(keyword_query(&car).as_deref(), Some("\"car\""));
}

#[rustfmt::skip]
#[test]
fn a_prompt_says_whose_words_a_search_reads() {
    const DARREN: RecallMode = RecallMode::Search(Speaker::Darren);
    const JARVIS: RecallMode = RecallMode::Search(Speaker::Jarvis);
    const SKIP: RecallMode = RecallMode::Skip;
    let cases: &[(&str, RecallMode, &str)] = &[
        // M1 to M5 of the spec's example sentences.
        ("Do you remember what I said about my sister?", DARREN, "my sister"),
        ("Where did I say I parked, do you remember?", DARREN, "Where I parked"),
        ("Did I tell you when my dentist appointment is?", DARREN, "when my dentist appointment is"),
        ("What film did you recommend last time?", JARVIS, "What film"),
        ("Do you remember where I parked?", DARREN, "where I parked"),
        // The ticket's other sentences.
        ("What did you say?", SKIP, "What did you say?"),
        ("What did you say about the car?", JARVIS, "the car"),
        ("What did you tell me about the car?", JARVIS, "the car"),
        ("Did you tell me about the dentist?", JARVIS, "the dentist"),
        ("Do you remember what I told you about my car?", DARREN, "my car"),
        ("What would you recommend for dinner?", SKIP, "What would you recommend for dinner"),
        // New questions and requests.
        ("Can you tell me about the car?", SKIP, "Can you tell me about the car"),
        ("Do you recommend the film?", SKIP, "Do you recommend the film"),
        ("Could you suggest a film?", SKIP, "Could you suggest a film"),
        ("Did you know my sister moved?", SKIP, "Did you know my sister moved"),
        // Each way of asking, with each verb.
        ("Did you mention the dentist?", JARVIS, "the dentist"),
        ("Did you suggest a restaurant?", JARVIS, "a restaurant"),
        ("Didn't you say the oven was on?", JARVIS, "the oven was on"),
        ("Did you ever tell me about the car?", JARVIS, "the car"),
        ("Did you say anything about the car?", JARVIS, "the car"),
        ("Have you recommended a film?", JARVIS, "a film"),
        ("Have you ever mentioned Perth?", JARVIS, "Perth"),
        ("Have you told me about the car?", JARVIS, "the car"),
        ("You've said something about the car", JARVIS, "something about the car"),
        ("You have suggested a film before", JARVIS, "a film before"),
        ("What did you say to me about the car?", JARVIS, "the car"),
        ("What did you just suggest for dinner?", JARVIS, "What for dinner"),
        // "you said" and the like need a question word before or a search phrase.
        ("what you said about the car", JARVIS, "the car"),
        ("Do you remember the film you suggested?", JARVIS, "the film"),
        ("Which film was it you told me about?", JARVIS, "Which film was it"),
        ("What's the restaurant you mentioned?", JARVIS, "What's the restaurant"),
        ("Last time you recommended a film", JARVIS, "a film"),
        ("You said it would rain", SKIP, "it would rain"),
        ("You told me to rest, so what now?", SKIP, "to rest, so what now"),
        ("You recommended a great film", SKIP, "a great film"),
        // Darren's own reporting verb wins.
        ("Did you say I told you about the car?", DARREN, "the car"),
        ("What did you say when I mentioned my knee?", DARREN, "What when my knee"),
        // Nothing to look for: Darren asks to hear it again.
        ("What did you just say?", SKIP, "What did you just say?"),
        ("What did you say to me?", SKIP, "What did you say to me?"),
        ("What did you tell me?", SKIP, "What did you tell me?"),
        ("What did you recommend?", SKIP, "What did you recommend?"),
        ("What did you recommend last time?", SKIP, "What did you recommend last time?"),
        ("What have you suggested?", SKIP, "What have you suggested?"),
        ("What did you say about it?", SKIP, "What did you say about it?"),
        // Every exchange is labelled "Jarvis", so the name picks none out.
        ("What did you say, Jarvis?", SKIP, "What Jarvis"),
        ("Jarvis, what did you say again?", SKIP, "what again"),
        ("Sorry, what did you just say?", SKIP, "Sorry"),
        ("What did you say before?", SKIP, "What before"),
        ("What did you say just now?", SKIP, "What just now"),
        ("Did you say something?", SKIP, "something"),
        ("Can you remind me what you said?", SKIP, "Can you remind me"),
        ("What did you say about the film Jarvis?", JARVIS, "the film Jarvis"),
        // A save is not a search.
        ("Remember that you said Tuesday", SKIP, "that Tuesday"),
    ];
    for (prompt, mode, looked_for) in cases {
        assert_eq!(RecallMode::for_prompt(prompt), *mode, "{prompt:?}");
        assert_eq!(topic(prompt), *looked_for, "{prompt:?}");
    }
    let film = topic("What film did you recommend last time?");
    assert_eq!(keyword_query(&film).as_deref(), Some("\"film\""));
}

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

#[test]
fn a_skipped_memory_takes_none_of_the_places_or_bytes() {
    let (probe, _) = select_context("", &UTC, &[MemoryId(1)], &[], vec![memory(1, 1, "x")], &[]);
    let overhead = probe[0].to_string().len() - 1;
    // Two statements that fill the 1,024 bytes exactly, ranked below two
    // questions and a repeat of the prompt.
    let statement = |letter: &str| letter.repeat(512 - overhead);
    let question = format!("Where did I park {}?", "again ".repeat(100));
    let hydrated = vec![
        memory(1, 1, &question),
        memory(2, 2, "what is my cat called"),
        memory(3, 3, "Tell me about my cat, remember."),
        memory(4, 4, &statement("a")),
        memory(5, 5, &statement("b")),
    ];
    let ordered = (1..=5).map(MemoryId).collect::<Vec<_>>();

    let (documents, sources) = select_context(
        "tell me about my CAT remember",
        &UTC,
        &ordered,
        &[],
        hydrated,
        &[],
    );

    let ids = documents.iter().map(|d| d.id.as_str()).collect::<Vec<_>>();
    assert_eq!(ids, ["4", "5"]);
    assert_eq!(sources, vec![SourceId(4), SourceId(5)]);
}

#[test]
fn only_a_memory_of_darrens_words_is_passed_over() {
    let prompt = "Tell me about my cat. Remember!";
    let repeat = "tell me about my cat remember";
    let questions = "Where is the cat? What does it eat?";
    let cases = [
        (
            SourceKind::Conversation,
            MemoryKind::Excerpt,
            questions,
            false,
        ),
        (SourceKind::Conversation, MemoryKind::Excerpt, repeat, false),
        // One word more is not a repeat.
        (
            SourceKind::Conversation,
            MemoryKind::Excerpt,
            "tell me about my cat remember it",
            true,
        ),
        (SourceKind::Conversation, MemoryKind::Fact, questions, true),
        (SourceKind::Conversation, MemoryKind::Fact, repeat, true),
        (SourceKind::Import, MemoryKind::Excerpt, questions, true),
        (SourceKind::Import, MemoryKind::Excerpt, repeat, true),
        (SourceKind::Import, MemoryKind::Fact, questions, true),
    ];
    for (source_kind, kind, text, kept) in cases {
        let hydrated = vec![RecalledMemory {
            source_kind,
            kind,
            ..memory(1, 1, text)
        }];
        let (documents, _) = select_context(prompt, &UTC, &[MemoryId(1)], &[], hydrated, &[]);
        assert_eq!(
            documents.len(),
            usize::from(kept),
            "{source_kind:?} {kind:?} {text:?}"
        );
    }
}

#[test]
fn a_skipped_question_does_not_hide_an_import_with_the_same_text() {
    let imported = RecalledMemory {
        source_kind: SourceKind::Import,
        ..memory(2, 2, "Where did I park?")
    };
    let hydrated = vec![memory(1, 1, "Where did I park?"), imported];

    let (_, sources) = select_context("", &UTC, &[MemoryId(1), MemoryId(2)], &[], hydrated, &[]);

    assert_eq!(sources, vec![SourceId(2)]);
}

#[test]
fn an_ordinary_memory_reads_as_it_always_has() {
    let (documents, _) = select_context(
        "",
        &UTC,
        &[MemoryId(1)],
        &[],
        vec![memory(1, 1, "My cat is Miso.")],
        &[],
    );
    assert_eq!(
        documents[0].to_string(),
        "<file id: 1>\n<metadata kind: \"excerpt\" source: \"conversation\" \
         source_timestamp_unix_ms: \"1000\" />\nMy cat is Miso.\n</file>\n"
    );
}

#[test]
fn an_exchange_reads_as_jarviss_own_dated_words() {
    let said = |time_zone: TimeZone| {
        let (documents, sources) = select_context(
            "",
            &time_zone,
            &[MemoryId(7)],
            &[],
            vec![exchange(7, "What's a good film?", "Try Arrival, master.")],
            &[],
        );
        assert_eq!(sources, vec![SourceId(7)]);
        documents[0].to_string()
    };

    assert_eq!(
        said(UTC),
        "<file id: 7>\n<metadata date: \"14 December 2026\" note: \"what Jarvis says here is \
         your own earlier words to the user, and may be wrong\" />\nUser: What's a good \
         film?\nJarvis: Try Arrival, master.\n</file>\n"
    );
    // Half an hour before midnight in UTC is the next day further east.
    assert!(said(TimeZone::fixed(tz::offset(8))).contains("date: \"15 December 2026\""));
}

#[test]
fn a_long_exchange_is_cut_to_1024_bytes_and_marked() {
    let overhead = rendered_exchanges(&[""])[0].len();
    // The reply that fills the budget exactly, and one byte more.
    let exact = "a".repeat(1024 - overhead);
    let uncut = rendered_exchanges(&[&exact]);
    assert_eq!(uncut[0].len(), 1024);
    assert!(uncut[0].ends_with("aaa\n</file>\n"), "{}", uncut[0]);

    let cut = rendered_exchanges(&[&format!("{exact}b")]);
    assert_eq!(cut[0].len(), 1024);
    assert!(cut[0].ends_with("aaa [cut]\n</file>\n"), "{}", cut[0]);
}

#[test]
fn an_exchange_is_cut_at_a_character_boundary() {
    // Two bytes to the letter, shifted by one so that each case cuts differently.
    for reply in ["é".repeat(600), format!("a{}", "é".repeat(600))] {
        let cut = rendered_exchanges(&[&reply]);
        assert!((1023..=1024).contains(&cut[0].len()), "{}", cut[0].len());
        assert!(cut[0].ends_with("é [cut]\n</file>\n"), "{}", cut[0]);
    }
}

#[test]
fn an_exchange_takes_only_what_the_first_memory_left() {
    let (probe, _) = select_context("", &UTC, &[MemoryId(1)], &[], vec![memory(1, 1, "x")], &[]);
    let ordinary_overhead = probe[0].to_string().len() - 1;
    let exchange_overhead = rendered_exchanges(&[""])[0].len();
    let user_line = "User: Which film?".len();
    // The least room that holds one byte of the exchange and the mark.
    let least = exchange_overhead - user_line - "\nJarvis: ".len() + " [cut]".len() + 1;
    let cases = [(least + 40, true), (least, true), (least - 1, false)];
    for (left, kept) in cases {
        let first = "f".repeat(1024 - left - ordinary_overhead);
        let hydrated = vec![
            memory(1, 1, &first),
            exchange(2, "Which film?", &"long ".repeat(100)),
        ];
        let (documents, sources) =
            select_context("", &UTC, &[MemoryId(1), MemoryId(2)], &[], hydrated, &[]);

        assert_eq!(documents.len(), 1 + usize::from(kept), "{left} left");
        assert_eq!(sources.len(), documents.len(), "{left} left");
        let bytes = documents.iter().map(|d| d.to_string().len()).sum::<usize>();
        assert!(bytes <= 1024, "{bytes} bytes");
    }
}

#[test]
fn only_a_repeat_of_the_prompt_passes_over_an_exchange() {
    let prompt = "What film did you recommend last time?";
    let cases = [
        // The question filter is not for exchanges: Darren's half usually asks.
        ("Which film should I watch?", true),
        ("what film did you recommend, last time", false),
        ("what film did you recommend the last time", true),
    ];
    for (asked, kept) in cases {
        let (documents, _) = select_context(
            prompt,
            &UTC,
            &[MemoryId(1)],
            &[],
            vec![exchange(1, asked, "Shall I pick Arrival?")],
            &[],
        );
        assert_eq!(documents.len(), usize::from(kept), "{asked:?}");
    }
}

#[test]
fn two_chunks_of_one_exchange_take_one_place() {
    // Storage hydrates every chunk as the whole exchange.
    let other_chunk = RecalledMemory {
        id: MemoryId(2),
        ..exchange(1, "Which film?", "Try Arrival.")
    };
    let hydrated = vec![exchange(1, "Which film?", "Try Arrival."), other_chunk];

    let (documents, sources) =
        select_context("", &UTC, &[MemoryId(1), MemoryId(2)], &[], hydrated, &[]);

    assert_eq!(documents.len(), 1);
    assert_eq!(sources, vec![SourceId(1)]);
}
