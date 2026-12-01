//! The window: sidebar on the left, the open note on the right.

mod canvas;
mod drawing;
mod editor;
mod handle;
mod outline;
mod reader;
mod settings;
mod sidebar;
mod sticky;
mod tabs;
mod toolbar;

pub use sidebar::TOP_BAND;
pub use sticky::sticky_view;

use rune::{Color, Cx, El, Phase, col, el, row, spacer, text};

use crate::state::{Handle, Mode, SIDEBAR_DEFAULT, SPLIT_DEFAULT, State};
use crate::store::EXTENSIONS;
use crate::theme::{self, Sz, Tokens};

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = s.settings.appearance.dark(cx.system_dark());
    let t = tokens_for(s, theme::tokens(dark));
    let k = theme::kit(dark);
    let split_w = cx.layout_size("split").map(|[w, _]| w);

    let content = if s.open.is_none() { empty(s, &t) } else { note(s, cx, &t, k, split_w) };
    let mut main = col().key("main").grow(1.0).min_w(0.0).h_full().fill(t.sheet)
        .child(toolbar::toolbar(s, &t));
    if s.tabbed() {
        main = main.child(tabs::bar(s, cx, &t));
    }
    let main = main.child(content);

    let mut body = row().key("body").w_full().grow(1.0);
    if s.sidebar {
        body = body.child(sidebar::sidebar(s, &t)).child(main).child(handle::divider(
            "sidebar-handle",
            "Resize notes list",
            s.sidebar_w,
            Handle::Sidebar,
            s,
            &t,
            |s: &mut State, d, _| match d.phase {
                Phase::Down if d.clicks >= 2 => {
                    s.set_sidebar_width(SIDEBAR_DEFAULT);
                    s.drag_done();
                }
                Phase::Down => {
                    d.data = s.sidebar_w;
                    s.dragging = Some(Handle::Sidebar);
                }
                Phase::Move => s.set_sidebar_width(d.data + d.dx),
                Phase::Up => s.drag_done(),
            },
        ));
    } else {
        body = body.child(main);
    }

    let mut root = col().key("root").w_full().h_full().fill(t.paper)
        .child(body)
        .on_drop_files(|s: &mut State, files, tx| {
            s.drop_over = false;
            s.import(files, tx);
        })
        .accepts_extensions(&EXTENSIONS)
        .on_drop_hover(|s: &mut State, over, _| s.drop_over = over);

    if s.drop_over {
        root = root.child(drop_veil(&t));
    }
    if s.canvas.is_some() {
        root = root.child(canvas::sheet(s, &t, cx.layout_size("root")));
    }
    if let Some(n) = &s.notice {
        root = root.child(notice(&n.text, &t));
    }
    if s.confirm_trash {
        root = root.child(confirm_trash(s, &t));
    }
    if s.settings_open {
        root = root.child(settings::sheet(s, &t));
    }
    if let Some(rel) = &s.confirm_folder_trash {
        root = root.child(confirm_folder_trash(s, rel, &t));
    }
    root
}

/// The theme with this note's direction and the reading face and size from Settings.
pub fn tokens_for(s: &State, base: Tokens) -> Tokens {
    Tokens {
        text_dir: s.text_dir().direction(),
        read_family: s.settings.font.family(),
        read_scale: s.settings.size.scale(),
        ..base
    }
}

/// The open note in the current mode.
fn note(s: &State, cx: &Cx<State>, t: &Tokens, k: &'static rune_kit::Kit, split_w: Option<f32>) -> El {
    if s.current_kind() == crate::store::Kind::Canvas {
        return canvas::page(s, t, cx.layout_size("canvas-page"));
    }
    match s.mode {
        Mode::Read => reader::reader(s, cx, t, k, "reader"),
        Mode::Edit => editor::editor(s, t, true),
        Mode::Split => {
            let mut split = row().key("split").w_full().grow(1.0)
                .child(col().w_frac(s.split_frac).min_w(0.0).h_full().child(editor::editor(s, t, false)))
                // min_w(0): wide code or tables scroll inside their block instead of widening the pane.
                .child(col().w_frac(1.0 - s.split_frac).min_w(0.0).h_full().child(reader::reader(s, cx, t, k, "reader")));
            // The handle needs the row's width to turn pointer travel into a fraction; it shows
            // from the second frame on.
            if let Some(w) = split_w.filter(|w| *w > 0.0) {
                split = split.child(handle::divider(
                    "split-handle",
                    "Resize editor and preview",
                    (w * s.split_frac).round(),
                    Handle::Split,
                    s,
                    t,
                    move |s: &mut State, d, _| match d.phase {
                        Phase::Down if d.clicks >= 2 => {
                            s.set_split(SPLIT_DEFAULT);
                            s.drag_done();
                        }
                        Phase::Down => {
                            d.data = s.split_frac;
                            s.dragging = Some(Handle::Split);
                        }
                        Phase::Move => s.set_split(d.data + d.dx / w),
                        Phase::Up => s.drag_done(),
                    },
                ));
            }
            split
        }
    }
}

