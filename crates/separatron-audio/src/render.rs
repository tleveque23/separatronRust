//! Turns the tracks of a song into one stereo stream: mixed, then slowed down or sped up without changing
//! the pitch. No audio device here, so the player and the export share it, and tests run it.

use crate::AudioError;
use crate::decode::TrackReader;
use crate::mix::{TrackControl, add_track};
use crate::stretch::Stretch;
use separatron_core::{MixRules, PlaybackSpeed};
use std::sync::Arc;

/// A track to play or export, and how it sounds.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackSource {
    /// Shown when the file can't be opened ("Bass", or the imported file's name).
    pub name: String,
    pub path: std::path::PathBuf,
    /// 0...1, the gain from `MixRules::gain`.
    pub gain: f32,
    /// -1...1
    pub pan: f32,
}

/// The tracks of a song that could be opened, and the names of those that could not.
pub struct OpenedTracks {
    pub readers: Vec<TrackReader>,
    /// One per reader.
    pub controls: Vec<Arc<TrackControl>>,
    /// One per source, in the order given; `None` for a file that could not be opened.
    pub by_source: Vec<Option<Arc<TrackControl>>>,
    pub missing: Vec<String>,
}

impl OpenedTracks {
    pub fn open(sources: &[TrackSource]) -> Self {
        let mut opened = Self { readers: Vec::new(), controls: Vec::new(), by_source: Vec::new(), missing: Vec::new() };
        for source in sources {
            match TrackReader::open(&source.path) {
                Ok(reader) => {
                    let control = Arc::new(TrackControl::new(source.gain, source.pan));
                    opened.readers.push(reader);
                    opened.controls.push(Arc::clone(&control));
                    opened.by_source.push(Some(control));
                }
                Err(_) => {
                    opened.missing.push(source.name.clone());
                    opened.by_source.push(None);
                }
            }
        }
        opened
    }
}

/// Mixes tracks into interleaved stereo at the rate of the fastest file.
pub struct Renderer {
    tracks: Vec<TrackReader>,
    controls: Vec<Arc<TrackControl>>,
    sample_rate: u32,
    duration: f64,
    rate: f64,
    /// Only when the speed isn't normal: at 100 % the mix goes out untouched.
    stretch: Option<Stretch>,
    /// Seconds of the next input frame the tracks give.
    input_position: f64,
    /// Fraction of an input frame carried to the next block, so speeds average out exactly.
    carry: f64,
    track_buffer: Vec<f32>,
    input_buffer: Vec<f32>,
}

impl Renderer {
    /// A renderer over open tracks, at the start of the song, at normal speed.
    pub fn new(mut tracks: Vec<TrackReader>, controls: Vec<Arc<TrackControl>>) -> Self {
        assert_eq!(tracks.len(), controls.len(), "one control per track");
        let sample_rate = tracks.iter().map(TrackReader::sample_rate).max().unwrap_or(44_100);
        for track in &mut tracks {
            track.set_output_rate(sample_rate);
        }
        let duration = tracks.iter().map(TrackReader::duration).fold(0.0, f64::max);
        Self {
            tracks,
            controls,
            sample_rate,
            duration,
            rate: PlaybackSpeed::NORMAL,
            stretch: None,
            input_position: 0.0,
            carry: 0.0,
            track_buffer: Vec::new(),
            input_buffer: Vec::new(),
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The song's length in seconds: its longest track.
    pub fn duration(&self) -> f64 {
        self.duration
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }

    pub fn has_tracks(&self) -> bool {
        !self.tracks.is_empty()
    }

    /// Seconds in the song of the next frame `render` gives.
    pub fn position(&self) -> f64 {
        MixRules::clamp(self.input_position - self.latency_seconds(), self.duration)
    }

    /// True once everything up to the end of the longest track was given.
    pub fn is_finished(&self) -> bool {
        self.input_position - self.latency_seconds() >= self.duration
    }

    /// How far the input runs ahead of what comes out of the stretch, in seconds.
    fn latency_seconds(&self) -> f64 {
        match &self.stretch {
            Some(stretch) => {
                (stretch.input_latency() as f64 + stretch.output_latency() as f64 * self.rate)
                    / f64::from(self.sample_rate)
            }
            None => 0.0,
        }
    }

    /// Changes the speed (`PlaybackSpeed`), keeping the pitch. Playback carries on from the same place.
    pub fn set_rate(&mut self, rate: f64) -> Result<(), AudioError> {
        let rate = PlaybackSpeed::snapped(rate);
        let was_normal = self.stretch.is_none();
        let position = self.position();
        self.rate = rate;
        let is_normal = (rate - PlaybackSpeed::NORMAL).abs() < 1e-9;
        if was_normal != is_normal {
            self.seek(position)?;
        }
        Ok(())
    }

    /// Goes to a time in seconds; the next frame rendered is the one there.
    pub fn seek(&mut self, seconds: f64) -> Result<(), AudioError> {
        let seconds = MixRules::clamp(seconds, self.duration);
        let mut first_error = None;
        for track in &mut self.tracks {
            if let Err(error) = track.seek(seconds) {
                first_error.get_or_insert(error);
            }
        }
        self.input_position = seconds;
        self.carry = 0.0;
        if (self.rate - PlaybackSpeed::NORMAL).abs() < 1e-9 {
            self.stretch = None;
        } else {
            let mut stretch = self.stretch.take().unwrap_or_else(|| Stretch::new(2, self.sample_rate));
            stretch.reset();
            // Give the stretch the audio from here, so the processing time is here and starts without a fade in.
            let mut preroll = vec![0.0; 2 * stretch.input_latency()];
            self.mix_input(&mut preroll);
            stretch.seek(&preroll, self.rate);
            // Its first `output_latency` frames are from before here: play them silently.
            let mut skipped = vec![0.0; 2 * stretch.output_latency()];
            self.stretch = Some(stretch);
            self.render(&mut skipped);
            self.input_position = seconds + self.latency_seconds();
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Fills `out` (interleaved stereo) with the next frames of the mix.
    pub fn render(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        match self.stretch.take() {
            None => self.mix_input(out),
            Some(mut stretch) => {
                let wanted = frames as f64 * self.rate + self.carry;
                let input_frames = wanted.floor() as usize;
                self.carry = wanted - input_frames as f64;
                let mut input = std::mem::take(&mut self.input_buffer);
                input.resize(2 * input_frames, 0.0);
                self.mix_input(&mut input);
                stretch.process(&input, out);
                self.input_buffer = input;
                self.stretch = Some(stretch);
            }
        }
    }

    /// Reads the next frames of every track and adds them up into `out`.
    fn mix_input(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let mut buffer = std::mem::take(&mut self.track_buffer);
        buffer.resize(out.len(), 0.0);
        for (track, control) in self.tracks.iter_mut().zip(&self.controls) {
            // Every track reads, even a silent one, so they stay in step.
            track.read(&mut buffer);
            add_track(out, &buffer, control.gain.get(), control.pan.get());
        }
        self.track_buffer = buffer;
        self.input_position += (out.len() / 2) as f64 / f64::from(self.sample_rate);
    }
}
