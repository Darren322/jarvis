use rig_core::message::{AssistantContent, Message, UserContent};

use super::{
    History, MAX_EXCHANGES, MAX_HISTORY_BYTES, Recorded, TRIMMED_EXCHANGES, TRIMMED_HISTORY_BYTES,
    serialized_batch_bytes,
};
use crate::features::memory::MAX_CONTEXT_DOCUMENTS;
use crate::storage::MAX_RECALLED_SOURCES;
use crate::storage::{EarlierExchange, Fact, FactId, FactOrigin, SourceId};

impl History {
    /// Every stored message, oldest first.
    pub(crate) fn stored_messages(&self) -> Vec<Message> {
        let (mut messages, latest) = self.split_last_exchange();
        messages.extend(latest);
        messages
    }

    fn stored_bytes(&self) -> usize {
        serialized_batch_bytes(&self.stored_messages()).expect("history serializes")
    }
}

fn user_message(text: &str) -> Message {
    Message::User {
        content: vec![UserContent::text(text)],
    }
}

fn assistant_message(text: &str) -> Message {
    Message::Assistant {
        id: None,
        content: vec![AssistantContent::text(text)],
    }
}

/// Exchange `number` as the session stores it. Every third one used a tool, so
/// it is four messages that must stay together.
fn exchange(number: usize) -> Vec<Message> {
    let prompt = user_message(&format!("question {number}"));
    let answer = assistant_message(&format!("answer {number}"));
    if number.is_multiple_of(3) {
        vec![
            prompt,
            Message::Assistant {
                id: None,
                content: vec![AssistantContent::tool_call(
                    format!("call-{number}"),
                    "system_status",
                    serde_json::json!({}),
                )],
            },
            Message::tool_result(format!("call-{number}"), "system_status", "nominal"),
            answer,
        ]
    } else {
        vec![prompt, answer]
    }
}

/// A one-message exchange that serializes, alone, to exactly `bytes`.
fn exchange_of_bytes(bytes: usize) -> Vec<Message> {
    let overhead = serialized_batch_bytes(&[user_message("")]).expect("message serializes");
    let batch = vec![user_message(&"x".repeat(bytes - overhead))];
    assert_eq!(
        serialized_batch_bytes(&batch).expect("message serializes"),
        bytes
    );
    batch
}

/// Bytes saved when `count` one-message exchanges are serialized as one list
/// instead of one list each: every `[..][..]` seam becomes a `,`.
fn joined_bytes(alone: &[usize]) -> usize {
    alone.iter().sum::<usize>() - (alone.len() - 1)
}

#[test]
fn the_history_grows_to_its_upper_bound_and_is_then_cut_back_to_the_lower_one() {
    let mut history = History::default();
    let batches: Vec<Vec<Message>> = (1..=2 * MAX_EXCHANGES).map(exchange).collect();
    let mut recorded = Vec::new();
    let mut stored_after_first_trim = None;

    for (index, batch) in batches.iter().enumerate() {
        recorded.push(history.record_success(Some(batch), &[], None, false));
        // The last exchange that does not trim: everything so far is still there.
        if index + 1 == MAX_EXCHANGES {
            assert_eq!(history.stored_messages(), batches[..=index].concat());
        }
        // The first that does: exactly the lower bound remains, in whole exchanges.
        if index == MAX_EXCHANGES {
            stored_after_first_trim = Some(history.stored_messages());
        }
    }

    let first_trim = MAX_EXCHANGES;
    let turns_between_trims = MAX_EXCHANGES - TRIMMED_EXCHANGES + 1;
    let second_trim = first_trim + turns_between_trims;
    for (index, recorded) in recorded.iter().enumerate() {
        let expected = if index == first_trim || index == second_trim {
            Recorded::Trimmed
        } else {
            Recorded::Kept
        };
        assert_eq!(*recorded, expected, "exchange {}", index + 1);
    }
    assert_eq!(
        stored_after_first_trim.expect("the first trim was reached"),
        batches[first_trim + 1 - TRIMMED_EXCHANGES..=first_trim].concat()
    );
    // Between trims nothing is dropped, so each request starts as the last one did.
    assert_eq!(
        history.stored_messages(),
        batches[second_trim + 1 - TRIMMED_EXCHANGES..].concat()
    );
}

