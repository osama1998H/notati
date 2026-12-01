//! A canvas on disk is `Name.canvas.svg`: a real SVG picture, so Finder, a browser, GitHub or any
//! markdown app shows it, with the drawing itself kept inside as plain lines Notati reads back.
//!
//! The lines live in `<metadata id="notati-canvas">`, one item per line, tab-separated:
//!
//! ```text
//! notati-canvas 1
//! rect→1→blue→regular→fill→40 40 200 120→Start
//! line→3→ink→regular→arrow-end→204 80 1 296 80 2 0→
//! ```
//!
//! (`→` stands for a tab.) Fields: kind, id, colour, weight, flags (`-` for none), numbers, text (`\n`, `\t` and `\\`
//! escaped). The numbers: a box's corners; a line's two ends (x, y, attached shape id or 0) and
//! its bend; a pen stroke's points; a text's top-left corner and size.

use super::model::{Arrows, Doc, End, Form, Geom, Ink, Item, Rect, Style, Weight, arrow_head, control, diamond_points};

const MAGIC: &str = "notati-canvas";
const VERSION: u32 = 1;
/// The double extension that marks a canvas.
pub const EXT: &str = "canvas.svg";
/// Space around the drawing in the SVG picture.
const MARGIN: f32 = 16.0;
const FONT: &str = "-apple-system, BlinkMacSystemFont, 'Helvetica Neue', Helvetica, Arial, sans-serif";

/// The drawing as Notati's lines.
pub fn to_text(doc: &Doc) -> String {
    let mut out = format!("{MAGIC} {VERSION}\n");
    for item in &doc.items {
        let (kind, nums, flags): (&str, Vec<f32>, Vec<&str>) = match &item.geom {
            Geom::Shape { form, a, b } => (form.id(), vec![a[0], a[1], b[0], b[1]], Vec::new()),
            Geom::Line { from, to, bend, arrows } => {
                let bind = |e: &End| e.bind.unwrap_or(0) as f32;
                let flags = match arrows {
                    Arrows::None => vec![],
                    Arrows::End => vec!["arrow-end"],
                    Arrows::Both => vec!["arrow-both"],
                };
                ("line", vec![from.at[0], from.at[1], bind(from), to.at[0], to.at[1], bind(to), *bend], flags)
            }
            Geom::Pen { points } => ("pen", points.iter().flat_map(|p| [p[0], p[1]]).collect(), Vec::new()),
            Geom::Text { at, size } => ("text", vec![at[0], at[1], size[0], size[1]], Vec::new()),
        };
        let mut flags = flags;
        if item.style.fill {
            flags.insert(0, "fill");
        }
        let flags = if flags.is_empty() { "-".to_string() } else { flags.join(",") };
        let nums: Vec<String> = nums.iter().map(|n| num(*n)).collect();
        out.push_str(&format!(
            "{kind}\t{}\t{}\t{}\t{flags}\t{}\t{}\n",
            item.id,
            item.style.ink.id(),
            item.style.weight.id(),
            nums.join(" "),
            escape(&item.text)
        ));
    }
    out
}

/// Reads Notati's lines back. Lines it doesn't understand are skipped, so a newer file still
/// opens; a file that isn't a canvas at all is `None`.
pub fn parse(text: &str) -> Option<Doc> {
    let mut lines = text.trim_start().lines();
    let head = lines.next()?.trim();
    let version: u32 = head.strip_prefix(MAGIC)?.trim().parse().ok()?;
    if version == 0 {
        return None;
    }
    let mut doc = Doc::new();
    for line in lines {
        if let Some(item) = parse_item(line) {
            doc.push(item);
        }
    }
    doc.resolve();
    Some(doc)
}

fn parse_item(line: &str) -> Option<Item> {
    let f: Vec<&str> = line.split('\t').collect();
    if f.len() < 6 {
        return None;
    }
    let id: u32 = f[1].parse().ok().filter(|&id| id > 0)?;
    let ink = Ink::from_id(f[2]).unwrap_or_default();
    let weight = Weight::from_id(f[3]).unwrap_or_default();
    let flags: Vec<&str> = f[4].split(',').collect();
    let n: Vec<f32> = f[5].split_whitespace().filter_map(|s| s.parse::<f32>().ok()).filter(|v| v.is_finite()).collect();
    let text = f.get(6).map(|t| unescape(t)).unwrap_or_default();
    let pt = |i: usize| [n[i], n[i + 1]];
    let shape = |form| (n.len() >= 4).then(|| Geom::Shape { form, a: pt(0), b: pt(2) });
    let geom = match f[0] {
        "rect" => shape(Form::Rect)?,
        "ellipse" => shape(Form::Ellipse)?,
        "diamond" => shape(Form::Diamond)?,
        "line" if n.len() >= 7 => {
            let bind = |v: f32| (v >= 1.0).then_some(v as u32);
            let arrows = if flags.contains(&"arrow-both") {
                Arrows::Both
            } else if flags.contains(&"arrow-end") {
                Arrows::End
            } else {
                Arrows::None
            };
            Geom::Line { from: End { at: pt(0), bind: bind(n[2]) }, to: End { at: pt(3), bind: bind(n[5]) }, bend: n[6], arrows }
        }
        "pen" if n.len() >= 2 => Geom::Pen { points: n.as_chunks::<2>().0.to_vec() },
        "text" if n.len() >= 4 => Geom::Text { at: pt(0), size: pt(2) },
        _ => return None,
    };
    Some(Item { id, geom, style: Style { ink, weight, fill: flags.contains(&"fill") }, text })
}

