//! Plays every track of a song in sync through the default output device (cpal: WASAPI on Windows, ALSA
//! on Linux, Core Audio on macOS). Port of the Swift app's `MultitrackPlayer`.
//!
//! The audio thread decodes, mixes and stretches a little ahead into a ring buffer; the device callback
//! only copies from it, applies the master volume, and never waits.

use crate::AudioError;
use crate::mix::{AtomicF32, TrackControl};
use crate::render::{MetronomeControl, OpenedTracks, Renderer, TrackSource};
use crate::resample::Linear;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use separatron_core::{Beat, LoopRegion, MetronomeSound, MixRules, PlaybackSpeed};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Frames rendered at a time.
const BLOCK: usize = 512;
/// How long the device may stay silent while playing before the player says it doesn't respond.
const NO_CALLBACK_LIMIT: Duration = Duration::from_millis(1_500);
/// How much audio waits in the ring buffer: about what a change of volume or speed takes to be heard.
const AHEAD_SECONDS: f64 = 0.1;

/// What the player says to the screens, read about 30 times a second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerState {
    /// Seconds from the start, of what is heard now.
    pub position: f64,
    pub duration: f64,
    pub is_playing: bool,
}

/// State shared by the player, its audio thread, and the device callback.
struct Shared {
    playing: AtomicBool,
    looping: AtomicBool,
    /// Seconds, as f64 bits.
    position: AtomicU64,
    master_gain: AtomicF32,
    /// Asked for by the audio thread, done by the callback: empty the ring buffer.
    flush_asked: AtomicU64,
    flush_done: AtomicU64,
    /// The device stopped (unplugged, changed): open it again.
    device_lost: AtomicBool,
    /// Counts the device's callbacks, so the audio thread sees when sound stops reaching it.
    callbacks: AtomicU64,
    /// Why the output can't play, for the transport bar.
    error: Mutex<Option<String>>,
    /// The output chosen by name; `None` or a device that is gone: the system's default.
    device: Mutex<Option<String>>,
}

impl Shared {
    fn position(&self) -> f64 {
        f64::from_bits(self.position.load(Ordering::Relaxed))
    }

    fn set_position(&self, seconds: f64) {
        self.position.store(seconds.to_bits(), Ordering::Relaxed)
    }

    fn set_error(&self, error: Option<String>) {
        *self.error.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = error;
    }
}

enum Command {
    Load(Box<Renderer>),
    Unload,
    Play,
    Pause,
    Seek(f64),
    Rate(f64),
    /// The loop that plays now (the region, the whole song, or none).
    Loop(Option<LoopRegion>),
    Beats(Vec<Beat>),
    Sound(MetronomeSound),
}

/// Plays the tracks of one song in sync, with a volume and pan per track, a loop, and a speed from 50 to
/// 150 % that keeps the pitch. A song with no tracks yet plays its original file.
pub struct Player {
    shared: Arc<Shared>,
    commands: Option<Sender<Command>>,
    thread: Option<JoinHandle<()>>,
    /// One per source given to `load`; `None` for a file that could not be opened.
    controls: Vec<Option<Arc<TrackControl>>>,
    duration: f64,
    rate: f64,
    master_volume: f64,
    /// The part of the song Loop plays, chosen on the time ruler; `None`: the whole song.
    loop_region: Option<LoopRegion>,
    metronome: Arc<MetronomeControl>,
    metronome_volume: f64,
    metronome_sound: MetronomeSound,
    metronome_beats: Vec<Beat>,
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

impl Player {
    pub fn new() -> Self {
        let shared = Arc::new(Shared {
            playing: AtomicBool::new(false),
            looping: AtomicBool::new(false),
            position: AtomicU64::new(0f64.to_bits()),
            master_gain: AtomicF32::new(1.0),
            flush_asked: AtomicU64::new(0),
            flush_done: AtomicU64::new(0),
            device_lost: AtomicBool::new(false),
            callbacks: AtomicU64::new(0),
            error: Mutex::new(None),
            device: Mutex::new(None),
        });
        let (sender, receiver) = mpsc::channel();
        let thread = {
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("separatron-audio".to_owned())
                .spawn(move || AudioThread::new(shared, receiver).run())
                .expect("the audio thread starts")
        };
        Self {
            shared,
            commands: Some(sender),
            thread: Some(thread),
            controls: Vec::new(),
            duration: 0.0,
            rate: PlaybackSpeed::NORMAL,
            master_volume: 1.0,
            loop_region: None,
            metronome: Arc::new(MetronomeControl::default()),
            metronome_volume: 0.0,
            metronome_sound: MetronomeSound::default(),
            metronome_beats: Vec::new(),
        }
    }

