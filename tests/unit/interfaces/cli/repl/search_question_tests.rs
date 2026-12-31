//! Asking before a search, and the search the model only promised (web-search 03),
//! in the loop: the real tool against a pretend search server whose requests are
//! counted. Registered by `repl_tests.rs`, whose harness it uses.

use rig_core::message::ToolChoice;

use super::*;
use crate::clients::web_search::WebSearch;
use crate::config::SearchConfig;
use crate::features::control::{NO_SEARCH_LINE, SEARCH_QUESTION};
use crate::features::internet::InternetHandle;
use crate::tools::{register, register_web_search};

/// A sentence with a name from the facts: the model is run and asks for the search.
const NAMED: &str = "Where does Mara live?";
/// A sentence whose words call for a search, about his own life: no model run.
pub(super) const FORCED: &str = "How much is a present for my mum?";
/// What a prompt that must be searched for ends with, for the model.
const SEARCH_NOTE: &str =
    "\n\n(Call web_search for this. It also shows the results on the screen.)";
/// A sentence that may be sent and is not forced.
const PLAIN: &str = "Tell me about the Trap Street hotel";
const PROMISE: &str = "I can certainly look that up for you, sir.";
const FOUND: &str = "She lives by the sea.";

fn says(text: &str) -> Vec<MockStreamEvent> {
    vec![
        MockStreamEvent::text(text),
        MockStreamEvent::final_response(Usage::new()),
    ]
}

fn asks_for_a_search() -> Vec<MockStreamEvent> {
    vec![
        MockStreamEvent::tool_call("call-1", "web_search", json!({})),
        MockStreamEvent::final_response(Usage::new()),
    ]
}

/// The two requests of a run that calls `web_search` and then answers `text`.
fn searches_and_says(text: &str) -> [Vec<MockStreamEvent>; 2] {
    [asks_for_a_search(), says(text)]
}

