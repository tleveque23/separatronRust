//! Saving an edit of the lyrics and chords, and Revert to Original.

use separatron_core::{
    ChordEdit, ChordPosition, ChordRules, ChordSpan, GuitarChords, LyricLine, LyricWord, LyricsDraft, LyricsFile,
    LyricsPart, LyricsSource, SongFolder, SongGuitarChords,
};
use separatron_engine::queue::{has_original, revert, save_chords, save_edit};
use uuid::Uuid;

fn line(start: f64, words: &[&str]) -> LyricLine {
    let words: Vec<LyricWord> = words
        .iter()
        .enumerate()
        .map(|(i, word)| LyricWord::new(*word, start + i as f64 * 0.5, start + i as f64 * 0.5 + 0.4))
        .collect();
    LyricLine::new(start, start + words.len() as f64 * 0.5, words)
}

fn song() -> (tempfile::TempDir, SongFolder) {
    let root = tempfile::tempdir().unwrap();
    let folder = SongFolder::new(root.path(), Uuid::new_v4());
    std::fs::create_dir_all(folder.lyrics().parent().unwrap()).unwrap();
    let lyrics = LyricsFile::new(
        LyricsSource::Transcribed,
        Some("en".to_owned()),
        vec![line(1.0, &["Take", "five"]), line(3.0, &["and", "rest"])],
    );
    lyrics.save(&folder.lyrics()).unwrap();
    ChordRules::save(&[ChordSpan::new(0.0, 2.0, "C:maj"), ChordSpan::new(2.0, 5.0, "A:min")], &folder.chords())
        .unwrap();
    (root, folder)
}

fn draft(folder: &SongFolder) -> LyricsDraft {
    let lyrics = LyricsFile::load(&folder.lyrics()).unwrap();
    let chords = ChordRules::clean(&ChordRules::load(&folder.chords()).unwrap(), ChordRules::SHORTEST);
    LyricsDraft::new(&lyrics, &chords)
}

/// Any chord of the draft.
fn first_chord(draft: &LyricsDraft) -> separatron_core::ChordId {
    let lines = draft.lines.iter().flat_map(|line| line.chords.iter().chain(&line.trailing));
    draft.intro.iter().chain(lines).next().expect("a chord").id
}

#[test]
fn an_edit_is_saved_with_a_copy_of_what_was_found() {
    let (_root, folder) = song();
    let mut edit = draft(&folder);
    edit.set_text("Take six", 0);
    assert_eq!(save_edit(&folder, edit), (true, false));
    let saved = LyricsFile::load(&folder.lyrics()).unwrap();
    assert_eq!(saved.source, LyricsSource::Edited);
    assert_eq!(saved.lines[0].text(), "Take six");
    assert_eq!(saved.language.as_deref(), Some("en"));
    assert!(has_original(&folder, Some(LyricsPart::Words)));
    assert!(!has_original(&folder, Some(LyricsPart::Chords)));

    // A chord renamed: the chords change, the first copy of the words stays.
    let mut edit = draft(&folder);
    let id = first_chord(&edit);
    edit.rename(id, "G7");
    assert_eq!(save_edit(&folder, edit), (false, true));
    assert!(has_original(&folder, None));
    let found = LyricsFile::load(&folder.lyrics_original()).unwrap();
    assert_eq!(found.lines[0].text(), "Take five");
}

#[test]
fn revert_puts_back_what_was_found() {
    let (_root, folder) = song();
    let before = ChordRules::load(&folder.chords()).unwrap();
    let mut edit = draft(&folder);
    edit.set_text("Take six", 0);
    let id = first_chord(&edit);
    edit.rename(id, "G7");
    save_edit(&folder, edit);
    assert_eq!(revert(&folder, &[LyricsPart::Words]), (true, false));
    assert_eq!(LyricsFile::load(&folder.lyrics()).unwrap().lines[0].text(), "Take five");
    assert!(!has_original(&folder, Some(LyricsPart::Words)));
    assert_eq!(revert(&folder, &[LyricsPart::Chords]), (false, true));
    assert_eq!(ChordRules::load(&folder.chords()).unwrap(), before);
    assert!(!has_original(&folder, None));
}

#[test]
fn a_chord_changed_from_its_diagram_is_saved_with_its_position_and_reverted() {
    let (_root, folder) = song();
    let before = ChordRules::load(&folder.chords()).unwrap();
    let spans = ChordEdit::replace(&before, 2.0, "A:min7", false);
    let shape = GuitarChords::positions("A:min7")[1].clone();
    let position = ChordPosition { chord: "A:min7".to_owned(), shape: shape.clone() };
    assert!(save_chords(&folder, Some(&spans), Some(position)));
    assert_eq!(ChordRules::load(&folder.chords()).unwrap(), spans);
    assert_eq!(SongGuitarChords::load(&folder.guitar()).chosen("A:min7"), Some(&shape));
    assert!(has_original(&folder, Some(LyricsPart::Chords)));
    // Nothing new: nothing saved.
    assert!(!save_chords(&folder, Some(&spans), None));

    assert_eq!(revert(&folder, &[LyricsPart::Chords]), (false, true));
    assert_eq!(ChordRules::load(&folder.chords()).unwrap(), before);
    assert!(!folder.guitar().exists());
    assert!(!has_original(&folder, None));

    // A position only: the chords stay as found, and Revert takes it away.
    let shape = GuitarChords::positions("C:maj")[1].clone();
    assert!(save_chords(&folder, None, Some(ChordPosition { chord: "C:maj".to_owned(), shape })));
    assert!(!folder.chords_original().exists());
    assert!(has_original(&folder, Some(LyricsPart::Chords)));
    assert_eq!(revert(&folder, &[LyricsPart::Chords]), (false, true));
    assert!(!has_original(&folder, None));
}
