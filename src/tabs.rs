//! Tabs over the page, for keeping several notes and canvases at hand.
//!
//! There are none until asked for: a click in the list opens a note as it always has. A
//! double-click opens it in a tab, and the note that was open becomes the first tab. From then
//! on a click shows a note in a preview tab (its title in italics), which the next click
//! replaces; double-clicking it, or editing it, keeps it. + (⌘T) starts a new note in a tab of
//! its own. Closing the last tab leaves the page as it was before tabs.
//!
//! Tabs are paths into the notes folder, so they follow renames and moves, close when their
//! file goes to the trash, and come back on the next launch.

use std::path::{Path, PathBuf};

use rune::Tx;

use crate::state::{Mode, State, list_key};
use crate::store;

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub path: PathBuf,
    /// Shown by a single click: the next one replaces it, until it's kept.
    pub preview: bool,
    /// Where the page was scrolled to when another tab was picked.
    pub scroll: f32,
}

impl Tab {
    fn new(path: PathBuf, preview: bool) -> Tab {
        Tab { path, preview, scroll: 0.0 }
    }
}

impl State {
    pub fn tabbed(&self) -> bool {
        !self.tabs.is_empty()
    }

    /// The tab showing the open note.
    pub fn active_tab(&self) -> Option<usize> {
        let open = self.open.as_ref()?;
        self.tabs.iter().position(|t| t.path == open.path)
    }

    /// Before another note opens: remember where this tab's page was scrolled to.
    pub(crate) fn leave_tab(&mut self) {
        let y = self.scroll_link.reader_offset.get();
        if let Some(i) = self.active_tab() {
            self.tabs[i].scroll = y;
        }
    }

    /// A note was opened (`open_note`): with tabs, it takes the preview tab (or is just picked,
    /// if it has a tab). Returns where its page should scroll to.
    pub(crate) fn note_opened(&mut self, path: &Path, before: Option<PathBuf>, now: f64) -> f32 {
        if !self.tabbed() {
            self.before_tabs = before.map(|b| (b, now));
            return 0.0;
        }
        if let Some(t) = self.tabs.iter().find(|t| t.path == path) {
            return t.scroll;
        }
        let tab = Tab::new(path.to_path_buf(), true);
        match self.tabs.iter().position(|t| t.preview) {
            Some(i) => self.tabs[i] = tab,
            None => {
                let at = before.and_then(|b| self.tabs.iter().position(|t| t.path == b)).map_or(self.tabs.len(), |i| i + 1);
                self.tabs.insert(at, tab);
            }
        }
        self.save_tabs();
        0.0
    }

    /// Double-click in the list: open `path` in a tab that stays. The first time, the note that
    /// was open becomes the first tab.
    pub fn open_in_tab(&mut self, path: &Path, tx: &mut Tx) {
        if !self.tabbed() {
            // The note that was open before this double-click's first click replaced it; or,
            // if the click didn't change the note, the open one.
            let recent = self.before_tabs.take().filter(|(_, at)| tx.clock() - at < 1.0).map(|(b, _)| b);
            let first = recent.or_else(|| self.open.as_ref().map(|o| o.path.clone()));
            if let Some(first) = first.filter(|p| p != path && p.exists()) {
                self.tabs.push(Tab::new(first, false));
            }
            self.tabs.push(Tab::new(path.to_path_buf(), false));
        }
        self.open_note(path, tx);
        self.keep_tab(path);
    }

    /// A preview tab becomes one that stays.
    pub fn keep_tab(&mut self, path: &Path) {
        if let Some(t) = self.tabs.iter_mut().find(|t| t.path == path) {
            if t.preview {
                t.preview = false;
                self.save_tabs();
            }
        } else if self.tabbed() {
            let at = self.active_tab().map_or(self.tabs.len(), |i| i + 1);
            self.tabs.insert(at, Tab::new(path.to_path_buf(), false));
            self.save_tabs();
        }
    }

    /// A note or canvas was just made: with tabs, it gets a tab of its own beside this one.
    pub(crate) fn made_in_tab(&mut self, path: &Path, from: Option<PathBuf>) {
        if !self.tabbed() && !std::mem::take(&mut self.tabs_pending) {
            return;
        }
        let at = from.and_then(|f| self.tabs.iter().position(|t| t.path == f)).map_or(self.tabs.len(), |i| i + 1);
        self.tabs.retain(|t| t.path != path);
        self.tabs.insert(at.min(self.tabs.len()), Tab::new(path.to_path_buf(), false));
        self.save_tabs();
    }

    /// + or ⌘T: a new note in a new tab (the open note gets a tab too, if tabs are just starting).
    pub fn new_tab(&mut self, tx: &mut Tx) {
        if !self.tabbed()
            && let Some(open) = self.open.as_ref()
        {
            self.tabs.push(Tab::new(open.path.clone(), false));
        }
        if !self.tabbed() {
            // Nothing was open: the new note's tab is the first.
            self.tabs_pending = true;
        }
        self.new_note(tx);
    }

    /// Click on a tab, ⌘1…⌘9, ⌃⇥.
    pub fn select_tab(&mut self, i: usize, tx: &mut Tx) {
        let Some(path) = self.tabs.get(i).map(|t| t.path.clone()) else { return };
        if self.open.as_ref().is_some_and(|o| o.path == path) {
            return;
        }
        self.open_note(&path, tx);
        tx.scroll_into_view(list_key(&path));
    }

