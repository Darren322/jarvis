use super::*;

/// The wakes among `scores`, as the positions that woke.
fn wakes(scores: &[f32]) -> Vec<usize> {
    let mut rule = WakeRule::default();
    scores
        .iter()
        .enumerate()
        .filter_map(|(at, &score)| rule.hear(score).then_some(at))
        .collect()
}

#[test]
fn a_score_wakes_from_0_5_and_not_just_under_it() {
    let cases: [(f32, &[usize]); 4] = [
        (0.5, &[0]),
        (0.5_f32.next_down(), &[]),
        (1.0, &[0]),
        (f32::NAN, &[]),
    ];

    for (score, expected) in cases {
        assert_eq!(wakes(&[score]), expected, "score {score}");
    }
}

#[test]
fn a_long_call_is_one_wake() {
    assert_eq!(wakes(&[0.0, 0.3, 0.9, 0.99, 0.9, 0.5, 0.2, 0.9]), [2]);
}

#[test]
fn the_next_wake_needs_12_low_frames_in_a_row_first() {
    let again = |between: &[f32]| {
        let scores: Vec<f32> = [&[0.9], between, &[0.9]].concat();
        wakes(&scores).len() == 2
    };
    let low = 0.1_f32.next_down();
    let mut broken_by_one_score_of_0_1 = [low; 23];
    broken_by_one_score_of_0_1[11] = 0.1;

    assert!(!again(&[low; 11]), "11 low frames are not yet enough");
    assert!(again(&[low; 12]), "12 low frames are two calls");
    assert!(!again(&[0.1; 40]), "0.1 is not low");
    assert!(
        !again(&broken_by_one_score_of_0_1),
        "the 12 must be in a row"
    );
}
