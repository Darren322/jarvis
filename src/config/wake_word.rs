use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

use super::resolve_from;

const DIR_VAR: &str = "JARVIS_WAKE_WORD_DIR";

/// Listening for "Hey Jarvis", which is off unless the models' folder is named.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WakeWordConfig {
    /// The folder with the three model files. Absolute. Read only when the
    /// detector is loaded, so a wrong one never stops Jarvis from starting.
    pub dir: PathBuf,
}

impl WakeWordConfig {
    pub(super) fn from_env(current_dir: &Path) -> Option<Self> {
        Self::from_value(env::var_os(DIR_VAR), current_dir)
    }

    /// An empty value counts as unset.
    fn from_value(value: Option<OsString>, current_dir: &Path) -> Option<Self> {
        let dir = value.filter(|value| !value.is_empty())?;
        Some(Self {
            dir: resolve_from(current_dir, dir.into()),
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/config/wake_word_tests.rs"]
mod tests;
