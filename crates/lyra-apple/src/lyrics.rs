//! Hand-rolled Apple Music TTML reader.
//!
//! Line timings come from `<p begin end>`. Word and syllable timings come from
//! `<span begin end>` leaves: a timed parent with timed children is a word split
//! into syllables, and the parent itself is not emitted. Background-vocal spans
//! (`ttm:role="x-bg"`, `itunes:vocal="background"`) stay inline in document order
//! and set [`LyricWord::background`]. A `ttm:agent` on the line, or on a `<div>`
//! that wraps it, is [`LyricLine::agent`]. Concatenating [`LyricWord::text`]
//! rebuilds the displayed line, including the spaces between words. Lines with
//! no word-level timing get an empty `words` vec.

use lyra_core::{LyricLine, LyricWord, Lyrics};

use crate::text::{collapse_ws, decode_entities, strip_comments};

struct RawLine {
    start: Option<u64>,
    end: Option<u64>,
    text: String,
    words: Vec<LyricWord>,
    agent: Option<String>,
}

struct Chunk {
    raw: String,
    start: Option<u64>,
    end: Option<u64>,
    timed: bool,
    background: bool,
}

struct DecodedChunk {
    text: String,
    start: Option<u64>,
    end: Option<u64>,
    timed: bool,
    background: bool,
}

struct Run {
    text: String,
    start: Option<u64>,
    end: Option<u64>,
    timed: bool,
    background: bool,
}

/// Flatten `<p begin="…" end="…">` lines. `synced` is true when any line has a begin time.
/// A missing `end` is filled from the next line's begin so a line is not treated as already over.
pub(crate) fn parse_ttml(ttml: &str) -> Lyrics {
    let cleaned = strip_comments(ttml);
    let doc_preserve = document_preserves_space(&cleaned);
    let mut raw = Vec::new();
    let mut synced = false;
    let mut index = 0;
    let mut div_agents: Vec<Option<String>> = Vec::new();
    while index < cleaned.len() {
        let Some(open_at) = find_p_tag(&cleaned, index) else {
            break;
        };
        let Some(tag_end) = find_tag_end(&cleaned, open_at) else {
            break;
        };
        let open = &cleaned[open_at..=tag_end];
        scan_div_agents(&cleaned[index..open_at], &mut div_agents);
        let (inner, next) = if open.ends_with("/>") {
            ("", tag_end.saturating_add(1))
        } else {
            match find_close_p(&cleaned, tag_end.saturating_add(1)) {
                Some(close_at) => (&cleaned[tag_end + 1..close_at], close_at.saturating_add(4)),
                None => (&cleaned[tag_end + 1..], cleaned.len()),
            }
        };
        let start = attr(open, "begin").and_then(parse_time);
        let end = attr(open, "end").and_then(parse_time);
        if start.is_some() {
            synced = true;
        }
        let preserve = match attr(open, "xml:space") {
            Some(value) => value.eq_ignore_ascii_case("preserve"),
            None => doc_preserve,
        };
        let text = line_text(open, inner, preserve);
        if !text.is_empty() {
            let mut words = line_words(inner, preserve, start, end);
            if !words.is_empty() && !words_match_text(&words, &text) {
                words.clear();
            }
            let agent = attr(open, "ttm:agent")
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_string)
                .or_else(|| div_agents.iter().rev().find_map(|id| id.clone()));
            raw.push(RawLine {
                start,
                end,
                text,
                words,
                agent,
            });
        }
        if next <= index {
            break;
        }
        index = next;
    }
    fill_missing_ends(&mut raw);
    Lyrics {
        lines: raw
            .into_iter()
            .map(|line| LyricLine {
                start_ms: line.start.unwrap_or(0),
                end_ms: line.end.unwrap_or(0),
                text: line.text,
                words: line.words,
                agent: line.agent,
            })
            .collect(),
        synced,
    }
}

fn words_match_text(words: &[LyricWord], text: &str) -> bool {
    let mut rest = text;
    for word in words {
        let Some(after) = rest.strip_prefix(word.text.as_str()) else {
            return false;
        };
        rest = after;
    }
    rest.is_empty()
}

/// A line with a begin and no end lasts until the next timed line.
fn fill_missing_ends(lines: &mut [RawLine]) {
    for index in 0..lines.len() {
        if lines[index].end.is_some() {
            continue;
        }
        let Some(start) = lines[index].start else {
            continue;
        };
        let inferred = lines[index + 1..]
            .iter()
            .find_map(|line| line.start.filter(|next| *next > start));
        if let Some(end) = inferred {
            lines[index].end = Some(end);
        }
    }
}

/// Apple times: `1:02.345`, `12.3s`, `00:01:02.345`, `1.5h`, `90m`, `100ms`, `1h2m3.5s`.
pub(crate) fn parse_time(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    if is_metric_time(trimmed) {
        return parse_metric_time(trimmed);
    }
    let trimmed = trimmed
        .strip_suffix('s')
        .or_else(|| trimmed.strip_suffix('S'))
        .unwrap_or(trimmed)
        .trim();
    parse_clock(trimmed)
}

