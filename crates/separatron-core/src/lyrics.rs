use crate::chords::ChordSpan;
use crate::library::LibraryRules;
use crate::lyrics_edit::LyricsEdit;
use crate::text;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

/// One sung word, with when it is sung, in seconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricWord {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

impl LyricWord {
    pub fn new(text: impl Into<String>, start: f64, end: f64) -> Self {
        Self { text: text.into(), start, end }
    }
}

/// One line of the lyrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricLine {
    pub start: f64,
    pub end: f64,
    pub words: Vec<LyricWord>,
}

impl LyricLine {
    pub fn new(start: f64, end: f64, words: Vec<LyricWord>) -> Self {
        Self { start, end, words }
    }

    pub fn text(&self) -> String {
        self.words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" ")
    }
}

/// The parts of a song's lyrics that can be put back as they were found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LyricsPart {
    Words,
    Chords,
}

/// Where a song's lyrics came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LyricsSource {
    /// The text came from LRCLIB and was aligned on the vocals.
    Lrclib,
    /// The text was heard in the vocals (Whisper).
    Transcribed,
    /// The text was corrected in the app: its words keep the times they had.
    Edited,
}

/// A song's lyrics as `separatron_lyrics.py` writes them (`<song>/lyrics.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricsFile {
    pub source: LyricsSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub lines: Vec<LyricLine>,
}

impl LyricsFile {
    pub fn new(source: LyricsSource, language: Option<String>, lines: Vec<LyricLine>) -> Self {
        Self { source, language, lines }
    }

    pub fn load(path: &Path) -> Option<LyricsFile> {
        let data = std::fs::read(path).ok()?;
        serde_json::from_slice(&data).ok()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let data = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        crate::library::write_atomically(path, &data)
    }
}

/// A word with the chord that starts on it, for the lyrics view.
#[derive(Debug, Clone, PartialEq)]
pub struct LyricCell {
    pub text: String,
    /// "G", or "G E" when two chords start on the same word.
    pub chord: Option<String>,
    /// Index of the word in its line.
    pub word: usize,
    /// The letter of the word the (first) chord starts over: 0 at its start.
    pub letter: usize,
}

/// A row of the lyrics view: a sung line with its chords above the words, or
/// the chords played before the first line (the intro).
#[derive(Debug, Clone, PartialEq)]
pub enum LyricRow {
    /// `trailing`: the chords played after the line, before the next one
    /// (a pause, a solo, the outro), shown after its last word.
    Line {
        index: usize,
        cells: Vec<LyricCell>,
        trailing: Vec<ChordSpan>,
    },
    Chords(Vec<ChordSpan>),
    /// A line without words between two sung lines: a new paragraph.
    Blank,
}

/// Puts each chord above the word sung when it starts.
pub struct LyricsLayout;

impl LyricsLayout {
    /// A chord this early before a line still belongs to its first word.
    pub const LEAD: f64 = 0.5;

