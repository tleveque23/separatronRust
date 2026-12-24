use crate::stem_kind::StemKind;
use crate::timeline::TimelineWindow;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

/// One chord of a song, from `start` to `end` in seconds. `chord` is in
/// Harte notation as the chord model writes it: "C:maj", "A:min7", "G:maj/3",
/// or "N" when no chord plays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChordSpan {
    pub start: f64,
    pub end: f64,
    pub chord: String,
}

impl ChordSpan {
    pub fn new(start: f64, end: f64, chord: impl Into<String>) -> Self {
        Self { start, end, chord: chord.into() }
    }

    /// The chord as musicians write it ("Am7", "G/B"), `None` when no chord plays.
    pub fn name(&self) -> Option<String> {
        ChordRules::display(&self.chord)
    }
}

/// Reading, cleaning, and finding the chords of a song.
pub struct ChordRules;

pub(crate) const SHARPS: [&str; 12] = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"];
pub(crate) const FLATS: [&str; 12] = ["C", "D♭", "D", "E♭", "E", "F", "G♭", "G", "A♭", "A", "B♭", "B"];
const SHARP_ROOTS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const FLAT_ROOTS: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
/// Keys written with flats, by their tonic: F, B♭, E♭, A♭, D♭ major; D, G, C, F, B♭ minor.
pub(crate) const FLAT_MAJORS: [i32; 5] = [1, 3, 5, 8, 10];
pub(crate) const FLAT_MINORS: [i32; 5] = [0, 2, 5, 7, 10];
const QUALITIES: [(&str, &str); 21] = [
    ("maj", ""),
    ("min", "m"),
    ("7", "7"),
    ("maj7", "maj7"),
    ("min7", "m7"),
    ("dim", "dim"),
    ("aug", "aug"),
    ("dim7", "dim7"),
    ("hdim7", "m7♭5"),
    ("minmaj7", "m(maj7)"),
    ("maj6", "6"),
    ("min6", "m6"),
    ("9", "9"),
    ("maj9", "maj9"),
    ("min9", "m9"),
    ("11", "11"),
    ("13", "13"),
    ("sus2", "sus2"),
    ("sus4", "sus4"),
    ("1", ""),
    ("5", "5"),
];
/// Degrees for the bass, by semitones above the root.
pub(crate) const BASS_DEGREES: [&str; 12] = ["1", "b2", "2", "b3", "3", "4", "b5", "5", "b6", "6", "b7", "7"];

fn natural(letter: char) -> Option<i32> {
    match letter {
        'C' => Some(0),
        'D' => Some(2),
        'E' => Some(4),
        'F' => Some(5),
        'G' => Some(7),
        'A' => Some(9),
        'B' => Some(11),
        _ => None,
    }
}

fn degree(number: i32) -> Option<i32> {
    match number {
        1 => Some(0),
        2 | 9 => Some(2),
        3 => Some(4),
        4 | 11 => Some(5),
        5 => Some(7),
        6 | 13 => Some(9),
        7 => Some(11),
        _ => None,
    }
}

pub(crate) fn quality_suffix(quality: &str) -> Option<&'static str> {
    QUALITIES.iter().find(|(name, _)| *name == quality).map(|(_, suffix)| *suffix)
}

/// Suffixes as people type them, to Harte qualities. Display's own names, and common spellings.
static TYPED_QUALITIES: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| {
    let mut table: HashMap<String, &'static str> = HashMap::from([(String::new(), "maj")]);
    for (quality, suffix) in QUALITIES {
        if quality != "1" && quality != "maj" {
            table.insert(suffix.replace('♭', "b"), quality);
        }
    }
    let spellings = [
        ("M", "maj"),
        ("maj", "maj"),
        ("min", "min"),
        ("mi", "min"),
        ("-", "min"),
        ("M7", "maj7"),
        ("Δ", "maj7"),
        ("Δ7", "maj7"),
        ("min7", "min7"),
        ("-7", "min7"),
        ("ø", "hdim7"),
        ("ø7", "hdim7"),
        ("m7-5", "hdim7"),
        ("°", "dim"),
        ("o", "dim"),
        ("°7", "dim7"),
        ("o7", "dim7"),
        ("+", "aug"),
        ("mmaj7", "minmaj7"),
        ("mM7", "minmaj7"),
        ("sus", "sus4"),
        ("min6", "min6"),
        ("m9", "min9"),
        ("M9", "maj9"),
    ];
    for (typed, quality) in spellings {
        table.entry(typed.to_owned()).or_insert(quality);
    }
    table
});

