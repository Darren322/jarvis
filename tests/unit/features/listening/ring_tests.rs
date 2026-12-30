use super::*;

/// `samples` samples whose values count up from `first`, so a lost, doubled or
/// moved one shows.
fn counted(first: u16, samples: usize) -> Vec<u8> {
    (0..samples)
        .flat_map(|index| first.wrapping_add(index as u16).to_le_bytes())
        .collect()
}

#[test]
fn two_seconds_are_kept_to_the_byte() {
    assert_eq!(PAST_BYTES, 64_000);
    let mut ring = RecentSound::new();
    let two_seconds = counted(0, 32_000);
    ring.push(&two_seconds);
    assert_eq!(ring.newest(usize::MAX), two_seconds);

    // One sample more pushes the oldest one out.
    ring.push(&counted(32_000, 1));
    assert_eq!(ring.newest(usize::MAX), counted(1, 32_000));
}

#[test]
fn many_small_pushes_keep_only_the_newest_two_seconds() {
    let mut ring = RecentSound::new();
    let all = counted(0, 50_000);
    for chunk in all.chunks(1_234) {
        ring.push(chunk);
    }
    assert_eq!(ring.newest(usize::MAX), all[all.len() - PAST_BYTES..]);
}

#[test]
fn one_push_longer_than_the_ring_keeps_its_end() {
    let mut ring = RecentSound::new();
    ring.push(&counted(7, 3));
    let long = counted(100, 40_000);
    ring.push(&long);
    assert_eq!(ring.newest(usize::MAX), long[long.len() - PAST_BYTES..]);
}

#[test]
fn a_shorter_part_is_the_newest_whole_samples() {
    let mut ring = RecentSound::new();
    assert!(ring.newest(10).is_empty());
    ring.push(&counted(0, 8));
    // (bytes asked for, the samples expected)
    let cases = [
        (0, counted(0, 0)),
        (1, counted(0, 0)),
        (4, counted(6, 2)),
        (5, counted(6, 2)),
        (16, counted(0, 8)),
        (18, counted(0, 8)),
    ];
    for (asked, expected) in cases {
        assert_eq!(ring.newest(asked), expected, "asked {asked}");
    }
}
