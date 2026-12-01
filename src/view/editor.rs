//! The raw text, in a monospaced face so markdown punctuation stays easy to see.

use rune::{El, ScrollSpec, col, text_input};

use crate::state::State;
use crate::theme::{self, Tokens};

/// `centred`: one column in the middle of the page (Write mode); else fill the pane (Split).
pub fn editor(s: &State, t: &Tokens, centred: bool) -> El {
    let field = text_input(&s.editor, theme::EDIT_BODY).key("editor").label("Note text").w_full()
        .color(t.ink).placeholder("Start writing…", t.graphite).dir(t.text_dir)
        .on_edit(|s: &mut State| &mut s.editor)
        .on_input_change(|s: &mut State, tx| s.edited(tx))
        .on_input_selection(|s: &mut State, tx| s.link_from_editor(tx))
        .decorations(linked_tint(s, t))
        .selection_color(t.selection)
        .reveal_caret_on_focus(true);

    let column = if centred {
        col().w_full().max_w(theme::MEASURE + 40.0).px(20.0).pt(36.0).pb(160.0).child(field)
    } else {
        col().w_full().px(24.0).pt(24.0).pb(160.0).child(field)
    };
    let link = s.scroll_link.clone();
    col().key("editor-scroll").w_full().grow(1.0).scroll(ScrollSpec::default())
        .on_scroll_offset(move |pos| link.editor_moved(pos))
        .child(col().w_full().items_center().child(column))
}

/// Split view: the source of the block picked in the preview, tinted.
fn linked_tint(s: &State, t: &Tokens) -> Vec<rune::Span> {
    match &s.linked_block {
        Some(r) if s.linked_from_preview && r.end <= s.editor.text.len() => {
            vec![rune::Span::new(r.start, r.end).bg(t.highlighter.alpha(0.28), 2.0)]
        }
        _ => Vec::new(),
    }
}
