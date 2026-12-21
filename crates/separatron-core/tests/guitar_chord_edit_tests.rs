//! Port of the Swift app's `GuitarChordEditTests.swift`.

use separatron_core::*;

fn shape(first_fret: i32, frets: [i32; 6]) -> GuitarChord {
    GuitarChord { first_fret, frets, fingers: [0; 6], barres: Vec::new() }
}

#[test]
fn every_chord_has_its_positions_the_first_one_as_before() {
    let c = GuitarChords::positions("C:maj");
    assert!(c.len() >= 3, "{}", c.len());
    assert_eq!(c[0].frets, [-1, 3, 2, 0, 1, 0]);
    assert_eq!(GuitarChords::chord("C:maj"), c.first());
    // Never the same position twice.
    for (i, a) in c.iter().enumerate() {
        for b in &c[i + 1..] {
            assert!(!a.same_position(b));
        }
    }
    // A slash chord without positions of its own gets the chord's.
    assert!(!GuitarChords::positions("C:maj/3").is_empty());
    assert!(GuitarChords::positions("N").is_empty());
}

#[test]
fn every_position_has_the_chords_notes_its_root_lowest() {
    let roots = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
    for (root, name) in roots.iter().enumerate() {
        for (quality, third) in [("maj", 4), ("min", 3), ("7", 4), ("min7", 3)] {
            let harte = format!("{name}:{quality}");
            for position in GuitarChords::positions(&harte) {
                let notes = position.notes();
                assert_eq!(notes.iter().min().map(|n| n % 12), Some(root as i32), "{harte} {position:?}");
                assert!(notes.iter().any(|n| (n - root as i32).rem_euclid(12) == third), "{harte} {position:?}");
            }
        }
    }
}

#[test]
fn the_search_finds_the_chords_that_start_with_what_was_typed() {
    let am = ChordPicker::search("Am");
    assert_eq!(am.first().map(String::as_str), Some("A:min"));
    assert!(am.contains(&"A:min7".to_owned()));
    assert!(am.contains(&"A:maj7".to_owned()), "maj7 starts with m too");
    assert!(!am.contains(&"A:7".to_owned()));
    let f_sharp = ChordPicker::search("f#");
    assert_eq!(f_sharp.first().map(String::as_str), Some("F#:maj"));
    assert_eq!(f_sharp.len(), ChordPicker::QUALITIES.len());
    assert_eq!(ChordPicker::search("D/F#"), vec!["D:maj/3".to_owned()]);
    assert_eq!(ChordPicker::search("B♭m7"), vec!["Bb:min7".to_owned(), "Bb:hdim7".to_owned()]);
    assert_eq!(ChordPicker::search("Am7b5").first().map(String::as_str), Some("A:hdim7"));
    assert!(ChordPicker::search("").is_empty());
    assert!(ChordPicker::search("Hm").is_empty());
}

#[test]
fn the_picker_spells_the_root_like_the_chord_it_changes() {
    assert_eq!(ChordPicker::harte(1, "min", 0, "Db:maj"), "Db:min");
    assert_eq!(ChordPicker::harte(1, "min", 0, "G:maj"), "C#:min");
    assert_eq!(ChordPicker::harte(2, "maj", 4, "D:maj"), "D:maj/3");
    assert_eq!(ChordPicker::suffix("min7"), "m7");
    assert_eq!(ChordPicker::suffix("maj"), "");
}

#[test]
fn a_song_keeps_one_position_per_chord_however_it_is_spelled() {
    let mut song = SongGuitarChords::default();
    let barre = GuitarChords::positions("C#:maj")[1].clone();
    song.choose("C#:maj", barre.clone());
    assert_eq!(song.chosen("Db:maj"), Some(&barre));
    assert_eq!(song.chosen("C#:min"), None);
    song.choose("Db:maj", GuitarChords::positions("C#:maj")[0].clone());
    assert_eq!(song.positions.len(), 1);

    let library = GuitarChordLibrary::default();
    assert_eq!(library.shape("Db:maj", &song).as_ref(), GuitarChords::positions("C#:maj").first());
    assert_eq!(library.shape("G:maj", &song).as_ref(), GuitarChords::chord("G:maj"));
}

