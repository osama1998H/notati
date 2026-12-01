//! The finished page: rendered markdown for `.md` notes, plain text for `.txt` ones.
//!
//! A markdown note is drawn block by block ([`crate::blocks`]), and in Read view each block is
//! edited where it sits: click it and it becomes editable in the same face and size. Prose
//! (paragraphs, headings, lists, quotes) edits as rich text with a small formatting bar; tables,
//! code, task lists and diagrams edit as markdown source. Esc or clicking away finishes. Long
//! notes draw only the blocks near the screen.

use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use rune::{
    Block as Line, Cx, El, GrowthSpec, Key, Link, Mark, RichStyle, ScrollSpec, Span, col, el, rich, row, spacer,
    text, text_input,
};
use rune_kit::{Highlight, Kit, Markdown};

use super::outline;
use crate::blocks;
use crate::rich as rt;
use crate::state::{InlineEdit, Mode, State};
use crate::store::{self, Kind};
use crate::theme::{self, Sz, Tokens};

/// Past this many blocks the page becomes a virtual list.
const VIRTUAL_AFTER: usize = 60;

#[derive(Clone, Debug)]
enum Row {
    Block(Range<usize>),
    /// The block being edited, standing in for every block its range covers.
    Editing(InlineEdit),
}

impl Row {
    fn range(&self) -> &Range<usize> {
        match self {
            Row::Block(r) => r,
            Row::Editing(e) => &e.range,
        }
    }
}

impl Hash for Row {
    fn hash<H: Hasher>(&self, h: &mut H) {
        matches!(self, Row::Editing(_)).hash(h);
        self.range().hash(h);
    }
}

pub fn reader(s: &State, cx: &Cx<State>, t: &Tokens, k: &'static Kit, key: &'static str) -> El {
    let column = || {
        if t.compact {
            col().w_full().min_w(0.0).px(18.0).pt(12.0)
        } else {
            col().w_full().min_w(0.0).max_w(theme::MEASURE + 80.0).px(40.0).pt(40.0)
        }
    };
    let tail = if t.compact { 70.0 } else { 160.0 };
    let page = match s.current_kind() {
        // The sticky never shows a canvas; the main window draws a canvas page instead.
        Kind::Canvas => column(),
        Kind::Text => column().pb(tail).child(
            text(s.editor.text.clone()).font(theme::body(t)).color(t.ink).selectable(true)
                .selection_color(t.selection).wrap().w_full().dir(t.text_dir),
        ),
        Kind::Markdown => {
            // The space under the last block: click it to start a new paragraph there.
            let append = el().key("append").w_full().h(tail).role("button").label("Add text at the end")
                .on_press_tx(|s: &mut State, tx| {
                    if s.mode != Mode::Split {
                        s.begin_append(tx);
                    }
                });
            column().child(blocks_page(s, col().w_full().min_w(0.0), *t, k)).child(append)
        }
    };
    let link = s.scroll_link.clone();
    let scroll = col().key(key).w_full().min_w(0.0).grow(1.0).scroll(ScrollSpec::default())
        .on_scroll_offset(move |pos| link.reader_moved(pos))
        .child(col().w_full().items_center().child(page));
    // The outline rail sits over the page's left margin (not on the small sticky note).
    // (Nor in Split view, where the editor beside it already maps the note.)
    if t.compact || s.mode == Mode::Split || s.current_kind() != Kind::Markdown {
        return scroll;
    }
    let rows = rows(s);
    let hs = outline::headings(rows.iter().enumerate().filter_map(|(i, r)| match r {
        Row::Block(range) => s.editor.text.get(range.clone()).map(|src| (i, src)),
        Row::Editing(_) => None,
    }));
    col().key("reader-area").w_full().min_w(0.0).grow(1.0).child(scroll).child(outline::rail(s, cx, &hs, t))
}

fn rows(s: &State) -> Vec<Row> {
    let all = blocks::blocks(&s.editor.text);
    let Some(edit) = s.inline.clone() else { return all.into_iter().map(Row::Block).collect() };
    let r = edit.range.clone();
    let mut out = Vec::with_capacity(all.len());
    let mut placed = false;
    for b in all {
        let before = b.end <= r.start && b.start < r.start;
        let after = b.start >= r.end && b.start > r.start;
        if before {
            out.push(Row::Block(b));
        } else if after {
            if !placed {
                out.push(Row::Editing(edit.clone()));
                placed = true;
            }
            out.push(Row::Block(b));
        } else if !placed {
            // A block the edited range touches: the one editing row covers it.
            out.push(Row::Editing(edit.clone()));
            placed = true;
        }
    }
    if !placed {
        out.push(Row::Editing(edit));
    }
    out
}

