use crate::chords::{ChordRules, ChordSpan};
use crate::lyrics::{LyricLine, LyricWord, LyricsFile, LyricsLayout};
use crate::text;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

/// Identifies a chord in the lyrics editor, for as long as the app runs.
pub type ChordId = u64;
/// Identifies a line in the lyrics editor, for as long as the app runs.
pub type LineId = u64;

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A chord in the lyrics editor: its name as written, and the chord of the
/// song it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftChord {
    pub id: ChordId,
    /// "Am7", as typed or as shown.
    pub name: String,
    /// The chord in the song's chords, `None` for a chord added in the editor.
    pub span: Option<ChordSpan>,
    /// The word it starts on, in a line's chords (not in the intro or after a line).
    pub word: usize,
    /// The letter of that word it starts over: 0 at the word's start.
    pub letter: usize,
    /// True when it was moved to another place: it starts there, not at its old time.
    pub is_moved: bool,
}

impl DraftChord {
    /// A chord with a new id.
    pub fn new(name: impl Into<String>, span: Option<ChordSpan>, word: usize, letter: usize) -> Self {
        Self { id: next_id(), name: name.into(), span, word, letter, is_moved: false }
    }

    /// True when the name can be saved.
    pub fn is_valid(&self) -> bool {
        ChordRules::harte(&self.name).is_some()
    }
}

/// Where a chord is in the lyrics editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChordPlace {
    /// Before the first line.
    Intro,
    /// Over a letter of a word of a line (0: the word's start).
    Word { line: usize, word: usize, letter: usize },
    /// After a line, before the next one.
    After { line: usize },
}

impl ChordPlace {
    /// The start of a word.
    pub fn word(line: usize, word: usize) -> Self {
        ChordPlace::Word { line, word, letter: 0 }
    }
}

/// A sung line in the lyrics editor.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftLine {
    pub id: LineId,
    pub text: String,
    /// The chords on its words, in order.
    pub chords: Vec<DraftChord>,
    /// The chords played after it, before the next line.
    pub trailing: Vec<DraftChord>,
}

impl DraftLine {
    /// A line with a new id.
    pub fn new(text: impl Into<String>) -> Self {
        Self { id: next_id(), text: text.into(), chords: Vec::new(), trailing: Vec::new() }
    }

    pub fn words(&self) -> Vec<String> {
        text::words(&self.text)
    }
}

/// Where a chord is: in the intro, or a line's words or its trailing chords.
#[derive(Debug, Clone, Copy)]
enum Slot {
    Intro(usize),
    Word(usize, usize),
    Trailing(usize, usize),
}

/// The lyrics and chords of a song while they are edited. Nothing is written
/// until it is saved; dropping it is Cancel.
#[derive(Debug, Clone, PartialEq)]
pub struct LyricsDraft {
    /// The chords before the first line.
    pub intro: Vec<DraftChord>,
    pub lines: Vec<DraftLine>,
    /// The chords as they were, cleaned, with the times without a chord ("N").
    pub original: Vec<ChordSpan>,
    start_intro: Vec<DraftChord>,
    start_lines: Vec<DraftLine>,
    start_text: String,
    /// The lines as they were, with their times.
    timed_lines: Vec<LyricLine>,
    /// The capo's fret: the chords are shown and typed as played with it.
    pub capo: i32,
    /// How the chords are spelled with the capo, and in the song.
    shape_flats: bool,
    song_flats: bool,
}

fn by_place(chords: &mut [DraftChord]) {
    chords.sort_by_key(|chord| (chord.word, chord.letter));
}

impl LyricsDraft {
    pub fn new(lyrics: &LyricsFile, chords: &[ChordSpan]) -> Self {
        Self::with_capo(lyrics, chords, 0)
    }

