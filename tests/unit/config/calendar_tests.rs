use std::{ffi::OsString, path::Path};

use super::*;

/// (value of the variable, login file it gives)
#[test]
fn the_login_file_is_resolved_to_an_absolute_path_and_unset_or_empty_means_no_calendar() {
    let cases = [
        (None, None),
        (Some(""), None),
        (
            Some("/etc/jarvis/google.json"),
            Some("/etc/jarvis/google.json"),
        ),
        (
            Some("secrets/google.json"),
            Some("/srv/jarvis/secrets/google.json"),
        ),
    ];

    for (value, expected) in cases {
        let config =
            CalendarConfig::from_value(value.map(OsString::from), Path::new("/srv/jarvis"));

        assert_eq!(
            config.map(|config| config.token_file),
            expected.map(Into::into),
            "value {value:?}"
        );
    }
}
