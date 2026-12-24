//! Reads an audio file as stereo frames (symphonia): WAV, FLAC, MP3, AAC/M4A, ALAC, AIFF, Ogg Vorbis.

use crate::AudioError;
use crate::resample::Linear;
use std::fs::File;
use std::path::{Path, PathBuf};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};

/// One audio file, decoded a block at a time into interleaved stereo `f32`.
/// A mono file plays on both sides; a file with more channels keeps its first two.
pub struct TrackReader {
    path: PathBuf,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    sample_rate: u32,
    duration: f64,
    /// Decoded frames not read yet, interleaved stereo, from `pending_start`.
    pending: Vec<f32>,
    pending_start: usize,
    decoded: Vec<f32>,
    /// After a seek, frames before this time (seconds) are dropped.
    skip_before: Option<f64>,
    finished: bool,
    /// When the mix runs at another rate than the file.
    resampler: Option<Linear>,
    resampled: Vec<f32>,
    native: Vec<f32>,
}

impl TrackReader {
    pub fn open(path: &Path) -> Result<Self, AudioError> {
        let fail = |detail: String| AudioError::Open { path: path.to_owned(), detail };
        let file = File::open(path).map_err(|error| fail(error.to_string()))?;
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|ext| ext.to_str()) {
            hint.with_extension(extension);
        }
        let format = symphonia::default::get_probe()
            .probe(&hint, stream, FormatOptions::default(), MetadataOptions::default())
            .map_err(|error| fail(error.to_string()))?;
        let track = format
            .default_track(TrackType::Audio)
            .or_else(|| format.first_track(TrackType::Audio))
            .ok_or_else(|| fail("no audio track".to_owned()))?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|params| params.audio())
            .ok_or_else(|| fail("unknown audio format".to_owned()))?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|error| fail(error.to_string()))?;
        let sample_rate =
            params.sample_rate.filter(|rate| *rate >= 100).ok_or_else(|| fail("invalid sample rate".to_owned()))?;
        let time_base = track.time_base;
        let duration = match (track.num_frames, track.duration, time_base) {
            (Some(frames), _, _) => frames as f64 / f64::from(sample_rate),
            (None, Some(duration), Some(base)) => base.calc_duration(duration).map(|t| t.as_secs_f64()).unwrap_or(0.0),
            _ => 0.0,
        };
        let track_id = track.id;
        Ok(Self {
            path: path.to_owned(),
            format,
            decoder,
            track_id,
            time_base,
            sample_rate,
            duration,
            pending: Vec::new(),
            pending_start: 0,
            decoded: Vec::new(),
            skip_before: None,
            finished: false,
            resampler: None,
            resampled: Vec::new(),
            native: Vec::new(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The file's own rate.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Length in seconds, as the file says (0 when it doesn't).
    pub fn duration(&self) -> f64 {
        self.duration
    }

    /// Reads at `rate` from now on, converting when the file runs at another rate.
    pub fn set_output_rate(&mut self, rate: u32) {
        self.resampler = (rate != self.sample_rate).then(|| Linear::new(self.sample_rate, rate));
        self.resampled.clear();
    }

    /// Goes to a time in seconds. The next frame read is the one at that time.
    pub fn seek(&mut self, seconds: f64) -> Result<(), AudioError> {
        let seconds = seconds.max(0.0);
        self.pending.clear();
        self.pending_start = 0;
        self.resampled.clear();
        if let Some(resampler) = &mut self.resampler {
            resampler.reset();
        }
        self.finished = false;
        let time = Time::try_from_secs_f64(seconds).unwrap_or_default();
        let result = self.format.seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track_id) });
        self.decoder.reset();
        match result {
            Ok(_) => {
                self.skip_before = Some(seconds);
                Ok(())
            }
            // Past the end: nothing left to play.
            Err(SymphoniaError::SeekError(_)) if seconds >= self.duration && self.duration > 0.0 => {
                self.finished = true;
                Ok(())
            }
            Err(error) => {
                self.finished = true;
                Err(AudioError::Decode { path: self.path.clone(), detail: error.to_string() })
            }
        }
    }

    /// Fills `out` (interleaved stereo) and returns how many frames came from the file.
    /// After the end of the file the rest is silence.
    pub fn read(&mut self, out: &mut [f32]) -> usize {
        if self.resampler.is_none() {
            return self.read_native(out);
        }
        let wanted = out.len();
        while self.resampled.len() < wanted {
            let mut native = std::mem::take(&mut self.native);
            native.resize(2 * 1_024, 0.0);
            let frames = self.read_native(&mut native);
            if frames == 0 {
                self.native = native;
                break;
            }
            if let Some(resampler) = &mut self.resampler {
                resampler.process(&native[..2 * frames], &mut self.resampled);
            }
            self.native = native;
        }
        let available = self.resampled.len().min(wanted);
        out[..available].copy_from_slice(&self.resampled[..available]);
        out[available..].fill(0.0);
        self.resampled.drain(..available);
        available / 2
    }

    fn read_native(&mut self, out: &mut [f32]) -> usize {
        let mut filled = 0;
        while filled < out.len() {
            if self.pending_start >= self.pending.len() && !self.decode_next() {
                break;
            }
            let available = self.pending.len() - self.pending_start;
            let count = available.min(out.len() - filled);
            out[filled..filled + count].copy_from_slice(&self.pending[self.pending_start..self.pending_start + count]);
            self.pending_start += count;
            filled += count;
        }
        out[filled..].fill(0.0);
        filled / 2
    }

    /// Decodes the next packet into `pending`. False at the end of the file.
    fn decode_next(&mut self) -> bool {
        self.pending.clear();
        self.pending_start = 0;
        while !self.finished {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    self.finished = true;
                    break;
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                // A damaged end of file ends the track.
                Err(_) => {
                    self.finished = true;
                    break;
                }
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let buffer = match self.decoder.decode(&packet) {
                Ok(buffer) => buffer,
                // A damaged packet is skipped.
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(_) => {
                    self.finished = true;
                    break;
                }
            };
            let channels = buffer.spec().channels().count().max(1);
            let frames = buffer.frames();
            buffer.copy_to_vec_interleaved::<f32>(&mut self.decoded);
            let mut skip = 0;
            if let Some(target) = self.skip_before.take() {
                let start = self
                    .time_base
                    .and_then(|base| base.calc_time(packet.pts))
                    .map(|time| time.as_secs_f64())
                    .unwrap_or(target);
                skip = (((target - start) * f64::from(self.sample_rate)).round().max(0.0) as usize).min(frames);
                if skip == frames {
                    // The whole packet is before the target: keep looking.
                    self.skip_before = Some(target);
                    continue;
                }
            }
            self.pending.reserve(2 * (frames - skip));
            for frame in self.decoded.chunks_exact(channels).skip(skip) {
                let left = frame[0];
                let right = if channels > 1 { frame[1] } else { left };
                self.pending.push(left);
                self.pending.push(right);
            }
            if !self.pending.is_empty() {
                return true;
            }
        }
        false
    }
}
