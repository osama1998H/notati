use super::*;

/// Opening a block and writing it straight back gives the same document.
fn round_trip(src: &str) -> String {
    let r = open(src).unwrap_or_else(|| panic!("should open as rich text: {src:?}"));
    to_markdown(&r.edit, r.heading)
}

#[test]
fn inline_styles_open_as_marks_and_round_trip() {
    let src = "Plain **bold**, *italic*, ~~gone~~, `code`, [a link](https://x.dev), <u>under</u> and <mark>marked</mark>.";
    let r = open(src).unwrap();
    assert_eq!(r.edit.text, "Plain bold, italic, gone, code, a link, under and marked.");
    let has = |m: Mark, word: &str| {
        let at = r.edit.text.find(word).unwrap();
        r.edit.marks().iter().any(|x| x.mark == m && x.start == at && x.end == at + word.len())
    };
    assert!(has(Mark::Bold, "bold"));
    assert!(has(Mark::Italic, "italic"));
    assert!(has(Mark::Strike, "gone"));
    assert!(has(Mark::Code, "code"));
    assert!(has(Mark::Link("https://x.dev".into()), "a link"));
    assert!(has(Mark::Underline, "under"));
    assert!(has(Mark::Color(HIGHLIGHT.into()), "marked"));
    assert_eq!(round_trip(src), src);
}

#[test]
fn headings_lists_and_quotes_round_trip() {
    for src in [
        "# A **bold** title",
        "### Third level",
        "- one\n- two with *em*\n    - nested\n- three",
        "1. first\n2. second\n    1. inner",
        "> quoted **text**\n>\n> second paragraph",
        "First line\nsoft continuation",
        "مرحبا **بالعالم** وهذه <mark>ملاحظة</mark>",
        "Visit https://example.com today",
    ] {
        assert_eq!(normalized(&round_trip(src)), normalized(src), "{src:?} -> {:?}", round_trip(src));
    }
}

#[test]
fn blocks_without_a_rich_form_stay_source() {
    for src in [
        "- [ ] task\n- [x] done",
        "| a | b |\n|---|---|\n| 1 | 2 |",
        "```rust\nfn x() {}\n```",
        "Inline math $x^2$ here",
        "![alt](pic.png)",
        "<div>html</div>",
        "Text with <span>tag</span>",
        "---",
    ] {
        assert!(open(src).is_none(), "should stay source: {src:?}");
    }
}

#[test]
fn typed_punctuation_is_escaped_so_it_stays_text() {
    for typed in ["2 * 3 * 4", "snake_case and _lead", "# not a heading", "1. not a list", "- not a bullet", "use `ticks`", "<u>raw</u>", "cost $5 and $10", "[brackets]", "a ~~b~~ c"] {
        let edit = TextEdit::from_parts(typed, vec![], vec![Line::Paragraph]).rich();
        let md_text = to_markdown(&edit, None);
        let back = open(&md_text).unwrap_or_else(|| panic!("{typed:?} -> {md_text:?} should reopen"));
        assert_eq!(back.edit.text, typed, "{typed:?} written as {md_text:?}");
        assert!(back.edit.marks().is_empty(), "{typed:?} gained marks via {md_text:?}");
    }
}

#[test]
fn overlapping_marks_nest_and_reopen() {
    // "ab" italic, "b" also bold; "cd" bold, "d" also underlined.
    let marks = vec![
        MarkRange { start: 0, end: 2, mark: Mark::Italic },
        MarkRange { start: 1, end: 2, mark: Mark::Bold },
        MarkRange { start: 3, end: 5, mark: Mark::Bold },
        MarkRange { start: 4, end: 5, mark: Mark::Underline },
    ];
    let edit = TextEdit::from_parts("ab cd", marks.clone(), vec![Line::Paragraph]).rich().allow_marks(allowed_marks());
    let md_text = to_markdown(&edit, None);
    let back = open(&md_text).unwrap_or_else(|| panic!("{md_text:?}"));
    assert_eq!(back.edit.text, "ab cd");
    let mut got: Vec<_> = back.edit.marks().iter().map(|m| (m.start, m.end, m.mark.clone())).collect();
    let mut want: Vec<_> = marks.iter().map(|m| (m.start, m.end, m.mark.clone())).collect();
    got.sort_by_key(|x| (x.0, x.1, rank(&x.2)));
    want.sort_by_key(|x| (x.0, x.1, rank(&x.2)));
    assert_eq!(got, want, "via {md_text:?}");
}

#[test]
fn marks_around_spaces_are_trimmed_and_pasted_colours_dropped() {
    let marks = vec![
        MarkRange { start: 0, end: 6, mark: Mark::Bold },
        MarkRange { start: 6, end: 11, mark: Mark::Color("#ff0000".into()) },
    ];
    let edit = TextEdit::from_parts("bold  red", marks, vec![Line::Paragraph]).rich().allow_color(true);
    let md_text = to_markdown(&edit, None);
    assert_eq!(md_text, "**bold**  red");
}

#[test]
fn mark_ranges_point_inside_the_tags() {
    let src = "a <mark>one</mark> b <mark>two</mark>";
    let r = mark_ranges(src);
    assert_eq!(r.iter().map(|r| &src[r.clone()]).collect::<Vec<_>>(), ["one", "two"]);
}

#[test]
fn every_fixture_block_either_round_trips_or_stays_source() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/notes");
    let (mut rich, mut source) = (0, 0);
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for r in crate::blocks::blocks(&text) {
            let block = text[r].trim_end();
            match open(block) {
                Some(o) => {
                    rich += 1;
                    assert_eq!(normalized(&to_markdown(&o.edit, o.heading)), normalized(block), "{block:?}");
                }
                None => source += 1,
            }
        }
    }
    println!("fixture blocks: {rich} rich, {source} source");
    assert!(rich > source, "most prose blocks should open as rich text ({rich} rich, {source} source)");
}
