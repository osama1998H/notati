//! The canvas editor, a large sheet over the window: the name and tools along the top, the
//! board below with a small style card, zoom and a line of help. Also the canvas page (a canvas
//! picked in the list) and a canvas embedded in a note.

use rune::{Align, Color, Cursor, El, Key, LineCap, Shape, TextEdit, canvas, col, el, row, spacer, text, text_input};

use super::drawing::{self, color, screen_rect};
use crate::canvas::edit::{Camera, Editor, Gesture, HANDLE, Handle, Tool, handles};
use crate::canvas::file::label_width;
use crate::canvas::model::{Arrows, Form, Geom, Ink, LABEL_SIZE, Pt, Weight, curve_mid, diamond_points, ellipse_points};
use crate::canvases::Session;
use crate::state::State;
use crate::theme::{self, Sz, Tokens};

/// How far the sheet sits in from the window's edges.
const INSET: f32 = 26.0;

fn name_edit(s: &mut State) -> &mut TextEdit {
    match &mut s.canvas {
        Some(c) => &mut c.name,
        None => &mut s.title_edit,
    }
}

fn text_edit(s: &mut State) -> &mut TextEdit {
    match &mut s.canvas {
        Some(c) => &mut c.text,
        None => &mut s.title_edit,
    }
}

/// `window`: the window's size, so the board can be drawn on the sheet's first frame.
pub fn sheet(s: &State, t: &Tokens, window: Option<[f32; 2]>) -> El {
    let Some(c) = s.canvas.as_deref() else { return el() };
    let panel = col().key("canvas-sheet").role("dialog").label("Canvas").modal_trap()
        .pin(Some(INSET), Some(INSET), Some(INSET), Some(INSET))
        .radius(14.0).fill(t.sheet).border(1.0, t.rule).clip_rounded(14.0)
        .shadow(18.0, 48.0, Color::BLACK.alpha(if t.dark { 0.5 } else { 0.22 }))
        .child(header(c, t))
        .child(el().h(1.0).w_full().fill(t.rule))
        .child(board(c, t, window));
    el().key("canvas-scrim").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(Color::BLACK.alpha(0.32)).child(panel)
}

fn header(c: &Session, t: &Tokens) -> El {
    let name = text_input(&c.name, theme::TITLE.sz(15.0).lh(22.0)).key("canvas-name").label("Canvas name").single_line()
        .w_full().color(t.ink).selection_color(t.selection).placeholder("Untitled canvas", t.graphite)
        .on_edit(name_edit)
        .on_submit(|_: &mut State, tx| tx.focus("canvas-board", false))
        .on_input_key(|_: &mut State, ev, tx| {
            if ev.key == Key::Escape {
                tx.focus("canvas-board", false);
                return true;
            }
            false
        });
    let left = row().w(250.0).h(32.0).px(8.0).radius(7.0).center_y().hover_fill(t.hover).child(name);

    let e = &c.editor;
    let mut tools = row().key("canvas-tools").role("radiogroup").label("Tools").gap(2.0).padding(3.0).radius(10.0).fill(t.paper);
    for (i, tool) in Tool::ALL.into_iter().enumerate() {
        let on = e.tool == tool;
        if i == 1 || i == 4 || i == 7 {
            tools = tools.child(el().w(1.0).h(18.0).mx(3.0).fill(t.rule));
        }
        tools = tools.child(
            el().key(format!("tool-{}", tool.label().to_lowercase())).role("radio").label(tool.label()).checked(on)
                .help(format!("{}  {}", tool.label(), tool.key().to_ascii_uppercase()))
                .size(34.0, 30.0).radius(7.0).center()
                .fill(if on { t.sheet } else { Color::TRANSPARENT })
                .border(if on { 1.0 } else { 0.0 }, t.rule)
                .hover_fill(if on { t.sheet } else { t.hover })
                .child(tool_icon(tool, if on { t.ink } else { t.graphite }))
                .on_press_tx(move |s: &mut State, tx| s.canvas_tool(tool, tx)),
        );
    }

    let history = |key: &'static str, label: &'static str, help: &'static str, redo: bool, enabled: bool| {
        el().key(key).role("button").label(label).help(help).size(30.0, 30.0).radius(7.0).center()
            .hover_fill(t.hover).opacity(if enabled { 1.0 } else { 0.35 })
            .child(canvas(undo_glyph(redo, t.ink)).size(18.0, 18.0))
            .on_press_tx(move |s: &mut State, tx| s.canvas_edit(|e| if redo { e.redo() } else { e.undo() }, tx))
    };
    let done = row().key("canvas-done").role("button").label("Done").help("Save and close  Esc").h(30.0).px(16.0).radius(7.0).center_y()
        .fill(t.ink).hover_fill(t.ink.alpha(0.88))
        .child(text("Done").font(theme::UI_STRONG.sz(12.5)).color(t.sheet))
        .on_press_tx(|s: &mut State, tx| s.close_canvas(tx));
    let status = match &c.save {
        crate::save::Save::Failed { .. } => text("Not saved").font(theme::UI_SMALL).color(t.on_highlighter).px(6.0).radius(5.0).fill(t.highlighter),
        _ => el(),
    };
    let right = row().w(250.0).gap(4.0).center_y()
        .child(spacer())
        .child(status)
        .child(history("canvas-undo", "Undo", "Undo  ⌘Z", false, e.can_undo()))
        .child(history("canvas-redo", "Redo", "Redo  ⇧⌘Z", true, e.can_redo()))
        .child(el().w(6.0))
        .child(done);

    row().key("canvas-header").w_full().h(54.0).px(12.0).center_y()
        .child(left)
        .child(spacer())
        .child(tools)
        .child(spacer())
        .child(right)
}

