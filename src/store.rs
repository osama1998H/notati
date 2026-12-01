//! The notes folder: plain files on disk, nothing else.
//!
//! Every note is one file (`.md`, `.markdown` or `.txt`) directly inside the folder. Writes go
//! through a temp file and a rename so a crash never leaves half a note. Deleting moves the file
//! into `<folder>/.trash/`; nothing is ever removed for good.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;

/// Extensions Notati lists and imports, lower-case.
pub const EXTENSIONS: [&str; 3] = ["md", "markdown", "txt"];
/// How much of each file the scan reads for its title and search text.
const SCAN_BYTES: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Markdown,
    Text,
    /// A drawing (`Name.canvas.svg`), see [`crate::canvas`].
    Canvas,
}

impl Kind {
    pub fn of(path: &Path) -> Option<Kind> {
        if is_canvas(path) {
            return Some(Kind::Canvas);
        }
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "md" | "markdown" => Some(Kind::Markdown),
            "txt" => Some(Kind::Text),
            _ => None,
        }
    }
}

/// `Name.canvas.svg`: a canvas, whatever the case of its extension.
pub fn is_canvas(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        let n = n.to_ascii_lowercase();
        n.len() > ".canvas.svg".len() && n.ends_with(".canvas.svg")
    })
}

/// A file's name split into its stem and extension, a canvas's two-part extension kept whole:
/// `Plan.canvas.svg` is `("Plan", "canvas.svg")`.
pub fn name_parts(path: &Path) -> (String, String) {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("note");
    if is_canvas(path) {
        let cut = name.len() - ".canvas.svg".len();
        return (name[..cut].to_string(), name[cut + 1..].to_string());
    }
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("note").to_string();
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("md").to_string();
    (stem, ext)
}

/// One note as the sidebar knows it.
#[derive(Clone, Debug)]
pub struct NoteMeta {
    pub path: PathBuf,
    pub title: String,
    /// Lower-cased title and body (first [`SCAN_BYTES`]) for search.
    pub haystack: String,
    pub modified: SystemTime,
    pub kind: Kind,
}

#[derive(Clone, Debug)]
pub struct Store {
    pub dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Store {
        Store { dir }
    }

    /// The folder to use: `NOTATI_DIR`, then the saved choice, then `~/Documents/Notati`.
    pub fn resolve_dir() -> PathBuf {
        if let Some(dir) = std::env::var_os("NOTATI_DIR").filter(|d| !d.is_empty()) {
            return PathBuf::from(dir);
        }
        if let Some(saved) = config_path().and_then(|p| fs::read_to_string(p).ok()) {
            let saved = saved.trim();
            if !saved.is_empty() {
                return PathBuf::from(saved);
            }
        }
        home().join("Documents").join("Notati")
    }

    /// Remember `dir` as the folder for the next launch.
    pub fn save_choice(dir: &Path) -> io::Result<()> {
        let Some(path) = config_path() else { return Ok(()) };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        write_atomic(&path, dir.to_string_lossy().as_bytes())
    }

    /// Create the folder if needed. A brand-new folder gets a welcome note.
    pub fn ensure(&self, welcome: &str) -> io::Result<()> {
        let fresh = !self.dir.exists();
        fs::create_dir_all(&self.dir)?;
        if fresh {
            write_atomic(&self.dir.join("Welcome to Notati.md"), welcome.as_bytes())?;
        }
        Ok(())
    }

    /// Every note in the folder, most recently modified first (subfolders included).
    pub fn scan(&self) -> io::Result<Vec<NoteMeta>> {
        Ok(self.scan_all()?.0)
    }

