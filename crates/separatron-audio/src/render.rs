//! Turns the tracks of a song into one stereo stream: mixed, then slowed down or sped up without changing
//! the pitch, then the metronome's clicks (after the speed change, so they stay sharp). A loop region
//! plays over and over with no gap. Before the song, when asked, the count ("4, 3, 2, 1"): the renderer gives
//! its frames itself, so the song starts on the exact sample. No audio device here, so the player and the export share it, and
//! tests run it.

use crate::AudioError;
use crate::decode::TrackReader;
use crate::mix::{AtomicF32, TrackControl, add_track};
use crate::stretch::Stretch;
use separatron_core::{Beat, CountIn, LoopRegion, MetronomeSound, MixRules, PlaybackSpeed, TempoRules};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The metronome's switch and gain, read by the audio thread without locks.
#[derive(Debug, Default)]
pub struct MetronomeControl {
    pub on: AtomicBool,
    /// 0...1, the gain from `MixRules::gain`.
    pub gain: AtomicF32,
}

/// The metronome as the renderer plays it: its beats, its sound, and the click being played.
struct Clicks {
    control: Arc<MetronomeControl>,
    beats: Vec<Beat>,
    sound: MetronomeSound,
    normal: Vec<f32>,
    accent: Vec<f32>,
    /// The click being played: accented or not, and the next sample of it.
    playing: Option<(bool, usize)>,
}

impl Clicks {
    fn new(sample_rate: u32) -> Self {
        let mut clicks = Self {
            control: Arc::new(MetronomeControl::default()),
            beats: Vec::new(),
            sound: MetronomeSound::default(),
            normal: Vec::new(),
            accent: Vec::new(),
            playing: None,
        };
        clicks.set_sound(MetronomeSound::default(), sample_rate);
        clicks
    }

    fn set_sound(&mut self, sound: MetronomeSound, sample_rate: u32) {
        self.sound = sound;
        self.normal = sound.samples(f64::from(sample_rate), false);
        self.accent = sound.samples(f64::from(sample_rate), true);
        self.playing = None;
    }

    /// Adds the rest of the click being played into `out` (interleaved stereo), from a frame on.
    fn play_into(&mut self, out: &mut [f32], from: usize, gain: f32) {
        let Some((accent, mut next)) = self.playing else { return };
        let samples = if accent { &self.accent } else { &self.normal };
        for frame in out.as_chunks_mut::<2>().0.iter_mut().skip(from) {
            let Some(sample) = samples.get(next) else { break };
            frame[0] += sample * gain;
            frame[1] += sample * gain;
            next += 1;
        }
        self.playing = (next < samples.len()).then_some((accent, next));
    }
}

/// The count before the song as the renderer plays it.
struct Counting {
    count: CountIn,
    /// Seconds of silence before its first click.
    lead_in: f64,
    /// Output frames from the start of the count, the silence before its first click included, to the song.
    length: usize,
    /// Output frames given since then, the song's included.
    given: usize,
    /// The frame each click starts on, and whether it is the last one.
    clicks: Vec<(usize, bool)>,
    normal: Vec<f32>,
    last: Vec<f32>,
}

impl Counting {
    fn new(count: CountIn, lead_in: f64, sample_rate: u32) -> Self {
        let rate = f64::from(sample_rate);
        let frame = |seconds: f64| ((lead_in + seconds) * rate).round() as usize;
        Self {
            length: frame(count.length()),
            given: 0,
            clicks: count.clicks().iter().map(|click| (frame(click.time), click.is_last)).collect(),
            normal: CountIn::samples(rate, false),
            last: CountIn::samples(rate, true),
            count,
            lead_in,
        }
    }