fn board(c: &Session, t: &Tokens, window: Option<[f32; 2]>) -> El {
    let e = &c.editor;
    // Until the board reports its size, work it out from the window's.
    let size = match (c.board, window) {
        (b, _) if b[2] > 0.0 => [b[2], b[3]],
        (_, Some([w, h])) => [w - INSET * 2.0 - 2.0, h - INSET * 2.0 - 57.0],
        _ => [0.0, 0.0],
    };
    let fitted = Camera::fit(e.doc.bounds(), size);
    let cam = if c.fitted { &e.camera } else { &fitted };
    let (shape, words) = drawing::paint(&e.doc, cam, t, e.editing);
    let cursor = match e.tool {
        Tool::Select => Cursor::Default,
        Tool::Text => Cursor::Text,
        _ => Cursor::Crosshair,
    };
    let full = |x: El| x.pin(Some(0.0), Some(0.0), None, None).size(size[0].max(1.0), size[1].max(1.0));
    let mut b = el().key("canvas-board").role("img").label("Drawing board").focusable(true).no_focus_ring()
        .w_full().grow(1.0).min_h(0.0).fill(t.sheet).clip_soft(0.0)
        .cursor(cursor)
        .on_layout(|s: &mut State, r| s.canvas_board_at(r))
        .on_drag(|s: &mut State, d, tx| s.canvas_drag(d, tx))
        .on_wheel(|s: &mut State, ev, _| s.canvas_wheel(ev))
        .on_magnify(|s: &mut State, ev, _| s.canvas_magnify(ev))
        .on_secondary_press(|s: &mut State, p, tx| s.canvas_menu(p, tx))
        .on_key(|s: &mut State, ev, tx| s.canvas_key(ev, tx));
    if size[0] > 0.0 {
        b = b.child(full(canvas(drawing::grid(size, cam, t))))
            .child(full(canvas(shape)));
        for w in words {
            b = b.child(w);
        }
        b = b.child(full(canvas(overlay(e, t))));
    }
    if let Some(field) = text_field(c, t) {
        b = b.child(field);
    }
    if e.doc.is_empty() && e.editing.is_none() && matches!(e.gesture, Gesture::Idle) {
        b = b.child(empty_hint(t));
    }
    b.child(style_card(e, t))
        .child(zoom_control(e, t))
        .child(hint(e, t))
}

