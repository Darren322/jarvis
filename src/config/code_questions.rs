use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

const API_KEY_VAR: &str = "OPENROUTER_API_KEY";
const MODELS_FILE: &str = "code-models.json";

/// The OpenRouter key. It has no `Debug` or `Display`, so it cannot be printed
/// by accident.
#[derive(Clone)]
pub struct ApiKey(String);

impl ApiKey {
    /// The key itself, for the request header alone.
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

/// Questions about Jarvis's code, answered by a cloud model: off unless a key is
/// set. The models file is read later, so a bad one never stops Jarvis from
/// starting.
#[derive(Clone)]
pub struct CodeQuestionsConfig {
    pub api_key: ApiKey,
    /// The checkout Jarvis runs from, whose published revision is read.
    pub checkout: PathBuf,
    /// The list of models, at the root of the checkout.
    pub models_file: PathBuf,
}

impl CodeQuestionsConfig {
    pub(super) fn from_env(current_dir: &Path) -> Option<Self> {
        Self::from_value(env::var_os(API_KEY_VAR), current_dir)
    }

    /// An empty key, or one that is not text, counts as unset.
    fn from_value(value: Option<OsString>, current_dir: &Path) -> Option<Self> {
        let key = value?.into_string().ok()?.trim().to_owned();
        (!key.is_empty()).then(|| Self {
            api_key: ApiKey(key),
            checkout: current_dir.to_path_buf(),
            models_file: current_dir.join(MODELS_FILE),
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/config/code_questions_tests.rs"]
mod tests;