    /// The rows of the lyrics view, in order. `chords` should be cleaned.
    pub fn rows(lines: &[LyricLine], chords: &[ChordSpan]) -> Vec<LyricRow> {
        let mut on_word: HashMap<(usize, usize), Vec<String>> = HashMap::new();
        let mut letters: HashMap<(usize, usize), usize> = HashMap::new();
        // Chords before line i (and after line i - 1): gaps[i]; after the last line: gaps[lines.len()].
        let mut gaps: HashMap<usize, Vec<ChordSpan>> = HashMap::new();
        for chord in chords {
            let Some(name) = chord.name() else { continue };
            if let Some((index, word)) = Self::place(chord, lines) {
                letters.entry((index, word)).or_insert_with(|| Self::letter_at(chord.start, &lines[index].words[word]));
                on_word.entry((index, word)).or_default().push(name);
            } else {
                let gap = lines.iter().position(|line| !line.words.is_empty() && line.start > chord.start);
                gaps.entry(gap.unwrap_or(lines.len())).or_default().push(chord.clone());
            }
        }
        let mut rows: Vec<LyricRow> = Vec::new();
        // Chords with no line before them yet: the intro.
        let mut waiting: Vec<ChordSpan> = Vec::new();
        let last_sung = lines.iter().rposition(|line| !line.words.is_empty());
        for index in 0..=lines.len() {
            let spans = gaps.remove(&index).unwrap_or_default();
            // Chords after a line go after its last word, paragraphs or not.
            let last = rows.iter().rposition(|row| matches!(row, LyricRow::Line { .. }));
            match last {
                Some(last) if !spans.is_empty() => {
                    if let LyricRow::Line { trailing, .. } = &mut rows[last] {
                        trailing.extend(spans);
                    }
                }
                _ => waiting.extend(spans),
            }
            if index >= lines.len() {
                continue;
            }
            if lines[index].words.is_empty() {
                // Between two sung lines only.
                if last.is_some() && last_sung.is_some_and(|sung| index < sung) {
                    rows.push(LyricRow::Blank);
                }
                continue;
            }
            if !waiting.is_empty() {
                rows.push(LyricRow::Chords(std::mem::take(&mut waiting)));
            }
            let cells = lines[index]
                .words
                .iter()
                .enumerate()
                .map(|(word, item)| LyricCell {
                    text: item.text.clone(),
                    chord: on_word.get(&(index, word)).map(|names| names.join(" ")),
                    word,
                    letter: letters.get(&(index, word)).copied().unwrap_or(0),
                })
                .collect();
            rows.push(LyricRow::Line { index, cells, trailing: Vec::new() });
        }
        if !waiting.is_empty() {
            rows.push(LyricRow::Chords(waiting));
        }
        rows
    }

    /// The line and the word a chord starts on, `None` when it plays between lines.
    pub fn place(chord: &ChordSpan, lines: &[LyricLine]) -> Option<(usize, usize)> {
        let index = lines.iter().position(|line| {
            chord.start >= line.start - Self::LEAD && chord.start < line.end && !line.words.is_empty()
        })?;
        let words = &lines[index].words;
        let mut word = words.iter().rposition(|word| word.start <= chord.start + 0.15).unwrap_or(0);
        // Between two words, after one is sung: on the next one.
        if chord.start >= words[word].end && words[word].end > words[word].start && word + 1 < words.len() {
            word += 1;
        }
        Some((index, word))
    }

    /// Aligned lines with the paragraphs of the text they were aligned from:
    /// a line without words before the line where each stanza starts. The
    /// words are matched, case and punctuation aside, so lines cut
    /// differently by the alignment still find their stanza.
    pub fn paragraphs(text_value: &str, lines: &[LyricLine]) -> Vec<LyricLine> {
        let sung: Vec<&LyricLine> = lines.iter().filter(|line| !line.words.is_empty()).collect();
        let mut text_words: Vec<String> = Vec::new();
        let mut stanzas: Vec<usize> = Vec::new();
        let mut blank = false;
        for line in text_value.split('\n') {
            let words = text::words(line);
            if words.is_empty() {
                blank = true;
                continue;
            }
            if blank && !text_words.is_empty() {
                stanzas.push(text_words.len());
            }
            blank = false;
            text_words.extend(words);
        }
        if stanzas.is_empty() {
            return sung.into_iter().cloned().collect();
        }
        fn plain(word: &str) -> String {
            word.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
        }
        let mut line_of: Vec<usize> = Vec::new();
        let mut first_of_line: HashSet<usize> = HashSet::new();
        for (index, line) in sung.iter().enumerate() {
            first_of_line.insert(line_of.len());
            line_of.extend(std::iter::repeat_n(index, line.words.len()));
        }
        let old: Vec<String> = text_words.iter().map(|word| plain(word)).collect();
        let new: Vec<String> = sung.iter().flat_map(|line| &line.words).map(|word| plain(&word.text)).collect();
        let matched: HashMap<usize, usize> = LyricsEdit::matches(&old, &new).into_iter().collect();
        let mut breaks: HashSet<usize> = HashSet::new();
        for start in stanzas {
            // The first word of the stanza heard: before its line, or after it when inside one.
            let Some(word) = (start..text_words.len()).find_map(|index| matched.get(&index).copied()) else {
                continue;
            };
            let line = if first_of_line.contains(&word) { line_of[word] } else { line_of[word] + 1 };
            if line > 0 && line < sung.len() {
                breaks.insert(line);
            }
        }
        let mut result: Vec<LyricLine> = Vec::new();
        for (index, line) in sung.into_iter().enumerate() {
            if breaks.contains(&index)
                && let Some(before) = result.last()
            {
                let end = before.end;
                result.push(LyricLine::new(end, end, Vec::new()));
            }
            result.push(line.clone());
        }
        result
    }