    /// Adds the clicks heard in the next frames into `out` (interleaved stereo), then moves on. The end of the
    /// last one may ring over the song.
    fn play_into(&mut self, out: &mut [f32], gain: f32) {
        let frames = out.len() / 2;
        for (start, is_last) in &self.clicks {
            let samples = if *is_last { &self.last } else { &self.normal };
            let from = (*start).max(self.given);
            let to = (start + samples.len()).min(self.given + frames);
            for frame in from..to {
                let sample = samples[frame - start] * gain;
                out[2 * (frame - self.given)] += sample;
                out[2 * (frame - self.given) + 1] += sample;
            }
        }
        self.given += frames;
    }
}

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
    /// Played over and over; `None`: the song to its end.
    loop_region: Option<LoopRegion>,
    /// Seconds in the song of the next frame `render` gives (wrapped by the loop).
    output_position: f64,
    clicks: Clicks,
    counting: Option<Counting>,
    count_gain: Arc<AtomicF32>,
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
            loop_region: None,
            output_position: 0.0,
            clicks: Clicks::new(sample_rate),
            counting: None,
            count_gain: Arc::new(AtomicF32::new(1.0)),
        }
    }

    /// The count's gain, shared with the player.
    pub fn set_count_gain(&mut self, gain: Arc<AtomicF32>) {
        self.count_gain = gain;
    }

    /// Counts `bars` bars of the song's beats before the next frame of the song, after `lead_in` seconds of
    /// silence. A seek calls it off.
    pub fn start_count(&mut self, bars: usize, lead_in: f64) {
        let count = CountIn::new(&self.clicks.beats, self.position(), self.rate, bars);
        self.counting = Some(Counting::new(count, lead_in, self.sample_rate));
    }

    /// The count, and how many seconds after its first click the next frame `render` gives is (below 0 in the
    /// silence before it). It goes on once the song plays, until the next seek.
    pub fn count(&self) -> Option<(&CountIn, f64)> {
        let counting = self.counting.as_ref()?;
        Some((&counting.count, counting.given as f64 / f64::from(self.sample_rate) - counting.lead_in))
    }

    /// Plays this part of the song over and over, or the song to its end with `None`. Seek after.
    pub fn set_loop(&mut self, region: Option<LoopRegion>) {
        self.loop_region = region;
    }

    pub fn loop_region(&self) -> Option<LoopRegion> {
        self.loop_region
    }

    /// The metronome's switch and gain, shared with the player.
    pub fn set_metronome_control(&mut self, control: Arc<MetronomeControl>) {
        self.clicks.control = control;
    }

    /// The beats the metronome clicks on (`TempoRules::grid`).
    pub fn set_metronome_beats(&mut self, beats: Vec<Beat>) {
        self.clicks.beats = beats;
    }

    pub fn set_metronome_sound(&mut self, sound: MetronomeSound) {
        if sound != self.clicks.sound {
            self.clicks.set_sound(sound, self.sample_rate);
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
        if self.loop_region.is_some() {
            return MixRules::clamp(self.output_position, self.duration);
        }
        MixRules::clamp(self.input_position - self.latency_seconds(), self.duration)
    }

    /// True once everything up to the end of the longest track was given. Never with a loop.
    pub fn is_finished(&self) -> bool {
        self.loop_region.is_none() && self.input_position - self.latency_seconds() >= self.duration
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
        if (rate - self.rate).abs() < 1e-9 {
            return Ok(());
        }
        let was_normal = self.stretch.is_none();
        let position = self.position();
        self.rate = rate;
        let is_normal = (rate - PlaybackSpeed::NORMAL).abs() < 1e-9;
        if was_normal != is_normal || self.loop_region.is_some() {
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
        self.clicks.playing = None;
        self.counting = None;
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
            self.render_mix(&mut skipped);
            if self.loop_region.is_none() {
                self.input_position = seconds + self.latency_seconds();
            }
        }
        self.output_position = seconds;
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Fills `out` (interleaved stereo) with the next frames: the count when there is one, then the mix and
    /// the metronome's clicks.
    pub fn render(&mut self, out: &mut [f32]) {
        let counted = self.counting.as_ref().map_or(0, |counting| counting.length.saturating_sub(counting.given));
        let (silence, song) = out.split_at_mut(2 * counted.min(out.len() / 2));
        silence.fill(0.0);
        if !song.is_empty() {
            self.render_mix(song);
            self.add_clicks(song);
        }
        if let Some(counting) = &mut self.counting {
            counting.play_into(out, self.count_gain.get());
        }
    }

    /// The clicks of the beats in the next frames, where the song is played at this speed, then moves on.
    fn add_clicks(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        let step = self.rate / f64::from(self.sample_rate);
        let start = self.output_position;
        let length = frames as f64 * step;
        let control = &self.clicks.control;
        let gain = if control.on.load(Ordering::Relaxed) { control.gain.get() } else { 0.0 };
        if gain > 0.0 {
            self.clicks.play_into(out, 0, gain);
            let mut hits = Vec::new();
            for (from, to, offset) in LoopRegion::spans(self.loop_region.as_ref(), start, length) {
                for beat in TempoRules::beats_between(from, to, &self.clicks.beats) {
                    let frame = ((offset + beat.time - from) / step) as usize;
                    if frame < frames {
                        hits.push((frame, beat.is_downbeat));
                    }
                }
            }
            for (frame, accent) in hits {
                self.clicks.playing = Some((accent, 0));
                self.clicks.play_into(out, frame, gain);
            }
        } else {
            self.clicks.playing = None;
        }
        let end = start + length;
        self.output_position = match self.loop_region {
            Some(region) if start >= region.start() => region.wrap(end),
            _ => end,
        };
    }

    /// The mix of the tracks at this speed, without the clicks.
    fn render_mix(&mut self, out: &mut [f32]) {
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

    /// Reads the next frames of every track and adds them up into `out`. At the end of the loop, the
    /// tracks go back to its start in the same block: no gap.
    fn mix_input(&mut self, out: &mut [f32]) {
        let Some(region) = self.loop_region else {
            self.mix_tracks(out);
            return;
        };
        let rate = f64::from(self.sample_rate);
        let frames = out.len() / 2;
        let mut done = 0;
        while done < frames {
            let left = ((region.end() - self.input_position) * rate).round();
            if left < 1.0 {
                for track in &mut self.tracks {
                    let _ = track.seek(region.start());
                }
                self.input_position = region.start();
                continue;
            }
            let count = (left as usize).min(frames - done);
            self.mix_tracks(&mut out[2 * done..2 * (done + count)]);
            done += count;
        }
    }

    /// Reads the next frames of every track and adds them up into `out`.
    fn mix_tracks(&mut self, out: &mut [f32]) {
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
