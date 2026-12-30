//! What a web search found (web-search 04): its message and its limits.

use orb_protocol::{
    MAX_SEARCH_RESULTS, MAX_SEARCH_SITE_CHARS, MAX_SEARCH_TEXT_CHARS, MAX_SEARCH_TITLE_CHARS,
    MAX_TO_ORB_LINE_BYTES, PanelName, SearchPanel, SearchPanelError, SearchResult, ToOrb,
};

/// The UI is built from the same example.
const EXAMPLE: &str = concat!(
    r#"{"type":"show_search","id":1767100000000,"#,
    r#""results":[{"title":"Things to do in Seoul","site":"visitkorea.or.kr","#,
    r#""text":"Palaces, markets and food.","picture":true}]}"#,
);

fn plain() -> SearchResult {
    SearchResult {
        title: "Things to do in Seoul".to_owned(),
        site: "visitkorea.or.kr".to_owned(),
        text: "Palaces, markets and food.".to_owned(),
        picture: true,
    }
}

#[test]
fn the_example_is_read_and_written_as_it_stands() {
    let message = ToOrb::decode(EXAMPLE).expect("decodes");
    let ToOrb::ShowSearch(panel) = &message else {
        panic!("it is what a search found");
    };
    assert_eq!(panel.id(), 1_767_100_000_000);
    assert_eq!(panel.results(), [plain()]);
    assert_eq!(message.encode().expect("encodes"), format!("{EXAMPLE}\n"));
}

#[test]
fn unknown_and_missing_fields_and_an_address_of_a_picture_are_refused() {
    let result = r#""title":"a","site":"b","text":"c""#;
    for line in [
        format!(r#"{{"type":"show_search","id":1,"x":1,"results":[{{{result},"picture":true}}]}}"#),
        format!(r#"{{"type":"show_search","results":[{{{result},"picture":true}}]}}"#),
        format!(r#"{{"type":"show_search","id":-1,"results":[{{{result},"picture":true}}]}}"#),
        format!(r#"{{"type":"show_search","id":1,"results":[{{{result}}}]}}"#),
        format!(r#"{{"type":"show_search","id":1,"results":[{{{result},"picture":true,"x":1}}]}}"#),
        format!(
            r#"{{"type":"show_search","id":1,"results":[{{{result},"picture":"https://example.com/a.jpg"}}]}}"#
        ),
        r#"{"type":"show_panel","panel":"search"}"#.to_owned(),
    ] {
        assert!(ToOrb::decode(&line).is_err(), "{line}");
    }
    // It opens with its results, never by name.
    assert!(serde_json::from_str::<PanelName>(r#""search""#).is_err());
}

#[test]
fn a_panel_shows_one_to_eight_results() {
    assert_eq!(MAX_SEARCH_RESULTS, 8);
    for (results, fits) in [(0, false), (1, true), (8, true), (9, false)] {
        let panel = SearchPanel::new(1, vec![plain(); results]);

        let expected = SearchPanelError::ResultCount { results };
        assert_eq!(panel.err(), (!fits).then_some(expected), "{results}");
    }
}

#[test]
fn a_title_a_site_and_a_text_have_their_limits() {
    let limits = (
        MAX_SEARCH_TITLE_CHARS,
        MAX_SEARCH_SITE_CHARS,
        MAX_SEARCH_TEXT_CHARS,
    );
    assert_eq!(limits, (120, 40, 300));
    let result = |title, site, text| SearchResult {
        title: "é".repeat(title),
        site: "é".repeat(site),
        text: "é".repeat(text),
        picture: false,
    };
    let second = |changed| SearchPanel::new(1, vec![plain(), changed]).err();
    assert_eq!(second(result(120, 40, 300)), None);
    for (changed, expected) in [
        (
            result(121, 40, 300),
            SearchPanelError::TitleTooLong {
                result: 2,
                chars: 121,
            },
        ),
        (
            result(120, 41, 300),
            SearchPanelError::SiteTooLong {
                result: 2,
                chars: 41,
            },
        ),
        (
            result(120, 40, 301),
            SearchPanelError::TextTooLong {
                result: 2,
                chars: 301,
            },
        ),
    ] {
        assert_eq!(second(changed), Some(expected));
    }
    // Decoding checks the same limits.
    let long = "x".repeat(121);
    let line = EXAMPLE.replace("Things to do in Seoul", &long);
    assert!(ToOrb::decode(&line).is_err());
}

#[test]
fn the_widest_results_fit_in_a_line() {
    let widest = SearchResult {
        title: "\u{1}".repeat(MAX_SEARCH_TITLE_CHARS),
        site: "\u{1}".repeat(MAX_SEARCH_SITE_CHARS),
        text: "\u{1}".repeat(MAX_SEARCH_TEXT_CHARS),
        picture: false,
    };
    let panel = SearchPanel::new(u64::MAX, vec![widest; MAX_SEARCH_RESULTS]).expect("fits");
    let line = ToOrb::ShowSearch(panel).encode().expect("it fits");
    assert!(line.len() <= MAX_TO_ORB_LINE_BYTES + 1);
}
