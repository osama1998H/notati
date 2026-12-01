//! The sticky note: one note in a small floating window above every app. Same page, same
//! editing in place, on highlighter paper. Done (⌘↩) saves and brings the main window back.

use rune::{Cx, Direction, El, ResizeEdge, col, el, row, text};

use super::reader;
use crate::state::State;
use crate::theme::{self, Sz};

pub fn sticky_view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = s.settings.appearance.dark(cx.system_dark());
    let t = super::tokens_for(s, theme::sticky_tokens(dark));
    let k = theme::kit(dark);
    let title = s.current().map_or("Sticky note".to_string(), |n| n.title.clone());

    let done = row().key("sticky-done").role("button").label("Done").help("Save and go back to Notati  ⌘↩")
        .focusable(true).h(24.0).px(10.0).radius(6.0).center_y()
        .fill(t.ink.alpha(0.08)).hover_fill(t.ink.alpha(0.14))
        .child(text("Done").font(theme::UI_STRONG.sz(12.0)).color(t.ink))
        .on_press_tx(|s: &mut State, tx| s.unpin(tx));
    // The bar drags the window; it sits clear of the rounded corners.
    let bar = row().key("sticky-bar").w_full().h(36.0).pl(14.0).pr(8.0).gap(8.0).center_y().fill(t.paper).window_drag()
        .child(text(title).font(theme::UI_STRONG.sz(12.0)).color(t.ink.alpha(0.72)).truncate().dir(Direction::Auto).grow(1.0).shrink())
        .child(done);

    let body = if s.open.is_some() {
        reader::reader(s, cx, &t, k, "reader")
    } else {
        col().grow(1.0).center().child(text("Pin a note with ⌘⇧P").font(theme::UI).color(t.graphite))
    };

    // Three dots in the corner: drag to resize.
    let dot = |x: f32, y: f32| el().pin(Some(x), Some(y), None, None).size(2.5, 2.5).radius(1.25).fill(t.graphite.alpha(0.55));
    let grip = el().key("sticky-resize").role("separator").label("Resize").pin(None, None, Some(0.0), Some(0.0)).size(18.0, 18.0)
        .window_resize(ResizeEdge::SouthEast)
        .child(dot(11.0, 11.0)).child(dot(7.0, 11.0)).child(dot(11.0, 7.0));

    col().key("sticky").w_full().h_full().fill(t.sheet).clip_rounded(12.0)
        .child(bar)
        .child(el().h(1.0).w_full().fill(t.rule))
        .child(body)
        .child(grip)
}