    /// `chords` as they sound; with a capo, they are shown and typed `capo` semitones lower.
    pub fn with_capo(lyrics: &LyricsFile, chords: &[ChordSpan], capo: i32) -> Self {
        // Blank lines are paragraphs, between sung lines only.
        let first = lyrics.lines.iter().position(|line| !line.words.is_empty());
        let last = lyrics.lines.iter().rposition(|line| !line.words.is_empty());
        let lines: Vec<LyricLine> = match (first, last) {
            (Some(first), Some(last)) => lyrics.lines[first..=last].to_vec(),
            _ => Vec::new(),
        };
        let mut intro: Vec<DraftChord> = Vec::new();
        let mut drafts: Vec<DraftLine> = lines.iter().map(|line| DraftLine::new(line.text())).collect();
        let shape_flats = ChordRules::uses_flats(chords, -capo);
        for span in chords {
            let Some(name) = ChordRules::display(&ChordRules::transpose(&span.chord, -capo, shape_flats)) else {
                continue;
            };
            if let Some((line, word)) = LyricsLayout::place(span, &lines) {
                let letter = LyricsLayout::letter_at(span.start, &lines[line].words[word]);
                drafts[line].chords.push(DraftChord::new(name, Some(span.clone()), word, letter));
            } else if let Some(before) =
                lines.iter().rposition(|line| !line.words.is_empty() && line.start <= span.start)
            {
                drafts[before].trailing.push(DraftChord::new(name, Some(span.clone()), 0, 0));
            } else {
                intro.push(DraftChord::new(name, Some(span.clone()), 0, 0));
            }
        }
        let start_text = LyricsEdit::text_of(&drafts);
        Self {
            start_intro: intro.clone(),
            start_lines: drafts.clone(),
            intro,
            lines: drafts,
            original: chords.to_vec(),
            start_text,
            timed_lines: lines,
            capo,
            shape_flats,
            song_flats: ChordRules::uses_flats(chords, 0),
        }
    }

    /// A chord of the song as the editor shows it: with the capo, the shape played.
    fn shape_name(&self, span: &ChordSpan) -> Option<String> {
        ChordRules::display(&ChordRules::transpose(&span.chord, -self.capo, self.shape_flats))
    }

    /// A chord typed as a shape, as it sounds in the song.
    fn sounding(&self, harte: &str) -> String {
        ChordRules::transpose(harte, self.capo, self.song_flats)
    }

    /// The lyrics, one line per line, blank lines between paragraphs.
    pub fn text(&self) -> String {
        LyricsEdit::text_of(&self.lines)
    }

    /// The lines with times, one for each line, blank ones too (`LyricsEdit::timed`).
    pub fn timed(&self) -> Vec<LyricLine> {
        let words: Vec<Vec<String>> = self.lines.iter().map(DraftLine::words).collect();
        LyricsEdit::timed(&words, &self.timed_lines)
    }

    pub fn is_text_changed(&self) -> bool {
        self.text() != self.start_text
    }

    pub fn is_changed(&self) -> bool {
        self.lines != self.start_lines || self.intro != self.start_intro
    }

    /// True when every chord name can be read.
    pub fn is_valid(&self) -> bool {
        self.intro.iter().all(DraftChord::is_valid)
            && self.lines.iter().all(|line| line.chords.iter().chain(&line.trailing).all(DraftChord::is_valid))
    }

    /// Changes the words of a line. Its chords stay on the same words when
    /// they are still there, else on the word in their place.
    pub fn set_text(&mut self, value: &str, line_index: usize) {
        let Some(line) = self.lines.get_mut(line_index) else { return };
        let old = line.words();
        let new = text::words(value);
        line.text = new.join(" ");
        if new.is_empty() {
            return;
        }
        let map = LyricsEdit::word_map(&old, &new);
        for chord in &mut line.chords {
            let word = map.get(chord.word).copied().unwrap_or(new.len() - 1);
            chord.word = word;
            chord.letter = chord.letter.min(text::char_count(&new[word]).saturating_sub(1));
        }
        by_place(&mut line.chords);
    }

    /// An empty line after the line, to type in. `None`: before the first line.
    pub fn insert_line(&mut self, after: Option<usize>) {
        let at = after.map_or(0, |index| (index + 1).min(self.lines.len()));
        self.lines.insert(at, DraftLine::new(""));
    }

