//! App state and every action on it. Views only read; menus, keys and presses call these.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use rune::{FileDialogOptions, Image, ImageCache, TextEdit, Tx};

use crate::save::{Effect, Event, Save};
use crate::store::{self, Kind, NoteMeta, Store};

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;

pub const WELCOME: &str = include_str!("welcome.md");

pub const SIDEBAR_DEFAULT: f32 = 264.0;
pub const SIDEBAR_MIN: f32 = 200.0;
pub const SIDEBAR_MAX: f32 = 460.0;
pub const SPLIT_DEFAULT: f32 = 0.5;

/// A divider being dragged, so its handle stays lit until release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Sidebar,
    Split,
}

/// A note's text direction: from its text (per paragraph), or forced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextDir {
    Auto,
    Rtl,
    Ltr,
}

impl TextDir {
    pub fn direction(self) -> rune::Direction {
        match self {
            TextDir::Auto => rune::Direction::Auto,
            TextDir::Rtl => rune::Direction::Rtl,
            TextDir::Ltr => rune::Direction::Ltr,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TextDir::Auto => "Automatic",
            TextDir::Rtl => "Right to Left",
            TextDir::Ltr => "Left to Right",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            TextDir::Auto => "auto",
            TextDir::Rtl => "rtl",
            TextDir::Ltr => "ltr",
        }
    }

