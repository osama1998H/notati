//! What a canvas holds: boxes, lines and arrows, pen strokes and text on an open board, in
//! world points. Colours are names from a small palette, so a drawing follows light and dark.

pub type Pt = [f32; 2];

/// Breathing room between an arrow's tip and the shape it points at.
pub const GAP: f32 = 6.0;
/// Font size of a label inside a box.
pub const LABEL_SIZE: f32 = 16.0;
/// Space kept between a label and its box's edge.
pub const LABEL_PAD: f32 = 10.0;

/// The palette. `Ink` and `Graphite` are the app's own ink and pencil.
#[allow(clippy::enum_variant_names)] // `Ink::Ink` is the app's ink colour, by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Ink {
    #[default]
    Ink,
    Graphite,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
}

impl Ink {
    pub const ALL: [Ink; 8] = [Ink::Ink, Ink::Graphite, Ink::Red, Ink::Orange, Ink::Yellow, Ink::Green, Ink::Blue, Ink::Purple];

    pub fn id(self) -> &'static str {
        match self {
            Ink::Ink => "ink",
            Ink::Graphite => "graphite",
            Ink::Red => "red",
            Ink::Orange => "orange",
            Ink::Yellow => "yellow",
            Ink::Green => "green",
            Ink::Blue => "blue",
            Ink::Purple => "purple",
        }
    }

    pub fn from_id(id: &str) -> Option<Ink> {
        Ink::ALL.into_iter().find(|i| i.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Ink::Ink => "Ink",
            Ink::Graphite => "Pencil",
            Ink::Red => "Red",
            Ink::Orange => "Orange",
            Ink::Yellow => "Yellow",
            Ink::Green => "Green",
            Ink::Blue => "Blue",
            Ink::Purple => "Purple",
        }
    }

    /// The colour on a light page, and on a dark one. Ink and pencil match the app's theme.
    pub fn hex(self, dark: bool) -> &'static str {
        match (self, dark) {
            (Ink::Ink, false) => "#1F2A3A",
            (Ink::Ink, true) => "#E4E7EB",
            (Ink::Graphite, false) => "#6B7480",
            (Ink::Graphite, true) => "#8B94A0",
            (Ink::Red, false) => "#D0453B",
            (Ink::Red, true) => "#F07A70",
            (Ink::Orange, false) => "#DB7A1F",
            (Ink::Orange, true) => "#F2A35A",
            (Ink::Yellow, false) => "#C9A40A",
            (Ink::Yellow, true) => "#E3C54A",
            (Ink::Green, false) => "#2E9466",
            (Ink::Green, true) => "#5CC793",
            (Ink::Blue, false) => "#2F6CCB",
            (Ink::Blue, true) => "#72A4EE",
            (Ink::Purple, false) => "#7E4FC4",
            (Ink::Purple, true) => "#AE8BEF",
        }
    }

    /// How strongly a filled shape is tinted with this colour.
    pub fn tint(self, dark: bool) -> f32 {
        match (self, dark) {
            (Ink::Yellow, false) => 0.32,
            (Ink::Yellow, true) => 0.3,
            (_, false) => 0.12,
            (_, true) => 0.2,
        }
    }
}

/// Stroke thickness, or for text its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Weight {
    Thin,
    #[default]
    Regular,
    Bold,
}

impl Weight {
    pub const ALL: [Weight; 3] = [Weight::Thin, Weight::Regular, Weight::Bold];

