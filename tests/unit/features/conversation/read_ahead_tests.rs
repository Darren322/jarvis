use rig_core::message::Message;

use super::{READ_AHEAD, SavedPrompts};
use crate::features::assistant::{CacheWarmup, SavedPrompt};
use crate::storage::SessionId;

fn warmup() -> CacheWarmup {
    CacheWarmup::new(Vec::new(), Message::user("Hello."))
}

/// Saves all there is to save, and says where each went, in order.
fn save_all(saved: &mut SavedPrompts, start: u64, latest: &[(i64, u64)]) -> Vec<SavedPrompt> {
    let mut went_to = Vec::new();
    loop {
        let latest = latest
            .iter()
            .map(|(id, fingerprint)| (SessionId(*id), warmup(), *fingerprint))
            .collect();
        let Some(next) = saved.next((warmup(), start), latest) else {
            return went_to;
        };
        saved.saved(next.saving);
        went_to.push(next.saving.save_as);
        assert!(went_to.len() <= READ_AHEAD + 1, "it comes to an end");
    }
}

#[test]
fn the_start_then_the_newest_are_saved_and_what_an_earlier_run_left_is_written_over() {
    use SavedPrompt::{Conversation, Start};
    let mut saved = SavedPrompts::default();
    assert_eq!(
        save_all(&mut saved, 1, &[(9, 90), (8, 80)]),
        [
            Start,
            Conversation(0),
            Conversation(1),
            Conversation(2),
            Conversation(3),
            Conversation(4)
        ]
    );
    assert_eq!(saved.find(SessionId(9), 90), Some(Conversation(0)));
    assert_eq!(saved.find(SessionId(9), 91), None, "it has changed");
    assert_eq!(save_all(&mut saved, 1, &[(9, 90), (8, 80)]), []);
}

#[test]
fn only_what_changed_is_saved_again_and_a_deleted_one_is_written_over() {
    use SavedPrompt::{Conversation, Start};
    let mut saved = SavedPrompts::default();
    let five = [(9, 90), (8, 80), (7, 70), (6, 60), (5, 50)];
    save_all(&mut saved, 1, &five);

    // He talked on in 8.
    let talked_on = [(8, 81), (9, 90), (7, 70), (6, 60), (5, 50)];
    assert_eq!(save_all(&mut saved, 1, &talked_on), [Conversation(1)]);
    // A new one takes the place of the oldest.
    let new = [(10, 100), (8, 81), (9, 90), (7, 70), (6, 60)];
    assert_eq!(save_all(&mut saved, 1, &new), [Conversation(4)]);
    // 9 is deleted.
    let without = [(10, 100), (8, 81), (7, 70), (6, 60)];
    assert_eq!(save_all(&mut saved, 1, &without), [Conversation(0)]);
    assert_eq!(saved.find(SessionId(9), 90), None);
    // A fact changed how all of them begin.
    let changed = without.map(|(id, fingerprint)| (id, fingerprint + 1));
    assert_eq!(
        save_all(&mut saved, 2, &changed)[..2],
        [Start, Conversation(4)]
    );
}