fn split_once_char(text: &str, separator: char) -> (&str, Option<&str>) {
    match text.split_once(separator) {
        Some((head, tail)) => (head, Some(tail)),
        None => (text, None),
    }
}

fn accidental_shift(text: &str) -> i32 {
    text.chars()
        .map(|c| {
            if c == '#' {
                1
            } else if c == 'b' {
                -1
            } else {
                0
            }
        })
        .sum()
}

/// 0...11 for "C", "F#", "Bb".
pub(crate) fn pitch(root: &str) -> Option<i32> {
    let mut chars = root.chars();
    let base = natural(chars.next()?)?;
    Some((base + accidental_shift(chars.as_str())).rem_euclid(12))
}

/// Semitones above the root for a degree: "3" → 4, "b7" → 10.
fn semitones(degree_text: &str) -> Option<i32> {
    let digits: String = degree_text.chars().filter(char::is_ascii_digit).collect();
    let base = degree(digits.parse().ok()?)?;
    Some((base + accidental_shift(degree_text)).rem_euclid(12))
}

impl ChordRules {
    /// Chords shorter than this are folded into the one before (or after).
    pub const SHORTEST: f64 = 0.3;

    /// Tracks the chords are found in: everything but vocals and drums.
    /// The bass helps with roots and inversions; drums and vocals only add noise.
    pub fn harmonic_kinds(kinds: &[StemKind]) -> Vec<StemKind> {
        kinds
            .iter()
            .copied()
            .filter(|kind| {
                !matches!(kind, StemKind::Vocals | StemKind::LeadVocals | StemKind::BackingVocals | StemKind::Drums)
                    && !kind.is_drum_part()
            })
            .collect()
    }

    // Names

    /// "C:maj" → "C", "A:min7" → "Am7", "Bb:maj/3" → "B♭/D", "N" → `None`.
    pub fn display(harte: &str) -> Option<String> {
        let text = harte.trim_matches([' ', '\t']);
        if text.is_empty() || text == "N" || text == "X" {
            return None;
        }
        let (main, bass) = split_once_char(text, '/');
        let (root_text, quality_text) = split_once_char(main, ':');
        let Some(root) = pitch(root_text) else { return Some(text.to_owned()) };
        let names = if root_text.contains('b') || root_text == "F" { &FLATS } else { &SHARPS };
        let quality = quality_text.unwrap_or("maj");
        let suffix = quality_suffix(quality).unwrap_or(quality);
        let mut name = format!("{}{}", names[root as usize], suffix);
        if let Some(interval) = bass.and_then(semitones)
            && interval != 0
        {
            name.push('/');
            name.push_str(names[((root + interval) % 12) as usize]);
        }
        Some(name)
    }

    /// A chord as people write it, in Harte notation: "Am7" → "A:min7",
    /// "G/B" → "G:maj/3", "B♭" → "Bb:maj". `None` when it can't be read.
    pub fn harte(typed: &str) -> Option<String> {
        let text = typed.trim_matches([' ', '\t']).replace('♯', "#").replace('♭', "b");
        let (main, bass_text) = split_once_char(&text, '/');
        let mut chars = main.chars();
        let letter = chars.next()?.to_uppercase().next()?;
        natural(letter)?;
        let mut root = letter.to_string();
        let mut rest = chars.as_str();
        while let Some(accidental) = rest.chars().next() {
            if !(accidental == '#' || accidental == 'b') || root.chars().count() >= 3 {
                break;
            }
            root.push(accidental);
            rest = &rest[accidental.len_utf8()..];
        }
        let quality = *TYPED_QUALITIES.get(rest)?;
        let root_pitch = pitch(&root)?;
        let mut harte = format!("{root}:{quality}");
        if let Some(bass_text) = bass_text {
            let mut chars = bass_text.chars();
            let bass_letter = chars.next()?.to_uppercase().next()?;
            natural(bass_letter)?;
            let accidentals = chars.as_str();
            if !accidentals.chars().all(|c| c == '#' || c == 'b') {
                return None;
            }
            let bass_pitch = pitch(&format!("{bass_letter}{accidentals}"))?;
            let interval = (bass_pitch - root_pitch).rem_euclid(12);
            if interval != 0 {
                harte.push('/');
                harte.push_str(BASS_DEGREES[interval as usize]);
            }
        }
        Some(harte)
    }

