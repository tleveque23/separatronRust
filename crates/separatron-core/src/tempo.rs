//! The tempo of a song in beats per minute, the beats the metronome clicks on, the part of the song that
//! loops, and the metronome's sounds. Port of `Tempo.swift`.

use crate::mix_rules::MixRules;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// The beats found in a song (`beats.json`): every beat, and the first beat of each bar, in seconds.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BeatsFile {
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
}

/// One click of the metronome: a time in the song, and whether it starts a bar (accented).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    pub time: f64,
    pub is_downbeat: bool,
}

pub struct TempoRules;

impl TempoRules {
    /// The tempos people can set.
    pub const MIN: f64 = 30.0;
    pub const MAX: f64 = 300.0;

    pub fn load(path: &Path) -> Option<BeatsFile> {
        let data = std::fs::read(path).ok()?;
        serde_json::from_slice(&data).ok()
    }

    pub fn save(file: &BeatsFile, path: &Path) -> std::io::Result<()> {
        let data = serde_json::to_vec(file).map_err(std::io::Error::other)?;
        crate::library::write_atomically(path, &data)
    }

    /// The tempo of the beats: the median gap between them, then the mean of the gaps near it (finer than
    /// one gap, which the model gives to 20 ms), to 0.1 BPM. `None` under 4 beats.
    pub fn bpm(beats: &[f64]) -> Option<f64> {
        if beats.len() < 4 {
            return None;
        }
        let gaps: Vec<f64> = beats.windows(2).map(|pair| pair[1] - pair[0]).filter(|gap| *gap > 0.0).collect();
        if gaps.is_empty() {
            return None;
        }
        let mut sorted = gaps.clone();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        let near: Vec<f64> = gaps.into_iter().filter(|gap| (gap - median).abs() <= median * 0.15).collect();
        let mean = near.iter().sum::<f64>() / near.len().max(1) as f64;
        if !(mean > 0.0) {
            return None;
        }
        Some(Self::clamp(60.0 / mean))
    }

    /// The tempo of the beats found, with their bars: when the model heard the song at half speed for most of it
    /// (two beats a bar, at a pulse it also heard twice as fast for a while), the faster pulse, which gives bars
    /// of four beats as people count them ("Au pays des sapins géants": 68 BPM found, 136 played).
    pub fn found_bpm(file: &BeatsFile) -> Option<f64> {
        let bpm = Self::bpm(&file.beats)?;
        let period = 60.0 / bpm;
        let mut bars: Vec<f64> =
            file.downbeats.windows(2).map(|pair| pair[1] - pair[0]).filter(|gap| *gap > 0.0).collect();
        if bars.len() < 4 {
            return Some(bpm);
        }
        bars.sort_by(f64::total_cmp);
        // The bar as found where the model missed no first beat: the shorter ones.
        let bar = bars[bars.len() / 4];
        let beats_in_bar = bar / period;
        let gaps: Vec<f64> = file.beats.windows(2).map(|pair| pair[1] - pair[0]).collect();
        let doubled = gaps.iter().filter(|gap| (**gap - period / 2.0).abs() <= period * 0.1).count();
        if (1.7..=2.3).contains(&beats_in_bar) && doubled as f64 >= gaps.len() as f64 * 0.15 && bpm * 2.0 <= Self::MAX {
            return Some(Self::clamp(bpm * 2.0));
        }
        Some(bpm)
    }

    /// A tempo people can set: in the range, to 0.1 BPM.
    pub fn clamp(bpm: f64) -> f64 {
        ((bpm * 10.0).round() / 10.0).clamp(Self::MIN, Self::MAX)
    }

    /// "120", "92.5": the tempo as people read it, without a useless ".0".
    pub fn label(bpm: f64) -> String {
        let rounded = (bpm * 10.0).round() / 10.0;
        if rounded == rounded.round() { format!("{}", rounded as i64) } else { format!("{rounded:.1}") }
    }

    /// A typed tempo ("120", "92,5", "92.5 bpm"), `None` when it is not one people can set.
    pub fn parse(text: &str) -> Option<f64> {
        let digits = text.to_lowercase().replace("bpm", "").replace(',', ".");
        let value: f64 = digits.trim().parse().ok()?;
        (Self::MIN..=Self::MAX).contains(&value).then(|| Self::clamp(value))
    }

    /// How many beats a bar has: the most common count between two first beats, 4 when unknown.
    pub fn beats_per_bar(file: &BeatsFile) -> usize {
        if file.downbeats.len() < 2 {
            return 4;
        }
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for pair in file.downbeats.windows(2) {
            let (start, end) = (pair[0], pair[1]);
            let count = file.beats.iter().filter(|beat| **beat >= start - 0.05 && **beat < end - 0.05).count();
            if (2..=12).contains(&count) {
                *counts.entry(count).or_default() += 1;
            }
        }
        // The most bars; on a tie, the shorter bar (as the Swift app).
        counts.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map(|(count, _)| count).unwrap_or(4)
    }

