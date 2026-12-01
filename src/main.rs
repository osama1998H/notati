//! Notati: plain-file markdown notes on Rune.
//!
//! `cargo run` opens the window. Headless: `NOTATI_DIR=tests/fixtures/notes cargo run -- --snap
//! out.png --scene read` (scenes: read, edit, split, empty, search, drop, trash, text).

#![forbid(unsafe_code)]

mod blocks;
mod canvas;
mod canvases;
mod folders;
mod rich;
mod save;
mod settings;
mod state;
mod stickies;
mod store;
mod tabs;
mod theme;
mod view;

use std::rc::Rc;

use rune::{App, AppSpec, CloseResponse, Key, KeyEvent, MacWindowOptions, MenuItem, QuitResponse, Titlebar, Tx, WindowOptions, WindowSpec};

use state::{Mode, State};
use store::Store;

fn init() -> State {
    State::load(Store::resolve_dir())
}

/// Every shortcut, so they work the same from the menu bar and in headless scripts.
fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // The canvas sheet takes every key while it's up.
    if s.canvas_open() {
        return s.canvas_key(ev, tx);
    }
    let shift = ev.mods.shift;
    let digit = match &ev.key {
        Key::Command(c) => c.to_digit(10).filter(|d| (1..=9).contains(d)),
        _ => None,
    };
    if ev.key == Key::Tab && ev.mods.ctrl {
        s.step_tab(if shift { -1 } else { 1 }, tx);
    } else if let Some(d) = digit.filter(|_| s.tabbed()) {
        // ⌘1…⌘8 pick that tab, ⌘9 the last.
        let i = if d == 9 { s.tabs.len() - 1 } else { d as usize - 1 };
        s.select_tab(i, tx);
    } else if ev.is_command('t') {
        s.new_tab(tx);
    } else if ev.is_command('w') {
        s.close_tab_or_window(tx);
    } else if ev.is_command('n') && ev.mods.alt {
        s.new_canvas(tx);
    } else if ev.is_command('d') && shift {
        s.insert_canvas(tx);
    } else if ev.is_command('n') && shift {
        s.new_folder(tx);
    } else if ev.is_command('n') {
        s.new_note(tx);
    } else if ev.is_command('o') {
        s.ask_import(tx);
    } else if ev.is_command('s') && shift {
        s.ask_export(tx);
    } else if ev.is_command('s') {
        s.flush(tx);
    } else if ev.is_command('e') {
        s.toggle_edit(tx);
    } else if ev.is_command('\\') {
        s.toggle_split(tx);
    } else if ev.is_command('0') {
        s.sidebar = !s.sidebar;
    } else if ev.is_command('p') && shift {
        s.pin_sticky(tx);
    } else if ev.is_command('y') && shift {
        s.new_sticky(tx);
    } else if ev.is_command(',') {
        s.settings_open = !s.settings_open;
    } else if ev.is_command('r') {
        s.start_rename(tx);
    } else if ev.is_command('f') {
        s.focus_search(tx);
    } else if ev.key == Key::Backspace && ev.mods.cmd && s.open.is_some() {
        s.confirm_trash = true;
    } else {
        return false;
    }
    true
}

fn on_close_request(s: &mut State, tx: &mut Tx) -> CloseResponse {
    if leave(s, tx) { CloseResponse::Close } else { CloseResponse::Defer }
}

fn on_quit_request(s: &mut State, tx: &mut Tx) -> QuitResponse {
    if leave(s, tx) { QuitResponse::Quit } else { QuitResponse::Defer }
}

/// Save before closing. If the save fails, stay open once and say so; a second try leaves.
fn leave(s: &mut State, tx: &mut Tx) -> bool {
    s.flush(tx);
    s.flush_canvas(tx);
    let canvas_unsaved = s.canvas.as_ref().is_some_and(|c| c.save.is_dirty());
    if (!s.save.is_dirty() && !canvas_unsaved) || s.leave_armed {
        return true;
    }
    s.leave_armed = true;
    let what = if canvas_unsaved { "canvas" } else { "note" };
    s.say(tx, format!("Couldn't save this {what}. Close again to leave without saving."));
    false
}

