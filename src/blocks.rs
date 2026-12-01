//! Cutting a note into its top-level blocks (headings, paragraphs, lists, tables, code, quotes),
//! so the reader can draw, virtualise and edit each one on its own.
//!
//! A cut only ever falls on a blank line before a line that starts a new top-level block
//! (a heading, or a paragraph at column 0), never inside a code fence, list, table or quote, so
//! each block is valid markdown by itself.

use std::ops::Range;

#[cfg(test)]
#[path = "blocks_tests.rs"]
mod tests;

/// Byte ranges of `src` that together cover it, in order.
#[allow(clippy::single_range_in_vec_init)] // one block, the whole note
pub fn blocks(src: &str) -> Vec<Range<usize>> {
    // Reference links and footnotes resolve across the whole note, so such notes stay whole.
    if has_definitions(src) {
        return vec![0..src.len()];
    }
    let mut out = Vec::new();
    let mut start = 0;
    let mut fence: Option<(u8, usize)> = None; // (fence char, length)
    let mut prev_blank = false;
    // What the last non-blank line was, to tell a list's next item from a new block.
    let mut last = Line::Other;
    let mut offset = 0;
    for line in src.split_inclusive('\n') {
        let here = offset;
        offset += line.len();
        let body = line.trim_end_matches(['\n', '\r']);
        let trimmed = body.trim_start();
        let indent = body.len() - trimmed.len();

        if let Some((ch, len)) = fence {
            if indent < 4 && is_fence(trimmed).is_some_and(|(c, l)| c == ch && l >= len) && trimmed.trim_matches(ch as char).trim().is_empty() {
                fence = None;
            }
            prev_blank = false;
            last = Line::Other;
            continue;
        }

        let kind = Line::of(trimmed, indent);
        let starts_block = indent == 0 && !trimmed.is_empty() && !kind.continues(last);
        if here > start && prev_blank && starts_block {
            out.push(start..here);
            start = here;
        }
        if !trimmed.is_empty() {
            last = kind;
        }

        if indent < 4
            && let Some(f) = is_fence(trimmed)
        {
            fence = Some(f);
        }
        prev_blank = trimmed.is_empty();
    }
    out.push(start..src.len());
    out
}

/// `[label]: url` or `[^note]: text` at the start of a line.
fn has_definitions(src: &str) -> bool {
    src.lines().any(|l| {
        let l = l.trim_start();
        l.starts_with('[') && l.find("]:").is_some_and(|i| i > 1)
    })
}

/// "```" or "~~~" (3 or more) opening a fence: its char and length.
fn is_fence(t: &str) -> Option<(u8, usize)> {
    let b = t.as_bytes();
    let ch = *b.first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let len = b.iter().take_while(|&&c| c == ch).count();
    (len >= 3).then_some((ch, len))
}

/// The kind of a non-blank line, as far as cutting blocks goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    /// Indented: part of whatever came before (a list item's body, indented code).
    Indented,
    List,
    Quote,
    Table,
    Html,
    Other,
}

impl Line {
    fn of(t: &str, indent: usize) -> Line {
        if indent > 0 {
            return Line::Indented;
        }
        let b = t.as_bytes();
        match b.first() {
            Some(b'-' | b'*' | b'+') if matches!(b.get(1), Some(b' ' | b'\t') | None) => Line::List,
            Some(b'>') => Line::Quote,
            Some(b'|') => Line::Table,
            Some(b'<') => Line::Html,
            Some(c) if c.is_ascii_digit() => {
                // "12. item" or "3) item"
                let digits = t.bytes().take_while(u8::is_ascii_digit).count();
                if matches!(b.get(digits), Some(b'.' | b')')) { Line::List } else { Line::Other }
            }
            _ => Line::Other,
        }
    }

    /// Whether this line, after a blank line, still belongs to the block `last` ended: the next
    /// item of a loose list (cutting it would renumber the rest), quote or table, or HTML.
    fn continues(self, last: Line) -> bool {
        match self {
            Line::List => matches!(last, Line::List | Line::Indented),
            Line::Quote | Line::Table | Line::Html => last == self,
            Line::Indented => true,
            Line::Other => false,
        }
    }
}

