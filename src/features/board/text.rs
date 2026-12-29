//! Markdown from the ticket files as the board shows it: one line of plain words.

/// `markdown` as one line: without backticks, stars outside code and link
/// targets, and without control characters.
pub(super) fn plain(markdown: &str) -> String {
    let mut words = String::with_capacity(markdown.len());
    push_plain(&mut words, markdown);
    words
        .split(|character: char| character.is_whitespace() || character.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Appends `markdown` to `out` without its marks. Spaces are tidied by [`plain`].
fn push_plain(out: &mut String, markdown: &str) {
    let mut rest = markdown;
    while let Some(first) = rest.chars().next() {
        if first == '`' {
            let ticks = rest.len() - rest.trim_start_matches('`').len();
            let (marks, after) = rest.split_at(ticks);
            // What stands in code is what is named, stars and all. A run with no
            // partner is only a mark.
            match closing_run(after, ticks) {
                Some(end) => {
                    out.push_str(&after[..end]);
                    rest = &after[end + marks.len()..];
                }
                None => rest = after,
            }
        } else if first == '['
            && let Some((label, after)) = link(rest)
        {
            push_plain(out, label);
            rest = after;
        } else {
            if first != '*' {
                out.push(first);
            }
            rest = &rest[first.len_utf8()..];
        }
    }
}

/// Where the next run of exactly `ticks` backticks starts.
fn closing_run(text: &str, ticks: usize) -> Option<usize> {
    let mut from = 0;
    while let Some(found) = text[from..].find('`') {
        let start = from + found;
        let length = text[start..].len() - text[start..].trim_start_matches('`').len();
        if length == ticks {
            return Some(start);
        }
        from = start + length;
    }
    None
}

/// The label of the link that `text` opens with, and what follows the link.
fn link(text: &str) -> Option<(&str, &str)> {
    let label_end = closing(text, '[', ']')?;
    let target = &text[label_end + 1..];
    if !target.starts_with('(') {
        return None;
    }
    let target_end = closing(target, '(', ')')?;
    Some((&text[1..label_end], &target[target_end + 1..]))
}

/// Where the bracket that `text` opens with is closed, counting nested ones.
pub(super) fn closing(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0_usize;
    for (at, character) in text.char_indices() {
        if character == open {
            depth += 1;
        } else if character == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(at);
            }
        }
    }
    None
}

/// `text` in at most `max_chars` characters. A longer one ends in an ellipsis,
/// which counts towards the limit.
pub(super) fn cut(text: &str, max_chars: usize) -> String {
    if text.chars().nth(max_chars).is_none() {
        return text.to_owned();
    }
    let kept: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

#[cfg(test)]
#[path = "../../../tests/unit/features/board/text_tests.rs"]
mod tests;
