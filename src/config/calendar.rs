use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

use super::resolve_from;

const TOKEN_FILE_VAR: &str = "JARVIS_CALENDAR_TOKEN_FILE";

/// Google Calendar, which is off unless a login file is named. The file is read
/// by the client, so a missing or bad one never stops Jarvis from starting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarConfig {
    /// The login JSON, readable by its owner only.
    pub token_file: PathBuf,
}

impl CalendarConfig {
    pub(super) fn from_env(current_dir: &Path) -> Option<Self> {
        Self::from_value(env::var_os(TOKEN_FILE_VAR), current_dir)
    }

    /// An empty value counts as unset.
    fn from_value(value: Option<OsString>, current_dir: &Path) -> Option<Self> {
        let path = value.filter(|value| !value.is_empty())?;
        Some(Self {
            token_file: resolve_from(current_dir, PathBuf::from(path)),
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/config/calendar_tests.rs"]
mod tests;