    /// The letter of a word sung at `time`: its share of the word's time, in
    /// letters. A chord saved over a letter starts at that share (`LyricsEdit::chords`).
    pub fn letter_at(time: f64, word: &LyricWord) -> usize {
        let count = text::char_count(&word.text);
        if count <= 1 || !(word.end > word.start) {
            return 0;
        }
        let share = (time - word.start) / (word.end - word.start);
        ((share * count as f64).round() as i64).clamp(0, count as i64 - 1) as usize
    }

    /// The line being sung or last sung at `time`, `None` before the first.
    pub fn line_index(time: f64, lines: &[LyricLine]) -> Option<usize> {
        lines.iter().rposition(|line| line.start <= time && !line.words.is_empty())
    }

    /// How many words of a line are sung at `time`.
    pub fn words_sung(time: f64, line: &LyricLine) -> usize {
        line.words.iter().filter(|word| word.start <= time).count()
    }
}

/// LRCLIB (lrclib.net): free lyrics, looked up by title and artist.
pub struct LRCLib;

/// When a line of the lyrics is sung, in seconds (from LRCLIB's synced lyrics).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LineTime {
    pub start: f64,
    pub end: f64,
}

/// Lyrics found on LRCLIB: the text, and when each of its sung lines is sung when LRCLIB knows.
#[derive(Debug, Clone, PartialEq)]
pub struct FoundLyrics {
    pub text: String,
    /// One for each sung line of `text` (its lines that aren't empty).
    pub line_times: Option<Vec<LineTime>>,
}

/// One search result from LRCLIB.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LRCLibResult {
    pub track_name: Option<String>,
    pub artist_name: Option<String>,
    pub duration: Option<f64>,
    pub instrumental: Option<bool>,
    pub plain_lyrics: Option<String>,
    pub synced_lyrics: Option<String>,
}

static TRACK_NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{1,3}\s*[-.)]?\s+").expect("valid regex"));
static TIME_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(\d+):(\d+(?:[.:]\d+)?)\]").expect("valid regex"));
static TIME_TAGS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\[\d+:\d+(?:[.:]\d+)?\])+\s*").expect("valid regex"));