    /// Joins a line to the end of the line before, as Delete at its start does.
    /// Its chords stay over their letters; the chords played between the two
    /// lines go over its first word. Returns where its text starts in the
    /// joined line, in characters.
    pub fn join_line(&mut self, index: usize) -> Option<usize> {
        if index == 0 || index >= self.lines.len() {
            return None;
        }
        let line = self.lines.remove(index);
        let before = &mut self.lines[index - 1];
        let count = before.words().len();
        let head = before.words().join(" ");
        let tail = line.words().join(" ");
        if tail.is_empty() {
            before.trailing.extend(line.trailing);
            return Some(text::char_count(&head));
        }
        let between: Vec<DraftChord> = std::mem::take(&mut before.trailing)
            .into_iter()
            .map(|mut chord| {
                chord.word = 0;
                chord.letter = 0;
                chord
            })
            .collect();
        before.text = if head.is_empty() { tail } else { format!("{head} {tail}") };
        before.chords.extend(between.into_iter().chain(line.chords).map(|mut chord| {
            chord.word += count;
            chord
        }));
        before.trailing = line.trailing;
        Some(if head.is_empty() { 0 } else { text::char_count(&head) + 1 })
    }

    /// Cuts a line in two at a place in its text (in characters), as Return
    /// does: the words after it go on a new line below, with their chords.
    /// `value`: the line's text as typed. Returns the new line's id.
    pub fn split_line(&mut self, index: usize, value: &str, offset: usize) -> Option<LineId> {
        if index >= self.lines.len() {
            return None;
        }
        self.set_text(value, index);
        let (left_text, right_text) = text::split_at_chars(value, offset);
        let left = text::words(left_text);
        let right = text::words(right_text);
        // The letters before the cut, without spaces.
        let before: usize = left.iter().map(|word| text::char_count(word)).sum();
        let words = self.lines[index].words();
        let mut starts: Vec<usize> = Vec::new();
        let mut total = 0;
        for word in &words {
            starts.push(total);
            total += text::char_count(word);
        }
        // When the first word after the cut starts, and whether the cut is between two words.
        let cut_word = (left.len() < words.len() && starts.get(left.len()) == Some(&before)).then_some(left.len());
        let word_start = cut_word
            .and_then(|word| self.timed().get(index).and_then(|line| line.words.get(word)).map(|word| word.start));
        let mut stay: Vec<DraftChord> = Vec::new();
        let mut go: Vec<DraftChord> = Vec::new();
        let mut between: Vec<DraftChord> = Vec::new();
        for mut chord in std::mem::take(&mut self.lines[index].chords) {
            // Played well before that word: between the two lines, as before they were joined.
            if Some(chord.word) == cut_word
                && chord.letter == 0
                && !chord.is_moved
                && let (Some(span), Some(word_start)) = (&chord.span, word_start)
                && span.start < word_start - LyricsLayout::LEAD
            {
                between.push(chord);
                continue;
            }
            let at = starts.get(chord.word).copied().unwrap_or(total) + chord.letter;
            let goes = at >= before;
            let (word, letter) =
                if goes { LyricsEdit::letter(at - before, &right) } else { LyricsEdit::letter(at, &left) };
            chord.word = word;
            chord.letter = letter;
            if goes { go.push(chord) } else { stay.push(chord) }
        }
        let line = &mut self.lines[index];
        let mut below = DraftLine::new(right.join(" "));
        below.chords = go;
        if !right.is_empty() {
            below.trailing = std::mem::replace(&mut line.trailing, between);
        }
        line.text = left.join(" ");
        line.chords = stay;
        let id = below.id;
        self.lines.insert(index + 1, below);
        Some(id)
    }

    /// Takes a line out. Its chords stay, after the line before (or in the intro).
    pub fn delete_line(&mut self, index: usize) {
        if index >= self.lines.len() {
            return;
        }
        let line = self.lines.remove(index);
        let kept = line.chords.into_iter().chain(line.trailing);
        if index > 0 {
            self.lines[index - 1].trailing.extend(kept);
        } else {
            self.intro.extend(kept);
        }
    }

    // Chords

