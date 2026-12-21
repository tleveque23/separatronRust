mod common;
use common::{line, sample};
use separatron_core::*;

fn names(chords: &[DraftChord]) -> Vec<&str> {
    chords.iter().map(|chord| chord.name.as_str()).collect()
}

fn word_indexes(chords: &[DraftChord]) -> Vec<usize> {
    chords.iter().map(|chord| chord.word).collect()
}

fn texts(draft: &LyricsDraft) -> Vec<&str> {
    draft.lines.iter().map(|line| line.text.as_str()).collect()
}

fn find<'a>(spans: &'a [ChordSpan], chord: &str) -> Option<&'a ChordSpan> {
    spans.iter().find(|span| span.chord == chord)
}

fn draft() -> (LyricsFile, Vec<ChordSpan>, LyricsDraft) {
    let (lyrics, chords) = sample();
    let draft = LyricsDraft::new(&lyrics, &chords);
    (lyrics, chords, draft)
}

#[test]
fn chord_names_as_people_type_them() {
    for (typed, expected) in [
        ("Am7", "A:min7"),
        ("G/B", "G:maj/3"),
        ("B♭", "Bb:maj"),
        ("Bb", "Bb:maj"),
        ("F#m7b5", "F#:hdim7"),
        ("F♯m7♭5", "F#:hdim7"),
        ("C", "C:maj"),
        ("cmaj7", "C:maj7"),
        ("Dsus4", "D:sus4"),
        ("E7/G#", "E:7/3"),
    ] {
        assert_eq!(ChordRules::harte(typed).as_deref(), Some(expected), "{typed}");
    }
}

#[test]
fn typed_names_show_as_they_were_written() {
    for name in ["Am7", "G/B", "B♭", "F♯m7♭5", "Cmaj7", "Dsus4", "E♭m", "D/F♯"] {
        assert_eq!(ChordRules::harte(name).and_then(|harte| ChordRules::display(&harte)).as_deref(), Some(name));
    }
}

#[test]
fn unreadable_chord_names_are_refused() {
    for name in ["", "H", "Cxyz", "C/Q", "123"] {
        assert_eq!(ChordRules::harte(name), None, "{name}");
    }
}

#[test]
fn the_draft_has_each_chord_where_the_view_shows_it() {
    let (_, _, draft) = draft();
    assert_eq!(names(&draft.intro), ["F"]);
    assert_eq!(names(&draft.lines[0].chords), ["G", "Em"]);
    assert_eq!(word_indexes(&draft.lines[0].chords), [1, 4]);
    assert_eq!(names(&draft.lines[0].trailing), ["A"]);
    assert_eq!(names(&draft.lines[1].chords), ["C"]);
    assert!(!draft.is_changed() && !draft.is_text_changed());
    assert_eq!(draft.text(), "Je rentre à la maison\nPis un bon café");
}

#[test]
fn nothing_changed_gives_the_same_chords() {
    let (_, chords, draft) = draft();
    assert_eq!(LyricsEdit::chords(&draft), chords);
}

#[test]
fn a_renamed_chord_keeps_its_time() {
    let (_, chords, mut draft) = draft();
    draft.lines[0].chords[1].name = "Em7".into();
    assert!(draft.is_changed() && !draft.is_text_changed());
    let saved = LyricsEdit::chords(&draft);
    assert_eq!(saved.iter().find(|span| span.start == 14.0).map(|span| span.chord.as_str()), Some("E:min7"));
    assert_eq!(saved.len(), chords.len());
}

#[test]
fn an_added_chord_starts_on_its_word() {
    let (_, _, mut draft) = draft();
    // "la", the fourth word, sung at 13 s.
    draft.lines[0].chords.push(DraftChord::new("D", None, 3, 0));
    let saved = LyricsEdit::chords(&draft);
    let added = find(&saved, "D:maj").unwrap();
    assert!(added.start == 13.0 && added.end == 14.0);
    assert_eq!(find(&saved, "G:maj").unwrap().end, 13.0);
}

