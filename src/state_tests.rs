use super::*;

fn fixture(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("notati-state-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (f, body) in files {
        std::fs::write(dir.join(f), body).unwrap();
    }
    dir
}

#[test]
fn search_matches_every_word_in_title_or_body() {
    let dir = fixture("search", &[("a.md", "# Groceries\nlemons and basil"), ("b.md", "# Lisbon trip\nbasil pesto"), ("c.txt", "nothing")]);
    let mut s = State::load(dir);
    assert_eq!(s.visible.len(), 3);
    s.search = TextEdit::new("BASIL");
    s.refilter();
    assert_eq!(s.visible.len(), 2);
    s.search = TextEdit::new("basil lisbon");
    s.refilter();
    let titles: Vec<_> = s.visible.iter().map(|&i| s.notes[i].title.as_str()).collect();
    assert_eq!(titles, ["Lisbon trip"]);
}

#[test]
fn an_existing_folder_opens_its_newest_note() {
    let dir = fixture("open", &[("only.md", "# Only\ntext")]);
    let s = State::load(dir.clone());
    assert_eq!(s.open.as_ref().map(|o| o.path.clone()), Some(dir.join("only.md")));
    assert_eq!(s.editor.text, "# Only\ntext");
    assert!(!dir.join("Welcome to Notati.md").exists(), "no welcome note in a folder that already existed");
}

#[test]
fn link_targets_are_percent_decoded() {
    assert_eq!(percent_decode("My%20Note.md"), "My Note.md");
    assert_eq!(percent_decode("100%"), "100%");
}

#[test]
fn renaming_sets_or_adds_the_title_heading() {
    assert_eq!(with_heading("# Old\n\nbody", "New"), "# New\n\nbody");
    assert_eq!(with_heading("intro\n\n# Old #\nbody", "New"), "intro\n\n# New\nbody");
    assert_eq!(with_heading("```\n# code\n```\n", "New"), "# New\n\n```\n# code\n```\n");
    assert_eq!(with_heading("just text", "New"), "# New\n\njust text");
    assert_eq!(with_heading("", "New"), "# New\n");
}

#[test]
fn double_click_selects_the_word_under_the_pointer() {
    let t = "Markdown in Notati renders";
    assert_eq!(word_at(t, 13), (12, 18), "middle of Notati");
    assert_eq!(word_at(t, 12), (12, 18), "start of Notati");
    assert_eq!(word_at(t, 8), (0, 8), "end of Markdown");
    let ar = "كتب أحمد هذه";
    let at = ar.find("أحمد").unwrap() + 2;
    let (a, b) = word_at(ar, at);
    assert_eq!(&ar[a..b], "أحمد");
}