    /// Every note under the folder, newest first, and every subfolder (relative paths, sorted).
    /// Hidden folders (`.trash`, `.git`, …) and symbolic links are skipped.
    pub fn scan_all(&self) -> io::Result<(Vec<NoteMeta>, Vec<PathBuf>)> {
        let mut notes = Vec::new();
        let mut folders = Vec::new();
        // Folders holding files that aren't notes (pictures, PDFs…).
        let mut other_files: Vec<PathBuf> = Vec::new();
        let mut stack = vec![(self.dir.clone(), 0usize)];
        let mut first = true;
        while let Some((dir, depth)) = stack.pop() {
            let entries = match fs::read_dir(&dir) {
                Ok(e) => e,
                Err(e) if first => return Err(e),
                Err(_) => continue,
            };
            first = false;
            for entry in entries {
                let Ok(entry) = entry else { continue };
                let path = entry.path();
                if is_hidden(&path) {
                    continue;
                }
                let Ok(ft) = entry.file_type() else { continue };
                if ft.is_dir() {
                    if depth < 16 {
                        folders.push(self.rel(&path));
                        stack.push((path, depth + 1));
                    }
                    continue;
                }
                let Some(kind) = Kind::of(&path) else {
                    other_files.push(self.rel(&dir));
                    continue;
                };
                if !ft.is_file() {
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                // A canvas is read whole: its drawing sits at the start of the file, but a
                // half-read one wouldn't parse.
                let head = if kind == Kind::Canvas { read_text(&path).unwrap_or_default() } else { read_head(&path, SCAN_BYTES).unwrap_or_default() };
                // An SVG that only happens to be named like a canvas is an attachment.
                if kind == Kind::Canvas && crate::canvas::file::from_svg(&head).is_none() {
                    other_files.push(self.rel(&dir));
                    continue;
                }
                notes.push(describe(path, &head, meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), kind));
            }
        }
        sort_notes(&mut notes);
        // A folder that only holds attachments (pictures for notes, say) isn't a place for
        // notes: show folders with notes somewhere inside, or nothing at all (just made).
        let note_dirs: Vec<PathBuf> = notes.iter().map(|n| self.folder_of(&n.path)).collect();
        folders.retain(|f| {
            note_dirs.iter().any(|d| d.starts_with(f)) || !other_files.iter().any(|d: &PathBuf| d.starts_with(f))
        });
        folders.sort_by_key(|f| f.to_string_lossy().to_lowercase());
        Ok((notes, folders))
    }

    /// `path` relative to the notes folder ("" for the folder itself).
    pub fn rel(&self, path: &Path) -> PathBuf {
        path.strip_prefix(&self.dir).map(Path::to_path_buf).unwrap_or_default()
    }

    /// The folder (relative) a note sits in.
    pub fn folder_of(&self, note: &Path) -> PathBuf {
        note.parent().map(|p| self.rel(p)).unwrap_or_default()
    }

    /// Modified times of the notes folder and every subfolder: changes when files come, go or
    /// are renamed anywhere inside.
    pub fn signature(&self, folders: &[PathBuf]) -> Vec<Option<SystemTime>> {
        std::iter::once(modified(&self.dir)).chain(folders.iter().map(|f| modified(&self.dir.join(f)))).collect()
    }

    /// A new folder named `name` inside `parent` (relative). Returns its relative path.
    pub fn create_folder(&self, parent: &Path, name: &str) -> io::Result<PathBuf> {
        let dest = unique_dir(&self.dir.join(parent), name);
        fs::create_dir_all(&dest)?;
        Ok(self.rel(&dest))
    }

    /// Rename folder `rel` to `name` (same parent). Returns its new relative path.
    pub fn rename_folder(&self, rel: &Path, name: &str) -> io::Result<PathBuf> {
        let from = self.dir.join(rel);
        let parent = from.parent().unwrap_or(&self.dir).to_path_buf();
        if from.file_name().and_then(|n| n.to_str()) == Some(sanitize(name).as_str()) {
            return Ok(rel.to_path_buf());
        }
        let dest = unique_dir(&parent, name);
        fs::rename(&from, &dest)?;
        Ok(self.rel(&dest))
    }