#[test]
fn a_deleted_chord_leaves_its_time_to_the_one_before() {
    let (_, _, mut draft) = draft();
    draft.lines[0].chords.remove(1);
    let saved = LyricsEdit::chords(&draft);
    assert!(find(&saved, "E:min").is_none());
    assert_eq!(find(&saved, "G:maj").unwrap().end, 16.0);
}

#[test]
fn edited_words_keep_their_chords() {
    let (_, _, mut draft) = draft();
    draft.set_text("Je rentre enfin à la maison", 0);
    assert!(draft.is_text_changed());
    assert_eq!(word_indexes(&draft.lines[0].chords), [1, 5]);
    draft.set_text("Je reviens à la maison", 0);
    assert_eq!(word_indexes(&draft.lines[0].chords), [1, 4]);
}

#[test]
fn lines_added_and_taken_out() {
    let (_, _, mut draft) = draft();
    draft.insert_line(Some(0));
    draft.set_text("  une ligne   de plus ", 1);
    assert_eq!(draft.text(), "Je rentre à la maison\nune ligne de plus\nPis un bon café");
    draft.insert_line(Some(2));
    draft.delete_line(0);
    // The chords of the line taken out go to the intro.
    assert_eq!(names(&draft.intro), ["F", "G", "Em", "A"]);
    // An empty line at the end goes.
    draft.tidy_blank_lines();
    assert_eq!(draft.text(), "une ligne de plus\nPis un bon café");
    assert_eq!(draft.lines.len(), 2);
}

#[test]
fn chords_are_renamed_added_and_removed_by_id() {
    let (_, _, mut draft) = draft();
    let g = draft.lines[0].chords[0].id;
    draft.rename(g, " G7 ");
    assert_eq!(draft.chord(g).map(|chord| chord.name.as_str()), Some("G7"));
    let added = draft.add_chord(Some(0), Some(0));
    assert_eq!(draft.lines[0].chords[0].id, added);
    assert!(!draft.is_valid());
    draft.rename(added, "D");
    assert!(draft.is_valid());
    let after = draft.add_chord(Some(1), None);
    assert_eq!(draft.lines[1].trailing.iter().map(|chord| chord.id).collect::<Vec<_>>(), [after]);
    draft.remove(after);
    let first = draft.intro[0].id;
    draft.remove(first);
    assert!(draft.intro.is_empty() && draft.chord(after).is_none());
}

#[test]
fn a_moved_chord_starts_on_its_new_word() {
    let (_, _, mut draft) = draft();
    // Em, on "maison" (14 s), goes to "la" (13 s).
    let em = draft.lines[0].chords[1].id;
    draft.move_chord(em, ChordPlace::word(0, 3));
    assert_eq!(draft.place_of(em), Some(ChordPlace::word(0, 3)));
    assert!(draft.is_changed());
    let saved = LyricsEdit::chords(&draft);
    assert_eq!(find(&saved, "E:min").unwrap().start, 13.0);
    assert_eq!(find(&saved, "G:maj").unwrap().end, 13.0);
    assert_eq!(find(&saved, "E:min").unwrap().end, 16.0);
}

#[test]
fn a_chord_moved_to_another_line_or_after_it() {
    let (_, _, mut draft) = draft();
    let g = draft.lines[0].chords[0].id;
    // G goes to "bon", the third word of the second line (22 s).
    draft.move_chord(g, ChordPlace::word(1, 2));
    assert_eq!(names(&draft.lines[0].chords), ["Em"]);
    assert_eq!(names(&draft.lines[1].chords), ["C", "G"]);
    let saved = LyricsEdit::chords(&draft);
    assert_eq!(find(&saved, "G:maj").unwrap().start, 22.0);
    assert_eq!(find(&saved, "F:maj").unwrap().end, 14.0);
    // Then after the second line: at its end.
    draft.move_chord(g, ChordPlace::After { line: 1 });
    assert_eq!(names(&draft.lines[1].trailing), ["G"]);
    let saved = LyricsEdit::chords(&draft);
    assert_eq!(find(&saved, "G:maj").unwrap().start, 23.9);
}