    pub fn from_id(id: &str) -> Option<TextDir> {
        [TextDir::Auto, TextDir::Rtl, TextDir::Ltr].into_iter().find(|d| d.id() == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Read,
    Edit,
    Split,
}

/// The note on screen.
#[derive(Clone, Debug)]
pub struct Open {
    pub path: PathBuf,
    pub kind: Kind,
    /// The file's modified time when we last read or wrote it, to spot outside edits.
    pub disk_mtime: Option<SystemTime>,
}

/// A short message shown at the bottom of the window until `until` on the clock.
#[derive(Clone, Debug)]
pub struct Notice {
    pub text: String,
    pub until: f64,
}

/// Split view keeps the preview at the same place as the editor. Scroll callbacks can't reach
/// state, so they write here and wake the app; `poll` then moves the preview.
#[derive(Default)]
pub struct ScrollLink {
    /// The editor's scroll position as a fraction of its range, when it moved.
    pub editor_frac: std::cell::Cell<Option<f32>>,
    pub last_frac: std::cell::Cell<f32>,
    /// How far the preview can scroll.
    pub reader_max: std::cell::Cell<f32>,
    /// The page's scroll offset, and the outline: each heading's row and its top on the page.
    pub reader_offset: std::cell::Cell<f32>,
    pub toc_tops: RefCell<Vec<(usize, f32)>>,
    /// The row of the section being read, and whether that changed since the view last drew.
    pub toc_current: std::cell::Cell<Option<usize>>,
    pub toc_changed: std::cell::Cell<bool>,
    /// The editor's scroll range and visible height.
    pub editor_max: std::cell::Cell<f32>,
    pub editor_view: std::cell::Cell<f32>,
    pub waker: RefCell<Option<rune::Waker>>,
}

impl ScrollLink {
    pub fn editor_moved(&self, pos: rune::ScrollPos) {
        self.editor_max.set(pos.max[1]);
        self.editor_view.set(pos.viewport[1]);
        // A scroll the app asked for (jumping to a linked block) doesn't drag the preview along.
        if pos.max[1] <= 0.0 || pos.source == rune::ScrollSource::Programmatic {
            return;
        }
        let frac = (pos.offset[1] / pos.max[1]).clamp(0.0, 1.0);
        if (frac - self.last_frac.get()).abs() < 0.0005 {
            return;
        }
        self.last_frac.set(frac);
        self.editor_frac.set(Some(frac));
        if let Some(w) = self.waker.borrow().as_ref() {
            w();
        }
    }

    /// The page scrolled: note the offset, and wake the view only if the current section changed.
    pub fn reader_moved(&self, pos: rune::ScrollPos) {
        self.reader_max.set(pos.max[1]);
        self.reader_offset.set(pos.offset[1]);
        let now = self.section_at(pos.offset[1]);
        if now != self.toc_current.get() {
            self.toc_current.set(now);
            self.toc_changed.set(true);
            if let Some(w) = self.waker.borrow().as_ref() {
                w();
            }
        }
    }

    /// The last heading whose top is above the reading line at scroll offset `offset`.
    pub fn section_at(&self, offset: f32) -> Option<usize> {
        let tops = self.toc_tops.borrow();
        let mut at = tops.first().map(|(r, _)| *r);
        for &(row, top) in tops.iter() {
            if top <= offset + 90.0 {
                at = Some(row);
            } else {
                break;
            }
        }
        at
    }

    /// Move the preview if the editor moved. True when it asked for a scroll.
    pub fn sync(&self, tx: &mut Tx) -> bool {
        let Some(frac) = self.editor_frac.take() else { return false };
        tx.scroll_to_instant("reader", 0.0, frac * self.reader_max.get());
        true
    }
}

/// A block being edited in place in Read view.
#[derive(Clone, Debug, PartialEq)]
pub struct InlineEdit {
    /// Where the block's markdown sits in the note.
    pub range: std::ops::Range<usize>,
    /// Edited the way it looks (rich text), or as markdown source (tables, code, tasks…).
    pub rich: bool,
    /// For a rich heading block, its level.
    pub heading: Option<u8>,
    /// Written before the block when it has text: the blank line that separates a new paragraph
    /// added at the end of the note.
    pub prefix: String,
}

pub struct State {
    /// This state drives the sticky note window rather than the main one.
    pub sticky: bool,
    /// This window, and the other one (main ⇄ sticky), for showing and hiding each other.
    pub this_win: Option<rune::AppHandle<State>>,
    pub peer_win: Option<rune::AppHandle<State>>,
    /// The sticky has been placed once; after that it stays wherever it was dragged.
    pub sticky_placed: bool,
    pub store: Store,
    pub notes: Vec<NoteMeta>,
    /// Indices into `notes` that match the search, in display order.
    pub visible: Vec<usize>,
    /// Bumped whenever `visible` changes, for the virtual list.
    pub list_version: u64,
    pub search: TextEdit,
    /// The open note's text. Read view renders this buffer too, so both views always agree.
    pub editor: TextEdit,
    pub open: Option<Open>,
    pub mode: Mode,
    /// The mode ⌘\ returns to when leaving split view.
    pub single_mode: Mode,
    pub save: Save,
    pub sidebar: bool,
    pub drop_over: bool,
    pub confirm_trash: bool,
    /// Set after a close or quit was refused because a save failed: the next attempt goes ahead.
    pub leave_armed: bool,
    pub notice: Option<Notice>,
    pub math: rune_kit::math::Client,
    pub images: Option<Rc<ImageCache>>,
    /// Keeps decoded note images alive while their note is open.
    pub image_handles: Rc<RefCell<HashMap<PathBuf, Image>>>,
    pub scroll_link: Rc<ScrollLink>,
    /// The folder's modified time at the last scan: files added, removed or renamed change it.
    /// Modified times of the notes folder and its subfolders at the last scan.
    pub dir_sig: Vec<Option<SystemTime>>,
    /// Every subfolder, relative to the notes folder.
    pub folders: Vec<PathBuf>,
    /// Folders shown closed in the list.
    pub collapsed: std::collections::HashSet<PathBuf>,
    /// The folder picked in the list: new notes, folders and imports go there.
    pub folder_focus: Option<PathBuf>,
    /// The list as drawn: folders and notes in tree order, or search results.
    pub rows: Vec<crate::folders::ListRow>,
    /// A folder whose name is being edited in the list, and its field.
    pub renaming_folder: Option<PathBuf>,
    pub folder_edit: TextEdit,
    /// A note being dragged in the list, and the folder it would land in.
    pub drag_note: Option<PathBuf>,
    pub drop_target: Option<PathBuf>,
    /// Notes whose text direction is forced (the rest are automatic), remembered by path.
    pub dirs: HashMap<PathBuf, TextDir>,
    /// Settings, and whether the Settings sheet is showing.
    pub settings: crate::settings::Settings,
    pub settings_open: bool,
    /// The pointer is over the outline rail: its list of sections is showing.
    pub toc_open: bool,
    /// Asking before a folder goes to the trash.
    pub confirm_folder_trash: Option<PathBuf>,
    /// How many of `image_handles` had decoded at the last check.
    pub images_ready: usize,
    /// Width of the notes list in points.
    pub sidebar_w: f32,
    /// The editor's share of the width in split view.
    pub split_frac: f32,
    pub dragging: Option<Handle>,
    /// Read view: the byte range of the note being edited in place, if any.
    pub inline: Option<InlineEdit>,
    /// The text of that range while it's being edited.
    pub inline_edit: TextEdit,
    /// Where a click opened the block being edited: the caret goes there on the next frame.
    pub pending_caret: Option<(f32, f32)>,
    pub caret_tries: u8,
    /// Split view: the block linked across the two sides, and which side picked it.
    pub linked_block: Option<std::ops::Range<usize>>,
    pub linked_from_preview: bool,
    /// The toolbar title is being renamed.
    pub renaming: bool,
    pub title_edit: TextEdit,
    /// The canvas open in the editor sheet, if any.
    pub canvas: Option<Box<crate::canvases::Session>>,
    /// Drawings the open page shows (its embedded canvases, or the open canvas).
    pub drawings: crate::canvases::Drawings,
    /// Width of the reading column, for sizing embedded canvases.
    pub page_w: f32,
}

impl State {
    /// Load the notes folder (creating it with a welcome note on first run) and open the newest.
    pub fn load(dir: PathBuf) -> State {
        let mut s = State::blank(dir);
        if let Err(e) = s.store.ensure(WELCOME) {
            s.notice = Some(Notice { text: format!("Couldn't create {}: {e}", s.store.dir.display()), until: 8.0 });
        }
        s.rescan();
        // Open the most recently edited note, wherever it is.
        if let Some(newest) = s.notes.first().map(|n| n.path.clone()) {
            s.load_note(&newest);
        }
        s
    }

    /// The sticky note window's state: the same folder, nothing open until a note is pinned.
    pub fn sticky_window(dir: PathBuf) -> State {
        let mut s = State::blank(dir);
        s.sticky = true;
        s
    }

    fn blank(dir: PathBuf) -> State {
        let store = Store::new(dir);
        let mut s = State {
            sticky: false,
            this_win: None,
            peer_win: None,
            sticky_placed: false,
            store,
            notes: Vec::new(),
            visible: Vec::new(),
            list_version: 0,
            search: TextEdit::new(""),
            editor: TextEdit::new(""),
            open: None,
            mode: Mode::Read,
            single_mode: Mode::Read,
            save: Save::Clean,
            sidebar: true,
            drop_over: false,
            confirm_trash: false,
            leave_armed: false,
            notice: None,
            math: Default::default(),
            images: None,
            image_handles: Default::default(),
            scroll_link: Default::default(),
            dir_sig: Vec::new(),
            folders: Vec::new(),
            collapsed: store::load_collapsed(),
            folder_focus: None,
            rows: Vec::new(),
            renaming_folder: None,
            folder_edit: TextEdit::new(""),
            drag_note: None,
            drop_target: None,
            confirm_folder_trash: None,
            toc_open: false,
            settings: store::load_settings(),
            settings_open: false,
            dirs: store::load_dirs(),
            images_ready: 0,
            sidebar_w: SIDEBAR_DEFAULT,
            split_frac: SPLIT_DEFAULT,
            dragging: None,
            inline: None,
            inline_edit: TextEdit::new(""),
            pending_caret: None,
            caret_tries: 0,
            linked_block: None,
            linked_from_preview: false,
            renaming: false,
            title_edit: TextEdit::new(""),
            canvas: None,
            drawings: Default::default(),
            page_w: 0.0,
        };
        if let Some((w, f)) = store::load_layout() {
            s.sidebar_w = w.clamp(SIDEBAR_MIN, SIDEBAR_MAX);
            s.split_frac = f.clamp(0.2, 0.8);
        }
        s
    }

    pub fn current(&self) -> Option<&NoteMeta> {
        let open = self.open.as_ref()?;
        self.notes.iter().find(|n| n.path == open.path)
    }

    /// The open note's folder (absolute), for resolving its links and pictures.
    pub fn note_dir(&self) -> PathBuf {
        self.open.as_ref().and_then(|o| o.path.parent()).map(Path::to_path_buf).unwrap_or_else(|| self.store.dir.clone())
    }

    pub fn current_kind(&self) -> Kind {
        self.open.as_ref().map_or(Kind::Markdown, |o| o.kind)
    }

    /// Re-read the folder listing, keeping the open note's in-memory state.
    pub fn rescan(&mut self) {
        match self.store.scan_all() {
            Ok((notes, folders)) => {
                self.notes = notes;
                self.dir_sig = self.store.signature(&folders);
                self.folders = folders;
            }
            Err(e) => self.notice = Some(Notice { text: format!("Couldn't read the notes folder: {e}"), until: f64::MAX }),
        }
        // The buffer may hold unsaved text the scan didn't see.
        if self.save.is_dirty() {
            self.refresh_current_meta(None);
        }
        self.refilter();
    }

    /// Recompute `visible` from the search query.
    pub fn refilter(&mut self) {
        let words: Vec<String> = self.search.text.split_whitespace().map(store::fold).collect();
        self.visible = (0..self.notes.len())
            .filter(|&i| words.iter().all(|w| self.notes[i].haystack.contains(w.as_str())))
            .collect();
        // Not searching: the list is the folder tree, and `visible` follows its order.
        if words.is_empty() {
            self.rows = self.tree_rows();
            self.visible = self.rows.iter().filter_map(|r| r.note()).collect();
        } else {
            self.rows = self.visible.iter().map(|&idx| crate::folders::ListRow::Note { idx, depth: 0 }).collect();
        }
        self.list_version += 1;
    }

    // ----- opening -----

    /// Show `path`, saving the current note first.
    pub fn open_note(&mut self, path: &Path, tx: &mut Tx) {
        // Picking a note makes its folder the place new notes go.
        self.folder_focus = None;
        if self.open.as_ref().is_some_and(|o| o.path == path) {
            return;
        }
        self.finish_inline(tx);
        self.flush(tx);
        self.load_note(path);
        if self.mode == Mode::Edit {
            self.mode = Mode::Read;
        }
        tx.set_document_edited(false);
        tx.scroll_to_y("reader", 0.0);
    }

    pub(crate) fn load_note(&mut self, path: &Path) {
        let Some(kind) = Kind::of(path) else { return };
        self.inline = None;
        self.linked_block = None;
        // A canvas is drawn from its file, never loaded as text (or autosave would write text
        // over it).
        let text = if kind == Kind::Canvas { Ok(String::new()) } else { store::read_text(path) };
        let text = match text {
            Ok(text) => text,
            Err(e) => {
                self.notice = Some(Notice { text: format!("Couldn't open {}: {e}", file_name(path)), until: 8.0 });
                return;
            }
        };
        self.editor = TextEdit::new(text);
        self.open = Some(Open { path: path.to_path_buf(), kind, disk_mtime: store::modified(path) });
        self.save = Save::Clean;
        self.confirm_trash = false;
        self.image_handles.borrow_mut().clear();
        self.images_ready = 0;
        self.refresh_drawings(true);
    }

    /// If the open note changed on disk (another app edited it) and we hold no unsaved edits,
    /// load the new text. Called when the window regains focus.
    pub fn reload_if_changed_outside(&mut self) {
        let Some(open) = self.open.clone() else { return };
        if self.save.is_dirty() {
            return;
        }
        let now = store::modified(&open.path);
        if now.is_none() {
            // Deleted or moved outside: drop it from view.
            self.open = None;
            self.editor = TextEdit::new("");
            self.rescan();
            return;
        }
        if now != open.disk_mtime {
            self.load_note(&open.path);
            self.refresh_current_meta(now);
        } else {
            // An embedded canvas may have been changed by another app.
            self.refresh_drawings(true);
        }
        // A full scan costs ~17 µs a note; skip it unless files came, went or were renamed.
        if self.store.signature(&self.folders) != self.dir_sig {
            self.rescan();
        }
    }

    // ----- modes -----

    // ----- layout -----

    pub fn set_sidebar_width(&mut self, w: f32) {
        self.sidebar_w = w.clamp(SIDEBAR_MIN, SIDEBAR_MAX);
    }

    pub fn set_split(&mut self, frac: f32) {
        self.split_frac = frac.clamp(0.2, 0.8);
    }

    /// A divider drag ended: remember the layout for next time.
    pub fn drag_done(&mut self) {
        self.dragging = None;
        store::save_layout(self.sidebar_w, self.split_frac);
    }

    // ----- editing in place (Read view) -----

    /// Start editing the block at `range` in place, closing any other one first. A click passes
    /// its window point so the caret lands where it was.
    pub fn begin_inline(&mut self, range: std::ops::Range<usize>, at: Option<(f32, f32)>, tx: &mut Tx) {
        self.finish_inline(tx);
        if self.open_inline(range) {
            self.pending_caret = at;
            tx.focus("inline-edit", false);
            if at.is_some() {
                tx.wake_after(std::time::Duration::from_millis(16));
            }
        }
    }

    /// [`Self::begin_inline`] without moving focus (headless scenes). False if `range` is stale.
    pub fn open_inline(&mut self, range: std::ops::Range<usize>) -> bool {
        let text = &self.editor.text;
        let Some(block) = text.get(range.clone()) else { return false };
        // Leave the blank lines after the block out of the field.
        let end = range.start + block.trim_end().len();
        let source = &text[range.start..end];
        let (mut edit, rich, heading) = match crate::rich::open(source) {
            Some(r) => (r.edit, true, r.heading),
            // An empty block (a new paragraph) is rich text from the start.
            None if source.trim().is_empty() => (crate::rich::empty(), true, None),
            None => (TextEdit::new(source), false, None),
        };
        edit.set_caret(edit.text.len());
        edit.focused = true;
        self.inline_edit = edit;
        self.inline = Some(InlineEdit { range: range.start..end, rich, heading, prefix: String::new() });
        true
    }

    /// Click under the last block: start a new paragraph at the end of the note.
    pub fn begin_append(&mut self, tx: &mut Tx) {
        if self.open.is_none() {
            return;
        }
        self.finish_inline(tx);
        let len = self.editor.text.len();
        let text = &self.editor.text;
        let prefix = if text.trim().is_empty() || text.ends_with("\n\n") {
            ""
        } else if text.ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        };
        if self.open_inline(len..len)
            && let Some(e) = self.inline.as_mut()
        {
            e.prefix = prefix.to_string();
            tx.focus("inline-edit", false);
        }
    }

    /// Next frame after a click opened a block: put the caret under the pointer.
    pub fn place_pending_caret(&mut self, tx: &mut Tx) -> bool {
        let Some((x, y)) = self.pending_caret.take() else { return false };
        // The block opened on a double-click: select the word under the pointer, as a
        // double-click does in any text. The field may not be drawn yet on the first frame
        // after it opens, so ask again for a few frames.
        tx.text_offset_at("inline-edit", x, y, move |s: &mut State, at, tx| match at {
            Some(at) => {
                let (a, b) = word_at(&s.inline_edit.text, at);
                s.inline_edit.set_selection(a, b);
                s.caret_tries = 0;
            }
            None if s.caret_tries < 6 && s.inline.is_some() => {
                s.caret_tries += 1;
                s.pending_caret = Some((x, y));
                tx.wake_after(std::time::Duration::from_millis(16));
            }
            None => s.caret_tries = 0,
        });
        true
    }

    /// The block's markdown as it stands in the field.
    fn inline_markdown(&self, e: &InlineEdit) -> String {
        if e.rich { crate::rich::to_markdown(&self.inline_edit, e.heading) } else { self.inline_edit.text.clone() }
    }

    /// The in-place field changed (text or formatting): write it back into the note.
    pub fn inline_changed(&mut self, tx: &mut Tx) {
        let Some(e) = self.inline.clone() else { return };
        let text = &self.editor.text;
        let Some(current) = text.get(e.range.clone()) else {
            self.inline = None;
            return;
        };
        let md = self.inline_markdown(&e);
        let md = if md.is_empty() { md } else { format!("{}{md}", e.prefix) };
        // An untouched block is never rewritten.
        if md == current {
            return;
        }
        let mut next = String::with_capacity(text.len() + 64);
        next.push_str(&text[..e.range.start]);
        next.push_str(&md);
        next.push_str(&text[e.range.end..]);
        if let Some(i) = self.inline.as_mut() {
            // Once written, the separating blank line is part of the note, not of the block.
            let lead = if md.is_empty() { 0 } else { e.prefix.len() };
            i.range = e.range.start + lead..e.range.start + md.len();
            if lead > 0 {
                i.prefix.clear();
            }
        }
        self.editor.replace_text(next);
        self.edited(tx);
    }

    /// Stop editing in place (Esc, clicking away, switching notes or views). Commits first, so a
    /// formatting-only change (⌘B with nothing typed) is kept too.
    pub fn finish_inline(&mut self, tx: &mut Tx) {
        if self.inline.is_some() {
            self.inline_changed(tx);
        }
        self.inline = None;
        self.inline_edit.focused = false;
        self.pending_caret = None;
    }

    /// ⌘↩ in the in-place editor: finish editing; on the sticky note, that also means Done.
    pub fn submit_inline(&mut self, tx: &mut Tx) {
        if self.sticky { self.unpin(tx) } else { self.finish_inline(tx) }
    }

    /// Formatting bar and shortcuts: toggle an inline style on the selection (or what's typed next).
    pub fn toggle_inline_mark(&mut self, mark: rune::Mark, tx: &mut Tx) {
        if !self.inline.as_ref().is_some_and(|e| e.rich) {
            return;
        }
        if let rune::Mark::Color(_) = mark {
            let on = self.inline_edit.has_mark(&rune::Mark::Color(crate::rich::HIGHLIGHT.into()));
            self.inline_edit.set_color(if on { None } else { Some(crate::rich::HIGHLIGHT) });
        } else {
            self.inline_edit.toggle_mark(mark);
        }
        self.inline_changed(tx);
    }

    /// Formatting bar: make the block a heading of `level`, or body text (`None`).
    pub fn set_inline_heading(&mut self, level: Option<u8>, tx: &mut Tx) {
        let Some(e) = self.inline.as_mut().filter(|e| e.rich) else { return };
        e.heading = level;
        let (anchor, focus) = (self.inline_edit.anchor, self.inline_edit.focus);
        let lines = self.inline_edit.text.split('\n').count();
        let blocks = if level.is_some() { vec![rune::Block::Paragraph; lines] } else { self.inline_edit.blocks().to_vec() };
        let mut edit = TextEdit::from_parts(self.inline_edit.text.clone(), self.inline_edit.marks().to_vec(), blocks)
            .allow_marks(crate::rich::allowed_marks())
            .allow_blocks(if level.is_some() { vec![] } else { vec![rune::Block::Bullet(0), rune::Block::Numbered(0), rune::Block::Quote] });
        edit.set_selection(anchor, focus);
        edit.focused = true;
        self.inline_edit = edit;
        self.inline_changed(tx);
    }

    /// Formatting bar: make the current paragraph(s) a bullet, numbered item or quote, or back.
    pub fn toggle_inline_block(&mut self, block: rune::Block, tx: &mut Tx) {
        if self.inline.as_ref().is_some_and(|e| e.heading.is_some()) {
            self.set_inline_heading(None, tx);
        }
        if !self.inline.as_ref().is_some_and(|e| e.rich) {
            return;
        }
        self.inline_edit.toggle_block(block);
        self.inline_changed(tx);
    }

    /// ⌘E: flip between reading and writing (split view goes back to reading). On a canvas,
    /// open it for drawing.
    pub fn toggle_edit(&mut self, tx: &mut Tx) {
        if self.current_kind() == Kind::Canvas {
            self.edit_open_canvas(tx);
            return;
        }
        self.mode = match self.mode {
            Mode::Read => Mode::Edit,
            Mode::Edit | Mode::Split => Mode::Read,
        };
        self.single_mode = self.mode;
        self.focus_editor_if_writing(tx);
    }

    /// ⌘\: editor and preview side by side, or back to the single view.
    pub fn toggle_split(&mut self, tx: &mut Tx) {
        if self.current_kind() == Kind::Canvas {
            return;
        }
        self.mode = if self.mode == Mode::Split { self.single_mode } else { Mode::Split };
        self.focus_editor_if_writing(tx);
    }

    pub fn set_mode(&mut self, mode: Mode, tx: &mut Tx) {
        self.mode = mode;
        if mode != Mode::Split {
            self.single_mode = mode;
        }
        self.focus_editor_if_writing(tx);
    }

    fn focus_editor_if_writing(&mut self, tx: &mut Tx) {
        self.finish_inline(tx);
        if matches!(self.mode, Mode::Edit | Mode::Split) && self.open.is_some() {
            tx.focus("editor", false);
        }
    }

    pub fn focus_search(&mut self, tx: &mut Tx) {
        self.sidebar = true;
        tx.focus("search", true);
    }

    // ----- editing and saving -----

    /// The editor's text changed.
    pub fn edited(&mut self, tx: &mut Tx) {
        if self.open.is_none() || self.current_kind() == Kind::Canvas {
            return;
        }
        // A canvas link typed or pasted: load its drawing.
        self.refresh_drawings(false);
        if let Some(Effect::WakeAt(due)) = self.save.step(Event::Edited { now: tx.clock() }) {
            tx.wake_at(due);
        }
        tx.set_document_edited(true);
    }

    /// Clock tick: write the note once the typing pause is long enough. True if anything shown
    /// changed.
    pub fn tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        if let Some(Effect::Write) = self.save.step(Event::Tick { now }) {
            self.write_now(tx);
            changed = true;
        }
        changed |= self.canvas_tick(now, tx);
        if self.notice.as_ref().is_some_and(|n| now >= n.until) {
            self.notice = None;
            changed = true;
        } else if let Some(n) = &self.notice
            && n.until.is_finite()
        {
            tx.wake_at(n.until);
        }
        changed
    }

