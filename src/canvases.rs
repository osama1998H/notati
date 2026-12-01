//! Canvases in the app: making them, opening the editor over the window, saving as you draw,
//! embedding them in notes and keeping the drawings a note shows at hand.
//!
//! A canvas is a file beside the notes (`Name.canvas.svg`). It shows in the list like a note,
//! opens as a page of its own, and a note embeds one with an image line on its own:
//! `![Name](Name.canvas.svg)`. Editing happens in a large sheet over the window.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use rune::{Drag, Key, KeyEvent, MagnifyEvent, Phase, TextEdit, Tx, WheelEvent};

use crate::canvas::edit::{Camera, Out};
use crate::canvas::model::{Arrows, Geom, Pt};
use crate::canvas::{Doc, Editor, Ink, Tool, Weight, file};
use crate::save::{Effect, Event, Save};
use crate::state::{Mode, State, list_key};
use crate::store::{self, Kind};

/// The canvas being edited, and everything around it.
pub struct Session {
    pub path: PathBuf,
    pub editor: Editor,
    /// The name field in the sheet's header.
    pub name: TextEdit,
    /// What is being typed into the item `editor.editing`.
    pub text: TextEdit,
    pub save: Save,
    saved_version: u64,
    /// The board's rect in window points, from layout.
    pub board: [f32; 4],
    /// The camera has been fitted to the board once.
    pub fitted: bool,
    /// The note the canvas was inserted into: its link follows a rename.
    pub from_note: Option<PathBuf>,
}

/// Parsed drawings the open page shows (its embeds, or the open canvas), by path.
pub type Drawings = HashMap<PathBuf, (Option<SystemTime>, Rc<Doc>)>;

/// `![alt](target.canvas.svg)` alone in a block: the alt text and the link target.
pub fn canvas_embed(block: &str) -> Option<(String, String)> {
    let line = block.trim();
    if line.contains('\n') {
        return None;
    }
    let rest = line.strip_prefix("![")?.strip_suffix(')')?;
    let (alt, target) = rest.split_once("](")?;
    let target = target.trim();
    let target = target.strip_prefix('<').and_then(|t| t.strip_suffix('>')).unwrap_or(target);
    store::is_canvas(Path::new(&percent_decode(target))).then(|| (alt.to_string(), target.to_string()))
}

/// A path as a markdown link target: spaces and brackets escaped, other letters kept.
pub fn link_target(rel: &str) -> String {
    let mut out = String::with_capacity(rel.len());
    for c in rel.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '#' => out.push_str("%23"),
            '%' => out.push_str("%25"),
            '?' => out.push_str("%3F"),
            '[' => out.push_str("%5B"),
            ']' => out.push_str("%5D"),
            c => out.push(c),
        }
    }
    out
}

/// `to` written relative to the folder `from`, with `/` between parts.
pub fn relative(from: &Path, to: &Path) -> String {
    let a: Vec<_> = from.components().collect();
    let b: Vec<_> = to.components().collect();
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut parts: Vec<String> = std::iter::repeat_n("..".to_string(), a.len() - common).collect();
    parts.extend(b[common..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned()));
    parts.join("/")
}

/// `text` with `block` added as its own paragraph after the paragraph holding byte `at`.
/// Returns the new text and where the block ends.
pub fn insert_block(text: &str, at: usize, block: &str) -> (String, usize) {
    let at = (0..=at.min(text.len())).rev().find(|&i| text.is_char_boundary(i)).unwrap_or(0);
    let end = text[at..].find("\n\n").map_or(text.len(), |i| at + i);
    let before = text[..end].trim_end_matches('\n');
    let after = text[end..].trim_start_matches('\n');
    let mut out = String::with_capacity(text.len() + block.len() + 4);
    out.push_str(before);
    if !before.trim().is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(block);
    out.push('\n');
    let caret = out.len();
    if !after.is_empty() {
        out.push('\n');
        out.push_str(after);
    }
    (out, caret)
}

/// The size of a canvas text at font `size`, as it will draw.
pub fn measure(text: &str, size: f32) -> [f32; 2] {
    let shown = if text.is_empty() { " " } else { text };
    let (w, h) = rune::text::measure(shown, &[], crate::theme::canvas_text(size), None);
    [w.max(4.0), h.max(file::line_height(size))]
}