    /// Plays through this output (its name, from `output_devices`), or the system's default with `None`.
    pub fn set_output_device(&mut self, name: Option<String>) {
        let mut chosen = self.shared.device.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if *chosen != name {
            *chosen = name;
            // Opened again at the next block, where the sound was.
            self.shared.device_lost.store(true, Ordering::Relaxed);
        }
    }

    fn send(&self, command: Command) {
        if let Some(commands) = &self.commands {
            // The thread only ends with the player.
            let _ = commands.send(command);
        }
    }

    /// Loads the tracks of a song, stopped at the start, or unloads with an empty list.
    /// Returns the names of the tracks whose files could not be opened.
    pub fn load(&mut self, sources: &[TrackSource]) -> Vec<String> {
        self.shared.playing.store(false, Ordering::Relaxed);
        self.shared.set_position(0.0);
        self.shared.set_error(None);
        self.controls.clear();
        self.duration = 0.0;
        self.loop_region = None;
        self.metronome_beats.clear();
        if sources.is_empty() {
            self.send(Command::Unload);
            return Vec::new();
        }
        let opened = OpenedTracks::open(sources);
        self.controls = opened.by_source;
        if opened.readers.is_empty() {
            self.send(Command::Unload);
            return opened.missing;
        }
        let mut renderer = Renderer::new(opened.readers, opened.controls);
        self.duration = renderer.duration();
        renderer.set_metronome_control(Arc::clone(&self.metronome));
        renderer.set_metronome_sound(self.metronome_sound);
        renderer.set_loop(self.active_loop());
        if let Err(error) = renderer.set_rate(self.rate) {
            self.shared.set_error(Some(error.to_string()));
        }
        self.send(Command::Load(Box::new(renderer)));
        opened.missing
    }

    pub fn has_tracks(&self) -> bool {
        self.controls.iter().any(Option::is_some)
    }

    pub fn state(&self) -> PlayerState {
        PlayerState {
            position: self.shared.position(),
            duration: self.duration,
            is_playing: self.shared.playing.load(Ordering::Relaxed),
        }
    }

    pub fn duration(&self) -> f64 {
        self.duration
    }