    /// Save now if there's anything unsaved (⌘S, switching notes, closing, quitting).
    pub fn flush(&mut self, tx: &mut Tx) {
        if let Some(Effect::Write) = self.save.step(Event::Flush) {
            self.write_now(tx);
        }
    }

    fn write_now(&mut self, tx: &mut Tx) {
        let result = self.write_file();
        let failed = result.is_err();
        self.save.step(Event::Written(result));
        tx.set_document_edited(failed);
        if !failed {
            self.follow_title();
        }
    }

    /// A markdown note's file follows its `# ` heading ("Untitled.md" becomes "Shopping.md" once
    /// the note says "# Shopping"). Returns the new path if it moved.
    fn follow_title(&mut self) -> Option<PathBuf> {
        let open = self.open.as_ref().filter(|o| o.kind == Kind::Markdown)?;
        let title = self.current()?.title.clone();
        let stem = open.path.file_stem()?.to_str()?;
        // A `# ` heading names the file. A title taken from the first line only names a file
        // that is still "Untitled…", once, so editing that sentence later doesn't keep renaming.
        let from_heading = store::title_line(&self.editor.text).is_some_and(|(i, _)| {
            self.editor.text.lines().nth(i).and_then(store::heading_text).is_some()
        });
        if !from_heading && !stem.starts_with("Untitled") {
            return None;
        }
        let want = store::sanitize(&title);
        if store::is_name_or_numbered(stem, &want) || title.trim().is_empty() {
            return None;
        }
        let ext = open.path.extension().and_then(|e| e.to_str()).unwrap_or("md").to_string();
        let dir = open.path.parent().map(Path::to_path_buf).unwrap_or_else(|| self.store.dir.clone());
        let dest = store::unique_path(&dir, &want, &ext);
        std::fs::rename(&open.path, &dest).ok()?;
        let old = open.path.clone();
        if let Some(n) = self.notes.iter_mut().find(|n| n.path == old) {
            n.path = dest.clone();
        }
        let open = self.open.as_mut()?;
        open.path = dest.clone();
        open.disk_mtime = store::modified(&dest);
        self.list_version += 1;
        Some(dest)
    }

