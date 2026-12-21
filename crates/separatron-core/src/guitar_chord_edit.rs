//! Choosing and making the guitar positions of a song's chords, port of the Swift
//! app's `GuitarChordEdit.swift`: the chord picker and its search, the positions a
//! song keeps (`guitar.json` in its folder), the person's own positions (`guitar-chords.json`
//! beside the songs, shared by every song), the position editor's clicks, and the chord changed
//! in the song.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::chords::{self, ChordRules, ChordSpan};
use crate::guitar_chords::{GuitarChord, GuitarChords};

/// True when two Harte chords are the same chord: the same root, quality, and bass, however spelled.
pub fn same_chord(a: &str, b: &str) -> bool {
    matches!((ChordRules::parts(a), ChordRules::parts(b)), (Some(a), Some(b)) if a == b)
}

fn load_json<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> T {
    std::fs::read(path).ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default()
}

fn save_json<T: Serialize>(value: &T, path: &Path) -> std::io::Result<()> {
    let data = serde_json::to_vec_pretty(value).map_err(std::io::Error::other)?;
    crate::library::write_atomically(path, &data)
}

/// A chord and the position chosen or made for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChordPosition {
    /// In Harte notation, as the diagrams show it: with a capo, the shape played.
    pub chord: String,
    pub shape: GuitarChord,
}

/// The positions chosen in one song (`SongFolder::guitar`): every time a chord plays,
/// its diagram shows the position chosen for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SongGuitarChords {
    pub positions: Vec<ChordPosition>,
}

impl SongGuitarChords {
    /// The song's positions; none when the file is missing or can't be read.
    pub fn load(path: &Path) -> Self {
        load_json(path)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        save_json(self, path)
    }

    /// The position chosen for a chord, if one was.
    pub fn chosen(&self, harte: &str) -> Option<&GuitarChord> {
        self.positions.iter().find(|position| same_chord(&position.chord, harte)).map(|position| &position.shape)
    }

    /// Chooses the position of a chord, in place of the one chosen before.
    pub fn choose(&mut self, harte: &str, shape: GuitarChord) {
        self.positions.retain(|position| !same_chord(&position.chord, harte));
        self.positions.push(ChordPosition { chord: harte.to_owned(), shape });
    }
}

/// Where a position comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionOrigin {
    /// chords-db's, as the app has it.
    Database,
    /// chords-db's, corrected by the person: theirs is shown in its place.
    Corrected,
    /// Made by the person.
    Mine,
}

/// One position of a chord, as the chord picker shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuitarPosition {
    pub shape: GuitarChord,
    pub origin: PositionOrigin,
}

/// A position the person made, or corrected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomGuitarChord {
    /// In Harte notation.
    pub chord: String,
    pub shape: GuitarChord,
    /// The database's position it corrects, shown in its place; none for a new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<GuitarChord>,
}

/// The person's own positions, for every song: `guitar-chords.json` beside the songs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuitarChordLibrary {
    pub chords: Vec<CustomGuitarChord>,
}

impl GuitarChordLibrary {
    /// The file's name, in the library's root folder (beside `songs/`).
    pub const FILE_NAME: &'static str = "guitar-chords.json";

    pub fn load(path: &Path) -> Self {
        load_json(path)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        save_json(self, path)
    }

    /// Every position of a chord: the database's in its order, each corrected one in
    /// place of the one it corrects, then the person's own, in the order they were made.
    pub fn positions(&self, harte: &str) -> Vec<GuitarPosition> {
        let custom: Vec<&CustomGuitarChord> = self.chords.iter().filter(|c| same_chord(&c.chord, harte)).collect();
        let mut positions: Vec<GuitarPosition> = GuitarChords::positions(harte)
            .iter()
            .map(|shape| {
                match custom.iter().find(|c| c.replaces.as_ref().is_some_and(|old| old.same_position(shape))) {
                    Some(c) => GuitarPosition { shape: c.shape.clone(), origin: PositionOrigin::Corrected },
                    None => GuitarPosition { shape: shape.clone(), origin: PositionOrigin::Database },
                }
            })
            .collect();
        let database = GuitarChords::positions(harte);
        for c in custom {
            let corrects = c.replaces.as_ref().is_some_and(|old| database.iter().any(|shape| old.same_position(shape)));
            if !corrects {
                positions.push(GuitarPosition { shape: c.shape.clone(), origin: PositionOrigin::Mine });
            }
        }
        positions
    }

