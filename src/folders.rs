//! Folders: real subfolders of the notes folder, shown as a tree in the list.
//!
//! In each folder, its subfolders come first (by name), then its notes (newest first). A folder
//! row opens and closes; which ones are closed is remembered. New notes, folders and imports go
//! to the folder picked in the list, else to the open note's folder, else to the top.

use std::path::{Path, PathBuf};

use rune::{TextEdit, Tx};

use crate::state::{State, list_key};
use crate::store;

#[cfg(test)]
#[path = "folders_tests.rs"]
mod tests;

/// Height of a folder row and a note row in the list, in points.
pub const FOLDER_H: f32 = 34.0;
pub const NOTE_H: f32 = 34.0;

#[derive(Clone, Debug, PartialEq, Hash)]
pub enum ListRow {
    Folder { rel: PathBuf, depth: usize, notes: usize, open: bool },
    Note { idx: usize, depth: usize },
}

impl ListRow {
    pub fn note(&self) -> Option<usize> {
        match self {
            ListRow::Note { idx, .. } => Some(*idx),
            ListRow::Folder { .. } => None,
        }
    }

    pub fn height(&self) -> f32 {
        match self {
            ListRow::Folder { .. } => FOLDER_H,
            ListRow::Note { .. } => NOTE_H,
        }
    }
}

/// A folder's name as shown: its last path component.
pub fn folder_name(rel: &Path) -> String {
    rel.file_name().and_then(|n| n.to_str()).unwrap_or("Notes").to_string()
}

impl State {
    /// The list in tree order: each folder's subfolders (each followed by its contents when
    /// open), then its notes.
    pub fn tree_rows(&self) -> Vec<ListRow> {
        let mut by_folder: std::collections::HashMap<PathBuf, Vec<usize>> = Default::default();
        for (i, n) in self.notes.iter().enumerate() {
            by_folder.entry(self.store.folder_of(&n.path)).or_default().push(i);
        }
        let count = |rel: &Path| by_folder.iter().filter(|(f, _)| f.starts_with(rel)).map(|(_, v)| v.len()).sum::<usize>();
        self.subtree(Path::new(""), 0, &by_folder, &count)
    }

    fn subtree(
        &self,
        dir: &Path,
        depth: usize,
        by_folder: &std::collections::HashMap<PathBuf, Vec<usize>>,
        count: &dyn Fn(&Path) -> usize,
    ) -> Vec<ListRow> {
        let mut out = Vec::new();
        for sub in self.folders.iter().filter(|f| f.parent() == Some(dir)) {
            let open = !self.collapsed.contains(sub);
            out.push(ListRow::Folder { rel: sub.clone(), depth, notes: count(sub), open });
            if open {
                out.extend(self.subtree(sub, depth + 1, by_folder, count));
            }
        }
        for &idx in by_folder.get(dir).map(Vec::as_slice).unwrap_or(&[]) {
            out.push(ListRow::Note { idx, depth });
        }
        out
    }

    /// Where new notes, folders and imports go.
    pub fn target_folder(&self) -> PathBuf {
        if let Some(f) = &self.folder_focus {
            return f.clone();
        }
        self.open.as_ref().map(|o| self.store.folder_of(&o.path)).unwrap_or_default()
    }

    /// Open every folder on the way to `rel`, so what's inside it shows.
    pub fn reveal_folder(&mut self, rel: &Path) {
        let mut changed = false;
        for a in rel.ancestors() {
            changed |= self.collapsed.remove(a);
        }
        if changed {
            store::save_collapsed(&self.collapsed);
        }
    }

    /// A folder row was clicked: pick it, and open or close it.
    pub fn press_folder(&mut self, rel: &Path) {
        self.folder_focus = Some(rel.to_path_buf());
        if !self.collapsed.remove(rel) {
            self.collapsed.insert(rel.to_path_buf());
        }
        store::save_collapsed(&self.collapsed);
        self.refilter();
    }

    /// ⌘⇧N: a new folder in the target folder, its name ready to type.
    pub fn new_folder(&mut self, tx: &mut Tx) {
        let parent = self.target_folder();
        match self.store.create_folder(&parent, "New Folder") {
            Ok(rel) => {
                self.search.clear();
                self.reveal_folder(&parent);
                // New notes go into the folder just made.
                self.folder_focus = Some(rel.clone());
                self.rescan();
                self.start_folder_rename(&rel, tx);
                tx.scroll_into_view(folder_key(&rel));
            }
            Err(e) => self.say(tx, format!("Couldn't create a folder: {e}")),
        }
    }

    pub fn start_folder_rename(&mut self, rel: &Path, tx: &mut Tx) {
        let mut edit = TextEdit::new(folder_name(rel));
        edit.set_selection(0, edit.text.len());
        edit.focused = true;
        self.folder_edit = edit;
        self.renaming_folder = Some(rel.to_path_buf());
        tx.focus("folder-edit", false);
    }

    /// Enter (or clicking away) in a folder's name field.
    pub fn commit_folder_rename(&mut self, tx: &mut Tx) {
        let Some(old) = self.renaming_folder.take() else { return };
        let name = self.folder_edit.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() || name == folder_name(&old) {
            return;
        }
        self.flush(tx);
        match self.store.rename_folder(&old, &name) {
            Ok(new) => self.folder_moved(&old, &new),
            Err(e) => self.say(tx, format!("Couldn't rename the folder: {e}")),
        }
    }