    fn write_file(&mut self) -> Result<(), String> {
        let Some(open) = self.open.as_mut().filter(|o| o.kind != Kind::Canvas) else { return Ok(()) };
        store::write_atomic(&open.path, self.editor.text.as_bytes()).map_err(|e| e.to_string())?;
        open.disk_mtime = store::modified(&open.path);
        let mtime = open.disk_mtime;
        self.refresh_current_meta(mtime);
        Ok(())
    }

    /// Update the open note's title and search text from the buffer.
    fn refresh_current_meta(&mut self, mtime: Option<SystemTime>) {
        let Some(open) = &self.open else { return };
        let Some(i) = self.notes.iter().position(|n| n.path == open.path) else { return };
        let modified = mtime.unwrap_or(self.notes[i].modified);
        self.notes[i] = match open.kind {
            // A canvas's words come from its drawing, never the (empty) text buffer.
            Kind::Canvas => match self.drawings.get(&open.path) {
                Some((_, doc)) => store::describe_canvas(open.path.clone(), doc, modified),
                None => return,
            },
            _ => store::describe(open.path.clone(), &self.editor.text, modified, open.kind),
        };
        store::sort_notes(&mut self.notes);
        self.refilter();
    }

    /// A task checkbox in the reader was pressed: rewrite its `[ ]` marker in the buffer.
    /// `offset` is the byte offset of `[` in the text the reader drew.
    pub fn set_task(&mut self, offset: usize, checked: bool, tx: &mut Tx) {
        let mark = if checked { "x" } else { " " };
        let text = &self.editor.text;
        if text.get(offset..offset + 1) != Some("[") || text.get(offset + 2..offset + 3) != Some("]") {
            return; // the text moved under the press; ignore it
        }
        let mut next = String::with_capacity(text.len());
        next.push_str(&text[..offset + 1]);
        next.push_str(mark);
        next.push_str(&text[offset + 2..]);
        let caret = self.editor.focus.min(next.len());
        self.editor.replace_text(next);
        self.editor.set_caret(caret);
        self.edited(tx);
    }