    /// Move folder `rel` (and everything in it) into `.trash`.
    pub fn trash_folder(&self, rel: &Path) -> io::Result<PathBuf> {
        let trash = self.dir.join(".trash");
        fs::create_dir_all(&trash)?;
        let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("Folder");
        let dest = unique_dir(&trash, name);
        fs::rename(self.dir.join(rel), &dest)?;
        Ok(dest)
    }

    /// Move a note into folder `to` (relative), never replacing a note there. Returns its new path.
    pub fn move_note(&self, note: &Path, to: &Path) -> io::Result<PathBuf> {
        let dir = self.dir.join(to);
        if note.parent() == Some(dir.as_path()) {
            return Ok(note.to_path_buf());
        }
        fs::create_dir_all(&dir)?;
        let (stem, ext) = name_parts(note);
        let dest = unique_path(&dir, &stem, &ext);
        fs::rename(note, &dest)?;
        Ok(dest)
    }

    /// A new, empty canvas in folder `folder` (relative), named `stem` or a numbered `stem`.
    pub fn create_canvas_in(&self, folder: &Path, stem: &str) -> io::Result<PathBuf> {
        let dir = self.dir.join(folder);
        fs::create_dir_all(&dir)?;
        let path = unique_path(&dir, stem, crate::canvas::file::EXT);
        write_atomic(&path, crate::canvas::file::to_svg(&crate::canvas::Doc::new(), &|t, _, _| vec![t.to_string()]).as_bytes())?;
        Ok(path)
    }

    /// A new empty markdown note with a unique name.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn create(&self, stem: &str) -> io::Result<PathBuf> {
        self.create_in(Path::new(""), stem)
    }

    /// A new empty markdown note in folder `folder` (relative).
    pub fn create_in(&self, folder: &Path, stem: &str) -> io::Result<PathBuf> {
        let dir = self.dir.join(folder);
        fs::create_dir_all(&dir)?;
        let path = unique_path(&dir, stem, "md");
        write_atomic(&path, b"")?;
        Ok(path)
    }

    /// Copy `src` into the folder under a name that doesn't clash. Returns the new path.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn import(&self, src: &Path) -> io::Result<PathBuf> {
        self.import_into(Path::new(""), src)
    }

    /// [`Self::import`] into folder `folder` (relative).
    pub fn import_into(&self, folder: &Path, src: &Path) -> io::Result<PathBuf> {
        if Kind::of(src).is_none() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "only .md, .markdown and .txt files can be imported"));
        }
        let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("Imported");
        let ext = src.extension().and_then(|s| s.to_str()).unwrap_or("md").to_ascii_lowercase();
        let bytes = fs::read(src)?;
        let text = String::from_utf8_lossy(&bytes);
        let dir = self.dir.join(folder);
        fs::create_dir_all(&dir)?;
        let dest = unique_path(&dir, stem, &ext);
        write_atomic(&dest, text.as_bytes())?;
        Ok(dest)
    }

    /// Move a note into `<folder>/.trash/`. Returns where it went.
    pub fn trash(&self, path: &Path) -> io::Result<PathBuf> {
        let trash = self.dir.join(".trash");
        fs::create_dir_all(&trash)?;
        let (stem, ext) = name_parts(path);
        let dest = unique_path(&trash, &stem, &ext);
        fs::rename(path, &dest)?;
        Ok(dest)
    }

    /// Rename a `.txt` note to `.md` (unique name). Returns the new path.
    pub fn convert_to_markdown(&self, path: &Path) -> io::Result<PathBuf> {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("note");
        let dest = unique_path(path.parent().unwrap_or(&self.dir), stem, "md");
        fs::rename(path, &dest)?;
        Ok(dest)
    }
}

/// Sort newest first, then by title so equal times stay stable.
pub fn sort_notes(notes: &mut [NoteMeta]) {
    notes.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
}

