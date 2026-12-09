mod common;
use common::{line, temp_file};
use separatron_core::*;
use std::path::Path;

fn chords_of(cells: &[LyricCell]) -> Vec<Option<&str>> {
    cells.iter().map(|cell| cell.chord.as_deref()).collect()
}

#[test]
fn chords_sit_on_the_word_sung_when_they_start() {
    let lines = vec![line(10.0, "meilleure mine yeah"), line(20.0, "Pis un bon café")];
    let chords = vec![
        ChordSpan::new(2.0, 6.0, "F:maj"),
        ChordSpan::new(6.0, 9.8, "C:maj"),
        ChordSpan::new(9.8, 11.5, "G:maj"),
        ChordSpan::new(11.5, 12.0, "E:maj"),
        ChordSpan::new(12.0, 21.0, "A:min"),
    ];
    let rows = LyricsLayout::rows(&lines, &chords);
    assert_eq!(rows.len(), 3);
    // The intro: chords with no words.
    assert_eq!(rows[0], LyricRow::Chords(vec![chords[0].clone(), chords[1].clone()]));
    // G just before the line lands on its first word, E on the second, Am on the third.
    let LyricRow::Line { index: 0, cells, trailing } = &rows[1] else { panic!("no first line") };
    assert_eq!(chords_of(cells), [Some("G"), Some("E"), Some("Am")]);
    assert!(trailing.is_empty());
    let LyricRow::Line { index: 1, cells: next, .. } = &rows[2] else { panic!("no second line") };
    assert!(next.iter().all(|cell| cell.chord.is_none()));
}

#[test]
fn chords_between_two_lines_go_after_the_first() {
    let lines = vec![line(0.0, "jouer avec les enfants"), line(10.0, "Tu disais")];
    let pause = vec![ChordSpan::new(5.0, 7.0, "A:maj"), ChordSpan::new(7.0, 9.0, "E:min")];
    let rows = LyricsLayout::rows(&lines, &pause);
    assert_eq!(rows.len(), 2);
    let LyricRow::Line { index: 0, trailing, .. } = &rows[0] else { panic!("no first line") };
    assert_eq!(trailing, &pause);
}

#[test]
fn two_chords_on_one_word_show_side_by_side() {
    let lines = vec![line(0.0, "long")];
    let chords = vec![ChordSpan::new(0.0, 0.4, "G:maj"), ChordSpan::new(0.4, 0.9, "E:min")];
    let rows = LyricsLayout::rows(&lines, &chords);
    let Some(LyricRow::Line { cells, .. }) = rows.first() else { panic!("no line") };
    assert_eq!(cells[0].chord.as_deref(), Some("G Em"));
}

#[test]
fn chords_after_the_last_line_and_no_chords_at_all() {
    let lines = vec![line(0.0, "one two")];
    let outro = ChordSpan::new(30.0, 34.0, "D:maj");
    let rows = LyricsLayout::rows(&lines, &[ChordSpan::new(0.0, 30.0, "N"), outro.clone()]);
    assert_eq!(rows.len(), 1);
    let LyricRow::Line { index: 0, trailing, .. } = &rows[0] else { panic!("no line") };
    assert_eq!(trailing, &vec![outro]);
    assert_eq!(LyricsLayout::rows(&lines, &[]).len(), 1);
    assert!(LyricsLayout::rows(&[LyricLine::new(0.0, 1.0, vec![])], &[]).is_empty());
}

#[test]
fn follows_the_line_and_the_words_sung() {
    let lines = vec![line(10.0, "a b c"), line(20.0, "d e")];
    assert_eq!(LyricsLayout::line_index(5.0, &lines), None);
    assert_eq!(LyricsLayout::line_index(15.0, &lines), Some(0));
    assert_eq!(LyricsLayout::line_index(20.5, &lines), Some(1));
    assert_eq!(LyricsLayout::words_sung(11.2, &lines[0]), 2);
}