fn menu(title: &str, shortcut: &str, menu: &str, f: fn(&mut State, &mut Tx)) -> MenuItem<State> {
    let item = MenuItem::new(title, f).menu(menu);
    if shortcut.is_empty() {
        return item;
    }
    let item = item.key_equivalent(shortcut.parse().unwrap_or_else(|_| panic!("bad shortcut {shortcut:?}")));
    // ââ« deletes to the line start in a text field: let the field have it first.
    // ⌘W goes to the window first too, so a sticky note closes itself, not a tab behind it.
    if shortcut == "cmd+backspace" || shortcut == "cmd+w" { item.keys_first() } else { item }
}

/// A menu action that waits while the canvas sheet is up (it would act on the note beneath).
macro_rules! note_action {
    ($f:expr) => {
        |s: &mut State, tx: &mut Tx| {
            if !s.canvas_open() {
                let f: fn(&mut State, &mut Tx) = $f;
                f(s, tx);
            }
        }
    };
}

fn menus() -> Vec<MenuItem<State>> {
    vec![
        // In the app menu, where macOS keeps it.
        MenuItem::new("Settings…", |s: &mut State, _| s.settings_open = !s.settings_open)
            .key_equivalent("cmd+,".parse().expect("valid shortcut")),
        menu("New Note", "cmd+n", "File", note_action!(|s, tx| s.new_note(tx))),
        menu("New Tab", "cmd+t", "File", note_action!(|s, tx| s.new_tab(tx))),
        menu("New Folder", "cmd+shift+n", "File", note_action!(|s, tx| s.new_folder(tx))),
        menu("New Canvas", "cmd+alt+n", "File", note_action!(|s, tx| s.new_canvas(tx))),
        menu("Insert Canvas in Note", "cmd+shift+d", "File", note_action!(|s, tx| s.insert_canvas(tx))),
        menu("Importâ¦", "cmd+o", "File", note_action!(|s, tx| s.ask_import(tx))),
        MenuItem::separator().menu("File"),
        menu("Close Tab", "cmd+w", "File", |s, tx| s.close_tab_or_window(tx)),
        menu("Save", "cmd+s", "File", |s, tx| {
            s.flush(tx);
            s.flush_canvas(tx);
        }),
        menu("Export Asâ¦", "cmd+shift+s", "File", note_action!(|s, tx| s.ask_export(tx))),
        menu("Rename Note", "cmd+r", "File", note_action!(|s, tx| s.start_rename(tx))),
        menu("Convert to Markdown", "", "File", note_action!(|s, tx| s.convert_to_markdown(tx))),
        MenuItem::separator().menu("File"),
        menu("Show in Finder", "", "File", note_action!(|s, tx| s.reveal_current(tx))),
        menu("Choose Notes Folderâ¦", "", "File", note_action!(|s, tx| s.ask_folder(tx))),
        MenuItem::separator().menu("File"),
        menu("Move to Trash", "cmd+backspace", "File", note_action!(|s, _tx| s.confirm_trash = s.open.is_some())),
        menu("Write / Read", "cmd+e", "View", note_action!(|s, tx| s.toggle_edit(tx))),
        menu("Side by Side", "cmd+\\", "View", note_action!(|s, tx| s.toggle_split(tx))),
        menu("Show Next Tab", "ctrl+tab", "View", note_action!(|s, tx| s.step_tab(1, tx))),
        menu("Show Previous Tab", "ctrl+shift+tab", "View", note_action!(|s, tx| s.step_tab(-1, tx))),
        menu("Show Notes List", "cmd+0", "View", |s, _| {
            // On the canvas sheet, ⌘0 shows the whole drawing.
            if s.canvas_open() { s.canvas_fit() } else { s.sidebar = !s.sidebar }
        }),
        MenuItem::submenu("Text Direction", vec![
            MenuItem::new("Automatic", |s: &mut State, _| s.set_text_dir(state::TextDir::Auto)),
            MenuItem::new("Right to Left", |s: &mut State, _| s.set_text_dir(state::TextDir::Rtl)),
            MenuItem::new("Left to Right", |s: &mut State, _| s.set_text_dir(state::TextDir::Ltr)),
        ])
        .menu("View"),
        MenuItem::separator().menu("View"),
        menu("Pin as Sticky Note", "cmd+shift+p", "View", note_action!(|s, tx| s.pin_sticky(tx))),
        menu("New Sticky Note", "cmd+shift+y", "View", note_action!(|s, tx| s.new_sticky(tx))),
        menu("Find Note", "cmd+f", "View", note_action!(|s, tx| s.focus_search(tx))),
    ]
}

