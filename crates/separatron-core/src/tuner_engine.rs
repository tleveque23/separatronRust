//! Follows the string played and locks it once it stays in tune. From FretBinder's `AudioPitchEngine.swift` and
//! its Flutter version `tuner_engine.dart`, with the same numbers. Port of `TunerEngine.swift`. The sound and
//! the clock (in seconds) come from outside.

use crate::tuner_pitch::TunerReading;
use crate::tuner_tuning::{InstrumentTuning, TunerString};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::f64::consts::PI;

/// How fast the tuner's needle follows the note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TunerNeedle {
    #[default]
    Smooth,
    Normal,
    Fast,
}

impl TunerNeedle {
    pub const ALL: [TunerNeedle; 3] = [Self::Smooth, Self::Normal, Self::Fast];

    /// In English; the app translates it.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Smooth => "Smooth",
            Self::Normal => "Medium",
            Self::Fast => "Fast",
        }
    }

    /// The share of each new reading (about 85 ms apart) in the needle's place.
    pub fn smoothing(self) -> f64 {
        match self {
            Self::Smooth => 0.30,
            Self::Normal => 0.50,
            Self::Fast => 0.75,
        }
    }

    /// The response of the spring that moves it, in seconds.
    pub fn response(self) -> f64 {
        match self {
            Self::Smooth => 0.45,
            Self::Normal => 0.30,
            Self::Fast => 0.18,
        }
    }
}

/// What the tuner says under the gauge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunerAdvice {
    Play,
    Tuned,
    Hold,
    Low,
    High,
    Close,
}

/// How long a string stays locked while its note dies away.
const LOCK_HOLD: f64 = 2.8;
/// A frame this much louder than the one before is a new pluck.
const ATTACK_RATIO: f64 = 1.5;
/// The readings after a pluck during which another string is taken quickly.
const ATTACK_WINDOW: u32 = 3;
/// Readings in a row before AUTO takes another string, in that window and out of it.
const ATTACK_SWITCH: u32 = 2;
const SUSTAIN_SWITCH: u32 = 5;
/// The detector's harmonic errors, folded back to the string being tuned.
const HARMONICS: [f64; 5] = [2.0, 3.0, 4.0, 0.5, 1.0 / 3.0];
const HARMONIC_TOLERANCE: f64 = 35.0;

#[derive(Debug, Clone)]
pub struct TunerEngine {
    frequency: f64,
    cents: f64,
    hearing: bool,
    string: Option<TunerString>,
    tuned: bool,
    countdown_start: Option<f64>,

    pub needle: TunerNeedle,
    tolerance: f64,
    lock_delay: f64,
    tuning: &'static InstrumentTuning,
    auto: bool,
    target: Option<TunerString>,

    hold_until: Option<f64>,
    locked: Option<TunerString>,
    far_frames: u32,
    drift_frames: u32,
    silent_frames: u32,
    unclear_frames: u32,
    recent: VecDeque<f64>,
    onset: Option<f64>,
    smoothed: Option<f64>,
    outliers: u32,
    pending: Option<TunerString>,
    pending_frames: u32,
    last_level: f64,
    attack_frames: u32,
}

impl Default for TunerEngine {
    fn default() -> Self {
        Self {
            frequency: 0.0,
            cents: 0.0,
            hearing: false,
            string: None,
            tuned: false,
            countdown_start: None,
            needle: TunerNeedle::Smooth,
            tolerance: Self::DEFAULT_TOLERANCE,
            lock_delay: Self::DEFAULT_LOCK_DELAY,
            tuning: InstrumentTuning::standard(),
            auto: true,
            target: None,
            hold_until: None,
            locked: None,
            far_frames: 0,
            drift_frames: 0,
            silent_frames: 0,
            unclear_frames: 0,
            recent: VecDeque::new(),
            onset: None,
            smoothed: None,
            outliers: 0,
            pending: None,
            pending_frames: 0,
            last_level: 0.0,
            attack_frames: 0,
        }
    }
}

fn same(a: Option<TunerString>, b: Option<TunerString>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.is(&b),
        (None, None) => true,
        _ => false,
    }
}