/// A box's label as the lines it wraps to at `width`.
pub fn wrap(text: &str, size: f32, width: f32) -> Vec<String> {
    let lines = rune::text::measure_lines(text, crate::theme::canvas_text(size), Some(width));
    if lines.is_empty() {
        return vec![text.to_string()];
    }
    lines.into_iter().map(|(r, _)| text.get(r).unwrap_or("").trim_end().to_string()).collect()
}

fn read_canvas(path: &Path) -> Option<Doc> {
    store::read_text(path).ok().and_then(|svg| file::from_svg(&svg))
}

impl State {
    /// Whether the canvas sheet is up (most of the window's keys and menus wait while it is).
    pub fn canvas_open(&self) -> bool {
        self.canvas.is_some()
    }

    /// The sidebar's + menu, ⌘⌥N: a new canvas in the picked folder, open for drawing.
    pub fn new_canvas(&mut self, tx: &mut Tx) {
        if self.canvas_open() {
            return;
        }
        self.finish_inline(tx);
        self.flush(tx);
        let folder = self.target_folder();
        match self.store.create_canvas_in(&folder, "Canvas") {
            Ok(path) => {
                self.search.clear();
                self.reveal_folder(&folder);
                self.rescan();
                let from = self.open.as_ref().map(|o| o.path.clone());
                self.leave_tab();
                self.load_note(&path);
                self.made_in_tab(&path, from);
                tx.scroll_into_view(list_key(&path));
                self.open_canvas(&path, None, tx);
            }
            Err(e) => self.say(tx, format!("Couldn't create a canvas: {e}")),
        }
    }

    /// ⌘⇧D in a note: a new canvas beside it, embedded where you are, open for drawing.
    pub fn insert_canvas(&mut self, tx: &mut Tx) {
        if self.canvas_open() {
            return;
        }
        let Some(open) = self.open.clone() else {
            self.new_canvas(tx);
            return;
        };
        if open.kind != Kind::Markdown {
            self.say(tx, "Canvases go into markdown notes.".into());
            return;
        }
        let at = match self.mode {
            Mode::Read => {
                self.finish_inline(tx);
                self.editor.text.len()
            }
            Mode::Edit | Mode::Split => self.editor.focus,
        };
        let title = self.current().map(|n| n.title.clone()).unwrap_or_default();
        let stem = if title.trim().is_empty() { "Canvas".to_string() } else { format!("{} canvas", title.trim()) };
        let folder = self.store.folder_of(&open.path);
        let path = match self.store.create_canvas_in(&folder, &stem) {
            Ok(p) => p,
            Err(e) => {
                self.say(tx, format!("Couldn't create a canvas: {e}"));
                return;
            }
        };
        let name = store::name_parts(&path).0;
        let target = link_target(&relative(&self.note_dir(), &path));
        let (text, caret) = insert_block(&self.editor.text, at, &format!("![{name}]({target})"));
        self.editor.replace_text(text);
        self.editor.set_caret(caret);
        self.edited(tx);
        self.flush(tx);
        self.rescan();
        self.refresh_drawings(true);
        self.open_canvas(&path, Some(open.path), tx);
    }

    /// A canvas from the list goes into the open note, at the end (or after the paragraph
    /// being written in).
    pub fn embed_canvas(&mut self, path: &Path, tx: &mut Tx) {
        if !self.open.as_ref().is_some_and(|o| o.kind == Kind::Markdown) {
            return;
        }
        let at = match self.mode {
            Mode::Read => {
                self.finish_inline(tx);
                self.editor.text.len()
            }
            Mode::Edit | Mode::Split => self.editor.focus,
        };
        let name = store::name_parts(path).0;
        let target = link_target(&relative(&self.note_dir(), path));
        let (text, caret) = insert_block(&self.editor.text, at, &format!("![{name}]({target})"));
        self.editor.replace_text(text);
        self.editor.set_caret(caret);
        self.edited(tx);
        self.refresh_drawings(true);
        self.say(tx, format!("Added “{name}” to the note"));
    }

