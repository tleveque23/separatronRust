//! The tuner's signal processing, from FretBinder's `AudioPitchEngine.swift`: the samples of the microphone
//! cut in frames, a band-pass filter, and the McLeod Pitch Method. Port of `TunerPitch.swift`.

use crate::tuner_engine::TunerEngine;
use std::f64::consts::PI;

/// Samples in a frame at 48 kHz: about 85 ms, whatever the rate.
const FRAME_SIZE: usize = 4096;
/// The least height of the highest key maximum for a reading to be trusted (clarity).
const CLARITY: f64 = 0.8;
/// A key maximum is chosen when it reaches this share of the highest one.
const PEAK_SHARE: f64 = 0.9;

pub struct TunerPitch;

impl TunerPitch {
    /// Samples in a frame at a rate, for the same 85 ms.
    pub fn frame_size(rate: f64) -> usize {
        ((FRAME_SIZE as f64 * rate / 48_000.0).round() as usize).max(1024)
    }

    /// Root mean square.
    pub fn level(samples: &[f32]) -> f64 {
        if samples.is_empty() {
            return 0.0;
        }
        (dot(samples, samples) / samples.len() as f64).sqrt()
    }

    /// The frequency in Hz, or `None` when the sound is not clearly periodic. McLeod Pitch Method
    /// (McLeod & Wyvill, "A Smarter Way to Find Pitch", 2005).
    pub fn frequency(samples: &[f32], rate: f64) -> Option<f64> {
        if !rate.is_finite() || rate <= 0.0 {
            return None;
        }
        let count = samples.len();
        let min_lag = ((rate / 1100.0) as usize).max(2);
        let max_lag = (count / 2).min((rate / 60.0) as usize);
        if max_lag <= min_lag.saturating_add(2) {
            return None;
        }

        // The normalized square difference function, 2 r(tau) / m(tau).
        let mut m = 2.0 * dot(samples, samples);
        let nsdf: Vec<f64> = (0..max_lag + 2)
            .map(|tau| {
                if tau > 0 {
                    let (a, b) = (f64::from(samples[tau - 1]), f64::from(samples[count - tau]));
                    m -= a * a + b * b;
                }
                if m > 1e-12 { 2.0 * dot(&samples[..count - tau], &samples[tau..]) / m } else { 0.0 }
            })
            .collect();

        // Key maxima: the highest peak between a rise through zero and the next fall through it.
        let mut maxima: Vec<usize> = Vec::new();
        let mut lag = 1;
        // The lobe around 0.
        while lag <= max_lag && nsdf[lag] > 0.0 {
            lag += 1;
        }
        let mut highest_here = None;
        while lag <= max_lag {
            if nsdf[lag] > 0.0 {
                if lag >= min_lag
                    && nsdf[lag] > nsdf[lag - 1]
                    && nsdf[lag] >= nsdf[lag + 1]
                    && highest_here.is_none_or(|highest: usize| nsdf[lag] > nsdf[highest])
                {
                    highest_here = Some(lag);
                }
            } else {
                maxima.extend(highest_here.take());
            }
            lag += 1;
        }
        maxima.extend(highest_here);

        // Each one between the samples, on a parabola: its lag and its height.
        let peaks: Vec<(f64, f64)> = maxima
            .into_iter()
            .map(|t| {
                let (a, b, c) = (nsdf[t - 1], nsdf[t], nsdf[t + 1]);
                let bend = a - 2.0 * b + c;
                let shift = if bend != 0.0 { 0.5 * (a - c) / bend } else { 0.0 };
                (t as f64 + shift, b - 0.25 * (a - c) * shift)
            })
            .collect();
        // The first one close to the highest: the shortest period, not its multiples, without octave errors.
        let highest = peaks.iter().map(|peak| peak.1).max_by(f64::total_cmp).filter(|highest| *highest >= CLARITY)?;
        let chosen = peaks.iter().find(|peak| peak.1 >= PEAK_SHARE * highest)?;
        let frequency = rate / chosen.0;
        (50.0..=1100.0).contains(&frequency).then_some(frequency)
    }
}

/// The sum of the products, accumulated in f64 lanes to avoid f32/f64 drift in NSDF.
fn dot(a: &[f32], b: &[f32]) -> f64 {
    let mut lanes = [0f64; 4];
    let ((a_chunks, a_rest), (b_chunks, b_rest)) = (a.as_chunks::<4>(), b.as_chunks::<4>());
    let rest: f64 = a_rest.iter().zip(b_rest).map(|(&a, &b)| f64::from(a) * f64::from(b)).sum();
    for (a, b) in a_chunks.iter().zip(b_chunks) {
        for lane in 0..4 {
            lanes[lane] += f64::from(a[lane]) * f64::from(b[lane]);
        }
    }
    lanes.iter().sum::<f64>() + rest
}