/// Selection outlines, handles, a rubber band, and the shape a line end would attach to.
fn overlay(e: &Editor, t: &Tokens) -> Shape {
    let cam = &e.camera;
    let accent = t.accent;
    let mut s = Shape::new();
    let outline = |s: Shape, r: [f32; 4], pad: f32, w: f32, c: Color| {
        let r = [r[0] - pad, r[1] - pad, r[2] + pad, r[3] + pad];
        s.stroke_with(vec![[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]], true, w, LineCap::Round, c)
    };
    if let Some(target) = e.target.and_then(|id| e.doc.get(id)) {
        let f = screen_rect(target.frame(), cam);
        s = match target.geom {
            Geom::Shape { form: Form::Ellipse, .. } => s.stroke_with(ellipse_points(grow(f, 5.0)), true, 2.0, LineCap::Round, accent.alpha(0.75)),
            Geom::Shape { form: Form::Diamond, .. } => s.stroke_with(diamond_points(grow(f, 6.0)), true, 2.0, LineCap::Round, accent.alpha(0.75)),
            _ => outline(s, f, 5.0, 2.0, accent.alpha(0.75)),
        };
    }
    if let Gesture::Marquee { from, to } = e.gesture {
        let (a, b) = (cam.to_screen(from), cam.to_screen(to));
        let r = [a[0].min(b[0]), a[1].min(b[1]), (a[0] - b[0]).abs(), (a[1] - b[1]).abs()];
        s = s.rect(r, accent.alpha(0.08));
        s = outline(s, [r[0], r[1], r[0] + r[2], r[1] + r[3]], 0.0, 1.0, accent.alpha(0.7));
    }
    let drawing = matches!(e.gesture, Gesture::Create { .. });
    if drawing {
        return s;
    }
    let single = e.single();
    for id in &e.selected {
        let Some(item) = e.doc.get(*id) else { continue };
        // A lone line shows its handles instead of a box.
        if single.is_some() && matches!(item.geom, Geom::Line { .. }) {
            continue;
        }
        s = outline(s, screen_rect(item.bounds(), cam), 4.0, 1.25, accent);
    }
    if e.editing.is_some() {
        return s;
    }
    if let Some((_, item)) = single {
        let line = matches!(item.geom, Geom::Line { .. });
        for (h, at) in handles(item) {
            let p = cam.to_screen(at);
            let r = HANDLE / 2.0;
            s = match (h, line) {
                (Handle::Bend, _) => {
                    let d = 4.0;
                    s.fill(ellipse_points([p[0] - d, p[1] - d, p[0] + d, p[1] + d]), accent)
                }
                (_, true) => {
                    let ring = ellipse_points([p[0] - r, p[1] - r, p[0] + r, p[1] + r]);
                    s.fill(ring.clone(), t.sheet).stroke_with(ring, true, 1.5, LineCap::Round, accent)
                }
                _ => s.rounded_rect([p[0] - r, p[1] - r, HANDLE, HANDLE], 2.0, accent).rounded_rect([p[0] - r + 1.5, p[1] - r + 1.5, HANDLE - 3.0, HANDLE - 3.0], 1.0, t.sheet),
            };
        }
        if let Geom::Line { from, to, bend, .. } = &item.geom {
            // A faint guide from the bend dot to the straight line, while it's bent.
            if bend.abs() > 0.5 {
                let mid = cam.to_screen([(from.at[0] + to.at[0]) / 2.0, (from.at[1] + to.at[1]) / 2.0]);
                let m = cam.to_screen(curve_mid(from.at, to.at, *bend));
                s = s.line(mid, m, 1.0, LineCap::Round, accent.alpha(0.35));
            }
        }
    }
    s
}

fn grow(r: [f32; 4], by: f32) -> [f32; 4] {
    [r[0] - by, r[1] - by, r[2] + by, r[3] + by]
}

