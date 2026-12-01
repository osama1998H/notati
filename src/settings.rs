//! A few settings, kept small: appearance, reading font and size, where new notes open, and
//! (through the store) the notes folder. Saved as `key = value` lines next to the folder choice.

use rune::{ColorScheme, Family};

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Appearance::System => "System",
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
        }
    }

    pub fn scheme(self) -> ColorScheme {
        match self {
            Appearance::System => ColorScheme::System,
            Appearance::Light => ColorScheme::Light,
            Appearance::Dark => ColorScheme::Dark,
        }
    }

    /// Dark or not, given what the system says.
    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Appearance::System => system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }
}

/// The face notes are read in. All ship with macOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadFont {
    Charter,
    Georgia,
    Palatino,
    Sans,
}

impl ReadFont {
    pub const ALL: [ReadFont; 4] = [ReadFont::Charter, ReadFont::Georgia, ReadFont::Palatino, ReadFont::Sans];

    pub fn label(self) -> &'static str {
        match self {
            ReadFont::Charter => "Charter",
            ReadFont::Georgia => "Georgia",
            ReadFont::Palatino => "Palatino",
            ReadFont::Sans => "System",
        }
    }

    pub fn family(self) -> Family {
        match self {
            ReadFont::Charter => Family::Named("Charter, Georgia"),
            ReadFont::Georgia => Family::Named("Georgia, Charter"),
            ReadFont::Palatino => Family::Named("Palatino, Charter"),
            ReadFont::Sans => Family::Sans,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextSize {
    Small,
    Default,
    Large,
}

impl TextSize {
    pub const ALL: [TextSize; 3] = [TextSize::Small, TextSize::Default, TextSize::Large];

    pub fn label(self) -> &'static str {
        match self {
            TextSize::Small => "Small",
            TextSize::Default => "Default",
            TextSize::Large => "Large",
        }
    }

    /// Multiplies the page's type sizes.
    pub fn scale(self) -> f32 {
        match self {
            TextSize::Small => 15.0 / 17.0,
            TextSize::Default => 1.0,
            TextSize::Large => 19.0 / 17.0,
        }
    }
}

/// How a new note (⌘N) opens: in the markdown editor, or on the page, ready to type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewNoteView {
    Write,
    Read,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub appearance: Appearance,
    pub font: ReadFont,
    pub size: TextSize,
    pub new_note: NewNoteView,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { appearance: Appearance::System, font: ReadFont::Charter, size: TextSize::Default, new_note: NewNoteView::Write }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "appearance" => s.appearance = Appearance::ALL.into_iter().find(|a| a.label() == v).unwrap_or(s.appearance),
                "font" => s.font = ReadFont::ALL.into_iter().find(|f| f.label() == v).unwrap_or(s.font),
                "size" => s.size = TextSize::ALL.into_iter().find(|z| z.label() == v).unwrap_or(s.size),
                "new_note" => s.new_note = if v == "Read" { NewNoteView::Read } else { NewNoteView::Write },
                _ => {}
            }
        }
        s
    }

    pub fn to_text(self) -> String {
        let new_note = match self.new_note {
            NewNoteView::Write => "Write",
            NewNoteView::Read => "Read",
        };
        format!(
            "appearance = {}\nfont = {}\nsize = {}\nnew_note = {new_note}\n",
            self.appearance.label(),
            self.font.label(),
            self.size.label()
        )
    }
}
