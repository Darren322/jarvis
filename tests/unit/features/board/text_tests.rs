use super::*;

#[test]
fn markdown_marks_are_taken_out_and_the_words_stay_on_one_line() {
    let cases = [
        ("a plain line", "a plain line"),
        ("the `calendar` tool", "the calendar tool"),
        ("**What** was *not* seen", "What was not seen"),
        // A star inside code is part of what is named, not a mark.
        ("every `issues/*.md` file", "every issues/*.md file"),
        ("``a ` inside`` two", "a ` inside two"),
        ("a lone ` backtick", "a lone backtick"),
        ("[ADR 0001](docs/adr/0001.md) says", "ADR 0001 says"),
        ("see [the `spec`](../spec.md#x(y)).", "see the spec."),
        (
            "[a note] stays, (so does this)",
            "[a note] stays, (so does this)",
        ),
        ("an [unclosed link](docs", "an [unclosed link](docs"),
        // Identifiers and placeholders are words too.
        ("show_board for <dir>/<epic>", "show_board for <dir>/<epic>"),
        ("  two\n  lines\tand\u{1b}[2J  ", "two lines and [2J"),
        ("", ""),
    ];
    for (markdown, expected) in cases {
        assert_eq!(plain(markdown), expected, "{markdown:?}");
    }
}

#[test]
fn a_text_over_its_limit_is_cut_with_an_ellipsis_inside_the_limit() {
    let cases = [
        ("abcde", 5, "abcde"),
        ("abcdef", 5, "abcd…"),
        // Counted in characters, not bytes: 🍎 is 4 bytes.
        ("🍎🍎🍎🍎🍎", 5, "🍎🍎🍎🍎🍎"),
        ("🍎🍎🍎🍎🍎🍎", 5, "🍎🍎🍎🍎…"),
        // A cut that ends on a space leaves none before the ellipsis.
        ("abc def", 5, "abc…"),
        ("", 5, ""),
    ];
    for (text, limit, expected) in cases {
        assert_eq!(cut(text, limit), expected, "{text:?} at {limit}");
    }
}
