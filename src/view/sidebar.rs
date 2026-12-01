//! Search, the note list as a folder tree, and the folder it all lives in.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rune::{Direction, El, GrowthSpec, Key, KeyEvent, Phase, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, row, spacer, text, text_input};

use crate::folders::{FOLDER_H, ListRow, NOTE_H, folder_key, folder_name};
use crate::state::{State, list_key};
use crate::store::{Kind, NoteMeta};
use crate::theme::{self, Sz, Tokens};

/// Height of the drawn titlebar band (the window's traffic lights sit in it).
pub const TOP_BAND: f32 = 48.0;
/// Indent per folder level, in points.
const INDENT: f32 = 14.0;

pub fn sidebar(s: &State, t: &Tokens) -> El {
    let search = text_input(&s.search, theme::UI.lh(20.0)).key("search").label("Search notes").single_line().grow(1.0)
        .color(t.ink).placeholder("Search notes", t.graphite).dir(Direction::Auto)
        .on_edit(|s: &mut State| &mut s.search)
        .on_input_change(|s: &mut State, _| s.refilter())
        .on_input_key(search_keys)
        .on_submit(|s: &mut State, tx| {
            if let Some(&i) = s.visible.first() {
                let path = s.notes[i].path.clone();
                s.open_note(&path, tx);
            }
        });
    let search_box = row().h(30.0).px(10.0).radius(7.0).center_y().fill(t.sheet).border(1.0, t.rule).child(search);
    // A drawn plus: two hairline bars, crisp at any scale.
    let plus = el().size(12.0, 12.0)
        .child(el().pin(Some(0.0), Some(5.25), None, None).w(12.0).h(1.5).radius(0.75).fill(t.ink))
        .child(el().pin(Some(5.25), Some(0.0), None, None).w(1.5).h(12.0).radius(0.75).fill(t.ink));
    // + offers what can be made: a note, a canvas, a folder.
    let new_note = el().key("new-note").role("button").label("New").help("New note or canvas").focusable(true)
        .size(28.0, 28.0).radius(7.0).center().hover_fill(t.hover)
        .child(plus)
        .on_press_tx(|_: &mut State, tx| new_menu(tx));
    let new_folder = el().key("new-folder").role("button").label("New folder").help("New folder  ⌘⇧N").focusable(true)
        .size(28.0, 28.0).radius(7.0).center().hover_fill(t.hover)
        .child(folder_glyph(t.ink, true))
        .on_press_tx(|s: &mut State, tx| s.new_folder(tx));

    // The top band holds the window's traffic lights on the left; it drags the window.
    let band = row().h(TOP_BAND).pl(80.0).pr(10.0).gap(2.0).center_y().window_drag()
        .child(spacer()).child(new_folder).child(new_note);
    let header = row().px(12.0).pb(10.0).child(search_box.grow(1.0));

    let list = if s.rows.is_empty() {
        let msg = if s.search.text.trim().is_empty() { "No notes yet" } else { "Nothing matches" };
        col().grow(1.0).px(20.0).pt(16.0).child(text(msg).font(theme::UI).color(t.graphite))
    } else {
        let t = *t;
        col().key("list-scroll").w_full().grow(1.0).scroll(ScrollSpec::default()).scroll_edge_fade(12.0).child(
            col().key("list").w_full().px(8.0).pb(8.0).growth(GrowthSpec::default())
                .virtual_rows(
                    s.rows.len(),
                    NOTE_H,
                    |s: &State, i| match &s.rows[i] {
                        ListRow::Folder { rel, .. } => folder_key(rel).into(),
                        ListRow::Note { idx, .. } => list_key(&s.notes[*idx].path).into(),
                    },
                    move |s: &State, i| match &s.rows[i] {
                        ListRow::Folder { rel, depth, notes, open } => folder_row(s, rel, *depth, *notes, *open, &t),
                        ListRow::Note { idx, depth } => note_row(s, &s.notes[*idx], *depth, s.row_top(i), &t),
                    },
                )
                .virtual_rows_version(s.list_version),
        )
    };

    let folder = s.store.dir.file_name().and_then(|n| n.to_str()).unwrap_or("Notes").to_string();
    let canvases = s.notes.iter().filter(|n| n.kind == Kind::Canvas).count();
    let count = match (s.notes.len() - canvases, canvases) {
        (1, 0) => "1 note".to_string(),
        (n, 0) => format!("{n} notes"),
        (n, c) => format!("{n} {} · {c} {}", if n == 1 { "note" } else { "notes" }, if c == 1 { "canvas" } else { "canvases" }),
    };
    // Dropping a note on the footer moves it to the top level.
    let to_top = s.drag_note.is_some() && s.drop_target.as_ref().is_some_and(|d| d.as_os_str().is_empty());
    let footer = row().px(14.0).h(38.0).gap(8.0).center_y().fill(if to_top { t.highlighter.alpha(0.25) } else { rune::Color::TRANSPARENT })
        .child(col().grow(1.0).shrink()
            .child(text(folder).font(theme::UI_STRONG.sz(12.0)).color(t.ink).truncate())
            .child(text(count).font(theme::UI_SMALL.sz(11.0).lh(14.0)).color(t.graphite)))
        .child(small_button("import", "Import…", "Import .md or .txt files  ⌘O", t)
            .on_press_tx(|s: &mut State, tx| s.ask_import(tx)));

    col().key("sidebar").w(s.sidebar_w).h_full().fill(t.paper)
        .child(band)
        .child(header)
        .child(list)
        .child(el().h(1.0).w_full().fill(t.rule))
        .child(footer)
}