/// The field for typing into a shape's label or a text item, laid exactly over it.
fn text_field(c: &Session, t: &Tokens) -> Option<El> {
    let e = &c.editor;
    let item = e.doc.get(e.editing?)?;
    let cam = &e.camera;
    let z = cam.zoom;
    let ink = color(item.style.ink, t);
    let field = |size: f32| {
        text_input(&c.text, theme::canvas_text(size * z)).key("canvas-text").label("Text")
            .color(ink).selection_color(t.selection)
            .on_edit(text_edit)
            .on_input_change(|s: &mut State, tx| s.canvas_text_changed(tx))
            .on_submit(|s: &mut State, tx| s.finish_canvas_text(tx))
            .on_input_key(|s: &mut State, ev, tx| {
                if ev.key == Key::Escape {
                    s.finish_canvas_text(tx);
                    return true;
                }
                false
            })
            .on_focus_change(|s: &mut State, focused, tx| {
                if !focused {
                    s.finish_canvas_text(tx);
                }
            })
    };
    match &item.geom {
        Geom::Shape { .. } => {
            let f = screen_rect(item.frame(), cam);
            let w = label_width(item, item.frame()) * z;
            Some(el().pin(Some(f[0]), Some(f[1]), None, None).size(f[2] - f[0], f[3] - f[1]).center()
                .child(field(LABEL_SIZE).w(w.max(24.0)).align(Align::Center).placeholder("Label", t.graphite)))
        }
        Geom::Text { at, size } => {
            let p = cam.to_screen(*at);
            Some(field(item.style.weight.text_size()).pin(Some(p[0]), Some(p[1]), None, None).w((size[0] + 40.0) * z).placeholder("Text", t.graphite))
        }
        _ => None,
    }
}

