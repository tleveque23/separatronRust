//! The song in another key: how far it is moved, in semitones, and what its key is called. The sound is
//! moved as it plays, the drums excepted (`StemKind::keeps_pitch`); chords.json keeps the chords as recorded,
//! and they are shown moved: chord shown = chord recorded + key - capo. Port of the Swift app's `KeyRules`.

use crate::chords::{ChordRules, ChordSpan, FLAT_MAJORS, FLAT_MINORS};
use crate::stem_kind::StemKind;
use std::ops::RangeInclusive;

/// How well each chord fits a key, by its semitones over the tonic; any other chord counts against it.
fn fit(minor_key: bool, minor_chord: bool, degree: i32) -> f64 {
    match (minor_key, minor_chord, degree) {
        (false, false, 0) | (true, true, 0) => 3.0,
        (false, false, 5 | 7) | (true, false, 7) | (true, true, 5) => 2.0,
        (false, true, 2 | 9) | (true, false, 3 | 8 | 10) | (true, true, 7) => 1.5,
        (false, true, 4) => 1.0,
        (false, false, 10) => 0.5,
        _ => -1.0,
    }
}

pub struct KeyRules;

impl KeyRules {
    /// Half an octave each way: every key.
    pub const RANGE: RangeInclusive<i32> = -6..=6;

    pub fn clamped(semitones: i32) -> i32 {
        semitones.clamp(*Self::RANGE.start(), *Self::RANGE.end())
    }

    /// How far a track is moved with the song in another key: not at all when it keeps its pitch.
    pub fn shift_of(kind: StemKind, semitones: i32) -> i32 {
        if kind.keeps_pitch() { 0 } else { semitones }
    }

    /// "+2", "-3", "0".
    pub fn label(semitones: i32) -> String {
        if semitones > 0 { format!("+{semitones}") } else { semitones.to_string() }
    }

    /// The song's key, guessed from how long each chord plays and how well it fits; the last chord counts
    /// a little more: its root (0...11) and whether it is minor. `None` without a chord.
    pub fn key(spans: &[ChordSpan]) -> Option<(i32, bool)> {
        let chords: Vec<(i32, bool, f64)> = spans
            .iter()
            .filter(|span| span.name().is_some())
            .filter_map(|span| {
                let (root, quality, _) = ChordRules::parts(&span.chord)?;
                Some((root, quality.starts_with("min"), span.end - span.start))
            })
            .collect();
        let last = chords.last()?;
        let total: f64 = chords.iter().map(|chord| chord.2).sum();
        let mut best = (0, false);
        let mut best_score = f64::NEG_INFINITY;
        for minor in [false, true] {
            for root in 0..12 {
                let mut score: f64 =
                    chords.iter().map(|chord| chord.2 * fit(minor, chord.1, (chord.0 - root).rem_euclid(12))).sum();
                if (last.0, last.1) == (root, minor) {
                    score += total * 0.3;
                }
                if score > best_score {
                    (best, best_score) = ((root, minor), score);
                }
            }
        }
        Some(best)
    }

    /// The name of a key moved by `semitones`, as a chord: "A", "F♯m".
    pub fn name(key: (i32, bool), semitones: i32) -> String {
        let (root, minor) = key;
        let tonic = (root + semitones).rem_euclid(12);
        let flats = if minor { FLAT_MINORS.contains(&tonic) } else { FLAT_MAJORS.contains(&tonic) };
        let chord = ChordRules::transpose(if minor { "C:min" } else { "C:maj" }, tonic, flats);
        ChordRules::display(&chord).unwrap_or(chord)
    }
}