    /// The position a diagram shows for a chord: the one chosen in the song, with the barre
    /// and the fingers it has now, else the first one.
    pub fn shape(&self, harte: &str, song: &SongGuitarChords) -> Option<GuitarChord> {
        let mut positions = self.positions(harte).into_iter().map(|position| position.shape);
        let Some(chosen) = song.chosen(harte) else { return positions.next() };
        Some(positions.find(|shape| shape.same_position(chosen)).unwrap_or_else(|| chosen.clone()))
    }

    /// Saves a position made in the editor: a new one, or `edited` changed. A database
    /// position changed becomes a correction, shown in its place in every song.
    /// A position the chord already has, or one left as it was, changes nothing; a new one
    /// that only adds or takes away its barre changes the one it has.
    pub fn save_position(&mut self, harte: &str, shape: GuitarChord, edited: Option<&GuitarPosition>) {
        let known = self
            .positions(harte)
            .into_iter()
            .find(|p| p.shape.same_position(&shape) && edited.is_none_or(|e| !e.shape.same_position(&p.shape)));
        if let Some(known) = known {
            if edited.is_none() && known.shape.barres != shape.barres {
                self.save_position(harte, shape, Some(&known));
            }
            return;
        }
        if edited.is_some_and(|e| e.shape == shape) {
            return;
        }
        match edited {
            Some(GuitarPosition { shape: old, origin: PositionOrigin::Database }) => {
                self.chords.push(CustomGuitarChord { chord: harte.to_owned(), shape, replaces: Some(old.clone()) });
            }
            Some(GuitarPosition { shape: old, .. }) => {
                if let Some(c) =
                    self.chords.iter_mut().find(|c| same_chord(&c.chord, harte) && c.shape.same_position(old))
                {
                    c.shape = shape;
                } else {
                    self.chords.push(CustomGuitarChord { chord: harte.to_owned(), shape, replaces: None });
                }
            }
            None => self.chords.push(CustomGuitarChord { chord: harte.to_owned(), shape, replaces: None }),
        }
    }

    /// Takes away one of the person's positions; a correction gives back the database's.
    /// The database's own positions stay. Returns whether one was taken away.
    pub fn remove(&mut self, harte: &str, position: &GuitarPosition) -> bool {
        if position.origin == PositionOrigin::Database {
            return false;
        }
        let count = self.chords.len();
        self.chords.retain(|c| !(same_chord(&c.chord, harte) && c.shape.same_position(&position.shape)));
        self.chords.len() != count
    }

    /// The database's position a correction replaces, to show what Restore gives back.
    pub fn original(&self, harte: &str, position: &GuitarPosition) -> Option<GuitarChord> {
        self.chords
            .iter()
            .find(|c| same_chord(&c.chord, harte) && c.shape.same_position(&position.shape))
            .and_then(|c| c.replaces.clone())
    }
}

/// The chord picker: roots, qualities, basses, and the search.
pub struct ChordPicker;

/// Roots as guitar players name them, without a chord to spell them like.
const ROOT_NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

impl ChordPicker {
    /// The qualities the picker offers, in its order: the common ones first.
    pub const QUALITIES: [&'static str; 20] = [
        "maj", "min", "7", "maj7", "min7", "sus2", "sus4", "maj6", "min6", "9", "maj9", "min9", "11", "13", "dim",
        "dim7", "hdim7", "aug", "minmaj7", "5",
    ];