/// Percent-encodes a query value: letters, digits, and `-._~!$'()*,;:@/?` stay.
fn encode_query_value(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~!$'()*,;:@/?".contains(&byte) {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

impl LRCLib {
    /// Results this far from the song's length are another version.
    pub const TOLERANCE: f64 = 3.0;

    /// The search for a song. A track number in front of the title is left out.
    pub fn search_url(title: &str, artist: &str) -> String {
        let mut url =
            format!("https://lrclib.net/api/search?track_name={}", encode_query_value(&Self::search_title(title)));
        let artist = LibraryRules::clean_text(artist);
        if !artist.is_empty() {
            url.push_str("&artist_name=");
            url.push_str(&encode_query_value(&artist));
        }
        url
    }

    /// "01 Pigs On The Wing 1" → "Pigs On The Wing 1", "03 - Song" → "Song".
    pub fn search_title(title: &str) -> String {
        let cleaned = TRACK_NUMBER.replace(title, "");
        LibraryRules::clean_text(if cleaned.is_empty() { title } else { &cleaned })
    }

    /// The lyrics of the first result about as long as the song, as plain lines, with when each
    /// sung line starts and ends when the result has them (its synced lyrics).
    pub fn pick(results: &[LRCLibResult], duration: f64) -> Option<FoundLyrics> {
        let close = results.iter().filter(|result| match result.duration {
            None => duration <= 0.0,
            Some(length) => duration <= 0.0 || (length - duration).abs() <= Self::TOLERANCE,
        });
        for result in close.filter(|result| result.instrumental != Some(true)) {
            let timed = result.synced_lyrics.as_deref().map(|synced| Self::timed_lines(synced, duration));
            if let Some(plain) = &result.plain_lyrics
                && !plain.trim().is_empty()
            {
                let text = Self::tidy(plain);
                let line_times = timed.and_then(|timed| Self::times_of(&text, timed));
                return Some(FoundLyrics { text, line_times });
            }
            if let Some(synced) = &result.synced_lyrics
                && !synced.is_empty()
            {
                let text = Self::plain_text_from_synced(synced);
                if !text.is_empty() {
                    let line_times = timed.and_then(|timed| Self::times_of(&text, timed));
                    return Some(FoundLyrics { text, line_times });
                }
            }
        }
        None
    }

    /// The times of the sung lines of a text, when they are the synced lines, in the same order.
    fn times_of(text: &str, timed: Vec<(String, LineTime)>) -> Option<Vec<LineTime>> {
        let sung: Vec<&str> = text.split('\n').filter(|line| !line.trim().is_empty()).collect();
        let same = sung.len() == timed.len()
            && sung.iter().zip(&timed).all(|(line, (synced, _))| Self::same_words(line, synced));
        same.then(|| timed.into_iter().map(|(_, time)| time).collect())
    }

    /// The sung lines of synced lyrics with when each starts and ends: the next time tag, even
    /// on an empty line (the end of a line, a break); the last one ends with the song.
    pub fn timed_lines(synced: &str, duration: f64) -> Vec<(String, LineTime)> {
        // A line sung more than once has a tag for each time.
        let mut marks: Vec<(f64, String)> = synced
            .split('\n')
            .filter_map(|line| {
                let tags = TIME_TAGS.find(line)?;
                let text = LibraryRules::clean_text(&line[tags.end()..]);
                Some(TIME_TAG.captures_iter(tags.as_str()).filter_map(move |time| {
                    let minutes: f64 = time[1].parse().ok()?;
                    let seconds: f64 = time[2].replace(':', ".").parse().ok()?;
                    Some((minutes * 60.0 + seconds, text.clone()))
                }))
            })
            .flatten()
            .collect();
        marks.sort_by(|left, right| left.0.total_cmp(&right.0));
        marks
            .iter()
            .enumerate()
            .filter(|(_, (_, text))| !text.is_empty())
            .map(|(index, (start, text))| {
                let end = match marks.get(index + 1) {
                    Some((next, _)) => *next,
                    None if duration > *start => duration,
                    None => start + 10.0,
                };
                (text.clone(), LineTime { start: *start, end: end.max(*start) })
            })
            .collect()
    }

    /// The same letters and digits, whatever the case, spaces and punctuation.
    fn same_words(left: &str, right: &str) -> bool {
        let letters = |value: &str| {
            value.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>()
        };
        letters(left) == letters(right)
    }

    /// "[00:12.34] Words" lines → "Words" lines.
    pub fn plain_text_from_synced(synced: &str) -> String {
        Self::tidy(&synced.split('\n').map(|line| TIME_TAGS.replace(line, "")).collect::<Vec<_>>().join("\n"))
    }

    /// Lines without extra spaces, one blank line between stanzas, none at the ends.
    pub fn tidy(value: &str) -> String {
        let mut lines: Vec<String> = Vec::new();
        for line in value.split('\n').map(LibraryRules::clean_text) {
            if line.is_empty() && lines.last().is_none_or(String::is_empty) {
                continue;
            }
            lines.push(line);
        }
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        lines.join("\n")
    }

    /// The sung lines of a text, without its blank lines: what is aligned on the vocals.
    pub fn sung_text(value: &str) -> String {
        value.split('\n').filter(|line| !line.trim().is_empty()).collect::<Vec<_>>().join("\n")
    }
}

/// What the app sends to `separatron_lyrics.py` (as JSON on stdin).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsJob {
    /// The vocals track.
    pub vocals: String,
    /// Lyrics to align on the vocals, one line per line. `None`: transcribe them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// When each line of `text` is sung, when LRCLIB knows: each line is aligned in its own time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_times: Option<Vec<LineTime>>,
    pub model_dir: String,
    pub output: String,
}

impl LyricsJob {
    pub fn new(
        vocals: &Path,
        text: Option<String>,
        line_times: Option<Vec<LineTime>>,
        model_dir: &Path,
        output: &Path,
    ) -> Self {
        Self {
            vocals: vocals.to_string_lossy().into_owned(),
            text,
            line_times,
            model_dir: model_dir.to_string_lossy().into_owned(),
            output: output.to_string_lossy().into_owned(),
        }
    }
}