fn blocks_page(s: &State, column: El, t: Tokens, k: &'static Kit) -> El {
    let rows = Rc::new(rows(s));
    // The column's width sizes embedded canvases.
    let column = column.key("pages").selection_group(true).on_layout(|s: &mut State, r| {
        if (s.page_w - r[2]).abs() > 0.5 {
            s.page_w = r[2];
        }
    });
    if rows.len() <= VIRTUAL_AFTER {
        let mut page = column;
        for i in 0..rows.len() {
            page = page.child(row_el(s, &rows, i, &t, k));
        }
        return page;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    rows.hash(&mut h);
    let n = rows.len();
    column.growth(GrowthSpec::default())
        .virtual_rows(n, 60.0, |_: &State, i| format!("r{i}").into(), move |s: &State, i| row_el(s, &rows, i, &t, k))
        .virtual_rows_version(h.finish())
}

/// Space above row `i`, standing in for the block margins a lone markdown block drops.
fn gap_before(s: &State, rows: &[Row], i: usize) -> f32 {
    if i == 0 {
        return 0.0;
    }
    let text = &s.editor.text;
    let level = |r: &Row| text.get(r.range().clone()).map_or(0, blocks::heading_level);
    match (level(&rows[i - 1]), level(&rows[i])) {
        (_, 1) => 24.0,
        (_, 2) => 28.0,
        (_, 3) => 22.0,
        (_, 4..) => 18.0,
        (1.., 0) => 10.0,
        _ => 16.0,
    }
}

fn row_el(s: &State, rows: &[Row], i: usize, t: &Tokens, k: &'static Kit) -> El {
    let gap = gap_before(s, rows, i);
    match &rows[i] {
        Row::Editing(e) => {
            let body = if e.rich { rich_editor(s, e, t) } else { source_editor(s, t) };
            col().key(format!("r{i}")).w_full().pt(gap).child(body)
        }
        Row::Block(r) => {
            let Some(src) = s.editor.text.get(r.clone()) else { return el() };
            let (range, edit_range) = (r.clone(), r.clone());
            let embed = crate::canvases::canvas_embed(src).map(|(_, target)| target);
            let linked = s.linked_block.as_ref().is_some_and(|l| l.start < r.end && l.end > r.start);
            let mut block = col().key(format!("r{i}")).w_full().pt(gap)
                .child(page_block(s, src, r.start, t, k))
                // One click only links the preview to its source (Split view); reading stays reading.
                .on_press_tx(move |s: &mut State, tx| {
                    if s.mode == Mode::Split {
                        s.link_from_preview(range.clone(), tx);
                    }
                })
                // Double-click edits the block in place, with the clicked word selected (an
                // embedded canvas opens for drawing instead).
                .on_double_press_tx(move |s: &mut State, tx| {
                    if let Some(target) = &embed {
                        s.edit_embed(target, tx);
                    } else if s.mode != Mode::Split {
                        let at = tx.press_point().map(|p| (p.window_x, p.window_y));
                        s.begin_inline(edit_range.clone(), at, tx);
                    }
                });
            if linked {
                // Split view: the block the editor's caret or selection is in.
                block = block.child(el().pin(Some(-14.0), Some(gap), None, Some(0.0)).w(3.0).radius(1.5).fill(t.highlighter));
            }
            block
        }
    }
}

/// One block as the page shows it.
fn page_block(s: &State, src: &str, base: usize, t: &Tokens, k: &'static Kit) -> El {
    if let Some((alt, target)) = crate::canvases::canvas_embed(src) {
        return super::canvas::embed(s, &alt, &target, t);
    }
    // Underline isn't something markdown draws: a block with `<u>` that has a rich form
    // (paragraph, heading, list, quote) is drawn here instead, the way the page draws it.
    if src.contains("<u>")
        && let Some(r) = rt::open(src.trim_end())
    {
        return drawn_rich(&r, t);
    }
    markdown(s, src, base, t, k)
}

/// A rich block drawn as static text: one line per paragraph, list item or quote line, in the
/// page's face, with list markers and quote bars laid out as the markdown page lays them out.
fn drawn_rich(r: &rt::Rich, t: &Tokens) -> El {
    let body_text = &r.edit.text;
    let paras = r.edit.paragraphs();
    let mut out = col().w_full().gap(if t.compact { 4.0 } else { 6.0 });
    let mut numbers = [0u32; 4];
    // A soft break continues the line above: draw it inside the same text.
    let mut i = 0;
    while i < paras.len() {
        let mut end = i;
        while end + 1 < paras.len() && paras[end + 1].soft_break {
            end += 1;
        }
        let range = paras[i].range.start..paras[end].range.end;
        let block = paras[i].block;
        let quote = block == Line::Quote;
        let style = r.heading.map_or(theme::body(t), |l| theme::heading(t, l));
        let line = rich_line(body_text, range, r.edit.marks(), style, if quote { t.graphite } else { t.ink }, t);
        let marker_w = if t.compact { 24.0 } else { 32.0 };
        let marker = |label: String, level: u8| {
            row().pl(level as f32 * marker_w).gap(0.0)
                .child(row().w(marker_w).pr(10.0).child(spacer()).child(text(label).font(style).color(t.graphite)))
        };
        let el = match block {
            Line::Bullet(l) => {
                numbers = [0; 4];
                marker("•".into(), l).child(line.grow(1.0).shrink())
            }
            Line::Numbered(l) => {
                let l = l.min(3) as usize;
                numbers[l] += 1;
                numbers[l + 1..].iter_mut().for_each(|n| *n = 0);
                marker(format!("{}.", numbers[l]), l as u8).child(line.grow(1.0).shrink())
            }
            Line::Quote => row().w_full().child(el().w(2.0).fill(t.rule)).child(line.grow(1.0).shrink().pl(16.0)),
            _ => {
                numbers = [0; 4];
                line
            }
        };
        out = out.child(el.w_full().dir(t.text_dir));
        i = end + 1;
    }
    out
}

/// One line of rich text: the marks that fall in `range`, as spans.
fn rich_line(text: &str, range: Range<usize>, marks: &[rune::MarkRange], style: rune::TextStyle, ink: rune::Color, t: &Tokens) -> El {
    let part = text[range.clone()].replace('\n', " ");
    let mut spans = Vec::new();
    let mut strikes = Vec::new();
    let mut links = Vec::new();
    for m in marks {
        let (a, b) = (m.start.max(range.start), m.end.min(range.end));
        if a >= b {
            continue;
        }
        let (a, b) = (a - range.start, b - range.start);
        let base = Span::new(a, b);
        match &m.mark {
            Mark::Bold => spans.push(base.bold()),
            Mark::Italic => spans.push(base.italic()),
            Mark::Underline => spans.push(Span { underline: Some(ink), ..base }),
            Mark::Strike => strikes.push((a, b, None)),
            Mark::Code => spans.push(base.mono().bg(t.code_fill, 2.0)),
            Mark::Color(_) => spans.push(base.bg(t.highlighter.alpha(0.55), 1.0)),
            Mark::Link(url) => {
                spans.push(Span { underline: Some(t.graphite.alpha(0.6)), ..base });
                links.push(Link::new(a..b, url.clone()));
            }
            _ => {}
        }
    }
    let mut e = rich(part, spans).font(style).color(ink).wrap().w_full().dir(t.text_dir)
        .selectable(true).selection_color(t.selection).strikes(strikes)
        .on_link(|s: &mut State, url: &str, tx| s.follow_link(url, tx));
    for l in links {
        e = e.link(l);
    }
    e
}

/// The block being edited as rich text, in the page's own face, with its formatting bar above.
fn rich_editor(s: &State, e: &InlineEdit, t: &Tokens) -> El {
    let style = e.heading.map_or(theme::body(t), |l| theme::heading(t, l));
    let highlights: Vec<Span> = s.inline_edit.marks().iter()
        .filter(|m| matches!(&m.mark, Mark::Color(c) if c.eq_ignore_ascii_case(rt::HIGHLIGHT)))
        .map(|m| Span { color: Some(t.ink), ..Span::new(m.start, m.end).bg(t.highlighter.alpha(0.55), 1.0) })
        .collect();
    let heading = e.heading.is_some();
    let field = text_input(&s.inline_edit, style).key("inline-edit").label("Edit text").w_full()
        .dir(t.text_dir).color(t.ink).selection_color(t.selection).placeholder("Type something", t.graphite)
        .rich_style(RichStyle {
            code_fg: Some(t.ink),
            code_bg: t.code_fill,
            code_block_bg: t.code_fill,
            link: t.ink,
            quote_bar: t.rule,
            marker: Some(t.graphite),
        })
        .decorations(highlights)
        .on_edit(|s: &mut State| &mut s.inline_edit)
        .on_input_change(|s: &mut State, tx| s.inline_changed(tx))
        .on_submit(|s: &mut State, tx| s.submit_inline(tx))
        .on_input_key(move |s: &mut State, ev, tx| {
            let cmd_shift = ev.mods.cmd && ev.mods.shift;
            if ev.key == Key::Escape || (heading && ev.key == Key::Enter && !ev.mods.shift) {
                s.finish_inline(tx);
            } else if cmd_shift && ev.is_command('h') {
                s.toggle_inline_mark(Mark::Color(rt::HIGHLIGHT.into()), tx);
            } else if cmd_shift && ev.is_command('x') {
                s.toggle_inline_mark(Mark::Strike, tx);
            } else {
                return false;
            }
            true
        })
        .on_focus_change(|s: &mut State, focused, tx| {
            if !focused {
                s.finish_inline(tx);
            }
        });
    // The field sits exactly where the text was (a faint wash says it's live); the formatting
    // bar floats just above it, so nothing on the page moves.
    let bar = if t.compact { compact_bar(s, t) } else { format_bar(s, e, t) };
    col().key("inline-box").w_full().preserve_focus_on_press(true)
        .child(col().w_full().radius(6.0).fill(t.hover).px(10.0).py(4.0).mx(-10.0).my(-4.0).child(field))
        .child(bar)
}

/// Bold, italic, underline, strike, highlight, code; body text or heading; list or quote.
fn format_bar(s: &State, e: &InlineEdit, t: &Tokens) -> El {
    let edit = &s.inline_edit;
    let block = edit.active_block();
    let button = |key: &'static str, label: El, help: &'static str, on: bool| {
        row().key(key).role("button").label(help).help(help).h(26.0).min_w(26.0).px(7.0).radius(5.0).center()
            .fill(if on { t.ink.alpha(0.12) } else { rune::Color::TRANSPARENT }).hover_fill(t.hover)
            .child(label)
    };
    let glyph = |s: &str, style: rune::TextStyle| text(s.to_string()).font(style).color(t.ink);
    let ui = theme::UI_STRONG.sz(13.0);
    let mark_on = |m: Mark| edit.has_mark(&m);
    let sep = || el().w(1.0).h(16.0).mx(4.0).fill(t.rule);
    let mut bar = row().key("format-bar").gap(1.0).padding(3.0).radius(8.0).fill(t.sheet).border(1.0, t.rule).center_y()
        .preserve_focus_on_press(true)
        .child(button("fmt-bold", glyph("B", rune::TextStyle { weight: 800.0, ..ui }), "Bold  ⌘B", mark_on(Mark::Bold))
            .on_press_tx(|s: &mut State, tx| s.toggle_inline_mark(Mark::Bold, tx)))
        .child(button("fmt-italic", glyph("I", theme::READ_BODY.sz(15.0).italic()), "Italic  ⌘I", mark_on(Mark::Italic))
            .on_press_tx(|s: &mut State, tx| s.toggle_inline_mark(Mark::Italic, tx)))
        .child(button("fmt-underline", rich("U", vec![Span { underline: Some(t.ink), ..Span::new(0, 1) }]).font(ui).color(t.ink), "Underline  ⌘U", mark_on(Mark::Underline))
            .on_press_tx(|s: &mut State, tx| s.toggle_inline_mark(Mark::Underline, tx)))
        .child(button("fmt-strike", glyph("S", ui).strike(0, 1, None), "Strikethrough  ⌘⇧X", mark_on(Mark::Strike))
            .on_press_tx(|s: &mut State, tx| s.toggle_inline_mark(Mark::Strike, tx)))
        .child(button("fmt-highlight", rich("H", vec![Span::new(0, 1).bg(t.highlighter, 3.0)]).font(ui).color(t.on_highlighter), "Highlight  ⌘⇧H", mark_on(Mark::Color(rt::HIGHLIGHT.into())))
            .on_press_tx(|s: &mut State, tx| s.toggle_inline_mark(Mark::Color(rt::HIGHLIGHT.into()), tx)))
        .child(button("fmt-code", glyph("<>", theme::EDIT_BODY.sz(12.5)), "Code", mark_on(Mark::Code))
            .on_press_tx(|s: &mut State, tx| s.toggle_inline_mark(Mark::Code, tx)))
        .child(sep());
    let heading = e.heading;
    let level = |key: &'static str, label: &'static str, help: &'static str, lv: Option<u8>| {
        let on = heading == lv && (lv.is_some() || block == Line::Paragraph);
        button(key, glyph(label, theme::UI.sz(12.0)), help, on)
            .on_press_tx(move |s: &mut State, tx| s.set_inline_heading(lv, tx))
    };
    bar = bar.child(level("fmt-text", "Text", "Body text", None))
        .child(level("fmt-h1", "H1", "Heading 1", Some(1)))
        .child(level("fmt-h2", "H2", "Heading 2", Some(2)))
        .child(level("fmt-h3", "H3", "Heading 3", Some(3)))
        .child(sep());
    let kind = |key: &'static str, label: &'static str, help: &'static str, b: Line| {
        let on = heading.is_none() && std::mem::discriminant(&block) == std::mem::discriminant(&b);
        button(key, glyph(label, theme::UI.sz(12.0)), help, on)
            .on_press_tx(move |s: &mut State, tx| s.toggle_inline_block(b, tx))
    };
    bar = bar.child(kind("fmt-bullets", "Bullets", "Bulleted list", Line::Bullet(0)))
        .child(kind("fmt-numbers", "Numbers", "Numbered list", Line::Numbered(0)))
        .child(kind("fmt-quote", "Quote", "Quote", Line::Quote));
    row().key("format-float").pin(Some(-10.0), Some(-46.0), None, None).child(bar)
}