/// Colour, weight, fill and arrowheads: for what's drawn next, or the selection.
fn style_card(e: &Editor, t: &Tokens) -> El {
    let picked: Vec<&crate::canvas::model::Item> = e.selected.iter().filter_map(|id| e.doc.get(*id)).collect();
    let showing = e.tool != Tool::Select || !picked.is_empty();
    if !showing {
        return el();
    }
    let style = e.shown_style();
    let shapes = matches!(e.tool, Tool::Rect | Tool::Ellipse | Tool::Diamond) || picked.iter().any(|i| i.is_shape());
    let lines = matches!(e.tool, Tool::Line | Tool::Arrow) || picked.iter().any(|i| matches!(i.geom, Geom::Line { .. }));
    let texts = e.tool == Tool::Text || (!picked.is_empty() && picked.iter().all(|i| matches!(i.geom, Geom::Text { .. })));
    let caption = |s: &'static str| text(s).font(theme::UI_SMALL.sz(11.0)).color(t.graphite);

    let mut swatches = col().gap(8.0);
    for chunk in Ink::ALL.chunks(4) {
        let mut r = row().gap(10.0);
        for &ink in chunk {
            let on = style.ink == ink;
            r = r.child(
                el().key(format!("ink-{}", ink.id())).role("radio").label(ink.label()).checked(on).help(ink.label())
                    .size(22.0, 22.0).radius(11.0).center()
                    .border(if on { 2.0 } else { 0.0 }, t.ink.alpha(0.8))
                    .child(el().size(16.0, 16.0).radius(8.0).fill(color(ink, t)))
                    .on_press_tx(move |s: &mut State, tx| s.canvas_ink(ink, tx)),
            );
        }
        swatches = swatches.child(r);
    }

    let seg = |key: String, label: &'static str, on: bool, glyph: El| {
        el().key(key).role("radio").label(label).checked(on).help(label).h(26.0).grow(1.0).radius(6.0).center()
            .fill(if on { t.sheet } else { Color::TRANSPARENT }).border(if on { 1.0 } else { 0.0 }, t.rule)
            .hover_fill(if on { t.sheet } else { t.hover })
            .child(glyph)
    };
    let group = || row().w_full().gap(2.0).padding(2.0).radius(8.0).fill(t.paper);

    let mut weights = group();
    for w in Weight::ALL {
        let on = style.weight == w;
        let (label, glyph) = if texts {
            let label = match w {
                Weight::Thin => "Small",
                Weight::Regular => "Medium",
                Weight::Bold => "Large",
            };
            let size = match w {
                Weight::Thin => 11.0,
                Weight::Regular => 14.0,
                Weight::Bold => 18.0,
            };
            (label, text("A").font(theme::UI_STRONG.sz(size).lh(20.0)).color(if on { t.ink } else { t.graphite }))
        } else {
            let label = match w {
                Weight::Thin => "Thin",
                Weight::Regular => "Regular",
                Weight::Bold => "Bold",
            };
            (label, canvas(Shape::new().line([3.0, 7.0], [21.0, 7.0], w.width(), LineCap::Round, if on { t.ink } else { t.graphite })).size(24.0, 14.0))
        };
        weights = weights.child(seg(format!("weight-{}", w.id()), label, on, glyph).on_press_tx(move |s: &mut State, tx| s.canvas_weight(w, tx)));
    }

    let mut card = col().key("canvas-style").gap(8.0).padding(10.0).w(148.0).radius(10.0).fill(t.sheet).border(1.0, t.rule)
        .shadow(4.0, 14.0, Color::BLACK.alpha(if t.dark { 0.35 } else { 0.08 }))
        .pin(Some(14.0), Some(14.0), None, None)
        .child(caption("Color"))
        .child(swatches)
        .child(caption(if texts { "Size" } else { "Stroke" }))
        .child(weights);

    if shapes {
        let ink = color(style.ink, t);
        let square = |filled: bool| {
            let mut sq = Shape::new();
            if filled {
                sq = sq.rounded_rect([3.0, 2.0, 14.0, 12.0], 2.5, ink.alpha(style.ink.tint(t.dark) * 2.0));
            }
            canvas(sq.stroke_with(vec![[3.0, 2.0], [17.0, 2.0], [17.0, 14.0], [3.0, 14.0]], true, 1.4, LineCap::Round, ink)).size(20.0, 16.0)
        };
        card = card.child(caption("Fill")).child(
            group()
                .child(seg("fill-none".into(), "Outline", !style.fill, square(false)).on_press_tx(|s: &mut State, tx| s.canvas_fill(false, tx)))
                .child(seg("fill-tint".into(), "Filled", style.fill, square(true)).on_press_tx(|s: &mut State, tx| s.canvas_fill(true, tx))),
        );
    }
    if lines {
        let shown = e.shown_arrows();
        let glyph = |a: Arrows, on: bool| {
            let c = if on { t.ink } else { t.graphite };
            let mut g = Shape::new().line([3.0, 8.0], [21.0, 8.0], 1.5, LineCap::Round, c);
            if a != Arrows::None {
                g = g.stroke(vec![[16.5, 4.0], [21.0, 8.0], [16.5, 12.0]], 1.5, c);
            }
            if a == Arrows::Both {
                g = g.stroke(vec![[7.5, 4.0], [3.0, 8.0], [7.5, 12.0]], 1.5, c);
            }
            canvas(g).size(24.0, 16.0)
        };
        let mut r = group();
        for (a, label, key) in [(Arrows::None, "No arrowheads", "arrows-none"), (Arrows::End, "Arrow at the end", "arrows-end"), (Arrows::Both, "Arrows at both ends", "arrows-both")] {
            let on = shown == a;
            r = r.child(seg(key.into(), label, on, glyph(a, on)).on_press_tx(move |s: &mut State, tx| s.canvas_arrows(a, tx)));
        }
        card = card.child(caption("Ends")).child(r);
    }
    if !picked.is_empty() {
        let action = |key: &'static str, label: &'static str, help: &'static str| {
            row().key(key).role("button").label(label).help(help).h(26.0).grow(1.0).radius(6.0).center()
                .border(1.0, t.rule).hover_fill(t.hover)
                .child(text(label).font(theme::UI.sz(11.5)).color(t.ink))
        };
        card = card.child(el().h(1.0).w_full().fill(t.rule)).child(
            row().w_full().gap(6.0)
                .child(action("canvas-duplicate", "Duplicate", "Duplicate  ⌘D").on_press_tx(|s: &mut State, tx| s.canvas_edit(Editor::duplicate_selected, tx)))
                .child(action("canvas-delete", "Delete", "Delete  ⌫").on_press_tx(|s: &mut State, tx| s.canvas_edit(Editor::delete_selected, tx))),
        );
    }
    card
}

fn zoom_control(e: &Editor, t: &Tokens) -> El {
    let button = |key: &'static str, label: &'static str, help: &'static str| {
        el().key(key).role("button").label(help).help(help).size(28.0, 26.0).radius(6.0).center().hover_fill(t.hover)
            .child(text(label).font(theme::UI.sz(15.0).lh(18.0)).color(t.ink))
    };
    let pct = format!("{}%", (e.camera.zoom * 100.0).round() as i32);
    row().key("canvas-zoom").gap(1.0).padding(2.0).radius(8.0).fill(t.sheet).border(1.0, t.rule).center_y()
        .pin(Some(14.0), None, None, Some(14.0))
        .child(button("zoom-out", "−", "Zoom out  ⌘−").on_press(|s: &mut State| s.canvas_zoom(0.8)))
        .child(
            el().key("zoom-fit").role("button").label("Show everything").help("Show everything  ⌘0").h(26.0).w(52.0).radius(6.0).center()
                .hover_fill(t.hover)
                .child(text(pct).font(theme::UI.sz(12.0)).color(t.graphite))
                .on_press(|s: &mut State| s.canvas_fit()),
        )
        .child(button("zoom-in", "+", "Zoom in  ⌘+").on_press(|s: &mut State| s.canvas_zoom(1.25)))
}

