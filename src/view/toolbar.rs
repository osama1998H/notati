//! The bar above the note: its title, the save state, and the view switch.

use rune::{Direction, El, Key, col, el, row, text, text_input};

use crate::save::Save;
use crate::state::{Mode, State, TextDir};
use crate::store::Kind;
use crate::theme::{self, Sz, Tokens};

pub fn toolbar(s: &State, t: &Tokens) -> El {
    let title = s.current().map_or(String::new(), |n| n.title.clone());
    let file = s.open.as_ref().and_then(|o| o.path.file_name()).and_then(|n| n.to_str()).unwrap_or("").to_string();

    let status = match &s.save {
        _ if s.open.is_none() => None,
        Save::Clean => Some(("Saved".to_string(), false)),
        Save::Pending { .. } => Some(("Edited".to_string(), false)),
        Save::Failed { error } => Some((format!("Couldn't save: {error}"), true)),
    };

    let sidebar_toggle = el().key("toggle-sidebar").role("button").label("Toggle sidebar").help("Show or hide notes  ⌘0")
        .focusable(true).size(28.0, 28.0).radius(7.0).center().hover_fill(t.hover)
        .child(sidebar_icon(t))
        .on_press(|s: &mut State| s.sidebar = !s.sidebar);

    // With the sidebar hidden the traffic lights sit over this bar's left end.
    let left = if s.sidebar { 12.0 } else { 80.0 };
    let mut bar = row().key("toolbar").w_full().h(super::sidebar::TOP_BAND).pl(left).pr(12.0).gap(10.0).center_y().window_drag()
        .child(sidebar_toggle)
        .child(title_el(s, title, file, t));

    if let Some((label, failed)) = status {
        let mut chip = row().key("save-status").gap(6.0).center_y().px(if failed { 8.0 } else { 0.0 }).h(24.0).radius(6.0);
        if failed {
            chip = chip.fill(t.highlighter).help("Notati keeps your text and tries again on the next edit or ⌘S");
        }
        bar = bar.child(chip.child(text(label).font(theme::UI_SMALL).color(if failed { t.on_highlighter } else { t.graphite })));
    }

    if s.current_kind() == Kind::Text && s.open.is_some() {
        bar = bar.child(
            row().key("convert").role("button").label("Convert to markdown").help("Rename this .txt file to .md so it renders as markdown")
                .focusable(true).h(26.0).px(10.0).radius(7.0).center_y().border(1.0, t.rule).hover_fill(t.hover)
                .child(text("Convert to Markdown").font(theme::UI.sz(12.0)).color(t.ink))
                .on_press_tx(|s: &mut State, tx| s.convert_to_markdown(tx)),
        );
    }

    if s.current_kind() == Kind::Canvas && s.open.is_some() {
        bar = bar.child(
            row().key("edit-canvas").role("button").label("Edit canvas").help("Draw on this canvas  ⌘E")
                .focusable(true).h(26.0).px(12.0).radius(7.0).center_y().fill(t.ink).hover_fill(t.ink.alpha(0.88))
                .child(text("Edit Canvas").font(theme::UI_STRONG.sz(12.0)).color(t.sheet))
                .on_press_tx(|s: &mut State, tx| s.edit_open_canvas(tx)),
        );
    } else if s.open.is_some() {
        bar = bar.child(insert_canvas_button(s, t)).child(direction_button(s, t)).child(mode_switch(s, t));
    }
    col().w_full().child(bar).child(el().h(1.0).w_full().fill(t.rule))
}

fn mode_switch(s: &State, t: &Tokens) -> El {
    let seg = |key: &'static str, label: &'static str, mode: Mode, help: &'static str| {
        let on = s.mode == mode;
        row().key(key).role("radio").label(label).checked(on).focusable(true).help(help)
            .h(24.0).px(11.0).radius(6.0).center_y()
            .fill(if on { t.sheet } else { rune::Color::TRANSPARENT })
            .hover_fill(if on { t.sheet } else { t.hover })
            .border(if on { 1.0 } else { 0.0 }, t.rule)
            .child(text(label).font(if on { theme::UI_STRONG.sz(12.0) } else { theme::UI.sz(12.0) }).color(if on { t.ink } else { t.graphite }))
            .on_press_tx(move |s: &mut State, tx| s.set_mode(mode, tx))
    };
    row().key("mode").role("radiogroup").label("View").gap(2.0).padding(2.0).radius(8.0).fill(t.paper)
        .child(seg("mode-edit", "Write", Mode::Edit, "Write  ⌘E"))
        .child(seg("mode-read", "Read", Mode::Read, "Read  ⌘E"))
        .child(seg("mode-split", "Split", Mode::Split, "Side by side  ⌘\\"))
}