    /// ⌃⇥ and ⌃⇧⇥: the next or previous tab, round the end.
    pub fn step_tab(&mut self, by: isize, tx: &mut Tx) {
        let n = self.tabs.len() as isize;
        if n == 0 {
            return;
        }
        let at = self.active_tab().map_or(0, |i| i as isize);
        self.select_tab((at + by).rem_euclid(n) as usize, tx);
    }

    /// The x on a tab, a middle click, ⌘W: close tab `i`. Closing the open one shows its neighbour
    /// (the one after it, else before); closing the last one leaves no note open.
    pub fn close_tab(&mut self, i: usize, tx: &mut Tx) {
        if i >= self.tabs.len() {
            return;
        }
        let active = self.active_tab() == Some(i);
        if active {
            self.finish_inline(tx);
            self.flush(tx);
        }
        self.tabs.remove(i);
        if active {
            self.show_tab_near(i, tx);
        }
        self.save_tabs();
    }

    /// After the open tab went away: open the tab now at `i` (or the one before), or nothing.
    fn show_tab_near(&mut self, i: usize, tx: &mut Tx) {
        let next = self.tabs.get(i).or_else(|| i.checked_sub(1).and_then(|j| self.tabs.get(j))).map(|t| t.path.clone());
        match next {
            Some(path) => {
                // Not the open note any more, so `open_note` goes ahead.
                self.open = None;
                self.open_note(&path, tx);
            }
            None => {
                self.open = None;
                self.editor = rune::TextEdit::new("");
                self.mode = Mode::Read;
                self.drawings.clear();
            }
        }
    }

    /// ⌘W: the canvas sheet if it's up, else the open tab, else the window.
    pub fn close_tab_or_window(&mut self, tx: &mut Tx) {
        if self.canvas_open() {
            self.close_canvas(tx);
        } else if let Some(i) = self.active_tab() {
            self.close_tab(i, tx);
        } else if let Some(me) = self.this_win.clone() {
            self.flush(tx);
            me.close();
        }
    }

    /// Every tab but `i`.
    pub fn close_other_tabs(&mut self, i: usize, tx: &mut Tx) {
        let Some(keep) = self.tabs.get(i).cloned() else { return };
        self.select_tab(i, tx);
        self.tabs = vec![keep];
        self.save_tabs();
    }

    /// The tabs after `i`.
    pub fn close_tabs_right(&mut self, i: usize, tx: &mut Tx) {
        if self.active_tab().is_some_and(|a| a > i) {
            self.select_tab(i, tx);
        }
        self.tabs.truncate(i + 1);
        self.save_tabs();
    }

    /// A tab dragged from `from` to `to`.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || from == to {
            return;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to.min(self.tabs.len()), tab);
        self.save_tabs();
    }

    /// Files moved (a rename, a move to a folder, a renamed folder): tabs follow. `map` gives a
    /// path's new place, or `None` if it didn't move.
    pub fn retarget_tabs(&mut self, map: impl Fn(&Path) -> Option<PathBuf>) {
        let mut changed = false;
        for t in &mut self.tabs {
            if let Some(new) = map(&t.path) {
                t.path = new;
                changed = true;
            }
        }
        if let Some((b, at)) = self.before_tabs.clone()
            && let Some(new) = map(&b)
        {
            self.before_tabs = Some((new, at));
        }
        if changed {
            self.save_tabs();
        }
    }

    /// One file moved from `old` to `new`.
    pub fn tab_moved(&mut self, old: &Path, new: &Path) {
        self.retarget_tabs(|p| (p == old).then(|| new.to_path_buf()));
    }

    /// After a scan: tabs whose files are gone (trashed, deleted outside) close. If the open note
    /// was one of them, its neighbour opens.
    pub(crate) fn prune_tabs(&mut self) {
        if !self.tabbed() {
            return;
        }
        let before = self.tabs.len();
        let active = self.active_tab();
        self.tabs.retain(|t| t.path.exists());
        if self.tabs.len() != before {
            self.save_tabs();
            if let Some(i) = active
                && self.open.as_ref().is_some_and(|o| !o.path.exists())
            {
                self.open = None;
                let next = self.tabs.get(i).or_else(|| self.tabs.last()).map(|t| t.path.clone());
                if let Some(p) = next {
                    self.load_note(&p);
                }
            }
        }
    }

    fn save_tabs(&self) {
        if self.sticky {
            return;
        }
        let open = self.open.as_ref().map(|o| o.path.clone());
        store::save_tabs(&self.tabs.iter().filter(|t| !t.preview || Some(&t.path) == open.as_ref()).map(|t| t.path.clone()).collect::<Vec<_>>(), open.as_deref());
    }

    /// At launch: the tabs from last time that still exist, and the one that was open.
    pub(crate) fn restore_tabs(&mut self) -> Option<PathBuf> {
        let (paths, open) = store::load_tabs();
        self.tabs = paths.into_iter().filter(|p| p.starts_with(&self.store.dir) && p.exists()).map(|p| Tab::new(p, false)).collect();
        open.filter(|o| self.tabs.iter().any(|t| &t.path == o)).or_else(|| self.tabs.first().map(|t| t.path.clone()))
    }

    /// Remember which tab is open (after switching), so a relaunch comes back to it.
    pub(crate) fn tab_switched(&self) {
        if self.tabbed() {
            self.save_tabs();
        }
    }
}