    // ----- split view: each side shows where the other is -----

    /// The editor's caret or selection moved: mark its block in the preview and bring it into view.
    pub fn link_from_editor(&mut self, tx: &mut Tx) {
        if self.mode != Mode::Split {
            return;
        }
        let (a, b) = (self.editor.anchor.min(self.editor.focus), self.editor.anchor.max(self.editor.focus));
        let blocks = crate::blocks::blocks(&self.editor.text);
        let hit: Vec<usize> = (0..blocks.len())
            .filter(|&i| {
                let r = &blocks[i];
                (r.start <= a && a < r.end) || (r.start < b && b <= r.end) || (a <= r.start && r.end <= b) || (a == b && a == r.end && i + 1 == blocks.len())
            })
            .collect();
        let (Some(&first), Some(&last)) = (hit.first(), hit.last()) else { return };
        let range = blocks[first].start..blocks[last].end;
        if self.linked_block.as_ref() != Some(&range) || self.linked_from_preview {
            tx.scroll_into_view(format!("r{first}"));
        }
        self.linked_block = Some(range);
        self.linked_from_preview = false;
    }

    /// A block in the preview was clicked: tint its source in the editor and scroll there.
    pub fn link_from_preview(&mut self, range: std::ops::Range<usize>, tx: &mut Tx) {
        let text = &self.editor.text;
        let Some(block) = text.get(range.clone()) else { return };
        let range = range.start..range.start + block.trim_end().len();
        // Put the block about a third of the way down the editor, by its share of the lines.
        let before = text[..range.start].matches('\n').count() as f32;
        let total = (text.matches('\n').count() + 1) as f32;
        let (max, view) = (self.scroll_link.editor_max.get(), self.scroll_link.editor_view.get());
        let y = (before / total * (max + view) - view * 0.3).clamp(0.0, max.max(0.0));
        tx.scroll_to_instant("editor-scroll", 0.0, y);
        self.linked_block = Some(range);
        self.linked_from_preview = true;
    }

