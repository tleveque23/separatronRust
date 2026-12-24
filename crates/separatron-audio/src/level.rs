//! What the device callback does to the mix after the master volume: measures its level for the meter,
//! then keeps it under full scale with a limiter, so a volume above 100 % squeezes the loudest moments
//! instead of distorting them.

use std::sync::atomic::{AtomicU32, Ordering};

/// The highest sample of each channel since the screen last looked. Written by the device callback (one
/// atomic max per channel and callback), taken by the screen about 30 times a second.
#[derive(Default)]
pub struct LevelTap {
    /// Amplitudes as f32 bits: for numbers of the same sign, from 0 up, the bits order as the numbers do.
    left: AtomicU32,
    right: AtomicU32,
}

impl LevelTap {
    /// Adds the highest amplitude of a block of each channel.
    pub fn record(&self, left: f32, right: f32) {
        if left.is_finite() {
            self.left.fetch_max(left.abs().to_bits(), Ordering::Relaxed);
        }
        if right.is_finite() {
            self.right.fetch_max(right.abs().to_bits(), Ordering::Relaxed);
        }
    }

    /// The highest amplitude of each channel since the last call, and starts again from silence.
    pub fn take(&self) -> (f32, f32) {
        (f32::from_bits(self.left.swap(0, Ordering::Relaxed)), f32::from_bits(self.right.swap(0, Ordering::Relaxed)))
    }
}

/// A peak limiter for the output: never lets a sample past `CEILING`; lowers both channels together at
/// once, and lets them come back up in about a tenth of a second. Below the ceiling it changes nothing.
pub struct Limiter {
    gain: f32,
    /// How much of the way back to no reduction each frame goes.
    release: f32,
}

impl Limiter {
    /// Just under full scale (-0.2 dB): room for the conversion to the device's format.
    pub const CEILING: f32 = 0.977;
    /// How long the gain takes to come about two thirds of the way back up.
    const RELEASE_SECONDS: f32 = 0.08;

    pub fn new(sample_rate: u32) -> Self {
        let frames = Self::RELEASE_SECONDS * sample_rate.max(1) as f32;
        Self { gain: 1.0, release: 1.0 - (-1.0 / frames).exp() }
    }

    /// One stereo frame.
    #[inline]
    pub fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let left = if left.is_finite() { left } else { 0.0 };
        let right = if right.is_finite() { right } else { 0.0 };
        let peak = left.abs().max(right.abs());
        let needed = if peak > Self::CEILING { Self::CEILING / peak } else { 1.0 };
        if needed < self.gain {
            self.gain = needed;
        } else {
            self.gain += (needed - self.gain) * self.release;
        }
        (left * self.gain, right * self.gain)
    }

    /// How much it lowers the sound now, 0...1 (1: not at all).
    pub fn gain(&self) -> f32 {
        self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tap_keeps_the_highest_sample_until_taken() {
        let tap = LevelTap::default();
        tap.record(0.25, -0.5);
        tap.record(-0.75, 0.1);
        assert_eq!(tap.take(), (0.75, 0.5));
        assert_eq!(tap.take(), (0.0, 0.0));
        tap.record(3.5, 2.0);
        assert_eq!(tap.take(), (3.5, 2.0));
    }

    #[test]
    fn the_limiter_changes_nothing_under_the_ceiling() {
        let mut limiter = Limiter::new(48_000);
        for index in 0..48_000 {
            let sample = 0.9 * (index as f32 * 0.05).sin();
            assert_eq!(limiter.process(sample, -sample), (sample, -sample));
        }
    }

    #[test]
    fn the_limiter_never_lets_a_sample_past_the_ceiling() {
        let mut limiter = Limiter::new(48_000);
        // A sine four times too loud (+12 dB), then softer.
        let mut highest = 0f32;
        for index in 0..48_000 {
            let sample = 4.0 * (index as f32 * 0.05).sin();
            let (left, right) = limiter.process(sample, 0.5 * sample);
            highest = highest.max(left.abs()).max(right.abs());
        }
        assert!(highest <= Limiter::CEILING + 1e-6, "{highest}");
        // Soft again: back to no reduction within half a second.
        for index in 0..24_000 {
            limiter.process(0.1 * (index as f32 * 0.05).sin(), 0.0);
        }
        assert!(limiter.gain() > 0.99, "{}", limiter.gain());
    }
}