impl TunerEngine {
    /// Below this level (RMS), silence.
    pub const SILENCE: f64 = 0.002;
    /// The least and the most.
    pub const TOLERANCES: (f64, f64) = (1.5, 6.0);
    pub const LOCK_DELAYS: (f64, f64) = (0.0, 3.0);
    pub const DEFAULT_TOLERANCE: f64 = 3.5;
    pub const DEFAULT_LOCK_DELAY: f64 = 1.0;

    // What is shown.

    pub fn frequency(&self) -> f64 {
        self.frequency
    }

    /// From the string's note, -50...50.
    pub fn cents(&self) -> f64 {
        self.cents
    }

    pub fn is_hearing(&self) -> bool {
        self.hearing
    }

    /// The string heard, or the one chosen.
    pub fn string(&self) -> Option<TunerString> {
        self.string
    }

    /// In tune long enough: locked.
    pub fn is_tuned(&self) -> bool {
        self.tuned
    }

    /// In tune, not yet long enough.
    pub fn is_counting(&self) -> bool {
        self.countdown_start.is_some()
    }

    // The choices.

    /// How far from the note is still in tune, in cents.
    pub fn tolerance(&self) -> f64 {
        self.tolerance
    }

    pub fn set_tolerance(&mut self, cents: f64) {
        self.tolerance = cents.clamp(Self::TOLERANCES.0, Self::TOLERANCES.1);
    }

    /// How long the note must stay in tune, in seconds.
    pub fn lock_delay(&self) -> f64 {
        self.lock_delay
    }

    pub fn set_lock_delay(&mut self, seconds: f64) {
        self.lock_delay = seconds.clamp(Self::LOCK_DELAYS.0, Self::LOCK_DELAYS.1);
    }

