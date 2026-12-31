use std::time::Duration;

use crate::features::assistant::{
    CallUsage, GaveUp, LookBackCandidate, LookBackReport, ModelStage,
};
use crate::storage::SourceId;

use super::{format_first_audio, format_look_back, format_model_stage};

fn stage(first_text: Option<Duration>) -> ModelStage {
    ModelStage {
        turn: 1,
        completed: true,
        elapsed: Some(Duration::from_millis(900)),
        first_text,
        usage: CallUsage::Unavailable,
    }
}

#[test]
fn model_stage_line_reports_time_to_first_text_when_a_delta_was_observed() {
    assert_eq!(
        format_model_stage(&stage(Some(Duration::from_millis(250)))),
        "Model stage: turn=1 completed=true elapsed=Some(900ms) first_text=250ms usage=unavailable"
    );
}

#[test]
fn model_stage_line_marks_time_to_first_text_unavailable_when_no_text_streamed() {
    assert_eq!(
        format_model_stage(&stage(None)),
        "Model stage: turn=1 completed=true elapsed=Some(900ms) first_text=unavailable usage=unavailable"
    );
}

#[test]
fn first_audio_line_distinguishes_a_measurement_from_unavailable() {
    assert_eq!(
        format_first_audio(Some(Duration::from_millis(3400))),
        "Speech diagnostics (previous answer): time_to_first_audio=3.4s"
    );
    assert_eq!(
        format_first_audio(None),
        "Speech diagnostics (previous answer): time_to_first_audio=unavailable"
    );
}

/// `scripts/model-check/recall_check.py` reads these lines.
#[test]
fn a_look_back_line_holds_ids_and_numbers_only() {
    let candidate = |source, cosine, has_all_words, is_strong| LookBackCandidate {
        source: SourceId(source),
        cosine,
        has_all_words,
        is_strong,
    };
    let searched = LookBackReport::Searched {
        elapsed: Duration::from_millis(48),
        brought_up: 1,
        cosine_with_words: 0.75,
        cosine_alone: None,
        candidates: vec![
            candidate(3, 0.8123, true, true),
            candidate(7, 0.61, false, false),
        ],
    };
    assert_eq!(
        format_look_back(&searched),
        "Memory look back: elapsed=48ms brought_up=1 bar_with_words=0.7500 bar_alone=none \
         [source=3 cosine=0.8123 words=yes strong=yes] [source=7 cosine=0.6100 words=no \
         strong=no]"
    );
    let gave_up = LookBackReport::GaveUp {
        why: GaveUp::NoAnswer,
        elapsed: Duration::from_secs(1),
    };
    assert_eq!(
        format_look_back(&gave_up),
        "Memory look back: gave up (no answer in time) elapsed=1s"
    );
    assert_eq!(
        format_look_back(&LookBackReport::NotSearched),
        "Memory look back: not searched"
    );
}
