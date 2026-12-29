use std::{ffi::OsString, os::unix::ffi::OsStringExt, path::Path};

use super::{ApiKey, CodeQuestionsConfig};

impl ApiKey {
    pub(crate) fn for_test(key: &str) -> Self {
        Self(key.to_owned())
    }
}

fn config(value: Option<OsString>) -> Option<CodeQuestionsConfig> {
    CodeQuestionsConfig::from_value(value, Path::new("/srv/jarvis"))
}

#[test]
fn without_a_usable_key_code_questions_are_off() {
    let cases = [
        None,
        Some(OsString::from("")),
        Some(OsString::from("   ")),
        Some(OsString::from_vec(vec![0x66, 0xff])),
    ];
    for value in cases {
        assert!(config(value.clone()).is_none(), "{value:?}");
    }
}

#[test]
fn a_key_is_trimmed_and_the_checkout_is_where_jarvis_runs() {
    let config = config(Some("  sk-or-test \n".into())).expect("a key switches it on");

    assert_eq!(config.api_key.expose(), "sk-or-test");
    assert_eq!(config.checkout, Path::new("/srv/jarvis"));
    assert_eq!(
        config.models_file,
        Path::new("/srv/jarvis/code-models.json")
    );
}