    pub fn position(&self) -> f64 {
        self.shared.position()
    }

    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Relaxed)
    }

    /// Why the output can't play, once; `None` when it plays.
    pub fn error(&self) -> Option<String> {
        self.shared.error.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    pub fn toggle_playback(&mut self) {
        if self.is_playing() { self.pause() } else { self.play() }
    }

    pub fn play(&mut self) {
        if !self.has_tracks() || self.is_playing() {
            return;
        }
        match self.active_loop() {
            // Before the loop, playback goes on into it; after it, it starts at its start.
            Some(region) if self.position() >= region.end() - 0.01 => self.seek(region.start()),
            Some(_) => {}
            None if self.position() >= self.duration - 0.05 => self.seek(0.0),
            None => {}
        }
        self.shared.playing.store(true, Ordering::Relaxed);
        self.send(Command::Play);
    }

    pub fn pause(&mut self) {
        if !self.is_playing() {
            return;
        }
        self.shared.playing.store(false, Ordering::Relaxed);
        self.send(Command::Pause);
    }

    /// Moves the playhead. Playback carries on from there if it was running.
    pub fn seek(&mut self, seconds: f64) {
        let seconds = MixRules::clamp(seconds, self.duration);
        self.shared.set_position(seconds);
        self.send(Command::Seek(seconds));
    }

    pub fn skip(&mut self, seconds: f64) {
        self.seek(self.position() + seconds);
    }

    pub fn return_to_start(&mut self) {
        self.seek(0.0);
    }

    pub fn is_looping(&self) -> bool {
        self.shared.looping.load(Ordering::Relaxed)
    }

    /// Loop: plays the loop region over and over, or the whole song without one.
    pub fn set_looping(&mut self, looping: bool) {
        if looping != self.is_looping() {
            self.shared.looping.store(looping, Ordering::Relaxed);
            self.send(Command::Loop(self.active_loop()));
        }
    }

    /// The part of the song Loop plays; `None`: the whole song.
    pub fn loop_region(&self) -> Option<LoopRegion> {
        self.loop_region
    }

    pub fn set_loop_region(&mut self, region: Option<LoopRegion>) {
        if region != self.loop_region {
            self.loop_region = region;
            if self.is_looping() {
                self.send(Command::Loop(self.active_loop()));
            }
        }
    }

    /// What Loop plays now: the loop region, the whole song, or nothing with Loop off.
    pub fn active_loop(&self) -> Option<LoopRegion> {
        if !self.is_looping() {
            return None;
        }
        self.loop_region.or_else(|| LoopRegion::new(0.0, self.duration, self.duration))
    }

    /// The metronome track: its switch, volume (0...1, squared like a track's), sound, and beats.
    pub fn metronome_on(&self) -> bool {
        self.metronome.on.load(Ordering::Relaxed)
    }

    pub fn set_metronome_on(&mut self, on: bool) {
        self.metronome.on.store(on, Ordering::Relaxed);
    }

    pub fn metronome_volume(&self) -> f64 {
        self.metronome_volume
    }

    pub fn set_metronome_volume(&mut self, volume: f64) {
        self.metronome_volume = volume.clamp(0.0, 1.0);
        self.metronome.gain.set(MixRules::gain(self.metronome_volume, false) as f32);
    }

    pub fn metronome_sound(&self) -> MetronomeSound {
        self.metronome_sound
    }

    pub fn set_metronome_sound(&mut self, sound: MetronomeSound) {
        if sound != self.metronome_sound {
            self.metronome_sound = sound;
            self.send(Command::Sound(sound));
        }
    }

    pub fn metronome_beats(&self) -> &[Beat] {
        &self.metronome_beats
    }

    /// The beats the metronome clicks on (`TempoRules::grid`), for the song loaded.
    pub fn set_metronome_beats(&mut self, beats: Vec<Beat>) {
        if beats != self.metronome_beats {
            self.metronome_beats = beats.clone();
            self.send(Command::Beats(beats));
        }
    }

    /// Playback speed, 1 is normal (`PlaybackSpeed`). The pitch stays the same.
    pub fn rate(&self) -> f64 {
        self.rate
    }

    pub fn set_rate(&mut self, rate: f64) {
        self.rate = PlaybackSpeed::snapped(rate);
        self.send(Command::Rate(self.rate));
    }

    /// The volume of the whole mix, 0...1, squared like a track's.
    pub fn master_volume(&self) -> f64 {
        self.master_volume
    }

    pub fn set_master_volume(&mut self, volume: f64) {
        self.master_volume = volume.clamp(0.0, 1.0);
        self.shared.master_gain.set(MixRules::gain(self.master_volume, false) as f32);
    }

    /// The mixer settings of the track at `index` in the list given to `load`.
    pub fn set_track(&mut self, index: usize, volume: f64, pan: f64, is_muted: bool) {
        if let Some(Some(control)) = self.controls.get(index) {
            control.gain.set(MixRules::gain(volume, is_muted) as f32);
            control.pan.set(pan.clamp(-1.0, 1.0) as f32);
        }
    }

    /// The gain a track gets right now, for tests.
    pub fn gain(&self, index: usize) -> Option<f32> {
        self.controls.get(index).and_then(Option::as_ref).map(|control| control.gain.get())
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.playing.store(false, Ordering::Relaxed);
        // Closing the channel ends the thread.
        self.commands = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The output device as the audio thread holds it.
struct Output {
    /// Dropping it stops the device.
    _stream: cpal::Stream,
    producer: rtrb::Producer<f32>,
    capacity: usize,
    sample_rate: u32,
    /// The rate of the mix it was opened for: a song at another rate needs another output.
    mix_rate: u32,
    /// When the device doesn't run at the mix's rate.
    resampler: Option<Linear>,
    /// The callback count last seen, and when it last changed.
    heartbeat: (u64, Instant),
}

struct AudioThread {
    shared: Arc<Shared>,
    commands: Receiver<Command>,
    renderer: Option<Box<Renderer>>,
    output: Option<Output>,
    block: Vec<f32>,
    converted: Vec<f32>,
}

impl AudioThread {
    fn new(shared: Arc<Shared>, commands: Receiver<Command>) -> Self {
        Self { shared, commands, renderer: None, output: None, block: vec![0.0; 2 * BLOCK], converted: Vec::new() }
    }

    fn run(mut self) {
        loop {
            let busy = self.shared.playing.load(Ordering::Relaxed) && self.renderer.is_some();
            let wait = if busy { Duration::from_millis(4) } else { Duration::from_millis(50) };
            match self.commands.recv_timeout(wait) {
                Ok(command) => self.handle(command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            while let Ok(command) = self.commands.try_recv() {
                self.handle(command);
            }
            if self.shared.device_lost.swap(false, Ordering::Relaxed) {
                // The device changed or went away: carry on from where we were on the new default one.
                self.output = None;
                if self.shared.playing.load(Ordering::Relaxed) {
                    let position = self.shared.position();
                    self.restart(position);
                    self.ensure_output();
                }
            }
            if self.shared.playing.load(Ordering::Relaxed) {
                self.fill();
                self.check_heartbeat();
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Load(renderer) => {
                self.flush();
                // Opened for a song at another rate, the device would play this one too slow or too fast.
                if self.output.as_ref().is_some_and(|output| output.mix_rate != renderer.sample_rate()) {
                    self.output = None;
                }
                self.renderer = Some(renderer);
            }
            Command::Unload => {
                self.flush();
                self.renderer = None;
                // Lets the device sleep.
                self.output = None;
            }
            Command::Play => {
                if self.renderer.is_none() {
                    self.shared.playing.store(false, Ordering::Relaxed);
                    return;
                }
                self.ensure_output();
            }
            Command::Pause => {
                // Carry on later from what was heard, not from what was rendered ahead.
                let position = self.shared.position();
                self.flush();
                self.restart(position);
            }
            Command::Seek(seconds) => {
                self.flush();
                self.restart(seconds);
            }
            Command::Loop(region) => {
                let Some(renderer) = &mut self.renderer else { return };
                renderer.set_loop(region);
                // From what is heard, not from what was rendered ahead; after the loop, at its start.
                let position = self.shared.position();
                let target = match region {
                    Some(region) if position >= region.end() - 0.01 => region.start(),
                    _ => position,
                };
                self.flush();
                self.restart(target);
            }
            Command::Beats(beats) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.set_metronome_beats(beats);
                }
            }
            Command::Sound(sound) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.set_metronome_sound(sound);
                }
            }
            Command::Rate(rate) => {
                if let Some(renderer) = &mut self.renderer
                    && let Err(error) = renderer.set_rate(rate)
                {
                    self.shared.set_error(Some(error.to_string()));
                }
            }
        }
    }

    fn restart(&mut self, seconds: f64) {
        if let Some(renderer) = &mut self.renderer {
            if let Err(error) = renderer.seek(seconds) {
                self.shared.set_error(Some(error.to_string()));
            }
            self.shared.set_position(renderer.position());
        }
        if let Some(resampler) = self.output.as_mut().and_then(|output| output.resampler.as_mut()) {
            resampler.reset();
        }
    }

    fn ensure_output(&mut self) {
        if self.output.is_some() {
            return;
        }
        let rate = self.renderer.as_ref().map(|renderer| renderer.sample_rate()).unwrap_or(44_100);
        match open_output(&self.shared, rate) {
            Ok(output) => {
                self.shared.set_error(None);
                self.output = Some(output);
            }
            Err(error) => {
                self.shared.playing.store(false, Ordering::Relaxed);
                self.shared.set_error(Some(error.to_string()));
            }
        }
    }

    /// Empties the ring buffer: the callback drops what is in it.
    fn flush(&mut self) {
        if self.output.is_none() {
            return;
        }
        let asked = self.shared.flush_asked.fetch_add(1, Ordering::AcqRel) + 1;
        let deadline = Instant::now() + Duration::from_millis(250);
        // The callback runs every few milliseconds while the device plays.
        while self.shared.flush_done.load(Ordering::Acquire) < asked && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// The device asks for sound every few milliseconds. When it stops asking (blocked, asleep), say so
    /// instead of showing playback stuck at the same place.
    fn check_heartbeat(&mut self) {
        let Some(output) = &mut self.output else { return };
        let count = self.shared.callbacks.load(Ordering::Relaxed);
        if count != output.heartbeat.0 {
            output.heartbeat = (count, Instant::now());
        } else if output.heartbeat.1.elapsed() > NO_CALLBACK_LIMIT {
            self.shared.playing.store(false, Ordering::Relaxed);
            self.output = None;
            self.shared
                .set_error(Some(AudioError::Output("no sound reaches the output device.".to_owned()).to_string()));
            let position = self.shared.position();
            self.restart(position);
        }
    }

    /// Renders until the ring buffer is full, and says where playback is.
    fn fill(&mut self) {
        let (Some(renderer), Some(output)) = (self.renderer.as_mut(), self.output.as_mut()) else {
            if self.output.is_none() {
                self.ensure_output();
            }
            return;
        };
        loop {
            if renderer.is_finished() {
                if self.shared.looping.load(Ordering::Relaxed) {
                    // No gap: the start follows the end in the buffer.
                    let _ = renderer.seek(0.0);
                    if let Some(resampler) = &mut output.resampler {
                        resampler.reset();
                    }
                } else {
                    if output.producer.slots() == output.capacity {
                        // Everything was heard: stop at the start, like the Mac app.
                        self.shared.playing.store(false, Ordering::Relaxed);
                        let _ = renderer.seek(0.0);
                        self.shared.set_position(0.0);
                        return;
                    }
                    break;
                }
            }
            let device_frames = match &output.resampler {
                Some(resampler) => (BLOCK as f64 / resampler.step()).ceil() as usize + 1,
                None => BLOCK,
            };
            if output.producer.slots() < 2 * device_frames {
                break;
            }
            renderer.render(&mut self.block);
            let samples: &[f32] = match &mut output.resampler {
                Some(resampler) => {
                    self.converted.clear();
                    resampler.process(&self.block, &mut self.converted);
                    &self.converted
                }
                None => &self.block,
            };
            // Room was checked above.
            let _ = output.producer.push_entire_slice(samples);
        }
        let queued = (output.capacity - output.producer.slots()) / 2;
        let behind = queued as f64 / f64::from(output.sample_rate) * renderer.rate();
        let rendered = renderer.position();
        let mut heard = rendered - behind;
        // Just after the loop went back to its start, what is heard is still before its end.
        if let Some(region) = renderer.loop_region()
            && rendered >= region.start()
            && heard < region.start()
        {
            heard = region.end() - (region.start() - heard);
        }
        self.shared.set_position(MixRules::clamp(heard, renderer.duration()));
    }
}

/// The names of the outputs that can play, for the settings.
pub fn output_devices() -> Vec<String> {
    let Ok(devices) = cpal::default_host().output_devices() else { return Vec::new() };
    let mut names: Vec<String> = devices.map(|device| device.to_string()).collect();
    names.dedup();
    names
}

/// Opens the chosen (or the default) output device, at the rate of the mix when it takes it.
fn open_output(shared: &Arc<Shared>, mix_rate: u32) -> Result<Output, AudioError> {
    let fail = |detail: String| AudioError::Output(detail);
    let host = cpal::default_host();
    let chosen = shared.device.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    let named = chosen.and_then(|name| host.output_devices().ok()?.find(|device| device.to_string() == name));
    let device = match named {
        Some(device) => device,
        None => host.default_output_device().ok_or_else(|| fail("no output device".to_owned()))?,
    };
    let default = device.default_output_config().map_err(|error| fail(error.to_string()))?;
    let format = default.sample_format();
    let channels = default.channels();
    let takes_mix_rate = device
        .supported_output_configs()
        .map(|mut configs| {
            configs.any(|config| {
                config.channels() == channels
                    && config.sample_format() == format
                    && (config.min_sample_rate()..=config.max_sample_rate()).contains(&mix_rate)
            })
        })
        .unwrap_or(false);
    let sample_rate = if takes_mix_rate { mix_rate } else { default.sample_rate() };
    let config = cpal::StreamConfig { channels, sample_rate, buffer_size: cpal::BufferSize::Default };
    let capacity = 2 * (f64::from(sample_rate) * AHEAD_SECONDS) as usize;
    let (producer, consumer) = rtrb::RingBuffer::new(capacity);
    let stream = match format {
        cpal::SampleFormat::F32 => build::<f32>(&device, &config, consumer, shared),
        cpal::SampleFormat::F64 => build::<f64>(&device, &config, consumer, shared),
        cpal::SampleFormat::I16 => build::<i16>(&device, &config, consumer, shared),
        cpal::SampleFormat::I32 => build::<i32>(&device, &config, consumer, shared),
        cpal::SampleFormat::U16 => build::<u16>(&device, &config, consumer, shared),
        cpal::SampleFormat::U8 => build::<u8>(&device, &config, consumer, shared),
        other => return Err(fail(format!("unsupported sample format {other}"))),
    }
    .map_err(|error| fail(error.to_string()))?;
    stream.play().map_err(|error| fail(error.to_string()))?;
    let resampler = (sample_rate != mix_rate).then(|| Linear::new(mix_rate, sample_rate));
    let heartbeat = (shared.callbacks.load(Ordering::Relaxed), Instant::now());
    Ok(Output { _stream: stream, producer, capacity, sample_rate, mix_rate, resampler, heartbeat })
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut consumer: rtrb::Consumer<f32>,
    shared: &Arc<Shared>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels).max(1);
    let data_shared = Arc::clone(shared);
    let error_shared = Arc::clone(shared);
    device.build_output_stream(
        *config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            write_output(data, channels, &mut consumer, &data_shared);
        },
        move |error: cpal::Error| match error.kind() {
            cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied => {}
            _ => error_shared.device_lost.store(true, Ordering::Relaxed),
        },
        None,
    )
}

