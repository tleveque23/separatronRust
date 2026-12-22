//! The tuner's rules. Port of `TunerTests.swift`.

use separatron_core::*;
use std::f64::consts::PI;

const RATE: f64 = 48_000.0;
/// The time between two readings.
const FRAME: f64 = 4096.0 / 48_000.0;

/// A tone, or one like a string: a weak fundamental and strong harmonics.
fn tone_at(rate: f64, frequency: f64, start: usize, count: usize, string_like: bool, level: f64) -> Vec<f32> {
    (0..count)
        .map(|index| {
            let w = 2.0 * PI * frequency * (start + index) as f64 / rate;
            let value = if string_like {
                0.35 * w.sin() + (2.0 * w + 0.4).sin() + 0.6 * (3.0 * w + 1.1).sin() + 0.3 * (4.0 * w + 2.0).sin()
            } else {
                w.sin()
            };
            (level * value) as f32
        })
        .collect()
}

fn tone(frequency: f64, count: usize) -> Vec<f32> {
    tone_at(RATE, frequency, 0, count, false, 0.2)
}

fn sharp(frequency: f64, cents: f64) -> f64 {
    frequency * (cents / 1200.0).exp2()
}

/// "6_E2".
fn id(string: Option<TunerString>) -> String {
    string.map_or_else(String::new, |string| format!("{}_{}{}", string.number, string.note, string.octave))
}

/// A tuner fed by the microphone's samples.
struct Player {
    engine: TunerEngine,
    listener: TunerListener,
    now: f64,
    sample: usize,
    locks: usize,
}

impl Player {
    fn new() -> Self {
        Self { engine: TunerEngine::default(), listener: TunerListener::new(RATE, 1), now: 100.0, sample: 0, locks: 0 }
    }

    fn with(change: impl Fn(&mut TunerEngine)) -> Self {
        let mut player = Self::new();
        change(&mut player.engine);
        player
    }

    fn play_as(&mut self, frequency: f64, frames: usize, string_like: bool, level: f64) {
        for _ in 0..frames {
            self.take(&tone_at(RATE, frequency, self.sample, 4096, string_like, level));
        }
    }

    fn play(&mut self, frequency: f64, frames: usize) {
        self.play_as(frequency, frames, false, 0.2);
    }

    fn silence(&mut self, frames: usize) {
        for _ in 0..frames {
            self.take(&[0.0; 4096]);
        }
    }

    fn take(&mut self, samples: &[f32]) {
        for reading in self.listener.add(samples) {
            self.locks += usize::from(self.engine.take(reading, self.now));
        }
        self.sample += samples.len();
        self.now += FRAME;
    }
}

// The pitch

/// Every string of every tuning is found within 0.1 cent, at every usual rate.
#[test]
fn every_string_is_found() {
    // Many tunings share a pitch: each one once.
    let mut pitches: Vec<f64> =
        InstrumentTuning::all().iter().flat_map(|tuning| tuning.strings).map(|string| string.frequency).collect();
    pitches.sort_by(f64::total_cmp);
    pitches.dedup();
    assert!(pitches.len() > 20);
    let pitches = &pitches;
    std::thread::scope(|scope| {
        for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for string_like in [false, true] {
                scope.spawn(move || {
                    for pitch in pitches {
                        let samples = tone_at(rate, *pitch, 0, (rate * 0.3) as usize, string_like, 0.2);
                        let found =
                            TunerListener::new(rate, 1).add(&samples).last().and_then(|reading| reading.frequency);
                        let off = found.map_or(1200.0, |found| TunerEngine::cents_from(found, *pitch).abs());
                        assert!(off < 0.1, "{pitch} Hz {string_like} {rate}: {off}");
                    }
                });
            }
        }
    });
}

#[test]
fn a_string_out_of_tune_is_measured() {
    let samples = tone_at(RATE, sharp(110.0, 12.0), 0, 8192, true, 0.2);
    let found = TunerListener::new(RATE, 1).add(&samples).last().and_then(|reading| reading.frequency);
    assert!((TunerEngine::cents_from(found.unwrap_or(1.0), 110.0) - 12.0).abs() < 0.2);
}

