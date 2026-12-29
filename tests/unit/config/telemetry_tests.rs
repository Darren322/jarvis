use std::ffi::OsString;

use super::*;

#[test]
fn an_unset_or_empty_address_means_no_traces() {
    let cases = [
        (None, None),
        (Some(""), None),
        (Some("http://127.0.0.1:4318"), Some("http://127.0.0.1:4318")),
    ];

    for (value, expected) in cases {
        let config = TelemetryConfig::from_value(value.map(OsString::from));

        assert_eq!(
            config.map(|config| config.traces_url),
            expected.map(str::to_owned),
            "value {value:?}"
        );
    }
}