/// The sticky note's bar: the inline styles only, so it fits a small window.
fn compact_bar(s: &State, t: &Tokens) -> El {
    let edit = &s.inline_edit;
    let button = |key: &'static str, label: El, help: &'static str, on: bool| {
        row().key(key).role("button").label(help).help(help).h(24.0).min_w(24.0).px(6.0).radius(5.0).center()
            .fill(if on { t.ink.alpha(0.12) } else { rune::Color::TRANSPARENT }).hover_fill(t.hover)
            .child(label)
    };
    let ui = theme::UI_STRONG.sz(12.5);
    let glyph = |s: &str, style: rune::TextStyle| text(s.to_string()).font(style).color(t.ink);
    let on = |m: Mark| edit.has_mark(&m);
    let bar = row().key("format-bar").gap(1.0).padding(3.0).radius(8.0).fill(t.sheet).border(1.0, t.rule).center_y()
        .preserve_focus_on_press(true)
        .child(button("fmt-bold", glyph("B", rune::TextStyle { weight: 800.0, ..ui }), "Bold  ⌘B", on(Mark::Bold))
            .on_press_tx(|s: &mut State, tx| s.toggle_inline_mark(Mark::Bold, tx)))
        .child(button("fmt-italic", glyph("I", theme::READ_BODY.sz(14.0).italic()), "Italic  ⌘I", on(Mark::Italic))
            .on_press_tx(|s: &mut State, tx| s.toggle_inline_mark(Mark::Italic, tx)))
        .child(button("fmt-underline", rich("U", vec![Span { underline: Some(t.ink), ..Span::new(0, 1) }]).font(ui).color(t.ink), "Underline  ⌘U", on(Mark::Underline))
            .on_press_tx(|s: &mut State, tx| s.toggle_inline_mark(Mark::Underline, tx)))
        .child(button("fmt-strike", glyph("S", ui).strike(0, 1, None), "Strikethrough  ⌘⇧X", on(Mark::Strike))
            .on_press_tx(|s: &mut State, tx| s.toggle_inline_mark(Mark::Strike, tx)))
        .child(button("fmt-highlight", rich("H", vec![Span::new(0, 1).bg(t.highlighter, 3.0)]).font(ui).color(t.on_highlighter), "Highlight  ⌘⇧H", on(Mark::Color(rt::HIGHLIGHT.into())))
            .on_press_tx(|s: &mut State, tx| s.toggle_inline_mark(Mark::Color(rt::HIGHLIGHT.into()), tx)))
        .child(button("fmt-bullets", glyph("List", theme::UI.sz(11.5)), "Bulleted list", matches!(edit.active_block(), Line::Bullet(_)))
            .on_press_tx(|s: &mut State, tx| s.toggle_inline_block(Line::Bullet(0), tx)));
    // Below the line on a sticky: above it, the first line's bar would hide under the title bar.
    row().key("format-float").pin(Some(-4.0), None, None, Some(-40.0)).child(bar)
}