    pub fn tuning(&self) -> &'static InstrumentTuning {
        self.tuning
    }

    pub fn set_tuning(&mut self, tuning: &'static InstrumentTuning) {
        self.tuning = tuning;
        self.set_target(None);
        self.string = None;
        self.release_lock();
    }

    /// Finds the string played; off, it stays on the one chosen.
    pub fn is_auto(&self) -> bool {
        self.auto
    }

    pub fn set_auto(&mut self, auto: bool) {
        self.auto = auto;
        if auto {
            self.set_target(None);
        }
    }

    /// The string chosen by the person.
    pub fn target(&self) -> Option<TunerString> {
        self.target
    }

    fn set_target(&mut self, target: Option<TunerString>) {
        if target.is_some() {
            self.string = target;
        }
        if !same(target, self.target) {
            self.release_lock();
            self.smoothed = None;
        }
        self.target = target;
    }

    /// Chooses a string: AUTO goes off.
    pub fn choose(&mut self, string: TunerString) {
        self.auto = false;
        self.set_target(Some(string));
    }

    /// Back to silence, when the microphone stops.
    pub fn reset(&mut self) {
        self.end_note();
        self.silent_frames = 0;
    }

    pub fn advice(&self) -> TunerAdvice {
        if !self.hearing {
            TunerAdvice::Play
        } else if self.tuned {
            TunerAdvice::Tuned
        } else if self.countdown_start.is_some() {
            TunerAdvice::Hold
        } else if self.cents < -self.tolerance {
            TunerAdvice::Low
        } else if self.cents > self.tolerance {
            TunerAdvice::High
        } else {
            TunerAdvice::Close
        }
    }

    /// How far the countdown is, 0...1; `None` when the note isn't being counted.
    pub fn countdown(&self, now: f64) -> Option<f64> {
        let start = self.countdown_start.filter(|_| self.hearing && !self.tuned)?;
        Some(if self.lock_delay > 0.0 { ((now - start) / self.lock_delay).clamp(0.0, 1.0) } else { 1.0 })
    }

    /// Takes a reading. True when it just locked the string: time for the bell.
    pub fn take(&mut self, reading: TunerReading, now: f64) -> bool {
        let holding = self.hold_until.is_some_and(|until| now < until);
        if !(reading.level >= Self::SILENCE) {
            self.silent_frames += 1;
            // Locked, it holds while the note dies away.
            if !holding && self.silent_frames >= 6 {
                self.end_note();
            }
            return false;
        }
        self.silent_frames = 0;
        let Some(heard) = reading.frequency else {
            if !self.hearing {
                self.onset = None;
            } else if !holding {
                // A short gap doesn't send the needle back to the middle.
                self.unclear_frames += 1;
                if self.unclear_frames >= 3 {
                    self.end_note();
                }
            }
            return false;
        };
        self.follow(heard, reading.level, now)
    }

    pub fn cents_from(frequency: f64, reference: f64) -> f64 {
        1200.0 * (frequency / reference).log2()
    }

    /// The frequency divided by its ratio when it is a harmonic of the reference, or a subharmonic.
    pub fn folded(frequency: f64, reference: f64) -> Option<f64> {
        if !(frequency > 0.0 && reference > 0.0) {
            return None;
        }
        HARMONICS
            .iter()
            .find(|ratio| Self::cents_from(frequency, reference * **ratio).abs() <= HARMONIC_TOLERANCE)
            .map(|ratio| frequency / ratio)
    }

    fn follow(&mut self, heard: f64, level: f64, now: f64) -> bool {
        let mut note = heard;
        let is_new = !self.hearing;
        if is_new {
            // Two readings that agree before a note is shown: no stray noise, nor the subharmonic of the
            // pick. The first, a few cents sharp, is left out.
            if !self.onset.is_some_and(|first| Self::cents_from(note, first).abs() <= 35.0) {
                self.onset = Some(note);
                return false;
            }
            self.onset = None;
            self.recent.clear();
        }

        // Suddenly louder while a note rings: a new pluck, maybe on another string.
        let is_attack = !is_new && self.last_level > 0.0 && level > self.last_level * ATTACK_RATIO;
        self.last_level = level;
        if is_new || is_attack {
            self.attack_frames = ATTACK_WINDOW;
            if is_attack {
                self.recent.clear();
            }
        }
        let in_attack = self.attack_frames > 0;
        self.attack_frames = self.attack_frames.saturating_sub(1);

        // As a string rings, the detector sometimes takes its octave (the G string above all) or a subharmonic.
        if !in_attack && let Some(reference) = self.locked.filter(|_| self.tuned).or(self.string) {
            note = Self::folded(note, reference.frequency).unwrap_or(note);
        }
        self.hearing = true;
        self.unclear_frames = 0;

        // Locked: the needle stays in the middle, until another string is played.
        if self.tuned && self.hold_until.is_some_and(|until| now < until) {
            self.cents = 0.0;
            if let Some(locked) = self.locked {
                self.frequency = locked.frequency;
                self.string = Some(locked);
                let far = Self::cents_from(note, locked.frequency).abs() > 45.0;
                self.far_frames = if far { self.far_frames + 1 } else { 0 };
                if self.far_frames >= 4 {
                    self.release_lock();
                }
            }
            return false;
        }
        self.far_frames = 0;

        // The median of the last five readings.
        self.recent.push_back(note);
        if self.recent.len() > 5 {
            self.recent.pop_front();
        }
        let mut sorted: Vec<f64> = self.recent.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let middle = sorted.len() / 2;
        let stable =
            if sorted.len().is_multiple_of(2) { (sorted[middle - 1] + sorted[middle]) / 2.0 } else { sorted[middle] };

        let Some(next) = self.next_string(stable, is_new, in_attack) else { return false };
        if !same(Some(next), self.string) {
            self.pending = None;
            self.pending_frames = 0;
            self.smoothed = None;
            self.release_lock();
        }
        self.string = Some(next);

        let raw = Self::cents_from(stable, next.frequency);
        let limited = raw.clamp(-50.0, 50.0);
        // Smoothed; one jump alone (the pick, a harmonic) is ignored.
        let place = match self.smoothed.filter(|_| !is_new) {
            Some(smoothed) => {
                if (limited - smoothed).abs() > 25.0 && self.outliers < 1 {
                    self.outliers += 1;
                    return false;
                }
                smoothed + self.needle.smoothing() * (limited - smoothed)
            }
            None => limited,
        };
        self.outliers = 0;
        self.smoothed = Some(place);
        self.frequency = stable;
        self.lock(next, place, raw.abs(), now)
    }

    /// The string being tuned. AUTO takes another one once it is confirmed.
    fn next_string(&mut self, frequency: f64, is_new: bool, in_attack: bool) -> Option<TunerString> {
        if !self.auto {
            return self.target.or(self.tuning.strings.first().copied());
        }
        let closest = self.tuning.closest_string(frequency);
        if is_new || self.string.is_none() || same(closest, self.string) {
            self.pending = None;
            self.pending_frames = 0;
            return closest;
        }
        self.pending_frames = if same(closest, self.pending) { self.pending_frames + 1 } else { 1 };
        self.pending = closest;
        let needed = if in_attack { ATTACK_SWITCH } else { SUSTAIN_SWITCH };
        if self.pending_frames >= needed { closest } else { self.string }
    }

    /// Free, then counted, then locked. True when it just locked.
    fn lock(&mut self, next: TunerString, place: f64, raw: f64, now: f64) -> bool {
        if self.tuned || self.countdown_start.is_some() {
            // Let go when the note moves away for two readings, a little past the tolerance.
            self.drift_frames = if raw > self.tolerance * 1.6 { self.drift_frames + 1 } else { 0 };
            if self.drift_frames >= 2 {
                self.release_lock();
                self.cents = place;
                return false;
            }
        }
        if self.tuned {
            self.cents = place;
        } else if let Some(start) = self.countdown_start {
            // The needle sticks to the middle.
            self.cents = 0.0;
            if now - start >= self.lock_delay {
                self.tuned = true;
                self.countdown_start = None;
                self.hold_until = Some(now + LOCK_HOLD);
                self.locked = Some(next);
                self.frequency = next.frequency;
                self.drift_frames = 0;
                return true;
            }
        } else if place.abs() <= self.tolerance && raw <= self.tolerance {
            self.countdown_start = Some(now);
            self.drift_frames = 0;
            self.cents = 0.0;
        } else {
            self.cents = place;
        }
        false
    }

    fn release_lock(&mut self) {
        self.tuned = false;
        self.countdown_start = None;
        self.hold_until = None;
        self.locked = None;
        self.far_frames = 0;
        self.drift_frames = 0;
    }

    fn end_note(&mut self) {
        self.hearing = false;
        self.frequency = 0.0;
        self.cents = 0.0;
        self.release_lock();
        self.recent.clear();
        self.onset = None;
        self.smoothed = None;
        self.outliers = 0;
        self.pending = None;
        self.pending_frames = 0;
        self.unclear_frames = 0;
        self.last_level = 0.0;
        self.attack_frames = 0;
    }
}

