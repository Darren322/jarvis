use std::path::Path;

use super::{MAX_MODEL_ID_BYTES, MAX_MODEL_NAME_BYTES, ModelFileError, ModelList};

fn file(entries: &[(&str, &str)]) -> String {
    let models: Vec<serde_json::Value> = entries
        .iter()
        .map(|(name, id)| serde_json::json!({"name": name, "id": id}))
        .collect();
    serde_json::json!({ "models": models }).to_string()
}

#[test]
fn the_checked_in_list_loads() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("code-models.json");

    let models = ModelList::load(&path).expect("code-models.json is usable");

    assert!(!models.all().is_empty());
}

#[test]
fn a_list_keeps_its_order() {
    let models = ModelList::parse(&file(&[("b", "v/b-1.5"), ("a", "v_x/a")])).expect("it loads");

    let names: Vec<&str> = models.all().iter().map(|model| &*model.name).collect();
    assert_eq!(names, ["b", "a"]);
    assert_eq!(models.all()[0].id, "v/b-1.5");
}

#[test]
fn a_file_that_cannot_be_read_is_named_as_such() {
    let error = ModelList::load(Path::new("/nonexistent/code-models.json"))
        .expect_err("there is no such file");

    assert!(matches!(error, ModelFileError::Read(_)), "{error}");
}

#[test]
fn a_bad_list_is_refused_with_what_is_wrong() {
    let cases = [
        ("not json".to_owned(), "it is not a list of models"),
        (r#"{"models": []}"#.to_owned(), "it lists no model"),
        (
            r#"{"models": [{"name": "a", "id": "v/a", "plugins": []}]}"#.to_owned(),
            "it is not a list of models",
        ),
        (
            r#"{"models": [{"name": "a", "id": "v/a"}], "provider": {}}"#.to_owned(),
            "it is not a list of models",
        ),
        (file(&[("", "v/a")]), "model 1 has no short name"),
        (
            file(&[("a", "v/a"), ("two words", "v/b")]),
            "model 2 has no short name",
        ),
        (
            file(&[("a", "v/a"), ("A", "v/b")]),
            "the model A is listed twice",
        ),
    ];
    for (json, expected) in cases {
        let error = ModelList::parse(&json).expect_err(&json);

        assert!(error.to_string().starts_with(expected), "{json}: {error}");
    }
}

#[test]
fn only_a_plain_vendor_and_model_is_an_id() {
    for id in [
        "model",
        "/model",
        "vendor/",
        "vendor/model/more",
        "vendor/model:online",
        "vendor/model:free",
        "@preset/mine",
        "vendor/model@preset/mine",
        "vendor/mo del",
    ] {
        let error = ModelList::parse(&file(&[("a", id)])).expect_err(id);

        assert!(
            matches!(&error, ModelFileError::Id { name } if name == "a"),
            "{id}: {error}"
        );
    }
}

#[test]
fn a_name_and_an_id_have_a_longest_length() {
    let name = "n".repeat(MAX_MODEL_NAME_BYTES);
    assert_eq!(MAX_MODEL_NAME_BYTES, 32);
    assert!(ModelList::parse(&file(&[(&name, "v/a")])).is_ok());
    assert!(ModelList::parse(&file(&[(&format!("{name}n"), "v/a")])).is_err());

    let id = format!("v/{}", "m".repeat(MAX_MODEL_ID_BYTES - 2));
    assert_eq!(id.len(), 128);
    assert!(ModelList::parse(&file(&[("a", &id)])).is_ok());
    assert!(ModelList::parse(&file(&[("a", &format!("{id}m"))])).is_err());
}
