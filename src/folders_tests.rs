use super::*;
use std::fs;

fn fixture(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("notati-folders-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("Work/Projects")).unwrap();
    fs::create_dir_all(dir.join("Archive")).unwrap();
    fs::write(dir.join("Top.md"), "# Top").unwrap();
    fs::write(dir.join("Work/Plan.md"), "# Plan").unwrap();
    fs::write(dir.join("Work/Projects/Rune.md"), "# Rune").unwrap();
    dir
}

fn shape(s: &State) -> Vec<String> {
    s.rows.iter().map(|r| match r {
        ListRow::Folder { rel, depth, notes, open } => format!("{}[{}] {} {}", "  ".repeat(*depth), if *open { "-" } else { "+" }, folder_name(rel), notes),
        ListRow::Note { idx, depth } => format!("{}{}", "  ".repeat(*depth), s.notes[*idx].title),
    }).collect()
}

#[test]
fn the_list_is_a_tree_with_folders_first() {
    let mut s = State::load(fixture("tree"));
    s.collapsed.clear();
    s.refilter();
    assert_eq!(shape(&s), ["[-] Archive 0", "[-] Work 2", "  [-] Projects 1", "    Rune", "  Plan", "Top"]);
    assert_eq!(s.visible.iter().map(|&i| s.notes[i].title.as_str()).collect::<Vec<_>>(), ["Rune", "Plan", "Top"]);
}

#[test]
fn closing_a_folder_hides_its_contents_and_searching_flattens() {
    let mut s = State::load(fixture("close"));
    s.collapsed.clear();
    s.collapsed.insert(PathBuf::from("Work"));
    s.refilter();
    assert_eq!(shape(&s), ["[-] Archive 0", "[+] Work 2", "Top"]);
    s.search = TextEdit::new("rune");
    s.refilter();
    assert_eq!(shape(&s), ["Rune"], "search finds notes inside closed folders");
}

#[test]
fn dropping_onto_a_row_picks_its_folder() {
    let mut s = State::load(fixture("drop"));
    s.collapsed.clear();
    s.refilter();
    // Rows: Archive(34) Work(34) Projects(34) Rune(58) Plan(58) Top(58).
    assert_eq!(s.drop_folder_at(10.0), Some(PathBuf::from("Archive")));
    assert_eq!(s.drop_folder_at(40.0), Some(PathBuf::from("Work")));
    assert_eq!(s.drop_folder_at(110.0), Some(PathBuf::from("Work/Projects")), "a note row means its folder");
    assert_eq!(s.drop_folder_at(270.0), Some(PathBuf::new()), "the top-level note");
    assert_eq!(s.drop_folder_at(900.0), Some(PathBuf::new()), "below the list");
}