/// A harness whose assistant has `web_search`, with the fact about Mara and a
/// search server that finds one page.
pub(super) async fn searching(turns: Vec<Vec<MockStreamEvent>>) -> (Harness, MockServer) {
    let server = MockServer::start().await;
    let page = json!({"results": [
        {"title": "A page", "url": "https://example.com/page", "content": "Some text."}
    ]});
    Mock::given(method("GET"))
        .and(path("/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page))
        .mount(&server)
        .await;
    let mut harness = harness_answering(turns).await;
    let panels = crate::features::panel::channel().0;
    harness.assistant = assistant_searching(&harness.model, &server, panels);
    seed_fact(&harness, "My sister is called Mara").await;
    (harness, server)
}

/// The tools Jarvis has, with `web_search` on `server`.
fn assistant_searching(
    model: &MockCompletionModel,
    server: &MockServer,
    panels: crate::features::panel::PanelHandle,
) -> Assistant {
    let search = WebSearch::new(&SearchConfig { url: server.uri() }).expect("a local address");
    let builder = register(
        AgentBuilder::new(model.clone()),
        crate::features::panel::channel().0,
        crate::features::timers::channel().0,
        Default::default(),
    );
    let builder = register_web_search(builder, search, panels, InternetHandle::not_yet_checked());
    Assistant::new(builder.build()).with_web_search()
}

/// What was sent to the search server, in order.
async fn sent(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .expect("recording is on")
        .iter()
        .filter_map(|request| {
            request
                .url
                .query_pairs()
                .find(|(name, _)| name == "q")
                .map(|(_, value)| value.into_owned())
        })
        .collect()
}

async fn hears(user: &mut Driver, line: &str, notice: &str) {
    user.type_(format!("{line}\n").as_bytes()).await;
    user.wait_for_notice_containing(notice).await;
}

fn times_said(shown: &[Shown], line: &str) -> usize {
    notices(shown).iter().filter(|said| **said == line).count()
}

/// Whether the model's `request` still holds `text` in its conversation.
fn holds(harness: &Harness, request: usize, text: &str) -> bool {
    format!("{:?}", harness.model.requests()[request].chat_history).contains(text)
}

#[tokio::test]
async fn a_search_for_a_name_is_asked_about_and_a_yes_sends_the_sentence() {
    let mut turns = vec![asks_for_a_search(), says("I cannot say, sir.")];
    turns.extend(searches_and_says(FOUND));
    let (mut harness, server) = searching(turns).await;

    let shown = run_script(&mut harness, async |user| {
        say(user, NAMED).await;
        assert_eq!(sent(&server).await, Vec::<String>::new(), "before the yes");
        say(user, "Yes.").await;
    })
    .await;

    assert_eq!(sent(&server).await, [NAMED]);
    assert_eq!(times_said(&shown, SEARCH_QUESTION), 1);
    let requests = harness.model.requests();
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[2].tool_choice, Some(ToolChoice::Required));
    assert_eq!(
        requests[2].chat_history.last(),
        Some(&user_message(&format!("{NAMED}{SEARCH_NOTE}")))
    );
    // The system prompt, the facts and the question: the exchange that searched
    // nothing is gone.
    assert_eq!(requests[2].chat_history.len(), 3);
    assert!(!holds(&harness, 2, "I cannot say"));
}

#[tokio::test]
async fn a_search_the_words_call_for_is_asked_about_with_no_model_run() {
    let (mut harness, server) = searching(searches_and_says(FOUND).into()).await;

    let shown = run_script(&mut harness, async |user| {
        hears(user, FORCED, SEARCH_QUESTION).await;
        assert_eq!(sent(&server).await, Vec::<String>::new(), "before the yes");
        // As a call by name brings it.
        say(user, "Hey Jarvis, yes please.").await;
    })
    .await;

    assert_eq!(sent(&server).await, [FORCED]);
    assert_eq!(times_said(&shown, SEARCH_QUESTION), 1);
    let requests = harness.model.requests();
    assert_eq!(requests.len(), 2, "only the yes runs the model");
    assert_eq!(requests[0].tool_choice, Some(ToolChoice::Required));
    assert_eq!(
        requests[0].chat_history.last(),
        Some(&user_message(&format!("{FORCED}{SEARCH_NOTE}")))
    );
}

#[tokio::test]
async fn a_name_alone_asks_nothing_while_no_search_is_wanted() {
    let (mut harness, server) = searching(vec![says("How nice, sir.")]).await;

    let shown = run_script(&mut harness, async |user| {
        say(user, "Mara is coming over soon").await;
    })
    .await;

    assert_eq!(times_said(&shown, SEARCH_QUESTION), 0);
    assert_eq!(sent(&server).await, Vec::<String>::new());
}

#[tokio::test]
async fn going_back_to_a_conversation_drops_the_search() {
    let (mut harness, server) = searching(vec![says("Very well."), says("Very well.")]).await;
    super::continue_conversation::seed_conversation(&harness, "old question").await;

    run_script(&mut harness, async |user| {
        hears(user, FORCED, SEARCH_QUESTION).await;
        hears(
            user,
            "go back to our last conversation",
            "Back to our last conversation, sir.",
        )
        .await;
        say(user, "yes").await;
    })
    .await;

    assert_eq!(sent(&server).await, Vec::<String>::new());
}

#[tokio::test]
async fn anything_but_a_yes_drops_the_search() {
    // (lines after the question, model runs they make)
    let cases: [(&[&str], usize); 5] = [
        (&["no", "yes"], 1),
        (&["Tell me a joke", "yes"], 2),
        (&["/reset", "yes"], 1),
        (&["Start over.", "yes"], 1),
        (&["/help", "yes"], 1),
    ];
    for (lines, runs) in cases {
        let (mut harness, server) = searching(vec![says("Very well."), says("Very well.")]).await;

        let shown = run_script(&mut harness, async |user| {
            hears(user, FORCED, SEARCH_QUESTION).await;
            for line in lines {
                user.type_(format!("{line}\n").as_bytes()).await;
            }
            // The last "yes" is an ordinary prompt.
            user.wait_for(AssistantState::Idle).await;
            if runs == 2 {
                user.wait_for(AssistantState::Idle).await;
            }
        })
        .await;

        assert_eq!(sent(&server).await, Vec::<String>::new(), "{lines:?}");
        assert_eq!(harness.model.requests().len(), runs, "{lines:?}");
        let refused = usize::from(lines[0] == "no");
        assert_eq!(times_said(&shown, NO_SEARCH_LINE), refused, "{lines:?}");
    }
}

#[tokio::test]
async fn a_yes_to_a_search_after_two_minutes_is_an_ordinary_prompt() {
    for (waited, searched) in [(Duration::from_secs(110), 1), (Duration::from_secs(120), 0)] {
        let turns = if searched == 1 {
            searches_and_says(FOUND).into()
        } else {
            vec![says("Yes to what?")]
        };
        let (mut harness, server) = searching(turns).await;

        run_script(&mut harness, async |user| {
            hears(user, FORCED, SEARCH_QUESTION).await;
            tokio::time::pause();
            tokio::time::advance(waited).await;
            tokio::time::resume();
            say(user, "yes").await;
        })
        .await;

        assert_eq!(sent(&server).await.len(), searched, "{waited:?}");
    }
}

#[tokio::test]
async fn while_a_timer_waits_for_its_yes_no_search_is_asked_about() {
    let (mut harness, server) = searching(vec![says("Around thirty, sir."), says("Yes?")]).await;
    let (link, service, _timers_directory) = timer_link().await;
    let handle = link.handle.clone();
    let proposed = handle
        .propose(None, jiff::Timestamp::now().as_millisecond() + 10 * 60_000)
        .await
        .expect("proposed");
    handle
        .watch_shown()
        .wait_for(|timers| timers.iter().any(|timer| timer.id == proposed.id))
        .await
        .expect("the service is running");

    let shown = run_with_timers(
        &mut harness,
        &mut None::<FailingSpeech>,
        Taps::none(),
        no_announcements(),
        None,
        Some(link),
        async |user| {
            say(user, FORCED).await;
            hears(user, "yes", "Set.").await;
            say(user, "yes").await;
        },
    )
    .await;
    service.abort();

    assert_eq!(times_said(&shown, SEARCH_QUESTION), 0);
    assert_eq!(sent(&server).await, Vec::<String>::new());
    assert_eq!(harness.model.requests().len(), 2);
    assert_eq!(handle.shown()[0].state, crate::storage::TimerState::Running);
}

#[tokio::test]
async fn a_promised_search_is_made_and_the_promise_leaves_the_conversation() {
    let mut turns = vec![says(PROMISE)];
    turns.extend(searches_and_says(FOUND));
    turns.push(says("You are welcome."));
    let (mut harness, server) = searching(turns).await;

    let shown = run_script(&mut harness, async |user| {
        say(user, PLAIN).await;
        user.wait_for(AssistantState::Idle).await;
        say(user, "thank you").await;
    })
    .await;

    assert_eq!(sent(&server).await, [PLAIN]);
    assert_eq!(times_said(&shown, SEARCH_QUESTION), 0);
    let requests = harness.model.requests();
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[1].tool_choice, Some(ToolChoice::Required));
    assert_eq!(
        requests[1].chat_history.len(),
        3,
        "the system prompt, the facts and the sentence"
    );
    assert!(!holds(&harness, 1, PROMISE));
    assert!(!holds(&harness, 3, PROMISE), "nor later");
    assert!(holds(&harness, 3, FOUND));
}