    pub fn cancel_folder_rename(&mut self) {
        self.renaming_folder = None;
    }

    /// Paths under `old` now live under `new`: the open note, the picked folder, closed folders.
    fn folder_moved(&mut self, old: &Path, new: &Path) {
        let remap = |p: &Path| -> Option<PathBuf> { p.strip_prefix(old).ok().map(|rest| new.join(rest)) };
        if let Some(open) = self.open.as_mut()
            && let Some(rest) = open.path.strip_prefix(self.store.dir.join(old)).ok().map(Path::to_path_buf)
        {
            open.path = self.store.dir.join(new).join(rest);
            open.disk_mtime = store::modified(&open.path);
        }
        if let Some(f) = self.folder_focus.as_ref().and_then(|f| remap(f)) {
            self.folder_focus = Some(f);
        }
        self.collapsed = self.collapsed.iter().map(|c| remap(c).unwrap_or_else(|| c.clone())).collect();
        let (from, to) = (self.store.dir.join(old), self.store.dir.join(new));
        self.retarget_tabs(|p| p.strip_prefix(&from).ok().map(|rest| to.join(rest)));
        store::save_collapsed(&self.collapsed);
        self.rescan();
    }

    /// Ask before a folder and its notes go to the trash.
    pub fn ask_trash_folder(&mut self, rel: &Path) {
        self.confirm_folder_trash = Some(rel.to_path_buf());
    }

    pub fn trash_folder(&mut self, tx: &mut Tx) {
        let Some(rel) = self.confirm_folder_trash.take() else { return };
        self.finish_inline(tx);
        self.flush(tx);
        let inside = self.open.as_ref().is_some_and(|o| o.path.starts_with(self.store.dir.join(&rel)));
        match self.store.trash_folder(&rel) {
            Ok(_) => {
                if inside {
                    self.open = None;
                    self.editor = TextEdit::new("");
                }
                if self.folder_focus.as_ref().is_some_and(|f| f.starts_with(&rel)) {
                    self.folder_focus = None;
                }
                self.rescan();
                if self.open.is_none()
                    && let Some(p) = self.tabs.first().map(|t| t.path.clone())
                {
                    self.load_note(&p);
                } else if self.open.is_none()
                    && let Some(&i) = self.visible.first()
                {
                    let path = self.notes[i].path.clone();
                    self.load_note(&path);
                }
                self.say(tx, format!("Moved “{}” to the .trash folder", folder_name(&rel)));
            }
            Err(e) => self.say(tx, format!("Couldn't move the folder to trash: {e}")),
        }
    }

    /// Move a note into folder `to` (relative; empty for the top).
    pub fn move_note_to(&mut self, note: &Path, to: &Path, tx: &mut Tx) {
        if self.store.folder_of(note) == to {
            return;
        }
        let is_open = self.open.as_ref().is_some_and(|o| o.path == note);
        if is_open {
            self.finish_inline(tx);
            self.flush(tx);
        }
        match self.store.move_note(note, to) {
            Ok(dest) => {
                self.tab_moved(note, &dest);
                if is_open && let Some(open) = self.open.as_mut() {
                    open.path = dest.clone();
                    open.disk_mtime = store::modified(&dest);
                }
                self.reveal_folder(to);
                self.rescan();
                tx.scroll_into_view(list_key(&dest));
                let place = if to.as_os_str().is_empty() { "the top level".to_string() } else { folder_name(to) };
                self.say(tx, format!("Moved to {place}"));
            }
            Err(e) => self.say(tx, format!("Couldn't move the note: {e}")),
        }
    }

    /// While a note is dragged in the list: the folder under the pointer, from its height in
    /// the list (`y`, in list points). A note row means that note's folder.
    pub fn drop_folder_at(&self, y: f32) -> Option<PathBuf> {
        if !self.search.text.trim().is_empty() {
            return None;
        }
        let mut top = 0.0;
        for row in &self.rows {
            let h = row.height();
            if y >= top && y < top + h {
                return Some(match row {
                    ListRow::Folder { rel, .. } => rel.clone(),
                    ListRow::Note { idx, .. } => self.store.folder_of(&self.notes[*idx].path),
                });
            }
            top += h;
        }
        // Below the last row: the top level.
        (y >= top).then(PathBuf::new)
    }

    /// The top of row `i` in the list, in list points.
    pub fn row_top(&self, i: usize) -> f32 {
        self.rows[..i.min(self.rows.len())].iter().map(ListRow::height).sum()
    }

    /// The folder a note row's context menu "Move to" offers: the top, then every folder.
    pub fn move_targets(&self) -> Vec<(String, PathBuf)> {
        std::iter::once(("Top level".to_string(), PathBuf::new()))
            .chain(self.folders.iter().map(|f| (f.to_string_lossy().replace('/', " / "), f.clone())))
            .collect()
    }
}

/// Stable key for a folder's row in the list.
pub fn folder_key(rel: &Path) -> String {
    format!("folder:{}", rel.display())
}