/// Moves the needle to the last reading, frame by frame: a critically damped spring, exact, so steady at any
/// frame rate.
#[derive(Debug, Clone, Default)]
pub struct TunerNeedleSpring {
    position: f64,
    velocity: f64,
    last: Option<f64>,
}

impl TunerNeedleSpring {
    pub fn position(&self) -> f64 {
        self.position
    }

    /// At rest: nothing left to draw.
    pub fn is_at_rest(&self, target: f64) -> bool {
        self.velocity.abs() < 0.001 && (self.position - target).abs() < 0.0005
    }

    /// Nothing is drawn for a while: the next move starts from here, not from the time that passed.
    pub fn pause(&mut self) {
        self.last = None;
        self.velocity = 0.0;
    }

    pub fn move_to(&mut self, target: f64, response: f64, now: f64) -> f64 {
        let Some(last) = self.last.replace(now) else { return self.position };
        let dt = (now - last).min(0.25);
        if !(dt > 0.0) {
            return self.position;
        }
        let omega = 2.0 * PI / response.max(0.05);
        let offset = self.position - target;
        let c = self.velocity + omega * offset;
        let decay = (-omega * dt).exp();
        self.position = target + (offset + c * dt) * decay;
        self.velocity = (self.velocity - omega * c * dt) * decay;
        self.position
    }
}
