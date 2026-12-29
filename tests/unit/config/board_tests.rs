use std::{ffi::OsString, path::Path};

use super::*;

/// (value of the variable, directory it gives)
#[test]
fn the_board_directory_is_absolute_and_is_docs_specs_when_unset_or_empty() {
    let cases = [
        (None, "/srv/jarvis/docs/specs"),
        (Some(""), "/srv/jarvis/docs/specs"),
        (Some("/var/lib/specs"), "/var/lib/specs"),
        (Some("notes/specs"), "/srv/jarvis/notes/specs"),
    ];

    for (value, expected) in cases {
        let config = BoardConfig::from_value(value.map(OsString::from), Path::new("/srv/jarvis"));

        assert_eq!(config.dir, Path::new(expected), "value {value:?}");
    }
}