    // ----- settings -----

    /// Save a settings change, apply the appearance to both windows, and tell the sticky window.
    pub fn change_settings(&mut self, f: impl FnOnce(&mut crate::settings::Settings), tx: &mut Tx) {
        f(&mut self.settings);
        store::save_settings(&self.settings);
        let scheme = self.settings.appearance.scheme();
        tx.set_color_scheme(scheme);
        let settings = self.settings;
        if let Some(peer) = &self.peer_win {
            peer.set_color_scheme(scheme);
            peer.update(move |p, _| p.settings = settings);
        }
    }

    // ----- text direction -----

    /// The open note's text direction.
    pub fn text_dir(&self) -> TextDir {
        self.open.as_ref().and_then(|o| self.dirs.get(&o.path).copied()).unwrap_or(TextDir::Auto)
    }

    /// View → Text Direction, or the toolbar: force the open note's direction (or go back to
    /// automatic). Remembered per note.
    pub fn set_text_dir(&mut self, dir: TextDir) {
        let Some(path) = self.open.as_ref().map(|o| o.path.clone()) else { return };
        if dir == TextDir::Auto {
            self.dirs.remove(&path);
        } else {
            self.dirs.insert(path, dir);
        }
        store::save_dirs(&self.dirs);
    }

    // ----- sticky note -----

    /// Main window, ⌘⇧P: show the open note as a sticky note above everything and step aside.
    pub fn pin_sticky(&mut self, tx: &mut Tx) {
        if self.sticky {
            return;
        }
        let Some(path) = self.open.as_ref().map(|o| o.path.clone()) else {
            self.say(tx, "Open a note to pin it as a sticky.".into());
            return;
        };
        if self.current_kind() == Kind::Canvas {
            self.say(tx, "Only notes can be pinned as sticky notes.".into());
            return;
        }
        self.finish_inline(tx);
        self.flush(tx);
        let (Some(sticky), Some(me)) = (self.peer_win.clone(), self.this_win.clone()) else { return };
        sticky.update(move |st, tx| st.show_in_sticky(&path, tx));
        if !self.sticky_placed {
            // First time: the top-right corner of the main display, clear of the menu bar.
            sticky.place(rune::DisplayTarget::Primary, rune::OverlayPlacement::Edge {
                edge: rune::ScreenEdge::Top,
                margin: 48.0,
                align: rune::Align::End,
                inset: 24.0,
            });
            self.sticky_placed = true;
        }
        sticky.show();
        sticky.focus();
        me.hide();
    }

    /// Sticky window: take over `path`.
    pub fn show_in_sticky(&mut self, path: &Path, tx: &mut Tx) {
        self.finish_inline(tx);
        self.flush(tx);
        self.load_note(path);
        self.notes = self.open.iter()
            .map(|o| store::describe(o.path.clone(), &self.editor.text, store::modified(&o.path).unwrap_or(SystemTime::now()), o.kind))
            .collect();
        self.mode = Mode::Read;
        tx.scroll_to_y("reader", 0.0);
    }

    /// Sticky window, Done (⌘↩): save, bring the main window back on this note, and hide.
    pub fn unpin(&mut self, tx: &mut Tx) {
        if !self.sticky {
            return;
        }
        self.finish_inline(tx);
        self.flush(tx);
        let path = self.open.as_ref().map(|o| o.path.clone());
        if let Some(main) = self.peer_win.clone() {
            main.update(move |m, tx| m.back_from_sticky(path, tx));
            main.show();
            main.focus();
        }
        if let Some(me) = self.this_win.clone() {
            me.hide();
        }
    }

    /// Main window: the sticky closed; show its note as it now is on disk.
    pub fn back_from_sticky(&mut self, path: Option<PathBuf>, tx: &mut Tx) {
        self.finish_inline(tx);
        self.rescan();
        if let Some(p) = path.filter(|p| p.exists()) {
            self.load_note(&p);
            tx.scroll_into_view(list_key(&p));
        }
        tx.set_document_edited(false);
    }

    // ----- renaming -----

    /// Click on the toolbar title: edit it in place.
    pub fn start_rename(&mut self, tx: &mut Tx) {
        let Some(title) = self.current().map(|n| n.title.clone()) else { return };
        let mut edit = TextEdit::new(title);
        edit.set_selection(0, edit.text.len());
        edit.focused = true;
        self.title_edit = edit;
        self.renaming = true;
        tx.focus("title-edit", false);
    }

    pub fn cancel_rename(&mut self) {
        self.renaming = false;
    }

