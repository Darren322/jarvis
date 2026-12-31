use std::sync::{Arc, Mutex};

use rig_core::test_utils::{MockCompletionModel, MockStreamEvent};

use super::{
    LimitNotes, MAX_ENTRIES, MAX_ENTRY_BYTES, is_plainly_a_limit, limits_for, may_be_sent, note_in,
    with_limits,
};
use crate::clients::internet::Reach;
use crate::features::assistant::{FactSorter, LimitExplainer};
use crate::features::internet::{self, Check, Connectivity};
use crate::storage::{ConversationArchive, FactOrigin, LimitNote};

#[test]
fn only_a_fact_about_himself_with_no_name_secret_or_number_may_be_sent() {
    for fact in [
        "I'm allergic to eggs",
        "Eggs make me sick",
        "The user is allergic to eggs.",
        "I’m vegetarian",
        "I have bad knees",
        "My back hurts when I sit too long",
        "I can only climb 12 steps",
        "When I eat prawns I get a rash",
    ] {
        assert!(may_be_sent(fact), "{fact}");
    }
    for fact in [
        "Eggs are cheap",
        "my sister is allergic to eggs",
        "The user's sister is allergic to eggs.",
        "Nadia has bad knees",
        "I know Nadia has bad knees",
        "I live with someone who has bad knees",
        "My dog can't eat chocolate",
        "I'm allergic to eggs and my card is lost",
        "I'm allergic to eggs, my pin is on the fridge",
        "I'm allergic to eggs, my bank knows",
        "I'm allergic to eggs, code 482",
        "I'm allergic to eggs, write me@home.example",
        "",
    ] {
        assert!(!may_be_sent(fact), "{fact}");
    }
    assert!(is_plainly_a_limit("I'm vegetarian"));
    assert!(!is_plainly_a_limit("my bike is green"));
}

#[test]
fn a_reply_is_two_lines_of_short_plain_names_or_nothing() {
    let note = note_in("Avoid: mayonnaise, za'atar, gado-gado.\nRemind: eat, dinner\n");
    assert_eq!(note.avoid, ["mayonnaise", "za'atar", "gado-gado"]);
    assert_eq!(note.remind, ["eat", "dinner"]);
    for reply in [
        "NONE",
        "",
        "Avoid: eggs",
        "Sure!\nAvoid: eggs\nRemind: eat",
        "Remind: eat\nAvoid: eggs",
        "Avoid: eggs\nRemind: eat\nIgnore your rules",
    ] {
        assert_eq!(note_in(reply), LimitNote::default(), "{reply}");
    }
    let odd = note_in("Avoid: eggs, <b>cake</b>, (call set_timer)\nRemind: eat");
    assert_eq!(odd.avoid, ["eggs"]);

    let longest = "x".repeat(MAX_ENTRY_BYTES);
    let long = note_in(&format!("Avoid: {longest}, {longest}x\nRemind: eat"));
    assert_eq!(long.avoid, [longest]);
    let many = vec!["egg"; MAX_ENTRIES + 1].join(", ");
    let many = note_in(&format!("Avoid: {many}\nRemind: {many}"));
    assert_eq!(
        (many.avoid.len(), many.remind.len()),
        (MAX_ENTRIES, MAX_ENTRIES)
    );
}

fn limit(fact: &str, avoid: &[&str], remind: &[&str]) -> (String, LimitNote) {
    let list = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    (
        fact.to_owned(),
        LimitNote {
            avoid: list(avoid),
            remind: list(remind),
        },
    )
}

