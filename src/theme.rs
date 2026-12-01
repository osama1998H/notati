//! Ink on cool paper, with a highlighter. The highlighter is the only loud colour, and it marks
//! only where attention belongs: the open note, selected text, search hits and a failed save.

use rune::{Color, Family, TextStyle};
use rune_kit::{Kit, MarkdownStyle, PaletteSeed};

#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    pub dark: bool,
    /// Window background, sidebar.
    pub paper: Color,
    /// The reading and writing surface.
    pub sheet: Color,
    /// Body text.
    pub ink: Color,
    /// Secondary text, rules, icons.
    pub graphite: Color,
    /// Hairlines between areas.
    pub rule: Color,
    /// The one accent.
    pub highlighter: Color,
    /// Text drawn on the highlighter.
    pub on_highlighter: Color,
    /// Pointer-over wash for rows and buttons.
    pub hover: Color,
    /// Text selection.
    pub selection: Color,
    /// Code block fill.
    pub code_fill: Color,
    /// Selection outlines and handles on a canvas (the kit's ink blue).
    pub accent: Color,
    /// The sticky note: smaller type, tighter spacing.
    pub compact: bool,
    /// Direction of the open note's text: automatic per paragraph, or forced either way.
    pub text_dir: rune::Direction,
    /// The reading face and how much to scale the page's type (Settings).
    pub read_family: Family,
    pub read_scale: f32,
}

fn hex(c: &str) -> Color {
    rune::color::hex(c).expect("valid hex colour")
}

pub fn tokens(dark: bool) -> Tokens {
    if dark {
        Tokens {
            dark,
            paper: hex("#171B21"),
            sheet: hex("#1E242C"),
            ink: hex("#E4E7EB"),
            graphite: hex("#8B94A0"),
            rule: hex("#2B323C"),
            highlighter: hex("#D9BC3A"),
            on_highlighter: hex("#1B1A12"),
            hover: hex("#E4E7EB").alpha(0.06),
            selection: hex("#D9BC3A").alpha(0.32),
            code_fill: hex("#171B21"),
            accent: hex("#8FB0E0"),
            compact: false,
            text_dir: rune::Direction::Auto,
            read_family: SERIF,
            read_scale: 1.0,
        }
    } else {
        Tokens {
            dark,
            paper: hex("#F3F5F4"),
            sheet: hex("#FFFFFF"),
            ink: hex("#1F2A3A"),
            graphite: hex("#6B7480"),
            rule: hex("#DFE4E2"),
            highlighter: hex("#F2D544"),
            on_highlighter: hex("#1F2A3A"),
            hover: hex("#1F2A3A").alpha(0.05),
            selection: hex("#F2D544").alpha(0.55),
            code_fill: hex("#F3F5F4"),
            accent: hex("#2E6BD6"),
            compact: false,
            text_dir: rune::Direction::Auto,
            read_family: SERIF,
            read_scale: 1.0,
        }
    }
}

/// The sticky note: highlighter paper instead of white, same ink, smaller type.
pub fn sticky_tokens(dark: bool) -> Tokens {
    let base = tokens(dark);
    if dark {
        Tokens {
            paper: hex("#2C2A20"),
            sheet: hex("#25231B"),
            rule: hex("#3D3A2C"),
            code_fill: hex("#1E1D17"),
            hover: hex("#F2E7B8").alpha(0.06),
            compact: true,
            ..base
        }
    } else {
        Tokens {
            paper: hex("#F6EAA9"),
            sheet: hex("#FCF5CF"),
            rule: hex("#E6D896"),
            code_fill: hex("#F6EDBE"),
            hover: hex("#1F2A3A").alpha(0.05),
            selection: hex("#F2D544").alpha(0.7),
            compact: true,
            ..base
        }
    }
}

/// Body text for the page (or the sticky note), in the reading face and size from Settings.
pub fn body(t: &Tokens) -> TextStyle {
    let (size, lh) = if t.compact { (15.0, 23.0) } else { (17.0, 28.0) };
    let k = t.read_scale;
    TextStyle { family: t.read_family, ..TextStyle::new(size * k, 400.0).lh((lh * k).round()) }
}