fn empty(s: &State, t: &Tokens) -> El {
    let (line, hint) = if s.notes.is_empty() {
        ("No notes yet", "Press ⌘N to start one, or drop .md and .txt files here.")
    } else {
        ("No note open", "Choose one from the list, or press ⌘N for a new one.")
    };
    col().key("empty").w_full().grow(1.0).center().gap(6.0)
        .child(text(line).font(theme::READ_BODY.sz(20.0).lh(28.0)).color(t.ink))
        .child(text(hint).font(theme::UI).color(t.graphite))
}

fn drop_veil(t: &Tokens) -> El {
    el().key("drop-veil").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(t.paper.alpha(0.9)).center()
        .child(col().gap(6.0).center().px(40.0).py(28.0).radius(12.0).border(1.0, t.graphite.alpha(0.5))
            .child(text("Drop to import").font(theme::READ_BODY.sz(22.0).lh(30.0)).color(t.ink))
            .child(text("Files are copied into your notes folder.").font(theme::UI).color(t.graphite)))
}

fn notice(msg: &str, t: &Tokens) -> El {
    row().key("notice").pin(None, None, Some(16.0), Some(16.0)).px(14.0).py(9.0).radius(8.0).center_y()
        .fill(if t.dark { rune::color::hex("#2A313B").unwrap() } else { t.ink })
        .child(text(msg.to_string()).font(theme::UI).color(if t.dark { t.ink } else { t.sheet }))
}

fn confirm_trash(s: &State, t: &Tokens) -> El {
    let title = s.current().map_or("this note".to_string(), |n| format!("“{}”", n.title));
    let button = |key: &'static str, label: &'static str, strong: bool| {
        row().key(key).role("button").label(label).focusable(true).h(30.0).px(14.0).radius(7.0).center_y()
            .fill(if strong { t.ink } else { t.hover })
            .hover_fill(if strong { t.ink.alpha(0.88) } else { t.hover.alpha(0.12) })
            .child(text(label).font(theme::UI_STRONG).color(if strong { t.sheet } else { t.ink }))
    };
    let dialog = col().key("trash-dialog").role("dialog").label("Move to trash")
        .modal(true, |s: &mut State| s.confirm_trash = false)
        .w(360.0).padding(20.0).gap(10.0).radius(12.0).fill(t.sheet).border(1.0, t.rule)
        .child(text(format!("Move {title} to the trash?")).font(theme::TITLE).color(t.ink).w(320.0).wrap())
        .child(text("It moves to the .trash folder inside your notes folder, where you can restore it from Finder.")
            .font(theme::UI.lh(19.0)).color(t.graphite).w(320.0).wrap())
        .child(row().pt(6.0).gap(8.0).child(spacer())
            .child(button("trash-cancel", "Cancel", false).on_press(|s: &mut State| s.confirm_trash = false))
            .child(button("trash-confirm", "Move to Trash", true).on_press_tx(|s: &mut State, tx| s.trash_current(tx))));
    el().key("trash-scrim").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(Color::BLACK.alpha(0.3)).center().child(dialog)
}

fn confirm_folder_trash(s: &State, rel: &std::path::Path, t: &Tokens) -> El {
    let name = crate::folders::folder_name(rel);
    let inside = s.notes.iter().filter(|n| s.store.folder_of(&n.path).starts_with(rel)).count();
    let what = match inside {
        0 => format!("Move the folder “{name}” to the trash?"),
        1 => format!("Move “{name}” and the note in it to the trash?"),
        n => format!("Move “{name}” and the {n} notes in it to the trash?"),
    };
    let button = |key: &'static str, label: &'static str, strong: bool| {
        row().key(key).role("button").label(label).focusable(true).h(30.0).px(14.0).radius(7.0).center_y()
            .fill(if strong { t.ink } else { t.hover })
            .hover_fill(if strong { t.ink.alpha(0.88) } else { t.hover.alpha(0.12) })
            .child(text(label).font(theme::UI_STRONG).color(if strong { t.sheet } else { t.ink }))
    };
    let dialog = col().key("folder-trash-dialog").role("dialog").label("Move folder to trash")
        .modal(true, |s: &mut State| s.confirm_folder_trash = None)
        .w(360.0).padding(20.0).gap(10.0).radius(12.0).fill(t.sheet).border(1.0, t.rule)
        .child(text(what).font(theme::TITLE).color(t.ink).w(320.0).wrap())
        .child(text("The folder moves to the .trash folder inside your notes folder, where you can restore it from Finder.")
            .font(theme::UI.lh(19.0)).color(t.graphite).w(320.0).wrap())
        .child(row().pt(6.0).gap(8.0).child(spacer())
            .child(button("folder-trash-cancel", "Cancel", false).on_press(|s: &mut State| s.confirm_folder_trash = None))
            .child(button("folder-trash-confirm", "Move to Trash", true).on_press_tx(|s: &mut State, tx| s.trash_folder(tx))));
    el().key("folder-trash-scrim").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(Color::BLACK.alpha(0.3)).center().child(dialog)
}