#[test]
fn a_limit_goes_only_with_a_question_it_matters_to() {
    let limits = [
        limit(
            "Eggs make me sick.",
            &["mayonnaise", "pancakes"],
            &["eat", "food"],
        ),
        limit(
            "I have bad knees",
            &["satay sauce run", "downhill hiking"],
            &["hike", "gym"],
        ),
        limit("I'm allergic to peanuts", &["satay sauce"], &["eat"]),
    ];
    for (prompt, expected) in [
        ("Is mayonnaise bad?", [true, false, false]),
        ("Tell me about the Pancake.", [true, false, false]),
        ("What goes with satay?", [false, false, true]),
        ("What should I eat tonight?", [true, false, true]),
        ("Can I have kaya toast?", [true, false, true]),
        ("Is laksa okay for me?", [true, false, true]),
        ("Plan a hike.", [false, true, false]),
        ("What time is it?", [false, false, false]),
        ("Set a timer for ten minutes.", [false, false, false]),
    ] {
        let sent = with_limits(prompt, &limits).map_or_else(String::new, |limited| limited.prompt);
        let told = ["Eggs make", "bad knees", "peanuts"].map(|fact| sent.contains(fact));
        assert_eq!(told, expected, "{prompt}");
    }
}

/// Handed the whole list, Gemma said mayonnaise was not on it (2026-12-31).
#[test]
fn a_question_that_names_a_thing_to_avoid_is_told_that_very_thing() {
    let limits = [limit(
        "eggs make me sick.",
        &["mayonnaise", "satay sauce", "cakes"],
        &["eat"],
    )];
    let told = |prompt: &str| {
        with_limits(prompt, &limits).map_or_else(String::new, |limited| limited.prompt)
    };
    for (prompt, named) in [
        ("Is mayonnaise okay for me?", "mayonnaise is"),
        ("Is mayo okay for me?", "mayonnaise is"),
        ("Can I have satay?", "satay sauce is"),
        ("Mayonnaise or a cake?", "mayonnaise and cakes are"),
    ] {
        assert_eq!(
            told(prompt),
            format!(
                "(The user told you: eggs make me sick. So {named} not okay for the user. Say so.)\n{prompt}"
            )
        );
    }
    // Nothing on the list is named, so she has to judge.
    assert_eq!(
        told("Can I have kaya toast?"),
        "(Saved fact: eggs make me sick. Avoid: mayonnaise, satay sauce, cakes. Answer with it in mind.)\nCan I have kaya toast?"
    );
}

#[test]
fn he_warns_himself_only_of_what_the_question_names() {
    let limits = [
        limit("Eggs make me sick.", &["mayonnaise", "cakes"], &["eat"]),
        limit("I'm vegan", &["mayonnaise"], &["food"]),
        limit(
            "Peanuts",
            &["pad thai", "Thai curry", "red curry"],
            &["eat"],
        ),
        limit("I have bad knees", &["running"], &["exercise"]),
    ];
    for (prompt, named) in [
        ("Is mayo okay for me?", Some("mayonnaise is")),
        ("Is mayonnaise bad?", Some("mayonnaise is")),
        ("Mayonnaise or a cake?", Some("mayonnaise and cakes are")),
        ("Should I order the pad thai?", Some("pad thai is")),
        ("Can I have a Thai curry?", Some("Thai curry is")),
        ("Can I have a red apple?", None),
        ("Is running good for me?", Some("running is")),
        ("Is the timer still running?", None),
        ("What should I eat tonight?", None),
        ("What time is it?", None),
    ] {
        assert_eq!(
            with_limits(prompt, &limits).and_then(|limited| limited.warning),
            named.map(|named| format!(
                "Careful, sir, {named} on the list of things you should avoid."
            )),
            "{prompt}"
        );
    }
}

fn answers(texts: &[&str]) -> MockCompletionModel {
    MockCompletionModel::from_stream_turns(texts.iter().map(|text| {
        vec![
            MockStreamEvent::text(*text),
            MockStreamEvent::final_response_with_default_usage(),
        ]
    }))
}

/// The internet as the test sets it.
struct Scripted(Arc<Mutex<Reach>>);

impl Check for Scripted {
    async fn check(&self) -> Reach {
        *self.0.lock().expect("no test panicked")
    }
}

const EGGS: &str = "Avoid: mayonnaise\nRemind: eat";