    /// A root's name: as `like`'s root when it is the same note ("Db" stays "Db"), else as guitar players write it.
    pub fn root_name(root: i32, like: &str) -> String {
        let root = root.rem_euclid(12);
        let like_root = like.split([':', '/']).next().unwrap_or("");
        if chords::pitch(like_root) == Some(root) {
            return like_root.to_owned();
        }
        ROOT_NAMES[root as usize].to_owned()
    }

    /// The Harte chord for a root, a quality, and a bass (semitones above the root, 0 for none),
    /// its root spelled like `like`'s.
    pub fn harte(root: i32, quality: &str, bass: i32, like: &str) -> String {
        let mut harte = format!("{}:{quality}", Self::root_name(root, like));
        let bass = bass.rem_euclid(12);
        if bass != 0 {
            harte.push('/');
            harte.push_str(chords::BASS_DEGREES[bass as usize]);
        }
        harte
    }

    /// A quality's suffix as the chord names show it: "" for major, "m7" for "min7".
    pub fn suffix(quality: &str) -> &'static str {
        chords::quality_suffix(quality).unwrap_or("")
    }

    /// The name of a note (0 = C), with sharps or flats.
    pub fn note_name(pitch: i32, flats: bool) -> &'static str {
        let names = if flats { &chords::FLATS } else { &chords::SHARPS };
        names[pitch.rem_euclid(12) as usize]
    }

    /// The chords that start with what was typed, as Harte chords: "Am" gives Am, Am7,
    /// Am6…, "F#" every F♯ chord, "D/F#" that one chord. The chord read whole comes first.
    pub fn search(query: &str) -> Vec<String> {
        let text = query.trim().replace('♯', "#").replace('♭', "b");
        let mut chars = text.chars();
        let Some(letter) = chars.next().and_then(|c| c.to_uppercase().next()) else { return Vec::new() };
        if !"ABCDEFG".contains(letter) {
            return Vec::new();
        }
        let mut root = letter.to_string();
        let mut rest = chars.as_str();
        if let Some(accidental) = rest.chars().next().filter(|c| *c == '#' || *c == 'b') {
            root.push(accidental);
            rest = &rest[1..];
        }
        let mut results: Vec<String> = Vec::new();
        if let Some(whole) = ChordRules::harte(&text) {
            results.push(whole);
        }
        if rest.contains('/') {
            return results;
        }
        let typed = rest.to_lowercase();
        for quality in Self::QUALITIES {
            let suffix = Self::suffix(quality).replace('♭', "b").replace('♯', "#").to_lowercase();
            if suffix.starts_with(&typed) {
                let harte = format!("{root}:{quality}");
                if !results.iter().any(|found| same_chord(found, &harte)) {
                    results.push(harte);
                }
            }
        }
        results
    }
}

/// The clicks of the position editor.
pub struct GuitarChordEditor;

impl GuitarChordEditor {
    /// The highest first fret a diagram can start at.
    pub const HIGHEST_FIRST_FRET: i32 = 15;

    /// A new position: every string open, at the nut.
    pub fn blank() -> GuitarChord {
        GuitarChord { first_fret: 1, frets: [0; 6], fingers: [0; 6], barres: Vec::new() }
    }

