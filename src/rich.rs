//! Markdown blocks as rich text and back, so a block can be edited the way it looks.
//!
//! A paragraph, heading, quote or (task-free) list opens as a rich `TextEdit`: bold, italic,
//! underline, strikethrough, code, links and highlight are marks; list items and quote lines are
//! paragraph blocks. On the way back it is written as plain markdown, with `<u>…</u>` for
//! underline and `<mark>…</mark>` for highlight (markdown has neither).
//!
//! A block only opens this way when that round trip gives back the same document
//! ([`open`] checks); everything else keeps the markdown source editor.

use std::ops::Range;

use rune::{Block as Line, Mark, MarkRange, TextEdit};
use rune_kit::markdown::{self as md, Block, Inline, Style};

#[cfg(test)]
#[path = "rich_tests.rs"]
mod tests;

/// The one text colour that means "highlighted". Other colours (pasted text) are dropped.
pub const HIGHLIGHT: &str = "#f2d544";

const U_OPEN: char = '\u{E000}';
const U_CLOSE: char = '\u{E001}';
const M_OPEN: char = '\u{E002}';
const M_CLOSE: char = '\u{E003}';

/// A block opened for rich editing.
pub struct Rich {
    pub edit: TextEdit,
    /// `Some(level)` for a heading block.
    pub heading: Option<u8>,
}

/// The marks and paragraph kinds a rich block may hold.
pub fn allowed_marks() -> [Mark; 7] {
    [Mark::Bold, Mark::Italic, Mark::Underline, Mark::Strike, Mark::Code, Mark::Link(String::new()), Mark::Color(String::new())]
}

/// A new, empty paragraph.
pub fn empty() -> TextEdit {
    TextEdit::from_parts("", vec![], vec![Line::Paragraph])
        .allow_marks(allowed_marks())
        .allow_blocks(vec![Line::Bullet(0), Line::Numbered(0), Line::Quote])
}

/// Open `src` (one block's markdown) as rich text, if it survives the round trip unchanged.
pub fn open(src: &str) -> Option<Rich> {
    let rich = to_rich(src)?;
    let back = to_markdown(&rich.edit, rich.heading);
    (normalized(&back)? == normalized(src)?).then_some(rich)
}

/// The block's markdown, parsed, for comparing two spellings of the same content.
fn normalized(src: &str) -> Option<Vec<Block>> {
    Some(md::parse(&with_sentinels(src)?))
}

/// `<u>`, `</u>`, `<mark>`, `</mark>` outside code spans become private-use characters the
/// parser keeps as text. Any other raw HTML tag means "not for rich editing".
fn with_sentinels(src: &str) -> Option<String> {
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let b = src.as_bytes();
    while i < src.len() {
        let rest = &src[i..];
        if b[i] == b'`' {
            // Copy a code span through untouched.
            let ticks = rest.bytes().take_while(|&c| c == b'`').count();
            let fence = &rest[..ticks];
            if let Some(end) = rest[ticks..].find(fence) {
                let span = ticks + end + ticks;
                out.push_str(&rest[..span]);
                i += span;
                continue;
            }
            out.push_str(fence);
            i += ticks;
            continue;
        }
        if b[i] == b'\\' && i + 1 < src.len() {
            let n = rest[1..].chars().next().map_or(1, char::len_utf8) + 1;
            out.push_str(&rest[..n]);
            i += n;
            continue;
        }
        if b[i] == b'<' {
            let tags = [("<u>", U_OPEN), ("</u>", U_CLOSE), ("<mark>", M_OPEN), ("</mark>", M_CLOSE)];
            if let Some((tag, c)) = tags.iter().find(|(t, _)| rest.starts_with(t)) {
                out.push(*c);
                i += tag.len();
                continue;
            }
            // `<https://…>` autolinks are fine; other tags aren't ours to edit.
            let next = rest[1..].chars().next();
            if next.is_some_and(|c| c.is_ascii_alphabetic() || c == '/' || c == '!') && !rest[1..].starts_with("http") && !rest[1..].starts_with("mailto:") {
                return None;
            }
        }
        let c = rest.chars().next()?;
        out.push(c);
        i += c.len_utf8();
    }
    Some(out)
}

/// Lines that are task list items: rich text has no checkbox, so these stay as source.
fn has_tasks(src: &str) -> bool {
    src.lines().any(|l| {
        let t = l.trim_start();
        let after = if let Some(r) = t.strip_prefix(['-', '*', '+']) {
            r
        } else {
            let d = t.bytes().take_while(u8::is_ascii_digit).count();
            if d == 0 || !t[d..].starts_with(['.', ')']) {
                return false;
            }
            &t[d + 1..]
        };
        let after = after.trim_start();
        after.len() >= 3 && after.starts_with('[') && after.as_bytes()[2] == b']'
    })
}