    /// Opens the canvas at `path` in the editor sheet.
    pub fn open_canvas(&mut self, path: &Path, from_note: Option<PathBuf>, tx: &mut Tx) {
        // The sticky note shows drawings but has no room to draw in.
        if self.sticky {
            self.say(tx, "Open the note in Notati to draw on this canvas.".into());
            return;
        }
        self.finish_inline(tx);
        match self.start_canvas(path, from_note) {
            Ok(()) => tx.focus("canvas-board", false),
            Err(e) => self.say(tx, e),
        }
    }

    /// The sheet's state for the canvas at `path` (also for headless scenes).
    pub fn start_canvas(&mut self, path: &Path, from_note: Option<PathBuf>) -> Result<(), String> {
        let svg = store::read_text(path).map_err(|e| format!("Couldn't open the canvas: {e}"))?;
        let doc = file::from_svg(&svg).ok_or_else(|| format!("{} isn't a Notati canvas", crate::state::file_name(path)))?;
        let name = store::name_parts(path).0;
        let mut name_edit = TextEdit::new(name);
        name_edit.set_caret(name_edit.text.len());
        self.canvas = Some(Box::new(Session {
            path: path.to_path_buf(),
            editor: Editor::new(doc),
            name: name_edit,
            text: TextEdit::new(""),
            save: Save::Clean,
            saved_version: 0,
            board: [0.0; 4],
            fitted: false,
            from_note,
        }));
        Ok(())
    }

    /// The open page is a canvas: edit it (⌘E, the toolbar, a double-click on it).
    pub fn edit_open_canvas(&mut self, tx: &mut Tx) {
        if let Some(open) = self.open.clone().filter(|o| o.kind == Kind::Canvas) {
            self.open_canvas(&open.path, None, tx);
        }
    }

    /// An embed in the page was double-clicked: edit that canvas, coming back to this note.
    pub fn edit_embed(&mut self, target: &str, tx: &mut Tx) {
        let path = self.note_dir().join(percent_decode(target));
        if !path.exists() {
            self.say(tx, format!("No canvas at {}", path.display()));
            return;
        }
        let from = self.open.as_ref().map(|o| o.path.clone());
        self.open_canvas(&path, from, tx);
    }

    /// Done, Esc or closing the window: save, follow a new name, and close the sheet.
    pub fn close_canvas(&mut self, tx: &mut Tx) {
        self.finish_canvas_text(tx);
        self.flush_canvas(tx);
        let Some(c) = self.canvas.take() else { return };
        if c.save.is_dirty() {
            // The write failed: keep the sheet up with the drawing in it.
            self.canvas = Some(c);
            return;
        }
        let mut path = c.path.clone();
        let want = store::sanitize(&c.name.text.split_whitespace().collect::<Vec<_>>().join(" "));
        let old_name = store::name_parts(&path).0;
        if !c.name.text.trim().is_empty() && want != old_name {
            match self.rename_canvas(&path, &want, c.from_note.as_deref(), tx) {
                Ok(new) => path = new,
                Err(e) => self.say(tx, format!("Couldn't rename the canvas: {e}")),
            }
        }
        if let Some(open) = self.open.as_mut().filter(|o| o.path == c.path) {
            open.path = path.clone();
            open.disk_mtime = store::modified(&path);
        }
        self.rescan();
        self.refresh_drawings(true);
        tx.set_document_edited(self.save.is_dirty());
    }

    /// Renames a canvas file in its folder and rewrites the link to it in `note`. Returns its
    /// new path.
    fn rename_canvas(&mut self, path: &Path, name: &str, note: Option<&Path>, tx: &mut Tx) -> std::io::Result<PathBuf> {
        let dir = path.parent().unwrap_or(&self.store.dir).to_path_buf();
        let dest = store::unique_path(&dir, name, file::EXT);
        std::fs::rename(path, &dest)?;
        self.tab_moved(path, &dest);
        let Some(note) = note else { return Ok(dest) };
        let note_dir = note.parent().unwrap_or(&self.store.dir).to_path_buf();
        let (old_t, new_t) = (link_target(&relative(&note_dir, path)), link_target(&relative(&note_dir, &dest)));
        let (old_name, new_name) = (store::name_parts(path).0, store::name_parts(&dest).0);
        let relink = |text: &str| {
            text.replace(&format!("![{old_name}]({old_t})"), &format!("![{new_name}]({new_t})"))
                .replace(&format!("]({old_t})"), &format!("]({new_t})"))
        };
        if self.open.as_ref().is_some_and(|o| o.path == note) {
            let next = relink(&self.editor.text);
            if next != self.editor.text {
                let caret = self.editor.focus.min(next.len());
                self.editor.replace_text(next);
                self.editor.set_caret(caret);
                self.edited(tx);
                self.flush(tx);
            }
        } else if let Ok(text) = store::read_text(note) {
            let next = relink(&text);
            if next != text {
                store::write_atomic(note, next.as_bytes())?;
            }
        }
        Ok(dest)
    }

