#![allow(dead_code)]

use separatron_core::*;

/// A line whose words start one second apart, each sung for 0.9 s.
pub fn line(start: f64, words: &str) -> LyricLine {
    let items: Vec<LyricWord> = words
        .split(' ')
        .filter(|word| !word.is_empty())
        .enumerate()
        .map(|(index, word)| LyricWord::new(word, start + index as f64, start + index as f64 + 0.9))
        .collect();
    let end = items.last().map_or(start, |word| word.end);
    LyricLine::new(start, end, items)
}

/// Two lines, chords on "rentre" and "maison", A then Em after the first line, an intro F.
pub fn sample() -> (LyricsFile, Vec<ChordSpan>) {
    let lyrics = LyricsFile::new(
        LyricsSource::Lrclib,
        None,
        vec![line(10.0, "Je rentre à la maison"), line(20.0, "Pis un bon café")],
    );
    let chords = vec![
        ChordSpan::new(0.0, 2.0, "N"),
        ChordSpan::new(2.0, 11.0, "F:maj"),
        ChordSpan::new(11.0, 14.0, "G:maj"),
        ChordSpan::new(14.0, 16.0, "E:min"),
        ChordSpan::new(16.0, 19.8, "A:maj"),
        ChordSpan::new(19.8, 24.0, "C:maj"),
    ];
    (lyrics, chords)
}

pub fn temp_file(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("{name}-{}.json", uuid::Uuid::new_v4()))
}