    /// The root (0...11), the Harte quality, and the bass in semitones above the root (0 without one):
    /// "G:maj/3" → (7, "maj", 4). `None` for "N", "X", and what can't be read.
    pub fn parts(harte: &str) -> Option<(i32, &str, i32)> {
        let text = harte.trim_matches([' ', '\t']);
        if text.is_empty() || text == "N" || text == "X" {
            return None;
        }
        let (main, bass) = split_once_char(text, '/');
        let (root_text, quality) = split_once_char(main, ':');
        let root = pitch(root_text)?;
        Some((root, quality.unwrap_or("maj"), bass.and_then(semitones).unwrap_or(0)))
    }

    // Cleaning

    /// In order, no flicker: chords shorter than `shortest` join their
    /// neighbor, and the same chord twice in a row becomes one.
    pub fn clean(spans: &[ChordSpan], shortest: f64) -> Vec<ChordSpan> {
        let mut sorted: Vec<ChordSpan> = spans.iter().filter(|span| span.end > span.start).cloned().collect();
        sorted.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut kept: Vec<ChordSpan> = Vec::new();
        let mut carry: Option<f64> = None;
        for mut span in sorted {
            if let Some(start) = carry.take() {
                span.start = start;
            }
            if span.end - span.start < shortest {
                match kept.last_mut() {
                    None => carry = Some(span.start),
                    Some(last) => last.end = span.end,
                }
                continue;
            }
            kept.push(span);
        }
        if let (Some(start), Some(last)) = (carry, kept.last_mut()) {
            last.end = last.end.max(start);
        }
        let mut merged: Vec<ChordSpan> = Vec::new();
        for span in kept {
            match merged.last_mut() {
                Some(last) if last.name() == span.name() => last.end = span.end,
                _ => merged.push(span),
            }
        }
        merged
    }

    // Finding

    /// Index of the chord playing at `time`, `None` in a gap or outside the song.
    pub fn index_at(time: f64, spans: &[ChordSpan]) -> Option<usize> {
        let (mut low, mut high) = (0i64, spans.len() as i64 - 1);
        while low <= high {
            let middle = (low + high) / 2;
            let span = &spans[middle as usize];
            if time < span.start {
                high = middle - 1;
            } else if time >= span.end {
                low = middle + 1;
            } else {
                return Some(middle as usize);
            }
        }
        None
    }

    /// The next real chord (not "N") that starts after `time`.
    pub fn next_after(time: f64, spans: &[ChordSpan]) -> Option<&ChordSpan> {
        spans.iter().find(|span| span.start > time && span.name().is_some())
    }

    // Capo

    /// The frets a capo can go on: 0 is no capo. Below 0, a guitar tuned that many semitones lower, so the
    /// shapes are higher than the chords as they sound.
    pub const CAPO_FRETS: std::ops::RangeInclusive<i32> = -4..=11;

    /// The chord `semitones` higher (lower when negative), its root spelled
    /// with flats or sharps. The bass is a degree, so it follows. "N", "X",
    /// and what can't be read stay as they are, and so does every chord at 0.
    pub fn transpose(harte: &str, semitones: i32, flats: bool) -> String {
        let text = harte.trim_matches([' ', '\t']);
        if semitones % 12 == 0 || text.is_empty() || text == "N" || text == "X" {
            return harte.to_owned();
        }
        let split = text.find([':', '/']).unwrap_or(text.len());
        let (root_text, rest) = text.split_at(split);
        let Some(root) = pitch(root_text) else { return harte.to_owned() };
        let shifted = (root + semitones).rem_euclid(12) as usize;
        let names = if flats { &FLAT_ROOTS } else { &SHARP_ROOTS };
        format!("{}{rest}", names[shifted])
    }