    pub fn id(self) -> &'static str {
        match self {
            Weight::Thin => "thin",
            Weight::Regular => "regular",
            Weight::Bold => "bold",
        }
    }

    pub fn from_id(id: &str) -> Option<Weight> {
        Weight::ALL.into_iter().find(|w| w.id() == id)
    }

    /// Stroke width in points.
    pub fn width(self) -> f32 {
        match self {
            Weight::Thin => 1.5,
            Weight::Regular => 2.5,
            Weight::Bold => 4.5,
        }
    }

    /// Font size of a text item in points.
    pub fn text_size(self) -> f32 {
        match self {
            Weight::Thin => 16.0,
            Weight::Regular => 22.0,
            Weight::Bold => 34.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Style {
    pub ink: Ink,
    pub weight: Weight,
    /// Closed shapes: tinted with their colour inside.
    pub fill: bool,
}

/// A closed outline that can hold a label and catch arrows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    Rect,
    Ellipse,
    Diamond,
}

impl Form {
    pub fn id(self) -> &'static str {
        match self {
            Form::Rect => "rect",
            Form::Ellipse => "ellipse",
            Form::Diamond => "diamond",
        }
    }
}

/// Arrowheads on a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Arrows {
    #[default]
    None,
    End,
    Both,
}

/// One end of a line: where it is, and the shape it is attached to (it follows that shape).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct End {
    pub at: Pt,
    pub bind: Option<u32>,
}

