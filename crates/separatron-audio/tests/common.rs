#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// Writes a 32-bit float WAV file where `sample(frame, channel)` gives each sample.
pub fn write_wav(path: &Path, rate: u32, channels: u16, seconds: f64, sample: impl Fn(usize, usize) -> f32) {
    let spec =
        hound::WavSpec { channels, sample_rate: rate, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    let frames = (seconds * f64::from(rate)).round() as usize;
    for frame in 0..frames {
        for channel in 0..usize::from(channels) {
            writer.write_sample(sample(frame, channel)).unwrap();
        }
    }
    writer.finalize().unwrap();
}

/// A sine wave file, the same on every channel.
pub fn sine(dir: &Path, name: &str, rate: u32, channels: u16, seconds: f64, hz: f64, level: f32) -> PathBuf {
    let path = dir.join(name);
    write_wav(&path, rate, channels, seconds, |frame, _| {
        level * (2.0 * std::f64::consts::PI * hz * frame as f64 / f64::from(rate)).sin() as f32
    });
    path
}

/// A file of one constant value per channel.
pub fn constant(dir: &Path, name: &str, rate: u32, seconds: f64, values: [f32; 2]) -> PathBuf {
    let path = dir.join(name);
    write_wav(&path, rate, 2, seconds, |_, channel| values[channel]);
    path
}

/// The frequency of a stereo signal's left side, from its zero crossings.
pub fn frequency(stereo: &[f32], rate: u32) -> f64 {
    let left: Vec<f32> = stereo.as_chunks::<2>().0.iter().map(|frame| frame[0]).collect();
    let crossings = left.windows(2).filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count();
    crossings as f64 * f64::from(rate) / left.len() as f64
}

/// Root mean square of a block.
pub fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}
