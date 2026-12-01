//! The tab strip over the page. The open tab is the page's own colour and opens into it; the
//! others sit back on the window's paper, with hairlines between them. A preview tab's title
//! is in italics. Tabs share the width (within limits) and scroll sideways when there are many.

use rune::{Color, Cx, Direction, El, Phase, PopupItem, PopupMenu, el, row, text};

use crate::state::State;
use crate::store::Kind;
use crate::theme::{self, Sz, Tokens};

/// Height of the strip, and the room above the tabs in it.
pub const HEIGHT: f32 = 38.0;
const TOP: f32 = 6.0;
const MIN_W: f32 = 120.0;
const MAX_W: f32 = 230.0;

pub fn bar(s: &State, cx: &Cx<State>, t: &Tokens) -> El {
    let room = cx.layout_size("tab-strip").map_or(900.0, |[w, _]| w);
    let n = s.tabs.len().max(1) as f32;
    let tab_w = ((room - 2.0) / n).clamp(MIN_W, MAX_W).floor();
    let active = s.active_tab();

    let mut strip = row().key("tab-strip").role("tablist").label("Open notes").grow(1.0).shrink().min_w(0.0).h_full()
        .scroll_x().scroll_edge_fade(16.0);
    for i in 0..s.tabs.len() {
        let on = active == Some(i);
        // Hairlines between tabs, but not beside the open one, which has its own edges.
        let line = i > 0 && !on && active != Some(i - 1);
        strip = strip.child(tab_el(s, i, tab_w, on, line, t));
    }

    let plus = el().key("tab-new").role("button").label("New tab").help("New tab  ⌘T").focusable(true)
        .size(28.0, 28.0).radius(7.0).center().hover_fill(t.hover).mb(3.0)
        .child(el().size(11.0, 11.0)
            .child(el().pin(Some(0.0), Some(4.75), None, None).w(11.0).h(1.5).radius(0.75).fill(t.graphite))
            .child(el().pin(Some(4.75), Some(0.0), None, None).w(1.5).h(11.0).radius(0.75).fill(t.graphite)))
        .on_press_tx(|s: &mut State, tx| s.new_tab(tx));

    el().key("tabs").w_full().h(HEIGHT).fill(t.paper)
        // The rule under the strip; the open tab covers it, so it reads as part of the page.
        .child(el().pin(Some(0.0), None, Some(0.0), Some(0.0)).h(1.0).fill(t.rule))
        .child(row().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).pl(8.0).pr(8.0).pt(TOP).gap(4.0).items_end()
            .child(strip)
            .child(plus))
}

fn tab_el(s: &State, i: usize, w: f32, on: bool, line: bool, t: &Tokens) -> El {
    let tab = &s.tabs[i];
    let kind = Kind::of(&tab.path);
    let title = s.notes.iter().find(|n| n.path == tab.path).map_or_else(
        || crate::store::name_parts(&tab.path).0,
        |n| n.title.clone(),
    );
    let dragging = s.tab_drag.filter(|(d, _)| *d == i).map(|(_, dx)| dx);
    let path = tab.path.clone();

    let font = if on { theme::UI_STRONG.sz(12.5) } else { theme::UI.sz(12.5) };
    let font = if tab.preview { font.italic() } else { font };
    let close = el().key(format!("tab-close-{i}")).role("button").label("Close tab").help("Close tab  ⌘W")
        .size(18.0, 18.0).radius(5.0).center().hover_fill(t.ink.alpha(0.1))
        .group_opacity(if on { 1.0 } else { 0.0 }, 1.0)
        .child(cross(if on { t.ink.alpha(0.7) } else { t.graphite }))
        .on_press_tx(move |s: &mut State, tx| s.close_tab(i, tx));

    let mut body = row().w_full().h_full().pl(12.0).pr(6.0).gap(6.0).center_y().dir(Direction::Auto)
        .corners([8.0, 8.0, 0.0, 0.0])
        .hover_group();
    body = if on {
        // The page's colour, edged on three sides, and a pixel lower so it covers the rule.
        body.fill(t.sheet).border_sides([1.0, 1.0, 0.0, 1.0], t.rule)
    } else {
        body.hover_fill(t.hover)
    };
    if kind == Some(Kind::Canvas) {
        body = body.child(super::sidebar::canvas_glyph(if on { t.ink.alpha(0.7) } else { t.graphite }));
    }
    body = body
        .child(text(title.clone()).font(font).color(if on { t.ink } else { t.graphite }).truncate().grow(1.0).shrink())
        .child(close);

    let mut out = row().key(format!("tab-{i}")).role("tab").label(title).checked(on).focusable(true)
        .w(w).h(HEIGHT - TOP + if on { 1.0 } else { 0.0 }).mb(if on { -1.0 } else { 0.0 })
        .help(crate::store::name_parts(&tab.path).0)
        .child(body);
    if line {
        out = out.child(el().pin(Some(0.0), Some(9.0), None, Some(9.0)).w(1.0).fill(t.rule));
    }
    if let Some(dx) = dragging {
        out = out.offset(dx, 0.0).opacity(0.85);
    }
    out.on_press_tx(move |s: &mut State, tx| s.select_tab(i, tx))
        .on_double_press(move |s: &mut State| s.keep_tab(&path))
        .on_middle_press(move |s: &mut State, tx| s.close_tab(i, tx))
        .on_secondary_press(move |s: &mut State, p, tx| tab_menu(s, i, p, tx))
        // Drag a tab along the strip to put it somewhere else.
        .on_drag(move |s: &mut State, d, _| match d.phase {
            Phase::Down => s.tab_drag = None,
            Phase::Move => {
                if s.tab_drag.is_some() || d.dx.abs() > 4.0 {
                    s.tab_drag = Some((i, d.dx));
                }
            }
            Phase::Up => {
                if let Some((from, dx)) = s.tab_drag.take()
                    && !d.cancelled()
                {
                    let to = (from as f32 + (dx / w).round()).clamp(0.0, (s.tabs.len() - 1) as f32) as usize;
                    s.move_tab(from, to);
                }
            }
        })
}

fn tab_menu(s: &State, i: usize, press: rune::PointerPress, tx: &mut rune::Tx) {
    let n = s.tabs.len();
    let preview = s.tabs.get(i).is_some_and(|t| t.preview);
    let mut menu = PopupMenu::new();
    if preview {
        menu = menu.item(PopupItem::new("keep", "Keep Open")).separator();
    }
    let menu = menu
        .item(PopupItem::new("close", "Close Tab"))
        .item(PopupItem::new("others", "Close Other Tabs").enabled(n > 1))
        .item(PopupItem::new("right", "Close Tabs to the Right").enabled(i + 1 < n));
    tx.popup_menu(menu, press, move |s: &mut State, picked, tx| match picked.map(|p| p.to_string()).as_deref() {
        Some("keep") => {
            if let Some(p) = s.tabs.get(i).map(|t| t.path.clone()) {
                s.keep_tab(&p);
            }
        }
        Some("close") => s.close_tab(i, tx),
        Some("others") => s.close_other_tabs(i, tx),
        Some("right") => s.close_tabs_right(i, tx),
        _ => {}
    });
}

/// A small ×, from two bars.
fn cross(c: Color) -> El {
    el().size(9.0, 9.0)
        .child(el().pin(Some(-1.0), Some(3.75), None, None).w(11.0).h(1.5).radius(0.75).fill(c).rotate(std::f32::consts::FRAC_PI_4))
        .child(el().pin(Some(-1.0), Some(3.75), None, None).w(11.0).h(1.5).radius(0.75).fill(c).rotate(-std::f32::consts::FRAC_PI_4))
}