impl End {
    pub fn free(at: Pt) -> End {
        End { at, bind: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Geom {
    /// `a` is the top-left corner, `b` the bottom-right.
    Shape { form: Form, a: Pt, b: Pt },
    /// A straight line, or a curve when `bend` (how far its middle sits off the straight line,
    /// to the left of `from` → `to`) is not zero.
    Line { from: End, to: End, bend: f32, arrows: Arrows },
    Pen { points: Vec<Pt> },
    /// `at` is the top-left; `size` is the text's measured size.
    Text { at: Pt, size: [f32; 2] },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: u32,
    pub geom: Geom,
    pub style: Style,
    /// A text item's text, or a shape's label.
    pub text: String,
}

/// `[left, top, right, bottom]`.
pub type Rect = [f32; 4];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doc {
    pub items: Vec<Item>,
    next: u32,
}

impl Doc {
    pub fn new() -> Doc {
        Doc::default()
    }

    /// Adds an item on top of the others; returns its id.
    pub fn add(&mut self, geom: Geom, style: Style, text: impl Into<String>) -> u32 {
        let id = self.next_id();
        self.items.push(Item { id, geom, style, text: text.into() });
        id
    }

    /// An item read from a file, keeping its id.
    pub fn push(&mut self, item: Item) {
        self.next = self.next.max(item.id);
        self.items.push(item);
    }

    fn next_id(&mut self) -> u32 {
        self.next = self.next.max(self.items.iter().map(|i| i.id).max().unwrap_or(0)) + 1;
        self.next
    }

    pub fn get(&self, id: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Removes `ids`; lines attached to them stay where they are, unattached.
    pub fn remove(&mut self, ids: &[u32]) {
        self.items.retain(|i| !ids.contains(&i.id));
        for item in &mut self.items {
            if let Geom::Line { from, to, .. } = &mut item.geom {
                for end in [from, to] {
                    if end.bind.is_some_and(|b| ids.contains(&b)) {
                        end.bind = None;
                    }
                }
            }
        }
    }

    /// Copies of `ids` (in drawing order), shifted by `by`, on top. Lines keep attachments only
    /// to shapes copied with them. Returns the new ids.
    pub fn duplicate(&mut self, ids: &[u32], by: Pt) -> Vec<u32> {
        let picked: Vec<Item> = self.items.iter().filter(|i| ids.contains(&i.id)).cloned().collect();
        let mut map = Vec::new();
        for item in &picked {
            let id = self.next_id();
            map.push((item.id, id));
        }
        let new_id = |old: u32| map.iter().find(|m| m.0 == old).map(|m| m.1);
        let mut out = Vec::new();
        for mut item in picked {
            item.id = new_id(item.id).unwrap_or(item.id);
            item.translate(by);
            if let Geom::Line { from, to, .. } = &mut item.geom {
                from.bind = from.bind.and_then(new_id);
                to.bind = to.bind.and_then(new_id);
            }
            out.push(item.id);
            self.items.push(item);
        }
        self.resolve();
        out
    }

    /// Moves `ids` by `d`. A line end attached to a shape that isn't moving lets go.
    pub fn translate(&mut self, ids: &[u32], d: Pt) {
        for item in self.items.iter_mut().filter(|i| ids.contains(&i.id)) {
            item.translate(d);
            if let Geom::Line { from, to, .. } = &mut item.geom {
                for end in [from, to] {
                    if end.bind.is_some_and(|b| !ids.contains(&b)) {
                        end.bind = None;
                    }
                }
            }
        }
        self.resolve();
    }

    /// Brings attached line ends to the edges of their shapes, after anything moved.
    pub fn resolve(&mut self) {
        for i in 0..self.items.len() {
            let Geom::Line { from, to, bend, .. } = self.items[i].geom.clone() else { continue };
            let (mut from, mut to) = (from, to);
            // Each end aims at the other end's shape centre (or the other end), or along the
            // curve when it bends.
            let target = |end: &End, doc: &Doc| end.bind.and_then(|b| doc.get(b)).filter(|s| s.bindable()).map(|s| s.center()).unwrap_or(end.at);
            let (ta, tb) = (target(&from, self), target(&to, self));
            let ctrl = control(ta, tb, bend);
            let aim_from = if bend.abs() > 0.5 { ctrl } else { tb };
            let aim_to = if bend.abs() > 0.5 { ctrl } else { ta };
            if let Some(s) = from.bind.and_then(|b| self.get(b)).filter(|s| s.bindable()) {
                from.at = s.edge_toward(aim_from);
            } else {
                from.bind = None;
            }
            if let Some(s) = to.bind.and_then(|b| self.get(b)).filter(|s| s.bindable()) {
                to.at = s.edge_toward(aim_to);
            } else {
                to.bind = None;
            }
            if let Geom::Line { from: f, to: t, .. } = &mut self.items[i].geom {
                *f = from;
                *t = to;
            }
        }
    }

    /// The topmost item at `p`, within `tol` world points. Outlines, lines and filled shapes win
    /// over the empty inside of an unfilled shape, and of those the smallest wins, so a box drawn
    /// inside a big frame stays easy to pick.
    pub fn hit(&self, p: Pt, tol: f32) -> Option<u32> {
        if let Some(i) = self.items.iter().rev().find(|i| i.hits(p, tol, false)) {
            return Some(i.id);
        }
        // Inside empty shapes: the smallest one around the point.
        let area = |i: &Item| {
            let f = i.frame();
            (f[2] - f[0]) * (f[3] - f[1])
        };
        self.items.iter().rev().filter(|i| i.hits(p, tol, true)).min_by(|a, b| area(a).total_cmp(&area(b))).map(|i| i.id)
    }

    /// The topmost shape or text at `p` a line end can attach to (never `except`).
    pub fn bind_target(&self, p: Pt, except: Option<u32>) -> Option<u32> {
        self.items.iter().rev()
            .filter(|i| i.bindable() && Some(i.id) != except)
            .find(|i| i.hits(p, 4.0, true))
            .map(|i| i.id)
    }

    /// Items lying wholly inside `r`.
    pub fn inside(&self, r: Rect) -> Vec<u32> {
        let r = norm(r);
        self.items.iter()
            .filter(|i| {
                let b = i.bounds();
                b[0] >= r[0] && b[1] >= r[1] && b[2] <= r[2] && b[3] <= r[3]
            })
            .map(|i| i.id)
            .collect()
    }

    /// Everything drawn, stroke widths included.
    pub fn bounds(&self) -> Option<Rect> {
        self.items.iter().map(Item::bounds).reduce(union)
    }

    /// Moves `ids` to the top (`front`) or the bottom of the drawing, keeping their order.
    pub fn restack(&mut self, ids: &[u32], front: bool) {
        let (mut picked, mut rest): (Vec<Item>, Vec<Item>) = std::mem::take(&mut self.items).into_iter().partition(|i| ids.contains(&i.id));
        if front {
            rest.append(&mut picked);
            self.items = rest;
        } else {
            picked.append(&mut rest);
            self.items = picked;
        }
    }

    /// Text for search and the sidebar: every label and text item, in drawing order.
    pub fn words(&self) -> String {
        self.items.iter().map(|i| i.text.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
    }
}

impl Item {
    /// Shapes and text catch arrows.
    pub fn bindable(&self) -> bool {
        matches!(self.geom, Geom::Shape { .. } | Geom::Text { .. })
    }

    pub fn is_shape(&self) -> bool {
        matches!(self.geom, Geom::Shape { .. })
    }

    pub fn translate(&mut self, d: Pt) {
        let mv = |p: &mut Pt| *p = add(*p, d);
        match &mut self.geom {
            Geom::Shape { a, b, .. } => {
                mv(a);
                mv(b);
            }
            Geom::Line { from, to, .. } => {
                mv(&mut from.at);
                mv(&mut to.at);
            }
            Geom::Pen { points } => points.iter_mut().for_each(mv),
            Geom::Text { at, .. } => mv(at),
        }
    }

    /// The box the item's geometry spans (no stroke width): `[left, top, right, bottom]`.
    pub fn frame(&self) -> Rect {
        match &self.geom {
            Geom::Shape { a, b, .. } => norm([a[0], a[1], b[0], b[1]]),
            Geom::Line { from, to, bend, .. } => points_rect(&curve(from.at, to.at, *bend)),
            Geom::Pen { points } => points_rect(points),
            Geom::Text { at, size } => [at[0], at[1], at[0] + size[0], at[1] + size[1]],
        }
    }

    /// [`Self::frame`] grown by half the stroke, and for lines by their arrowheads.
    pub fn bounds(&self) -> Rect {
        let f = self.frame();
        let grow = match self.geom {
            Geom::Text { .. } => 0.0,
            Geom::Line { arrows, .. } if arrows != Arrows::None => head_len(self.style.weight.width()),
            _ => self.style.weight.width() / 2.0,
        };
        [f[0] - grow, f[1] - grow, f[2] + grow, f[3] + grow]
    }

    pub fn center(&self) -> Pt {
        let f = self.frame();
        [(f[0] + f[2]) / 2.0, (f[1] + f[3]) / 2.0]
    }

    /// Whether `p` is on this item, `tol` world points around it. `inside` counts the empty
    /// middle of an unfilled shape too.
    pub fn hits(&self, p: Pt, tol: f32, inside: bool) -> bool {
        let half = self.style.weight.width() / 2.0;
        match &self.geom {
            Geom::Shape { form, .. } => {
                let f = self.frame();
                let outer = in_form(*form, f, p, tol + half);
                if inside || self.style.fill || !self.text.trim().is_empty() {
                    return outer;
                }
                outer && !in_form(*form, f, p, -(tol + half))
            }
            Geom::Line { from, to, bend, .. } => near_polyline(&curve(from.at, to.at, *bend), p, tol + half),
            Geom::Pen { points } => near_polyline(points, p, tol + half),
            Geom::Text { .. } => {
                let f = self.frame();
                p[0] >= f[0] - tol && p[0] <= f[2] + tol && p[1] >= f[1] - tol && p[1] <= f[3] + tol
            }
        }
    }

    /// Where a line aimed at `toward` meets this shape's edge, [`GAP`] outside it.
    pub fn edge_toward(&self, toward: Pt) -> Pt {
        let f = self.frame();
        let c = [(f[0] + f[2]) / 2.0, (f[1] + f[3]) / 2.0];
        let (hw, hh) = (((f[2] - f[0]) / 2.0).max(1.0), ((f[3] - f[1]) / 2.0).max(1.0));
        let d = sub(toward, c);
        let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if len < 0.01 {
            return c;
        }
        let (ax, ay) = (d[0].abs(), d[1].abs());
        let t = match &self.geom {
            Geom::Shape { form: Form::Ellipse, .. } => 1.0 / ((d[0] / hw).powi(2) + (d[1] / hh).powi(2)).sqrt(),
            Geom::Shape { form: Form::Diamond, .. } => 1.0 / (ax / hw + ay / hh),
            _ => 1.0 / (ax / hw).max(ay / hh),
        };
        let edge = add(c, scale(d, t));
        // Never past the point aimed at (an end dropped inside its own shape stays put).
        let gap = GAP.min((len * (1.0 - t)).max(0.0));
        add(edge, scale(d, gap / len))
    }

    /// Fits a shape or pen stroke into the box from `a` to `b` (corners in any order).
    pub fn set_frame(&mut self, from: Rect, a: Pt, b: Pt) {
        let to = norm([a[0], a[1], b[0], b[1]]);
        match &mut self.geom {
            Geom::Shape { a: sa, b: sb, .. } => {
                *sa = [to[0], to[1]];
                *sb = [to[2], to[3]];
            }
            Geom::Pen { points } => {
                let (fw, fh) = ((from[2] - from[0]).max(0.01), (from[3] - from[1]).max(0.01));
                for p in points.iter_mut() {
                    *p = [to[0] + (p[0] - from[0]) / fw * (to[2] - to[0]), to[1] + (p[1] - from[1]) / fh * (to[3] - to[1])];
                }
            }
            _ => {}
        }
    }
}

/// Inside `form` filling `f`, grown by `grow` (shrunk when negative).
fn in_form(form: Form, f: Rect, p: Pt, grow: f32) -> bool {
    let (cx, cy) = ((f[0] + f[2]) / 2.0, (f[1] + f[3]) / 2.0);
    let (hw, hh) = ((f[2] - f[0]) / 2.0 + grow, (f[3] - f[1]) / 2.0 + grow);
    if hw <= 0.0 || hh <= 0.0 {
        return false;
    }
    let (dx, dy) = ((p[0] - cx).abs(), (p[1] - cy).abs());
    match form {
        Form::Rect => dx <= hw && dy <= hh,
        Form::Ellipse => (dx / hw).powi(2) + (dy / hh).powi(2) <= 1.0,
        Form::Diamond => dx / hw + dy / hh <= 1.0,
    }
}

/// The quadratic control point that puts the curve's middle `bend` off the chord.
pub fn control(a: Pt, b: Pt, bend: f32) -> Pt {
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    add(mid, scale(normal(a, b), 2.0 * bend))
}

/// The point halfway along a line's curve (its bend handle).
pub fn curve_mid(a: Pt, b: Pt, bend: f32) -> Pt {
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    add(mid, scale(normal(a, b), bend))
}

/// The bend that puts a line's middle at `p`.
pub fn bend_through(a: Pt, b: Pt, p: Pt) -> f32 {
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let n = normal(a, b);
    let d = sub(p, mid);
    let bend = d[0] * n[0] + d[1] * n[1];
    // Close to straight snaps straight.
    if bend.abs() < 4.0 { 0.0 } else { bend }
}

/// The line as points: two for a straight one, a flattened curve for a bent one.
pub fn curve(a: Pt, b: Pt, bend: f32) -> Vec<Pt> {
    if bend.abs() < 0.5 {
        return vec![a, b];
    }
    let c = control(a, b, bend);
    let n = 32;
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            [u * u * a[0] + 2.0 * u * t * c[0] + t * t * b[0], u * u * a[1] + 2.0 * u * t * c[1] + t * t * b[1]]
        })
        .collect()
}

/// Length of an arrowhead's sides for a stroke `width` wide.
pub fn head_len(width: f32) -> f32 {
    9.0 + width * 2.2
}

/// The two short strokes of an arrowhead at `tip`, coming from `from`.
pub fn arrow_head(from: Pt, tip: Pt, width: f32) -> [Pt; 3] {
    let d = sub(tip, from);
    let len = (d[0] * d[0] + d[1] * d[1]).sqrt().max(0.01);
    let u = [d[0] / len, d[1] / len];
    let l = head_len(width);
    let (s, c) = (0.45f32.sin(), 0.45f32.cos());
    let back = |sign: f32| [tip[0] - l * (u[0] * c - sign * u[1] * s), tip[1] - l * (u[1] * c + sign * u[0] * s)];
    [back(1.0), tip, back(-1.0)]
}

/// An ellipse filling `f`, as a closed ring of points.
pub fn ellipse_points(f: Rect) -> Vec<Pt> {
    let (cx, cy) = ((f[0] + f[2]) / 2.0, (f[1] + f[3]) / 2.0);
    let (rx, ry) = ((f[2] - f[0]) / 2.0, (f[3] - f[1]) / 2.0);
    let n = ((rx + ry) / 2.0).clamp(24.0, 120.0) as usize;
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            [cx + rx * a.cos(), cy + ry * a.sin()]
        })
        .collect()
}

pub fn diamond_points(f: Rect) -> Vec<Pt> {
    let (cx, cy) = ((f[0] + f[2]) / 2.0, (f[1] + f[3]) / 2.0);
    vec![[cx, f[1]], [f[2], cy], [cx, f[3]], [f[0], cy]]
}

/// A pen stroke with jitter taken out: points within `tol` of a straighter path dropped
/// (Douglas–Peucker), then corners softened, both ends kept.
pub fn smooth(points: &[Pt], tol: f32) -> Vec<Pt> {
    let kept = simplify(points, tol);
    if kept.len() < 3 {
        return kept;
    }
    // One pass of Chaikin's corner cutting.
    let mut out = vec![kept[0]];
    for w in kept.windows(2) {
        let (p, q) = (w[0], w[1]);
        out.push([0.75 * p[0] + 0.25 * q[0], 0.75 * p[1] + 0.25 * q[1]]);
        out.push([0.25 * p[0] + 0.75 * q[0], 0.25 * p[1] + 0.75 * q[1]]);
    }
    out.push(kept[kept.len() - 1]);
    out
}

/// The fewest of `points` that stay within `tol` of the line through all of them.
pub fn simplify(points: &[Pt], tol: f32) -> Vec<Pt> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0, points.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (mut far, mut at) = (0.0, a);
        for i in a + 1..b {
            let d = seg_dist(points[a], points[b], points[i]);
            if d > far {
                far = d;
                at = i;
            }
        }
        if far > tol {
            keep[at] = true;
            stack.push((a, at));
            stack.push((at, b));
        }
    }
    points.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