struct Builder {
    text: String,
    marks: Vec<MarkRange>,
    lines: Vec<Line>,
    soft: Vec<u32>,
}

impl Builder {
    /// Add one paragraph line (or, for text with line breaks, soft-broken lines) of kind `line`.
    fn push(&mut self, inline: &Inline, line: Line) -> Option<()> {
        let (text, marks) = inline_parts(inline)?;
        if !self.lines.is_empty() {
            self.text.push('\n');
        }
        // A line break inside the text is a soft break: same paragraph, next line.
        for n in 0..text.split('\n').count() {
            if n > 0 {
                self.soft.push(self.lines.len() as u32);
            }
            self.lines.push(line);
        }
        let base = self.text.len();
        self.text.push_str(&text);
        self.marks.extend(marks.into_iter().map(|m| MarkRange { start: m.start + base, end: m.end + base, mark: m.mark }));
        Some(())
    }

    fn list(&mut self, items: &[Vec<Block>], numbered: bool, level: u8) -> Option<()> {
        if level > 3 {
            return None;
        }
        for item in items {
            let (first, rest) = item.split_first()?;
            let Block::Para(inline) = first else { return None };
            self.push(inline, if numbered { Line::Numbered(level) } else { Line::Bullet(level) })?;
            for b in rest {
                let Block::List { start, items } = b else { return None };
                self.list(items, start.is_some(), level + 1)?;
            }
        }
        Some(())
    }
}

fn to_rich(src: &str) -> Option<Rich> {
    if has_tasks(src) || src.trim().is_empty() {
        return None;
    }
    let blocks = md::parse(&with_sentinels(src)?);
    let mut b = Builder { text: String::new(), marks: Vec::new(), lines: Vec::new(), soft: Vec::new() };
    let mut heading = None;
    for block in &blocks {
        match block {
            Block::Heading(level, inline) if blocks.len() == 1 => {
                heading = Some(*level);
                b.push(inline, Line::Paragraph)?;
            }
            Block::Para(inline) => b.push(inline, Line::Paragraph)?,
            Block::Quote(children) => {
                for c in children {
                    let Block::Para(inline) = c else { return None };
                    b.push(inline, Line::Quote)?;
                }
            }
            Block::List { start, items } => b.list(items, start.is_some(), 0)?,
            _ => return None,
        }
    }
    if b.lines.is_empty() {
        return None;
    }
    let edit = TextEdit::from_parts(b.text, b.marks, b.lines)
        .with_soft_breaks(b.soft)
        .allow_marks(allowed_marks())
        .allow_blocks(if heading.is_some() { vec![] } else { vec![Line::Bullet(0), Line::Numbered(0), Line::Quote] });
    Some(Rich { edit, heading })
}

/// The plain text of `inline` without the parser's code padding and our sentinels, and its marks.
fn inline_parts(inline: &Inline) -> Option<(String, Vec<MarkRange>)> {
    // Bytes to drop: the narrow spaces around inline code, and the sentinels.
    let mut drop = vec![false; inline.text.len()];
    for &(s, e, style) in &inline.spans {
        match style {
            Style::CodePad => drop[s..e].iter_mut().for_each(|d| *d = true),
            // Inline math has no rich form: keep such blocks as source.
            Style::Math => return None,
            _ => {}
        }
    }
    let mut map = vec![0usize; inline.text.len() + 1];
    let mut text = String::with_capacity(inline.text.len());
    let mut opens: Vec<(char, usize)> = Vec::new();
    let mut marks = Vec::new();
    for (i, c) in inline.text.char_indices() {
        for k in 0..c.len_utf8() {
            map[i + k] = text.len();
        }
        if drop[i] {
            continue;
        }
        match c {
            U_OPEN | M_OPEN => opens.push((c, text.len())),
            U_CLOSE | M_CLOSE => {
                let want = if c == U_CLOSE { U_OPEN } else { M_OPEN };
                let at = opens.iter().rposition(|(o, _)| *o == want)?;
                let (_, start) = opens.remove(at);
                let mark = if c == U_CLOSE { Mark::Underline } else { Mark::Color(HIGHLIGHT.into()) };
                if start < text.len() {
                    marks.push(MarkRange { start, end: text.len(), mark });
                }
            }
            c => text.push(c),
        }
    }
    map[inline.text.len()] = text.len();
    if !opens.is_empty() {
        return None;
    }
    for &(s, e, style) in &inline.spans {
        let mark = match style {
            Style::Strong => Mark::Bold,
            Style::Em => Mark::Italic,
            Style::Strike => Mark::Strike,
            Style::Code => Mark::Code,
            Style::Link | Style::CodePad | Style::Math => continue,
        };
        let (start, end) = (map[s], map[e]);
        if start < end {
            marks.push(MarkRange { start, end, mark });
        }
    }
    for (s, e, url) in &inline.links {
        let (start, end) = (map[*s], map[*e]);
        if start < end {
            marks.push(MarkRange { start, end, mark: Mark::Link(url.clone()) });
        }
    }
    Some((text, marks))
}