    fn slot(&self, id: ChordId) -> Option<Slot> {
        if let Some(index) = self.intro.iter().position(|chord| chord.id == id) {
            return Some(Slot::Intro(index));
        }
        for (line, item) in self.lines.iter().enumerate() {
            if let Some(index) = item.chords.iter().position(|chord| chord.id == id) {
                return Some(Slot::Word(line, index));
            }
            if let Some(index) = item.trailing.iter().position(|chord| chord.id == id) {
                return Some(Slot::Trailing(line, index));
            }
        }
        None
    }

    fn chord_mut(&mut self, id: ChordId) -> Option<&mut DraftChord> {
        match self.slot(id)? {
            Slot::Intro(index) => Some(&mut self.intro[index]),
            Slot::Word(line, index) => Some(&mut self.lines[line].chords[index]),
            Slot::Trailing(line, index) => Some(&mut self.lines[line].trailing[index]),
        }
    }

    /// The chord with this id, wherever it is.
    pub fn chord(&self, id: ChordId) -> Option<&DraftChord> {
        match self.slot(id)? {
            Slot::Intro(index) => Some(&self.intro[index]),
            Slot::Word(line, index) => Some(&self.lines[line].chords[index]),
            Slot::Trailing(line, index) => Some(&self.lines[line].trailing[index]),
        }
    }

    /// Gives a chord another name.
    pub fn rename(&mut self, id: ChordId, name: &str) {
        if let Some(chord) = self.chord_mut(id) {
            chord.name = name.trim_matches([' ', '\t']).to_owned();
        }
    }

    /// Takes a chord out.
    pub fn remove(&mut self, id: ChordId) {
        match self.slot(id) {
            Some(Slot::Intro(index)) => {
                self.intro.remove(index);
            }
            Some(Slot::Word(line, index)) => {
                self.lines[line].chords.remove(index);
            }
            Some(Slot::Trailing(line, index)) => {
                self.lines[line].trailing.remove(index);
            }
            None => {}
        }
    }

    /// A new chord, still without a name: on a word of a line, or after the
    /// line (`word` `None`), or in the intro (`line` `None`).
    pub fn add_chord(&mut self, line: Option<usize>, word: Option<usize>) -> ChordId {
        let chord = DraftChord::new("", None, word.unwrap_or(0), 0);
        let id = chord.id;
        match line.and_then(|line| self.lines.get_mut(line)) {
            Some(line) if word.is_some() => {
                line.chords.push(chord);
                by_place(&mut line.chords);
            }
            Some(line) => line.trailing.push(chord),
            None => self.intro.push(chord),
        }
        id
    }

    /// Where a chord is.
    pub fn place_of(&self, id: ChordId) -> Option<ChordPlace> {
        Some(match self.slot(id)? {
            Slot::Intro(_) => ChordPlace::Intro,
            Slot::Word(line, index) => {
                let chord = &self.lines[line].chords[index];
                ChordPlace::Word { line, word: chord.word, letter: chord.letter }
            }
            Slot::Trailing(line, _) => ChordPlace::After { line },
        })
    }

    /// Moves a chord to another place: there it starts on its word (or after
    /// the line, or before the first line). Back in its first place, it gets
    /// its first time back.
    pub fn move_chord(&mut self, id: ChordId, place: ChordPlace) {
        let (Some(mut chord), Some(from)) = (self.chord(id).cloned(), self.place_of(id)) else { return };
        if from == place {
            return;
        }
        match place {
            ChordPlace::Intro => {}
            ChordPlace::Word { line, word, letter } => {
                let Some(words) = self.lines.get(line).map(DraftLine::words) else { return };
                let Some(text) = words.get(word) else { return };
                if letter >= text::char_count(text) {
                    return;
                }
            }
            ChordPlace::After { line } => {
                if line >= self.lines.len() {
                    return;
                }
            }
        }
        self.remove(id);
        (chord.word, chord.letter) = match place {
            ChordPlace::Word { word, letter, .. } => (word, letter),
            _ => (0, 0),
        };
        chord.is_moved = self.start_place(id) != Some(place);
        match place {
            ChordPlace::Intro => self.intro.push(chord),
            ChordPlace::Word { line, word, letter } => {
                // In order, after a chord already over the same letter.
                let chords = &mut self.lines[line].chords;
                let at = chords.iter().rposition(|c| (c.word, c.letter) <= (word, letter)).map_or(0, |i| i + 1);
                chords.insert(at, chord);
            }
            ChordPlace::After { line } => self.lines[line].trailing.push(chord),
        }
    }