#[test]
fn a_chord_moved_back_gets_its_time_back() {
    let (_, chords, mut draft) = draft();
    let em = draft.lines[0].chords[1].id;
    draft.step(em, -1);
    assert_eq!(draft.place_of(em), Some(ChordPlace::word(0, 3)));
    draft.step(em, 1);
    assert_eq!(draft.place_of(em), Some(ChordPlace::word(0, 4)));
    assert!(!draft.chord(em).unwrap().is_moved);
    assert!(!draft.is_changed());
    assert_eq!(LyricsEdit::chords(&draft), chords);
}

#[test]
fn chords_step_through_every_place() {
    let (_, _, mut draft) = draft();
    // A: after the first line, then the first word of the second, then back twice.
    let a = draft.lines[0].trailing[0].id;
    draft.step(a, 1);
    assert_eq!(draft.place_of(a), Some(ChordPlace::word(1, 0)));
    draft.step(a, -1);
    draft.step(a, -1);
    assert_eq!(draft.place_of(a), Some(ChordPlace::word(0, 4)));
    // The intro's F can't go before the intro.
    let f = draft.intro[0].id;
    draft.step(f, -1);
    assert_eq!(draft.place_of(f), Some(ChordPlace::Intro));
    draft.step(f, 1);
    assert_eq!(draft.place_of(f), Some(ChordPlace::word(0, 0)));
    // A place that isn't there changes nothing.
    draft.move_chord(f, ChordPlace::word(0, 9));
    assert_eq!(draft.place_of(f), Some(ChordPlace::word(0, 0)));
}

#[test]
fn a_chord_over_a_letter_starts_that_far_into_its_word() {
    let (lyrics, _, mut draft) = draft();
    // Em goes over the "s" of "maison" (14 to 14.9 s, 6 letters): half way in.
    let em = draft.lines[0].chords[1].id;
    let over_s = ChordPlace::Word { line: 0, word: 4, letter: 3 };
    draft.move_chord(em, over_s);
    assert_eq!(draft.place_of(em), Some(over_s));
    let saved = LyricsEdit::chords(&draft);
    assert!((find(&saved, "E:min").unwrap().start - 14.45).abs() < 0.0001);
    // Opened again, it is over the same letter, and the lyrics view shows it there.
    let again = LyricsDraft::new(&lyrics, &saved);
    let em_again = again.lines[0].chords.iter().find(|chord| chord.name == "Em").unwrap();
    assert_eq!((em_again.word, em_again.letter), (4, 3));
    let rows = LyricsLayout::rows(&lyrics.lines, &saved);
    let cells =
        rows.iter().find_map(|row| if let LyricRow::Line { cells, .. } = row { Some(cells) } else { None }).unwrap();
    assert!(cells[4].chord.as_deref() == Some("Em") && cells[4].letter == 3);
    // A letter that isn't there changes nothing.
    draft.move_chord(em, ChordPlace::Word { line: 0, word: 4, letter: 6 });
    assert_eq!(draft.place_of(em), Some(over_s));
}

#[test]
fn letters_follow_the_time() {
    let word = LyricWord::new("harbor", 10.0, 11.2);
    assert_eq!(LyricsLayout::letter_at(9.9, &word), 0);
    assert_eq!(LyricsLayout::letter_at(10.05, &word), 0);
    assert_eq!(LyricsLayout::letter_at(10.6, &word), 3);
    assert_eq!(LyricsLayout::letter_at(12.0, &word), 5);
    assert_eq!(LyricsLayout::letter_at(10.5, &LyricWord::new("a", 10.0, 11.0)), 0);
}

