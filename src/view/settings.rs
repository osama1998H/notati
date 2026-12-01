//! Settings (⌘,): appearance, reading font and size, where new notes open, the notes folder.

use rune::{Color, El, Tx, col, el, row, spacer, text};

use crate::settings::{Appearance, NewNoteView, ReadFont, TextSize};
use crate::state::State;
use crate::theme::{self, Sz, Tokens};

pub fn sheet(s: &State, t: &Tokens) -> El {
    let set = &s.settings;
    let section = |title: &'static str, control: El| {
        col().w_full().gap(8.0)
            .child(text(title).font(theme::UI_STRONG.sz(12.0)).color(t.graphite))
            .child(control)
    };

    let appearance = segmented("set-appearance", &Appearance::ALL.map(|a| (a, a.label())), set.appearance, t,
        |s, a, tx| s.change_settings(|x| x.appearance = a, tx));

    let mut fonts = row().w_full().gap(8.0);
    for f in ReadFont::ALL {
        let on = set.font == f;
        fonts = fonts.child(
            col().key(format!("set-font-{}", f.label())).role("radio").label(f.label()).checked(on).focusable(true)
                .grow(1.0).h(70.0).radius(9.0).center().gap(2.0)
                .fill(if on { t.paper } else { Color::TRANSPARENT }).border(if on { 1.5 } else { 1.0 }, if on { t.ink } else { t.rule })
                .hover_fill(t.hover)
                .child(text("Aa").font(rune::TextStyle { family: f.family(), ..rune::TextStyle::new(24.0, 500.0).lh(30.0) }).color(t.ink))
                .child(text(f.label()).font(theme::UI_SMALL.sz(11.0)).color(t.graphite))
                .on_press_tx(move |s: &mut State, tx| s.change_settings(|x| x.font = f, tx)),
        );
    }

    let size = segmented("set-size", &TextSize::ALL.map(|z| (z, z.label())), set.size, t,
        |s, z, tx| s.change_settings(|x| x.size = z, tx));

    // What the page will look like, in the chosen face and size.
    let preview = col().w_full().radius(9.0).fill(t.paper).px(16.0).py(12.0).child(
        text("Notes are plain files in a folder you own. Write in markdown and read it as a page.")
            .font(theme::body(t)).color(t.ink).wrap().w_full(),
    );

    let new_note = segmented("set-new-note", &[(NewNoteView::Write, "Markdown editor"), (NewNoteView::Read, "On the page")], set.new_note, t,
        |s, v, tx| s.change_settings(|x| x.new_note = v, tx));

    let button = |key: &'static str, label: &'static str| {
        row().key(key).role("button").label(label).focusable(true).h(28.0).px(12.0).radius(7.0).center_y()
            .border(1.0, t.rule).hover_fill(t.hover)
            .child(text(label).font(theme::UI.sz(12.5)).color(t.ink))
    };
    let folder = col().w_full().gap(8.0)
        .child(text(home_short(&s.store.dir)).font(theme::UI.sz(12.5)).color(t.ink).wrap_anywhere().w_full())
        .child(row().gap(8.0)
            .child(button("set-folder-change", "Change…").on_press_tx(|s: &mut State, tx| {
                s.settings_open = false;
                s.ask_folder(tx);
            }))
            .child(button("set-folder-reveal", "Show in Finder").on_press_tx(|s: &mut State, tx| {
                let dir = s.store.dir.clone();
                if let Err(e) = tx.reveal_path(&dir) {
                    s.say(tx, format!("Couldn't show it in Finder: {e}"));
                }
            })));

    let done = row().key("settings-done").role("button").label("Done").focusable(true).h(28.0).px(14.0).radius(7.0).center_y()
        .fill(t.ink).hover_fill(t.ink.alpha(0.88))
        .child(text("Done").font(theme::UI_STRONG.sz(12.5)).color(t.sheet))
        .on_press(|s: &mut State| s.settings_open = false);

    let panel = col().key("settings").role("dialog").label("Settings")
        .modal(true, |s: &mut State| s.settings_open = false)
        .w(500.0).padding(24.0).gap(20.0).radius(14.0).fill(t.sheet).border(1.0, t.rule)
        .child(row().w_full().center_y()
            .child(text("Settings").font(theme::TITLE.sz(17.0).lh(24.0)).color(t.ink))
            .child(spacer())
            .child(done))
        .child(section("Appearance", appearance))
        .child(section("Reading font", fonts))
        .child(section("Text size", col().w_full().gap(10.0).child(size).child(preview)))
        .child(section("New notes open in", new_note))
        .child(el().h(1.0).w_full().fill(t.rule))
        .child(section("Notes folder", folder));
    el().key("settings-scrim").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(Color::BLACK.alpha(0.3)).center().child(panel)
}

/// A row of choices, one picked.
fn segmented<T: Copy + PartialEq + 'static>(key: &'static str, options: &[(T, &'static str)], current: T, t: &Tokens, pick: fn(&mut State, T, &mut Tx)) -> El {
    let mut r = row().key(key).role("radiogroup").gap(2.0).padding(2.0).radius(8.0).fill(t.paper);
    for &(value, label) in options {
        let on = value == current;
        r = r.child(
            row().key(format!("{key}-{label}")).role("radio").label(label).checked(on).focusable(true).grow(1.0)
                .h(28.0).px(12.0).radius(6.0).center()
                .fill(if on { t.sheet } else { Color::TRANSPARENT }).hover_fill(if on { t.sheet } else { t.hover })
                .border(if on { 1.0 } else { 0.0 }, t.rule)
                .child(text(label).font(if on { theme::UI_STRONG.sz(12.5) } else { theme::UI.sz(12.5) }).color(if on { t.ink } else { t.graphite }))
                .on_press_tx(move |s: &mut State, tx| pick(s, value, tx)),
        );
    }
    r.w_full()
}

/// A path with the home folder written `~`.
fn home_short(p: &std::path::Path) -> String {
    match std::env::var_os("HOME").map(std::path::PathBuf::from) {
        Some(home) if p.starts_with(&home) => format!("~/{}", p.strip_prefix(&home).unwrap_or(p).display()),
        _ => p.display().to_string(),
    }
}
