//! Sticky notes: small windows above every app, each showing one note.
//!
//! Two ways in. ⌘⇧P pins the open note: the main window steps aside and comes back when the
//! sticky closes. ⇧⌘Y (or + on a sticky) makes a quick note: a new note in the "Sticky Notes"
//! folder, open for typing in a sticky beside the others, while the main window stays as it
//! is. Everything saves as it's typed; closing a sticky keeps its note in the list to sort out
//! later, except a quick note left empty, which goes away.
//!
//! Windows can't be made once the app runs, so there is a fixed set of sticky windows
//! ([`COUNT`]), each made the first time it shows.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rune::Tx;

use crate::state::{Mode, State, list_key};
use crate::store::{self, Kind};

/// How many sticky notes can be up at once.
pub const COUNT: usize = 6;
/// Where quick notes are kept.
pub const FOLDER: &str = "Sticky Notes";
/// A sticky's width, and the gap between two side by side.
const WIDTH: f32 = 340.0;
const GAP: f32 = 14.0;

/// One sticky window, as the main window keeps track of it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Slot {
    pub shown: bool,
    /// Placed once; after that it stays where it was dragged.
    pub placed: bool,
}

impl State {
    /// Main window: the first sticky window not in use.
    fn free_slot(&self) -> Option<usize> {
        self.slots.iter().position(|s| !s.shown)
    }

    /// Main window: show sticky `slot`, after `fill` has given it a note.
    fn show_slot(&mut self, slot: usize, fill: impl FnOnce(&mut State, &mut Tx) + Send + 'static) {
        let Some(sticky) = self.stickies.get(slot).cloned() else { return };
        sticky.update(move |st, tx| fill(st, tx));
        if !self.slots[slot].placed {
            // Along the top of the main display, right to left, clear of the menu bar.
            sticky.place(rune::DisplayTarget::Primary, rune::OverlayPlacement::Edge {
                edge: rune::ScreenEdge::Top,
                margin: 48.0,
                align: rune::Align::End,
                inset: 24.0 + slot as f32 * (WIDTH + GAP),
            });
            self.slots[slot].placed = true;
        }
        self.slots[slot].shown = true;
        sticky.show();
        sticky.focus();
    }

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
        let Some(slot) = self.free_slot() else {
            self.say(tx, format!("Close a sticky note first: up to {COUNT} can be open."));
            return;
        };
        self.finish_inline(tx);
        self.flush(tx);
        self.show_slot(slot, move |st, tx| st.show_in_sticky(&path, false, tx));
        self.hidden_for_pin = true;
        if let Some(me) = self.this_win.clone() {
            me.hide();
        }
    }

    /// ⇧⌘Y, or + on a sticky: a new quick note in a sticky of its own, ready to type in.
    pub fn new_sticky(&mut self, tx: &mut Tx) {
        if self.sticky {
            // A sticky asks the main window, which keeps the list of them.
            if let Some(main) = self.peer_win.clone() {
                main.update(|m, tx| m.new_sticky(tx));
            }
            return;
        }
        let Some(slot) = self.free_slot() else {
            self.say(tx, format!("Close a sticky note first: up to {COUNT} can be open."));
            return;
        };
        match self.store.create_in(Path::new(FOLDER), "Untitled") {
            Ok(path) => {
                self.rescan();
                self.show_slot(slot, move |st, tx| st.show_in_sticky(&path, true, tx));
            }
            Err(e) => self.say(tx, format!("Couldn't make a sticky note: {e}")),
        }
    }

    /// Sticky window: take over `path`. A quick note opens ready to type.
    pub fn show_in_sticky(&mut self, path: &Path, quick: bool, tx: &mut Tx) {
        self.finish_inline(tx);
        self.flush(tx);
        self.load_note(path);
        self.quick = quick;
        self.notes = self.open.iter()
            .map(|o| store::describe(o.path.clone(), &self.editor.text, store::modified(&o.path).unwrap_or(SystemTime::now()), o.kind))
            .collect();
        self.mode = Mode::Read;
        tx.scroll_to_y("reader", 0.0);
        if quick {
            self.begin_append(tx);
        }
    }

    /// Sticky window, Done (⌘↩ or ⌘W): save, hide, and tell the main window. A quick note
    /// that was left empty is removed rather than kept.
    pub fn unpin(&mut self, tx: &mut Tx) {
        if !self.sticky {
            return;
        }
        self.finish_inline(tx);
        self.flush(tx);
        let mut path = self.open.as_ref().map(|o| o.path.clone());
        if self.quick
            && self.editor.text.trim().is_empty()
            && let Some(p) = path.take()
        {
            let _ = std::fs::remove_file(&p);
        }
        self.open = None;
        self.editor = rune::TextEdit::new("");
        self.notes.clear();
        self.quick = false;
        let slot = self.sticky_slot;
        if let Some(main) = self.peer_win.clone() {
            main.update(move |m, tx| m.sticky_closed(slot, path, tx));
        }
        if let Some(me) = self.this_win.clone() {
            me.hide();
        }
    }

    /// Main window: sticky `slot` closed, its note now at `path` (none if it went away). The
    /// list catches up; if the main window stepped aside for it, it comes back on that note.
    pub fn sticky_closed(&mut self, slot: usize, path: Option<PathBuf>, tx: &mut Tx) {
        if let Some(s) = self.slots.get_mut(slot) {
            s.shown = false;
        }
        self.finish_inline(tx);
        self.rescan();
        // The note may have changed in the sticky while it was open here too.
        if let Some(open) = self.open.clone()
            && Some(&open.path) == path.as_ref()
            && !self.save.is_dirty()
        {
            self.load_note(&open.path);
        }
        if self.hidden_for_pin && !self.slots.iter().any(|s| s.shown) {
            self.hidden_for_pin = false;
            if let Some(p) = path.filter(|p| p.exists()) {
                self.load_note(&p);
                tx.scroll_into_view(list_key(&p));
            }
            self.show_main();
        }
        tx.set_document_edited(self.save.is_dirty());
    }

    /// Main window: come to the front (the Dock icon was clicked, or a pinned note closed).
    pub fn show_main(&mut self) {
        self.hidden_for_pin = false;
        if let Some(me) = self.this_win.clone() {
            me.show();
            me.focus();
        }
    }
}