#[test]
fn silence_and_noise_have_no_pitch() {
    assert_eq!(TunerPitch::frequency(&[0.0; 4096], RATE), None);
    let mut seed: u64 = 7;
    let noise: Vec<f32> = (0..8192)
        .map(|_| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 40) as f32 / (1 << 24) as f32 * 0.4 - 0.2
        })
        .collect();
    let readings = TunerListener::new(RATE, 1).add(&noise);
    assert_eq!(readings.len(), 2);
    assert!(readings.iter().all(|reading| reading.level > 0.002 && reading.frequency.is_none()));
}

#[test]
fn the_filter_takes_the_rumble_away_and_keeps_the_strings() {
    let filtered = |frequency: f64| {
        let mut filter = TunerFilter::new(RATE);
        let samples: Vec<f32> =
            tone_at(RATE, frequency, 0, 4096, false, 0.5).into_iter().map(|sample| filter.next(sample)).collect();
        TunerPitch::level(&samples[1024..])
    };
    assert!(filtered(20.0) < 0.06);
    assert!(filtered(110.0) > 0.3);
}

/// Samples of any length give the same readings; the channel with the guitar is heard.
#[test]
fn pieces_and_channels() {
    let samples = tone(110.0, 4096 * 3);
    let whole = TunerListener::new(RATE, 1).add(&samples);
    let mut listener = TunerListener::new(RATE, 1);
    let pieces: Vec<TunerReading> = samples.chunks(700).flat_map(|piece| listener.add(piece)).collect();
    assert_eq!(pieces, whole);
    assert_eq!(whole.len(), 3);

    let stereo: Vec<f32> = samples.iter().flat_map(|sample| [0.0, *sample]).collect();
    let second = TunerListener::new(RATE, 2).add(&stereo).last().and_then(|reading| reading.frequency);
    assert!((second.unwrap_or(0.0) - 110.0).abs() < 0.01);
}

#[test]
fn the_bell_lasts_and_does_not_clip() {
    let samples = TunerChime::samples(44_100);
    assert_eq!(samples.len(), 28_665);
    let peak = samples.iter().fold(0f32, |peak, sample| peak.max(sample.abs()));
    assert!(peak > 0.24 && peak < 0.68);
}

// The tunings and the headstocks

/// 12 tunings of the guitar, 4 of the ukulele, their pitches in equal temperament.
#[test]
fn tunings() {
    assert_eq!((InstrumentTuning::guitar().len(), InstrumentTuning::ukulele().len()), (12, 4));
    let ids: std::collections::HashSet<_> = InstrumentTuning::all().iter().map(|tuning| tuning.id).collect();
    assert_eq!(ids.len(), 16);
    for tuning in InstrumentTuning::all() {
        let guitar = InstrumentTuning::guitar().contains(tuning);
        assert_eq!(tuning.instrument == TunerInstrument::Guitar, guitar);
        let numbers: Vec<usize> = tuning.strings.iter().map(|string| string.number).collect();
        assert_eq!(numbers, (1..=if guitar { 6 } else { 4 }).rev().collect::<Vec<_>>());
        let notes: String = tuning.strings.iter().map(|string| string.note).collect();
        assert!(tuning.notes.is_empty() || tuning.notes == notes);
        for string in tuning.strings {
            let natural = match string.note.chars().next() {
                Some('C') => 0,
                Some('D') => 2,
                Some('E') => 4,
                Some('F') => 5,
                Some('G') => 7,
                Some('A') => 9,
                _ => 11,
            };
            let accidental = i32::from(string.note.ends_with('♯')) - i32::from(string.note.ends_with('♭'));
            let key = (string.octave + 1) * 12 + natural + accidental - 69;
            let pitch = 440.0 * (f64::from(key) / 12.0).exp2();
            assert!((pitch - string.frequency).abs() < 0.001, "{} {}", tuning.id, string.number);
        }
    }
    assert_eq!(InstrumentTuning::named("ukulele_low_g").name, "Low G");
    assert_eq!(InstrumentTuning::named("?"), InstrumentTuning::standard());
}

#[test]
fn the_nearest_string() {
    let tuning = InstrumentTuning::standard();
    assert_eq!(id(tuning.closest_string(84.0)), "6_E2");
    assert_eq!(id(tuning.closest_string(320.0)), "1_E4");
    assert_eq!(id(tuning.closest_string(125.0)), "5_A2");
    assert_eq!(tuning.closest_string(10.0), None);
}