    /// The places a chord can go, in the order they are sung.
    pub fn places(&self) -> Vec<ChordPlace> {
        let mut places = vec![ChordPlace::Intro];
        for (line, item) in self.lines.iter().enumerate() {
            let count = item.words().len();
            if count == 0 {
                continue;
            }
            places.extend((0..count).map(|word| ChordPlace::word(line, word)));
            places.push(ChordPlace::After { line });
        }
        places
    }

    /// Moves a chord to the place before (-1) or after (+1) its own.
    pub fn step(&mut self, id: ChordId, delta: isize) {
        let Some(mut from) = self.place_of(id) else { return };
        // Over a letter inside a word: left goes to the word's start.
        if let ChordPlace::Word { line, word, letter } = from
            && letter > 0
        {
            if delta < 0 {
                return self.move_chord(id, ChordPlace::word(line, word));
            }
            from = ChordPlace::word(line, word);
        }
        let all = self.places();
        let Some(index) = all.iter().position(|place| *place == from) else { return };
        let Some(target) = index.checked_add_signed(delta).and_then(|target| all.get(target)) else { return };
        self.move_chord(id, *target);
    }

    /// Where a chord was when the edit started.
    fn start_place(&self, id: ChordId) -> Option<ChordPlace> {
        if self.start_intro.iter().any(|chord| chord.id == id) {
            return Some(ChordPlace::Intro);
        }
        for item in &self.start_lines {
            // The same line, with the same words: the same place.
            let Some(line) = self.lines.iter().position(|line| line.id == item.id) else { continue };
            if self.lines[line].text != item.text {
                continue;
            }
            if let Some(chord) = item.chords.iter().find(|chord| chord.id == id) {
                return Some(ChordPlace::Word { line, word: chord.word, letter: chord.letter });
            }
            if item.trailing.iter().any(|chord| chord.id == id) {
                return Some(ChordPlace::After { line });
            }
        }
        None
    }

    /// Before saving: blank lines stay as paragraphs, but not before the first
    /// sung line or after the last. Chords left on a blank line go after the
    /// sung line before it.
    pub fn tidy_blank_lines(&mut self) {
        for index in 0..self.lines.len() {
            if !self.lines[index].words().is_empty() {
                continue;
            }
            let line = &mut self.lines[index];
            let kept: Vec<DraftChord> =
                std::mem::take(&mut line.chords).into_iter().chain(std::mem::take(&mut line.trailing)).collect();
            if kept.is_empty() {
                continue;
            }
            match self.lines[..index].iter().rposition(|line| !line.words().is_empty()) {
                Some(before) => self.lines[before].trailing.extend(kept),
                None => self.intro.extend(kept),
            }
        }
        while self.lines.first().is_some_and(|line| line.words().is_empty()) {
            self.lines.remove(0);
        }
        while self.lines.last().is_some_and(|line| line.words().is_empty()) {
            self.lines.pop();
        }
    }
}

/// Saving an edit: the words' and the chords' new times.
pub struct LyricsEdit;

impl LyricsEdit {
    /// A line's words, as the lyrics view shows them.
    pub fn words(value: &str) -> Vec<String> {
        text::words(value)
    }

    fn text_of(lines: &[DraftLine]) -> String {
        let texts: Vec<String> = lines.iter().map(|line| line.words().join(" ")).collect();
        let first = texts.iter().position(|text| !text.is_empty());
        let last = texts.iter().rposition(|text| !text.is_empty());
        match (first, last) {
            (Some(first), Some(last)) => texts[first..=last].join("\n"),
            _ => String::new(),
        }
    }

    /// For each old word, the new word in its place (longest common run of words).
    pub fn word_map(old: &[String], new: &[String]) -> Vec<usize> {
        let matched: HashMap<usize, usize> = Self::matches(old, new).into_iter().collect();
        // A word changed or taken out: the word after the last one kept, as far along.
        (0..old.len())
            .map(|index| {
                if let Some(found) = matched.get(&index) {
                    return *found;
                }
                let before = matched.keys().filter(|key| **key < index).max();
                let guess = before.map_or(index, |before| matched[before] + (index - before));
                guess.min(new.len().saturating_sub(1))
            })
            .collect()
    }