/// The rich block written back as markdown.
pub fn to_markdown(edit: &TextEdit, heading: Option<u8>) -> String {
    let text = &edit.text;
    let marks = edit.marks();
    let paras = edit.paragraphs();
    if let Some(level) = heading {
        let body: Vec<String> = paras.iter().map(|p| inline_md(text, p.range.clone(), marks, false)).collect();
        return format!("{} {}", "#".repeat(level.clamp(1, 6) as usize), body.join(" ").trim());
    }
    #[derive(PartialEq, Clone, Copy)]
    enum Group {
        Para,
        List,
        Quote,
    }
    let mut out = String::new();
    let mut prev: Option<Group> = None;
    let mut numbers = [0u32; 4];
    let mut cont = String::new();
    for p in &paras {
        let body = inline_md(text, p.range.clone(), marks, matches!(p.block, Line::Paragraph));
        if p.soft_break && prev.is_some() {
            out.push('\n');
            out.push_str(&cont);
            out.push_str(&body);
            continue;
        }
        if body.trim().is_empty() {
            continue;
        }
        let (group, prefix) = match p.block {
            Line::Bullet(l) => (Group::List, format!("{}- ", " ".repeat(4 * l as usize))),
            Line::Numbered(l) => {
                let l = l.min(3) as usize;
                numbers[l] += 1;
                numbers[l + 1..].iter_mut().for_each(|n| *n = 0);
                (Group::List, format!("{}{}. ", " ".repeat(4 * l), numbers[l]))
            }
            Line::Quote => (Group::Quote, "> ".to_string()),
            Line::Paragraph | Line::Code => (Group::Para, String::new()),
        };
        if group != Group::List {
            numbers = [0; 4];
        }
        match (prev, group) {
            (None, _) => {}
            (Some(Group::List), Group::List) => out.push('\n'),
            (Some(Group::Quote), Group::Quote) => out.push_str("\n>\n"),
            _ => out.push_str("\n\n"),
        }
        cont = if group == Group::Quote { "> ".into() } else { " ".repeat(prefix.len()) };
        out.push_str(&prefix);
        out.push_str(&body);
        prev = Some(group);
    }
    out
}

/// Order of nesting, outermost first.
fn rank(m: &Mark) -> u8 {
    match m {
        Mark::Link(_) => 0,
        Mark::Color(_) => 1,
        Mark::Underline => 2,
        Mark::Bold => 3,
        Mark::Italic => 4,
        Mark::Strike => 5,
        Mark::Code => 6,
        _ => 7,
    }
}

fn opener(m: &Mark) -> &'static str {
    match m {
        Mark::Link(_) => "[",
        Mark::Color(_) => "<mark>",
        Mark::Underline => "<u>",
        Mark::Bold => "**",
        Mark::Italic => "*",
        Mark::Strike => "~~",
        _ => "",
    }
}

fn closer(m: &Mark) -> String {
    match m {
        Mark::Link(url) => format!("]({url})"),
        Mark::Color(_) => "</mark>".into(),
        Mark::Underline => "</u>".into(),
        Mark::Bold => "**".into(),
        Mark::Italic => "*".into(),
        Mark::Strike => "~~".into(),
        _ => String::new(),
    }
}