/// One line of help for what the pointer will do now.
fn hint(e: &Editor, t: &Tokens) -> El {
    let line = if e.editing.is_some() {
        "Type · Return for a new line · Esc or click away to finish"
    } else if let Some((_, item)) = e.single() {
        match item.geom {
            Geom::Line { .. } => "Drag an end onto a shape to connect it · Drag the middle dot to curve the line",
            Geom::Shape { .. } => "Drag a corner to resize · Double-click or press Return to write a label · ⌫ to delete",
            Geom::Text { .. } => "Double-click or press Return to edit · Drag to move",
            Geom::Pen { .. } => "Drag to move · Drag a corner to resize",
        }
    } else if e.selected.len() > 1 {
        "Drag to move them together · ⌘D to duplicate · ⌫ to delete"
    } else {
        e.tool.hint()
    };
    row().key("canvas-hint").pin(Some(0.0), None, Some(0.0), Some(16.0)).center()
        .child(text(line).font(theme::UI_SMALL).color(t.graphite).px(10.0).py(4.0).radius(6.0).fill(t.sheet.alpha(0.85)))
}

fn empty_hint(t: &Tokens) -> El {
    col().key("canvas-empty").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().gap(6.0)
        .child(text("An empty canvas").font(theme::READ_BODY.sz(20.0).lh(28.0)).color(t.graphite))
        .child(text("Pick a tool above, or press R for a box, A for an arrow, P for the pen").font(theme::UI).color(t.graphite.alpha(0.8)))
}

/// Each tool's picture, drawn so it stays crisp.
pub fn tool_icon(tool: Tool, c: Color) -> El {
    let w = 1.5;
    let s = Shape::new();
    let s = match tool {
        Tool::Select => s.stroke_with(vec![[5.0, 2.5], [5.0, 15.0], [8.3, 11.9], [10.5, 16.6], [12.6, 15.7], [10.4, 11.1], [14.8, 11.1]], true, 1.4, LineCap::Round, c),
        Tool::Pen => s.stroke_svg("M3 14.5 C5 9.5 6.8 6.2 8.4 7.4 C10 8.6 7.6 12.8 9.6 13.4 C11.6 14 13 8.5 15.2 4", w, LineCap::Round, c),
        Tool::Line => s.line([3.5, 14.5], [14.5, 3.5], w, LineCap::Round, c),
        Tool::Arrow => s.line([3.5, 14.5], [14.5, 3.5], w, LineCap::Round, c).stroke(vec![[8.5, 3.5], [14.5, 3.5], [14.5, 9.5]], w, c),
        Tool::Rect => s.stroke_with(vec![[2.5, 4.5], [15.5, 4.5], [15.5, 13.5], [2.5, 13.5]], true, w, LineCap::Round, c),
        Tool::Ellipse => s.stroke_with(ellipse_points([2.0, 4.0, 16.0, 14.0]), true, w, LineCap::Round, c),
        Tool::Diamond => s.stroke_with(diamond_points([2.5, 2.5, 15.5, 15.5]), true, w, LineCap::Round, c),
        Tool::Text => s.line([4.0, 4.0], [14.0, 4.0], 1.7, LineCap::Round, c).line([9.0, 4.0], [9.0, 15.0], 1.7, LineCap::Round, c),
    };
    canvas(s).size(18.0, 18.0)
}