#[test]
fn a_chord_inside_a_word_steps_to_its_start_then_on() {
    let (_, _, mut draft) = draft();
    let em = draft.lines[0].chords[1].id;
    draft.move_chord(em, ChordPlace::Word { line: 0, word: 4, letter: 2 });
    draft.step(em, -1);
    assert_eq!(draft.place_of(em), Some(ChordPlace::word(0, 4)));
    draft.move_chord(em, ChordPlace::Word { line: 0, word: 4, letter: 2 });
    draft.step(em, 1);
    assert_eq!(draft.place_of(em), Some(ChordPlace::After { line: 0 }));
    // Shorter words keep the chord over their last letter.
    draft.move_chord(em, ChordPlace::Word { line: 0, word: 1, letter: 5 });
    draft.set_text("Je va à la maison", 0);
    assert_eq!(draft.place_of(em), Some(ChordPlace::Word { line: 0, word: 1, letter: 1 }));
}

#[test]
fn corrected_words_keep_their_times_and_the_chords_their_places() {
    let (lyrics, chords, mut draft) = draft();
    // A word added between "rentre" and "à", and "maison" replaced.
    draft.set_text("Je rentre enfin à la demeure", 0);
    let timed = draft.timed();
    let words: Vec<&str> = timed[0].words.iter().map(|word| word.text.as_str()).collect();
    assert_eq!(words, ["Je", "rentre", "enfin", "à", "la", "demeure"]);
    assert!(timed[0].words[3].start == 12.0 && timed[0].words[5].start == 14.0 && timed[0].words[5].end == 14.9);
    assert!(timed[0].words[2].start > 11.0 && timed[0].words[2].end <= 12.0);
    assert!(timed[0].start == 10.0 && timed[0].end == 14.9 && timed[1] == lyrics.lines[1]);
    // A word added at the end of a line takes a short time, not the pause after it.
    draft.set_text("Pis un bon café yeah", 1);
    let yeah = &draft.timed()[1].words[4];
    assert!(yeah.start == 23.9 && (yeah.end - 24.3).abs() < 0.0001);
    // Every chord stays where it was.
    assert_eq!(LyricsEdit::chords(&draft), chords);
    assert_eq!(word_indexes(&draft.lines[0].chords), [1, 5]);
}

#[test]
fn a_chord_between_two_words_shows_on_the_next_one() {
    let lines = vec![line(10.0, "Je rentre à la maison")];
    // "la" ends at 13.9, "maison" starts at 14.
    assert_eq!(LyricsLayout::place(&ChordSpan::new(13.95, 15.0, "C:maj"), &lines), Some((0, 4)));
}

#[test]
fn delete_at_a_line_start_joins_it_to_the_line_before() {
    let (_, chords, mut draft) = draft();
    assert_eq!(draft.join_line(0), None);
    assert_eq!(draft.join_line(1), Some(22));
    assert_eq!(draft.text(), "Je rentre à la maison Pis un bon café");
    // A, played between the lines, goes over "Pis", before C.
    assert_eq!(names(&draft.lines[0].chords), ["G", "Em", "A", "C"]);
    assert_eq!(word_indexes(&draft.lines[0].chords), [1, 4, 5, 5]);
    assert!(draft.lines[0].trailing.is_empty());
    // The chords keep their times, and show where they are in the editor.
    let saved = LyricsEdit::chords(&draft);
    assert_eq!(saved, chords);
    let mut again = LyricsDraft::new(&LyricsFile::new(LyricsSource::Lrclib, None, draft.timed()), &saved);
    assert_eq!(names(&again.lines[0].chords), ["G", "Em", "A", "C"]);
    assert_eq!(word_indexes(&again.lines[0].chords), [1, 4, 5, 5]);
    // Saved joined, then cut again where they met: A is between the lines again, and nothing moved.
    let joined = again.lines[0].text.clone();
    again.split_line(0, &joined, 22);
    assert_eq!(texts(&again), ["Je rentre à la maison", "Pis un bon café"]);
    assert!(names(&again.lines[0].trailing) == ["A"] && names(&again.lines[1].chords) == ["C"]);
    assert_eq!(LyricsEdit::chords(&again), chords);
}

