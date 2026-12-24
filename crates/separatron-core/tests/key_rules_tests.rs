use separatron_core::{
    ChordRules, ChordSpan, KeyRules, LyricLine, LyricWord, LyricsDraft, LyricsEdit, LyricsFile, LyricsSource, StemKind,
};

fn spans(chords: &[&str]) -> Vec<ChordSpan> {
    let at = |index: usize| index as f64 * 2.0;
    chords.iter().enumerate().map(|(index, chord)| ChordSpan::new(at(index), at(index + 1), *chord)).collect()
}

fn key_name(chords: &[&str], semitones: i32) -> Option<String> {
    KeyRules::key(&spans(chords)).map(|key| KeyRules::name(key, semitones))
}

#[test]
fn the_key_fits_all_the_chords_not_only_the_longest() {
    let cases: [(&[&str], &str); 6] = [
        (&["G:maj", "D:maj", "E:min", "C:maj"], "G"),
        // D plays longest, and the song is in G.
        (&["G:maj", "D:maj", "D:7", "C:maj", "D:maj", "G:maj"], "G"),
        (&["A:min", "F:maj", "G:maj", "A:min"], "Am"),
        (&["A:min", "D:min", "E:7", "A:min"], "Am"),
        (&["Bb:maj", "Eb:maj", "F:7", "Bb:maj"], "B♭"),
        (&["N", "F#:min", "B:min", "C#:7", "F#:min"], "F♯m"),
    ];
    for (chords, expected) in cases {
        assert_eq!(key_name(chords, 0).as_deref(), Some(expected), "{chords:?}");
    }
}

#[test]
fn a_moved_key_is_spelled_as_musicians_do() {
    let g = ["G:maj", "D:maj", "E:min", "C:maj", "G:maj"];
    assert_eq!(key_name(&g, 2).as_deref(), Some("A"));
    assert_eq!(key_name(&g, 3).as_deref(), Some("B♭"));
    assert_eq!(key_name(&g, -3).as_deref(), Some("E"));
    assert_eq!(key_name(&["N"], 0), None);
    assert_eq!(KeyRules::key(&[]), None);
}

#[test]
fn the_key_stays_in_its_range() {
    assert_eq!(KeyRules::RANGE, -6..=6);
    assert_eq!([9, -9, 3].map(KeyRules::clamped), [6, -6, 3]);
    assert_eq!([2, -3, 0].map(KeyRules::label), ["+2", "-3", "0"]);
}

#[test]
fn the_key_and_the_capo_add_up() {
    let g = spans(&["G:maj", "D:maj/3", "N"]);
    // Up a tone: G sounds A. With the capo on 2, it is played as G again.
    let names: Vec<Option<String>> = ChordRules::shapes(&g, -2).iter().map(ChordSpan::name).collect();
    assert_eq!(names, [Some("A".to_owned()), Some("E/G♯".to_owned()), None]);
    assert_eq!(ChordRules::shapes(&g, 2 - 2), g);
}

#[test]
fn a_chord_typed_in_another_key_is_saved_as_recorded() {
    // Typed in the editor two semitones up, A is G in chords.json.
    let line = LyricLine::new(0.0, 2.0, vec![LyricWord::new("Hello", 0.0, 2.0)]);
    let lyrics = LyricsFile::new(LyricsSource::Transcribed, None, vec![line]);
    let mut draft = LyricsDraft::with_capo(&lyrics, &spans(&["G:maj"]), -2);
    assert_eq!(draft.lines[0].chords[0].name, "A");
    assert!(!draft.is_changed());
    draft.lines[0].chords[0].name = "B".into();
    assert_eq!(LyricsEdit::chords(&draft)[0].chord, "A:maj");
}

#[test]
fn only_the_drums_keep_their_pitch() {
    let kept: Vec<StemKind> = StemKind::ALL.into_iter().filter(|kind| kind.keeps_pitch()).collect();
    use StemKind::*;
    assert_eq!(kept, [Drums, Kick, Snare, Toms, Hihat, Ride, Crash]);
    assert_eq!((KeyRules::shift_of(Kick, 3), KeyRules::shift_of(Instrumental, 3)), (0, 3));
}
