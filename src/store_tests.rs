use super::*;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("notati-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn title_comes_from_first_heading_outside_code() {
    let p = Path::new("/x/file-name.md");
    assert_eq!(title_of("intro\n# Real title\n## sub", p, Kind::Markdown), "Real title");
    assert_eq!(title_of("```\n# not this\n```\n# This one #", p, Kind::Markdown), "This one");
    assert_eq!(title_of("no heading", p, Kind::Markdown), "no heading");
    assert_eq!(title_of("", p, Kind::Markdown), "file-name");
    assert_eq!(title_of("- [ ] **Buy** milk\n\nmore", p, Kind::Markdown), "Buy milk");
    assert_eq!(title_of("هذه القصة البرمجية تضيف حركة\n\nnext", p, Kind::Markdown), "هذه القصة البرمجية تضيف حركة");
    assert_eq!(title_of("# looks like md", Path::new("/x/plain.txt"), Kind::Text), "plain");
}

#[test]
fn unique_path_never_reuses_a_name() {
    let dir = temp_dir("unique");
    assert_eq!(unique_path(&dir, "Note", "md"), dir.join("Note.md"));
    fs::write(dir.join("Note.md"), "a").unwrap();
    assert_eq!(unique_path(&dir, "Note", "md"), dir.join("Note 2.md"));
    fs::write(dir.join("Note 2.md"), "b").unwrap();
    assert_eq!(unique_path(&dir, "Note", "md"), dir.join("Note 3.md"));
    assert_eq!(unique_path(&dir, "a/b:c", "md"), dir.join("a-b-c.md"));
    assert_eq!(unique_path(&dir, "  ", "md"), dir.join("Untitled.md"));
}

#[test]
fn atomic_write_replaces_contents_and_leaves_no_temp_file() {
    let dir = temp_dir("atomic");
    let p = dir.join("n.md");
    write_atomic(&p, b"one").unwrap();
    write_atomic(&p, b"two").unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), "two");
    let names: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names.len(), 1, "only the note remains: {names:?}");
}

#[test]
fn import_copies_without_overwriting_and_keeps_extension() {
    let dir = temp_dir("import-dest");
    let src_dir = temp_dir("import-src");
    let store = Store::new(dir.clone());
    fs::write(dir.join("Ideas.md"), "mine").unwrap();
    fs::write(src_dir.join("Ideas.md"), "theirs").unwrap();
    fs::write(src_dir.join("log.TXT"), "plain").unwrap();
    fs::write(src_dir.join("pic.png"), "x").unwrap();

    let a = store.import(&src_dir.join("Ideas.md")).unwrap();
    assert_eq!(a, dir.join("Ideas 2.md"));
    assert_eq!(fs::read_to_string(dir.join("Ideas.md")).unwrap(), "mine");
    assert_eq!(fs::read_to_string(&a).unwrap(), "theirs");
    assert!(src_dir.join("Ideas.md").exists(), "the original stays where it was");

    let b = store.import(&src_dir.join("log.TXT")).unwrap();
    assert_eq!(b, dir.join("log.txt"));
    assert!(store.import(&src_dir.join("pic.png")).is_err());
}

#[test]
fn trash_moves_into_hidden_folder_and_scan_skips_it() {
    let dir = temp_dir("trash");
    let store = Store::new(dir.clone());
    fs::write(dir.join("keep.md"), "# Keep\nbody").unwrap();
    fs::write(dir.join("gone.md"), "# Gone").unwrap();
    let moved = store.trash(&dir.join("gone.md")).unwrap();
    assert_eq!(moved, dir.join(".trash").join("gone.md"));
    assert!(moved.exists());
    let notes = store.scan().unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].title, "Keep");
    assert_eq!(notes[0].snippet, "body");
}

#[test]
fn scan_lists_only_note_files() {
    let dir = temp_dir("scan");
    let store = Store::new(dir.clone());
    fs::write(dir.join("a.md"), "# A").unwrap();
    fs::write(dir.join("b.markdown"), "# B").unwrap();
    fs::write(dir.join("c.txt"), "C text").unwrap();
    fs::write(dir.join("d.png"), "no").unwrap();
    fs::write(dir.join(".hidden.md"), "no").unwrap();
    fs::create_dir(dir.join("folder.md")).unwrap();
    let mut titles: Vec<_> = store.scan().unwrap().into_iter().map(|n| (n.title, n.kind)).collect();
    titles.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(titles, vec![("A".into(), Kind::Markdown), ("B".into(), Kind::Markdown), ("c".into(), Kind::Text)]);
}