fn near_polyline(points: &[Pt], p: Pt, tol: f32) -> bool {
    match points {
        [] => false,
        [only] => dist(*only, p) <= tol,
        _ => points.windows(2).any(|w| seg_dist(w[0], w[1], p) <= tol),
    }
}

fn seg_dist(a: Pt, b: Pt, p: Pt) -> f32 {
    let ab = sub(b, a);
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    if len2 < 1e-6 {
        return dist(a, p);
    }
    let t = (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len2).clamp(0.0, 1.0);
    dist(add(a, scale(ab, t)), p)
}

/// The unit normal to the left of `a` → `b`.
fn normal(a: Pt, b: Pt) -> Pt {
    let d = sub(b, a);
    let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
    if len < 1e-4 { [0.0, -1.0] } else { [d[1] / len, -d[0] / len] }
}

pub fn points_rect(points: &[Pt]) -> Rect {
    let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for p in points {
        r = [r[0].min(p[0]), r[1].min(p[1]), r[2].max(p[0]), r[3].max(p[1])];
    }
    if points.is_empty() { [0.0; 4] } else { r }
}

pub fn union(a: Rect, b: Rect) -> Rect {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// `r` with left ≤ right and top ≤ bottom.
pub fn norm(r: Rect) -> Rect {
    [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])]
}

pub fn add(a: Pt, b: Pt) -> Pt {
    [a[0] + b[0], a[1] + b[1]]
}

pub fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}

pub fn scale(a: Pt, k: f32) -> Pt {
    [a[0] * k, a[1] * k]
}

pub fn dist(a: Pt, b: Pt) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}
