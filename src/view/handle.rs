//! A vertical divider you can drag. At rest it's the hairline between two panes; on hover (or
//! while dragging) a soft line and a small grip fade in, and the cursor shows column resize.

use rune::{Cursor, Drag, El, Tx, el};

use crate::state::{Handle, State};
use crate::theme::Tokens;

/// Width of the area that takes the pointer, centred on the hairline.
pub const HIT: f32 = 10.0;

/// `x`: where the hairline sits in its parent. `on_drag` gets every phase of the gesture.
pub fn divider(
    key: &'static str,
    label: &'static str,
    x: f32,
    which: Handle,
    s: &State,
    t: &Tokens,
    on_drag: impl Fn(&mut State, &mut Drag, &mut Tx) + 'static,
) -> El {
    let active = s.dragging == Some(which);
    let shown = |e: El| if active { e } else { e.group_opacity(0.0, 1.0) };
    let line = shown(el().pin(Some((HIT - 2.0) / 2.0), Some(0.0), None, Some(0.0)).w(2.0).fill(t.graphite.alpha(0.35)));
    let grip = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().child(shown(
        el().w(4.0).h(34.0).radius(2.0).fill(if active { t.ink.alpha(0.7) } else { t.graphite.alpha(0.8) }),
    ));
    el().key(key).role("separator").label(label).help("Drag to resize, double-click to reset")
        .pin(Some(x - HIT / 2.0), Some(0.0), None, Some(0.0)).w(HIT)
        .cursor(Cursor::ResizeColumn).hover_group()
        .child(el().pin(Some(HIT / 2.0 - 0.5), Some(0.0), None, Some(0.0)).w(1.0).fill(t.rule))
        .child(line)
        .child(grip)
        .on_drag(on_drag)
}