/// A folder outline, drawn so it stays crisp: a body with a tab, and a small plus if `plus`.
fn folder_glyph(c: rune::Color, plus: bool) -> El {
    let mut g = el().size(16.0, 13.0)
        .child(el().pin(Some(1.0), Some(0.0), None, None).w(6.0).h(3.0).radius(1.2).fill(c))
        .child(el().pin(Some(0.0), Some(2.0), None, None).w(16.0).h(11.0).radius(2.5).border(1.4, c));
    if plus {
        g = g.child(el().pin(Some(5.0), Some(7.1), None, None).w(6.0).h(1.3).radius(0.65).fill(c))
            .child(el().pin(Some(7.35), Some(4.8), None, None).w(1.3).h(6.0).radius(0.65).fill(c));
    }
    g
}

/// A canvas in the list: a box and a circle, small, beside its name.
pub(super) fn canvas_glyph(c: rune::Color) -> El {
    rune::canvas(
        rune::Shape::new()
            .stroke_with(vec![[1.0, 2.0], [8.0, 2.0], [8.0, 7.5], [1.0, 7.5]], true, 1.2, rune::LineCap::Round, c)
            .stroke_with(crate::canvas::model::ellipse_points([6.5, 6.0, 12.5, 12.0]), true, 1.2, rune::LineCap::Round, c),
    )
    .size(13.0, 13.0)
    .mr(-2.0)
}

/// A disclosure arrow from two short bars; it turns down when the folder is open.
fn chevron(open: bool, c: rune::Color) -> El {
    el().size(10.0, 10.0).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }).motion(rune::Spring::new(0.25, 0.0))
        .child(el().pin(Some(2.0), Some(2.6), None, None).w(5.5).h(1.5).radius(0.75).fill(c).rotate(std::f32::consts::FRAC_PI_4))
        .child(el().pin(Some(2.0), Some(5.9), None, None).w(5.5).h(1.5).radius(0.75).fill(c).rotate(-std::f32::consts::FRAC_PI_4))
}

fn folder_row(s: &State, rel: &Path, depth: usize, notes: usize, open: bool, t: &Tokens) -> El {
    let picked = s.folder_focus.as_deref() == Some(rel);
    let target = s.drag_note.is_some() && s.drop_target.as_deref() == Some(rel);
    let renaming = s.renaming_folder.as_deref() == Some(rel);
    let (press, double, menu) = (rel.to_path_buf(), rel.to_path_buf(), rel.to_path_buf());

    let name: El = if renaming {
        text_input(&s.folder_edit, theme::UI_STRONG).key("folder-edit").label("Folder name").single_line().grow(1.0).shrink()
            .color(t.ink).selection_color(t.selection)
            .on_edit(|s: &mut State| &mut s.folder_edit)
            .on_submit(|s: &mut State, tx| s.commit_folder_rename(tx))
            .on_input_key(|s: &mut State, ev, _| {
                if ev.key == Key::Escape {
                    s.cancel_folder_rename();
                    return true;
                }
                false
            })
            .on_focus_change(|s: &mut State, focused, tx| {
                if !focused {
                    s.commit_folder_rename(tx);
                }
            })
    } else {
        text(folder_name(rel)).font(theme::UI_STRONG).color(t.ink).truncate().dir(Direction::Auto).grow(1.0).shrink()
    };
    let body = row().w_full().h_full().radius(7.0).pl(8.0 + depth as f32 * INDENT).pr(10.0).gap(7.0).center_y()
        .fill(if target { t.highlighter.alpha(0.35) } else if picked { t.hover } else { rune::Color::TRANSPARENT })
        .border(1.0, if target { t.highlighter } else { rune::Color::TRANSPARENT })
        .hover_fill(if target { t.highlighter.alpha(0.35) } else { t.hover })
        .child(chevron(open, t.graphite))
        .child(folder_glyph(t.graphite, false))
        .child(name)
        .child(text(notes.to_string()).font(theme::UI_SMALL.sz(11.0)).color(t.graphite));
    row().key(folder_key(rel)).role("treeitem").label(folder_name(rel)).checked(open).focusable(true)
        .w_full().h(FOLDER_H).py(2.0)
        .child(body)
        .on_press(move |s: &mut State| s.press_folder(&press))
        .on_double_press_tx(move |s: &mut State, tx| s.start_folder_rename(&double, tx))
        .on_secondary_press(move |_: &mut State, p, tx| folder_menu(menu.clone(), p, tx))
}

