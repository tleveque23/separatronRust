mod common;
use common::temp_file;
use separatron_core::chords::ChordScaleInput;
use separatron_core::*;

#[test]
fn chord_names_as_musicians_write_them() {
    for (harte, expected) in [
        ("C:maj", "C"),
        ("A:min", "Am"),
        ("A:min7", "Am7"),
        ("G:7", "G7"),
        ("F#:dim", "F♯dim"),
        ("Bb:maj7", "B♭maj7"),
        ("B:hdim7", "Bm7♭5"),
        ("D:sus4", "Dsus4"),
        ("G:maj/3", "G/B"),
        ("C:maj/5", "C/G"),
        ("F:maj/3", "F/A"),
        ("A:min/b3", "Am/C"),
        ("E", "E"),
    ] {
        assert_eq!(ChordRules::display(harte).as_deref(), Some(expected), "{harte}");
    }
}

#[test]
fn no_chord_has_no_name() {
    assert_eq!(ChordRules::display("N"), None);
    assert_eq!(ChordRules::display(""), None);
}

#[test]
fn cleaning_folds_flicker_and_repeats() {
    let spans = vec![
        ChordSpan::new(0.0, 0.02, "N"),
        ChordSpan::new(0.02, 2.0, "C:maj"),
        ChordSpan::new(2.0, 2.1, "A:min"),
        ChordSpan::new(2.1, 4.0, "C:maj"),
        ChordSpan::new(4.0, 6.0, "G:maj"),
    ];
    let clean = ChordRules::clean(&spans, ChordRules::SHORTEST);
    assert_eq!(clean.iter().map(|s| s.chord.as_str()).collect::<Vec<_>>(), ["C:maj", "G:maj"]);
    assert_eq!(clean[0].start, 0.0);
    assert_eq!(clean[0].end, 4.0);
    assert_eq!(clean.last().unwrap().end, 6.0);
}

#[test]
fn finds_the_chord_playing() {
    let spans =
        vec![ChordSpan::new(0.0, 2.0, "C:maj"), ChordSpan::new(2.0, 3.0, "N"), ChordSpan::new(3.0, 5.0, "G:maj")];
    assert_eq!(ChordRules::index_at(1.0, &spans), Some(0));
    assert_eq!(ChordRules::index_at(3.0, &spans), Some(2));
    assert_eq!(ChordRules::index_at(9.0, &spans), None);
    assert_eq!(ChordRules::next_after(0.5, &spans).map(|s| s.chord.as_str()), Some("G:maj"));
    assert_eq!(ChordRules::next_after(4.0, &spans), None);
}

#[test]
fn chords_come_from_everything_but_vocals_and_drums() {
    use StemKind::*;
    let kinds = [LeadVocals, BackingVocals, Kick, Snare, Bass, Guitar, Piano, Other];
    assert_eq!(ChordRules::harmonic_kinds(&kinds), [Bass, Guitar, Piano, Other]);
    assert_eq!(ChordRules::harmonic_kinds(&[Vocals, Instrumental]), [Instrumental]);
}

