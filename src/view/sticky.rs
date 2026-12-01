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
    // A quick note that's still empty has no title yet.
    let title = if s.quick && s.editor.text.trim().is_empty() { "New sticky note".to_string() } else { title };

    let done = row().key("sticky-done").role("button").label("Done").help("Save and go back to Notati  ⌘↩")
        .focusable(true).h(24.0).px(10.0).radius(6.0).center_y()
        .fill(t.ink.alpha(0.08)).hover_fill(t.ink.alpha(0.14))
        .child(text("Done").font(theme::UI_STRONG.sz(12.0)).color(t.ink))
        .on_press_tx(|s: &mut State, tx| s.unpin(tx));
    // + opens another sticky beside this one, for a new quick note.
    let plus = el().key("sticky-new").role("button").label("New sticky note").help("New sticky note  ⌘N")
        .focusable(true).size(24.0, 24.0).radius(6.0).center().hover_fill(t.ink.alpha(0.08))
        .child(el().size(10.0, 10.0)
            .child(el().pin(Some(0.0), Some(4.25), None, None).w(10.0).h(1.5).radius(0.75).fill(t.ink.alpha(0.72)))
            .child(el().pin(Some(4.25), Some(0.0), None, None).w(1.5).h(10.0).radius(0.75).fill(t.ink.alpha(0.72))))
        .on_press_tx(|s: &mut State, tx| s.new_sticky(tx));
    // The bar drags the window; it sits clear of the rounded corners.
    let bar = row().key("sticky-bar").w_full().h(36.0).pl(14.0).pr(8.0).gap(4.0).center_y().fill(t.paper).window_drag()
        .child(text(title).font(theme::UI_STRONG.sz(12.0)).color(t.ink.alpha(0.72)).truncate().dir(Direction::Auto).grow(1.0).shrink())
        .child(plus)
        .child(el().w(2.0))
        .child(done);

    let body = if s.open.is_some() {
        reader::reader(s, cx, &t, k, "reader")
    } else {
        col().grow(1.0).center().gap(10.0)
            .child(
                row().key("sticky-start").role("button").label("New sticky note").focusable(true).h(28.0).px(12.0).radius(7.0).center_y()
                    .fill(t.ink.alpha(0.08)).hover_fill(t.ink.alpha(0.14))
                    .child(text("New sticky note").font(theme::UI_STRONG.sz(12.0)).color(t.ink))
                    .on_press_tx(|s: &mut State, tx| s.new_sticky(tx)),
            )
            .child(text("or pin a note with ⌘⇧P").font(theme::UI_SMALL).color(t.graphite))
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
