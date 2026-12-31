use rig_core::{
    completion::Usage,
    message::Message,
    test_utils::{MockCompletionModel, MockStreamEvent},
};

use super::{
    MAX_TITLE_OUTPUT_BYTES, SAID_MARKER, TITLE_MAX_TOKENS, TITLE_PROMPT, TitleWriter, render_prompt,
};

fn answer(text: &str) -> Vec<MockStreamEvent> {
    vec![
        MockStreamEvent::text(text),
        MockStreamEvent::final_response(Usage::new()),
    ]
}

#[test]
fn the_prompt_has_one_place_for_his_words_and_asks_for_what_is_read() {
    assert_eq!(TITLE_PROMPT.matches(SAID_MARKER).count(), 1);
    assert!(TITLE_PROMPT.contains("\"NONE\""));
    assert!(TITLE_PROMPT.contains("at most six words"));
    let one = render_prompt("my cat is Miso");
    let shared = TITLE_PROMPT
        .split_once(SAID_MARKER)
        .expect("the prompt has its marker")
        .0;
    assert!(one.starts_with(shared));
    assert!(one.ends_with("my cat is Miso\nTitle:\n"));
}

#[tokio::test]
async fn the_request_is_the_prompt_and_the_words_with_no_tools_and_no_conversation() {
    let model = MockCompletionModel::from_stream_turns([answer("Miso the cat")]);
    let handle = model.clone();

    let text = TitleWriter::new(model)
        .write("my cat is Miso")
        .await
        .expect("the run succeeds");

    assert_eq!(text, "Miso the cat");
    let requests = handle.requests();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert!(request.tools.is_empty(), "the model is offered no tool");
    assert_eq!(request.preamble, None);
    assert_eq!(request.temperature, Some(0.0));
    assert_eq!(request.max_tokens, Some(TITLE_MAX_TOKENS));
    assert!(request.documents.is_empty());
    assert_eq!(
        request.chat_history.iter().collect::<Vec<_>>(),
        [&Message::user(render_prompt("my cat is Miso"))]
    );
}

#[tokio::test]
async fn an_answer_past_the_byte_limit_is_not_read() {
    for (bytes, read) in [
        (MAX_TITLE_OUTPUT_BYTES, MAX_TITLE_OUTPUT_BYTES),
        (MAX_TITLE_OUTPUT_BYTES + 1, 0),
    ] {
        let model = MockCompletionModel::from_stream_turns([answer(&"a".repeat(bytes))]);
        let text = TitleWriter::new(model)
            .write("anything")
            .await
            .expect("the run succeeds");
        assert_eq!(text.len(), read, "{bytes} bytes");
    }
}
