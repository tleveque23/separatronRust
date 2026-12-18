//! Port of the Swift app's `GuitarChordTests.swift`.

use std::collections::HashSet;

use separatron_core::*;

/// The notes each Harte quality may have, and those it must have, above the root.
const QUALITIES: [(&str, &[i32], &[i32]); 21] = [
    ("maj", &[0, 4, 7], &[0, 4]),
    ("min", &[0, 3, 7], &[0, 3]),
    ("7", &[0, 4, 7, 10], &[0, 4, 10]),
    ("maj7", &[0, 4, 7, 11], &[0, 4, 11]),
    ("min7", &[0, 3, 7, 10], &[0, 3, 10]),
    ("dim", &[0, 3, 6], &[0, 3, 6]),
    ("aug", &[0, 4, 8], &[0, 4, 8]),
    ("dim7", &[0, 3, 6, 9], &[0, 3, 6, 9]),
    ("hdim7", &[0, 3, 6, 10], &[0, 3, 6, 10]),
    ("minmaj7", &[0, 3, 7, 11], &[0, 3, 11]),
    ("maj6", &[0, 4, 7, 9], &[0, 4, 9]),
    ("min6", &[0, 3, 7, 9], &[0, 3, 9]),
    ("9", &[0, 2, 4, 7, 10], &[0, 2, 4, 10]),
    ("maj9", &[0, 2, 4, 7, 11], &[0, 2, 4, 11]),
    ("min9", &[0, 2, 3, 7, 10], &[0, 2, 3, 10]),
    ("11", &[0, 2, 4, 5, 7, 10], &[0, 5, 10]),
    ("13", &[0, 2, 4, 5, 7, 9, 10], &[0, 4, 9, 10]),
    ("sus2", &[0, 2, 7], &[0, 2]),
    ("sus4", &[0, 5, 7], &[0, 5]),
    ("5", &[0, 7], &[0, 7]),
    ("1", &[0, 7], &[0]),
];
const ROOTS: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

fn chord(harte: &str) -> &'static GuitarChord {
    GuitarChords::chord(harte).unwrap_or_else(|| panic!("no shape for {harte}"))
}

#[test]
fn every_chord_the_app_shows_has_a_guitar_shape_with_its_notes_its_root_lowest() {
    for (root, root_name) in ROOTS.iter().enumerate() {
        let root = root as i32;
        for (quality, allowed, required) in QUALITIES {
            let harte = format!("{root_name}:{quality}");
            let chord = chord(&harte);
            let notes = chord.notes();
            let pitches: HashSet<i32> = notes.iter().map(|note| note % 12).collect();
            let allowed: HashSet<i32> = allowed.iter().map(|n| (n + root) % 12).collect();
            let required: HashSet<i32> = required.iter().map(|n| (n + root) % 12).collect();
            assert!(pitches.is_subset(&allowed), "{harte}");
            assert!(required.is_subset(&pitches), "{harte}");
            assert_eq!(notes.iter().min().map(|note| note % 12), Some(root), "{harte}");
            assert!(chord.frets.iter().all(|&fret| fret <= GuitarChord::FRETS_SHOWN), "{harte}");
        }
    }
}

#[test]
fn slash_chords_have_their_bass_lowest_when_the_table_has_them() {
    for (root, root_name) in ROOTS.iter().enumerate() {
        for quality in ["maj", "min", "7", "min7"] {
            for (degree, semitones) in [("3", 4), ("b3", 3), ("5", 7), ("b7", 10), ("7", 11)] {
                let harte = format!("{root_name}:{quality}/{degree}");
                let slash = chord(&harte);
                let plain = chord(&format!("{root_name}:{quality}"));
                let lowest = slash.notes().into_iter().min().unwrap();
                // Its own shape, bass lowest, or the chord without its bass.
                assert!(lowest % 12 == (root as i32 + semitones) % 12 || slash == plain, "{harte}");
            }
        }
    }
}

#[test]
fn the_shapes_guitarists_know() {
    for (harte, first_fret, frets) in [
        ("C:maj", 1, [-1, 3, 2, 0, 1, 0]),
        ("G:maj", 1, [3, 2, 0, 0, 0, 3]),
        ("A:min", 1, [-1, 0, 2, 2, 1, 0]),
        ("E:min", 1, [0, 2, 2, 0, 0, 0]),
        ("D:maj", 1, [-1, -1, 0, 2, 3, 2]),
        ("B:min", 1, [-1, 2, 4, 4, 3, 2]),
        ("F:maj", 1, [1, 3, 3, 2, 1, 1]),
        ("G:maj/3", 1, [-1, 2, 0, 0, 3, 3]),
        ("D:maj/3", 1, [2, 0, 0, 2, 3, 2]),
        ("A:min/b7", 1, [3, 0, 2, 2, 1, 0]),
        ("C:maj/5", 1, [3, 3, 2, 0, 1, 0]),
    ] {
        let chord = chord(harte);
        assert_eq!(chord.first_fret, first_fret, "{harte}");
        assert_eq!(chord.frets, frets, "{harte}");
    }
}