    /// Enter in the title field. A markdown note gets the name as its `# ` heading (added at the
    /// top if it had none) and its file follows; a `.txt` file is renamed.
    pub fn commit_rename(&mut self, tx: &mut Tx) {
        if !self.renaming {
            return;
        }
        self.renaming = false;
        let name = self.title_edit.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let Some(open) = self.open.clone() else { return };
        if name.is_empty() || self.current().is_some_and(|n| n.title == name) {
            return;
        }
        match open.kind {
            Kind::Markdown => {
                self.editor.replace_text(with_heading(&self.editor.text, &name));
                self.edited(tx);
                self.flush(tx);
            }
            Kind::Text | Kind::Canvas => {
                self.flush(tx);
                let (_, ext) = store::name_parts(&open.path);
                let dir = open.path.parent().map(Path::to_path_buf).unwrap_or_else(|| self.store.dir.clone());
                let dest = store::unique_path(&dir, &name, &ext);
                match std::fs::rename(&open.path, &dest) {
                    Ok(()) => {
                        self.rescan();
                        self.load_note(&dest);
                    }
                    Err(e) => self.say(tx, format!("Couldn't rename: {e}")),
                }
            }
        }
    }

    // ----- creating, importing, exporting, trashing -----

    /// ⌘N: a new markdown note, opened for writing.
    pub fn new_note(&mut self, tx: &mut Tx) {
        self.flush(tx);
        let folder = self.target_folder();
        match self.store.create_in(&folder, "Untitled") {
            Ok(path) => {
                self.search.clear();
                self.reveal_folder(&folder);
                self.rescan();
                self.load_note(&path);
                if self.settings.new_note == crate::settings::NewNoteView::Read && self.mode != Mode::Split {
                    // On the page: an empty paragraph, ready to type. Its first line names it.
                    self.mode = Mode::Read;
                    self.single_mode = Mode::Read;
                    self.begin_append(tx);
                } else {
                    self.editor.replace_text("# ");
                    self.editor.set_caret(2);
                    self.edited(tx);
                    self.mode = if self.mode == Mode::Split { Mode::Split } else { Mode::Edit };
                    self.single_mode = Mode::Edit;
                    tx.focus("editor", false);
                }
                tx.scroll_into_view(list_key(&path));
            }
            Err(e) => self.say(tx, format!("Couldn't create a note: {e}")),
        }
    }

    /// Copy files into the folder (dialog, drop, or Finder's Open With) and open the last one.
    pub fn import(&mut self, paths: &[PathBuf], tx: &mut Tx) {
        let mut last = None;
        let mut done = 0;
        let mut skipped = Vec::new();
        for p in paths {
            // A file already in the notes folder just opens.
            if p.starts_with(&self.store.dir) && Kind::of(p).is_some() {
                last = Some(p.clone());
                continue;
            }
            let folder = self.target_folder();
            self.reveal_folder(&folder);
            match self.store.import_into(&folder, p) {
                Ok(dest) => {
                    done += 1;
                    last = Some(dest);
                }
                Err(_) => skipped.push(file_name(p)),
            }
        }
        self.search.clear();
        self.rescan();
        if let Some(path) = last {
            self.open_note(&path, tx);
            self.mode = self.single_mode;
            tx.scroll_into_view(list_key(&path));
        }
        let msg = match (done, skipped.len()) {
            (0, 0) => return,
            (1, 0) => "Imported 1 note".to_string(),
            (n, 0) => format!("Imported {n} notes"),
            (n, _) => format!("Imported {n}, skipped {} (only .md, .markdown and .txt)", skipped.join(", ")),
        };
        self.say(tx, msg);
    }

    /// ⌘O.
    pub fn ask_import(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions { title: "Import notes".into(), ..Default::default() }
            .filter("Notes", &["md", "markdown", "txt"]);
        tx.open_files(options, |s: &mut State, result, tx| match result {
            Ok(Some(paths)) => s.import(&paths, tx),
            Ok(None) => {}
            Err(e) => s.say(tx, format!("Couldn't open the file picker: {e}")),
        });
    }

    /// ⌘⇧S: write a copy of the note anywhere.
    pub fn ask_export(&mut self, tx: &mut Tx) {
        let Some(open) = &self.open else { return };
        let name = open.path.file_name().and_then(|n| n.to_str()).unwrap_or("Note.md").to_string();
        if open.kind == Kind::Canvas {
            // A canvas is already a picture: export copies the file.
            let src = open.path.clone();
            let options = FileDialogOptions { title: "Export canvas".into(), file_name: Some(name), ..Default::default() }.filter("SVG picture", &["svg"]);
            tx.save_file(options, move |s: &mut State, result, tx| match result {
                Ok(Some(dest)) => match std::fs::copy(&src, &dest) {
                    Ok(_) => s.say(tx, format!("Exported to {}", dest.display())),
                    Err(e) => s.say(tx, format!("Couldn't export: {e}")),
                },
                Ok(None) => {}
                Err(e) => s.say(tx, format!("Couldn't open the save dialog: {e}")),
            });
            return;
        }
        let options = FileDialogOptions { title: "Export note".into(), file_name: Some(name), ..Default::default() }
            .filter("Notes", &["md", "markdown", "txt"]);
        tx.save_file(options, |s: &mut State, result, tx| match result {
            Ok(Some(dest)) => match store::write_atomic(&dest, s.editor.text.as_bytes()) {
                Ok(()) => s.say(tx, format!("Exported to {}", dest.display())),
                Err(e) => s.say(tx, format!("Couldn't export: {e}")),
            },
            Ok(None) => {}
            Err(e) => s.say(tx, format!("Couldn't open the save dialog: {e}")),
        });
    }

    /// Pick another notes folder and remember it.
    pub fn ask_folder(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions { title: "Choose notes folder".into(), ..Default::default() };
        tx.open_folder(options, |s: &mut State, result, tx| match result {
            Ok(Some(dir)) => s.switch_folder(dir, tx),
            Ok(None) => {}
            Err(e) => s.say(tx, format!("Couldn't open the folder picker: {e}")),
        });
    }