    /// A click on a string at a row of the diagram (1 to `GuitarChord::FRETS_SHOWN`): a dot
    /// there, then each click a finger, 1 to 4, then the string open again. With `barre`
    /// (the editor's checkbox), the dots of one row are held by one finger (`with_barre`),
    /// numbered together.
    pub fn tap(shape: &GuitarChord, string: usize, row: i32, barre: bool) -> GuitarChord {
        let mut shape = shape.clone();
        if string >= 6 || !(1..=GuitarChord::FRETS_SHOWN).contains(&row) {
            return shape;
        }
        let held = if barre { Self::barre(&shape) } else { None };
        if shape.frets[string] != row {
            shape.frets[string] = row;
            shape.fingers[string] = 0;
        } else if let Some((_, first, last)) = held.filter(|(barre_row, ..)| *barre_row == row) {
            let inside = string > first && string < last;
            if shape.fingers[string] < 4 || inside {
                let finger = shape.fingers[string] % 4 + 1;
                for other in (first..=last).filter(|&other| shape.frets[other] == row).collect::<Vec<_>>() {
                    shape.fingers[other] = finger;
                }
            } else {
                shape.frets[string] = 0;
                shape.fingers[string] = 0;
            }
        } else {
            let mut finger = shape.fingers[string] + 1;
            // Not the barre's finger: it holds the barre.
            if held.is_some_and(|(_, first, _)| shape.fingers[first] == finger) {
                finger += 1;
            }
            if finger <= 4 {
                shape.fingers[string] = finger;
            } else {
                shape.frets[string] = 0;
                shape.fingers[string] = 0;
            }
        }
        Self::set_barre(&shape, barre)
    }

    /// A click over the nut: an open string is muted, any other one is open. Under a
    /// barre no string is open: it is held by the barre, or muted.
    pub fn tap_nut(shape: &GuitarChord, string: usize, barre: bool) -> GuitarChord {
        let mut shape = shape.clone();
        if string >= 6 {
            return shape;
        }
        let held = if barre { Self::barre(&shape) } else { None };
        let inside =
            held.is_some_and(|(row, first, last)| shape.frets[string] == row && string > first && string < last);
        shape.frets[string] = if shape.frets[string] == 0 || inside { -1 } else { 0 };
        shape.fingers[string] = 0;
        Self::set_barre(&shape, barre)
    }

    /// The Barre checkbox: on, the dots of one row become a barre (`with_barre`); off, they
    /// are dots again, without the finger they shared.
    pub fn set_barre(shape: &GuitarChord, on: bool) -> GuitarChord {
        let mut shape = shape.clone();
        if on {
            return Self::with_barre(shape);
        }
        for string in 0..6 {
            if shape.barres.contains(&shape.frets[string]) {
                shape.fingers[string] = 0;
            }
        }
        shape.barres.clear();
        shape
    }

    /// The row a barre goes on, with its first and last strings: the lowest one with two dots
    /// or more, but rather not one whose dots were each given their own finger. `None` without
    /// two dots on a row.
    fn barre(shape: &GuitarChord) -> Option<(i32, usize, usize)> {
        let rows: Vec<_> = (1..=GuitarChord::FRETS_SHOWN)
            .filter_map(|row| shape.barre_strings(row).map(|strings| (row, *strings.start(), *strings.end())))
            .collect();
        let free = rows.iter().find(|(row, ..)| {
            let mut fingers: Vec<i32> =
                (0..6).filter(|&string| shape.frets[string] == *row).map(|string| shape.fingers[string]).collect();
            let count = fingers.len();
            fingers.sort_unstable();
            fingers.dedup();
            fingers.contains(&0) || fingers.len() < count
        });
        free.or(rows.first()).copied()
    }

    /// The shape with the dots of its barre's row held by one finger, the index unless they
    /// have another, the open strings between them too. Another row where one other finger
    /// holds two strings or more is a barre too. Without two dots on a row, no barre yet.
    fn with_barre(mut shape: GuitarChord) -> GuitarChord {
        shape.barres.clear();
        let Some((row, first, last)) = Self::barre(&shape) else { return shape };
        let finger = (first..=last)
            .find(|&string| shape.frets[string] == row && shape.fingers[string] > 0)
            .map_or(1, |string| shape.fingers[string]);
        for string in 0..6 {
            if (first..=last).contains(&string) && shape.frets[string] == 0 {
                shape.frets[string] = row;
            }
            if shape.frets[string] == row {
                shape.fingers[string] = finger;
            } else if shape.fingers[string] == finger {
                shape.fingers[string] = 0;
            }
        }
        for row in 1..=GuitarChord::FRETS_SHOWN {
            let held = |finger: i32| {
                (0..6).filter(|&string| shape.frets[string] == row && shape.fingers[string] == finger).count()
            };
            if (1..=4).any(|finger| held(finger) >= 2) {
                shape.barres.push(row);
            }
        }
        shape
    }

