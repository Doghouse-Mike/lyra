//! Small HTML/entity helpers shared by the JSON mapper and the TTML parser.

use std::borrow::Cow;

/// Decode the entities Apple puts in editorial notes and TTML (`&amp;`, `&#39;`, …).
/// Borrows the input unchanged when it contains no `&`.
pub(crate) fn decode_entities(input: &str) -> Cow<'_, str> {
    let Some(first) = input.find('&') else {
        return Cow::Borrowed(input);
    };
    let mut out = String::with_capacity(input.len());
    out.push_str(&input[..first]);
    let mut rest = &input[first..];
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        if let Some(end) = rest.find(';')
            && let Some(ch) = decode_entity(&rest[1..end])
        {
            out.push(ch);
            rest = &rest[end + 1..];
            continue;
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    Cow::Owned(out)
}

fn decode_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ if entity.starts_with('#') => decode_numeric_entity(entity),
        _ => None,
    }
}

fn decode_numeric_entity(entity: &str) -> Option<char> {
    let code = if let Some(hex) = entity
        .strip_prefix("#x")
        .or_else(|| entity.strip_prefix("#X"))
    {
        u32::from_str_radix(hex, 16).ok()?
    } else {
        entity[1..].parse().ok()?
    };
    char::from_u32(code)
}

pub(crate) fn collapse_ws(input: &str) -> String {
    normalize_display(input)
}

/// Collapse Unicode spaces, including NBSP, into a single ASCII space.
///
/// Apple puts U+00A0 in names (`Wolfgang Amadeus\u{a0}Mozart`). `str::trim` does not
/// treat that as whitespace, so equality and display both break.
pub(crate) fn normalize_display(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut pending_space = false;
    for ch in input.chars() {
        if ch.is_whitespace() || is_extra_space(ch) {
            if !out.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        out.push(ch);
    }
    out
}

fn is_extra_space(ch: char) -> bool {
    matches!(
        ch,
        '\u{00A0}' | '\u{1680}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}'
    ) || ('\u{2000}'..='\u{200A}').contains(&ch)
}

/// Drop tags, decode entities, and collapse whitespace. Used for editorial notes.
pub(crate) fn strip_html(input: &str) -> String {
    let raw: Cow<'_, str> = if input.contains('<') {
        let mut buf = String::with_capacity(input.len());
        let mut in_tag = false;
        for ch in input.chars() {
            if ch == '<' {
                in_tag = true;
                if !buf.is_empty() && !buf.ends_with(' ') {
                    buf.push(' ');
                }
                continue;
            }
            if in_tag {
                if ch == '>' {
                    in_tag = false;
                }
                continue;
            }
            buf.push(ch);
        }
        Cow::Owned(buf)
    } else {
        Cow::Borrowed(input)
    };
    let decoded = decode_entities(&raw);
    tidy_punctuation(&collapse_ws(&decoded))
}

fn tidy_punctuation(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == ' '
            && chars
                .peek()
                .is_some_and(|next| matches!(next, ',' | '.' | ';' | ':' | '!' | '?'))
        {
            continue;
        }
        out.push(ch);
    }
    out
}

pub(crate) fn strip_comments(input: &str) -> Cow<'_, str> {
    let Some(first) = input.find("<!--") else {
        return Cow::Borrowed(input);
    };
    let mut out = String::with_capacity(input.len());
    out.push_str(&input[..first]);
    let mut rest = &input[first..];
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        if let Some(end) = rest[start + 4..].find("-->") {
            rest = &rest[start + 4 + end + 3..];
        } else {
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nbsp_in_names_becomes_a_normal_space() {
        assert_eq!(
            normalize_display("Wolfgang Amadeus\u{a0}Mozart"),
            "Wolfgang Amadeus Mozart"
        );
        assert_eq!(normalize_display("  daft\u{2003}punk  "), "daft punk");
        assert_eq!(normalize_display("\u{a0}"), "");
    }
}
