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