fn note_row(s: &State, n: &NoteMeta, depth: usize, top: f32, t: &Tokens) -> El {
    let selected = s.open.as_ref().is_some_and(|o| o.path == n.path);
    let dragging = s.drag_note.as_ref() == Some(&n.path);
    let (open, drag, menu, double) = (n.path.clone(), n.path.clone(), n.path.clone(), n.path.clone());
    // Searching flattens the tree: say which folder each result is in.
    let folder = s.store.folder_of(&n.path);
    let place = if !s.search.text.trim().is_empty() && !folder.as_os_str().is_empty() {
        text(folder.to_string_lossy().replace('/', " / ")).font(theme::UI_SMALL.sz(11.0)).color(t.graphite).truncate().shrink()
    } else {
        el()
    };
    // Just the title: one quiet line per note.
    row().key(list_key(&n.path)).role("button").label(n.title.clone()).checked(selected).focusable(true)
        .w_full().h(NOTE_H).py(2.0).opacity(if dragging { 0.45 } else { 1.0 })
        .child(
            // Auto: a row whose title is Arabic or Hebrew lays out right to left.
            row().w_full().h_full().radius(7.0).pl(12.0 + depth as f32 * INDENT).pr(12.0).gap(8.0).center_y().dir(Direction::Auto)
                .fill(if selected { t.sheet } else { rune::Color::TRANSPARENT })
                .border(1.0, if selected { t.rule } else { rune::Color::TRANSPARENT })
                .hover_fill(if selected { t.sheet } else { t.hover })
                .child(if n.kind == Kind::Canvas { canvas_glyph(t.graphite) } else { el() })
                .child(text(n.title.clone()).font(if selected { theme::UI_STRONG } else { theme::UI }).color(t.ink).truncate().grow(1.0).shrink())
                .child(place)
                .child(text(relative_time(n.modified)).font(theme::UI_SMALL.sz(11.0)).color(t.graphite)),
        )
        .on_press_tx(move |s: &mut State, tx| s.open_note(&open, tx))
        // A double-click opens it in a tab (the first one starts the tabs).
        .on_double_press_tx(move |s: &mut State, tx| s.open_in_tab(&double, tx))
        // Drag a note onto a folder (or the footer) to move it there.
        .on_drag(move |s: &mut State, d, tx| match d.phase {
            Phase::Down => {
                s.drag_note = None;
                s.drop_target = None;
            }
            Phase::Move => {
                if s.drag_note.is_none() && (d.dx.abs() > 4.0 || d.dy.abs() > 4.0) {
                    s.drag_note = Some(drag.clone());
                }
                if s.drag_note.is_some() {
                    s.drop_target = s.drop_folder_at(top + d.y);
                }
            }
            Phase::Up => {
                if let (Some(note), Some(to)) = (s.drag_note.take(), s.drop_target.take()) {
                    s.move_note_to(&note, &to, tx);
                }
            }
        })
        .on_secondary_press(move |s: &mut State, p, tx| note_menu(s, menu.clone(), p, tx))
}

/// The + button's menu.
fn new_menu(tx: &mut Tx) {
    let menu = PopupMenu::new()
        .item(PopupItem::new("note", "New Note"))
        .item(PopupItem::new("canvas", "New Canvas"))
        .separator()
        .item(PopupItem::new("folder", "New Folder"));
    tx.popup_menu(menu, "new-note", |s: &mut State, picked, tx| match picked.map(|p| p.to_string()).as_deref() {
        Some("note") => s.new_note(tx),
        Some("canvas") => s.new_canvas(tx),
        Some("folder") => s.new_folder(tx),
        _ => {}
    });
}