#[test]
fn return_cuts_a_line_in_two() {
    let (_, chords, mut draft) = draft();
    let id = draft.split_line(0, "Je rentre à la maison", 10);
    assert_eq!(Some(draft.lines[1].id), id);
    assert_eq!(draft.text(), "Je rentre\nà la maison\nPis un bon café");
    assert!(names(&draft.lines[0].chords) == ["G"] && draft.lines[0].trailing.is_empty());
    assert!(names(&draft.lines[1].chords) == ["Em"] && word_indexes(&draft.lines[1].chords) == [2]);
    assert_eq!(names(&draft.lines[1].trailing), ["A"]);
    assert_eq!(LyricsEdit::chords(&draft), chords);
    let again =
        LyricsDraft::new(&LyricsFile::new(LyricsSource::Lrclib, None, draft.timed()), &LyricsEdit::chords(&draft));
    assert_eq!(texts(&again), ["Je rentre", "à la maison", "Pis un bon café"]);
    assert!(names(&again.lines[1].chords) == ["Em"] && names(&again.lines[1].trailing) == ["A"]);
    // Joined back: as it was.
    draft.join_line(1);
    assert_eq!(draft.text(), "Je rentre à la maison\nPis un bon café");
    assert_eq!(LyricsEdit::chords(&draft), chords);
}

#[test]
fn return_inside_a_word_takes_its_letters_and_their_chords() {
    let (_, _, mut draft) = draft();
    let em = draft.lines[0].chords[1].id;
    draft.move_chord(em, ChordPlace::Word { line: 0, word: 4, letter: 4 });
    // "Je rentre à la mais|on": Em, over the "o", goes over the new line's first letter.
    draft.split_line(0, "Je rentre à la maison", 19);
    assert!(draft.lines[0].text == "Je rentre à la mais" && draft.lines[1].text == "on");
    assert_eq!(draft.place_of(em), Some(ChordPlace::Word { line: 1, word: 0, letter: 0 }));
    // At a line's end: an empty line below, the chords after the line stay with it.
    draft.split_line(2, "Pis un bon café", 15);
    assert!(draft.lines[3].text.is_empty() && names(&draft.lines[2].chords) == ["C"]);
}

#[test]
fn typed_text_is_cut_where_the_caret_is() {
    let (_, _, mut draft) = draft();
    // Typed but not yet saved in the draft: "Je rentre chez nous".
    draft.split_line(0, "Je rentre chez nous", 10);
    assert!(draft.lines[0].text == "Je rentre" && draft.lines[1].text == "chez nous");
    assert!(names(&draft.lines[0].chords) == ["G"] && names(&draft.lines[1].chords) == ["Em"]);
}

#[test]
fn a_blank_line_between_verses_stays() {
    let (lyrics, chords, mut draft) = draft();
    // Return at the end of the first line: an empty line below it.
    let first = draft.lines[0].text.clone();
    let length = first.chars().count();
    draft.split_line(0, &first, length);
    assert!(draft.lines.len() == 3 && draft.lines[1].text.is_empty());
    assert!(draft.is_text_changed() && draft.text() == "Je rentre à la maison\n\nPis un bon café");
    draft.tidy_blank_lines();
    assert_eq!(draft.lines.len(), 3);
    let timed = draft.timed();
    assert!(timed.len() == 3 && timed[1].words.is_empty() && timed[1].start == 14.9);
    assert!(timed[0] == lyrics.lines[0] && timed[2] == lyrics.lines[1]);
    assert_eq!(LyricsEdit::chords(&draft), chords);
    // Opened again: the paragraph is there, and the chords where they were.
    let again = LyricsDraft::new(&LyricsFile::new(LyricsSource::Edited, None, timed.clone()), &chords);
    assert_eq!(texts(&again), ["Je rentre à la maison", "", "Pis un bon café"]);
    assert!(names(&again.lines[0].trailing) == ["A"] && names(&again.lines[2].chords) == ["C"]);
    assert!(!again.is_changed() && LyricsEdit::chords(&again) == chords);
    let rows = LyricsLayout::rows(&timed, &chords);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[2], LyricRow::Blank, "no paragraph between the lines");
    let LyricRow::Line { index: 0, trailing, .. } = &rows[1] else { panic!("no first line") };
    assert_eq!(trailing.iter().filter_map(ChordSpan::name).collect::<Vec<_>>(), ["A"]);
}