    // ----- saving -----

    /// The drawing changed (or might have): schedule a save.
    fn canvas_changed(&mut self, tx: &mut Tx) {
        let now = tx.clock();
        let Some(c) = self.canvas.as_mut() else { return };
        if c.editor.version == c.saved_version {
            return;
        }
        c.saved_version = c.editor.version;
        if let Some(Effect::WakeAt(due)) = c.save.step(Event::Edited { now }) {
            tx.wake_at(due);
        }
    }

    /// Clock tick: write the canvas once drawing pauses. True if anything shown changed.
    pub fn canvas_tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some(c) = self.canvas.as_mut() else { return false };
        if let Some(Effect::Write) = c.save.step(Event::Tick { now }) {
            self.write_canvas(tx);
            return true;
        }
        false
    }

    /// Save the canvas now if anything is unsaved.
    pub fn flush_canvas(&mut self, tx: &mut Tx) {
        let Some(c) = self.canvas.as_mut() else { return };
        if c.editor.version != c.saved_version {
            c.saved_version = c.editor.version;
            c.save.step(Event::Edited { now: 0.0 });
        }
        if let Some(Effect::Write) = c.save.step(Event::Flush) {
            self.write_canvas(tx);
        }
    }

    fn write_canvas(&mut self, tx: &mut Tx) {
        let Some(c) = self.canvas.as_mut() else { return };
        let svg = file::to_svg(&c.editor.doc, &wrap);
        let result = store::write_atomic(&c.path, svg.as_bytes()).map_err(|e| e.to_string());
        let failed = result.as_ref().err().cloned();
        c.save.step(Event::Written(result));
        if failed.is_none() {
            let (path, doc) = (c.path.clone(), c.editor.doc.clone());
            // The page showing this canvas knows its own write, so a refocus doesn't reload it.
            if let Some(open) = self.open.as_mut().filter(|o| o.path == path) {
                open.disk_mtime = store::modified(&path);
            }
            self.drawings.insert(path.clone(), (store::modified(&path), Rc::new(doc.clone())));
            if let Some(n) = self.notes.iter_mut().find(|n| n.path == path) {
                *n = store::describe_canvas(path, &doc, SystemTime::now());
                self.list_version += 1;
            }
        }
        if let Some(e) = failed {
            self.say(tx, format!("Couldn't save the canvas: {e}"));
        }
    }

    /// Loads the drawings the open page needs: its embeds, or the open canvas. `check` also
    /// re-reads ones changed on disk; without it only new ones are read (cheap while typing).
    pub fn refresh_drawings(&mut self, check: bool) {
        let mut want: Vec<PathBuf> = Vec::new();
        if let Some(open) = &self.open {
            match open.kind {
                Kind::Canvas => want.push(open.path.clone()),
                Kind::Markdown => {
                    let dir = self.note_dir();
                    for r in crate::blocks::blocks(&self.editor.text) {
                        if let Some((_, target)) = self.editor.text.get(r).and_then(canvas_embed) {
                            want.push(dir.join(percent_decode(&target)));
                        }
                    }
                }
                Kind::Text => {}
            }
        }
        self.drawings.retain(|p, _| want.contains(p));
        for path in want {
            let known = self.drawings.get(&path).map(|(m, _)| *m);
            if known.is_some() && !check {
                continue;
            }
            let mtime = store::modified(&path);
            if known == Some(mtime) {
                continue;
            }
            match read_canvas(&path) {
                Some(doc) => {
                    self.drawings.insert(path, (mtime, Rc::new(doc)));
                }
                None => {
                    self.drawings.remove(&path);
                }
            }
        }
    }

    /// The drawing at `target` (a link in the open note), if it's loaded.
    pub fn embedded(&self, target: &str) -> Option<Rc<Doc>> {
        let path = self.note_dir().join(percent_decode(target));
        self.drawings.get(&path).map(|(_, d)| d.clone())
    }

    /// The open canvas's drawing (a canvas page).
    pub fn open_drawing(&self) -> Option<Rc<Doc>> {
        let open = self.open.as_ref().filter(|o| o.kind == Kind::Canvas)?;
        self.drawings.get(&open.path).map(|(_, d)| d.clone())
    }

    // ----- the board -----

    /// The board was laid out at `rect` (window points): the first time, fit the drawing in it.
    pub fn canvas_board_at(&mut self, rect: [f32; 4]) {
        let Some(c) = self.canvas.as_mut() else { return };
        c.board = rect;
        if !c.fitted && rect[2] > 0.0 && rect[3] > 0.0 {
            c.fitted = true;
            c.editor.camera = Camera::fit(c.editor.doc.bounds(), [rect[2], rect[3]]);
        }
    }

    /// A press, drag or release on the board (`d` in board points).
    pub fn canvas_drag(&mut self, d: &Drag, tx: &mut Tx) {
        if d.phase == Phase::Down && self.canvas.as_ref().is_some_and(|c| c.editor.editing.is_some()) {
            self.finish_canvas_text(tx);
        }
        let Some(c) = self.canvas.as_mut() else { return };
        let p = c.editor.camera.to_world([d.x, d.y]);
        let out = match d.phase {
            Phase::Down => {
                tx.focus("canvas-board", false);
                c.editor.press(p, d.clicks)
            }
            Phase::Move => {
                c.editor.drag(p);
                Out::Nothing
            }
            Phase::Up => {
                c.editor.release(p);
                Out::Nothing
            }
        };
        if let Out::EditText(id) = out {
            self.begin_canvas_text(id, tx);
        }
        self.canvas_changed(tx);
    }

    /// Scrolling pans the board; ⌘-scroll zooms at the pointer (as a pinch does).
    pub fn canvas_wheel(&mut self, e: WheelEvent) -> bool {
        let Some(c) = self.canvas.as_mut() else { return false };
        let cam = &mut c.editor.camera;
        if e.mods.cmd {
            cam.zoom_at((-e.dy * 0.01).exp(), [e.x, e.y]);
        } else {
            cam.pan = [cam.pan[0] + e.dx, cam.pan[1] + e.dy];
        }
        true
    }

    pub fn canvas_magnify(&mut self, e: MagnifyEvent) -> bool {
        let Some(c) = self.canvas.as_mut() else { return false };
        c.editor.camera.zoom_at(1.0 + e.delta, [e.x, e.y]);
        true
    }

    /// Zoom from the buttons: about the board's centre.
    pub fn canvas_zoom(&mut self, factor: f32) {
        let Some(c) = self.canvas.as_mut() else { return };
        let at = [c.board[2] / 2.0, c.board[3] / 2.0];
        c.editor.camera.zoom_at(factor, at);
    }

    /// Show the whole drawing.
    pub fn canvas_fit(&mut self) {
        let Some(c) = self.canvas.as_mut() else { return };
        c.editor.camera = Camera::fit(c.editor.doc.bounds(), [c.board[2], c.board[3]]);
    }

    pub fn canvas_tool(&mut self, tool: Tool, tx: &mut Tx) {
        self.finish_canvas_text(tx);
        if let Some(c) = self.canvas.as_mut() {
            c.editor.set_tool(tool);
        }
        tx.focus("canvas-board", false);
    }

    /// The property bar: colour, weight, fill, arrowheads (for what's drawn next and the selection).
    pub fn canvas_style(&mut self, f: impl FnOnce(&mut Editor), tx: &mut Tx) {
        let Some(c) = self.canvas.as_mut() else { return };
        f(&mut c.editor);
        c.editor.remeasure(&measure);
        self.canvas_changed(tx);
    }

    pub fn canvas_ink(&mut self, ink: Ink, tx: &mut Tx) {
        self.canvas_style(|e| e.set_ink(ink), tx);
    }

    pub fn canvas_weight(&mut self, w: Weight, tx: &mut Tx) {
        self.canvas_style(|e| e.set_weight(w), tx);
    }

    pub fn canvas_fill(&mut self, fill: bool, tx: &mut Tx) {
        self.canvas_style(|e| e.set_fill(fill), tx);
    }

    pub fn canvas_arrows(&mut self, a: Arrows, tx: &mut Tx) {
        self.canvas_style(|e| e.set_arrows(a), tx);
    }

    pub fn canvas_edit(&mut self, f: impl FnOnce(&mut Editor), tx: &mut Tx) {
        self.finish_canvas_text(tx);
        let Some(c) = self.canvas.as_mut() else { return };
        f(&mut c.editor);
        self.canvas_changed(tx);
    }

    // ----- typing on the board -----

    fn begin_canvas_text(&mut self, id: u32, tx: &mut Tx) {
        let Some(c) = self.canvas.as_mut() else { return };
        let Some(item) = c.editor.doc.get(id) else { return };
        let mut edit = TextEdit::new(item.text.clone());
        edit.set_selection(0, edit.text.len());
        edit.focused = true;
        c.text = edit;
        c.editor.editing = Some(id);
        c.editor.gesture = crate::canvas::edit::Gesture::Idle;
        tx.focus("canvas-text", false);
    }

    /// The text field changed: write it into the item as it's typed.
    pub fn canvas_text_changed(&mut self, tx: &mut Tx) {
        let Some(c) = self.canvas.as_mut() else { return };
        let Some(id) = c.editor.editing else { return };
        let size = c.editor.doc.get(id).and_then(|i| match i.geom {
            Geom::Text { .. } => Some(measure(&c.text.text, i.style.weight.text_size())),
            _ => None,
        });
        let text = c.text.text.clone();
        c.editor.set_text(id, &text, size);
        self.canvas_changed(tx);
    }

    /// Esc, clicking away: stop typing (an empty text goes away).
    pub fn finish_canvas_text(&mut self, tx: &mut Tx) {
        let Some(c) = self.canvas.as_mut() else { return };
        let Some(id) = c.editor.editing else { return };
        let text = c.text.text.trim_end().to_string();
        let size = c.editor.doc.get(id).and_then(|i| match i.geom {
            Geom::Text { .. } => Some(measure(&text, i.style.weight.text_size())),
            _ => None,
        });
        c.editor.set_text(id, &text, size);
        c.editor.finish_text(id);
        c.text.focused = false;
        tx.focus("canvas-board", false);
        self.canvas_changed(tx);
    }

    /// Keys while the sheet is up. Returns true for every key, so nothing reaches the note
    /// underneath.
    pub fn canvas_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(c) = self.canvas.as_mut() else { return false };
        if c.editor.editing.is_some() || c.name.focused {
            return true;
        }
        let (cmd, shift) = (ev.mods.cmd, ev.mods.shift);
        let step = if shift { 10.0 } else { 1.0 };
        let e = &mut c.editor;
        match &ev.key {
            Key::Escape => {
                if !e.selected.is_empty() {
                    e.selected.clear();
                } else if e.tool != Tool::Select {
                    e.set_tool(Tool::Select);
                } else {
                    self.close_canvas(tx);
                    return true;
                }
            }
            Key::Backspace | Key::Delete => e.delete_selected(),
            Key::Enter => {
                let label = e.single().filter(|(_, i)| i.is_shape() || matches!(i.geom, Geom::Text { .. })).map(|(id, _)| id);
                if let Some(id) = label {
                    e.checkpoint();
                    self.begin_canvas_text(id, tx);
                    return true;
                }
            }
            Key::Left => e.nudge([-step, 0.0]),
            Key::Right => e.nudge([step, 0.0]),
            Key::Up => e.nudge([0.0, -step]),
            Key::Down => e.nudge([0.0, step]),
            _ if ev.is_command('z') && shift => e.redo(),
            _ if ev.is_command('z') => e.undo(),
            _ if ev.is_command('y') => e.redo(),
            _ if ev.is_command('d') => e.duplicate_selected(),
            _ if ev.is_command('a') => e.select_all(),
            _ if ev.is_command('s') => {
                self.flush_canvas(tx);
                return true;
            }
            _ if ev.is_command('w') => {
                self.close_canvas(tx);
                return true;
            }
            _ if ev.is_command('0') => self.canvas_fit(),
            _ if ev.is_command('=') || ev.is_command('+') => self.canvas_zoom(1.25),
            _ if ev.is_command('-') => self.canvas_zoom(0.8),
            Key::Text(t) if !cmd => {
                let mut chars = t.chars();
                if let (Some(ch), None) = (chars.next(), chars.next())
                    && let Some(tool) = Tool::from_key(ch)
                {
                    e.set_tool(tool);
                }
            }
            _ => {}
        }
        self.canvas_changed(tx);
        true
    }

    /// Right-click on the board at window point `p`: what can be done with what's under it.
    pub fn canvas_menu(&mut self, p: rune::PointerPress, tx: &mut Tx) {
        self.finish_canvas_text(tx);
        let Some(c) = self.canvas.as_mut() else { return };
        let local: Pt = [p.x - c.board[0], p.y - c.board[1]];
        let world = c.editor.camera.to_world(local);
        let tol = crate::canvas::edit::PICK / c.editor.camera.zoom;
        if let Some(id) = c.editor.doc.hit(world, tol)
            && !c.editor.selected.contains(&id)
        {
            c.editor.tool = Tool::Select;
            c.editor.selected = vec![id];
        }
        let any = !c.editor.selected.is_empty();
        let menu = rune::PopupMenu::new()
            .item(rune::PopupItem::new("duplicate", "Duplicate").enabled(any))
            .item(rune::PopupItem::new("front", "Bring to Front").enabled(any))
            .item(rune::PopupItem::new("back", "Send to Back").enabled(any))
            .separator()
            .item(rune::PopupItem::new("all", "Select All"))
            .separator()
            .item(rune::PopupItem::new("delete", "Delete").enabled(any));
        tx.popup_menu(menu, p, |s: &mut State, picked, tx| {
            let Some(id) = picked.map(|p| p.to_string()) else { return };
            s.canvas_edit(
                |e| match id.as_str() {
                    "duplicate" => e.duplicate_selected(),
                    "front" => e.restack(true),
                    "back" => e.restack(false),
                    "all" => e.select_all(),
                    "delete" => e.delete_selected(),
                    _ => {}
                },
                tx,
            );
        });
    }
}

