//! The models a code question can be asked of: `code-models.json`.

use std::{fs, io, path::Path};

use serde::Deserialize;

/// The longest a model's short name may be.
pub(super) const MAX_MODEL_NAME_BYTES: usize = 32;
/// The longest a model's id may be.
pub(super) const MAX_MODEL_ID_BYTES: usize = 128;

#[derive(Debug, thiserror::Error)]
pub(crate) enum ModelFileError {
    #[error("it could not be read")]
    Read(#[source] io::Error),
    #[error("it is not a list of models with a name and an id each")]
    Parse(#[source] serde_json::Error),
    #[error("it lists no model")]
    Empty,
    #[error("model {number} has no short name of letters, digits, '.', '_' or '-'")]
    Name { number: usize },
    #[error("the model {name} is listed twice")]
    Repeated { name: String },
    #[error(
        "the id of the model {name} is not vendor/model; suffixes such as :online and presets are refused"
    )]
    Id { name: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModelChoice {
    /// What Darren calls it, as in `/code-model sonnet`.
    pub(crate) name: String,
    /// What OpenRouter calls it.
    pub(crate) id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelFile {
    models: Vec<ModelChoice>,
}

/// At least one model; the first is the default.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ModelList(Vec<ModelChoice>);

impl ModelList {
    pub(super) fn load(path: &Path) -> Result<Self, ModelFileError> {
        Self::parse(&fs::read_to_string(path).map_err(ModelFileError::Read)?)
    }

    fn parse(json: &str) -> Result<Self, ModelFileError> {
        let ModelFile { models } = serde_json::from_str(json).map_err(ModelFileError::Parse)?;
        if models.is_empty() {
            return Err(ModelFileError::Empty);
        }
        for (at, model) in models.iter().enumerate() {
            if !is_word(&model.name, MAX_MODEL_NAME_BYTES) {
                return Err(ModelFileError::Name { number: at + 1 });
            }
            let name = || model.name.clone();
            if models[..at]
                .iter()
                .any(|other| other.name.eq_ignore_ascii_case(&model.name))
            {
                return Err(ModelFileError::Repeated { name: name() });
            }
            if !is_model_id(&model.id) {
                return Err(ModelFileError::Id { name: name() });
            }
        }
        Ok(Self(models))
    }

    pub(super) fn all(&self) -> &[ModelChoice] {
        &self.0
    }
}

/// `vendor/model` and nothing else. A suffix or a preset can add a web search or
/// other routing to a request, and no model entry may do that.
fn is_model_id(id: &str) -> bool {
    id.len() <= MAX_MODEL_ID_BYTES
        && id.split_once('/').is_some_and(|(vendor, model)| {
            is_word(vendor, MAX_MODEL_ID_BYTES) && is_word(model, MAX_MODEL_ID_BYTES)
        })
}

fn is_word(text: &str, max_bytes: usize) -> bool {
    !text.is_empty()
        && text.len() <= max_bytes
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

#[cfg(test)]
#[path = "../../../tests/unit/features/code_questions/models_tests.rs"]
mod tests;