/// What he once said was brought up, so nothing of that run may reach the web (W4).
#[tokio::test]
async fn a_search_promised_beside_something_he_once_said_is_not_made() {
    let embedder = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&embedder)
        .await;
    let mut vector = vec![0.0_f32; 384];
    vector[0] = 1.0;
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"data": [{"embedding": vector}]})),
        )
        .mount(&embedder)
        .await;
    let embeddings = RemoteEmbeddings::new(&EmbeddingConfig {
        base_url: format!("{}/v1", embedder.uri()),
        model: "bge-test".to_owned(),
    })
    .expect("a localhost URL is allowed");
    let (harness, server) = searching(vec![says(PROMISE)]).await;
    let directory = tempfile::tempdir().expect("a temporary directory opens");
    let database = directory.path().join("jarvis.sqlite3");
    let seed = crate::storage::ConversationArchive::open(&database)
        .await
        .expect("archive opens");
    seed.append_turn(
        "I liked that ramen place in Hapjeong.",
        ArchiveOutcome::Completed("Noted, sir.".to_owned()),
        MemoryEligibility::Eligible,
        &[],
        None,
    )
    .await
    .expect("the turn archives");
    drop(seed);
    let mut session = ConversationSession::new(database);
    session.reset().await.expect("the archive opens");
    let memory = MemoryService::open(
        session.memory_repository().expect("archive is open"),
        embeddings,
    );
    memory.wait_until_embedder_idle().await;
    memory.run_idle_pass().await.expect("the memory embeds");

    run_input_loop(
        &harness.assistant,
        &mut session,
        Some(&memory),
        &mut None::<FailingSpeech>,
        &mut BufReader::new(std::io::Cursor::new(b"Which ramen place was it?\n/exit\n")),
        Taps::none(),
        no_announcements(),
        None,
        &mut TerminalPresenter::with_writer(Vec::new()),
        None,
        Calls::none(),
        &harness.panels,
        &NO_BOARD,
        None,
        None,
        &NO_CODE,
        None,
        None,
    )
    .await
    .expect("piped input completes");

    assert!(holds(&harness, 0, "Hapjeong"), "it was brought up");
    assert_eq!(harness.model.requests().len(), 1);
    assert_eq!(sent(&server).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_search_promised_twice_is_not_tried_a_third_time() {
    let (mut harness, server) = searching(vec![says(PROMISE), says(PROMISE)]).await;

    run_script(&mut harness, async |user| {
        say(user, PLAIN).await;
        user.wait_for(AssistantState::Idle).await;
    })
    .await;

    assert_eq!(harness.model.requests().len(), 2);
    assert_eq!(sent(&server).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_promised_search_for_something_private_is_asked_about() {
    let mut turns = vec![says(PROMISE)];
    turns.extend(searches_and_says(FOUND));
    let (mut harness, server) = searching(turns).await;

    let shown = run_script(&mut harness, async |user| {
        say(user, NAMED).await;
        assert_eq!(sent(&server).await, Vec::<String>::new(), "before the yes");
        say(user, "yes").await;
    })
    .await;

    assert_eq!(sent(&server).await, [NAMED]);
    assert_eq!(times_said(&shown, SEARCH_QUESTION), 1);
    assert_eq!(harness.model.requests().len(), 3);
    assert!(!holds(&harness, 1, PROMISE));
}

#[tokio::test]
async fn a_promise_that_ends_in_a_question_searches_nothing() {
    let reply = "I can certainly look that up for you, sir. What exactly is her job?";
    for prompt in [PLAIN, NAMED] {
        let (mut harness, server) = searching(vec![says(reply)]).await;

        let shown = run_script(&mut harness, async |user| say(user, prompt).await).await;

        assert_eq!(harness.model.requests().len(), 1, "{prompt}");
        assert_eq!(times_said(&shown, SEARCH_QUESTION), 0, "{prompt}");
        assert_eq!(sent(&server).await, Vec::<String>::new(), "{prompt}");
    }
}

#[tokio::test]
async fn without_the_search_tool_a_promise_and_a_name_change_nothing() {
    let mut harness = harness_answering(vec![says(PROMISE), says("Yes?")]).await;
    seed_fact(&harness, "My sister is called Mara").await;

    let shown = run_script(&mut harness, async |user| {
        say(user, NAMED).await;
        say(user, "yes").await;
    })
    .await;

    assert_eq!(times_said(&shown, SEARCH_QUESTION), 0);
    let requests = harness.model.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].tool_choice, Some(ToolChoice::Auto));
    assert!(holds(&harness, 1, PROMISE), "the conversation is as before");
}

#[tokio::test]
async fn the_search_question_is_spoken_in_place_of_the_models_reply() {
    let (mut harness, _server) =
        searching(vec![asks_for_a_search(), says("I cannot say, sir.")]).await;
    let held = HeldSpeech::new();
    held.release.add_permits(1);
    let mut speech = Some(held.clone());

    run_with_timers(
        &mut harness,
        &mut speech,
        Taps::none(),
        no_announcements(),
        None,
        None,
        async |user| say(user, NAMED).await,
    )
    .await;

    assert_eq!(*held.said.lock().expect("the log lock"), [SEARCH_QUESTION]);
}

#[tokio::test]
async fn a_yes_typed_over_the_spoken_search_question_sends_the_sentence() {
    let mut turns = vec![asks_for_a_search(), says("I cannot say, sir.")];
    turns.extend(searches_and_says(FOUND));
    let (mut harness, server) = searching(turns).await;
    let held = HeldSpeech::new();
    let mut speech = Some(held.clone());

    run_with_timers(
        &mut harness,
        &mut speech,
        Taps::none(),
        no_announcements(),
        None,
        None,
        async |user| {
            user.type_(format!("{NAMED}\n").as_bytes()).await;
            user.wait_for_notice_containing(SEARCH_QUESTION).await;
            user.type_(b"yes\n").await;
            // The answer of the yes is spoken to its end.
            held.release.add_permits(2);
            user.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(sent(&server).await, [NAMED]);
}

#[tokio::test]
async fn a_promised_search_is_dropped_when_he_types_over_the_promise() {
    let (mut harness, server) = searching(vec![says(PROMISE), says("Very well.")]).await;
    let held = HeldSpeech::new();
    let mut speech = Some(held.clone());

    run_with_timers(
        &mut harness,
        &mut speech,
        Taps::none(),
        no_announcements(),
        None,
        None,
        async |user| {
            user.type_(format!("{PLAIN}\n").as_bytes()).await;
            user.wait_for_answer(PROMISE).await;
            held.began.notified().await;
            user.type_(b"never mind\n").await;
            held.release.add_permits(2);
            user.wait_for_answer("Very well.").await;
        },
    )
    .await;

    assert_eq!(harness.model.requests().len(), 2);
    assert_eq!(sent(&server).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_spoken_yes_after_listen_still_answers_the_search_question() {
    let (harness, server) = searching(searches_and_says(FOUND).into()).await;
    let mut harness = harness
        .with_voice(&self_ending_script(20_000), transcript_reply("Yes."))
        .await;

    run_script(&mut harness, async |user| {
        hears(user, FORCED, SEARCH_QUESTION).await;
        user.type_(b"/listen\n").await;
        user.wait_for_answer(FOUND).await;
    })
    .await;

    assert_eq!(sent(&server).await, [FORCED]);
}

#[tokio::test]
async fn a_timers_reminder_does_not_drop_the_search_question() {
    let mut turns = vec![says("Time is up, sir.")];
    turns.extend(searches_and_says(FOUND));
    let (mut harness, server) = searching(turns).await;
    let (link, service, _timers_directory) = timer_link().await;
    let handle = link.handle.clone();
    let proposed = handle
        .propose(None, jiff::Timestamp::now().as_millisecond() + 10 * 60_000)
        .await
        .expect("proposed");
    let timer = handle.confirm(proposed.id).await.expect("set");
    handle
        .watch_shown()
        .wait_for(|timers| {
            timers
                .iter()
                .all(|timer| timer.state == crate::storage::TimerState::Running)
                && !timers.is_empty()
        })
        .await
        .expect("the service is running");
    // The test says when the timer ends: after the question, on any machine.
    let (ends, events) = mpsc::channel(1);
    let link = crate::features::timers::TimerLink {
        handle: link.handle,
        events,
    };

    run_with_timers(
        &mut harness,
        &mut None::<FailingSpeech>,
        Taps::none(),
        no_announcements(),
        None,
        Some(link),
        async |user| {
            hears(user, FORCED, SEARCH_QUESTION).await;
            let ended = crate::features::timers::TimerEvent::Ended {
                timer,
                late_by: None,
            };
            ends.send(ended).await.expect("the loop reads timer events");
            user.wait_for_answer("Time is up, sir.").await;
            user.type_(b"yes\n").await;
            user.wait_for_answer(FOUND).await;
        },
    )
    .await;
    service.abort();

    assert_eq!(sent(&server).await, [FORCED]);
}

/// Darren's two sentences and what Gemma said to each, with no call, on
/// 2026-12-30: each ends in a real search with its results on the screen.
#[tokio::test]
async fn the_promises_darren_heard_about_korea_end_in_a_search_on_the_screen() {
    let cases = [
        (
            "Hey Jarvis, is there anything I can do in Korea?",
            "is there anything I can do in Korea?",
            "I can certainly look that up for you, sir. I will search the web for things you \
             can do in Korea.",
        ),
        (
            "Hey Jarvis, can you show me what to do in Korea?",
            "can you show me what to do in Korea?",
            "I can search the web for things you can do in Korea, sir.",
        ),
    ];
    let mut turns = Vec::new();
    for (_, _, promise) in cases {
        turns.push(says(promise));
        turns.extend(searches_and_says(FOUND));
    }
    let (mut harness, server) = searching(turns).await;
    let (panels, inbox) = crate::features::panel::channel();
    let (to_orb, mut screen) = mpsc::channel(8);
    let (events, from_orb) = mpsc::channel(8);
    let orb = crate::interfaces::orb::OrbHandle {
        to_orb,
        from_orb,
        screens: tokio::sync::watch::channel(1).1,
    };
    let shows = tokio::spawn(async move {
        let _events = events;
        inbox.run(Some(orb), Default::default()).await;
    });
    harness.assistant = assistant_searching(&harness.model, &server, panels);

    run_script(&mut harness, async |user| {
        for (said, _, _) in cases {
            say(user, said).await;
            user.wait_for(AssistantState::Idle).await;
        }
    })
    .await;
    shows.abort();

    assert_eq!(sent(&server).await, cases.map(|(_, sent, _)| sent));
    let mut lists = 0;
    while let Ok(message) = screen.try_recv() {
        lists += usize::from(matches!(message, orb_protocol::ToOrb::ShowSearch(_)));
    }
    assert_eq!(lists, cases.len());
    assert_eq!(harness.model.requests().len(), 6);
    assert!(
        !holds(&harness, 4, "I can certainly look that up"),
        "the first promise is gone by the second question"
    );
}

/// The same as Darren hears it: the search follows once the promise was said.
#[tokio::test]
async fn a_spoken_promise_is_followed_by_the_search_and_its_answer() {
    let promise = "I can search the web for things you can do in Korea, sir.";
    let mut turns = vec![says(promise)];
    turns.extend(searches_and_says(FOUND));
    let (mut harness, server) = searching(turns).await;
    let held = HeldSpeech::new();
    held.release.add_permits(2);
    let mut speech = Some(held.clone());

    run_with_timers(
        &mut harness,
        &mut speech,
        Taps::none(),
        no_announcements(),
        None,
        None,
        async |user| {
            say(user, "Hey Jarvis, can you show me what to do in Korea?").await;
            user.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(
        sent(&server).await,
        ["can you show me what to do in Korea?"]
    );
    // The voice gets a long sentence in pieces.
    let said = held.said.lock().expect("the log lock").join(" ");
    assert_eq!(said, format!("{promise} {FOUND}"));
}