    /// The diagram starts a fret higher or lower; the dots stay on their rows.
    pub fn move_first_fret(shape: &GuitarChord, by: i32) -> GuitarChord {
        let mut shape = shape.clone();
        shape.first_fret = (shape.first_fret + by).clamp(1, Self::HIGHEST_FIRST_FRET);
        shape
    }

    /// The notes it sounds, low to high: "C E G C E".
    pub fn note_names(shape: &GuitarChord, flats: bool) -> Vec<&'static str> {
        shape.notes().into_iter().map(|note| ChordPicker::note_name(note, flats)).collect()
    }

    /// True when the position has something to play: two strings sounding or more.
    pub fn is_playable(shape: &GuitarChord) -> bool {
        shape.frets.iter().filter(|&&fret| fret >= 0).count() >= 2
    }
}

/// A chord of the song changed from its diagram.
pub struct ChordEdit;

impl ChordEdit {
    fn at(span: &ChordSpan, start: f64) -> bool {
        (span.start - start).abs() < 1e-6
    }

    /// How many chords of the song are the same chord as the one starting at `start`, it included.
    pub fn count_same(spans: &[ChordSpan], start: f64) -> usize {
        let Some(target) = spans.iter().find(|span| Self::at(span, start)) else { return 0 };
        spans.iter().filter(|span| same_chord(&span.chord, &target.chord)).count()
    }

    /// The chords with the one starting at `start` changed to `chord`; with `everywhere`,
    /// every one that is the same chord too.
    pub fn replace(spans: &[ChordSpan], start: f64, chord: &str, everywhere: bool) -> Vec<ChordSpan> {
        let Some(target) = spans.iter().find(|span| Self::at(span, start)).map(|span| span.chord.clone()) else {
            return spans.to_vec();
        };
        spans
            .iter()
            .map(|span| {
                let change = Self::at(span, start) || (everywhere && same_chord(&span.chord, &target));
                if change { ChordSpan::new(span.start, span.end, chord) } else { span.clone() }
            })
            .collect()
    }

    /// The chords with `chord` from `at` (a beat of the chord grid where no chord starts): the chord playing
    /// there stops at `at`, and the new one plays until it would have ended. Where no chord plays, it lasts
    /// until the next one, or `length` at the end.
    pub fn insert(spans: &[ChordSpan], at: f64, chord: &str, length: f64) -> Vec<ChordSpan> {
        if let Some(found) = spans.iter().find(|span| Self::at(span, at)) {
            return Self::replace(spans, found.start, chord, false);
        }
        let mut result: Vec<ChordSpan> = Vec::with_capacity(spans.len() + 1);
        let mut placed = false;
        for span in spans {
            if !placed && span.start < at && at < span.end {
                result.push(ChordSpan::new(span.start, at, &span.chord));
                result.push(ChordSpan::new(at, span.end, chord));
                placed = true;
                continue;
            }
            if !placed && span.start > at {
                result.push(ChordSpan::new(at, span.start, chord));
                placed = true;
            }
            result.push(span.clone());
        }
        if !placed {
            result.push(ChordSpan::new(at, at + length.max(0.001), chord));
        }
        result
    }

    /// The chords without the one starting at `start`: the chord before it plays on in its place, or, first or
    /// after a gap, no chord ("N").
    pub fn remove(spans: &[ChordSpan], start: f64) -> Vec<ChordSpan> {
        let Some(index) = spans.iter().position(|span| Self::at(span, start)) else { return spans.to_vec() };
        let mut result = spans.to_vec();
        let end = result[index].end;
        match index.checked_sub(1) {
            Some(before) if (result[before].end - start).abs() < 0.05 => {
                result[before].end = end;
                result.remove(index);
            }
            _ => result[index].chord = "N".to_string(),
        }
        result
    }
}