/// Heading level of a block (1–6), or 0 for anything else.
pub fn heading_level(block: &str) -> usize {
    let t = block.trim_start();
    let hashes = t.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && t[hashes..].starts_with([' ', '\t']) { hashes } else { 0 }
}

/// Force a block's reading direction in the rendered page: an invisible directional mark
/// (U+200E left-to-right or U+200F right-to-left, both "strong" in Unicode's bidi rules) at the
/// start of the text of every line, after any heading, quote, list, task or table-cell marker.
/// Code fences are left alone (code reads left to right anyway). Returns the marked text and
/// where each mark went, in the marked text, so offsets can be mapped back.
pub fn direction_marks(src: &str, mark: char) -> (String, Vec<usize>) {
    let mut out = String::with_capacity(src.len() + src.len() / 20);
    let mut at = Vec::new();
    let mut fence: Option<(u8, usize)> = None;
    for line in src.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let trimmed = body.trim_start();
        if let Some((ch, len)) = fence {
            if is_fence(trimmed).is_some_and(|(c, l)| c == ch && l >= len) {
                fence = None;
            }
            out.push_str(line);
            continue;
        }
        if let Some(f) = is_fence(trimmed) {
            fence = Some(f);
            out.push_str(line);
            continue;
        }
        // Blank lines, rules and table separators, standalone pictures, HTML and display math
        // keep their exact form.
        let skip = trimmed.is_empty()
            || trimmed.chars().all(|c| matches!(c, '-' | '|' | ':' | ' ' | '*' | '_' | '=' | '\t'))
            || trimmed.starts_with("![")
            || trimmed.starts_with('<')
            || trimmed.starts_with("$$");
        if skip {
            out.push_str(line);
            continue;
        }
        let lead = text_start(body);
        out.push_str(&body[..lead]);
        at.push(out.len());
        out.push(mark);
        out.push_str(&line[lead..]);
    }
    (out, at)
}

/// Where a line's text starts, after indentation and block markers (`#`, `>`, `-`, `1.`,
/// `[ ]`, a table's leading `|`).
fn text_start(line: &str) -> usize {
    let mut i = line.len() - line.trim_start().len();
    loop {
        let rest = &line[i..];
        let step = if rest.starts_with('#') {
            let n = rest.bytes().take_while(|&b| b == b'#').count();
            if rest[n..].starts_with(' ') { n + 1 } else { 0 }
        } else if rest.starts_with("> ") || rest.starts_with("- ") || rest.starts_with("* ") || rest.starts_with("+ ") || rest.starts_with("| ") {
            2
        } else if rest.starts_with('>') || rest.starts_with('|') {
            1
        } else if rest.starts_with("[ ] ") || rest.starts_with("[x] ") || rest.starts_with("[X] ") || rest.starts_with("[~] ") {
            4
        } else {
            let d = rest.bytes().take_while(u8::is_ascii_digit).count();
            if d > 0 && (rest[d..].starts_with(". ") || rest[d..].starts_with(") ")) { d + 2 } else { 0 }
        };
        if step == 0 {
            return i;
        }
        i += step;
        i += line[i..].len() - line[i..].trim_start().len();
    }
}

/// An offset in text marked by [`direction_marks`] back to the original text.
pub fn unmark_offset(off: usize, marks: &[usize], mark_len: usize) -> usize {
    off - marks.iter().filter(|&&m| m < off).count() * mark_len
}

/// An offset in the original text to the text marked by [`direction_marks`].
pub fn mark_offset(off: usize, marks: &[usize], mark_len: usize) -> usize {
    let mut shift = 0;
    for (n, &m) in marks.iter().enumerate() {
        // `m` is in marked coordinates; its original position is `m - n * mark_len`.
        if m - n * mark_len <= off { shift += mark_len } else { break }
    }
    off + shift
}