fn is_metric_time(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.windows(2).any(|w| w.eq_ignore_ascii_case(b"ms"))
        || bytes
            .iter()
            .any(|b| b.eq_ignore_ascii_case(&b'h') || b.eq_ignore_ascii_case(&b'm'))
}

/// `h` / `m` / `s` / `ms` offsets. `1.5h` is an hour and a half, not 1.5 seconds.
fn parse_metric_time(raw: &str) -> Option<u64> {
    let bytes = raw.as_bytes();
    let mut index = 0;
    let mut total: u64 = 0;
    let mut saw = false;
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let start = index;
        if bytes[index] != b'.' && !bytes[index].is_ascii_digit() {
            return None;
        }
        index += 1;
        while index < bytes.len() && (bytes[index].is_ascii_digit() || bytes[index] == b'.') {
            index += 1;
        }
        let number: f64 = std::str::from_utf8(&bytes[start..index])
            .ok()?
            .parse()
            .ok()?;
        if !number.is_finite() || number < 0.0 {
            return None;
        }
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            return None;
        }
        let (mult, width) = if bytes[index].eq_ignore_ascii_case(&b'm')
            && index + 1 < bytes.len()
            && bytes[index + 1].eq_ignore_ascii_case(&b's')
        {
            (1.0, 2)
        } else if bytes[index].eq_ignore_ascii_case(&b'h') {
            (3_600_000.0, 1)
        } else if bytes[index].eq_ignore_ascii_case(&b'm') {
            (60_000.0, 1)
        } else if bytes[index].eq_ignore_ascii_case(&b's') {
            (1_000.0, 1)
        } else {
            return None;
        };
        index += width;
        let millis = number * mult;
        if !millis.is_finite() {
            return None;
        }
        total = total.checked_add(millis.round() as u64)?;
        saw = true;
    }
    saw.then_some(total)
}

/// Clock time `h:m:s.fraction` (at most three fields) or a bare number of seconds.
fn parse_clock(trimmed: &str) -> Option<u64> {
    if trimmed.is_empty() {
        return None;
    }
    let (int_part, frac) = trimmed.split_once('.').unwrap_or((trimmed, ""));
    if int_part.is_empty() {
        return None;
    }
    let mut seconds: u64 = 0;
    let mut count = 0usize;
    for part in int_part.split(':') {
        count += 1;
        // `hh:mm:ss:ff` is frames, not another hour field. Don't treat it as sexagesimal.
        if part.is_empty() || count > 3 {
            return None;
        }
        let n: u64 = part.parse().ok()?;
        seconds = seconds.checked_mul(60)?.checked_add(n)?;
    }
    let mut millis = seconds.checked_mul(1000)?;
    if !frac.is_empty() {
        let mut frac_ms: u64 = 0;
        let mut scale: u64 = 100;
        let mut saw_digit = false;
        for byte in frac.bytes() {
            if byte.is_ascii_digit() {
                saw_digit = true;
                if scale > 0 {
                    frac_ms += u64::from(byte - b'0') * scale;
                    scale /= 10;
                }
            }
        }
        if !saw_digit {
            return None;
        }
        millis = millis.checked_add(frac_ms)?;
    }
    Some(millis)
}

fn line_text(open_tag: &str, inner: &str, preserve: bool) -> String {
    let mut text = text_nodes(inner);
    if text.trim().is_empty()
        && let Some(value) = attr(open_tag, "text")
    {
        text = value.to_string();
    }
    let decoded = decode_entities(&text);
    if preserve {
        // `xml:space="preserve"` keeps internal runs of spaces. Trim only the
        // indentation a pretty-printer put around the element.
        let flat: String = decoded
            .chars()
            .map(|ch| match ch {
                '\n' | '\r' | '\t' => ' ',
                other => other,
            })
            .collect();
        flat.trim().to_string()
    } else {
        collapse_ws(&decoded)
    }
}

fn document_preserves_space(source: &str) -> bool {
    let Some(open_at) = source.find("<tt") else {
        return false;
    };
    let Some(tag_end) = find_tag_end(source, open_at) else {
        return false;
    };
    attr(&source[open_at..=tag_end], "xml:space")
        .is_some_and(|value| value.eq_ignore_ascii_case("preserve"))
}