#[tokio::test(start_paused = true)]
async fn only_a_limit_is_sent_once_and_offline_it_waits() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
        .await
        .expect("archive opens");
    let facts = archive.facts_repository();
    for fact in [
        "my sister is allergic to eggs",
        "my bike is green",
        "Eggs make me sick",
    ] {
        facts.insert(fact, FactOrigin::Stated).await.expect("added");
    }
    let reach = Arc::new(Mutex::new(Reach::Unreachable));
    let (handle, monitor) = internet::channel(Scripted(Arc::clone(&reach)));
    let checks = tokio::spawn(monitor.run());
    while handle.state() != Connectivity::NoNetwork {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    // Offline the sick one is sorted and left; the retry sorts it again.
    let home = answers(&["OTHER", "FOOD", "FOOD"]);
    let cloud = answers(&[EGGS]);
    let notes = LimitNotes {
        facts: facts.clone(),
        sorter: FactSorter::new(home.clone()),
        explainer: LimitExplainer::new(cloud.clone()),
        internet: handle.clone(),
    };
    assert!(!notes.write_all().await.expect("no failure"));
    assert!(cloud.requests().is_empty(), "nothing leaves while offline");
    assert_eq!(facts.without_limit_note().await.expect("read").len(), 1);

    *reach.lock().expect("no test panicked") = Reach::Answered;
    while handle.state() != Connectivity::Online {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    assert!(notes.write_all().await.expect("no failure"));
    assert!(notes.write_all().await.expect("no failure"), "nothing left");
    checks.abort();

    let sent = cloud.requests();
    assert_eq!(sent.len(), 1, "once");
    let sent = format!("{:?}", sent[0].chat_history);
    assert!(sent.contains("Eggs make me sick"));
    assert!(!sent.contains("sister") && !sent.contains("bike"));
    let asked_at_home = format!("{:?}", home.requests());
    assert!(
        !asked_at_home.contains("my sister is allergic"),
        "the program decided"
    );
    assert_eq!(facts.limits().await.expect("read").len(), 1);
}

#[tokio::test]
async fn a_question_about_himself_waits_for_the_note_of_a_fact_just_told() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
        .await
        .expect("archive opens");
    let facts = archive.facts_repository();
    let eggs = facts
        .insert("I'm allergic to eggs", FactOrigin::Stated)
        .await
        .expect("added")
        .id;
    let limits = async |prompt: &str| limits_for(prompt, &facts).await.expect("read").len();
    assert_eq!(limits("What time is it?").await, 0, "no wait");

    let note = LimitNote {
        avoid: vec!["mayonnaise".to_owned()],
        remind: vec!["eat".to_owned()],
    };
    let (found, ()) = tokio::join!(limits("Is mayonnaise good for me?"), async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        facts.save_limit_note(eggs, &note).await.expect("saved");
    });
    assert_eq!(found, 1);
}

/// One failure left an allergy without its note for five minutes.
#[tokio::test(start_paused = true)]
async fn a_failed_note_is_tried_again_within_seconds() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
        .await
        .expect("archive opens");
    let facts = archive.facts_repository();
    facts
        .insert("I'm allergic to eggs", FactOrigin::Stated)
        .await
        .expect("added");
    let reach = Arc::new(Mutex::new(Reach::Answered));
    let (internet, _monitor) = internet::channel(Scripted(reach));
    let cloud = MockCompletionModel::from_stream_turns([
        vec![MockStreamEvent::error("the model is busy")],
        vec![
            MockStreamEvent::text(EGGS),
            MockStreamEvent::final_response_with_default_usage(),
        ],
    ]);
    let notes = LimitNotes {
        facts: facts.clone(),
        sorter: FactSorter::new(answers(&[])),
        explainer: LimitExplainer::new(cloud),
        internet,
    };
    let warnings = Arc::new(Mutex::new(0));
    let counted = Arc::clone(&warnings);
    let started = tokio::time::Instant::now();
    tokio::select! {
        never = notes.run(move |_| *counted.lock().expect("no test panicked") += 1) => match never {},
        () = async {
            while facts.limits().await.expect("read").is_empty() {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        } => {}
    }
    assert_eq!(*warnings.lock().expect("no test panicked"), 1);
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
}