#[test]
fn a_corrected_position_takes_the_place_of_the_databases_and_restore_gives_it_back() {
    let mut library = GuitarChordLibrary::default();
    let first = library.positions("G:maj")[0].clone();
    assert_eq!(first.origin, PositionOrigin::Database);
    let fixed = shape(1, [3, 2, 0, 0, 3, 3]);
    library.save_position("G:maj", fixed.clone(), Some(&first));
    let positions = library.positions("G:maj");
    assert_eq!(positions[0], GuitarPosition { shape: fixed.clone(), origin: PositionOrigin::Corrected });
    assert_eq!(positions.len(), GuitarChords::positions("G:maj").len());
    assert_eq!(library.original("G:maj", &positions[0]), Some(first.shape.clone()));
    assert_eq!(library.shape("G:maj", &SongGuitarChords::default()), Some(fixed.clone()));

    // Corrected again: still one correction.
    let again = shape(1, [3, 2, 0, 0, 0, 3]);
    library.save_position("G:maj", again.clone(), Some(&positions[0]));
    assert_eq!(library.chords.len(), 1);
    assert_eq!(library.positions("G:maj")[0].shape, again);

    let corrected = library.positions("G:maj")[0].clone();
    assert!(library.remove("G:maj", &corrected));
    assert_eq!(library.positions("G:maj")[0], first);
    assert!(!library.remove("G:maj", &first), "the database's positions stay");
}