#[derive(Debug, Clone)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Biquad {
    /// High-pass, or low-pass.
    fn new(high: bool, cutoff: f64, rate: f64) -> Self {
        let omega = 2.0 * PI * cutoff / rate;
        let cosine = omega.cos();
        let alpha = omega.sin() / std::f64::consts::SQRT_2;
        let a0 = 1.0 + alpha;
        let edge = if high { 1.0 + cosine } else { 1.0 - cosine };
        let b0 = edge / 2.0 / a0;
        Self {
            b0,
            b1: if high { -edge } else { edge } / a0,
            b2: b0,
            a1: -2.0 * cosine / a0,
            a2: (1.0 - alpha) / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    fn next(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        (self.x2, self.x1) = (self.x1, x);
        (self.y2, self.y1) = (self.y1, y);
        y
    }
}

/// Keeps the fundamentals of the strings: a second-order Butterworth high-pass at 65 Hz, then a low-pass at
/// 950 Hz. The state goes on from one frame to the next: the sound is one stream.
#[derive(Debug, Clone)]
pub struct TunerFilter {
    high: Biquad,
    low: Biquad,
}

impl TunerFilter {
    pub fn new(rate: f64) -> Self {
        Self { high: Biquad::new(true, 65.0, rate), low: Biquad::new(false, 950.0, rate) }
    }

    pub fn next(&mut self, sample: f32) -> f32 {
        self.low.next(self.high.next(f64::from(sample))) as f32
    }
}

/// What the tuner heard in one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TunerReading {
    /// The level, 0...1 (RMS, filtered).
    pub level: f64,
    /// In Hz; `None` when no note was clear.
    pub frequency: Option<f64>,
}

/// A new channel is taken only when it is this much louder: two close ones don't alternate.
const CHANNEL_RATIO: f64 = 2.0;

/// Turns the microphone's samples into readings.
#[derive(Debug, Clone)]
pub struct TunerListener {
    channels: usize,
    /// Every such sample is kept (96 and 192 kHz interfaces): the filter leaves nothing near 20 kHz.
    step: usize,
    rate: f64,
    size: usize,
    frames: Vec<Vec<f32>>,
    filters: Vec<TunerFilter>,
    /// The samples since the last one kept.
    skipped: usize,
    channel: usize,
}

impl TunerListener {
    pub fn new(rate: f64, channels: usize) -> Self {
        let channels = channels.max(1);
        let step = ((rate / 44_100.0) as usize).max(1);
        // At most 8: the inputs of an audio interface.
        let heard = channels.min(8);
        // Filtered at the device's rate, before samples are left out.
        let filters = vec![TunerFilter::new(rate); heard];
        let rate = rate / step as f64;
        let size = TunerPitch::frame_size(rate);
        Self {
            channels,
            step,
            rate,
            size,
            frames: vec![Vec::with_capacity(size); heard],
            filters,
            skipped: 0,
            channel: 0,
        }
    }

    /// Takes interleaved samples, of any length, and gives a reading for each full frame.
    pub fn add(&mut self, samples: &[f32]) -> Vec<TunerReading> {
        let mut readings = Vec::new();
        for samples in samples.chunks_exact(self.channels) {
            self.skipped += 1;
            let kept = self.skipped == self.step;
            for ((filter, frame), sample) in self.filters.iter_mut().zip(&mut self.frames).zip(samples) {
                let filtered = filter.next(*sample);
                if kept {
                    frame.push(filtered);
                }
            }
            if kept {
                self.skipped = 0;
                if self.frames[0].len() == self.size {
                    readings.push(self.read());
                    self.frames.iter_mut().for_each(Vec::clear);
                }
            }
        }
        readings
    }

    fn read(&mut self) -> TunerReading {
        let levels: Vec<f64> = self.frames.iter().map(|frame| TunerPitch::level(frame)).collect();
        if let Some(loudest) = (0..levels.len()).max_by(|a, b| levels[*a].total_cmp(&levels[*b]))
            && levels[loudest] > levels[self.channel] * CHANNEL_RATIO
        {
            self.channel = loudest;
        }
        let level = levels[self.channel];
        let frequency = if level < TunerEngine::SILENCE {
            None
        } else {
            TunerPitch::frequency(&self.frames[self.channel], self.rate)
        };
        TunerReading { level, frequency }
    }
}

/// The short bell when a string is in tune: G6 with a soft octave and an inharmonic partial.
pub struct TunerChime;

impl TunerChime {
    pub const DURATION: f64 = 0.65;

    /// Mono samples at a rate, -1...1.
    pub fn samples(rate: u32) -> Vec<f32> {
        let rate = f64::from(rate);
        let frequency = 1567.98;
        (0..(rate * Self::DURATION) as usize)
            .map(|index| {
                let t = index as f64 / rate;
                // 3 ms of attack, a fast decay, 40 ms of release.
                let envelope = (t / 0.003).min(1.0) * (-7.5 * t).exp() * ((Self::DURATION - t) / 0.04).min(1.0);
                let tone = (2.0 * PI * frequency * t).sin() * 0.62
                    + (2.0 * PI * frequency * 2.0 * t).sin() * 0.18
                    + (2.0 * PI * frequency * 2.76 * t).sin() * 0.14 * (-10.0 * t).exp();
                (tone * envelope * 22_000.0 / 32_768.0) as f32
            })
            .collect()
    }
}
