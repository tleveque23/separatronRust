//! Guitar chord shapes and the row of chord diagrams under the tracks, port
//! of the Swift app's `GuitarChords.swift`.
//!
//! The shapes come from chords-db (MIT, `licenses/chords-db.txt`), in
//! `guitar_chords.txt`, made by the Swift repo's `tools/make_guitar_chords.py`:
//! the two apps read the same table.

use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::chords::{ChordRules, ChordSpan};

/// A chord as a guitar in standard tuning plays it, for its diagram.
/// Strings go from the low E to the high E. In JSON as the Swift app writes it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuitarChord {
    /// The fret of the diagram's first row: 1 at the nut.
    pub first_fret: i32,
    /// One per string: -1 muted, 0 open, 1 the diagram's first row (`first_fret`).
    pub frets: [i32; 6],
    /// One per string: the finger on it (1 index … 4 little), 0 none or not known.
    pub fingers: [i32; 6],
    /// The rows (as `frets`) one finger holds across several strings.
    pub barres: Vec<i32>,
}

impl GuitarChord {
    /// The strings, low E first: E2 A2 D3 G3 B3 E4, as MIDI notes.
    pub const TUNING: [i32; 6] = [40, 45, 50, 55, 59, 64];
    /// The frets a diagram shows.
    pub const FRETS_SHOWN: i32 = 4;

    /// The notes it sounds, low to high, as MIDI notes.
    pub fn notes(&self) -> Vec<i32> {
        self.frets
            .iter()
            .enumerate()
            .filter(|(_, fret)| **fret >= 0)
            .map(|(string, &fret)| Self::TUNING[string] + if fret == 0 { 0 } else { fret + self.first_fret - 1 })
            .collect()
    }

    /// Where a barre goes: the strings it covers, from the first one held at its row to the last.
    pub fn barre_strings(&self, barre: i32) -> Option<RangeInclusive<usize>> {
        let first = self.frets.iter().position(|&fret| fret == barre)?;
        let last = self.frets.iter().rposition(|&fret| fret == barre)?;
        (last > first).then_some(first..=last)
    }

    /// The fret each string is held at from the nut: -1 muted, 0 open.
    pub fn absolute_frets(&self) -> [i32; 6] {
        self.frets.map(|fret| if fret <= 0 { fret } else { fret + self.first_fret - 1 })
    }

    /// The same position: the same strings held at the same frets from the nut, whatever the fingers.
    pub fn same_position(&self, other: &GuitarChord) -> bool {
        self.absolute_frets() == other.absolute_frets()
    }

    /// One line of the table: "3 x13331 012341 1".
    fn parse(first_fret: &str, frets: &str, fingers: &str, barres: &str) -> Option<GuitarChord> {
        let first_fret = first_fret.parse().ok()?;
        let digits = |text: &str| -> [i32; 6] {
            let mut values = [0; 6];
            for (value, c) in values.iter_mut().zip(text.chars()) {
                *value = if c == 'x' { -1 } else { c.to_digit(10).map_or(0, |d| d as i32) };
            }
            values
        };
        let barres =
            if barres == "-" { Vec::new() } else { barres.split(',').filter_map(|b| b.parse().ok()).collect() };
        Some(GuitarChord { first_fret, frets: digits(frets), fingers: digits(fingers), barres })
    }
}

/// The guitar chord for each chord the app shows.
pub struct GuitarChords;

/// Every position of every chord, by "root quality bass", the first one shown first.
static TABLE: LazyLock<HashMap<String, Vec<GuitarChord>>> = LazyLock::new(|| {
    let mut table: HashMap<String, Vec<GuitarChord>> = HashMap::new();
    for line in include_str!("guitar_chords.txt").lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        let [root, quality, bass, first_fret, frets, fingers, barres] = fields[..] else { continue };
        let Some(chord) = GuitarChord::parse(first_fret, frets, fingers, barres) else { continue };
        table.entry(format!("{root} {quality} {bass}")).or_default().push(chord);
    }
    table
});