#[test]
fn the_byte_cap_keeps_its_exact_boundary_and_one_byte_more_starts_a_trim() {
    struct Case {
        name: &'static str,
        extra_bytes: usize,
        expected: Recorded,
        stored_exchanges: usize,
    }
    let cases = [
        Case {
            name: "exactly the cap",
            extra_bytes: 0,
            expected: Recorded::Kept,
            stored_exchanges: 2,
        },
        Case {
            name: "one byte over",
            extra_bytes: 1,
            expected: Recorded::Trimmed,
            stored_exchanges: 1,
        },
    ];

    for case in cases {
        let mut history = History::default();
        let newest = exchange_of_bytes(200);
        // Sized so that the two together are exactly the cap, plus the case's extra.
        let older = exchange_of_bytes(MAX_HISTORY_BYTES + 1 - 200 + case.extra_bytes);
        assert_eq!(
            joined_bytes(&[MAX_HISTORY_BYTES + 1 - 200 + case.extra_bytes, 200]),
            MAX_HISTORY_BYTES + case.extra_bytes
        );

        assert_eq!(
            history.record_success(Some(&older), &[], None, false),
            Recorded::Kept
        );
        assert_eq!(
            history.record_success(Some(&newest), &[], None, false),
            case.expected,
            "{}",
            case.name
        );
        let expected_stored = if case.stored_exchanges == 2 {
            [older, newest.clone()].concat()
        } else {
            newest.clone()
        };
        assert_eq!(history.stored_messages(), expected_stored, "{}", case.name);
    }
}

#[test]
fn a_byte_trim_drops_the_oldest_exchanges_until_half_the_cap_fits() {
    struct Case {
        name: &'static str,
        extra_bytes: usize,
        stored_exchanges: usize,
    }
    let cases = [
        Case {
            name: "the two newest are exactly half the cap",
            extra_bytes: 0,
            stored_exchanges: 2,
        },
        Case {
            name: "the two newest are one byte over half the cap",
            extra_bytes: 1,
            stored_exchanges: 1,
        },
    ];

    for case in cases {
        let mut history = History::default();
        let middle_bytes = TRIMMED_HISTORY_BYTES / 2;
        let newest_bytes = TRIMMED_HISTORY_BYTES + 1 - middle_bytes + case.extra_bytes;
        let oldest = exchange_of_bytes(MAX_HISTORY_BYTES - TRIMMED_HISTORY_BYTES + 2);
        let middle = exchange_of_bytes(middle_bytes);
        let newest = exchange_of_bytes(newest_bytes);
        assert_eq!(
            joined_bytes(&[middle_bytes, newest_bytes]),
            TRIMMED_HISTORY_BYTES + case.extra_bytes
        );

        assert_eq!(
            history.record_success(Some(&oldest), &[], None, false),
            Recorded::Kept
        );
        assert_eq!(
            history.record_success(Some(&middle), &[], None, false),
            Recorded::Kept
        );
        assert_eq!(
            history.record_success(Some(&newest), &[], None, false),
            Recorded::Trimmed,
            "{}",
            case.name
        );

        let expected_stored = if case.stored_exchanges == 2 {
            [middle, newest].concat()
        } else {
            newest
        };
        assert_eq!(history.stored_messages(), expected_stored, "{}", case.name);
        if case.stored_exchanges > 1 {
            assert!(history.stored_bytes() <= TRIMMED_HISTORY_BYTES);
        }
    }
}

#[test]
fn a_single_exchange_is_kept_at_the_byte_cap_and_refused_one_byte_over() {
    let mut history = History::default();
    let exact = exchange_of_bytes(MAX_HISTORY_BYTES);
    assert_eq!(
        history.record_success(Some(&exact), &[], None, false),
        Recorded::Kept
    );
    assert_eq!(history.stored_messages(), exact);

    let oversized = exchange_of_bytes(MAX_HISTORY_BYTES + 1);
    assert!(matches!(
        history.record_success(Some(&oversized), &[], None, false),
        Recorded::Cleared(_)
    ));
    assert!(history.stored_messages().is_empty());
}

#[test]
fn a_calendar_answer_is_in_the_history_until_its_exchange_leaves() {
    struct Case {
        name: &'static str,
        calendar_exchange: usize,
        kept_by_the_trim: bool,
    }
    // The trim at `MAX_EXCHANGES + 1` keeps the newest `TRIMMED_EXCHANGES`.
    let cases = [
        Case {
            name: "the newest one dropped",
            calendar_exchange: MAX_EXCHANGES + 1 - TRIMMED_EXCHANGES,
            kept_by_the_trim: false,
        },
        Case {
            name: "the oldest one kept",
            calendar_exchange: MAX_EXCHANGES + 2 - TRIMMED_EXCHANGES,
            kept_by_the_trim: true,
        },
    ];

    for case in cases {
        let mut history = History::default();
        assert!(!history.holds_answer_not_to_recall(), "{}", case.name);
        for number in 1..=MAX_EXCHANGES {
            let read_calendar = number == case.calendar_exchange;
            history.record_success(Some(&exchange(number)), &[], None, read_calendar);
        }
        assert!(history.holds_answer_not_to_recall(), "{}", case.name);

        let trimming = exchange(MAX_EXCHANGES + 1);
        assert_eq!(
            history.record_success(Some(&trimming), &[], None, false),
            Recorded::Trimmed
        );
        assert_eq!(
            history.holds_answer_not_to_recall(),
            case.kept_by_the_trim,
            "{}",
            case.name
        );

        history.clear();
        assert!(!history.holds_answer_not_to_recall(), "{}", case.name);
    }
}