fn note_menu(s: &State, path: PathBuf, press: rune::PointerPress, tx: &mut Tx) {
    let here = s.store.folder_of(&path);
    let targets = s.move_targets();
    let mut move_to = PopupMenu::new();
    for (i, (label, rel)) in targets.iter().enumerate() {
        move_to = move_to.item(PopupItem::new(format!("move:{i}"), label.clone()).enabled(*rel != here));
    }
    let canvas = Kind::of(&path) == Some(Kind::Canvas);
    // A canvas can go into the note that's open (not into itself, nor into a .txt).
    let into_note = canvas && s.open.as_ref().is_some_and(|o| o.kind == Kind::Markdown);
    let mut menu = PopupMenu::new().item(PopupItem::new("open", "Open"));
    menu = if canvas {
        menu.item(PopupItem::new("draw", "Edit Canvas"))
            .item(PopupItem::new("embed", "Insert into Open Note").enabled(into_note))
    } else {
        menu.item(PopupItem::new("pin", "Pin as Sticky Note"))
    };
    let menu = menu
        .item(PopupItem::new("rename", "Rename…"))
        .submenu("Move to", move_to)
        .separator()
        .item(PopupItem::new("trash", "Move to Trash…"));
    tx.popup_menu(menu, press, move |s: &mut State, picked, tx| {
        let Some(id) = picked.map(|p| p.to_string()) else { return };
        if let Some(i) = id.strip_prefix("move:").and_then(|i| i.parse::<usize>().ok()) {
            if let Some((_, to)) = targets.get(i) {
                s.move_note_to(&path, to, tx);
            }
            return;
        }
        if id == "embed" {
            s.embed_canvas(&path, tx);
            return;
        }
        s.open_note(&path, tx);
        match id.as_str() {
            "draw" => s.edit_open_canvas(tx),
            "pin" => s.pin_sticky(tx),
            "rename" => s.start_rename(tx),
            "trash" => s.confirm_trash = true,
            _ => {}
        }
    });
}

fn folder_menu(rel: PathBuf, press: rune::PointerPress, tx: &mut Tx) {
    let menu = PopupMenu::new()
        .item(PopupItem::new("new-note", "New Note Here"))
        .item(PopupItem::new("new-canvas", "New Canvas Here"))
        .item(PopupItem::new("new-folder", "New Folder Inside"))
        .separator()
        .item(PopupItem::new("rename", "Rename…"))
        .item(PopupItem::new("trash", "Move to Trash…"));
    tx.popup_menu(menu, press, move |s: &mut State, picked, tx| {
        let Some(id) = picked.map(|p| p.to_string()) else { return };
        match id.as_str() {
            "new-note" => {
                s.folder_focus = Some(rel.clone());
                s.new_note(tx);
            }
            "new-canvas" => {
                s.folder_focus = Some(rel.clone());
                s.new_canvas(tx);
            }
            "new-folder" => {
                s.folder_focus = Some(rel.clone());
                s.new_folder(tx);
            }
            "rename" => s.start_folder_rename(&rel, tx),
            "trash" => s.ask_trash_folder(&rel),
            _ => {}
        }
    });
}

fn small_button(key: &'static str, label: &'static str, help: &'static str, t: &Tokens) -> El {
    row().key(key).role("button").label(label).help(help).focusable(true).h(26.0).px(10.0).radius(7.0).center_y()
        .hover_fill(t.hover).border(1.0, t.rule)
        .child(text(label).font(theme::UI.sz(12.0)).color(t.ink))
}

/// Up/Down in the search field move through the results.
fn search_keys(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let step: isize = match ev.key {
        Key::Down => 1,
        Key::Up => -1,
        Key::Escape => {
            s.search.clear();
            s.refilter();
            return true;
        }
        _ => return false,
    };
    if s.visible.is_empty() {
        return true;
    }
    let cur = s.open.as_ref().and_then(|o| s.visible.iter().position(|&i| s.notes[i].path == o.path));
    let next = match cur {
        Some(c) => (c as isize + step).clamp(0, s.visible.len() as isize - 1) as usize,
        None => 0,
    };
    let path = s.notes[s.visible[next]].path.clone();
    s.open_note(&path, tx);
    tx.scroll_into_view(list_key(&path));
    true
}

/// Short, quiet ages for the list: "Now", "12m", "3h", "Yesterday", "6d", "14w".
fn relative_time(t: SystemTime) -> String {
    let Ok(age) = SystemTime::now().duration_since(t) else { return "Now".into() };
    let mins = age.as_secs() / 60;
    match mins {
        0 => "Now".into(),
        1..=59 => format!("{mins}m"),
        60..=1439 => format!("{}h", mins / 60),
        1440..=2879 => "Yesterday".into(),
        2880..=20159 => format!("{}d", mins / 1440),
        _ => format!("{}w", mins / 10080),
    }
}