/// The whole file: a picture of the drawing with the drawing's lines inside.
/// `wrap(text, size, width)` splits a label into the lines it takes at `width`.
pub fn to_svg(doc: &Doc, wrap: &dyn Fn(&str, f32, f32) -> Vec<String>) -> String {
    let b = doc.bounds().unwrap_or([0.0, 0.0, 320.0, 180.0]);
    let (x, y) = (b[0] - MARGIN, b[1] - MARGIN);
    let (w, h) = (b[2] - b[0] + MARGIN * 2.0, b[3] - b[1] + MARGIN * 2.0);
    let mut s = String::new();
    s.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" width=\"{}\" height=\"{}\" font-family=\"{FONT}\">\n",
        num(x), num(y), num(w), num(h), num(w.ceil()), num(h.ceil())
    ));
    s.push_str("<metadata id=\"notati-canvas\">\n");
    s.push_str(&xml(&to_text(doc)));
    s.push_str("</metadata>\n");
    s.push_str(&style_sheet(doc));
    s.push_str(&format!("<rect class=\"page\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"8\"/>\n", num(x), num(y), num(w), num(h)));
    s.push_str("<g fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n");
    for item in &doc.items {
        item_svg(&mut s, item, wrap);
    }
    s.push_str("</g>\n</svg>\n");
    s
}

/// Reads the drawing out of a canvas file.
pub fn from_svg(svg: &str) -> Option<Doc> {
    let start = svg.find("<metadata id=\"notati-canvas\">")?;
    let body = &svg[start..];
    let open = body.find('>')? + 1;
    let close = body.find("</metadata>")?;
    parse(&unxml(body.get(open..close)?))
}

/// One class per colour in use, light and dark, so the picture follows the viewer's appearance.
fn style_sheet(doc: &Doc) -> String {
    let mut used: Vec<Ink> = doc.items.iter().map(|i| i.style.ink).collect();
    used.sort_by_key(|i| *i as u8);
    used.dedup();
    let rules = |dark: bool| {
        used.iter()
            .map(|i| {
                let (id, hex) = (i.id(), i.hex(dark));
                format!(".s-{id}{{stroke:{hex}}}.f-{id}{{fill:{hex}}}.t-{id}{{fill:{hex};fill-opacity:{}}}", i.tint(dark))
            })
            .collect::<String>()
    };
    // The page colour goes with the ink, so a viewer that picks dark ink but paints a white
    // backdrop (or the other way round) still shows the drawing.
    format!(
        "<style>.page{{fill:#FFFFFF}}{}@media (prefers-color-scheme:dark){{.page{{fill:#1E242C}}{}}}</style>\n",
        rules(false),
        rules(true)
    )
}