#[test]
fn missing_messages_clears_active_history_and_warns() {
    let mut history = History::default();
    history.record_success(Some(&[user_message("prior")]), &[], None, false);

    assert!(matches!(
        history.record_success(None, &[], None, false),
        Recorded::Cleared(_)
    ));
    assert!(history.stored_messages().is_empty());
}

#[test]
fn only_the_last_exchange_is_dropped_for_its_search_and_only_if_it_asked_that() {
    let mut history = History::default();
    history.record_success(Some(&exchange(1)), &[], None, false);
    history.record_success(Some(&exchange(3)), &[], None, true);

    assert!(!history.drop_last_if_asked(&user_message("question 1")));
    assert_eq!(history.stored_messages().len(), 6, "not the last one");

    assert!(history.drop_last_if_asked(&user_message("question 3")));
    assert_eq!(history.stored_messages(), exchange(1), "with its tool call");
    assert!(!history.holds_answer_not_to_recall());

    assert!(history.drop_last_if_asked(&user_message("question 1")));
    assert!(!history.drop_last_if_asked(&user_message("question 1")));
    assert_eq!(history.stored_messages(), Vec::<Message>::new());
}

fn past(words: &str, answer: &str) -> EarlierExchange {
    EarlierExchange {
        words: words.to_owned(),
        answer: answer.to_owned(),
        source: None,
        answer_is_a_memory: true,
        tool_name: None,
    }
}

/// An exchange gone back to that serializes, alone, to exactly `bytes`.
fn past_of_bytes(bytes: usize) -> EarlierExchange {
    let empty = [Message::user(""), Message::assistant("")];
    let overhead = serialized_batch_bytes(&empty).expect("messages serialize");
    let exchange = past(&"x".repeat(bytes - overhead), "");
    let messages = History::resumed(std::slice::from_ref(&exchange)).stored_messages();
    if bytes <= MAX_HISTORY_BYTES {
        assert_eq!(
            serialized_batch_bytes(&messages).expect("messages serialize"),
            bytes
        );
    }
    exchange
}

fn numbered(count: usize) -> Vec<EarlierExchange> {
    (1..=count)
        .map(|number| past(&format!("question {number}"), "answer"))
        .collect()
}

/// The prompts of the stored exchanges, oldest first.
fn prompts(history: &History) -> Vec<Message> {
    history
        .stored_messages()
        .into_iter()
        .filter(|message| matches!(message, Message::User { .. }))
        .collect()
}

#[test]
fn a_conversation_gone_back_to_comes_back_as_words_and_answers() {
    let history = History::resumed(&[past("one", "first"), past("two", "second")]);

    assert_eq!(
        history.stored_messages(),
        [
            Message::user("one"),
            Message::assistant("first"),
            Message::user("two"),
            Message::assistant("second"),
        ]
    );
    assert!(!history.holds_answer_not_to_recall());
}

#[test]
fn it_keeps_each_exchange_its_sources_and_what_must_not_be_recalled() {
    let mut first = past("one", "first");
    first.source = Some(SourceId(1));
    let mut second = past("two", "second");
    second.source = Some(SourceId(7));
    second.answer_is_a_memory = false;

    let history = History::resumed(&[first, second]);

    assert_eq!(history.source_ids(), [SourceId(1), SourceId(7)]);
    assert!(history.holds_answer_not_to_recall());
}

#[test]
fn a_long_conversation_comes_back_cut_in_whole_exchanges() {
    let all = History::resumed(&numbered(MAX_EXCHANGES));
    assert_eq!(prompts(&all).len(), MAX_EXCHANGES);

    let cut = History::resumed(&numbered(MAX_EXCHANGES + 1));

    let kept = prompts(&cut);
    assert_eq!(kept.len(), TRIMMED_EXCHANGES);
    assert_eq!(kept.first(), Some(&Message::user("question 12")));
    assert_eq!(kept.last(), Some(&Message::user("question 21")));
    assert_eq!(cut.stored_messages().len(), 2 * TRIMMED_EXCHANGES);
}

