use std::{env, ffi::OsString};

const TRACES_URL_VAR: &str = "JARVIS_TRACES_URL";

/// Traces, which are off unless a viewer's address is named. The address is
/// checked by `telemetry`, not here, so a refused one never stops Jarvis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TelemetryConfig {
    /// The viewer's OTLP/HTTP address, as written.
    pub traces_url: String,
}

impl TelemetryConfig {
    pub(super) fn from_env() -> Option<Self> {
        Self::from_value(env::var_os(TRACES_URL_VAR))
    }

    /// An empty value counts as unset. One that is not Unicode is kept, mangled,
    /// so that it is refused with a warning rather than silently ignored.
    fn from_value(value: Option<OsString>) -> Option<Self> {
        let url = value.filter(|value| !value.is_empty())?;
        Some(Self {
            traces_url: url.to_string_lossy().into_owned(),
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/config/telemetry_tests.rs"]
mod tests;
