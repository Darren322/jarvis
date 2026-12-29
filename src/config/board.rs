use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

use super::{configured_path, resolve_from};

const DIR_VAR: &str = "JARVIS_BOARD_DIR";
const DEFAULT_DIR: &str = "docs/specs";

/// Where the work board finds its ticket files (work-board 01).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardConfig {
    /// `JARVIS_BOARD_DIR`, else `docs/specs`. Read each time the board opens, so
    /// a missing one never stops Jarvis from starting.
    pub dir: PathBuf,
}

impl BoardConfig {
    pub(super) fn from_env(current_dir: &Path) -> Self {
        Self::from_value(env::var_os(DIR_VAR), current_dir)
    }

    /// An empty value counts as unset.
    fn from_value(value: Option<OsString>, current_dir: &Path) -> Self {
        Self {
            dir: resolve_from(current_dir, configured_path(value, DEFAULT_DIR)),
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/config/board_tests.rs"]
mod tests;