/// Each headstock has its outline, its strings don't cross at the nut, and its buttons fit in the room given.
#[test]
fn headstocks() {
    for headstock in TunerHeadstock::ALL {
        let outline = headstock.outline();
        assert!(outline.len() > 40 && outline.last() == Some(&HeadstockStep::Close));
        assert!(outline.iter().filter(|step| **step == HeadstockStep::Close).count() >= headstock.strings());
        assert!(matches!(outline[0], HeadstockStep::Move(_)));
        assert!(outline.iter().any(|step| matches!(step, HeadstockStep::Curve(..))));
        let (width, height) = headstock.size();
        for step in &outline {
            if let HeadstockStep::Line(place) = step {
                assert!((0.0..=width).contains(&place.x) && (0.0..=height).contains(&place.y));
            }
        }
        for string in 2..=headstock.strings() {
            assert!(headstock.nut(string).x < headstock.nut(string - 1).x);
        }
        for width in [360.0, 440.0, 600.0] {
            let height = headstock.height(width, 400.0, 56.0);
            for string in 1..=headstock.strings() {
                let x = width / 2.0
                    + headstock.shift()
                    + (headstock.button(string).x - 0.5) * height * headstock.aspect_ratio();
                assert!(x - 28.0 >= 0.0 && x + 28.0 <= width, "{headstock:?} {width} {string}");
            }
        }
    }
}

// Following a string

#[test]
fn a_new_note_needs_two_readings_that_agree() {
    let mut player = Player::new();
    player.play(112.0, 1);
    assert!(!player.engine.is_hearing() && player.engine.advice() == TunerAdvice::Play);
    player.play(112.0, 1);
    assert!(player.engine.is_hearing());
    assert_eq!(id(player.engine.string()), "5_A2");
    assert!((player.engine.cents() - TunerEngine::cents_from(112.0, 110.0)).abs() < 1.0);
    assert!((player.engine.frequency() - 112.0).abs() < 0.2 && player.engine.advice() == TunerAdvice::High);
}

/// In tune: counted one second, locked once with the bell, held while the note dies away.
#[test]
fn locks() {
    let mut player = Player::new();
    player.play_as(110.0, 3, true, 0.2);
    assert!(player.engine.is_counting() && !player.engine.is_tuned());
    assert!(player.engine.cents() == 0.0 && player.engine.advice() == TunerAdvice::Hold);
    assert!(player.engine.countdown(player.now).is_some_and(|share| share > 0.0 && share < 0.5));
    player.play_as(110.0, 12, true, 0.2);
    assert!(player.engine.is_tuned() && player.locks == 1 && !player.engine.is_counting());
    assert!(player.engine.frequency() == 110.0 && player.engine.advice() == TunerAdvice::Tuned);
    player.silence(10);
    assert!(player.engine.is_tuned() && player.engine.is_hearing());
    player.now += 3.0;
    player.silence(1);
    assert!(!player.engine.is_tuned() && !player.engine.is_hearing() && player.locks == 1);
}

#[test]
fn out_of_tune_is_never_counted() {
    let mut player = Player::new();
    player.play(sharp(110.0, -20.0), 20);
    assert!(!player.engine.is_counting() && !player.engine.is_tuned());
    assert!((player.engine.cents() + 20.0).abs() < 1.0 && player.engine.advice() == TunerAdvice::Low);
}

/// 5 cents off locks at 6, not at 3.5.
#[test]
fn the_tolerance_decides() {
    let mut strict = Player::new();
    strict.play(sharp(110.0, 5.0), 20);
    assert!(!strict.engine.is_tuned());
    let mut easy = Player::with(|engine| engine.set_tolerance(6.0));
    easy.play(sharp(110.0, 5.0), 20);
    assert!(easy.engine.is_tuned());
    easy.engine.set_tolerance(40.0);
    assert_eq!(easy.engine.tolerance(), 6.0);
    easy.engine.set_tolerance(0.0);
    assert_eq!(easy.engine.tolerance(), 1.5);
}

#[test]
fn moving_away_while_counted_stops_the_count() {
    let mut player = Player::new();
    player.play(110.0, 4);
    assert!(player.engine.is_counting());
    player.play(sharp(110.0, 15.0), 6);
    assert!(!player.engine.is_counting() && !player.engine.is_tuned());
}