/// The device callback: copies from the ring buffer, never waits.
fn write_output<T>(data: &mut [T], channels: usize, consumer: &mut rtrb::Consumer<f32>, shared: &Shared)
where
    T: SizedSample + FromSample<f32>,
{
    shared.callbacks.fetch_add(1, Ordering::Relaxed);
    let asked = shared.flush_asked.load(Ordering::Acquire);
    if shared.flush_done.load(Ordering::Relaxed) != asked {
        if let Ok(chunk) = consumer.read_chunk(consumer.slots()) {
            chunk.commit_all();
        }
        shared.flush_done.store(asked, Ordering::Release);
    }
    let playing = shared.playing.load(Ordering::Relaxed);
    let gain = shared.master_gain.get();
    for frame in data.chunks_mut(channels) {
        let (left, right) = if playing && consumer.slots() >= 2 {
            (consumer.pop().unwrap_or(0.0) * gain, consumer.pop().unwrap_or(0.0) * gain)
        } else {
            (0.0, 0.0)
        };
        if channels == 1 {
            frame[0] = T::from_sample(0.5 * (left + right));
            continue;
        }
        for (index, sample) in frame.iter_mut().enumerate() {
            *sample = T::from_sample(match index {
                0 => left,
                1 => right,
                _ => 0.0,
            });
        }
    }
}
