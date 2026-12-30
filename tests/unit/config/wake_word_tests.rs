use std::{ffi::OsString, path::Path};

use super::*;

#[test]
fn only_a_named_folder_turns_the_wake_word_on() {
    let cases = [
        (None, None),
        (Some(""), None),
        (Some("models"), Some("/srv/jarvis/models")),
        (Some("/opt/wake"), Some("/opt/wake")),
    ];

    for (value, expected) in cases {
        let config =
            WakeWordConfig::from_value(value.map(OsString::from), Path::new("/srv/jarvis"));

        assert_eq!(
            config.map(|config| config.dir),
            expected.map(PathBuf::from),
            "value {value:?}"
        );
    }
}
