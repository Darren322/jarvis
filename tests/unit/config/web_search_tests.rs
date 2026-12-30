use std::ffi::OsString;

use super::*;

/// (value of the variable, address it gives)
#[test]
fn search_is_off_when_the_address_is_unset_or_empty_and_keeps_it_as_written_otherwise() {
    let cases = [
        (None, None),
        (Some(""), None),
        (Some("http://127.0.0.1:8888"), Some("http://127.0.0.1:8888")),
        // Refused by the client, with a warning, and not silently ignored here.
        (Some("https://example.com"), Some("https://example.com")),
    ];

    for (value, expected) in cases {
        let config = SearchConfig::from_value(value.map(OsString::from));

        assert_eq!(
            config.map(|config| config.url).as_deref(),
            expected,
            "value {value:?}"
        );
    }
}
