//! Drawing a canvas on screen: one painter for the editor sheet, a canvas page and a canvas
//! embedded in a note, so they always look the same. Strokes and fills go into one [`Shape`];
//! labels and text are text elements placed over it.

use rune::shape::Path as Outline;
use rune::{Align, Color, El, LineCap, Shape, canvas, el, text};

use crate::canvas::Doc;
use crate::canvas::edit::Camera;
use crate::canvas::file::label_width;
use crate::canvas::model::{Arrows, Form, Geom, Ink, Item, LABEL_SIZE, Pt, Rect, arrow_head, curve, diamond_points, ellipse_points};
use crate::theme::{self, Tokens};

/// A palette colour on this page.
pub fn color(ink: Ink, t: &Tokens) -> Color {
    rune::color::hex(ink.hex(t.dark)).unwrap_or(t.ink)
}

fn tint(ink: Ink, t: &Tokens) -> Color {
    color(ink, t).alpha(ink.tint(t.dark))
}

/// The drawing seen through `cam`: its strokes and fills, and its text as elements placed in
/// the same space. The text of item `hide` is left out (it's being typed over).
pub fn paint(doc: &Doc, cam: &Camera, t: &Tokens, hide: Option<u32>) -> (Shape, Vec<El>) {
    let mut shape = Shape::new();
    let mut words = Vec::new();
    for item in &doc.items {
        shape = paint_item(shape, item, cam, t);
        if Some(item.id) != hide
            && let Some(w) = words_of(item, cam, t)
        {
            words.push(w);
        }
    }
    (shape, words)
}

fn paint_item(shape: Shape, item: &Item, cam: &Camera, t: &Tokens) -> Shape {
    let z = cam.zoom;
    let ink = color(item.style.ink, t);
    let width = (item.style.weight.width() * z).max(0.75);
    let sp = |p: Pt| cam.to_screen(p);
    match &item.geom {
        Geom::Shape { form, .. } => {
            let f = screen_rect(item.frame(), cam);
            let outline = match form {
                Form::Rect => rounded(f, (6.0 * z).min((f[2] - f[0]) / 4.0).min((f[3] - f[1]) / 4.0)),
                Form::Ellipse => Outline::new().polygon(ellipse_points(f)),
                Form::Diamond => Outline::new().polygon(diamond_points(f)),
            };
            let shape = if item.style.fill { shape.fill_path(&outline, tint(item.style.ink, t)) } else { shape };
            shape.stroke_path(&outline, width, LineCap::Round, ink)
        }
        Geom::Line { from, to, bend, arrows } => {
            let pts: Vec<Pt> = curve(from.at, to.at, *bend).into_iter().map(sp).collect();
            let mut shape = shape.stroke(pts.clone(), width, ink);
            let n = pts.len();
            if n >= 2 && *arrows != Arrows::None {
                shape = shape.stroke(arrow_head(pts[n - 2], pts[n - 1], width).to_vec(), width, ink);
            }
            if n >= 2 && *arrows == Arrows::Both {
                shape = shape.stroke(arrow_head(pts[1], pts[0], width).to_vec(), width, ink);
            }
            shape
        }
        Geom::Pen { points } => {
            if points.len() == 1 {
                let c = sp(points[0]);
                let r = width / 2.0;
                return shape.fill(ellipse_points([c[0] - r, c[1] - r, c[0] + r, c[1] + r]), ink);
            }
            shape.stroke(points.iter().map(|p| sp(*p)).collect::<Vec<_>>(), width, ink)
        }
        Geom::Text { .. } => shape,
    }
}

/// A shape's label or a text item, placed and sized for `cam`.
fn words_of(item: &Item, cam: &Camera, t: &Tokens) -> Option<El> {
    if item.text.trim().is_empty() {
        return None;
    }
    let z = cam.zoom;
    let ink = color(item.style.ink, t);
    match &item.geom {
        Geom::Shape { .. } => {
            let f = screen_rect(item.frame(), cam);
            let w = label_width(item, item.frame()) * z;
            Some(
                el().pin(Some(f[0]), Some(f[1]), None, None).size(f[2] - f[0], f[3] - f[1]).center()
                    .child(text(item.text.trim().to_string()).font(theme::canvas_text(LABEL_SIZE * z)).color(ink).wrap().align(Align::Center).max_w(w.max(1.0))),
            )
        }
        Geom::Text { at, .. } => {
            let p = cam.to_screen(*at);
            Some(text(item.text.clone()).font(theme::canvas_text(item.style.weight.text_size() * z)).color(ink).pin(Some(p[0]), Some(p[1]), None, None))
        }
        _ => None,
    }
}

/// A rectangle with rounded corners, as an outline.
fn rounded(f: Rect, r: f32) -> Outline {
    let r = r.max(0.0);
    Outline::new()
        .move_to([f[0] + r, f[1]])
        .line_to([f[2] - r, f[1]])
        .quad_to([f[2], f[1]], [f[2], f[1] + r])
        .line_to([f[2], f[3] - r])
        .quad_to([f[2], f[3]], [f[2] - r, f[3]])
        .line_to([f[0] + r, f[3]])
        .quad_to([f[0], f[3]], [f[0], f[3] - r])
        .line_to([f[0], f[1] + r])
        .quad_to([f[0], f[1]], [f[0] + r, f[1]])
        .close()
}

pub fn screen_rect(r: Rect, cam: &Camera) -> Rect {
    let a = cam.to_screen([r[0], r[1]]);
    let b = cam.to_screen([r[2], r[3]]);
    [a[0], a[1], b[0], b[1]]
}

/// A finished drawing at most `max_w` × `max_h` points (never larger than actual size), as a
/// still picture for a page: an embed in a note, or the canvas page itself.
pub fn picture(doc: &Doc, t: &Tokens, max_w: f32, max_h: f32) -> El {
    let margin = 12.0;
    let b = doc.bounds().unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let (bw, bh) = (b[2] - b[0] + margin * 2.0, b[3] - b[1] + margin * 2.0);
    let k = (max_w / bw).min(max_h / bh).clamp(0.05, 1.0);
    let cam = Camera { zoom: k, pan: [(margin - b[0]) * k, (margin - b[1]) * k] };
    let (w, h) = ((bw * k).round(), (bh * k).round());
    let (shape, words) = paint(doc, &cam, t, None);
    let mut out = el().size(w, h).child(canvas(shape).size(w, h).pin(Some(0.0), Some(0.0), None, None));
    for word in words {
        out = out.child(word);
    }
    out
}

/// A faint dot grid for the editor's board, `size` points, moving with the camera.
pub fn grid(size: [f32; 2], cam: &Camera, t: &Tokens) -> Shape {
    let mut step = 24.0 * cam.zoom;
    while step < 12.0 {
        step *= 2.0;
    }
    let ox = cam.pan[0].rem_euclid(step);
    let oy = cam.pan[1].rem_euclid(step);
    let d = 1.0;
    let mut tris: Vec<Pt> = Vec::new();
    let mut y = oy;
    while y < size[1] {
        let mut x = ox;
        while x < size[0] {
            let (a, b, c, e) = ([x - d, y - d], [x + d, y - d], [x + d, y + d], [x - d, y + d]);
            tris.extend_from_slice(&[a, b, c, a, c, e]);
            x += step;
        }
        y += step;
    }
    let dot = if t.dark { t.graphite.alpha(0.28) } else { t.graphite.alpha(0.3) };
    Shape::new().triangles(tris, vec![dot])
}
