//! The canvas editor's logic, with no drawing in it: the picked tool and style, the selection,
//! the gesture under way, the camera, and undo. The view turns pointer events into calls here
//! (in world points) and draws what results.

use super::model::{Arrows, Doc, End, Form, Geom, Item, Pt, Rect, Style, Weight, bend_through, curve_mid, dist, norm, smooth, sub};

/// How many steps undo keeps.
const UNDO_DEPTH: usize = 100;
/// Pointer slop for picking, in screen points.
pub const PICK: f32 = 6.0;
/// Size of a selection handle, in screen points.
pub const HANDLE: f32 = 9.0;
pub const ZOOM_MIN: f32 = 0.2;
pub const ZOOM_MAX: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Select,
    Pen,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Diamond,
    Text,
}

impl Tool {
    pub const ALL: [Tool; 8] = [Tool::Select, Tool::Pen, Tool::Line, Tool::Arrow, Tool::Rect, Tool::Ellipse, Tool::Diamond, Tool::Text];

    /// The key that picks it.
    pub fn key(self) -> char {
        match self {
            Tool::Select => 'v',
            Tool::Pen => 'p',
            Tool::Line => 'l',
            Tool::Arrow => 'a',
            Tool::Rect => 'r',
            Tool::Ellipse => 'o',
            Tool::Diamond => 'd',
            Tool::Text => 't',
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Pen => "Pen",
            Tool::Line => "Line",
            Tool::Arrow => "Arrow",
            Tool::Rect => "Rectangle",
            Tool::Ellipse => "Ellipse",
            Tool::Diamond => "Diamond",
            Tool::Text => "Text",
        }
    }

    /// What to do with it, shown at the foot of the board.
    pub fn hint(self) -> &'static str {
        match self {
            Tool::Select => "Click to select, drag to move · Drag on empty space to select several · Double-click to write",
            Tool::Pen => "Draw freely",
            Tool::Line | Tool::Arrow => "Drag from one shape to another to connect them · Drag the middle dot to curve",
            Tool::Rect | Tool::Ellipse | Tool::Diamond => "Drag to draw, or click for a standard size · Double-click it to add a label",
            Tool::Text => "Click anywhere to write",
        }
    }

    pub fn from_key(c: char) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.key() == c.to_ascii_lowercase())
    }

    fn form(self) -> Option<Form> {
        match self {
            Tool::Rect => Some(Form::Rect),
            Tool::Ellipse => Some(Form::Ellipse),
            Tool::Diamond => Some(Form::Diamond),
            _ => None,
        }
    }
}

/// World to screen: `screen = world × zoom + pan`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub pan: Pt,
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { pan: [0.0, 0.0], zoom: 1.0 }
    }
}

impl Camera {
    pub fn to_screen(self, p: Pt) -> Pt {
        [p[0] * self.zoom + self.pan[0], p[1] * self.zoom + self.pan[1]]
    }

    pub fn to_world(self, p: Pt) -> Pt {
        [(p[0] - self.pan[0]) / self.zoom, (p[1] - self.pan[1]) / self.zoom]
    }