impl GuitarChords {
    /// The chord for a Harte chord ("G:maj/3"), `None` for "N" or a chord with no shape.
    /// A slash chord with no shape of its own gets the chord's shape, without its bass.
    pub fn chord(harte: &str) -> Option<&'static GuitarChord> {
        Self::positions(harte).first()
    }

    /// Every position of a chord in the table, the one shown first, then the others up the neck.
    /// A slash chord with no position of its own gets the chord's, without its bass.
    pub fn positions(harte: &str) -> &'static [GuitarChord] {
        let Some((root, quality, bass)) = ChordRules::parts(harte) else { return &[] };
        TABLE
            .get(&format!("{root} {quality} {bass}"))
            .or_else(|| TABLE.get(&format!("{root} {quality} 0")))
            .map_or(&[], Vec::as_slice)
    }
}

/// The chord diagrams in a row, the chord playing in the middle and the
/// others fading away on each side. The row slides to the next chord just
/// before it starts, and is on it when it does.
pub struct ChordDiagramStrip;

impl ChordDiagramStrip {
    /// How long the row takes to slide to the next chord, in seconds.
    pub const SLIDE: f64 = 0.25;
    /// The opacity of a diagram by its distance from the middle, in chords.
    pub const OPACITIES: [f64; 4] = [1.0, 0.55, 0.3, 0.15];

    /// The chords to show: those with a name, in order.
    pub fn chords(spans: &[ChordSpan]) -> Vec<ChordSpan> {
        spans.iter().filter(|span| span.name().is_some()).cloned().collect()
    }

    /// Which chord is in the middle at `time`: the one playing, from its very start (where a
    /// click on it goes), or the last one before a gap; between two while the row slides to the next.
    pub fn focus(time: f64, chords: &[ChordSpan]) -> f64 {
        let Some(index) = chords.iter().rposition(|chord| chord.start <= time) else { return 0.0 };
        let Some(next) = chords.get(index + 1).map(|chord| chord.start) else { return index as f64 };
        // A chord shorter than the slide is still in the middle when it starts.
        let slide = Self::SLIDE.min(next - chords[index].start);
        if slide <= 0.0 {
            return index as f64;
        }
        let progress = ((time - (next - slide)) / slide).clamp(0.0, 1.0);
        // Eases in and out.
        index as f64 + progress * progress * (3.0 - 2.0 * progress)
    }

    /// The chord playing at `time`, the one the chord lane lights: from its very start, not
    /// while the row slides to it. The first one before any starts.
    pub fn playing(time: f64, chords: &[ChordSpan]) -> usize {
        chords.iter().rposition(|chord| chord.start <= time).unwrap_or(0)
    }

    /// The opacity of a diagram `distance` chords from the middle: 0 past the last one shown.
    pub fn opacity(distance: f64) -> f64 {
        let distance = distance.abs();
        let index = distance as usize;
        let Some(&here) = Self::OPACITIES.get(index) else { return 0.0 };
        let next = Self::OPACITIES.get(index + 1).copied().unwrap_or(0.0);
        here + (next - here) * (distance - index as f64)
    }

    /// The chords drawn: their index and their offset from the middle, in chords.
    /// `room` is how many diagrams fit on each side of the middle one.
    pub fn visible(focus: f64, count: usize, room: f64) -> Vec<(usize, f64)> {
        if count == 0 {
            return Vec::new();
        }
        let reach = room.min(Self::OPACITIES.len() as f64);
        let first = (focus - reach).floor().max(0.0) as usize;
        let last = ((focus + reach).ceil().max(0.0) as usize).min(count - 1);
        (first..=last)
            .filter_map(|index| {
                let offset = index as f64 - focus;
                (offset.abs() <= reach && Self::opacity(offset) > 0.0).then_some((index, offset))
            })
            .collect()
    }
}