#[test]
fn new_folder_gets_a_welcome_note_once() {
    let dir = std::env::temp_dir().join(format!("notati-test-welcome-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let store = Store::new(dir.clone());
    store.ensure("# Welcome").unwrap();
    fs::remove_file(dir.join("Welcome to Notati.md")).unwrap();
    store.ensure("# Welcome").unwrap();
    assert!(store.scan().unwrap().is_empty(), "an existing folder is left alone");
}

#[test]
fn numbered_copies_count_as_the_same_name() {
    assert!(is_name_or_numbered("Groceries", "Groceries"));
    assert!(is_name_or_numbered("Groceries 2", "Groceries"));
    assert!(is_name_or_numbered("Groceries 13", "Groceries"));
    assert!(!is_name_or_numbered("Groceries list", "Groceries"));
    assert!(!is_name_or_numbered("Groceries ", "Groceries"));
    assert!(!is_name_or_numbered("Untitled", "Groceries"));
}

/// `NOTATI_BENCH_DIR=… cargo test --release scan_speed -- --ignored --nocapture`
#[test]
#[ignore]
fn scan_speed() {
    let dir = PathBuf::from(std::env::var("NOTATI_BENCH_DIR").expect("NOTATI_BENCH_DIR"));
    let store = Store::new(dir);
    store.scan().unwrap(); // warm the file cache, as on any launch after the first
    let t = std::time::Instant::now();
    let n = store.scan().unwrap().len();
    println!("scan: {n} notes in {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
}

#[test]
fn long_first_lines_are_cut_at_a_word() {
    let t = title_of(&"word ".repeat(40), Path::new("/x/a.md"), Kind::Markdown);
    assert!(t.len() <= 60 && t.ends_with("word"), "{t:?}");
}

#[test]
fn snippet_skips_the_line_used_as_title() {
    let n = describe(PathBuf::from("/x/a.md"), "First line\n\nSecond line", SystemTime::UNIX_EPOCH, Kind::Markdown);
    assert_eq!((n.title.as_str(), n.snippet.as_str()), ("First line", "Second line"));
}

#[test]
fn search_folding_ignores_case_accents_and_arabic_spelling() {
    assert_eq!(fold("Café"), "cafe");
    assert_eq!(fold("أحمد"), fold("احمد"));
    assert_eq!(fold("مَدْرَسَة"), fold("مدرسه"));
    assert_eq!(fold("مستشفى"), fold("مستشفي"));
    assert_eq!(fold("كتـــاب"), "كتاب");
}

#[test]
fn folded_find_maps_back_to_source_bytes() {
    let src = "كتب **أحمد** و مَدْرَسَة";
    let hits = find_folded(src, "احمد");
    assert_eq!(hits.iter().map(|r| &src[r.clone()]).collect::<Vec<_>>(), ["أحمد"]);
    let hits = find_folded(src, "مدرسه");
    assert_eq!(hits.iter().map(|r| &src[r.clone()]).collect::<Vec<_>>(), ["مَدْرَسَة"]);
    assert_eq!(find_folded("Café café", "CAFE").len(), 2);
}

#[test]
fn scan_walks_subfolders_and_skips_hidden_ones() {
    let dir = temp_dir("nested");
    let store = Store::new(dir.clone());
    fs::create_dir_all(dir.join("Work/Projects")).unwrap();
    fs::create_dir_all(dir.join("Empty")).unwrap();
    fs::create_dir_all(dir.join("images")).unwrap();
    fs::write(dir.join("images/pic.png"), "png").unwrap();
    fs::create_dir_all(dir.join(".trash/Old")).unwrap();
    fs::write(dir.join("root.md"), "# Root").unwrap();
    fs::write(dir.join("Work/plan.md"), "# Plan").unwrap();
    fs::write(dir.join("Work/Projects/rune.md"), "# Rune").unwrap();
    fs::write(dir.join(".trash/Old/gone.md"), "# Gone").unwrap();
    let (notes, folders) = store.scan_all().unwrap();
    let mut titles: Vec<_> = notes.iter().map(|n| n.title.as_str()).collect();
    titles.sort();
    assert_eq!(titles, ["Plan", "Root", "Rune"]);
    assert_eq!(folders, [PathBuf::from("Empty"), PathBuf::from("Work"), PathBuf::from("Work/Projects")]);
    let rune = notes.iter().find(|n| n.title == "Rune").unwrap();
    assert_eq!(store.folder_of(&rune.path), PathBuf::from("Work/Projects"));
}

#[test]
fn folders_are_created_renamed_moved_into_and_trashed() {
    let dir = temp_dir("folders");
    let store = Store::new(dir.clone());
    let work = store.create_folder(Path::new(""), "Work").unwrap();
    assert_eq!(work, PathBuf::from("Work"));
    assert_eq!(store.create_folder(Path::new(""), "Work").unwrap(), PathBuf::from("Work 2"));
    let inner = store.create_folder(&work, "Ideas").unwrap();
    assert_eq!(inner, PathBuf::from("Work/Ideas"));

    let note = store.create("Draft").unwrap();
    let moved = store.move_note(&note, &inner).unwrap();
    assert_eq!(moved, dir.join("Work/Ideas/Draft.md"));
    fs::write(dir.join("Draft.md"), "again").unwrap();
    let second = store.move_note(&dir.join("Draft.md"), &inner).unwrap();
    assert_eq!(second, dir.join("Work/Ideas/Draft 2.md"), "never replaces a note");

    let renamed = store.rename_folder(&work, "Job").unwrap();
    assert_eq!(renamed, PathBuf::from("Job"));
    assert!(dir.join("Job/Ideas/Draft.md").exists());

    let gone = store.trash_folder(&renamed).unwrap();
    assert!(gone.join("Ideas/Draft.md").exists());
    assert!(!dir.join("Job").exists());
}

#[test]
fn new_notes_and_imports_land_in_the_given_folder() {
    let dir = temp_dir("in-folder");
    let src = temp_dir("in-folder-src");
    let store = Store::new(dir.clone());
    fs::write(src.join("a.md"), "x").unwrap();
    assert_eq!(store.create_in(Path::new("Inbox"), "Untitled").unwrap(), dir.join("Inbox/Untitled.md"));
    assert_eq!(store.import_into(Path::new("Inbox"), &src.join("a.md")).unwrap(), dir.join("Inbox/a.md"));
}