/// Build a [`NoteMeta`] from a note's text (for a canvas, its file).
pub fn describe(path: PathBuf, text: &str, modified: SystemTime, kind: Kind) -> NoteMeta {
    if kind == Kind::Canvas {
        let doc = crate::canvas::file::from_svg(text).unwrap_or_default();
        return describe_canvas(path, &doc, modified);
    }
    let title = title_of(text, &path, kind);
    let haystack = fold(&format!("{}\n{}", title, text));
    NoteMeta { path, title, haystack, modified, kind }
}

/// A canvas as the sidebar knows it: its name, and the words written on it.
pub fn describe_canvas(path: PathBuf, doc: &crate::canvas::Doc, modified: SystemTime) -> NoteMeta {
    let title = name_parts(&path).0;
    let words = doc.words();
    let haystack = fold(&format!("{title}\n{words}"));
    NoteMeta { path, title, haystack, modified, kind: Kind::Canvas }
}

/// The note's title: its first `# ` heading; else its first line of text (markdown
/// punctuation removed, cut near 60 characters); else the file name.
pub fn title_of(text: &str, path: &Path, kind: Kind) -> String {
    if kind == Kind::Markdown
        && let Some((_, title)) = title_line(text)
    {
        return title;
    }
    if kind == Kind::Canvas {
        return name_parts(path).0;
    }
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled").to_string()
}

/// The line a markdown note's title comes from: its index and the title text.
pub fn title_line(text: &str) -> Option<(usize, String)> {
    let lines = prose_lines(text, 200);
    lines.iter().find_map(|&(i, line)| heading_text(line).map(|h| (i, h.to_string())))
        .or_else(|| lines.iter().find_map(|&(i, line)| {
            let clean = clean_line(line);
            (!clean.is_empty()).then(|| (i, shorten(&clean, 60)))
        }))
}

/// The text of a level-one heading line, if it is one and isn't empty.
pub fn heading_text(line: &str) -> Option<&str> {
    let h = line.trim_start().strip_prefix("# ")?.trim().trim_end_matches('#').trim();
    (!h.is_empty()).then_some(h)
}

/// Non-empty lines outside code fences, tables and rules, with their line index.
fn prose_lines(text: &str, max: usize) -> Vec<(usize, &str)> {
    let mut in_fence = false;
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate().take(max) {
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || t.is_empty() || t.starts_with("---") || t.starts_with("***") || t.starts_with('|') {
            continue;
        }
        out.push((i, t));
    }
    out
}

/// A line as plain words: no heading, quote or list markers, no emphasis or tag syntax.
pub fn clean_line(line: &str) -> String {
    let t = line.trim().trim_start_matches(['#', '>', ' ']);
    let t = t.trim_start_matches(['-', '*', '+']).trim_start();
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let t = if digits > 0 && t[digits..].starts_with(['.', ')']) { t[digits + 1..].trim_start() } else { t };
    let t = t.trim_start_matches("[ ] ").trim_start_matches("[x] ").trim_start_matches("[X] ");
    let mut out = t.to_string();
    for tag in ["<u>", "</u>", "<mark>", "</mark>", "**", "__", "~~", "`"] {
        out = out.replace(tag, "");
    }
    out = out.replace(['*'], "");
    // [text](url) -> text
    while let (Some(a), Some(m)) = (out.find('['), out.find("](")) {
        let Some(e) = out[m..].find(')').map(|e| m + e) else { break };
        if a > m {
            break;
        }
        out = format!("{}{}{}", &out[..a], &out[a + 1..m], &out[e + 1..]);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `s` cut to about `max` characters, at a word boundary when there is one.
fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max).collect();
    match cut.rfind(' ') {
        Some(i) if i > max / 2 => cut[..i].to_string(),
        _ => cut,
    }
}

