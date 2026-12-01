use super::*;

#[test]
fn settings_round_trip_and_ignore_junk() {
    let s = Settings { appearance: Appearance::Dark, font: ReadFont::Palatino, size: TextSize::Large, new_note: NewNoteView::Read };
    assert_eq!(Settings::parse(&s.to_text()), s);
    assert_eq!(Settings::parse("garbage\nfont = Comic Sans\nsize=Small"), Settings { size: TextSize::Small, ..Settings::default() });
    assert_eq!(Settings::parse(""), Settings::default());
}