#[test]
fn blank_lines_at_the_ends_go_and_their_chords_stay() {
    let (_, _, mut draft) = draft();
    draft.insert_line(Some(1));
    draft.insert_line(Some(0));
    draft.insert_line(None);
    let added = draft.add_chord(Some(2), None);
    draft.rename(added, "D");
    draft.tidy_blank_lines();
    assert_eq!(texts(&draft), ["Je rentre à la maison", "", "Pis un bon café"]);
    assert_eq!(names(&draft.lines[0].trailing), ["A", "D"]);
    // Blank lines are not places for a chord.
    assert!(!draft.places().contains(&ChordPlace::After { line: 1 }));
}

#[test]
fn lrclib_stanzas_keep_one_blank_line() {
    assert_eq!(LRCLib::tidy("\n  Un  \n\n\nDeux\nTrois\n\n"), "Un\n\nDeux\nTrois");
    assert_eq!(LRCLib::sung_text("Un\n\nDeux\nTrois"), "Un\nDeux\nTrois");
}

#[test]
fn stanzas_become_paragraphs_even_cut_differently() {
    let text = "Je rentre à la maison\nPis un bon café\n\nOn s'en va, oh oui\nDemain matin";
    // The alignment cut the second stanza another way.
    let lines = vec![
        line(10.0, "Je rentre à la maison"),
        line(20.0, "Pis un bon café"),
        line(30.0, "on s'en va"),
        line(40.0, "oh oui Demain matin"),
    ];
    let result = LyricsLayout::paragraphs(text, &lines);
    let texts: Vec<String> = result.iter().map(LyricLine::text).collect();
    assert_eq!(texts, ["Je rentre à la maison", "Pis un bon café", "", "on s'en va", "oh oui Demain matin"]);
    assert!(result[2].start == lines[1].end && result[2].end == lines[1].end);
    assert_eq!(LyricsLayout::paragraphs("Je rentre\nPis", &lines), lines);
}

#[test]
fn with_a_capo_the_editor_shows_the_shapes() {
    let (lyrics, chords) = sample();
    let draft = LyricsDraft::with_capo(&lyrics, &chords, 2);
    assert_eq!(names(&draft.intro), ["E♭"]);
    assert_eq!(names(&draft.lines[0].chords), ["F", "Dm"]);
    assert_eq!(names(&draft.lines[0].trailing), ["G"]);
    assert_eq!(names(&draft.lines[1].chords), ["B♭"]);
    // Nothing changed: the chords are saved as they were, spelled the same.
    assert!(!draft.is_changed());
    assert_eq!(LyricsEdit::chords(&draft), chords);
}

#[test]
fn below_zero_the_editor_shows_higher_shapes() {
    let (lyrics, chords) = sample();
    let draft = LyricsDraft::with_capo(&lyrics, &chords, -2);
    assert_eq!(names(&draft.intro), ["G"]);
    assert_eq!(names(&draft.lines[0].trailing), ["B"]);
    assert_eq!(names(&draft.lines[1].chords), ["D"]);
    assert_eq!(LyricsEdit::chords(&draft), chords);
}

#[test]
fn with_a_capo_a_typed_chord_is_saved_as_it_sounds() {
    let (lyrics, chords) = sample();
    let mut draft = LyricsDraft::with_capo(&lyrics, &chords, 2);
    // The shape Dm becomes Em7: played with the capo on 2, it sounds G♭m7 (the song is in F, with flats).
    draft.lines[0].chords[1].name = "Em7".into();
    draft.lines[0].chords.push(DraftChord::new("C", None, 3, 0));
    let saved = LyricsEdit::chords(&draft);
    let at = |start: f64| saved.iter().find(|span| span.start == start).map(|span| span.chord.as_str());
    assert_eq!(at(14.0), Some("Gb:min7"));
    assert!(find(&saved, "D:maj").is_some());
    // The chords not touched keep their names.
    assert_eq!(at(2.0), Some("F:maj"));
    assert_eq!(at(19.8), Some("C:maj"));
}