/// `%20` and friends in a link target.
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_embeds_and_only_embeds() {
        assert_eq!(canvas_embed("![Plan](Plan.canvas.svg)\n\n"), Some(("Plan".into(), "Plan.canvas.svg".into())));
        assert_eq!(canvas_embed("![](My%20plan.canvas.svg)").map(|e| e.1), Some("My%20plan.canvas.svg".into()));
        assert_eq!(canvas_embed("![x](<a b.canvas.svg>)").map(|e| e.1), Some("a b.canvas.svg".into()));
        assert!(canvas_embed("![x](photo.svg)").is_none());
        assert!(canvas_embed("See ![x](a.canvas.svg) here").is_none());
    }

    #[test]
    fn links_are_relative_and_escaped() {
        assert_eq!(relative(Path::new("/n/Work"), Path::new("/n/Work/a.canvas.svg")), "a.canvas.svg");
        assert_eq!(relative(Path::new("/n/Work"), Path::new("/n/Home/a.canvas.svg")), "../Home/a.canvas.svg");
        assert_eq!(link_target("My plan (v2).canvas.svg"), "My%20plan%20%28v2%29.canvas.svg");
        assert_eq!(percent_decode(&link_target("My plan (v2).canvas.svg")), "My plan (v2).canvas.svg");
    }

    #[test]
    fn inserting_a_block_keeps_paragraphs_apart() {
        let (t, _) = insert_block("# Title\n\nFirst line\nsecond\n\nLast", 12, "![c](c.canvas.svg)");
        assert_eq!(t, "# Title\n\nFirst line\nsecond\n\n![c](c.canvas.svg)\n\nLast");
        let (t, end) = insert_block("Only", 4, "B");
        assert_eq!(t, "Only\n\nB\n");
        assert_eq!(end, t.len());
        let (t, _) = insert_block("", 0, "B");
        assert_eq!(t, "B\n");
    }
}