    /// Zoom by `factor`, keeping the world point under screen point `at` where it is.
    pub fn zoom_at(&mut self, factor: f32, at: Pt) {
        let w = self.to_world(at);
        self.zoom = (self.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
        self.pan = [at[0] - w[0] * self.zoom, at[1] - w[1] * self.zoom];
    }

    /// Shows all of `content` in a `view`-sized board, no larger than actual size.
    pub fn fit(content: Option<Rect>, view: Pt) -> Camera {
        let Some(c) = content else { return Camera::default() };
        let margin = 56.0;
        let (cw, ch) = ((c[2] - c[0]).max(1.0), (c[3] - c[1]).max(1.0));
        let zoom = ((view[0] - margin * 2.0) / cw).min((view[1] - margin * 2.0) / ch).clamp(ZOOM_MIN, 1.0);
        let center = [(c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0];
        Camera { zoom, pan: [view[0] / 2.0 - center[0] * zoom, view[1] / 2.0 - center[1] * zoom] }
    }
}

/// A grab point on the single selected item.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Handle {
    /// Corners of a box or pen stroke: top-left, top-right, bottom-right, bottom-left.
    Corner(usize),
    /// A line's start (0) or end (1).
    LineEnd(usize),
    Bend,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Gesture {
    Idle,
    /// Drawing a new item from `origin`.
    Create { id: u32, origin: Pt },
    /// Dragging the selection; `before` is the drawing at the press, kept until it really moves.
    Move { last: Pt, before: Option<Doc> },
    Resize { id: u32, anchor: Pt, from: Rect },
    LineEnd { id: u32, which: usize },
    Bend { id: u32 },
    Marquee { from: Pt, to: Pt },
}

/// What the view should do after an event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Out {
    Nothing,
    /// Open the text of this item for typing.
    EditText(u32),
}

#[derive(Clone, Debug)]
pub struct Editor {
    pub doc: Doc,
    pub tool: Tool,
    /// The style new items get; picking a colour or weight also changes the selection.
    pub style: Style,
    pub arrows: Arrows,
    pub selected: Vec<u32>,
    pub gesture: Gesture,
    pub camera: Camera,
    /// While a line end is dragged: the shape it would attach to.
    pub target: Option<u32>,
    /// The item whose text is open for typing.
    pub editing: Option<u32>,
    undo: Vec<Doc>,
    redo: Vec<Doc>,
    /// Bumped on every change to the drawing, for saving.
    pub version: u64,
}

impl Editor {
    pub fn new(doc: Doc) -> Editor {
        Editor {
            doc,
            tool: Tool::Select,
            style: Style::default(),
            arrows: Arrows::End,
            selected: Vec::new(),
            gesture: Gesture::Idle,
            camera: Camera::default(),
            target: None,
            editing: None,
            undo: Vec::new(),
            redo: Vec::new(),
            version: 0,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Remember the drawing as it is, before a change.
    pub fn checkpoint(&mut self) {
        self.push_undo(self.doc.clone());
    }

    fn push_undo(&mut self, doc: Doc) {
        self.undo.push(doc);
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn changed(&mut self) {
        self.version += 1;
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.doc, prev));
            self.after_history();
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.doc, next));
            self.after_history();
        }
    }

    fn after_history(&mut self) {
        self.selected.retain(|id| self.doc.get(*id).is_some());
        self.gesture = Gesture::Idle;
        self.editing = None;
        self.changed();
    }

    pub fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        if tool != Tool::Select {
            self.selected.clear();
        }
    }

    /// The handle under `p` (world) on the single selected item.
    pub fn handle_at(&self, p: Pt) -> Option<Handle> {
        let tol = (HANDLE / 2.0 + 3.0) / self.camera.zoom;
        let (_, item) = self.single()?;
        handles(item).into_iter().find(|(_, at)| dist(*at, p) <= tol).map(|(h, _)| h)
    }

    /// The one selected item, if exactly one is.
    pub fn single(&self) -> Option<(u32, &Item)> {
        match self.selected.as_slice() {
            [id] => self.doc.get(*id).map(|i| (*id, i)),
            _ => None,
        }
    }

    /// A press at world point `p`; `clicks` is 2 for a double-click.
    pub fn press(&mut self, p: Pt, clicks: u32) -> Out {
        self.target = None;
        let tol = PICK / self.camera.zoom;
        match self.tool {
            Tool::Select => {
                if let Some(h) = self.handle_at(p) {
                    self.grab_handle(h);
                    return Out::Nothing;
                }
                let hit = self.doc.hit(p, tol);
                if clicks >= 2 {
                    return match hit.and_then(|id| self.doc.get(id)) {
                        Some(item) if item.is_shape() || matches!(item.geom, Geom::Text { .. }) => {
                            let id = item.id;
                            self.selected = vec![id];
                            self.checkpoint();
                            Out::EditText(id)
                        }
                        Some(_) => Out::Nothing,
                        None => self.new_text(p),
                    };
                }
                match hit {
                    Some(id) => {
                        if !self.selected.contains(&id) {
                            self.selected = vec![id];
                        }
                        self.gesture = Gesture::Move { last: p, before: Some(self.doc.clone()) };
                    }
                    None => {
                        self.selected.clear();
                        self.gesture = Gesture::Marquee { from: p, to: p };
                    }
                }
                Out::Nothing
            }
            Tool::Text => {
                if let Some(id) = hit_text(&self.doc, p, tol) {
                    self.selected = vec![id];
                    self.tool = Tool::Select;
                    self.checkpoint();
                    return Out::EditText(id);
                }
                self.tool = Tool::Select;
                self.new_text(p)
            }
            Tool::Pen => {
                self.checkpoint();
                let id = self.doc.add(Geom::Pen { points: vec![p] }, Style { fill: false, ..self.style }, "");
                self.gesture = Gesture::Create { id, origin: p };
                self.changed();
                Out::Nothing
            }
            Tool::Line | Tool::Arrow => {
                self.checkpoint();
                let bind = self.doc.bind_target(p, None);
                let arrows = if self.tool == Tool::Arrow { self.arrows_or_end() } else { Arrows::None };
                let from = End { at: p, bind };
                let id = self.doc.add(Geom::Line { from, to: End::free(p), bend: 0.0, arrows }, Style { fill: false, ..self.style }, "");
                self.gesture = Gesture::Create { id, origin: p };
                self.changed();
                Out::Nothing
            }
            Tool::Rect | Tool::Ellipse | Tool::Diamond => {
                self.checkpoint();
                let form = self.tool.form().unwrap_or(Form::Rect);
                let id = self.doc.add(Geom::Shape { form, a: p, b: p }, self.style, "");
                self.gesture = Gesture::Create { id, origin: p };
                self.changed();
                Out::Nothing
            }
        }
    }

    fn arrows_or_end(&self) -> Arrows {
        if self.arrows == Arrows::None { Arrows::End } else { self.arrows }
    }

    fn new_text(&mut self, p: Pt) -> Out {
        self.checkpoint();
        let size = self.style.weight.text_size();
        let at = [p[0], p[1] - size * 0.65];
        let id = self.doc.add(Geom::Text { at, size: [2.0, super::file::line_height(size)] }, Style { fill: false, ..self.style }, "");
        self.selected = vec![id];
        self.changed();
        Out::EditText(id)
    }

    fn grab_handle(&mut self, h: Handle) {
        let Some((id, item)) = self.single() else { return };
        let f = item.frame();
        let gesture = match h {
            Handle::Corner(c) => {
                // The corner across from the one grabbed stays put.
                let anchor = match c {
                    0 => [f[2], f[3]],
                    1 => [f[0], f[3]],
                    2 => [f[0], f[1]],
                    _ => [f[2], f[1]],
                };
                Gesture::Resize { id, anchor, from: f }
            }
            Handle::LineEnd(which) => Gesture::LineEnd { id, which },
            Handle::Bend => Gesture::Bend { id },
        };
        self.checkpoint();
        self.gesture = gesture;
    }

    /// The pointer moved to `p` (world) with the button down.
    pub fn drag(&mut self, p: Pt) {
        match self.gesture.clone() {
            Gesture::Idle => {}
            Gesture::Create { id, origin } => {
                let target = self.doc.bind_target(p, None);
                let Some(item) = self.doc.get_mut(id) else { return };
                match &mut item.geom {
                    Geom::Shape { a, b, .. } => {
                        let r = norm([origin[0], origin[1], p[0], p[1]]);
                        *a = [r[0], r[1]];
                        *b = [r[2], r[3]];
                    }
                    Geom::Line { from, to, .. } => {
                        to.at = p;
                        to.bind = None;
                        self.target = target.filter(|t| Some(*t) != from.bind || dist(from.at, p) > 24.0);
                    }
                    Geom::Pen { points } => {
                        if points.last().is_none_or(|q| dist(*q, p) >= 0.8 / self.camera.zoom) {
                            points.push(p);
                        }
                    }
                    Geom::Text { .. } => {}
                }
                self.doc.resolve();
                self.changed();
            }
            Gesture::Move { last, before } => {
                let d = sub(p, last);
                if d == [0.0, 0.0] {
                    return;
                }
                if let Some(before) = before {
                    self.push_undo(before);
                }
                let ids = self.selected.clone();
                self.doc.translate(&ids, d);
                self.gesture = Gesture::Move { last: p, before: None };
                self.changed();
            }
            Gesture::Resize { id, anchor, from } => {
                if let Some(item) = self.doc.get_mut(id) {
                    item.set_frame(from, anchor, p);
                }
                self.doc.resolve();
                self.changed();
            }
            Gesture::LineEnd { id, which } => {
                let target = self.doc.bind_target(p, None);
                if let Some(Item { geom: Geom::Line { from, to, .. }, .. }) = self.doc.get_mut(id) {
                    let end = if which == 0 { from } else { to };
                    end.at = p;
                    end.bind = None;
                }
                self.target = target;
                self.doc.resolve();
                self.changed();
            }
            Gesture::Bend { id } => {
                if let Some(Item { geom: Geom::Line { from, to, bend, .. }, .. }) = self.doc.get_mut(id) {
                    *bend = bend_through(from.at, to.at, p);
                }
                self.doc.resolve();
                self.changed();
            }
            Gesture::Marquee { from, .. } => {
                self.gesture = Gesture::Marquee { from, to: p };
                self.selected = self.doc.inside([from[0], from[1], p[0], p[1]]);
            }
        }
    }

    /// The button came up at `p` (world).
    pub fn release(&mut self, p: Pt) {
        let gesture = std::mem::replace(&mut self.gesture, Gesture::Idle);
        let target = self.target.take();
        match gesture {
            Gesture::Create { id, origin } => self.finish_create(id, origin, p, target),
            Gesture::LineEnd { id, which } => {
                if let Some(Item { geom: Geom::Line { from, to, .. }, .. }) = self.doc.get_mut(id) {
                    let end = if which == 0 { from } else { to };
                    end.bind = target;
                }
                self.doc.resolve();
                self.changed();
            }
            _ => {}
        }
    }

    fn finish_create(&mut self, id: u32, origin: Pt, p: Pt, target: Option<u32>) {
        let zoom = self.camera.zoom;
        let Some(item) = self.doc.get_mut(id) else { return };
        let mut keep = true;
        match &mut item.geom {
            Geom::Shape { form, a, b } => {
                // A click (no real drag) drops a shape of a standard size there.
                if dist(origin, p) * zoom < 4.0 {
                    let (w, h) = match form {
                        Form::Rect => (160.0, 90.0),
                        Form::Ellipse => (140.0, 90.0),
                        Form::Diamond => (150.0, 100.0),
                    };
                    *a = [origin[0] - w / 2.0, origin[1] - h / 2.0];
                    *b = [origin[0] + w / 2.0, origin[1] + h / 2.0];
                }
            }
            Geom::Line { from, to, .. } => {
                if dist(from.at, p) * zoom < 4.0 {
                    keep = false;
                } else {
                    to.at = p;
                    to.bind = target;
                }
            }
            Geom::Pen { points } => {
                *points = smooth(points, 0.6 / zoom);
            }
            Geom::Text { .. } => {}
        }
        if !keep {
            // Nothing was drawn: forget the press entirely.
            self.doc.remove(&[id]);
            self.undo.pop();
            self.changed();
            return;
        }
        self.doc.resolve();
        if self.tool != Tool::Pen {
            self.selected = vec![id];
            self.tool = Tool::Select;
        }
        self.changed();
    }

    /// The text being typed into `id` (empty text items vanish when finished). `size` is the
    /// text's measured size, for text items.
    pub fn set_text(&mut self, id: u32, text: &str, size: Option<[f32; 2]>) {
        let Some(item) = self.doc.get_mut(id) else { return };
        if item.text == text && size.is_none() {
            return;
        }
        item.text = text.to_string();
        if let (Geom::Text { size: s, .. }, Some(m)) = (&mut item.geom, size) {
            *s = m;
        }
        self.doc.resolve();
        self.changed();
    }

    /// Typing finished: a text item left empty is removed.
    pub fn finish_text(&mut self, id: u32) {
        self.editing = None;
        let empty = self.doc.get(id).is_some_and(|i| matches!(i.geom, Geom::Text { .. }) && i.text.trim().is_empty());
        if empty {
            self.doc.remove(&[id]);
            self.selected.retain(|s| *s != id);
            self.changed();
        }
    }

    /// Picks a colour for what's drawn next, and for the selection.
    pub fn set_ink(&mut self, ink: super::model::Ink) {
        self.style.ink = ink;
        self.restyle(|s| s.ink = ink);
    }

    pub fn set_weight(&mut self, weight: Weight) {
        self.style.weight = weight;
        self.restyle(|s| s.weight = weight);
    }

    pub fn set_fill(&mut self, fill: bool) {
        self.style.fill = fill;
        self.restyle(|s| s.fill = fill);
    }

    pub fn set_arrows(&mut self, arrows: Arrows) {
        self.arrows = arrows;
        let ids = self.selected.clone();
        if !ids.iter().any(|id| matches!(self.doc.get(*id).map(|i| &i.geom), Some(Geom::Line { .. }))) {
            return;
        }
        self.checkpoint();
        for item in self.doc.items.iter_mut().filter(|i| ids.contains(&i.id)) {
            if let Geom::Line { arrows: a, .. } = &mut item.geom {
                *a = arrows;
            }
        }
        self.changed();
    }

    fn restyle(&mut self, f: impl Fn(&mut Style)) {
        if self.selected.is_empty() {
            return;
        }
        self.checkpoint();
        let ids = self.selected.clone();
        for item in self.doc.items.iter_mut().filter(|i| ids.contains(&i.id)) {
            f(&mut item.style);
            if !item.is_shape() {
                item.style.fill = false;
            }
        }
        self.changed();
    }

    /// Measures every text item again (after a size change).
    pub fn remeasure(&mut self, measure: &dyn Fn(&str, f32) -> [f32; 2]) {
        for item in &mut self.doc.items {
            if let Geom::Text { size, .. } = &mut item.geom {
                *size = measure(&item.text, item.style.weight.text_size());
            }
        }
        self.doc.resolve();
    }

    pub fn delete_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.checkpoint();
        let ids = std::mem::take(&mut self.selected);
        self.doc.remove(&ids);
        self.changed();
    }

    pub fn duplicate_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.checkpoint();
        let ids = self.selected.clone();
        self.selected = self.doc.duplicate(&ids, [20.0, 20.0]);
        self.changed();
    }

    pub fn select_all(&mut self) {
        self.tool = Tool::Select;
        self.selected = self.doc.items.iter().map(|i| i.id).collect();
    }

    pub fn nudge(&mut self, d: Pt) {
        if self.selected.is_empty() {
            return;
        }
        self.checkpoint();
        let ids = self.selected.clone();
        self.doc.translate(&ids, d);
        self.changed();
    }

    pub fn restack(&mut self, front: bool) {
        if self.selected.is_empty() {
            return;
        }
        self.checkpoint();
        let ids = self.selected.clone();
        self.doc.restack(&ids, front);
        self.changed();
    }

    /// The style the property bar shows: the selection's (first item), else the tool's.
    pub fn shown_style(&self) -> Style {
        self.selected.first().and_then(|id| self.doc.get(*id)).map_or(self.style, |i| i.style)
    }

    pub fn shown_arrows(&self) -> Arrows {
        self.selected.iter().filter_map(|id| self.doc.get(*id)).find_map(|i| match i.geom {
            Geom::Line { arrows, .. } => Some(arrows),
            _ => None,
        }).unwrap_or(self.arrows)
    }
}

/// The text item at `p`, if any.
fn hit_text(doc: &Doc, p: Pt, tol: f32) -> Option<u32> {
    doc.hit(p, tol).filter(|id| doc.get(*id).is_some_and(|i| matches!(i.geom, Geom::Text { .. })))
}

/// The handles an item shows when it alone is selected, in world points.
pub fn handles(item: &Item) -> Vec<(Handle, Pt)> {
    match &item.geom {
        Geom::Shape { .. } | Geom::Pen { .. } => {
            let f = item.frame();
            // A straight pen stroke has no box worth resizing.
            if f[2] - f[0] < 2.0 && f[3] - f[1] < 2.0 {
                return Vec::new();
            }
            vec![
                (Handle::Corner(0), [f[0], f[1]]),
                (Handle::Corner(1), [f[2], f[1]]),
                (Handle::Corner(2), [f[2], f[3]]),
                (Handle::Corner(3), [f[0], f[3]]),
            ]
        }
        Geom::Line { from, to, bend, .. } => vec![
            (Handle::LineEnd(0), from.at),
            (Handle::LineEnd(1), to.at),
            (Handle::Bend, curve_mid(from.at, to.at, *bend)),
        ],
        Geom::Text { .. } => Vec::new(),
    }
}