/// Open the first note whose title contains `title` (headless scenes).
fn scene_open(s: &mut State, title: &str) {
    if let Some(n) = s.notes.iter().find(|n| n.title.contains(title)) {
        let path = n.path.clone();
        s.load_note(&path);
    }
}

type Scene = (&'static str, fn(&mut State));

const SCENES: &[Scene] = &[
    ("read", |s| scene_open(s, "Field notes")),
    ("edit", |s| {
        scene_open(s, "Field notes");
        s.mode = Mode::Edit;
    }),
    ("split", |s| {
        scene_open(s, "Field notes");
        s.mode = Mode::Split;
    }),
    ("text", |s| scene_open(s, "plain")),
    ("pictures", |s| scene_open(s, "Pictures")),
    ("formatting", |s| scene_open(s, "Formatting")),
    ("diagrams", |s| scene_open(s, "Diagrams")),
    ("settings", |s| {
        scene_open(s, "Field notes");
        s.settings_open = true;
    }),
    ("arabic-ltr", |s| {
        scene_open(s, "\u{0647}\u{0630}\u{0647}");
        if let Some(o) = &s.open {
            s.dirs.insert(o.path.clone(), state::TextDir::Ltr);
        }
    }),
    ("read-rtl", |s| {
        scene_open(s, "Field notes");
        if let Some(o) = &s.open {
            s.dirs.insert(o.path.clone(), state::TextDir::Rtl);
        }
    }),
    ("english-rtl", |s| {
        scene_open(s, "Formatting");
        if let Some(o) = &s.open {
            s.dirs.insert(o.path.clone(), state::TextDir::Rtl);
        }
    }),
    ("arabic", |s| scene_open(s, "هذه")),
    ("arabic-write", |s| {
        scene_open(s, "هذه");
        s.mode = Mode::Edit;
    }),
    ("inline", |s| {
        scene_open(s, "Field notes");
        let second = blocks::blocks(&s.editor.text)[1].clone();
        s.mode = Mode::Read;
        s.open_inline(second);
    }),
    ("empty", |s| {
        s.notes.clear();
        s.visible.clear();
        s.open = None;
    }),
    ("search", |s| {
        s.search = rune::TextEdit::new("done");
        s.refilter();
        scene_open(s, "Field notes");
    }),
    ("canvas-embed", |s| scene_open(s, "Release plan")),
    ("canvas-page", |s| scene_open(s, "Release flow")),
    ("canvas-edit", |s| {
        scene_open(s, "Release plan");
        let path = s.note_dir().join("Release flow.canvas.svg");
        let from = s.open.as_ref().map(|o| o.path.clone());
        let _ = s.start_canvas(&path, from);
    }),
    ("canvas-new", |s| {
        scene_open(s, "Release plan");
        let path = s.note_dir().join("Release flow.canvas.svg");
        if s.start_canvas(&path, None).is_ok()
            && let Some(c) = s.canvas.as_mut()
        {
            c.editor = crate::canvas::Editor::new(crate::canvas::Doc::new());
        }
    }),
    ("drop", |s| s.drop_over = true),
    ("trash", |s| s.confirm_trash = true),
    ("no-sidebar", |s| s.sidebar = false),
];

#[cfg(test)]
mod tests {
    #[test]
    fn every_menu_shortcut_parses() {
        assert!(super::menus().len() > 10);
    }
}

fn setup(s: &mut State, waker: rune::Waker) {
    s.math.set_waker(waker.clone());
    *s.scroll_link.waker.borrow_mut() = Some(waker.clone());
    s.images = Some(Rc::new(rune::ImageCache::new(waker)));
}

fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let math = s.math.changed();
    let synced = s.mode == Mode::Split && s.scroll_link.sync(tx);
    let images = s.images_landed();
    let caret = s.place_pending_caret(tx);
    let toc = s.scroll_link.toc_changed.replace(false);
    s.tick(now, tx) || math || synced || images || caret || toc
}

/// A sticky note's keys: ⌘↩, ⌘S or ⌘W save and close it; ⌘N or ⇧⌘Y open another beside it.
fn sticky_keys(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if (ev.key == Key::Enter && ev.mods.cmd) || ev.is_command('s') || ev.is_command('w') {
        s.unpin(tx);
    } else if (ev.is_command('n') && !ev.mods.shift) || (ev.is_command('y') && ev.mods.shift) {
        s.new_sticky(tx);
    } else {
        return false;
    }
    true
}

