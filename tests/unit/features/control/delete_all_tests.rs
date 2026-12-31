use super::*;

#[tokio::test(start_paused = true)]
async fn the_question_names_the_number_and_says_for_good_without_an_undo() {
    for (count, promise, question) in [
        (
            118,
            Promise::Undo,
            "Delete all 118 conversations, sir? You can undo it while the page is open.",
        ),
        (
            1,
            Promise::Undo,
            "Delete the one conversation, sir? You can undo it while the page is open.",
        ),
        (
            118,
            Promise::ForGood,
            "Delete all 118 conversations for good, sir?",
        ),
        (
            1,
            Promise::ForGood,
            "Delete the one conversation for good, sir?",
        ),
    ] {
        let ids = (1..=count).map(SessionId).collect();
        assert_eq!(WaitingDeleteAll::new(ids, promise).question(), question);
    }
}

#[tokio::test(start_paused = true)]
async fn a_yes_counts_for_two_minutes() {
    let waiting = WaitingDeleteAll::new(vec![SessionId(1)], Promise::Undo);

    tokio::time::advance(ANSWER_WINDOW - std::time::Duration::from_millis(1)).await;
    assert!(waiting.is_in_time());
    tokio::time::advance(std::time::Duration::from_millis(1)).await;

    assert!(!waiting.is_in_time());
}
