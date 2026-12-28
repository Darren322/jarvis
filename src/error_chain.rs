use std::error::Error;

/// Joins an error and every `source()` beneath it with `: `, so a warning
/// names the underlying cause (e.g. `speech synthesis failed: tts synthesis
/// timed out`) rather than only the outermost message.
pub(crate) fn error_chain(error: &(dyn Error + 'static)) -> String {
    std::iter::successors(Some(error), |&error| error.source())
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(": ")
}

#[cfg(test)]
#[path = "../tests/unit/error_chain_tests.rs"]
mod tests;