/// A window with a left pane: the usual "show sidebar" picture, drawn so it stays crisp.
fn sidebar_icon(t: &Tokens) -> El {
    el().size(17.0, 13.0).radius(3.0).border(1.4, t.graphite)
        .child(el().pin(Some(5.0), Some(0.0), None, Some(0.0)).w(1.4).fill(t.graphite))
}

/// The note's title. Click it to rename the note; Enter saves, Esc cancels.
fn title_el(s: &State, title: String, file: String, t: &Tokens) -> El {
    if s.renaming {
        let field = text_input(&s.title_edit, theme::TITLE).key("title-edit").label("Note title").single_line().w_full()
            .dir(Direction::Auto).color(t.ink).selection_color(t.selection).placeholder("Title", t.graphite)
            .on_edit(|s: &mut State| &mut s.title_edit)
            .on_submit(|s: &mut State, tx| s.commit_rename(tx))
            .on_input_key(|s: &mut State, ev, _| {
                if ev.key == Key::Escape {
                    s.cancel_rename();
                    return true;
                }
                false
            })
            .on_focus_change(|s: &mut State, focused, tx| {
                if !focused {
                    s.commit_rename(tx);
                }
            });
        return row().grow(1.0).shrink().h(30.0).px(8.0).radius(6.0).center_y().fill(t.sheet).border(1.0, t.rule).child(field.shrink());
    }
    if s.open.is_none() {
        return el().grow(1.0);
    }
    row().key("title").role("button").label("Rename note").help(format!("{file}  (click to rename)"))
        .focusable(true).grow(1.0).shrink().h(30.0).px(8.0).radius(6.0).center_y().hover_fill(t.hover)
        .child(text(title).font(theme::TITLE).color(t.ink).truncate().dir(Direction::Auto).grow(1.0).shrink())
        .on_press_tx(|s: &mut State, tx| s.start_rename(tx))
}

/// Puts a new canvas into the note, where you are, and opens it for drawing.
fn insert_canvas_button(s: &State, t: &Tokens) -> El {
    if s.current_kind() != Kind::Markdown {
        return el();
    }
    let ink = t.graphite;
    let glyph = rune::canvas(
        rune::Shape::new()
            .stroke_with(vec![[2.5, 3.5], [10.0, 3.5], [10.0, 9.5], [2.5, 9.5]], true, 1.3, rune::LineCap::Round, ink)
            .stroke_with(crate::canvas::model::ellipse_points([9.0, 8.0, 16.0, 15.0]), true, 1.3, rune::LineCap::Round, ink),
    )
    .size(18.0, 18.0);
    row().key("insert-canvas").role("button").label("Insert canvas").help("Insert a canvas  ⇧⌘D")
        .focusable(true).h(26.0).px(7.0).radius(7.0).center_y().hover_fill(t.hover)
        .child(glyph)
        .on_press_tx(|s: &mut State, tx| s.insert_canvas(tx))
}

/// The note's text direction: Automatic, Right to Left or Left to Right.
fn direction_button(s: &State, t: &Tokens) -> El {
    let dir = s.text_dir();
    let label = match dir {
        TextDir::Auto => "Auto",
        TextDir::Rtl => "RTL",
        TextDir::Ltr => "LTR",
    };
    row().key("text-dir").role("button").label("Text direction").help(format!("Text direction: {}", dir.label()))
        .focusable(true).h(26.0).px(9.0).radius(7.0).center_y().hover_fill(t.hover)
        .border(1.0, if dir == TextDir::Auto { rune::Color::TRANSPARENT } else { t.rule })
        .child(text(label).font(theme::UI.sz(12.0)).color(if dir == TextDir::Auto { t.graphite } else { t.ink }))
        .on_press_tx(move |_: &mut State, tx| {
            let options = [TextDir::Auto, TextDir::Rtl, TextDir::Ltr].map(|d| (d.id(), d.label()));
            tx.popup_menu(rune::PopupMenu::picker(options, dir.id()), "text-dir", |s: &mut State, picked, _| {
                if let Some(d) = picked.and_then(TextDir::from_id) {
                    s.set_text_dir(d);
                }
            });
        })
}