#[test]
fn auto_goes_to_another_string_even_from_a_locked_one() {
    let mut player = Player::new();
    player.play(110.0, 15);
    assert!(player.engine.is_tuned());
    player.play(146.83, 3);
    assert_eq!(id(player.engine.string()), "5_A2");
    player.play(146.83, 8);
    assert_eq!(id(player.engine.string()), "4_D3");
}

/// The octave and the subharmonic of a ringing G string stay on G, locked or not.
#[test]
fn harmonics_stay_on_their_string() {
    let mut player = Player::new();
    player.play_as(196.0, 6, true, 0.2);
    player.play(392.0, 10);
    assert_eq!(id(player.engine.string()), "3_G3");
    assert!((player.engine.frequency() - 196.0).abs() < 0.5);
    player.play(98.0, 10);
    assert_eq!(id(player.engine.string()), "3_G3");
    assert_eq!(TunerEngine::folded(588.0, 196.0), Some(196.0));
    assert_eq!(TunerEngine::folded(246.94, 196.0), None);

    let mut locked = Player::new();
    locked.play_as(196.0, 15, true, 0.2);
    locked.play(392.0, 8);
    assert!(locked.engine.is_tuned());
    assert_eq!(id(locked.engine.string()), "3_G3");
}

#[test]
fn a_new_pluck_changes_strings_at_once() {
    let mut player = Player::new();
    player.play_as(82.41, 6, false, 0.05);
    assert_eq!(id(player.engine.string()), "6_E2");
    player.play(246.94, 2);
    assert_eq!(id(player.engine.string()), "2_B3");
}

#[test]
fn the_delay_before_it_locks() {
    let mut slow = Player::with(|engine| engine.set_lock_delay(2.0));
    slow.play(110.0, 16);
    assert!(!slow.engine.is_tuned() && slow.engine.is_counting());
    slow.play(110.0, 12);
    assert!(slow.engine.is_tuned());
    let mut instant = Player::with(|engine| engine.set_lock_delay(0.0));
    instant.play(110.0, 3);
    assert!(instant.engine.is_tuned());
    instant.engine.set_lock_delay(9.0);
    assert_eq!(instant.engine.lock_delay(), 3.0);
    instant.engine.set_lock_delay(-1.0);
    assert_eq!(instant.engine.lock_delay(), 0.0);
}

/// A string chosen stays, until AUTO is back; another tuning forgets it.
#[test]
fn a_string_chosen_stays() {
    let mut player = Player::with(|engine| engine.choose(InstrumentTuning::standard().strings[0]));
    assert!(!player.engine.is_auto());
    assert_eq!(id(player.engine.string()), "6_E2");
    player.play(110.0, 6);
    assert_eq!(id(player.engine.string()), "6_E2");
    assert_eq!(player.engine.cents(), 50.0);
    player.engine.set_auto(true);
    assert_eq!(player.engine.target(), None);
    player.play(110.0, 20);
    assert!(player.engine.is_tuned());
    player.engine.set_tuning(&InstrumentTuning::ukulele()[0]);
    assert!(!player.engine.is_tuned() && player.engine.string().is_none());
}

#[test]
fn silence_ends_the_note_after_six_frames() {
    let mut player = Player::new();
    player.play(112.0, 4);
    player.silence(6);
    assert!(player.engine.is_hearing());
    player.silence(1);
    assert!(!player.engine.is_hearing() && player.engine.frequency() == 0.0);
    // A very soft sound is nothing.
    player.play_as(112.0, 6, false, 0.001);
    assert!(!player.engine.is_hearing());
}

#[test]
fn one_stray_reading_does_not_move_the_needle() {
    let mut player = Player::with(|engine| engine.choose(InstrumentTuning::standard().strings[1]));
    player.play(sharp(110.0, 10.0), 6);
    let before = player.engine.cents();
    player.play(150.0, 1);
    assert!((player.engine.cents() - before).abs() < 0.5);
}

#[test]
fn the_needle_goes_to_its_place_without_passing_it() {
    let mut spring = TunerNeedleSpring::default();
    let highest =
        (0..=125).map(|step| spring.move_to(0.5, 0.3, f64::from(step) * 0.016)).fold(0.0, |a: f64, b| a.max(b));
    assert!((spring.position() - 0.5).abs() < 0.001 && highest <= 0.5 + 1e-9 && spring.is_at_rest(0.5));
}