fn undo_glyph(redo: bool, c: Color) -> Shape {
    let flip = |p: Pt| if redo { [18.0 - p[0], p[1]] } else { p };
    let mut arc: Vec<Pt> = vec![[3.5, 8.0], [11.0, 8.0]];
    for i in 0..=12 {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 / 12.0 * std::f32::consts::PI;
        arc.push([11.0 + 3.8 * a.cos(), 11.8 + 3.8 * a.sin()]);
    }
    arc.push([8.5, 15.6]);
    Shape::new()
        .stroke(arc.into_iter().map(flip).collect::<Vec<_>>(), 1.5, c)
        .stroke(vec![flip([6.8, 4.7]), flip([3.5, 8.0]), flip([6.8, 11.3])], 1.5, c)
}

// ----- outside the editor -----

/// A canvas picked in the list: the drawing on its own page.
pub fn page(s: &State, t: &Tokens, room: Option<[f32; 2]>) -> El {
    let [w, h] = room.unwrap_or([800.0, 600.0]);
    let body = match s.open_drawing() {
        Some(doc) if !doc.is_empty() => col().gap(14.0).items_center()
            .child(drawing::picture(&doc, t, (w - 96.0).max(80.0), (h - 120.0).max(80.0)))
            .child(text("Double-click to draw  ·  ⌘E").font(theme::UI_SMALL).color(t.graphite)),
        _ => col().gap(10.0).items_center()
            .child(text("An empty canvas").font(theme::READ_BODY.sz(20.0).lh(28.0)).color(t.ink))
            .child(text("Boxes, arrows, scribbles and words, for thinking things through.").font(theme::UI).color(t.graphite))
            .child(
                row().key("canvas-start").role("button").label("Start drawing").mt(6.0).h(30.0).px(14.0).radius(7.0).center_y()
                    .fill(t.ink).hover_fill(t.ink.alpha(0.88))
                    .child(text("Start drawing").font(theme::UI_STRONG.sz(12.5)).color(t.sheet))
                    .on_press_tx(|s: &mut State, tx| s.edit_open_canvas(tx)),
            ),
    };
    col().key("canvas-page").w_full().grow(1.0).min_h(0.0).center()
        .child(body)
        .on_double_press_tx(|s: &mut State, tx| s.edit_open_canvas(tx))
}

/// A canvas embedded in a note (`![Name](Name.canvas.svg)` on its own): the drawing as a
/// figure. Double-click it, or its Edit button, to draw.
pub fn embed(s: &State, alt: &str, target: &str, t: &Tokens) -> El {
    let max_w = if s.page_w > 0.0 { s.page_w } else { theme::MEASURE };
    let name = if alt.trim().is_empty() { crate::store::name_parts(std::path::Path::new(&crate::canvases::percent_decode(target))).0 } else { alt.trim().to_string() };
    let open = target.to_string();
    let frame = || col().w_full().radius(10.0).border(1.0, t.rule).items_center().hover_group();
    let edit = {
        let open = open.clone();
        row().key("embed-edit").role("button").label("Edit canvas").help(format!("Edit “{name}”")).h(24.0).px(9.0).gap(5.0).radius(6.0).center_y()
            .fill(t.sheet).border(1.0, t.rule).hover_fill(t.paper)
            .pin(None, Some(8.0), Some(8.0), None)
            .group_opacity(0.0, 1.0)
            .child(canvas(Shape::new().stroke_svg("M2 10 L2.6 7.6 L8.4 1.8 L10.2 3.6 L4.4 9.4 Z", 1.2, LineCap::Round, t.ink)).size(12.0, 12.0))
            .child(text("Edit").font(theme::UI.sz(12.0)).color(t.ink))
            .on_press_tx(move |s: &mut State, tx| s.edit_embed(&open, tx))
    };
    let edit = if s.sticky { el() } else { edit };
    let body = match s.embedded(target) {
        Some(doc) if !doc.is_empty() => frame().py(12.0).child(drawing::picture(&doc, t, max_w - 24.0, 620.0)),
        Some(_) => frame().h(120.0).justify_center().gap(4.0)
            .child(text(name.clone()).font(theme::UI_STRONG).color(t.ink))
            .child(text("Empty canvas · double-click to draw").font(theme::UI_SMALL).color(t.graphite)),
        None => {
            return frame().h(72.0).justify_center()
                .child(text(format!("Canvas not found: {name}")).font(theme::UI_SMALL).color(t.graphite));
        }
    };
    body.child(edit)
}
