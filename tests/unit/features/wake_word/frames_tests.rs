use super::*;

/// Sound in which every sample differs from its neighbours, as S16_LE bytes.
fn sound(samples: usize) -> Vec<u8> {
    (0..samples)
        .flat_map(|at| i16::try_from(at % 30_000).unwrap().to_le_bytes())
        .collect()
}

/// The samples of every frame got by pushing `sound` in chunks of these sizes,
/// repeated until it is used up.
fn framed(sound: &[u8], chunk_samples: &[usize]) -> Vec<i16> {
    let mut frames = Frames::default();
    let mut rest = sound;
    let mut out = Vec::new();
    for &samples in chunk_samples.iter().cycle() {
        if rest.is_empty() {
            break;
        }
        let (chunk, after) = rest.split_at((samples * 2).min(rest.len()));
        frames.push(chunk).for_each(|frame| out.extend(frame));
        rest = after;
    }
    out
}

#[test]
fn a_frame_is_given_with_its_last_sample_and_not_before() {
    let mut frames = Frames::default();
    let sound = sound(FRAME_SAMPLES);
    let (all_but_one, last) = sound.split_at((FRAME_SAMPLES - 1) * 2);

    assert_eq!(frames.push(all_but_one).count(), 0);
    let given: Vec<Frame> = frames.push(last).collect();

    assert_eq!(given.len(), 1);
    assert_eq!(given[0][0], 0);
    assert_eq!(given[0][FRAME_SAMPLES - 1], 1279);
}

#[test]
fn any_split_of_the_same_sound_into_chunks_gives_the_same_frames() {
    // Three whole frames and a part that never fills the fourth.
    let sound = sound(3 * FRAME_SAMPLES + 7);
    let expected: Vec<i16> = (0..3 * FRAME_SAMPLES)
        .map(|at| i16::try_from(at).unwrap())
        .collect();
    let splits: [&[usize]; 7] = [
        &[1],
        &[FRAME_SAMPLES - 1],
        &[FRAME_SAMPLES],
        &[FRAME_SAMPLES + 1],
        &[2048],
        &[100_000],
        &[1, 3000, 5, 1279],
    ];

    for split in splits {
        assert_eq!(framed(&sound, split), expected, "split {split:?}");
    }
}