const STICKY_SCENES: &[Scene] = &[("sticky", |s| {
    let dir = s.store.dir.clone();
    if let Some(path) = Store::new(dir).scan().ok().and_then(|n| n.into_iter().find(|n| n.title == "Groceries")).map(|n| n.path) {
        s.load_note(&path);
        s.notes = vec![store::describe(path.clone(), &s.editor.text, std::time::SystemTime::now(), store::Kind::Markdown)];
    }
})];

fn main() {
    rune::run_windows(|_displays| {
        let spec = AppSpec::<State> {
            min_size: Some((640.0, 420.0)),
            scenes: SCENES,
            setup: Some(setup),
            poll: Some(poll),
            on_key: Some(on_key),
            ..AppSpec::new("Notati", (1180.0, 780.0), init, view::view)
        };
        // Load once, before the window. The title bar stays empty: the toolbar shows the note's
        // title, so macOS draws no file name or file icon there.
        let state = init();
        let scheme = state.settings.appearance.scheme();
        // Closing the window hides it (the app stays in the Dock, stickies stay up); clicking the
        // Dock icon brings it back. ⌘Q quits.
        let main = App::new(spec)
            .keep_running()
            .color_scheme(scheme)
            .macos_window(MacWindowOptions::default().show_title(false))
            .titlebar(Titlebar::new(view::TOP_BAND))
            .on_open_files(|s, files, tx| s.import(files, tx))
            .on_close_request(on_close_request)
            .on_quit_request(on_quit_request)
            .on_focus(|s, focused, _| {
                if focused {
                    s.reload_if_changed_outside();
                }
            });
        let main = menus().into_iter().fold(main, App::menu_item);

        // Sticky notes: small windows above every app, on every desktop, hidden until used.
        let floating = || {
            WindowOptions {
                visible: false,
                borderless: true,
                transparent: true,
                resizable: true,
                always_on_top: true,
                min_size: Some((220.0, 160.0)),
                ..Default::default()
            }
            .macos(
                MacWindowOptions::default()
                    // Floating level, on every Space, and over full-screen apps.
                    .level(3)
                    .collection_behavior((1 << 0) | (1 << 8))
                    .corner_radius(12.0)
                    .shadow(true),
            )
        };
        let stickies: Vec<App<State>> = (0..stickies::COUNT)
            .map(|_| {
                let spec = AppSpec::<State> {
                    min_size: Some((220.0, 160.0)),
                    scenes: STICKY_SCENES,
                    setup: Some(setup),
                    poll: Some(poll),
                    on_key: Some(sticky_keys),
                    ..AppSpec::new("Sticky note", (340.0, 400.0), || State::sticky_window(Store::resolve_dir()), view::sticky_view)
                };
                // Closing a sticky any way (Window → Close too) is the same as Done.
                App::new(spec).color_scheme(scheme).on_quit_request(on_quit_request).on_close_request(|s, tx| {
                    s.unpin(tx);
                    CloseResponse::Close
                })
            })
            .collect();

        let main_h = main.handle();
        let sticky_hs: Vec<_> = stickies.iter().map(App::handle).collect();
        let (mh, shs) = (main_h.clone(), sticky_hs.clone());
        // Clicking the Dock icon brings the notes window back, whatever stickies are up.
        let main = main
            .on_reopen(|s, _, _| {
                s.show_main();
                true
            })
            .init(move || {
                let mut s = state;
                s.this_win = Some(mh);
                s.slots = vec![Default::default(); shs.len()];
                s.stickies = shs;
                s
            });

        let mut windows: Vec<rune::AnyWindowSpec> = vec![WindowSpec::from_app("notes", main).into()];
        for (i, sticky) in stickies.into_iter().enumerate() {
            let (me, main_h) = (sticky_hs[i].clone(), main_h.clone());
            let sticky = sticky.init(move || {
                let mut s = State::sticky_window(Store::resolve_dir());
                (s.this_win, s.peer_win, s.sticky_slot) = (Some(me), Some(main_h), i);
                s
            });
            // The first keeps its old key, so headless scripts can still pick it.
            let key = if i == 0 { "sticky".to_string() } else { format!("sticky-{}", i + 1) };
            windows.push(WindowSpec::from_app(key, sticky).configured_options(floating()).into());
        }
        windows
    });
}