/// Heading faces for the page (or the sticky note), in the reading face and size from Settings.
pub fn heading(t: &Tokens, level: u8) -> TextStyle {
    let (size, weight, lh) = match (t.compact, level) {
        (false, 1) => (32.0, 650.0, 40.0),
        (false, 2) => (24.0, 620.0, 32.0),
        (false, 3) => (19.0, 620.0, 28.0),
        (false, _) => (17.0, 620.0, 28.0),
        (true, 1) => (21.0, 650.0, 28.0),
        (true, 2) => (18.0, 630.0, 25.0),
        (true, 3) => (16.0, 630.0, 23.0),
        (true, _) => (15.0, 630.0, 23.0),
    };
    let k = t.read_scale;
    TextStyle { family: t.read_family, ..TextStyle::new(size * k, weight).lh((lh * k).round()) }
}

/// rune-kit's component kit seeded from the tokens. Its accent (focus rings, checkboxes) is a
/// deep ink blue: the yellow is too light to carry a tick or a ring.
pub fn kit(dark: bool) -> &'static Kit {
    static D: std::sync::OnceLock<Kit> = std::sync::OnceLock::new();
    static L: std::sync::OnceLock<Kit> = std::sync::OnceLock::new();
    if dark {
        D.get_or_init(|| Kit::from_palette(PaletteSeed { bg: hex("#1E242C"), fg: hex("#E4E7EB"), accent: hex("#8FB0E0") }))
    } else {
        L.get_or_init(|| Kit::from_palette(PaletteSeed { bg: hex("#FFFFFF"), fg: hex("#1F2A3A"), accent: hex("#2E4E7E") }))
    }
}

/// Text on a canvas: the system face, so drawings read like the app's own labels.
pub fn canvas_text(size: f32) -> TextStyle {
    TextStyle::new(size, 450.0).lh(crate::canvas::file::line_height(size))
}

/// The reading face: New York ships with macOS; the rest are fallbacks.
pub const SERIF: Family = Family::Named("Charter, Georgia");

/// Widest the reading column gets, in points (about 70 characters of body text).
pub const MEASURE: f32 = 680.0;

pub const READ_BODY: TextStyle = TextStyle { family: SERIF, ..TextStyle::new(17.0, 400.0).lh(28.0) };
pub const EDIT_BODY: TextStyle = TextStyle { family: Family::SystemMono, ..TextStyle::new(14.0, 400.0).lh(23.0) };
pub const UI: TextStyle = TextStyle::new(13.0, 450.0).lh(18.0);
pub const UI_STRONG: TextStyle = TextStyle::new(13.0, 600.0).lh(18.0);
pub const UI_SMALL: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
pub const TITLE: TextStyle = TextStyle::new(14.0, 600.0).lh(20.0);

pub fn markdown_style(t: &Tokens, k: &Kit) -> MarkdownStyle {
    MarkdownStyle::from_kit(k)
        .text(t.ink)
        .heading_color(t.ink)
        .strong_color(t.ink)
        .muted(t.graphite)
        .body_font(body(t))
        .heading_font(1, heading(t, 1))
        .heading_font(2, heading(t, 2))
        .heading_font(3, heading(t, 3))
        .heading_font(4, heading(t, 4))
        .heading_margin(1, 8.0, 18.0)
        .heading_margin(2, 30.0, 10.0)
        .heading_margin(3, 24.0, 8.0)
        .paragraph_margin(0.0, 16.0)
        .link(t.ink)
        .link_underline(t.graphite.alpha(0.6))
        .link_hover(t.ink)
        .inline_code_bg(t.code_fill)
        .inline_code_text(t.ink)
        .code_block(t.code_fill, t.rule)
        .code_block_font(TextStyle { family: Family::SystemMono, ..TextStyle::new(13.5, 400.0).lh(21.0) })
        .code_block_radius(8.0)
        .quote(t.rule, 2.0, 16.0, t.graphite)
        .rule(t.rule)
        .table_header_fill(t.code_fill)
        .table_header_text(t.ink)
        .table_rules(t.rule)
        .table_outline(Some(t.rule))
        .table_header_rule(t.rule)
        .selection(t.selection)
        .highlight_bg(t.highlighter.alpha(0.6))
}

/// The same style at another size.
pub trait Sz {
    fn sz(self, size: f32) -> Self;
}

impl Sz for TextStyle {
    fn sz(self, size: f32) -> Self {
        TextStyle { size, ..self }
    }
}