    pub fn switch_folder(&mut self, dir: PathBuf, tx: &mut Tx) {
        self.flush(tx);
        if let Err(e) = Store::save_choice(&dir) {
            self.say(tx, format!("Couldn't remember the folder: {e}"));
        }
        let (mode, single, sidebar) = (self.mode, self.single_mode, self.sidebar);
        let math = std::mem::take(&mut self.math);
        let images = self.images.take();
        let link = self.scroll_link.clone();
        *self = State::load(dir);
        (self.mode, self.single_mode, self.sidebar, self.math, self.images, self.scroll_link) = (mode, single, sidebar, math, images, link);
        if self.mode == Mode::Edit {
            self.mode = Mode::Read;
        }
        self.say(tx, format!("Showing notes in {}", self.store.dir.display()));
    }

    /// Move the open note to `<folder>/.trash/` and open the next one.
    pub fn trash_current(&mut self, tx: &mut Tx) {
        self.confirm_trash = false;
        // Save first so the trashed copy has the latest text (a fresh note may get renamed here).
        self.flush(tx);
        let Some(open) = self.open.clone() else { return };
        let pos = self.visible.iter().position(|&i| self.notes[i].path == open.path);
        match self.store.trash(&open.path) {
            Ok(_) => {
                self.open = None;
                self.editor = TextEdit::new("");
                self.rescan();
                let next = pos.and_then(|p| self.visible.get(p.min(self.visible.len().saturating_sub(1))).copied());
                if let Some(i) = next {
                    let path = self.notes[i].path.clone();
                    self.load_note(&path);
                }
                self.mode = Mode::Read;
                self.say(tx, format!("Moved “{}” to the .trash folder", file_name(&open.path)));
            }
            Err(e) => self.say(tx, format!("Couldn't move the note to trash: {e}")),
        }
    }

    /// A `.txt` note becomes a `.md` note (same text, new extension).
    pub fn convert_to_markdown(&mut self, tx: &mut Tx) {
        let Some(open) = self.open.clone() else { return };
        if open.kind != Kind::Text {
            return;
        }
        self.flush(tx);
        match self.store.convert_to_markdown(&open.path) {
            Ok(dest) => {
                self.rescan();
                self.load_note(&dest);
                self.say(tx, "Converted to markdown".to_string());
            }
            Err(e) => self.say(tx, format!("Couldn't convert: {e}")),
        }
    }

    pub fn reveal_current(&mut self, tx: &mut Tx) {
        let target = self.open.as_ref().map_or(self.store.dir.clone(), |o| o.path.clone());
        if let Err(e) = tx.reveal_path(&target) {
            self.say(tx, format!("Couldn't show it in Finder: {e}"));
        }
    }

    /// A link in a note was pressed.
    pub fn follow_link(&mut self, url: &str, tx: &mut Tx) {
        if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
            if let Err(e) = tx.open_url(url) {
                self.say(tx, format!("Couldn't open the link: {e}"));
            }
            return;
        }
        if url.starts_with('#') {
            return;
        }
        let rel = url.split('#').next().unwrap_or(url);
        let rel = percent_decode(rel);
        // Relative links start from the note's own folder.
        let here = self.note_dir();
        let path = if Path::new(&rel).is_absolute() { PathBuf::from(&rel) } else { here.join(&rel) };
        if Kind::of(&path).is_some() && path.starts_with(&self.store.dir) && path.exists() {
            self.open_note(&path, tx);
        } else if path.exists() {
            if let Err(e) = tx.open_path(&path) {
                self.say(tx, format!("Couldn't open {}: {e}", file_name(&path)));
            }
        } else {
            self.say(tx, format!("No file at {}", path.display()));
        }
    }

    /// The picture for `![alt](src)`: files resolve against the notes folder.
    pub fn image_for(cache: &ImageCache, handles: &RefCell<HashMap<PathBuf, Image>>, dir: &Path, src: &str) -> Option<Image> {
        if src.contains("://") {
            return None;
        }
        let rel = percent_decode(src);
        let path = if Path::new(&rel).is_absolute() { PathBuf::from(&rel) } else { dir.join(&rel) };
        let mut handles = handles.borrow_mut();
        Some(handles.entry(path.clone()).or_insert_with(|| cache.file(&path, 640.0, 2.0)).clone())
    }

    /// True once more of the open note's images have finished decoding: the reader then
    /// rebuilds, since markdown picks picture-or-placeholder when it builds.
    pub fn images_landed(&mut self) -> bool {
        let ready = self.image_handles.borrow().values().filter(|i| i.is_ready()).count();
        if ready != self.images_ready {
            self.images_ready = ready;
            return true;
        }
        false
    }

    pub fn say(&mut self, tx: &mut Tx, text: String) {
        let until = tx.clock() + 4.0;
        self.notice = Some(Notice { text, until });
        tx.wake_at(until);
    }
}

/// Stable key for a note's sidebar row.
pub fn list_key(path: &Path) -> String {
    format!("note:{}", path.display())
}

pub fn file_name(path: &Path) -> String {
    path.file_name().and_then(|n| n.to_str()).unwrap_or("note").to_string()
}

/// `%20` and friends in a link target.
fn percent_decode(s: &str) -> String {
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

/// `text` with its title heading set to `title`: the first `# ` heading line is replaced, or one
/// is added at the top.
pub fn with_heading(text: &str, title: &str) -> String {
    let mut in_fence = false;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
        } else if !in_fence && store::heading_text(line).is_some() {
            let end = at + line.trim_end_matches(['\n', '\r']).len();
            return format!("{}# {title}{}", &text[..at], &text[end..]);
        }
        at += line.len();
    }
    if text.trim().is_empty() { format!("# {title}\n") } else { format!("# {title}\n\n{text}") }
}

/// The word around byte `at` in `text` (letters and digits in any script), or the caret alone
/// when it sits on a space or punctuation.
pub fn word_at(text: &str, at: usize) -> (usize, usize) {
    let at = (0..=at.min(text.len())).rev().find(|&i| text.is_char_boundary(i)).unwrap_or(0);
    let is_word = |c: char| c.is_alphanumeric() || c == '\'' || c == '_';
    let start = text[..at].char_indices().rev().take_while(|&(_, c)| is_word(c)).last().map_or(at, |(i, _)| i);
    let end = text[at..].char_indices().find(|&(_, c)| !is_word(c)).map_or(text.len(), |(i, _)| at + i);
    (start, end)
}