    /// The key of the song as the chord that plays longest in all: its root
    /// (0...11) and whether it is minor. `None` without a chord.
    pub fn key(spans: &[ChordSpan]) -> Option<(i32, bool)> {
        let mut time: HashMap<i32, f64> = HashMap::new();
        let mut order: Vec<i32> = Vec::new();
        for span in spans.iter().filter(|span| span.name().is_some()) {
            let text = span.chord.trim_matches([' ', '\t']);
            let (main, _) = split_once_char(text, '/');
            let (root_text, quality) = split_once_char(main, ':');
            let Some(root) = pitch(root_text) else { continue };
            let minor = quality.is_some_and(|quality| quality.starts_with("min"));
            let id = root * 2 + i32::from(minor);
            if !time.contains_key(&id) {
                order.push(id);
            }
            *time.entry(id).or_insert(0.0) += span.end - span.start;
        }
        // The first one heard wins a tie.
        let mut best: Option<i32> = None;
        for id in order {
            if best.is_none_or(|best| time[&id] > time[&best]) {
                best = Some(id);
            }
        }
        best.map(|best| (best / 2, best % 2 == 1))
    }

    /// True when the key of `spans`, moved by `semitones`, is written with flats.
    pub fn uses_flats(spans: &[ChordSpan], semitones: i32) -> bool {
        let Some((root, minor)) = Self::key(spans) else { return false };
        let tonic = (root + semitones).rem_euclid(12);
        if minor { FLAT_MINORS.contains(&tonic) } else { FLAT_MAJORS.contains(&tonic) }
    }

    /// The chords as played with a capo on `capo`: each one `capo` semitones
    /// lower (higher below 0), spelled in the key they make. With no capo, as they are.
    /// With the song in another key (`KeyRules`), give the capo less the key.
    pub fn shapes(spans: &[ChordSpan], capo: i32) -> Vec<ChordSpan> {
        if capo % 12 == 0 {
            return spans.to_vec();
        }
        let flats = Self::uses_flats(spans, -capo);
        spans
            .iter()
            .map(|span| ChordSpan::new(span.start, span.end, Self::transpose(&span.chord, -capo, flats)))
            .collect()
    }

    // File

    pub fn load(path: &Path) -> Option<Vec<ChordSpan>> {
        let data = std::fs::read(path).ok()?;
        serde_json::from_slice(&data).ok()
    }

    pub fn save(spans: &[ChordSpan], path: &Path) -> std::io::Result<()> {
        let data = serde_json::to_vec(spans).map_err(std::io::Error::other)?;
        crate::library::write_atomically(path, &data)
    }
}

/// Where the chord boxes go across the lane. Lined up with the waveforms
/// when the view is zoomed in enough to read every chord; otherwise its own,
/// readable scale that scrolls with the playhead, a quarter in from the left.
/// On its own scale, a chord too short for its name is widened to fit it.
#[derive(Debug, Clone, PartialEq)]
pub struct ChordScale {
    /// Points per second, outside the widened chords.
    pub points_per_second: f64,
    /// True when the boxes line up with the waveforms above.
    pub follows_timeline: bool,
    /// Times and where they are, in order: linear between two, and at
    /// `points_per_second` before the first and after the last.
    times: Vec<f64>,
    xs: Vec<f64>,
}

/// What a `ChordScale` is built from.
#[derive(Debug, Clone)]
pub struct ChordScaleInput<'a> {
    pub spans: &'a [ChordSpan],
    pub window: TimelineWindow,
    pub duration: f64,
    pub position: f64,
    pub width: f64,
    /// A typical chord gets at least this many points.
    pub minimum_box: f64,
    /// `label_widths[i]`: the points chord i needs to show its name.
    pub label_widths: &'a [f64],
    /// With `false`, always its own scale (a lane wider than the waveforms).
    pub allows_timeline: bool,
}

impl<'a> ChordScaleInput<'a> {
    pub fn new(spans: &'a [ChordSpan], window: TimelineWindow, duration: f64, position: f64, width: f64) -> Self {
        Self { spans, window, duration, position, width, minimum_box: 44.0, label_widths: &[], allows_timeline: true }
    }
}