/// A block that has no rich form (table, code, task list, diagram, math): its markdown.
fn source_editor(s: &State, t: &Tokens) -> El {
    let field = text_input(&s.inline_edit, theme::EDIT_BODY.sz(14.0).lh(23.0)).key("inline-edit").label("Edit markdown")
        .w_full().dir(t.text_dir).color(t.ink).selection_color(t.selection).placeholder("Empty block", t.graphite)
        .on_edit(|s: &mut State| &mut s.inline_edit)
        .on_input_change(|s: &mut State, tx| s.inline_changed(tx))
        .on_submit(|s: &mut State, tx| s.submit_inline(tx))
        .on_input_key(|s: &mut State, ev, tx| {
            if ev.key == Key::Escape {
                s.finish_inline(tx);
                return true;
            }
            false
        })
        .on_focus_change(|s: &mut State, focused, tx| {
            if !focused {
                s.finish_inline(tx);
            }
        });
    col().key("inline-box").w_full().radius(8.0).fill(t.code_fill).border(1.0, t.rule).px(14.0).pt(10.0).pb(10.0).gap(8.0)
        .child(row().w_full().center_y()
            .child(text("Markdown").font(theme::UI_SMALL.sz(11.0)).color(t.graphite))
            .child(spacer())
            .child(text("Esc to finish").font(theme::UI_SMALL.sz(11.0)).color(t.graphite)))
        .child(field)
}