/// Text folded for search: lower case, no Latin accents, and Arabic written one way (no
/// harakat or tatweel; أ إ آ ٱ as ا; ة as ه; ى as ي; ؤ as و; ئ as ي).
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let c = match c {
            '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' => continue,
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ة' => 'ه',
            'ى' | 'ئ' => 'ي',
            'ؤ' => 'و',
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
            'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => 'i',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            'ñ' | 'Ñ' => 'n',
            c => c,
        };
        out.extend(c.to_lowercase());
    }
    out
}

/// Byte ranges of `src` that match `word` the way search does (see [`fold`]).
pub fn find_folded(src: &str, word: &str) -> Vec<std::ops::Range<usize>> {
    let want = fold(word);
    if want.is_empty() {
        return Vec::new();
    }
    // The folded text, and for each of its bytes the source char it came from.
    let mut folded = String::with_capacity(src.len());
    let mut from: Vec<(usize, usize)> = Vec::with_capacity(src.len());
    for (i, c) in src.char_indices() {
        let mut buf = [0u8; 4];
        for f in fold(c.encode_utf8(&mut buf)).chars() {
            for _ in 0..f.len_utf8() {
                from.push((i, i + c.len_utf8()));
            }
            folded.push(f);
        }
    }
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(p) = folded[at..].find(&want) {
        let (s, e) = (at + p, at + p + want.len());
        out.push(from[s].0..from[e - 1].1);
        at = e;
    }
    out
}

/// `dir/stem.ext`, or `dir/stem 2.ext`, `dir/stem 3.ext`… if taken.
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let stem = sanitize(stem);
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{stem} {n}.{ext}")))
        .find(|p| !p.exists())
        .expect("an unused name exists")
}

/// True if `stem` is `want` or one of the names [`unique_path`] makes from it (`want 2`, `want 3`…).
pub fn is_name_or_numbered(stem: &str, want: &str) -> bool {
    stem == want
        || stem
            .strip_prefix(want)
            .and_then(|rest| rest.strip_prefix(' '))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// `dir/name`, or `dir/name 2`, `dir/name 3`… if taken: a folder that doesn't exist yet.
pub fn unique_dir(dir: &Path, name: &str) -> PathBuf {
    let name = sanitize(name);
    let first = dir.join(&name);
    if !first.exists() {
        return first;
    }
    (2..).map(|n| dir.join(format!("{name} {n}"))).find(|p| !p.exists()).expect("an unused name exists")
}

/// A file-name-safe version of `stem`.
pub fn sanitize(stem: &str) -> String {
    let clean: String = stem
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '\0') || c.is_control() { '-' } else { c })
        .collect();
    let clean = clean.trim().trim_start_matches('.').trim();
    if clean.is_empty() { "Untitled".to_string() } else { clean.chars().take(120).collect() }
}

/// Read a whole note as text (invalid UTF-8 is replaced, never fatal).
pub fn read_text(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    Ok(match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    })
}