/// Character data, plus `text="…"` on empty child elements (Apple sometimes uses that).
fn text_nodes(inner: &str) -> String {
    let mut out = String::new();
    let mut rest = inner;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        let tag = &rest[start..=start + end];
        if tag_is_empty(tag)
            && let Some(value) = attr(tag, "text")
        {
            out.push_str(value);
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

fn tag_is_empty(tag: &str) -> bool {
    tag.ends_with("/>")
}

fn find_p_tag(source: &str, from: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut index = from;
    while index + 2 < bytes.len() {
        if bytes[index] == b'<'
            && bytes[index + 1].eq_ignore_ascii_case(&b'p')
            && is_tag_boundary(bytes.get(index + 2).copied())
        {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn is_tag_boundary(next: Option<u8>) -> bool {
    matches!(next, Some(b) if b.is_ascii_whitespace() || b == b'>' || b == b'/')
}

fn find_tag_end(source: &str, open_at: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut index = open_at + 1;
    let mut quote = 0u8;
    while index < bytes.len() {
        let byte = bytes[index];
        if quote == 0 && (byte == b'"' || byte == b'\'') {
            quote = byte;
        } else if quote != 0 && byte == quote {
            quote = 0;
        } else if quote == 0 && byte == b'>' {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn find_close_p(source: &str, from: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    if from + 4 > bytes.len() {
        return None;
    }
    bytes[from..]
        .windows(4)
        .position(|w| w.eq_ignore_ascii_case(b"</p>"))
        .map(|offset| from + offset)
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let bytes = tag.as_bytes();
    let name_bytes = name.as_bytes();
    let mut index = 0;
    while index + name_bytes.len() < bytes.len() {
        let end = index + name_bytes.len();
        let boundary = index == 0 || is_name_boundary(bytes[index - 1]);
        if boundary && bytes[index..end].eq_ignore_ascii_case(name_bytes) {
            let mut cursor = end;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if cursor < bytes.len() && bytes[cursor] == b'=' {
                cursor += 1;
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                if cursor < bytes.len() && (bytes[cursor] == b'"' || bytes[cursor] == b'\'') {
                    let quote = bytes[cursor];
                    let start = cursor + 1;
                    let mut stop = start;
                    while stop < bytes.len() && bytes[stop] != quote {
                        stop += 1;
                    }
                    return Some(&tag[start..stop]);
                }
            }
        }
        index += 1;
    }
    None
}

fn is_name_boundary(byte: u8) -> bool {
    byte.is_ascii_whitespace() || byte == b'<' || byte == b'/'
}

/// Timed `<span>` leaves in document order. Untimed lines return an empty vec.
/// Spacing is normalized the same way as [`line_text`], then loose spaces and
/// punctuation are attached so concatenation equals the displayed line.
fn line_words(
    inner: &str,
    preserve: bool,
    line_start: Option<u64>,
    line_end: Option<u64>,
) -> Vec<LyricWord> {
    let chunks = collect_chunks(inner);
    if !chunks.iter().any(|chunk| chunk.timed) {
        return Vec::new();
    }
    let decoded: Vec<DecodedChunk> = chunks
        .into_iter()
        .map(|chunk| DecodedChunk {
            text: decode_entities(&chunk.raw).into_owned(),
            start: chunk.start,
            end: chunk.end,
            timed: chunk.timed,
            background: chunk.background,
        })
        .collect();
    let mut runs = if preserve {
        preserve_runs(&decoded)
    } else {
        collapse_runs(&decoded)
    };
    attach_loose_space(&mut runs);
    absorb_loose_punctuation(&mut runs);
    if !runs.iter().any(|run| run.timed) {
        return Vec::new();
    }
    fill_word_times(&mut runs, line_start, line_end);
    runs.into_iter()
        .filter(|run| !run.text.is_empty())
        .map(|run| LyricWord {
            start_ms: run.start.unwrap_or(0),
            end_ms: run.end.unwrap_or(0),
            text: run.text,
            background: run.background,
        })
        .collect()
}

fn fill_word_times(runs: &mut [Run], line_start: Option<u64>, line_end: Option<u64>) {
    for index in 0..runs.len() {
        if runs[index].end.is_some() {
            continue;
        }
        let start = runs[index].start;
        let inferred = runs[index + 1..]
            .iter()
            .find_map(|run| run.start)
            .filter(|next| start.is_none_or(|begin| *next > begin));
        let from_line = line_end.filter(|end| start.is_none_or(|begin| *end > begin));
        runs[index].end = inferred.or(from_line);
    }
    for index in 0..runs.len() {
        if runs[index].start.is_some() {
            continue;
        }
        let prev = if index > 0 {
            runs[index - 1].end.or(runs[index - 1].start)
        } else {
            None
        };
        runs[index].start = prev.or(line_start);
    }
    for run in runs.iter_mut() {
        if run.start.is_none() {
            run.start = Some(0);
        }
        if run.end.is_none() {
            run.end = run.start;
        }
    }
}

/// Whitespace that is not its own word is glued onto the following word (or the previous).
fn attach_loose_space(runs: &mut Vec<Run>) {
    let mut index = 0;
    while index < runs.len() {
        if is_space_only(&runs[index].text) {
            if index + 1 < runs.len() {
                let space = runs.remove(index);
                runs[index].text.insert_str(0, &space.text);
                continue;
            }
            if index > 0 {
                let space = runs.remove(index);
                runs[index - 1].text.push_str(&space.text);
                continue;
            }
        }
        index += 1;
    }
}

/// A comma sitting between spans belongs to the word it follows, not its own highlight.
fn absorb_loose_punctuation(runs: &mut Vec<Run>) {
    let mut index = 0;
    while index < runs.len() {
        if !runs[index].timed && is_bare_punctuation(&runs[index].text) {
            if index > 0 {
                let punct = runs.remove(index);
                runs[index - 1].text.push_str(&punct.text);
                continue;
            }
            if runs.len() > 1 {
                let punct = runs.remove(0);
                runs[0].text.insert_str(0, &punct.text);
                continue;
            }
        }
        index += 1;
    }
}

fn is_space_only(text: &str) -> bool {
    !text.is_empty() && text.chars().all(char::is_whitespace)
}

fn is_bare_punctuation(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|ch| !ch.is_alphanumeric())
}

fn preserve_runs(chunks: &[DecodedChunk]) -> Vec<Run> {
    let mut flat = String::new();
    let mut ranges = Vec::new();
    for (idx, chunk) in chunks.iter().enumerate() {
        let start = flat.len();
        for ch in chunk.text.chars() {
            flat.push(match ch {
                '\n' | '\r' | '\t' => ' ',
                other => other,
            });
        }
        let end = flat.len();
        if start != end {
            ranges.push((start, end, idx));
        }
    }
    let trim_start = flat.len() - flat.trim_start().len();
    let trim_end = flat.trim_end().len();
    if trim_start >= trim_end {
        return Vec::new();
    }
    let mut runs = Vec::new();
    for (start, end, idx) in ranges {
        let start = start.max(trim_start);
        let end = end.min(trim_end);
        if start >= end {
            continue;
        }
        push_run(&mut runs, &flat[start..end], &chunks[idx]);
    }
    runs
}

fn collapse_runs(chunks: &[DecodedChunk]) -> Vec<Run> {
    let mut chars = Vec::new();
    for (idx, chunk) in chunks.iter().enumerate() {
        for ch in chunk.text.chars() {
            chars.push((ch, idx));
        }
    }
    let Some(first) = chars.iter().position(|(ch, _)| !ch.is_whitespace()) else {
        return Vec::new();
    };
    let last = chars
        .iter()
        .rposition(|(ch, _)| !ch.is_whitespace())
        .unwrap_or(first);
    let mut emitted: Vec<(char, usize)> = Vec::new();
    let mut index = first;
    while index <= last {
        if chars[index].0.is_whitespace() {
            let owner = chars[index].1;
            while index <= last && chars[index].0.is_whitespace() {
                index += 1;
            }
            emitted.push((' ', owner));
        } else {
            emitted.push(chars[index]);
            index += 1;
        }
    }
    let mut runs = Vec::new();
    let mut buf = String::new();
    let mut owner: Option<usize> = None;
    for (ch, idx) in emitted {
        if owner.is_some_and(|current| current != idx) {
            push_run(&mut runs, &buf, &chunks[owner.unwrap()]);
            buf.clear();
        }
        owner = Some(idx);
        buf.push(ch);
    }
    if let Some(idx) = owner
        && !buf.is_empty()
    {
        push_run(&mut runs, &buf, &chunks[idx]);
    }
    runs
}

fn push_run(runs: &mut Vec<Run>, text: &str, chunk: &DecodedChunk) {
    if text.is_empty() {
        return;
    }
    // Adjacent untimed scraps (a tag split them) are one fragment. Timed leaves stay separate
    // even when two syllables share a timestamp.
    if let Some(prev) = runs.last_mut()
        && !prev.timed
        && !chunk.timed
        && prev.background == chunk.background
    {
        prev.text.push_str(text);
        return;
    }
    runs.push(Run {
        text: text.to_string(),
        start: chunk.start,
        end: chunk.end,
        timed: chunk.timed,
        background: chunk.background,
    });
}

fn collect_chunks(source: &str) -> Vec<Chunk> {
    collect_chunks_in(source, false)
}

fn collect_chunks_in(source: &str, inherited: bool) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    let mut rest = source;
    let mut plain = String::new();
    let mut bg_stack = vec![inherited];
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            plain.push_str(rest);
            break;
        };
        plain.push_str(&rest[..lt]);
        let Some(tag_end) = find_tag_end(rest, lt) else {
            plain.push_str(&rest[lt..]);
            break;
        };
        let tag = &rest[lt..=tag_end];
        let after = &rest[tag_end + 1..];
        let bg = bg_stack.last().copied().unwrap_or(false);
        if is_span_open(tag) && !tag_is_empty(tag) {
            flush_plain(&mut plain, &mut chunks, bg);
            let (inner, next) = match find_close_span(after) {
                Some(close_at) => {
                    let consumed = find_tag_end(after, close_at)
                        .map(|end| end + 1)
                        .unwrap_or(after.len());
                    (&after[..close_at], &after[consumed..])
                }
                None => (after, ""),
            };
            push_span(tag, inner, &mut chunks, bg);
            rest = next;
            continue;
        }
        if tag_is_empty(tag)
            && is_span_open(tag)
            && let Some((start, end)) = span_timing(tag)
        {
            flush_plain(&mut plain, &mut chunks, bg);
            if let Some(value) = attr(tag, "text") {
                chunks.push(Chunk {
                    raw: value.to_string(),
                    start,
                    end,
                    timed: true,
                    background: bg || is_background(tag),
                });
            }
            rest = after;
            continue;
        }
        if is_container_close(tag) {
            flush_plain(&mut plain, &mut chunks, bg);
            if bg_stack.len() > 1 {
                bg_stack.pop();
            }
        } else if is_container_open(tag) {
            flush_plain(&mut plain, &mut chunks, bg);
            bg_stack.push(bg || is_background(tag));
        }
        if tag_is_empty(tag)
            && let Some(value) = attr(tag, "text")
        {
            plain.push_str(value);
        }
        rest = after;
    }
    flush_plain(
        &mut plain,
        &mut chunks,
        bg_stack.last().copied().unwrap_or(false),
    );
    chunks
}

fn flush_plain(plain: &mut String, chunks: &mut Vec<Chunk>, background: bool) {
    if plain.is_empty() {
        return;
    }
    chunks.push(Chunk {
        raw: std::mem::take(plain),
        start: None,
        end: None,
        timed: false,
        background,
    });
}

fn push_span(open_tag: &str, inner: &str, chunks: &mut Vec<Chunk>, inherited: bool) {
    let background = inherited || is_background(open_tag);
    if let Some((start, end)) = span_timing(open_tag)
        && !contains_timed_span(inner)
    {
        let raw = text_nodes(inner);
        if raw.is_empty() {
            return;
        }
        chunks.push(Chunk {
            raw,
            start,
            end,
            timed: true,
            background,
        });
        return;
    }
    chunks.extend(collect_chunks_in(inner, background));
}

/// `ttm:role="x-bg"` or `itunes:vocal="background"`.
fn is_background(tag: &str) -> bool {
    attr(tag, "ttm:role").is_some_and(|role| {
        role.split(|c: char| c.is_ascii_whitespace() || c == ',')
            .any(|part| part.eq_ignore_ascii_case("x-bg"))
    }) || attr(tag, "itunes:vocal").is_some_and(|vocal| vocal.eq_ignore_ascii_case("background"))
}

fn is_container_open(tag: &str) -> bool {
    !tag_is_empty(tag) && tag.as_bytes().get(1) != Some(&b'/')
}

fn is_container_close(tag: &str) -> bool {
    tag.as_bytes().get(1) == Some(&b'/')
}

/// Tracks `ttm:agent` on `<div>` elements that wrap the lines about to be read.
fn scan_div_agents(slice: &str, stack: &mut Vec<Option<String>>) {
    let mut index = 0;
    while index < slice.len() {
        let Some(rel) = slice[index..].find('<') else {
            break;
        };
        index += rel;
        let Some(tag_end) = find_tag_end(slice, index) else {
            break;
        };
        let tag = &slice[index..=tag_end];
        if is_div_tag(tag, false) && !tag_is_empty(tag) {
            let own = attr(tag, "ttm:agent")
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_string);
            let inherited = stack.last().and_then(|id| id.clone());
            stack.push(own.or(inherited));
        } else if is_div_tag(tag, true) && !stack.is_empty() {
            stack.pop();
        }
        index = tag_end + 1;
    }
}

fn is_div_tag(tag: &str, close: bool) -> bool {
    let bytes = tag.as_bytes();
    let start = if close { 2 } else { 1 };
    if close && bytes.get(1) != Some(&b'/') {
        return false;
    }
    if !close && bytes.get(1) == Some(&b'/') {
        return false;
    }
    bytes
        .get(start..start + 3)
        .is_some_and(|name| name.eq_ignore_ascii_case(b"div"))
        && is_tag_boundary(bytes.get(start + 3).copied())
}

fn span_timing(tag: &str) -> Option<(Option<u64>, Option<u64>)> {
    let start = attr(tag, "begin").and_then(parse_time);
    let end = attr(tag, "end").and_then(parse_time);
    (start.is_some() || end.is_some()).then_some((start, end))
}

fn contains_timed_span(source: &str) -> bool {
    let bytes = source.as_bytes();
    let mut index = 0;
    while index + 5 < bytes.len() {
        if is_span_open_at(source, index)
            && let Some(tag_end) = find_tag_end(source, index)
        {
            if span_timing(&source[index..=tag_end]).is_some() {
                return true;
            }
            index = tag_end + 1;
            continue;
        }
        index += 1;
    }
    false
}

fn is_span_open(tag: &str) -> bool {
    is_span_open_at(tag, 0)
}

fn is_span_open_at(source: &str, index: usize) -> bool {
    let bytes = source.as_bytes();
    if index + 5 > bytes.len() || bytes[index] != b'<' || bytes.get(index + 1) == Some(&b'/') {
        return false;
    }
    bytes[index + 1..index + 5].eq_ignore_ascii_case(b"span")
        && is_tag_boundary(bytes.get(index + 5).copied())
}

fn is_span_close_at(source: &str, index: usize) -> bool {
    let bytes = source.as_bytes();
    if index + 6 > bytes.len() || bytes[index] != b'<' || bytes.get(index + 1) != Some(&b'/') {
        return false;
    }
    bytes[index + 2..index + 6].eq_ignore_ascii_case(b"span")
        && is_tag_boundary(bytes.get(index + 6).copied())
}

fn find_close_span(source: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut index = 0;
    let mut depth = 0i32;
    while index < bytes.len() {
        if is_span_open_at(source, index)
            && let Some(tag_end) = find_tag_end(source, index)
        {
            if !tag_is_empty(&source[index..=tag_end]) {
                depth += 1;
            }
            index = tag_end + 1;
            continue;
        }
        if is_span_close_at(source, index) {
            if depth == 0 {
                return Some(index);
            }
            depth -= 1;
            if let Some(tag_end) = find_tag_end(source, index) {
                index = tag_end + 1;
            } else {
                index += 1;
            }
            continue;
        }
        index += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixture_times_entities_and_spans() {
        let ttml = crate::fixture("lyrics.ttml");
        let lyrics = parse_ttml(&ttml);
        assert!(lyrics.synced);
        assert_eq!(lyrics.lines.len(), 4);
        assert_eq!(lyrics.lines[0].start_ms, 62_345);
        assert_eq!(lyrics.lines[0].end_ms, 66_100);
        assert_eq!(lyrics.lines[0].text, "We're up all night & get lucky");
        assert!(!lyrics.lines[0].text.contains("secret"));
        assert_eq!(lyrics.lines[1].start_ms, 12_300);
        assert_eq!(lyrics.lines[1].end_ms, 15_000);
        assert_eq!(lyrics.lines[1].text, "Line two");
        assert_eq!(lyrics.lines[2].start_ms, 62_345);
        assert_eq!(lyrics.lines[2].end_ms, 68_000);
        assert_eq!(lyrics.lines[2].text, "Around the world");
        assert_eq!(lyrics.lines[3].start_ms, 0);
        assert_eq!(lyrics.lines[3].text, "Untimed leftover");
        assert!(
            lyrics.lines[0].words.is_empty(),
            "styling spans are not words"
        );
        assert!(lyrics.lines[1].words.is_empty());
        assert!(lyrics.lines[3].words.is_empty());
        assert_eq!(lyrics.lines[2].words.len(), 2);
        assert_eq!(lyrics.lines[2].words[0].text, "Around");
        assert_eq!(lyrics.lines[2].words[0].start_ms, 62_345);
        assert_eq!(lyrics.lines[2].words[0].end_ms, 63_000);
        assert_eq!(lyrics.lines[2].words[1].text, " the world");
        assert_eq!(lyrics.lines[2].words[1].start_ms, 63_000);
        assert_eq!(lyrics.lines[2].words[1].end_ms, 68_000);
        assert_words_rebuild(&lyrics);
    }

    #[test]
    fn untimed_lyrics_are_not_synced() {
        let ttml = "<tt><body><div><p>Hello &amp; goodbye</p><p>Second</p></div></body></tt>";
        let lyrics = parse_ttml(ttml);
        assert!(!lyrics.synced);
        assert_eq!(lyrics.lines.len(), 2);
        assert_eq!(lyrics.lines[0].text, "Hello & goodbye");
        assert_eq!(lyrics.lines[0].start_ms, 0);
        assert!(lyrics.lines.iter().all(|line| line.words.is_empty()));
    }

    #[test]
    fn time_formats() {
        assert_eq!(parse_time("1:02.345"), Some(62_345));
        assert_eq!(parse_time("12.3s"), Some(12_300));
        assert_eq!(parse_time("00:01:02.345"), Some(62_345));
        assert_eq!(parse_time("15.0s"), Some(15_000));
        assert_eq!(parse_time("1:06.100"), Some(66_100));
        assert_eq!(parse_time(""), None);
        assert_eq!(parse_time("nope"), None);
        // Hours are a real field, not another minute, and metric hours are not seconds.
        assert_eq!(parse_time("01:02:03.456"), Some(3_723_456));
        assert_eq!(parse_time("1:00:00"), Some(3_600_000));
        assert_eq!(parse_time("1.5h"), Some(5_400_000));
        assert_eq!(parse_time("2h"), Some(7_200_000));
        assert_eq!(parse_time("90m"), Some(5_400_000));
        assert_eq!(parse_time("100ms"), Some(100));
        assert_eq!(parse_time("1h2m3.5s"), Some(3_723_500));
        assert_eq!(parse_time("01:02:03:15"), None);
    }

    #[test]
    fn missing_end_is_the_next_begin() {
        let ttml = r#"<tt><body><div>
            <p begin="1.0s">One</p>
            <p begin="4.5s" end="6s">Two</p>
            <p begin="8s">Last</p>
        </div></body></tt>"#;
        let lyrics = parse_ttml(ttml);
        assert!(lyrics.synced);
        assert_eq!(lyrics.lines[0].start_ms, 1_000);
        assert_eq!(lyrics.lines[0].end_ms, 4_500);
        assert_eq!(lyrics.lines[1].end_ms, 6_000);
        assert_eq!(lyrics.lines[2].end_ms, 0);
    }

    #[test]
    fn xml_space_preserve_keeps_internal_spaces() {
        let preserved = r#"<tt xml:space="preserve"><body><div><p begin="1s" end="2s">hello  world</p></div></body></tt>"#;
        assert_eq!(parse_ttml(preserved).lines[0].text, "hello  world");
        let collapsed =
            r#"<tt><body><div><p begin="1s" end="2s">hello  world</p></div></body></tt>"#;
        assert_eq!(parse_ttml(collapsed).lines[0].text, "hello world");
        let override_default = r#"<tt xml:space="preserve"><body><div><p begin="1s" end="2s" xml:space="default">hello  world</p></div></body></tt>"#;
        assert_eq!(parse_ttml(override_default).lines[0].text, "hello world");
    }

    #[test]
    fn malformed_ttml_does_not_panic() {
        let lyrics = parse_ttml("<p begin=\"1:00");
        assert!(lyrics.lines.is_empty());
        let lyrics = parse_ttml("<p begin=\"1s\">no close");
        assert_eq!(lyrics.lines.len(), 1);
        assert_eq!(lyrics.lines[0].text, "no close");
        assert_eq!(lyrics.lines[0].end_ms, 0);
        assert!(lyrics.lines[0].words.is_empty());
    }

    #[test]
    fn word_spans_keep_spacing_times_and_entities() {
        let ttml = r#"<tt><body><div>
            <p begin="1.0s" end="4.0s"><span begin="1.0s" end="1.4s">We're</span> <span begin="1.4s" end="1.8s">up</span> <span begin="1.8s" end="2.4s">all</span> <span begin="2.4s" end="3.1s">night</span></p>
            <p begin="5s" end="7s"><span begin="5s" end="6s">Rock</span> <span begin="6s" end="7s">&amp; roll</span></p>
        </div></body></tt>"#;
        let lyrics = parse_ttml(ttml);
        assert_eq!(lyrics.lines[0].text, "We're up all night");
        assert_eq!(
            lyrics.lines[0].words,
            vec![
                word(1_000, 1_400, "We're"),
                word(1_400, 1_800, " up"),
                word(1_800, 2_400, " all"),
                word(2_400, 3_100, " night"),
            ]
        );
        assert_eq!(lyrics.lines[1].text, "Rock & roll");
        assert_eq!(lyrics.lines[1].words[1].text, " & roll");
        assert_words_rebuild(&lyrics);
    }

    #[test]
    fn nested_syllables_are_leaves_not_the_parent() {
        let ttml = r#"<tt><body><div><p begin="10s" end="12s"><span begin="10s" end="11.2s"><span begin="10.0s" end="10.4s">beau</span><span begin="10.4s" end="10.8s">ti</span><span begin="10.8s" end="11.2s">ful</span></span><span begin="11.2s" end="12s"> night</span></p></div></body></tt>"#;
        let lyrics = parse_ttml(ttml);
        assert_eq!(lyrics.lines[0].text, "beautiful night");
        assert_eq!(
            lyrics.lines[0].words,
            vec![
                word(10_000, 10_400, "beau"),
                word(10_400, 10_800, "ti"),
                word(10_800, 11_200, "ful"),
                word(11_200, 12_000, " night"),
            ]
        );
        assert!(
            !lyrics.lines[0]
                .words
                .iter()
                .any(|w| w.text == "beautiful" || w.text == "beautiful night")
        );
    }

    #[test]
    fn pretty_printed_nested_spans_follow_displayed_spacing() {
        let ttml = r#"<tt><body><div>
            <p begin="1s" end="3s">
                <span begin="1s" end="2s">hello</span>
                <span begin="2s" end="3s">world</span>
            </p>
        </div></body></tt>"#;
        let lyrics = parse_ttml(ttml);
        assert_eq!(lyrics.lines[0].text, "hello world");
        assert_eq!(
            lyrics.lines[0].words,
            vec![word(1_000, 2_000, "hello"), word(2_000, 3_000, " world")]
        );
    }

    #[test]
    fn unicode_punctuation_and_preserve_spacing() {
        let ttml = r#"<tt xml:space="preserve"><body><div>
            <p begin="1s" end="4s"><span begin="1s" end="1.6s">café</span>  <span begin="1.6s" end="2.2s">東京</span> <span begin="2.2s" end="2.8s">🎤</span><span begin="2.8s" end="3.4s"> naïve</span></p>
            <p begin="4s" end="6s"><span begin="4s" end="5s">Wait</span>, <span begin="5s" end="6s">what?</span></p>
            <p begin="6s" end="7s"><span begin="6s" end="7s">¿Qué?</span></p>
        </div></body></tt>"#;
        let lyrics = parse_ttml(ttml);
        assert_eq!(lyrics.lines[0].text, "café  東京 🎤 naïve");
        assert_eq!(lyrics.lines[0].words[0].text, "café");
        assert_eq!(lyrics.lines[0].words[1].text, "  東京");
        assert_eq!(lyrics.lines[0].words[2].text, " 🎤");
        assert_eq!(lyrics.lines[0].words[3].text, " naïve");
        assert_eq!(lyrics.lines[1].text, "Wait, what?");
        assert_eq!(lyrics.lines[1].words[0].text, "Wait, ");
        assert_eq!(lyrics.lines[1].words[1].text, "what?");
        assert_eq!(lyrics.lines[2].words[0].text, "¿Qué?");
        assert_words_rebuild(&lyrics);
    }

    #[test]
    fn inline_background_vocals_stay_in_document_order() {
        let ttml = r#"<tt><body><div><p begin="1.0s" end="4.0s"><span begin="1.0s" end="1.4s">Hold</span> <span begin="1.4s" end="1.9s">on</span><span ttm:role="x-bg"><span begin="1.5s" end="2.4s"> (yeah)</span></span> <span begin="2.4s" end="3.2s" itunes:vocal="background">tight</span></p></div></body></tt>"#;
        let lyrics = parse_ttml(ttml);
        assert_eq!(lyrics.lines.len(), 1);
        assert_eq!(lyrics.lines[0].text, "Hold on (yeah) tight");
        assert_eq!(
            lyrics.lines[0].words,
            vec![
                word(1_000, 1_400, "Hold"),
                word(1_400, 1_900, " on"),
                bg_word(1_500, 2_400, " (yeah)"),
                bg_word(2_400, 3_200, " tight"),
            ]
        );
        assert!(lyrics.lines[0].words[2].background);
        assert!(lyrics.lines[0].words[3].background);
        assert!(!lyrics.lines[0].words[0].background);
    }

    #[test]
    fn background_vocal_wrapped_in_a_div_is_still_inline() {
        let ttml = r#"<tt><body><div><p begin="1s" end="3s"><span begin="1s" end="2s">Sing</span><div ttm:role="x-bg"><span begin="1.2s" end="1.8s"> (oh)</span></div></p></div></body></tt>"#;
        let lyrics = parse_ttml(ttml);
        assert_eq!(lyrics.lines[0].text, "Sing (oh)");
        assert_eq!(
            lyrics.lines[0].words,
            vec![word(1_000, 2_000, "Sing"), bg_word(1_200, 1_800, " (oh)")]
        );
    }

    #[test]
    fn agent_on_a_line_or_its_div_is_kept() {
        let ttml = r#"<tt><body>
            <div ttm:agent="v1"><p begin="1s" end="2s" ttm:agent="v1">Left</p></div>
            <div ttm:agent="v2"><p begin="2s" end="3s">Right</p></div>
            <div><p begin="3s" end="4s">Still right? no</p></div>
        </body></tt>"#;
        let lyrics = parse_ttml(ttml);
        assert_eq!(lyrics.lines[0].agent.as_deref(), Some("v1"));
        assert_eq!(lyrics.lines[1].agent.as_deref(), Some("v2"));
        assert_eq!(lyrics.lines[2].agent, None);
    }

    #[test]
    fn missing_word_end_uses_the_next_begin() {
        let ttml = r#"<tt><body><div><p begin="1s" end="5s"><span begin="1s">One</span> <span begin="2.5s" end="3s">two</span> <span begin="4s">three</span></p></div></body></tt>"#;
        let lyrics = parse_ttml(ttml);
        assert_eq!(
            lyrics.lines[0].words,
            vec![
                word(1_000, 2_500, "One"),
                word(2_500, 3_000, " two"),
                word(4_000, 5_000, " three"),
            ]
        );
    }

    #[test]
    fn empty_span_text_attribute_is_a_word() {
        let ttml = r#"<tt><body><div><p begin="1s" end="2s"><span begin="1s" end="1.5s" text="Hel"/><span begin="1.5s" end="2s" text="lo &amp; hi"/></p></div></body></tt>"#;
        let lyrics = parse_ttml(ttml);
        assert_eq!(lyrics.lines[0].text, "Hello & hi");
        assert_eq!(
            lyrics.lines[0].words,
            vec![word(1_000, 1_500, "Hel"), word(1_500, 2_000, "lo & hi")]
        );
    }

    #[test]
    fn collapsed_double_space_still_rebuilds() {
        let ttml = r#"<tt><body><div><p begin="1s" end="2s"><span begin="1s" end="1.5s">hello</span>   <span begin="1.5s" end="2s">world</span></p></div></body></tt>"#;
        let lyrics = parse_ttml(ttml);
        assert_eq!(lyrics.lines[0].text, "hello world");
        assert_eq!(lyrics.lines[0].words[0].text, "hello");
        assert_eq!(lyrics.lines[0].words[1].text, " world");
    }

    #[test]
    fn lyric_line_words_default_when_absent() {
        let line: LyricLine =
            serde_json::from_str(r#"{"start_ms":1,"end_ms":2,"text":"hi"}"#).unwrap();
        assert!(line.words.is_empty());
        assert_eq!(line.text, "hi");
        let word = word(1, 2, "hi");
        let encoded = serde_json::to_string(&word).unwrap();
        let decoded: LyricWord = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, word);
    }

    fn word(start_ms: u64, end_ms: u64, text: &str) -> LyricWord {
        LyricWord {
            start_ms,
            end_ms,
            text: text.to_string(),
            background: false,
        }
    }

    fn bg_word(start_ms: u64, end_ms: u64, text: &str) -> LyricWord {
        LyricWord {
            background: true,
            ..word(start_ms, end_ms, text)
        }
    }

    fn assert_words_rebuild(lyrics: &Lyrics) {
        for line in &lyrics.lines {
            let joined: String = line.words.iter().map(|w| w.text.as_str()).collect();
            if line.words.is_empty() {
                assert!(joined.is_empty());
                continue;
            }
            assert_eq!(joined, line.text);
        }
    }
}