/// `src` is `base..` of the note's text: task offsets are shifted back to the whole note.
fn markdown(s: &State, src: &str, base: usize, t: &Tokens, k: &'static Kit) -> El {
    // A forced direction: an invisible direction mark starts each line's text, which is how the
    // renderer decides a block's direction. Offsets it reports are mapped back to the note.
    let mark = match t.text_dir {
        rune::Direction::Ltr => Some('\u{200E}'),
        rune::Direction::Rtl => Some('\u{200F}'),
        _ => None,
    };
    let (shown, marks) = match mark {
        Some(m) => blocks::direction_marks(src, m),
        None => (src.to_string(), Vec::new()),
    };
    let mlen = mark.map_or(0, char::len_utf8);
    let marks = std::rc::Rc::new(marks);
    let task_marks = marks.clone();
    let mut md = Markdown::new(shown.as_str())
        .style(theme::markdown_style(t, k))
        .selectable(true)
        .autolink(true)
        .scroll_wide(true)
        .on_link_tx(|s: &mut State, url: &str, tx| s.follow_link(url, tx))
        .on_task_tx(move |s: &mut State, _block: &str, offset, checked, tx| {
            s.set_task(base + blocks::unmark_offset(offset, &task_marks, mlen), checked, tx)
        });
    // `<mark>` text gets the highlighter; search hits (spelling-insensitive) a stronger one.
    let mut hl: Vec<(Vec<Range<usize>>, Highlight)> = rt::mark_ranges(&shown).into_iter()
        .map(|r| (vec![r], Highlight::new().bg(t.highlighter.alpha(0.45))))
        .collect();
    for w in s.search.text.split_whitespace() {
        hl.extend(store::find_folded(&shown, w).into_iter().map(|r| (vec![r], Highlight::new())));
    }
    // Split view: text selected in the editor shows selected here too.
    if s.mode == Mode::Split && !s.linked_from_preview {
        let (a, b) = (s.editor.anchor.min(s.editor.focus), s.editor.anchor.max(s.editor.focus));
        let (a, b) = (a.max(base), b.min(base + src.len()));
        if a < b {
            let (a, b) = (blocks::mark_offset(a - base, &marks, mlen), blocks::mark_offset(b - base, &marks, mlen));
            hl.push((std::iter::once(a..b).collect(), Highlight::new().bg(t.selection).fg(t.ink)));
        }
    }
    if !hl.is_empty() {
        md = md.highlights(hl);
    }
    if let Some(cache) = s.images.clone() {
        let handles = s.image_handles.clone();
        let dir = s.note_dir();
        md = md.images(move |src| State::image_for(&cache, &handles, &dir, src));
    }
    md.build(k).dir(t.text_dir)
}