#[test]
fn new_positions_come_after_the_databases_and_chords_without_any_get_one() {
    let mut library = GuitarChordLibrary::default();
    let mine = shape(9, [-1, -1, 3, 1, 1, -1]);
    library.save_position("A:maj", mine.clone(), None);
    let positions = library.positions("A:maj");
    assert_eq!(positions.last(), Some(&GuitarPosition { shape: mine.clone(), origin: PositionOrigin::Mine }));
    assert_eq!(positions.len(), GuitarChords::positions("A:maj").len() + 1);
    // One the chord already has, or one left as it was: nothing new.
    library.save_position("A:maj", GuitarChords::positions("A:maj")[0].clone(), None);
    library.save_position("A:maj", mine.clone(), None);
    let first = library.positions("A:maj")[0].clone();
    library.save_position("A:maj", first.shape.clone(), Some(&first));
    assert_eq!(library.positions("A:maj").len(), positions.len());
    assert_eq!(library.chords.len(), 1);

    // A position made for a chord the database lacks is its first one.
    let odd = "A:maj/b2";
    let before = library.positions(odd).len();
    library.save_position(odd, mine.clone(), None);
    assert_eq!(library.positions(odd).len(), before + 1);

    let dir = std::env::temp_dir().join(format!("guitar-library-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(GuitarChordLibrary::FILE_NAME);
    library.save(&path).unwrap();
    assert_eq!(GuitarChordLibrary::load(&path), library);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"firstFret\": 9"), "{text}");
    assert_eq!(GuitarChordLibrary::load(&dir.join("none.json")), GuitarChordLibrary::default());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_editor_puts_a_dot_then_fingers_then_takes_it_away() {
    let blank = GuitarChordEditor::blank();
    let dot = GuitarChordEditor::tap(&blank, 1, 3, false);
    assert_eq!(dot.frets, [0, 3, 0, 0, 0, 0]);
    assert_eq!(dot.fingers[1], 0);
    let mut shape = dot.clone();
    for finger in 1..=4 {
        shape = GuitarChordEditor::tap(&shape, 1, 3, false);
        assert_eq!(shape.fingers[1], finger);
    }
    shape = GuitarChordEditor::tap(&shape, 1, 3, false);
    assert_eq!(shape, blank);
    // Another row moves the dot.
    let moved = GuitarChordEditor::tap(&dot, 1, 2, false);
    assert_eq!(moved.frets[1], 2);
    // Over the nut: open, muted, open.
    let muted = GuitarChordEditor::tap_nut(&blank, 0, false);
    assert_eq!(muted.frets[0], -1);
    assert_eq!(GuitarChordEditor::tap_nut(&muted, 0, false).frets[0], 0);
    assert_eq!(GuitarChordEditor::tap_nut(&dot, 1, false).frets[1], 0);
    assert_eq!(GuitarChordEditor::move_first_fret(&blank, -1).first_fret, 1);
    assert_eq!(GuitarChordEditor::move_first_fret(&blank, 4).first_fret, 5);
    assert!(!GuitarChordEditor::is_playable(&GuitarChord { frets: [-1, -1, -1, -1, -1, 0], ..blank.clone() }));
}

#[test]
fn with_barre_checked_the_dots_of_a_row_are_a_barre() {
    let tap = |shape: &GuitarChord, string: usize, row: i32| GuitarChordEditor::tap(shape, string, row, true);
    // F: two clicks for the barre, the strings between them held too, then the other fingers.
    let mut f = tap(&GuitarChordEditor::blank(), 0, 1);
    assert!(f.barres.is_empty());
    f = tap(&f, 5, 1);
    assert_eq!((f.frets, f.fingers), ([1; 6], [1; 6]));
    assert_eq!(f.barres, [1]);
    assert_eq!(f.barre_strings(1), Some(0..=5));
    assert_eq!(GuitarChordEditor::note_names(&f, false), ["F", "A♯", "D♯", "G♯", "C", "F"]);
    for (string, row) in [(3, 2), (1, 3), (2, 3)] {
        f = tap(&f, string, row);
    }
    assert_eq!((f.frets, f.fingers), ([1, 3, 3, 2, 1, 1], [1, 0, 0, 0, 1, 1]));
    assert_eq!(f.barres, [1]);
    // The other fingers skip the barre's.
    assert_eq!(tap(&f, 3, 2).fingers[3], 2);
    // Another finger on two strings is a second barre.
    for string in [1, 1, 2, 2] {
        f = tap(&f, string, 3);
    }
    assert_eq!(f.fingers, [1, 3, 3, 0, 1, 1]);
    assert_eq!(f.barres, [1, 3]);

    // Dots first, then the checkbox, and back.
    let dots = shape(1, [1, 3, 3, 2, 1, 1]);
    let barred = GuitarChordEditor::set_barre(&dots, true);
    assert_eq!((barred.frets, barred.fingers), (dots.frets, [1, 0, 0, 0, 1, 1]));
    assert_eq!(barred.barres, [1]);
    assert_eq!(GuitarChordEditor::set_barre(&barred, false), dots);
    // Without the checkbox, no barre, whatever the fingers.
    let mut same = GuitarChordEditor::blank();
    for string in [1, 1, 2, 2] {
        same = GuitarChordEditor::tap(&same, string, 2, false);
    }
    assert_eq!(same.fingers, [0, 1, 1, 0, 0, 0]);
    assert!(same.barres.is_empty());
    // Dots each with their own finger: still a barre when nothing else can be one.
    let own = GuitarChord { fingers: [0, 0, 0, 1, 3, 2], ..shape(1, [-1, -1, 0, 2, 3, 2]) };
    assert_eq!(GuitarChordEditor::set_barre(&own, true).barres, [2]);

    // A click on the barre numbers all of it, round again inside it.
    let mut barre = GuitarChordEditor::set_barre(&shape(1, [1; 6]), true);
    for finger in [2, 3, 4, 1] {
        barre = tap(&barre, 2, 1);
        assert_eq!(barre.fingers, [finger; 6]);
    }
    // Over the nut: muted inside it and back, open at its end.
    let muted = GuitarChordEditor::tap_nut(&barre, 2, true);
    assert_eq!(muted.frets, [1, 1, -1, 1, 1, 1]);
    assert_eq!(muted.barres, [1]);
    assert_eq!(GuitarChordEditor::tap_nut(&muted, 2, true), barre);
    assert_eq!(GuitarChordEditor::tap_nut(&barre, 0, true).frets, [0, 1, 1, 1, 1, 1]);
}

#[test]
fn a_positions_barre_added_later_shows_in_the_songs_that_chose_it() {
    let mut library = GuitarChordLibrary::default();
    let plain = shape(9, [-1, -1, 3, 1, 1, -1]);
    library.save_position("A:maj", plain.clone(), None);
    let mut song = SongGuitarChords::default();
    song.choose("A:maj", plain.clone());
    let barred = GuitarChordEditor::set_barre(&plain, true);
    assert_eq!(barred.barres, [1]);
    let mine = library.positions("A:maj").pop();
    library.save_position("A:maj", barred.clone(), mine.as_ref());
    assert_eq!(library.shape("A:maj", &song), Some(barred));
    // Drawn again as a new one, without its barre: the same position, changed.
    library.save_position("A:maj", plain.clone(), None);
    assert_eq!(library.shape("A:maj", &song), Some(plain));
    assert_eq!(library.chords.len(), 1);
}

#[test]
fn a_chord_changed_here_or_everywhere_in_the_song() {
    let spans = vec![
        ChordSpan::new(0.0, 2.0, "G:maj"),
        ChordSpan::new(2.0, 4.0, "C:maj"),
        ChordSpan::new(4.0, 6.0, "G:maj"),
        ChordSpan::new(6.0, 7.0, "N"),
    ];
    assert_eq!(ChordEdit::count_same(&spans, 4.0), 2);
    assert_eq!(ChordEdit::count_same(&spans, 9.0), 0);
    let one = ChordEdit::replace(&spans, 4.0, "E:min", false);
    assert_eq!(one.iter().map(|s| s.chord.as_str()).collect::<Vec<_>>(), ["G:maj", "C:maj", "E:min", "N"]);
    let all = ChordEdit::replace(&spans, 4.0, "E:min", true);
    assert_eq!(all.iter().map(|s| s.chord.as_str()).collect::<Vec<_>>(), ["E:min", "C:maj", "E:min", "N"]);
    assert_eq!(ChordEdit::replace(&spans, 9.0, "E:min", true), spans);
}

#[test]
fn a_barre_goes_where_the_databases_positions_have_it() {
    for quality in ChordPicker::QUALITIES {
        for root in 0..12 {
            for shape in GuitarChords::positions(&ChordPicker::harte(root, quality, 0, "C:maj")) {
                if !shape.barres.is_empty() {
                    let barred = GuitarChordEditor::set_barre(shape, true);
                    assert!(shape.barres.iter().all(|row| barred.barres.contains(row)), "{shape:?} {barred:?}");
                }
            }
        }
    }
}

#[test]
fn chord_edit_inserts_and_removes_a_chord() {
    let span = |start: f64, end: f64, chord: &str| ChordSpan::new(start, end, chord);
    let spans = vec![span(0.0, 4.0, "N"), span(4.0, 8.0, "D:maj"), span(8.0, 12.0, "G:maj")];
    // In the middle of D: D stops there, A plays until D would have ended.
    assert_eq!(
        ChordEdit::insert(&spans, 6.0, "A:maj", 2.0),
        [span(0.0, 4.0, "N"), span(4.0, 6.0, "D:maj"), span(6.0, 8.0, "A:maj"), span(8.0, 12.0, "G:maj")]
    );
    // Where a chord starts, it changes; after the last one, it lasts `length`.
    assert_eq!(ChordEdit::insert(&spans, 8.0, "E:min", 2.0)[2], span(8.0, 12.0, "E:min"));
    assert_eq!(ChordEdit::insert(&spans, 13.0, "C:maj", 2.0)[3], span(13.0, 15.0, "C:maj"));
    // In a gap, until the next one.
    let gapped = vec![span(0.0, 2.0, "C:maj"), span(6.0, 8.0, "G:maj")];
    assert_eq!(ChordEdit::insert(&gapped, 3.0, "F:maj", 2.0)[1], span(3.0, 6.0, "F:maj"));
    // Removed: the one before plays on; the first one becomes no chord.
    assert_eq!(ChordEdit::remove(&spans, 8.0), [span(0.0, 4.0, "N"), span(4.0, 12.0, "D:maj")]);
    assert_eq!(ChordEdit::remove(&gapped, 6.0)[1], span(6.0, 8.0, "N"));
    assert_eq!(ChordEdit::remove(&spans, 5.0), spans);
}