impl ChordScale {
    pub fn new(input: ChordScaleInput<'_>) -> Self {
        let ChordScaleInput { spans, window, duration, position, width, minimum_box, label_widths, allows_timeline } =
            input;
        let visible = window.length(duration);
        let timeline = if visible > 0.0 && width > 0.0 { width / visible } else { 0.0 };
        let mut lengths: Vec<f64> =
            spans.iter().filter(|span| span.name().is_some()).map(|span| span.end - span.start).collect();
        lengths.sort_by(f64::total_cmp);
        let typical = if lengths.is_empty() { 2.0 } else { lengths[lengths.len() / 2].max(0.5) };
        let readable = minimum_box / typical;
        let needed = |index: usize| -> f64 {
            if spans[index].name().is_some() && index < label_widths.len() { label_widths[index] } else { 0.0 }
        };
        let every_name_fits = (0..spans.len()).all(|i| (spans[i].end - spans[i].start) * timeline >= needed(i));
        if allows_timeline && timeline >= readable && every_name_fits {
            return Self {
                points_per_second: timeline,
                follows_timeline: true,
                times: vec![window.start()],
                xs: vec![0.0],
            };
        }
        let mut times: Vec<f64> = Vec::new();
        let mut xs: Vec<f64> = Vec::new();
        for (index, span) in spans.iter().enumerate() {
            let start = span.start.max(times.last().copied().unwrap_or(span.start));
            if !(span.end > start) {
                continue;
            }
            match (times.last().copied(), xs.last().copied()) {
                (Some(last), Some(x)) => {
                    if start > last {
                        times.push(start);
                        xs.push(x + (start - last) * readable);
                    }
                }
                _ => {
                    times.push(start);
                    xs.push(0.0);
                }
            }
            times.push(span.end);
            xs.push(xs.last().copied().unwrap_or(0.0) + ((span.end - start) * readable).max(needed(index)));
        }
        if times.is_empty() {
            times = vec![position];
            xs = vec![0.0];
        }
        let mut scale = Self { points_per_second: readable, follows_timeline: false, times, xs };
        // The playhead a quarter in from the left.
        let shift = width / 4.0 - scale.x(position);
        for x in &mut scale.xs {
            *x += shift;
        }
        scale
    }

    pub fn x(&self, time: f64) -> f64 {
        if !time.is_finite() {
            return 0.0;
        }
        let (Some(&first), Some(&last), Some(&first_x), Some(&last_x)) =
            (self.times.first(), self.times.last(), self.xs.first(), self.xs.last())
        else {
            return 0.0;
        };
        if time <= first {
            return first_x + (time - first) * self.points_per_second;
        }
        if time >= last {
            return last_x + (time - last) * self.points_per_second;
        }
        if self.times.len() < 2 {
            return first_x;
        }
        let pos = self.times.partition_point(|t| *t <= time);
        let index = pos.saturating_sub(1).min(self.times.len() - 2);
        let span = self.times[index + 1] - self.times[index];
        let share = if span > 0.0 { (time - self.times[index]) / span } else { 0.0 };
        self.xs[index] + share * (self.xs[index + 1] - self.xs[index])
    }

    pub fn time_at_x(&self, x: f64) -> f64 {
        let speed = self.points_per_second.max(0.0001);
        if !x.is_finite() {
            return 0.0;
        }
        let (Some(&first), Some(&last), Some(&first_x), Some(&last_x)) =
            (self.times.first(), self.times.last(), self.xs.first(), self.xs.last())
        else {
            return x / speed;
        };
        if x <= first_x {
            return first + (x - first_x) / speed;
        }
        if x >= last_x {
            return last + (x - last_x) / speed;
        }
        if self.xs.len() < 2 {
            return first;
        }
        let pos = self.xs.partition_point(|value| *value <= x);
        let index = pos.saturating_sub(1).min(self.xs.len() - 2);
        let span = self.xs[index + 1] - self.xs[index];
        let share = if span > 0.0 { (x - self.xs[index]) / span } else { 0.0 };
        self.times[index] + share * (self.times[index + 1] - self.times[index])
    }
}

/// What the app sends to `separatron_chords.py` (as JSON on stdin).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChordJob {
    /// Audio files mixed together before the chords are found.
    pub inputs: Vec<String>,
    /// Where the chords are written, as `[ChordSpan]` JSON.
    pub output: String,
}

impl ChordJob {
    pub fn new(inputs: &[impl AsRef<Path>], output: &Path) -> Self {
        Self {
            inputs: inputs.iter().map(|path| path.as_ref().to_string_lossy().into_owned()).collect(),
            output: output.to_string_lossy().into_owned(),
        }
    }
}