    /// Tap tempo: the tempo of the last taps (seconds), from 2 taps on. A pause of more than 2 seconds
    /// starts over.
    pub fn tapped(taps: &[f64]) -> Option<f64> {
        let mut recent: Vec<f64> = Vec::new();
        for &tap in taps {
            if recent.last().is_some_and(|last| tap - last > 2.0) {
                recent.clear();
            }
            recent.push(tap);
        }
        let recent = &recent[recent.len().saturating_sub(8)..];
        let (first, last) = (*recent.first()?, *recent.last()?);
        if recent.len() < 2 || !(last > first) {
            return None;
        }
        Some(Self::clamp(60.0 / ((last - first) / (recent.len() - 1) as f64)))
    }

    /// The beats the metronome clicks on. With the tempo found (no `bpm` set), the beats found at one
    /// steady pulse (`steady`), so the clicks follow the band without holes. With a tempo set, even beats at that tempo, from the first beat of a bar
    /// found (or the start), with a bar as long as the one found.
    pub fn grid(file: Option<&BeatsFile>, bpm: Option<f64>, duration: f64) -> Vec<Beat> {
        if let Some(bpm) = bpm.filter(|bpm| bpm.is_finite() && *bpm > 0.0) {
            let safe_bpm = Self::clamp(bpm);
            let period = 60.0 / safe_bpm;
            let anchor = file.and_then(|file| file.downbeats.first().or(file.beats.first()).copied()).unwrap_or(0.0);
            let meter = file.map(Self::beats_per_bar).unwrap_or(4) as i64;
            let end = (if duration.is_finite() { duration } else { 0.0 })
                .max(file.and_then(|file| file.beats.last().copied()).unwrap_or(0.0));
            if !end.is_finite() {
                return Vec::new();
            }
            let mut index = -((anchor / period).floor() as i64);
            let mut beats = Vec::new();
            loop {
                let time = anchor + index as f64 * period;
                if time > end {
                    break;
                }
                if time >= 0.0 {
                    let place = index.rem_euclid(meter);
                    beats.push(Beat { time: (time * 1000.0).round() / 1000.0, is_downbeat: place == 0 });
                }
                index += 1;
            }
            return beats;
        }
        let Some(file) = file else { return Vec::new() };
        let times = match Self::found_bpm(file) {
            Some(bpm) => Self::steady(&file.beats, 60.0 / bpm),
            None => file.beats.clone(),
        };
        let downbeats = &file.downbeats;
        let mut next = 0;
        let found: Vec<bool> = times
            .iter()
            .map(|&time| {
                while next < downbeats.len() && downbeats[next] < time - 0.05 {
                    next += 1;
                }
                next < downbeats.len() && (downbeats[next] - time).abs() <= 0.05
            })
            .collect();
        let Some(first) = found.iter().position(|&is_found| is_found) else {
            return times.into_iter().map(|time| Beat { time, is_downbeat: false }).collect();
        };
        // Every bar as long as the one found, from each first beat of a bar found: a bar the model missed
        // is still accented.
        let meter = Self::beats_per_bar(file);
        let mut place = (meter - first % meter) % meter;
        times
            .into_iter()
            .zip(found)
            .map(|(time, is_found)| {
                if is_found {
                    place = 0;
                }
                let beat = Beat { time, is_downbeat: place == 0 };
                place = (place + 1) % meter;
                beat
            })
            .collect()
    }

    /// The beats found, at one steady pulse: a beat the model missed (a gap of two beats or more) is put
    /// back between its neighbors, and a beat too close to the one before (under ¾ of a beat, as when the
    /// model hears the song twice as fast for a while) is left out. The clicks still follow the band,
    /// without holes.
    pub fn steady(beats: &[f64], period: f64) -> Vec<f64> {
        let Some(&first) = beats.first() else { return Vec::new() };
        if !(period > 0.0) {
            return beats.to_vec();
        }
        let mut last = first;
        let mut result = vec![first];
        for &time in &beats[1..] {
            let gap = time - last;
            if gap < period * 0.75 {
                continue;
            }
            let count = ((gap / period).round() as usize).max(1);
            for step in 1..count {
                result.push(((last + gap * step as f64 / count as f64) * 1000.0).round() / 1000.0);
            }
            result.push(time);
            last = time;
        }
        result
    }

    /// The index of the first beat at or after `time`, in beats sorted by time.
    pub fn first_index_at_or_after(time: f64, beats: &[Beat]) -> usize {
        beats.partition_point(|beat| beat.time < time)
    }

    /// The beats from `start` (included) to `end` (not included).
    pub fn beats_between(start: f64, end: f64, beats: &[Beat]) -> &[Beat] {
        if !(end > start) {
            return &[];
        }
        let first = Self::first_index_at_or_after(start, beats);
        let last = Self::first_index_at_or_after(end, beats).max(first);
        &beats[first..last]
    }

    /// The time of the beat nearest `time`, or `time` without beats.
    pub fn snap(time: f64, beats: &[Beat]) -> f64 {
        let index = Self::first_index_at_or_after(time, beats);
        [index.checked_sub(1), Some(index)]
            .into_iter()
            .flatten()
            .filter_map(|index| beats.get(index))
            .map(|beat| beat.time)
            .min_by(|a, b| (a - time).abs().total_cmp(&(b - time).abs()))
            .unwrap_or(time)
    }
}