    /// The word and the letter at a place in words, counted in letters without spaces.
    pub fn letter(offset: usize, words: &[String]) -> (usize, usize) {
        let mut rest = offset;
        for (index, word) in words.iter().enumerate() {
            let count = text::char_count(word);
            if rest < count {
                return (index, rest);
            }
            rest -= count;
        }
        match words.last() {
            Some(last) => (words.len() - 1, text::char_count(last).saturating_sub(1)),
            None => (0, 0),
        }
    }

    /// The pairs of words (old, new) kept from old to new: the longest common
    /// run of words, case ignored.
    pub fn matches(old: &[String], new: &[String]) -> Vec<(usize, usize)> {
        let a: Vec<String> = old.iter().map(|word| word.to_lowercase()).collect();
        let b: Vec<String> = new.iter().map(|word| word.to_lowercase()).collect();
        let mut table = vec![vec![0usize; b.len() + 1]; a.len() + 1];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                table[i][j] = if a[i] == b[j] { table[i + 1][j + 1] + 1 } else { table[i + 1][j].max(table[i][j + 1]) };
            }
        }
        let mut pairs = Vec::new();
        let (mut i, mut j) = (0, 0);
        while i < a.len() && j < b.len() {
            if a[i] == b[j] {
                pairs.push((i, j));
                i += 1;
                j += 1;
            } else if table[i + 1][j] >= table[i][j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
        pairs
    }

    /// Times for edited lines, from the lines as they were, without hearing
    /// the vocals again. A word kept keeps its time; words changed share the
    /// time of the words they replace, by letters; words added share the pause
    /// they are in. A line keeps the start and end of the lines its first and
    /// last words started and ended. A blank line stays, without words.
    pub fn timed(lines: &[Vec<String>], old: &[LyricLine]) -> Vec<LyricLine> {
        let old_words: Vec<&LyricWord> = old.iter().flat_map(|line| &line.words).collect();
        let new_words: Vec<&String> = lines.iter().flatten().collect();
        if new_words.is_empty() {
            return Vec::new();
        }
        // A word added in a pause takes this long.
        const WORD_LENGTH: f64 = 0.4;
        let mut line_starts: HashSet<usize> = HashSet::new();
        let mut count = 0;
        for line in lines.iter().filter(|line| !line.is_empty()) {
            line_starts.insert(count);
            count += line.len();
        }
        let mut times: Vec<(f64, f64)> = vec![(0.0, 0.0); new_words.len()];
        let mut kept: Vec<Option<usize>> = vec![None; new_words.len()];
        let old_texts: Vec<String> = old_words.iter().map(|word| word.text.clone()).collect();
        let new_texts: Vec<String> = new_words.iter().map(|word| (*word).clone()).collect();
        let pairs = Self::matches(&old_texts, &new_texts);
        for &(old_index, new_index) in &pairs {
            times[new_index] = (old_words[old_index].start, old_words[old_index].end);
            kept[new_index] = Some(old_index);
        }
        // Signed indexes: -1 before the first word.
        let mut bounds: Vec<(i64, i64)> = vec![(-1, -1)];
        bounds.extend(pairs.iter().map(|&(o, n)| (o as i64, n as i64)));
        bounds.push((old_words.len() as i64, new_words.len() as i64));
        for window in bounds.windows(2) {
            let (from, to) = (window[0], window[1]);
            let added: Vec<usize> = ((from.1 + 1)..to.1).map(|index| index as usize).collect();
            if added.is_empty() {
                continue;
            }
            let replaced = (from.0 + 1)..to.0;
            let (mut start, mut end);
            if !replaced.is_empty() {
                start = old_words[replaced.start as usize].start;
                end = old_words[(replaced.end - 1) as usize].end;
            } else {
                let next = (to.0 < old_words.len() as i64).then(|| old_words[to.0 as usize].start);
                let length = WORD_LENGTH * added.len() as f64;
                start =
                    if from.0 >= 0 { old_words[from.0 as usize].end } else { (next.unwrap_or(0.0) - length).max(0.0) };
                end = next.unwrap_or(start + length);
                // In a long pause (between two lines), next to the words of their line.
                if end - start > length {
                    if line_starts.contains(&added[0]) || from.1 < 0 {
                        start = end - length;
                    } else {
                        end = start + length;
                    }
                }
                // No pause there: the second half of the word before.
                if end - start < 0.1 * added.len() as f64 && from.1 >= 0 {
                    let word = times[from.1 as usize];
                    start = start.min(word.0 + (word.1 - word.0) / 2.0);
                    times[from.1 as usize].1 = start;
                }
            }
            let letters: Vec<usize> = added.iter().map(|&index| text::char_count(new_words[index]).max(1)).collect();
            let total = letters.iter().sum::<usize>() as f64;
            let mut done = 0;
            for (index, &word) in added.iter().enumerate() {
                let a = start + (end - start) * done as f64 / total;
                done += letters[index];
                times[word] = (a, start + (end - start) * done as f64 / total);
            }
        }
        // The old line each old word is in, and whether it starts or ends it.
        let mut first_of: HashMap<usize, usize> = HashMap::new();
        let mut last_of: HashMap<usize, usize> = HashMap::new();
        let mut offset = 0;
        for (index, line) in old.iter().enumerate().filter(|(_, line)| !line.words.is_empty()) {
            first_of.insert(offset, index);
            last_of.insert(offset + line.words.len() - 1, index);
            offset += line.words.len();
        }
        let mut result: Vec<LyricLine> = Vec::new();
        let mut next = 0;
        for line in lines {
            // A blank line: a paragraph, at the end of the line before.
            if line.is_empty() {
                let at = result.last().map(|line| line.end).unwrap_or(times[0].0);
                result.push(LyricLine::new(at, at, Vec::new()));
                continue;
            }
            let range = next..next + line.len();
            next += line.len();
            let words: Vec<LyricWord> = range
                .clone()
                .map(|i| LyricWord::new(new_words[i].clone(), times[i].0, times[i].1.max(times[i].0)))
                .collect();
            let mut start = words[0].start;
            let mut end = words[words.len() - 1].end;
            if let Some(index) = kept[range.start].and_then(|word| first_of.get(&word)) {
                start = start.min(old[*index].start);
            }
            if let Some(index) = kept[range.end - 1].and_then(|word| last_of.get(&word)) {
                end = end.max(old[*index].end);
            }
            result.push(LyricLine::new(start, end, words));
        }
        result
    }

    /// The chords after an edit, in order, with their times, from the draft's
    /// lines and their times (`LyricsDraft::timed`). A chord still shown where
    /// it was keeps its time; a chord moved, added, or no longer shown there
    /// gets the time of its place: over a letter, that letter's share of its
    /// word's time. A chord taken out leaves its time to the one before. Each
    /// chord ends where the next starts.
    pub fn chords(draft: &LyricsDraft) -> Vec<ChordSpan> {
        let timed = draft.timed();
        let mut points: Vec<ChordSpan> = draft.original.iter().filter(|span| span.name().is_none()).cloned().collect();
        let song_end = draft
            .original
            .iter()
            .map(|span| span.end)
            .fold(0.0_f64, f64::max)
            .max(timed.last().map_or(0.0, |line| line.end));
        let mut previous = 0.0;

        let mut add = |points: &mut Vec<ChordSpan>,
                       chord: &DraftChord,
                       shown_there: &dyn Fn(&ChordSpan) -> bool,
                       time: &dyn Fn(f64) -> f64| {
            let span = chord.span.as_ref().filter(|span| !chord.is_moved && shown_there(span));
            let mut start = span.map_or_else(|| time(previous), |span| span.start);
            // Two chords over the same letter: one after the other.
            if span.is_none() && !points.is_empty() && start <= previous {
                start = previous + 0.01;
            }
            let harte = chord
                .span
                .as_ref()
                .filter(|span| draft.shape_name(span).as_deref() == Some(chord.name.as_str()))
                .map(|span| span.chord.clone())
                .or_else(|| ChordRules::harte(&chord.name).map(|harte| draft.sounding(&harte)))
                .unwrap_or_else(|| chord.name.clone());
            points.push(ChordSpan::new(start, span.map_or(f64::INFINITY, |span| span.end), harte));
            previous = start;
        };

        let sung: Vec<&LyricLine> = timed.iter().filter(|line| !line.words.is_empty()).collect();
        for chord in &draft.intro {
            let first_line = sung.first().map_or(song_end, |line| line.start);
            add(
                &mut points,
                chord,
                &|span| {
                    LyricsLayout::place(span, &timed).is_none() && !sung.iter().any(|line| line.start <= span.start)
                },
                &|previous| (previous + 1.0).min((first_line - LyricsLayout::LEAD - ChordRules::SHORTEST).max(0.0)),
            );
        }
        for (line, item) in draft.lines.iter().enumerate() {
            if item.words().is_empty() {
                continue;
            }
            if timed.get(line).is_none_or(|timed_line| timed_line.words.is_empty()) {
                break;
            }
            let words = &timed[line].words;
            let mut ordered: Vec<(usize, &DraftChord)> = item.chords.iter().enumerate().collect();
            ordered.sort_by_key(|(offset, chord)| (chord.word, chord.letter, *offset));
            for (_, chord) in ordered {
                let word = chord.word.min(words.len() - 1);
                let letter = chord.letter.min(text::char_count(&words[word].text).saturating_sub(1));
                add(
                    &mut points,
                    chord,
                    &|span| {
                        LyricsLayout::place(span, &timed) == Some((line, word))
                            && LyricsLayout::letter_at(span.start, &words[word]) == letter
                    },
                    &|_| Self::time(line, word, letter, &timed),
                );
            }
            let line_end = timed[line].end;
            let limit = timed[line + 1..]
                .iter()
                .find(|line| !line.words.is_empty())
                .map_or(song_end, |line| line.start - LyricsLayout::LEAD);
            let trailing_count = item.trailing.len();
            for (index, chord) in item.trailing.iter().enumerate() {
                add(
                    &mut points,
                    chord,
                    &|span| {
                        LyricsLayout::place(span, &timed).is_none()
                            && timed.iter().rposition(|l| !l.words.is_empty() && l.start <= span.start) == Some(line)
                    },
                    // After the line, before the next one: one after the other.
                    &|previous| {
                        if index == 0 {
                            line_end
                        } else {
                            (previous + 1.0)
                                .min(line_end + (limit - line_end).max(0.0) * index as f64 / trailing_count as f64)
                        }
                    },
                );
            }
        }
        points.sort_by(|a, b| a.start.total_cmp(&b.start));
        for index in 0..points.len() {
            points[index].end = match points.get(index + 1) {
                Some(next) => next.start,
                None => points[index].end.min(song_end),
            };
            if points[index].end == f64::INFINITY {
                points[index].end = song_end;
            }
        }
        points.retain(|span| span.end > span.start);
        points
    }

    /// When a chord over a letter starts: the letter's share of its word's
    /// time, or the time nearest to it that the lyrics view shows over the
    /// same letter (very short words, lines sung over each other).
    pub fn time(line: usize, word: usize, letter: usize, lines: &[LyricLine]) -> f64 {
        let item = &lines[line].words[word];
        let guess = item.start + (item.end - item.start) * letter as f64 / text::char_count(&item.text).max(1) as f64;
        let shown = |time: f64| {
            LyricsLayout::place(&ChordSpan::new(time, time + 1.0, "N"), lines) == Some((line, word))
                && LyricsLayout::letter_at(time, item) == letter
        };
        if shown(guess) {
            return guess;
        }
        let from = item.start - LyricsLayout::LEAD;
        let to = item.end.max(item.start + 0.01);
        (0..=200)
            .map(|step| from + (to - from) * step as f64 / 200.0)
            .filter(|time| shown(*time))
            .min_by(|a, b| (a - guess).abs().total_cmp(&(b - guess).abs()))
            .unwrap_or(guess)
    }
}