fn read_head(path: &Path, max: u64) -> io::Result<String> {
    let mut buf = Vec::new();
    fs::File::open(path)?.take(max).read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Write `bytes` to `path` via a temp file in the same folder and a rename.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("note");
    let tmp = dir.join(format!(".{name}.notati-tmp"));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

pub fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn is_hidden(path: &Path) -> bool {
    path.file_name().and_then(|s| s.to_str()).is_some_and(|n| n.starts_with('.'))
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// The sidebar width and split position from the last run, if any.
pub fn load_layout() -> Option<(f32, f32)> {
    let text = fs::read_to_string(config_path()?.with_file_name("layout")).ok()?;
    let mut nums = text.split_whitespace().filter_map(|n| n.parse::<f32>().ok());
    Some((nums.next()?, nums.next()?))
}

pub fn save_layout(sidebar: f32, split: f32) {
    if let Some(path) = config_path().map(|p| p.with_file_name("layout")) {
        let _ = path.parent().map(fs::create_dir_all);
        let _ = write_atomic(&path, format!("{sidebar:.1} {split:.4}\n").as_bytes());
    }
}

/// Folders the list shows closed, from the last run.
pub fn load_collapsed() -> std::collections::HashSet<PathBuf> {
    config_path()
        .and_then(|p| fs::read_to_string(p.with_file_name("collapsed")).ok())
        .map(|t| t.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect())
        .unwrap_or_default()
}

pub fn save_collapsed(set: &std::collections::HashSet<PathBuf>) {
    if let Some(path) = config_path().map(|p| p.with_file_name("collapsed")) {
        let _ = path.parent().map(fs::create_dir_all);
        let mut lines: Vec<String> = set.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        lines.sort();
        let _ = write_atomic(&path, lines.join("\n").as_bytes());
    }
}

/// Notes with a forced text direction, from the last run: `rtl` or `ltr`, a tab, the path.
pub fn load_dirs() -> std::collections::HashMap<PathBuf, crate::state::TextDir> {
    config_path()
        .and_then(|p| fs::read_to_string(p.with_file_name("directions")).ok())
        .map(|t| {
            t.lines()
                .filter_map(|l| l.split_once('\t'))
                .filter_map(|(d, p)| crate::state::TextDir::from_id(d).map(|d| (PathBuf::from(p), d)))
                .collect()
        })
        .unwrap_or_default()
}

pub fn save_dirs(dirs: &std::collections::HashMap<PathBuf, crate::state::TextDir>) {
    if let Some(path) = config_path().map(|p| p.with_file_name("directions")) {
        let _ = path.parent().map(fs::create_dir_all);
        let mut lines: Vec<String> = dirs.iter().map(|(p, d)| format!("{}\t{}", d.id(), p.display())).collect();
        lines.sort();
        let _ = write_atomic(&path, lines.join("\n").as_bytes());
    }
}

/// The tabs from the last run, and the one that was open: the open one first (or an empty
/// line), then one path per line.
pub fn load_tabs() -> (Vec<PathBuf>, Option<PathBuf>) {
    let Some(text) = config_path().and_then(|p| fs::read_to_string(p.with_file_name("tabs")).ok()) else { return (Vec::new(), None) };
    let mut lines = text.lines();
    let open = lines.next().filter(|l| !l.is_empty()).map(PathBuf::from);
    (lines.filter(|l| !l.is_empty()).map(PathBuf::from).collect(), open)
}

pub fn save_tabs(tabs: &[PathBuf], open: Option<&Path>) {
    if let Some(path) = config_path().map(|p| p.with_file_name("tabs")) {
        let _ = path.parent().map(fs::create_dir_all);
        let mut text = open.map(|o| o.display().to_string()).unwrap_or_default();
        for t in tabs {
            text.push('\n');
            text.push_str(&t.display().to_string());
        }
        let _ = write_atomic(&path, text.as_bytes());
    }
}

/// The settings from the last run (defaults when there are none, or in tests).
pub fn load_settings() -> crate::settings::Settings {
    config_path()
        .and_then(|p| fs::read_to_string(p.with_file_name("settings")).ok())
        .map(|t| crate::settings::Settings::parse(&t))
        .unwrap_or_default()
}

pub fn save_settings(s: &crate::settings::Settings) {
    if let Some(path) = config_path().map(|p| p.with_file_name("settings")) {
        let _ = path.parent().map(fs::create_dir_all);
        let _ = write_atomic(&path, s.to_text().as_bytes());
    }
}

fn config_path() -> Option<PathBuf> {
    if std::env::var_os("NOTATI_DIR").is_some() {
        return None; // tests and fixtures never touch the real config
    }
    let base = if cfg!(target_os = "macos") {
        home().join("Library").join("Application Support")
    } else if let Some(x) = std::env::var_os("XDG_CONFIG_HOME") {
        PathBuf::from(x)
    } else {
        home().join(".config")
    };
    Some(base.join("Notati").join("folder"))
}
