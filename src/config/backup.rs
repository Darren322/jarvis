use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

use super::resolve_from;

const DISK_VAR: &str = "JARVIS_BACKUP_DISK";

/// The backup, which is off unless the other disk is named (observability 03).
/// Nothing here touches either disk: one that hangs must not stop the start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupConfig {
    /// `JARVIS_BACKUP_DISK`: where the disk that gets the database's copies is
    /// mounted.
    pub disk: PathBuf,
    /// The home folder, which gets the copies of the private files, as
    /// `scripts/pi/backup.py` has it.
    pub home: PathBuf,
}

impl BackupConfig {
    pub(super) fn from_env(current_dir: &Path) -> Option<Self> {
        Self::from_values(env::var_os(DISK_VAR), env::home_dir(), current_dir)
    }

    /// An empty value counts as unset.
    fn from_values(
        disk: Option<OsString>,
        home: Option<PathBuf>,
        current_dir: &Path,
    ) -> Option<Self> {
        let disk = disk.filter(|value| !value.is_empty())?;
        let home = home.filter(|home| !home.as_os_str().is_empty())?;
        Some(Self {
            disk: resolve_from(current_dir, PathBuf::from(disk)),
            home: resolve_from(current_dir, home),
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/config/backup_tests.rs"]
mod tests;
