use super::*;

fn parts<'a>(src: &'a str) -> Vec<&'a str> {
    blocks(src).into_iter().map(|r| &src[r]).collect()
}

#[test]
fn headings_and_paragraphs_are_separate_blocks() {
    let src = "# Title\n\nFirst para\nstill first.\n\n## Sub\n\nSecond.\n";
    assert_eq!(parts(src), ["# Title\n\n", "First para\nstill first.\n\n", "## Sub\n\n", "Second.\n"]);
}

#[test]
fn each_list_table_quote_and_fence_is_one_whole_block() {
    let src = "## Tasks\n\n- a\n\n- b\n  more of b\n\n- c\n\nText.\n\n1. one\n\n2. two\n\n| a |\n|---|\n| 1 |\n\n> q\n\n> q2\n\n```\nx\n\n\n# not a heading\n```\n\nAfter.\n";
    assert_eq!(parts(src), [
        "## Tasks\n\n",
        "- a\n\n- b\n  more of b\n\n- c\n\n",
        "Text.\n\n",
        "1. one\n\n2. two\n\n",
        "| a |\n|---|\n| 1 |\n\n",
        "> q\n\n> q2\n\n",
        "```\nx\n\n\n# not a heading\n```\n\n",
        "After.\n",
    ]);
}

#[test]
fn a_rule_or_emphasis_at_line_start_is_not_a_list() {
    assert_eq!(parts("Para.\n\n---\n\n*em* text\n").len(), 3);
}

#[test]
fn blocks_cover_the_note_exactly_in_order() {
    let src = "# T\n\npara\n\n```rust\nfn x() {}\n\n# no\n```\n\n## S\n\n- [ ] task\n";
    let b = blocks(src);
    assert_eq!(b[0].start, 0);
    assert_eq!(b.last().unwrap().end, src.len());
    for w in b.windows(2) {
        assert_eq!(w[0].end, w[1].start);
    }
    for r in &b {
        assert_eq!(src[r.clone()].lines().filter(|l| l.starts_with("```")).count() % 2, 0);
    }
}

#[test]
fn notes_with_reference_links_or_footnotes_stay_whole() {
    assert_eq!(blocks("# A\n\nSee [rune].\n\n[rune]: https://x.dev\n").len(), 1);
    assert_eq!(blocks("# A\n\nText[^1].\n\n[^1]: A footnote.\n").len(), 1);
}

#[test]
fn heading_levels() {
    assert_eq!(heading_level("## Sub\n\n"), 2);
    assert_eq!(heading_level("#hashtag"), 0);
    assert_eq!(heading_level("Plain"), 0);
}

#[test]
fn direction_marks_go_after_block_markers_and_skip_code() {
    let src = "# Title\n\nPara\n- item\n- [ ] task\n> quote\n12. num\n| a | b |\n|---|---|\n```\ncode\n```\n";
    let (out, at) = direction_marks(src, '\u{200E}');
    let m = "\u{200E}";
    assert_eq!(out, format!("# {m}Title\n\n{m}Para\n- {m}item\n- [ ] {m}task\n> {m}quote\n12. {m}num\n| {m}a | b |\n|---|---|\n```\ncode\n```\n"));
    assert_eq!(at.len(), 7);
    // Offsets map both ways around the marks.
    let o = src.find("task").unwrap();
    let marked = mark_offset(o, &at, m.len());
    assert_eq!(&out[marked..marked + 4], "task");
    assert_eq!(unmark_offset(marked, &at, m.len()), o);
    let t = src.find("[ ]").unwrap();
    assert_eq!(unmark_offset(mark_offset(t, &at, m.len()), &at, m.len()), t);
    assert_eq!(&out[mark_offset(t, &at, m.len())..][..3], "[ ]");
}
