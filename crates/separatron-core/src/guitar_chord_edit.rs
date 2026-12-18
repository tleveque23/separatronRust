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

    /// The position a diagram shows for a chord: the one chosen in the song, else the first one.
    pub fn shape(&self, harte: &str, song: &SongGuitarChords) -> Option<GuitarChord> {
        song.chosen(harte).cloned().or_else(|| self.positions(harte).into_iter().next().map(|position| position.shape))
    }

    /// Saves a position made in the editor: a new one, or `edited` changed. A database
    /// position changed becomes a correction, shown in its place in every song.
    /// A position the chord already has, or one left as it was, changes nothing.
    pub fn save_position(&mut self, harte: &str, shape: GuitarChord, edited: Option<&GuitarPosition>) {
        let known = self
            .positions(harte)
            .iter()
            .any(|p| p.shape.same_position(&shape) && edited.is_none_or(|e| !e.shape.same_position(&p.shape)));
        let unchanged = edited.is_some_and(|e| e.shape == shape);
        if known || unchanged {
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
    /// there, then each click a finger, 1 to 4, then the string open again.
    pub fn tap(shape: &GuitarChord, string: usize, row: i32) -> GuitarChord {
        let mut shape = shape.clone();
        if string >= 6 || !(1..=GuitarChord::FRETS_SHOWN).contains(&row) {
            return shape;
        }
        if shape.frets[string] == row {
            if shape.fingers[string] < 4 {
                shape.fingers[string] += 1;
            } else {
                shape.frets[string] = 0;
                shape.fingers[string] = 0;
            }
        } else {
            shape.frets[string] = row;
            shape.fingers[string] = 0;
        }
        shape.barres = Self::barres(&shape);
        shape
    }

    /// A click over the nut: an open string is muted, any other one is open.
    pub fn tap_nut(shape: &GuitarChord, string: usize) -> GuitarChord {
        let mut shape = shape.clone();
        if string >= 6 {
            return shape;
        }
        shape.frets[string] = if shape.frets[string] == 0 { -1 } else { 0 };
        shape.fingers[string] = 0;
        shape.barres = Self::barres(&shape);
        shape
    }

    /// The diagram starts a fret higher or lower; the dots stay on their rows.
    pub fn move_first_fret(shape: &GuitarChord, by: i32) -> GuitarChord {
        let mut shape = shape.clone();
        shape.first_fret = (shape.first_fret + by).clamp(1, Self::HIGHEST_FIRST_FRET);
        shape
    }

    /// The rows where one finger holds two strings or more: a barre.
    pub fn barres(shape: &GuitarChord) -> Vec<i32> {
        let mut barres = Vec::new();
        for row in 1..=GuitarChord::FRETS_SHOWN {
            let held = |finger: i32| {
                (0..6).filter(|&string| shape.frets[string] == row && shape.fingers[string] == finger).count()
            };
            if (1..=4).any(|finger| held(finger) >= 2) {
                barres.push(row);
            }
        }
        barres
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
}