#[test]
fn chords_round_trip_through_the_file() {
    let path = temp_file("chords");
    let spans = vec![ChordSpan::new(0.0, 1.5, "E:min")];
    ChordRules::save(&spans, &path).unwrap();
    assert_eq!(ChordRules::load(&path), Some(spans));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn chord_boxes_stay_readable() {
    let spans: Vec<ChordSpan> =
        (0..120).map(|i| ChordSpan::new(i as f64 * 2.0, i as f64 * 2.0 + 2.0, "C:maj")).collect();
    // The whole 240 s song in 600 points: 5 points a chord is too narrow, so its own scale.
    let wide = ChordScale::new(ChordScaleInput::new(&spans, TimelineWindow::default(), 240.0, 100.0, 600.0));
    assert!(!wide.follows_timeline);
    assert_eq!(wide.points_per_second, 22.0);
    assert!((wide.x(100.0) - 150.0).abs() < 0.0001);
    assert!((wide.time_at_x(150.0) - 100.0).abs() < 0.0001);
    // Zoomed 20 times: 50 points a chord, lined up with the waveforms.
    let window = TimelineWindow::new(20.0, 60.0);
    let zoomed = ChordScale::new(ChordScaleInput::new(&spans, window, 240.0, 65.0, 600.0));
    assert!(zoomed.follows_timeline);
    assert_eq!(zoomed.x(60.0), 0.0);
    assert_eq!(zoomed.x(72.0), 600.0);
}

#[test]
fn a_chord_too_short_for_its_name_is_widened() {
    let spans = vec![
        ChordSpan::new(0.0, 2.0, "G:maj"),
        ChordSpan::new(2.0, 2.5, "C:maj7"),
        ChordSpan::new(2.5, 4.5, "D:maj"),
        ChordSpan::new(6.0, 8.0, "E:min"),
    ];
    let widths = [20.0, 60.0, 20.0, 24.0];
    let scale = ChordScale::new(ChordScaleInput {
        label_widths: &widths,
        allows_timeline: false,
        ..ChordScaleInput::new(&spans, TimelineWindow::default(), 8.0, 1.0, 400.0)
    });
    // 22 points a second, but Cmaj7 gets the 60 points its name needs.
    assert!((scale.x(2.5) - scale.x(2.0) - 60.0).abs() < 0.0001);
    assert!((scale.x(2.0) - scale.x(0.0) - 44.0).abs() < 0.0001);
    // The gap and the times past the end stay at 22 points a second.
    assert!((scale.x(6.0) - scale.x(4.5) - 33.0).abs() < 0.0001);
    assert!((scale.x(10.0) - scale.x(8.0) - 44.0).abs() < 0.0001);
    assert!((scale.x(1.0) - 100.0).abs() < 0.0001);
    assert!((scale.time_at_x(scale.x(2.25)) - 2.25).abs() < 0.0001);
    // Zoomed so a typical chord is readable, but Cmaj7 is not: its own scale.
    let zoomed = ChordScale::new(ChordScaleInput {
        label_widths: &widths,
        ..ChordScaleInput::new(&spans, TimelineWindow::new(2.0, 0.0), 8.0, 1.0, 100.0)
    });
    assert!(!zoomed.follows_timeline);
}

#[test]
fn a_chord_moved_by_semitones() {
    for (harte, semitones, flats, expected) in [
        ("C:maj", -3, false, "A:maj"),
        ("Bb:maj", -3, false, "G:maj"),
        ("C:min7", 2, false, "D:min7"),
        ("B:7", 1, false, "C:7"),
        ("C:maj", -1, false, "B:maj"),
        ("A:min", 1, true, "Bb:min"),
        ("A:min", 1, false, "A#:min"),
        ("G:maj/3", -2, false, "F:maj/3"),
        ("E", 5, false, "A"),
        ("D:maj", 12, false, "D:maj"),
        ("Db:maj", 0, false, "Db:maj"),
        ("N", 3, false, "N"),
        ("X", 3, false, "X"),
        ("Q:maj", 3, false, "Q:maj"),
    ] {
        assert_eq!(ChordRules::transpose(harte, semitones, flats), expected, "{harte} {semitones}");
    }
}

#[test]
fn the_key_is_the_chord_heard_longest() {
    let spans = [
        ChordSpan::new(0.0, 4.0, "C:maj"),
        ChordSpan::new(4.0, 6.0, "A:min7"),
        ChordSpan::new(6.0, 8.0, "N"),
        ChordSpan::new(8.0, 11.0, "A:min"),
        ChordSpan::new(11.0, 12.0, "G:maj/3"),
    ];
    assert_eq!(ChordRules::key(&spans), Some((9, true)));
    assert_eq!(ChordRules::key(&[ChordSpan::new(0.0, 1.0, "N")]), None);
    // A tie: the first one heard.
    let tie = [ChordSpan::new(0.0, 2.0, "G:maj"), ChordSpan::new(2.0, 4.0, "D:maj")];
    assert_eq!(ChordRules::key(&tie), Some((7, false)));
}

#[test]
fn keys_with_flats_are_spelled_with_flats() {
    let f = [ChordSpan::new(0.0, 4.0, "F:maj"), ChordSpan::new(4.0, 5.0, "C:maj")];
    assert!(ChordRules::uses_flats(&f, 0));
    assert!(!ChordRules::uses_flats(&f, 2));
    assert!(ChordRules::uses_flats(&[ChordSpan::new(0.0, 4.0, "D:min")], 0));
    assert!(!ChordRules::uses_flats(&[ChordSpan::new(0.0, 4.0, "E:min")], 0));
    assert!(!ChordRules::uses_flats(&[], 0));
}

#[test]
fn with_a_capo_the_chords_are_the_shapes_played() {
    // In B♭ with the capo on 3: G, C, D and Em shapes.
    let spans = [
        ChordSpan::new(0.0, 1.0, "N"),
        ChordSpan::new(1.0, 5.0, "Bb:maj"),
        ChordSpan::new(5.0, 7.0, "Eb:maj"),
        ChordSpan::new(7.0, 9.0, "F:7"),
        ChordSpan::new(9.0, 11.0, "G:min"),
        ChordSpan::new(11.0, 12.0, "Bb:maj/3"),
    ];
    let shapes = ChordRules::shapes(&spans, 3);
    let names: Vec<Option<String>> = shapes.iter().map(ChordSpan::name).collect();
    let expected = [None, Some("G"), Some("C"), Some("D7"), Some("Em"), Some("G/B")];
    assert_eq!(names, expected.map(|name| name.map(str::to_owned)));
    assert!(shapes.iter().zip(&spans).all(|(shape, span)| shape.start == span.start && shape.end == span.end));
    // No capo: as they are.
    assert_eq!(ChordRules::shapes(&spans, 0), spans);
    // A sharp key with the capo: F♯m, not G♭m.
    let e = [ChordSpan::new(0.0, 4.0, "E:maj"), ChordSpan::new(4.0, 6.0, "G#:min")];
    let names: Vec<String> = ChordRules::shapes(&e, 2).iter().filter_map(ChordSpan::name).collect();
    assert_eq!(names, ["D", "F♯m"]);
}

#[test]
fn below_zero_the_chords_are_the_shapes_of_a_guitar_tuned_lower() {
    assert_eq!(ChordRules::CAPO_FRETS, -4..=11);
    // In E♭ on a guitar tuned a half step down: E, A, B7 and C♯m shapes.
    let spans = [
        ChordSpan::new(0.0, 4.0, "Eb:maj"),
        ChordSpan::new(4.0, 6.0, "Ab:maj"),
        ChordSpan::new(6.0, 7.0, "Bb:7"),
        ChordSpan::new(7.0, 8.0, "C:min"),
        ChordSpan::new(8.0, 9.0, "N"),
    ];
    let names: Vec<Option<String>> = ChordRules::shapes(&spans, -1).iter().map(ChordSpan::name).collect();
    assert_eq!(names, [Some("E"), Some("A"), Some("B7"), Some("C♯m"), None].map(|name| name.map(str::to_owned)));
    // Four semitones down: C is played as E.
    let c = [ChordSpan::new(0.0, 4.0, "C:maj")];
    assert_eq!(ChordRules::shapes(&c, -4)[0].name().as_deref(), Some("E"));
}
