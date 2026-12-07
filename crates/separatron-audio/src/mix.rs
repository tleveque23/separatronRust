//! How the tracks add up: gain and pan per track, read by the audio thread without locks.

use std::sync::atomic::{AtomicU32, Ordering};

/// The gains of the left and right sides for a pan from -1 (left) to 1 (right).
/// Tracks are stereo, so pan is a balance: the other side fades out, the near side stays as it is.
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let pan = if pan.is_finite() { pan.clamp(-1.0, 1.0) } else { 0.0 };
    if pan > 0.0 { (1.0 - pan, 1.0) } else { (1.0, 1.0 + pan) }
}

/// Adds `track` (interleaved stereo) into `mix` with a gain and a pan.
pub fn add_track(mix: &mut [f32], track: &[f32], gain: f32, pan: f32) {
    if gain <= 0.0 {
        return;
    }
    let (left, right) = pan_gains(pan);
    let (left, right) = (left * gain, right * gain);
    for (out, frame) in mix.as_chunks_mut::<2>().0.iter_mut().zip(track.as_chunks::<2>().0) {
        out[0] += frame[0] * left;
        out[1] += frame[1] * right;
    }
}

/// A float that one thread writes and the audio thread reads.
#[derive(Debug, Default)]
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn new(value: f32) -> Self {
        Self(AtomicU32::new(value.to_bits()))
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }

    pub fn set(&self, value: f32) {
        self.0.store(value.to_bits(), Ordering::Relaxed)
    }
}

/// The mixer settings of one track as the audio thread reads them.
#[derive(Debug, Default)]
pub struct TrackControl {
    /// 0...1, already through `MixRules::gain` (squared, 0 when the track is off).
    pub gain: AtomicF32,
    /// -1 (left) ... 1 (right)
    pub pan: AtomicF32,
}

impl TrackControl {
    pub fn new(gain: f32, pan: f32) -> Self {
        Self { gain: AtomicF32::new(gain), pan: AtomicF32::new(pan) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pan_is_a_balance() {
        assert_eq!(pan_gains(0.0), (1.0, 1.0));
        assert_eq!(pan_gains(-1.0), (1.0, 0.0));
        assert_eq!(pan_gains(1.0), (0.0, 1.0));
        assert_eq!(pan_gains(0.25), (0.75, 1.0));
        assert_eq!(pan_gains(f32::NAN), (1.0, 1.0));
        assert_eq!(pan_gains(4.0), (0.0, 1.0));
    }

    #[test]
    fn tracks_add_up_with_their_gain_and_pan() {
        let mut mix = vec![0.0; 4];
        add_track(&mut mix, &[1.0, 1.0, 0.5, 0.5], 0.5, 0.0);
        add_track(&mut mix, &[1.0, 1.0, 1.0, 1.0], 1.0, -1.0);
        assert_eq!(mix, vec![1.5, 0.5, 1.25, 0.25]);
        // A track that is off adds nothing.
        add_track(&mut mix, &[9.0; 4], 0.0, 0.0);
        assert_eq!(mix, vec![1.5, 0.5, 1.25, 0.25]);
    }
}