fn item_svg(s: &mut String, item: &Item, wrap: &dyn Fn(&str, f32, f32) -> Vec<String>) {
    let ink = item.style.ink.id();
    let w = num(item.style.weight.width());
    let fill = if item.style.fill { format!(" class=\"t-{ink}\"") } else { String::new() };
    let stroke = format!("class=\"s-{ink}\" stroke-width=\"{w}\"");
    match &item.geom {
        Geom::Shape { form, .. } => {
            let f = item.frame();
            let outline = match form {
                Form::Rect => format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"4\"", num(f[0]), num(f[1]), num(f[2] - f[0]), num(f[3] - f[1])),
                Form::Ellipse => format!(
                    "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"",
                    num((f[0] + f[2]) / 2.0), num((f[1] + f[3]) / 2.0), num((f[2] - f[0]) / 2.0), num((f[3] - f[1]) / 2.0)
                ),
                Form::Diamond => format!("<polygon points=\"{}\"", points(&diamond_points(f))),
            };
            if item.style.fill {
                s.push_str(&format!("{outline}{fill} stroke=\"none\"/>\n"));
            }
            s.push_str(&format!("{outline} {stroke}/>\n"));
            if !item.text.trim().is_empty() {
                label_svg(s, item, f, wrap);
            }
        }
        Geom::Line { from, to, bend, arrows } => {
            let (a, b) = (from.at, to.at);
            let d = if bend.abs() < 0.5 {
                format!("M{} {}L{} {}", num(a[0]), num(a[1]), num(b[0]), num(b[1]))
            } else {
                let c = control(a, b, *bend);
                format!("M{} {}Q{} {} {} {}", num(a[0]), num(a[1]), num(c[0]), num(c[1]), num(b[0]), num(b[1]))
            };
            s.push_str(&format!("<path d=\"{d}\" {stroke}/>\n"));
            let width = item.style.weight.width();
            let ctrl = if bend.abs() < 0.5 { None } else { Some(control(a, b, *bend)) };
            if *arrows != Arrows::None {
                let head = arrow_head(ctrl.unwrap_or(a), b, width);
                s.push_str(&format!("<polyline points=\"{}\" {stroke}/>\n", points(&head)));
            }
            if *arrows == Arrows::Both {
                let head = arrow_head(ctrl.unwrap_or(b), a, width);
                s.push_str(&format!("<polyline points=\"{}\" {stroke}/>\n", points(&head)));
            }
        }
        Geom::Pen { points: pts } => {
            if pts.len() == 1 {
                let r = item.style.weight.width() / 2.0;
                s.push_str(&format!("<circle cx=\"{}\" cy=\"{}\" r=\"{}\" class=\"f-{ink}\"/>\n", num(pts[0][0]), num(pts[0][1]), num(r)));
            } else {
                s.push_str(&format!("<polyline points=\"{}\" {stroke}/>\n", points(pts)));
            }
        }
        Geom::Text { at, .. } => {
            let size = item.style.weight.text_size();
            let lh = line_height(size);
            s.push_str(&format!("<text class=\"f-{ink}\" font-size=\"{}\">", num(size)));
            for (i, line) in item.text.split('\n').enumerate() {
                let baseline = at[1] + lh * i as f32 + size * 1.0;
                s.push_str(&format!("<tspan x=\"{}\" y=\"{}\">{}</tspan>", num(at[0]), num(baseline), xml(line)));
            }
            s.push_str("</text>\n");
        }
    }
}

/// A box's label, centred, in the lines it wraps to.
fn label_svg(s: &mut String, item: &Item, f: Rect, wrap: &dyn Fn(&str, f32, f32) -> Vec<String>) {
    let size = super::model::LABEL_SIZE;
    let lh = line_height(size);
    let width = label_width(item, f);
    let lines = wrap(item.text.trim(), size, width);
    let cx = (f[0] + f[2]) / 2.0;
    let top = (f[1] + f[3]) / 2.0 - lh * lines.len() as f32 / 2.0;
    s.push_str(&format!("<text class=\"f-{}\" font-size=\"{}\" text-anchor=\"middle\">", item.style.ink.id(), num(size)));
    for (i, line) in lines.iter().enumerate() {
        let baseline = top + lh * i as f32 + lh * 0.5 + size * 0.36;
        s.push_str(&format!("<tspan x=\"{}\" y=\"{}\">{}</tspan>", num(cx), num(baseline), xml(line)));
    }
    s.push_str("</text>\n");
}

/// How wide a box's label may run: an ellipse or diamond holds less than its box.
pub fn label_width(item: &Item, f: Rect) -> f32 {
    let w = f[2] - f[0];
    let inner = match item.geom {
        Geom::Shape { form: Form::Ellipse, .. } => w * 0.74,
        Geom::Shape { form: Form::Diamond, .. } => w * 0.55,
        _ => w,
    };
    (inner - super::model::LABEL_PAD * 2.0).max(20.0)
}

pub fn line_height(size: f32) -> f32 {
    (size * 1.3).round()
}

fn points(pts: &[[f32; 2]]) -> String {
    pts.iter().map(|p| format!("{},{}", num(p[0]), num(p[1]))).collect::<Vec<_>>().join(" ")
}

/// A number with at most one decimal and no trailing zero.
fn num(v: f32) -> String {
    let r = (v * 10.0).round() / 10.0;
    let r = if r == 0.0 { 0.0 } else { r };
    if r.fract() == 0.0 { format!("{}", r as i64) } else { format!("{r:.1}") }
}

fn escape(t: &str) -> String {
    t.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t").replace('\r', "")
}

fn unescape(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut chars = t.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

fn xml(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn unxml(t: &str) -> String {
    t.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}