#[test]
fn lyrics_round_trip_through_the_file() {
    let path = temp_file("lyrics");
    let file = LyricsFile::new(LyricsSource::Lrclib, Some("fr".into()), vec![line(1.0, "J'prends le Florida")]);
    file.save(&path).unwrap();
    assert_eq!(LyricsFile::load(&path), Some(file));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn reads_the_files_the_swift_app_wrote() {
    let json = r#"{"source":"edited","lines":[{"start":1,"end":2,"words":[{"text":"Salut","start":1,"end":1.5}]}]}"#;
    let file: LyricsFile = serde_json::from_str(json).unwrap();
    assert_eq!(file.source, LyricsSource::Edited);
    assert_eq!(file.language, None);
    assert_eq!(file.lines[0].text(), "Salut");
}

#[test]
fn titles_searched_on_lrclib() {
    for (title, expected) in [
        ("01 Pigs On The Wing 1", "Pigs On The Wing 1"),
        ("03 - L'amérique pleure", "L'amérique pleure"),
        ("1999", "1999"),
        ("Hotel California", "Hotel California"),
    ] {
        assert_eq!(LRCLib::search_title(title), expected);
    }
}

#[test]
fn search_url_has_the_title_and_artist() {
    let url = LRCLib::search_url("01 L'amérique pleure", "Les Cowboys Fringants");
    assert_eq!(
        url,
        "https://lrclib.net/api/search?track_name=L'am%C3%A9rique%20pleure&artist_name=Les%20Cowboys%20Fringants"
    );
}

#[test]
fn picks_the_result_as_long_as_the_song() {
    let results = vec![
        LRCLibResult { duration: Some(300.0), plain_lyrics: Some("Live version".into()), ..Default::default() },
        LRCLibResult { duration: Some(283.0), instrumental: Some(true), ..Default::default() },
        LRCLibResult {
            duration: Some(284.0),
            synced_lyrics: Some("[00:12.34] J'tire une coupe\n[00:15.00]\n[00:16.10]Pis un bon café".into()),
            ..Default::default()
        },
    ];
    // The empty timed line is a break between stanzas.
    let found = LRCLib::pick(&results, 283.0).expect("lyrics");
    assert_eq!(found.text, "J'tire une coupe\n\nPis un bon café");
    // The first line ends at the empty one, the last with the song.
    assert_eq!(
        found.line_times,
        Some(vec![LineTime { start: 12.34, end: 15.0 }, LineTime { start: 16.1, end: 283.0 }])
    );
    assert_eq!(LRCLib::pick(&results[..1], 283.0), None);
}

#[test]
fn plain_lyrics_take_the_times_of_the_same_synced_lines() {
    let synced = "[00:02.71] Mother, do you think they'll drop the bomb?\n[00:07.29] \n[00:19.15] Mother, do you think they'll like the song?";
    let result = |plain: &str| LRCLibResult {
        duration: Some(335.0),
        plain_lyrics: Some(plain.into()),
        synced_lyrics: Some(synced.into()),
        ..Default::default()
    };
    let found = LRCLib::pick(
        &[result("Mother do you think they'll drop the bomb\n\nMother, do you think they'll like the song?")],
        334.9,
    )
    .expect("lyrics");
    // Punctuation and stanzas aside, the same lines: the plain text, with the times.
    assert_eq!(found.text, "Mother do you think they'll drop the bomb\n\nMother, do you think they'll like the song?");
    assert_eq!(
        found.line_times,
        Some(vec![LineTime { start: 2.71, end: 7.29 }, LineTime { start: 19.15, end: 334.9 }])
    );
    // Other lines: no times.
    let other = LRCLib::pick(&[result("Mother, do you think they'll drop the bomb?")], 334.9).expect("lyrics");
    assert_eq!(other.line_times, None);
}

#[test]
fn a_line_sung_twice_has_both_times() {
    let lines = LRCLib::timed_lines("[00:10.00][00:30.00]Chorus\n[00:20.00]Verse", 40.0);
    let starts: Vec<(&str, f64, f64)> =
        lines.iter().map(|(text, time)| (text.as_str(), time.start, time.end)).collect();
    assert_eq!(starts, vec![("Chorus", 10.0, 20.0), ("Verse", 20.0, 30.0), ("Chorus", 30.0, 40.0)]);
}

#[test]
fn the_job_sends_the_line_times_in_camel_case() {
    let job = LyricsJob::new(
        Path::new("/v.flac"),
        Some("A".into()),
        Some(vec![LineTime { start: 1.0, end: 2.5 }]),
        Path::new("/m"),
        Path::new("/o.json"),
    );
    let json = serde_json::to_value(&job).expect("json");
    assert_eq!(json["lineTimes"], serde_json::json!([{"start": 1.0, "end": 2.5}]));
    let none = LyricsJob::new(Path::new("/v.flac"), None, None, Path::new("/m"), Path::new("/o.json"));
    assert!(serde_json::to_value(&none).expect("json").get("lineTimes").is_none());
}