#[test]
fn a_barre_covers_the_strings_from_the_first_held_at_its_fret_to_the_last() {
    let f = chord("F:maj");
    assert_eq!(f.barres, [1]);
    assert_eq!(f.barre_strings(1), Some(0..=5));
    assert_eq!(chord("B:min").barre_strings(2), Some(1..=5));
}

#[test]
fn up_the_neck_the_diagram_starts_at_the_first_fret_held() {
    // The power chord on the A string, third fret.
    let chord = chord("C:5");
    assert_eq!(chord.first_fret, 3);
    assert_eq!(chord.frets, [-1, 1, 3, 3, -1, -1]);
    assert_eq!(chord.notes(), [48, 55, 60]);
}

#[test]
fn no_shape_for_no_chord_and_a_slash_chord_with_no_shape_falls_back_to_its_chord() {
    assert!(GuitarChords::chord("N").is_none());
    assert!(GuitarChords::chord("C:weird").is_none());
    assert_eq!(ChordRules::parts("G:maj/3"), Some((7, "maj", 4)));
    assert_eq!(ChordRules::parts("A"), Some((9, "maj", 0)));
}

#[test]
fn the_middle_of_the_row_follows_the_chords_and_slides_to_the_next_one() {
    let spans = [
        ChordSpan::new(0.0, 2.0, "C:maj"),
        ChordSpan::new(2.0, 3.0, "N"),
        ChordSpan::new(3.0, 5.0, "G:maj"),
        ChordSpan::new(5.0, 8.0, "A:min"),
    ];
    let chords = ChordDiagramStrip::chords(&spans);
    assert_eq!(chords.iter().map(|c| c.chord.as_str()).collect::<Vec<_>>(), ["C:maj", "G:maj", "A:min"]);
    assert_eq!(ChordDiagramStrip::focus(-1.0, &chords), 0.0);
    assert_eq!(ChordDiagramStrip::focus(1.0, &chords), 0.0);
    // In the gap, the last chord stays in the middle.
    assert_eq!(ChordDiagramStrip::focus(2.5, &chords), 0.0);
    // Half way through the slide to G, which is in the middle when it starts (a click on it goes there).
    assert!((ChordDiagramStrip::focus(3.0 - ChordDiagramStrip::SLIDE / 2.0, &chords) - 0.5).abs() < 0.0001);
    assert_eq!(ChordDiagramStrip::focus(4.0, &chords), 1.0);
    assert_eq!(ChordDiagramStrip::focus(3.0, &chords), 1.0);
    assert_eq!(ChordDiagramStrip::focus(5.0, &chords), 2.0);
    assert_eq!(ChordDiagramStrip::focus(20.0, &chords), 2.0);
    // A chord shorter than the slide too.
    let short =
        [ChordSpan::new(0.0, 1.0, "C:maj"), ChordSpan::new(1.0, 1.1, "G:maj"), ChordSpan::new(1.1, 2.0, "A:min")];
    assert_eq!(ChordDiagramStrip::focus(1.0, &short), 1.0);
    assert_eq!(ChordDiagramStrip::focus(1.1, &short), 2.0);
    assert_eq!(ChordDiagramStrip::focus(1.0, &[]), 0.0);
    // The chord playing: from its very start, not while the row slides to it.
    assert_eq!(ChordDiagramStrip::playing(-1.0, &chords), 0);
    assert_eq!(ChordDiagramStrip::playing(2.5, &chords), 0);
    assert_eq!(ChordDiagramStrip::playing(3.0, &chords), 1);
    assert_eq!(ChordDiagramStrip::playing(20.0, &chords), 2);
}

#[test]
fn diagrams_fade_away_from_the_middle() {
    assert_eq!(ChordDiagramStrip::opacity(0.0), 1.0);
    assert_eq!(ChordDiagramStrip::opacity(-1.0), 0.55);
    assert_eq!(ChordDiagramStrip::opacity(2.0), 0.3);
    assert!((ChordDiagramStrip::opacity(0.5) - 0.775).abs() < 0.0001);
    assert_eq!(ChordDiagramStrip::opacity(3.0), 0.15);
    assert_eq!(ChordDiagramStrip::opacity(4.0), 0.0);
    let shown: Vec<usize> = ChordDiagramStrip::visible(5.0, 20, 2.0).into_iter().map(|(index, _)| index).collect();
    assert_eq!(shown, [3, 4, 5, 6, 7]);
    let all: Vec<usize> = ChordDiagramStrip::visible(0.0, 3, 10.0).into_iter().map(|(index, _)| index).collect();
    assert_eq!(all, [0, 1, 2]);
    assert!(ChordDiagramStrip::visible(0.0, 0, 3.0).is_empty());
}