#[test]
fn a_conversation_one_byte_over_the_history_limit_comes_back_cut() {
    let small = past("question", "answer");
    let small_bytes = History::resumed(std::slice::from_ref(&small)).stored_bytes();
    // Two lists become one: the `][` between them is a `,`.
    let full = MAX_HISTORY_BYTES + 1 - small_bytes;

    let exact = History::resumed(&[past_of_bytes(full), past("question", "answer")]);
    assert_eq!(exact.stored_bytes(), MAX_HISTORY_BYTES);
    assert_eq!(prompts(&exact).len(), 2);

    let over = History::resumed(&[past_of_bytes(full + 1), past("question", "answer")]);
    assert_eq!(prompts(&over), [Message::user("question")]);
    assert!(over.stored_bytes() <= TRIMMED_HISTORY_BYTES);
}

#[test]
fn an_exchange_too_large_to_keep_is_left_out() {
    let largest = past_of_bytes(MAX_HISTORY_BYTES);
    let too_large = past_of_bytes(MAX_HISTORY_BYTES + 1);

    let kept = History::resumed(std::slice::from_ref(&largest));
    assert_eq!(kept.stored_bytes(), MAX_HISTORY_BYTES);

    let around = History::resumed(&[past("before", "it"), too_large]);
    assert_eq!(prompts(&around), [Message::user("before")]);
}

#[test]
fn a_history_built_on_too_many_memories_is_not_looked_back_from() {
    // What a turn may depend on, less a full history's own turns and what one
    // look back adds.
    let most = MAX_RECALLED_SOURCES - MAX_EXCHANGES - MAX_CONTEXT_DOCUMENTS;
    assert_eq!(most, 18);
    for (sources, has_room) in [(most, true), (most + 1, false)] {
        let recalled: Vec<SourceId> = (1..=sources).map(|id| SourceId(id as i64)).collect();
        let mut history = History::default();
        history.record_success(Some(&exchange(1)), &recalled, None, false);
        assert_eq!(
            history.has_room_to_look_back(),
            has_room,
            "{sources} sources"
        );
    }
}

fn fact(id: i64) -> Fact {
    Fact {
        id: FactId(id),
        text: format!("fact {id}"),
        origin: FactOrigin::Stated,
        created_at_unix_ms: id,
    }
}

fn facts(ids: &[i64]) -> Vec<Fact> {
    ids.iter().copied().map(fact).collect()
}

/// How a request with this history begins: the first facts, then every message.
fn told(history: &History) -> Vec<Message> {
    let mut messages: Vec<Message> = history.first_facts().into_iter().collect();
    messages.extend(history.stored_messages());
    messages
}

#[test]
fn a_new_fact_leaves_everything_before_it_as_it_was() {
    let mut history = History::default();
    assert!(history.tell_facts(facts(&[1])), "the first facts");
    history.record_success(Some(&exchange(1)), &[], None, false);
    let before = told(&history);

    assert!(!history.tell_facts(facts(&[1, 2])));
    assert!(!history.tell_facts(facts(&[1, 2, 3])));
    let with_new = told(&history);
    assert_eq!(with_new[..before.len()], before[..]);
    assert_eq!(with_new.len(), before.len() + 1, "one message for both");

    history.record_success(Some(&exchange(2)), &[], None, false);
    assert!(!history.tell_facts(facts(&[1, 2, 3])), "told already");
    assert_eq!(told(&history)[..with_new.len()], with_new[..]);
}

#[test]
fn a_fact_that_is_gone_is_told_nowhere() {
    for (left, gone) in [(facts(&[2]), "fact 1"), (facts(&[1]), "fact 2")] {
        let mut history = History::default();
        history.tell_facts(facts(&[1]));
        history.record_success(Some(&exchange(1)), &[], None, false);
        history.tell_facts(facts(&[1, 2]));

        assert!(history.tell_facts(left.clone()));
        assert_eq!(history.first_facts(), super::facts_message(&left));
        assert!(!format!("{:?}", told(&history)).contains(gone));
    }
}

#[test]
fn a_trim_moves_every_fact_to_the_start_and_a_conversation_gone_back_to_has_them_there() {
    let mut history = History::default();
    history.tell_facts(facts(&[1]));
    for number in 1..=MAX_EXCHANGES + 1 {
        history.record_success(Some(&exchange(number)), &[], None, false);
        if number == 2 {
            history.tell_facts(facts(&[1, 2]));
        }
    }
    let both = super::facts_message(&facts(&[1, 2]));
    assert_eq!(history.first_facts(), both);
    assert_eq!(format!("{:?}", told(&history)).matches("fact 2").count(), 1);
    assert!(!history.tell_facts(facts(&[1, 2])));

    let mut resumed = History::resumed(&[past("one", "first")]);
    assert!(resumed.tell_facts(facts(&[1, 2])));
    assert_eq!(resumed.first_facts(), both);
}