/// One paragraph's text with its marks as inline markdown. `line_start`: escape what would
/// otherwise start a heading, list or quote.
fn inline_md(text: &str, range: Range<usize>, marks: &[MarkRange], line_start: bool) -> String {
    let part = &text[range.clone()];
    // Marks clipped to this line; emphasis can't start or end on a space, so trim them in.
    let mut ms: Vec<(usize, usize, Mark)> = Vec::new();
    for m in marks {
        let keep = match &m.mark {
            Mark::Color(c) => c.eq_ignore_ascii_case(HIGHLIGHT),
            Mark::Pill(_) => false,
            _ => true,
        };
        if !keep {
            continue;
        }
        let (mut s, mut e) = (m.start.max(range.start) - range.start, m.end.min(range.end).saturating_sub(range.start));
        if s >= e || m.end <= range.start || m.start >= range.end {
            continue;
        }
        if !matches!(m.mark, Mark::Code) {
            while s < e && part[s..].starts_with(char::is_whitespace) {
                s += part[s..].chars().next().map_or(1, char::len_utf8);
            }
            while e > s && part[..e].ends_with(char::is_whitespace) {
                e -= part[..e].chars().next_back().map_or(1, char::len_utf8);
            }
        }
        if s < e {
            ms.push((s, e, m.mark.clone()));
        }
    }
    // A link whose text is its address is written bare, as the parser autolinks it.
    let bare: Vec<(usize, usize)> = ms.iter()
        .filter(|(s, e, m)| matches!(m, Mark::Link(u) if *u == part[*s..*e]) && ms.iter().filter(|(a, b, _)| a < e && b > s).count() == 1)
        .map(|(s, e, _)| (*s, *e))
        .collect();
    ms.retain(|(s, e, m)| !(matches!(m, Mark::Link(_)) && bare.contains(&(*s, *e))));

    let mut cuts: Vec<usize> = vec![0, part.len()];
    for (s, e, _) in &ms {
        cuts.push(*s);
        cuts.push(*e);
    }
    cuts.sort_unstable();
    cuts.dedup();

    let mut out = String::new();
    let mut stack: Vec<(Mark, usize)> = Vec::new(); // open marks and where they end
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let active: Vec<&(usize, usize, Mark)> = ms.iter().filter(|(s, e, _)| *s <= a && *e >= b).collect();
        // Close from the first open mark that no longer applies.
        let keep = stack.iter().position(|(m, _)| !active.iter().any(|(_, _, am)| am == m)).unwrap_or(stack.len());
        while stack.len() > keep {
            let (m, _) = stack.pop().unwrap();
            if !matches!(m, Mark::Code) {
                out.push_str(&closer(&m));
            }
        }
        // Open the rest: longest first, then by nesting rank.
        let mut new: Vec<&(usize, usize, Mark)> = active.into_iter().filter(|(_, _, m)| !stack.iter().any(|(sm, _)| sm == m)).collect();
        new.sort_by(|x, y| y.1.cmp(&x.1).then(rank(&x.2).cmp(&rank(&y.2))));
        let code = new.iter().any(|(_, _, m)| matches!(m, Mark::Code)) || stack.iter().any(|(m, _)| matches!(m, Mark::Code));
        for (_, e, m) in new {
            if !matches!(m, Mark::Code) {
                out.push_str(opener(m));
            }
            stack.push((m.clone(), *e));
        }
        let seg = &part[a..b];
        if code {
            let ticks = longest_run(seg, '`') + 1;
            let fence = "`".repeat(ticks);
            let pad = if seg.starts_with('`') || seg.ends_with('`') { " " } else { "" };
            out.push_str(&format!("{fence}{pad}{seg}{pad}{fence}"));
        } else if bare.iter().any(|&(s, e)| s == a && e == b) {
            out.push_str(seg);
        } else {
            escape_into(&mut out, seg, line_start && a == 0, part, a);
        }
    }
    while let Some((m, _)) = stack.pop() {
        if !matches!(m, Mark::Code) {
            out.push_str(&closer(&m));
        }
    }
    out
}

fn longest_run(s: &str, c: char) -> usize {
    let (mut best, mut run) = (0, 0);
    for ch in s.chars() {
        run = if ch == c { run + 1 } else { 0 };
        best = best.max(run);
    }
    best
}

/// Escape what markdown would read as syntax. `whole`/`at` give the neighbours of `seg`.
fn escape_into(out: &mut String, seg: &str, line_start: bool, whole: &str, at: usize) {
    if line_start {
        let t = seg.trim_start();
        let lead = seg.len() - t.len();
        let _ = lead;
        let digits = t.bytes().take_while(u8::is_ascii_digit).count();
        if t.starts_with(['#', '>', '-', '+', '=']) {
            out.push('\\');
        } else if digits > 0 && t[digits..].starts_with(['.', ')']) {
            out.push_str(&t[..digits]);
            out.push('\\');
            escape_into(out, &t[digits..], false, whole, at + lead + digits);
            return;
        }
    }
    let prev_char = |i: usize| whole[..at + i].chars().next_back();
    let next_char = |i: usize, c: char| whole[at + i + c.len_utf8()..].chars().next();
    for (i, c) in seg.char_indices() {
        let esc = match c {
            '\\' | '*' | '`' | '[' | ']' | '$' => true,
            '_' => !(prev_char(i).is_some_and(char::is_alphanumeric) && next_char(i, c).is_some_and(char::is_alphanumeric)),
            '<' => next_char(i, c).is_some_and(|n| n.is_ascii_alphabetic() || n == '/' || n == '!'),
            '~' => next_char(i, c) == Some('~') || prev_char(i) == Some('~'),
            _ => false,
        };
        if esc {
            out.push('\\');
        }
        out.push(c);
    }
}

/// Byte ranges (in the block source) inside `<mark>…</mark>`, for painting highlights in the
/// rendered page.
pub fn mark_ranges(src: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(o) = src[from..].find("<mark>") {
        let start = from + o + "<mark>".len();
        let Some(c) = src[start..].find("</mark>") else { break };
        if c > 0 {
            out.push(start..start + c);
        }
        from = start + c + "</mark>".len();
    }
    out
}