/// A part of the song played over and over, from `start` to `end` in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoopRegion {
    start: f64,
    end: f64,
}

impl LoopRegion {
    /// A loop is at least this long.
    pub const SHORTEST: f64 = 0.25;

    /// The part between two times, in either order, inside the song; `None` when too short.
    pub fn new(first: f64, second: f64, duration: f64) -> Option<Self> {
        let low = first.min(second).max(0.0);
        let high = first.max(second).min(duration);
        (high - low >= Self::SHORTEST).then_some(Self { start: low, end: high })
    }

    pub fn start(&self) -> f64 {
        self.start
    }

    pub fn end(&self) -> f64 {
        self.end
    }

    pub fn length(&self) -> f64 {
        self.end - self.start
    }

    pub fn contains(&self, time: f64) -> bool {
        time >= self.start && time < self.end
    }

    /// Where playback is after playing on to `time` without stopping: past the end, it went back to the
    /// start as many times as needed.
    pub fn wrap(&self, time: f64) -> f64 {
        if time < self.end || !(self.length() > 0.0) {
            return time;
        }
        self.start + (time - self.end) % self.length()
    }

    /// "1:02 – 1:18".
    pub fn label(&self) -> String {
        format!("{} – {}", MixRules::timecode(self.start), MixRules::timecode(self.end))
    }

    /// The parts of the song played from `start` for `length` seconds without the loop: one, or two when
    /// the loop goes back to its start. Each as (from, to, seconds after `start` it is played at).
    pub fn spans(this: Option<&Self>, start: f64, length: f64) -> Vec<(f64, f64, f64)> {
        let Some(region) = this.filter(|region| start >= region.start) else {
            return vec![(start, start + length, 0.0)];
        };
        let wrapped = region.wrap(start);
        if wrapped + length <= region.end || length >= region.length() {
            return vec![(wrapped, wrapped + length, 0.0)];
        }
        let first = region.end - wrapped;
        vec![(wrapped, region.end, 0.0), (region.start, region.start + length - first, first)]
    }
}

/// What the app sends to `separatron_beats.py` (as JSON on stdin).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TempoJob {
    /// The song's own audio file.
    pub input: String,
    pub model_dir: String,
    /// Where the beats are written, as a `BeatsFile`.
    pub output: String,
}

impl TempoJob {
    pub fn new(input: &Path, model_dir: &Path, output: &Path) -> Self {
        Self {
            input: input.to_string_lossy().into_owned(),
            model_dir: model_dir.to_string_lossy().into_owned(),
            output: output.to_string_lossy().into_owned(),
        }
    }
}

/// The metronome's sounds, made by the app (the Swift app makes the same ones).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MetronomeSound {
    #[default]
    Click,
    Woodblock,
    Beep,
}

impl MetronomeSound {
    pub const ALL: [MetronomeSound; 3] = [MetronomeSound::Click, MetronomeSound::Woodblock, MetronomeSound::Beep];

    /// The Swift app's raw value, kept in the settings.
    pub fn raw_value(self) -> &'static str {
        match self {
            MetronomeSound::Click => "click",
            MetronomeSound::Woodblock => "woodblock",
            MetronomeSound::Beep => "beep",
        }
    }

    pub fn from_raw(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|sound| sound.raw_value() == raw)
    }

    /// The name shown, in English (the app translates it).
    pub fn display_name(self) -> &'static str {
        match self {
            MetronomeSound::Click => "Click",
            MetronomeSound::Woodblock => "Wood Block",
            MetronomeSound::Beep => "Beep",
        }
    }

    /// One click, mono, at `rate` samples a second. The first beat of a bar is higher and louder.
    pub fn samples(self, rate: f64, accent: bool) -> Vec<f32> {
        use std::f64::consts::PI;
        let (length, gain) = match self {
            MetronomeSound::Click => (0.03, if accent { 0.9 } else { 0.65 }),
            MetronomeSound::Woodblock => (0.08, if accent { 0.9 } else { 0.65 }),
            MetronomeSound::Beep => (0.07, if accent { 0.6 } else { 0.42 }),
        };
        let count = ((length * rate) as usize).max(1);
        (0..count)
            .map(|index| {
                let t = index as f64 / rate;
                let value = match self {
                    MetronomeSound::Click => {
                        (2.0 * PI * if accent { 3000.0 } else { 2000.0 } * t).sin() * (-t / 0.004).exp()
                    }
                    MetronomeSound::Woodblock => {
                        let (low, high) = if accent { (1000.0, 1560.0) } else { (800.0, 1250.0) };
                        (0.6 * (2.0 * PI * low * t).sin() + 0.4 * (2.0 * PI * high * t).sin())
                            * (-t / 0.015).exp()
                            * (t / 0.001).min(1.0)
                    }
                    MetronomeSound::Beep => {
                        (2.0 * PI * if accent { 1760.0 } else { 880.0 } * t).sin()
                            * (t / 0.005).min(1.0).min((length - t) / 0.005)
                    }
                };
                (value * gain) as f32
            })
            .collect()
    }
}
