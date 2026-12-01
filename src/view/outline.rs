//! The outline rail: one short line per heading in the page's left margin, the current
//! section's line darker. Point at it and it opens into the list of section names; click one to
//! jump there.

use rune::{Cx, Direction, El, ScrollSpec, Spring, Transition, col, el, row, text};

use crate::blocks;
use crate::state::State;
use crate::store;
use crate::theme::{self, Sz, Tokens};

/// Past this many headings, the rail keeps only the top two levels.
const DENSE: usize = 40;

pub struct Heading {
    /// Its row in the page (`pages/r{row}`).
    pub row: usize,
    pub level: usize,
    pub title: String,
}

/// The headings among the page's rows, as `(row index, block source)` pairs.
pub fn headings<'a>(rows: impl Iterator<Item = (usize, &'a str)>) -> Vec<Heading> {
    let mut out: Vec<Heading> = rows
        .filter_map(|(row, src)| {
            let level = blocks::heading_level(src);
            (1..=4).contains(&level).then(|| Heading { row, level, title: store::clean_line(src.lines().next().unwrap_or("")) })
        })
        .filter(|h| !h.title.is_empty())
        .collect();
    if out.len() > DENSE {
        let top = out.iter().map(|h| h.level).min().unwrap_or(1);
        out.retain(|h| h.level <= top + 1);
    }
    out
}

/// The section being read. Each heading's top on the page is read from layout (which changes
/// only on relayout, not on scroll) and handed to the page's scroll callback, which compares it
/// with the scroll offset and wakes the view only when the section changes.
fn current(s: &State, cx: &Cx<State>, hs: &[Heading]) -> Option<usize> {
    let page_top = cx.layout_with("pages", |r| r[1]).unwrap_or(0.0);
    let tops: Vec<(usize, f32)> = hs.iter()
        .filter_map(|h| cx.layout_with(&format!("pages/r{}", h.row), |r| r[1]).map(|y| (h.row, y - page_top)))
        .collect();
    let link = &s.scroll_link;
    *link.toc_tops.borrow_mut() = tops;
    let now = link.section_at(link.reader_offset.get());
    link.toc_current.set(now);
    now
}

pub fn rail(s: &State, cx: &Cx<State>, hs: &[Heading], t: &Tokens) -> El {
    if hs.len() < 2 {
        return el();
    }
    let now = current(s, cx, hs);
    let top = hs.iter().map(|h| h.level).min().unwrap_or(1);
    // Fit the rail to the page's height: lines close up as sections add up, and past what
    // fits, the rail shows an even sample (the panel always lists them all).
    let avail = cx.layout_with("reader-area", |r| r[3]).unwrap_or(600.0) * 0.8;
    let pitch = (avail / hs.len() as f32).clamp(4.0, 9.0);
    let max_lines = (avail / pitch).max(2.0) as usize;
    let step = hs.len().div_ceil(max_lines).max(1);
    // The sampled line standing for the current section: the last one at or before it.
    let now_pos = now.and_then(|r| hs.iter().position(|h| h.row == r));
    let mut lines = col().gap((pitch - 2.0).max(1.5)).py(10.0).px(8.0);
    for (i, h) in hs.iter().enumerate().step_by(step) {
        let depth = h.level - top;
        let on = now_pos.is_some_and(|p| p >= i && p < i + step);
        lines = lines.child(
            el().h(2.0).w([18.0, 13.0, 9.0, 7.0][depth.min(3)]).radius(1.0)
                .fill(if on { t.ink } else { t.graphite.alpha(0.45) }),
        );
    }

    let mut hover = row().key("outline").role("navigation").label("Outline").gap(4.0).center_y()
        .on_hover_change(|s: &mut State, over, tx| {
            s.toc_open = over;
            // Opening on a long document: start the list at the section being read.
            if let Some(r) = s.scroll_link.toc_current.get().filter(|_| over) {
                tx.scroll_into_view_in("outline-list", format!("toc-{r}"));
            }
        })
        .child(lines);
    if s.toc_open {
        let mut list = col().gap(1.0);
        for h in hs {
            let on = now == Some(h.row);
            let r = h.row;
            list = list.child(
                row().key(format!("toc-{r}")).role("link").label(h.title.clone()).h(28.0).w_full().pl(10.0 + (h.level - top) as f32 * 12.0).pr(10.0)
                    .radius(6.0).center_y().hover_fill(t.hover)
                    .child(text(h.title.clone()).font(if on { theme::UI_STRONG.sz(12.5) } else { theme::UI.sz(12.5) })
                        .color(if on { t.ink } else { t.graphite }).truncate().dir(Direction::Auto).w_full())
                    .on_press_tx(move |_: &mut State, tx| tx.scroll_key_to(format!("pages/r{r}"), 16.0)),
            );
        }
        let panel = col().key("outline-panel").w(260.0).radius(10.0).fill(t.sheet).border(1.0, t.rule).padding(6.0)
            .motion(Spring::new(0.22, 0.0)).transition(Transition::opacity())
            .child(col().key("outline-list").w_full().max_h(440.0).scroll(ScrollSpec::default()).child(list));
        hover = hover.child(panel);
    }
    // Full height, so the rail sits at the middle of the page's left margin; only the rail and
    // its panel take the pointer.
    col().key("outline-rail").pin(Some(10.0), Some(0.0), None, Some(0.0)).justify_center().child(hover)
}
