use std::{env, ffi::OsString};

const SEARCH_URL_VAR: &str = "JARVIS_SEARCH_URL";

/// Web search, which is off unless a SearXNG address is named. The address is
/// checked by the client, not here, so a refused one never stops Jarvis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchConfig {
    /// SearXNG's address, as written.
    pub url: String,
}

impl SearchConfig {
    pub(super) fn from_env() -> Option<Self> {
        Self::from_value(env::var_os(SEARCH_URL_VAR))
    }

    /// An empty value counts as unset. One that is not Unicode is kept, mangled,
    /// so that it is refused with a warning rather than silently ignored.
    fn from_value(value: Option<OsString>) -> Option<Self> {
        let url = value.filter(|value| !value.is_empty())?;
        Some(Self {
            url: url.to_string_lossy().into_owned(),
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/config/web_search_tests.rs"]
mod tests;
