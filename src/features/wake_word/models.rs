//! openWakeWord's three models, run with tract as openWakeWord 0.6.0 runs them
//! on a stream: sound to mel rows, mel rows to an embedding, embeddings to a
//! score.
//!
//! The model files are not part of Jarvis (`scripts/pi/wake-word-models.sh`).

use std::{collections::VecDeque, path::Path, sync::Arc};

use tract_onnx::prelude::*;

use super::{
    ScoreFrames, WakeWordError,
    frames::{FRAME_SAMPLES, Frame},
};

const MEL_MODEL: &str = "melspectrogram.onnx";
const EMBEDDING_MODEL: &str = "embedding_model.onnx";
const NAME_MODEL: &str = "hey_jarvis_v0.1.onnx";

/// Samples before a frame that the mel model sees again: 3 hops of 10 ms.
const LOOKBACK_SAMPLES: usize = 480;
const MEL_BINS: usize = 32;
/// Mel rows the embedding model takes.
const MEL_WINDOW_ROWS: usize = 76;
const EMBEDDING_VALUES: usize = 96;
/// Embeddings, one a frame, that the name model takes.
const WINDOW_EMBEDDINGS: usize = 16;
/// openWakeWord reports 0 for this many frames after a start.
const SILENT_FRAMES: u32 = 5;

type Plan = Arc<TypedRunnableModel>;

/// What the models keep of the frames before this one.
struct Buffers {
    /// The last frame and the lookback before it, as 16-bit sample values.
    sound: Vec<f32>,
    /// `MEL_WINDOW_ROWS` rows of `MEL_BINS`.
    mels: VecDeque<f32>,
    /// `WINDOW_EMBEDDINGS` embeddings of `EMBEDDING_VALUES`.
    embeddings: VecDeque<f32>,
    frames: u32,
}

impl Default for Buffers {
    fn default() -> Self {
        Self {
            sound: Vec::with_capacity(LOOKBACK_SAMPLES + 2 * FRAME_SAMPLES),
            mels: std::iter::repeat_n(1.0, MEL_WINDOW_ROWS * MEL_BINS).collect(),
            embeddings: std::iter::repeat_n(0.0, WINDOW_EMBEDDINGS * EMBEDDING_VALUES).collect(),
            frames: 0,
        }
    }
}

pub(super) struct Models {
    /// The mel model for the first frame, which has nothing before it.
    mel_first: Plan,
    mel: Plan,
    embedding: Plan,
    name: Plan,
    buffers: Buffers,
}

impl Models {
    /// Blocking. Runs each model once, so that files which load but are not
    /// these models are refused here.
    pub(super) fn load(dir: &Path) -> Result<Self, WakeWordError> {
        let mel = dir.join(MEL_MODEL);
        let mut models = Self {
            mel_first: plan(&mel, &[1, FRAME_SAMPLES])?,
            mel: plan(&mel, &[1, LOOKBACK_SAMPLES + FRAME_SAMPLES])?,
            embedding: plan(
                &dir.join(EMBEDDING_MODEL),
                &[1, MEL_WINDOW_ROWS, MEL_BINS, 1],
            )?,
            name: plan(
                &dir.join(NAME_MODEL),
                &[1, WINDOW_EMBEDDINGS, EMBEDDING_VALUES],
            )?,
            buffers: Buffers::default(),
        };
        // Two frames: the first goes through `mel_first`, the second through `mel`.
        for _ in 0..2 {
            models.score(&[0; FRAME_SAMPLES])?;
        }
        models.reset();
        Ok(models)
    }
}

impl ScoreFrames for Models {
    fn score(&mut self, frame: &Frame) -> Result<f32, WakeWordError> {
        let Buffers {
            sound,
            mels,
            embeddings,
            frames,
        } = &mut self.buffers;

        // The models take 16-bit sample values as floats, not -1 to 1.
        sound.extend(frame.iter().map(|&sample| f32::from(sample)));
        sound.drain(..sound.len().saturating_sub(LOOKBACK_SAMPLES + FRAME_SAMPLES));
        let mel = if sound.len() == FRAME_SAMPLES {
            &self.mel_first
        } else {
            &self.mel
        };
        let rows = run(mel, MEL_MODEL, &[1, sound.len()], sound)?;
        if !rows.len().is_multiple_of(MEL_BINS) {
            return Err(unusable(MEL_MODEL, &rows));
        }
        // openWakeWord's scaling between the first two models.
        mels.extend(rows.iter().map(|value| value / 10.0 + 2.0));
        mels.drain(..mels.len() - MEL_WINDOW_ROWS * MEL_BINS);

        let embedding = run(
            &self.embedding,
            EMBEDDING_MODEL,
            &[1, MEL_WINDOW_ROWS, MEL_BINS, 1],
            mels.make_contiguous(),
        )?;
        if embedding.len() != EMBEDDING_VALUES {
            return Err(unusable(EMBEDDING_MODEL, &embedding));
        }
        embeddings.extend(embedding);
        embeddings.drain(..EMBEDDING_VALUES);

        let answer = run(
            &self.name,
            NAME_MODEL,
            &[1, WINDOW_EMBEDDINGS, EMBEDDING_VALUES],
            embeddings.make_contiguous(),
        )?;
        let &[score] = answer.as_slice() else {
            return Err(unusable(NAME_MODEL, &answer));
        };
        *frames = frames.saturating_add(1);
        Ok(if *frames <= SILENT_FRAMES { 0.0 } else { score })
    }

    fn reset(&mut self) {
        self.buffers = Buffers::default();
    }
}

fn plan(path: &Path, input: &[usize]) -> Result<Plan, WakeWordError> {
    let load = || -> TractResult<Plan> {
        tract_onnx::onnx()
            .model_for_path(path)?
            .with_input_fact(0, f32::fact(input).into())?
            .into_optimized()?
            .into_runnable()
    };
    load().map_err(|source| WakeWordError::Load {
        path: path.to_owned(),
        source,
    })
}

/// The first output of one run of `plan` on `data`, flattened.
fn run(
    plan: &Plan,
    model: &'static str,
    shape: &[usize],
    data: &[f32],
) -> Result<Vec<f32>, WakeWordError> {
    let run = || -> TractResult<Vec<f32>> {
        let outputs = plan.run(tvec!(Tensor::from_shape(shape, data)?.into()))?;
        Ok(outputs[0]
            .to_plain_array_view::<f32>()?
            .iter()
            .copied()
            .collect())
    };
    run().map_err(|source| WakeWordError::Run { model, source })
}

fn unusable(model: &'static str, answer: &[f32]) -> WakeWordError {
    WakeWordError::Unusable {
        model,
        values: answer.len(),
    }
}
