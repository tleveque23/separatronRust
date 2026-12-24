//! Plays every track of a song in sync through the default output device (cpal: WASAPI on Windows, ALSA
//! on Linux, Core Audio on macOS). Port of the Swift app's `MultitrackPlayer`.
//!
//! The audio thread decodes, mixes and stretches a little ahead into a ring buffer; the device callback
//! only copies from it, applies the master volume, measures the level for the meter, limits, and never waits.

use crate::AudioError;
use crate::level::{LevelTap, Limiter};
use crate::mix::{AtomicF32, TrackControl};
use crate::render::{MetronomeControl, OpenedTracks, Renderer, TrackSource};
use crate::resample::Linear;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use separatron_core::{Beat, CountIn, KeyRules, LoopRegion, MetronomeSound, MixRules, PlaybackSpeed};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Frames rendered at a time.
const BLOCK: usize = 512;
/// How long the device may stay silent while playing before the player says it doesn't respond.
const NO_CALLBACK_LIMIT: Duration = Duration::from_millis(1_500);
/// How much audio waits in the ring buffer at least: about what a change of volume or speed takes to be heard.
const AHEAD_SECONDS: f64 = 0.1;
/// The ring buffer's size. A device that asks for big blocks gets four of them ahead, up to this.
const MAX_AHEAD_SECONDS: f64 = 0.5;
/// How many of the device's blocks wait in the ring buffer at least: a late audio thread (a busy or virtual
/// machine) still finds sound there.
const AHEAD_BLOCKS: usize = 4;
/// Larger device latencies said by a backend are not believed, for the playhead.
const MAX_DEVICE_LATENCY: Duration = Duration::from_millis(300);
/// The block asked of the device on Linux, in seconds: about what browsers ask PulseAudio for. Its default is
/// two seconds; ALSA's, through PipeWire, two blocks smaller than what PipeWire takes at once in a virtual
/// machine (choppy sound).
#[cfg(target_os = "linux")]
const LINUX_BLOCK_SECONDS: f64 = 0.04;

/// What the player says to the screens, read about 30 times a second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerState {
    /// Seconds from the start, of what is heard now.
    pub position: f64,
    pub duration: f64,
    pub is_playing: bool,
    /// The number of the count heard now (4, 3, 2, 1) before the song; `None` when it isn't counting.
    pub count: Option<u32>,
    /// True from Play until the song is heard, when it counts first.
    pub is_counting: bool,
}

/// State shared by the player, its audio thread, and the device callback.
struct Shared {
    playing: AtomicBool,
    looping: AtomicBool,
    /// The number of the count heard now; 0: none.
    count: AtomicU32,
    counting: AtomicBool,
    /// Seconds, as f64 bits.
    position: AtomicU64,
    /// 0...4, from `MixRules::master_gain`.
    master_gain: AtomicF32,
    /// The level after the master volume, before the limiter, for the meter.
    levels: LevelTap,
    /// Asked for by the audio thread, done by the callback: empty the ring buffer.
    flush_asked: AtomicU64,
    flush_done: AtomicU64,
    /// The device stopped (unplugged, changed): open it again.
    device_lost: AtomicBool,
    /// Counts the device's callbacks, so the audio thread sees when sound stops reaching it.
    callbacks: AtomicU64,
    /// The most frames the device asked for in one callback: PipeWire in a virtual machine can ask for far
    /// more than the block it said, and the ring buffer must hold that.
    largest_request: AtomicUsize,
    /// How long, in microseconds, what the callback writes takes to be heard (the device's own buffer).
    device_latency: AtomicU64,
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
    /// With the bars to count first, if any.
    Play(Option<usize>),
    Pause,
    Seek(f64),
    Rate(f64),
    Key(i32),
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
    /// Semitones from the song's own key.
    key: i32,
    master_volume: f64,
    /// The part of the song Loop plays, chosen on the time ruler; `None`: the whole song.
    loop_region: Option<LoopRegion>,
    metronome: Arc<MetronomeControl>,
    metronome_volume: f64,
    metronome_sound: MetronomeSound,
    metronome_beats: Vec<Beat>,
    count_in_on: bool,
    count_in_bars: usize,
    count_in_volume: f64,
    count_gain: Arc<AtomicF32>,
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
            count: AtomicU32::new(0),
            counting: AtomicBool::new(false),
            position: AtomicU64::new(0f64.to_bits()),
            master_gain: AtomicF32::new(1.0),
            levels: LevelTap::default(),
            flush_asked: AtomicU64::new(0),
            flush_done: AtomicU64::new(0),
            device_lost: AtomicBool::new(false),
            callbacks: AtomicU64::new(0),
            largest_request: AtomicUsize::new(0),
            device_latency: AtomicU64::new(0),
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
            key: 0,
            master_volume: 1.0,
            loop_region: None,
            metronome: Arc::new(MetronomeControl::default()),
            metronome_volume: 0.0,
            metronome_sound: MetronomeSound::default(),
            metronome_beats: Vec::new(),
            count_in_on: false,
            count_in_bars: 1,
            count_in_volume: 0.0,
            count_gain: Arc::new(AtomicF32::new(0.0)),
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
        renderer.set_count_gain(Arc::clone(&self.count_gain));
        renderer.set_loop(self.active_loop());
        renderer.set_keeps_pitch(opened.keeps_pitch);
        if let Err(error) = renderer.set_rate(self.rate).and_then(|()| renderer.set_key(self.key)) {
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
            count: match self.shared.count.load(Ordering::Relaxed) {
                0 => None,
                number => Some(number),
            },
            is_counting: self.shared.counting.load(Ordering::Relaxed),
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

    /// The Play button: plays, after the count when it is on, or pauses (which calls the count off).
    pub fn toggle_playback(&mut self) {
        if self.is_playing() { self.pause() } else { self.start(self.count_in_on.then_some(self.count_in_bars)) }
    }

    /// Plays at once, without the count.
    pub fn play(&mut self) {
        self.start(None);
    }

    /// Plays again after a drag of the playhead: after the count when `counting`, as it was before the drag.
    pub fn resume(&mut self, counting: bool) {
        self.start(counting.then_some(self.count_in_bars));
    }

    fn start(&mut self, count: Option<usize>) {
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
        self.send(Command::Play(count));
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

    /// The count before the song: on or off, one bar or two, its volume (0...1, squared like a track's).
    pub fn count_in_on(&self) -> bool {
        self.count_in_on
    }

    pub fn set_count_in_on(&mut self, on: bool) {
        self.count_in_on = on;
    }

    pub fn count_in_bars(&self) -> usize {
        self.count_in_bars
    }

    pub fn set_count_in_bars(&mut self, bars: usize) {
        self.count_in_bars = bars.clamp(CountIn::BAR_CHOICES[0], CountIn::BAR_CHOICES[1]);
    }

    pub fn count_in_volume(&self) -> f64 {
        self.count_in_volume
    }

    pub fn set_count_in_volume(&mut self, volume: f64) {
        self.count_in_volume = volume.clamp(0.0, 1.0);
        self.count_gain.set(MixRules::gain(self.count_in_volume, false) as f32);
    }

    /// Playback speed, 1 is normal (`PlaybackSpeed`). The pitch stays the same.
    pub fn rate(&self) -> f64 {
        self.rate
    }

    pub fn set_rate(&mut self, rate: f64) {
        self.rate = PlaybackSpeed::snapped(rate);
        self.send(Command::Rate(self.rate));
    }

    /// How far the song is moved from its own key, in semitones (`KeyRules`).
    pub fn key(&self) -> i32 {
        self.key
    }

    /// Moves every track but the drums to another key, while playing too. Kept for the next `load`.
    pub fn set_key(&mut self, semitones: i32) {
        let semitones = KeyRules::clamped(semitones);
        if semitones != self.key {
            self.key = semitones;
            self.send(Command::Key(semitones));
        }
    }

    /// The volume of the whole mix, 0...2 (`MixRules::MAX_MASTER_VOLUME`), squared like a track's: above 1 it
    /// amplifies, and the limiter keeps the loudest moments under full scale.
    pub fn master_volume(&self) -> f64 {
        self.master_volume
    }

    pub fn set_master_volume(&mut self, volume: f64) {
        self.master_volume = if volume.is_finite() { volume.clamp(0.0, MixRules::MAX_MASTER_VOLUME) } else { 1.0 };
        self.shared.master_gain.set(MixRules::master_gain(self.master_volume) as f32);
    }

    /// The highest sample of each channel heard since the last call (1 is full scale; above 1, the limiter
    /// squeezes the sound), for the level meter. Silence while paused.
    pub fn take_levels(&self) -> (f32, f32) {
        self.shared.levels.take()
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
    /// Samples (both channels) the audio thread keeps in the ring buffer.
    ahead: usize,
    sample_rate: u32,
    /// The rate of the mix it was opened for: a song at another rate needs another output.
    mix_rate: u32,
    /// When the device doesn't run at the mix's rate.
    resampler: Option<Linear>,
    /// The callback count last seen, and when it last changed.
    heartbeat: (u64, Instant),
}

/// The silence before the count's first click, in seconds. A device just opened may swallow its first sounds
/// (a USB converter that wakes up): it gets more.
fn lead_in(is_open: bool) -> f64 {
    if is_open { 0.1 } else { 0.3 }
}

struct AudioThread {
    shared: Arc<Shared>,
    commands: Receiver<Command>,
    renderer: Option<Box<Renderer>>,
    output: Option<Output>,
    block: Vec<f32>,
    converted: Vec<f32>,
    /// The bars counted, until the song is heard: what restarts playback before then counts again.
    counting: Option<usize>,
}

impl AudioThread {
    fn new(shared: Arc<Shared>, commands: Receiver<Command>) -> Self {
        Self {
            shared,
            commands,
            renderer: None,
            output: None,
            block: vec![0.0; 2 * BLOCK],
            converted: Vec::new(),
            counting: None,
        }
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
                self.stop_counting();
                self.flush();
                // Opened for a song at another rate, the device would play this one too slow or too fast.
                if self.output.as_ref().is_some_and(|output| output.mix_rate != renderer.sample_rate()) {
                    self.output = None;
                }
                self.renderer = Some(renderer);
            }
            Command::Unload => {
                self.stop_counting();
                self.flush();
                self.renderer = None;
                // Lets the device sleep.
                self.output = None;
            }
            Command::Play(count) => {
                let Some(renderer) = &mut self.renderer else {
                    self.shared.playing.store(false, Ordering::Relaxed);
                    return;
                };
                self.counting = count;
                self.shared.counting.store(count.is_some(), Ordering::Relaxed);
                if let Some(bars) = count {
                    renderer.start_count(bars, lead_in(self.output.is_some()));
                }
                self.ensure_output();
            }
            Command::Pause => {
                self.stop_counting();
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
                if self.counting.is_some() {
                    self.count_again();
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
                if self.counting.is_some() {
                    self.count_again();
                }
            }
            Command::Key(semitones) => {
                if let Some(renderer) = &mut self.renderer
                    && let Err(error) = renderer.set_key(semitones)
                {
                    self.shared.set_error(Some(error.to_string()));
                }
                if self.counting.is_some() {
                    self.count_again();
                }
            }
        }
    }

    fn stop_counting(&mut self) {
        self.counting = None;
        self.shared.counting.store(false, Ordering::Relaxed);
        self.shared.count.store(0, Ordering::Relaxed);
    }

    /// The count from its first click, at the speed and with the beats as they are now.
    fn count_again(&mut self) {
        let position = self.shared.position();
        self.flush();
        self.restart(position);
    }

    /// Goes to a time; during the count, it starts again from there.
    fn restart(&mut self, seconds: f64) {
        if let Some(renderer) = &mut self.renderer {
            if let Err(error) = renderer.seek(seconds) {
                self.shared.set_error(Some(error.to_string()));
            }
            self.shared.set_position(renderer.position());
            if let Some(bars) = self.counting {
                renderer.start_count(bars, lead_in(self.output.is_some()));
                self.shared.count.store(0, Ordering::Relaxed);
            }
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
                self.stop_counting();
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
            self.stop_counting();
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
            let queued = output.capacity - output.producer.slots();
            let asked = self.shared.largest_request.load(Ordering::Relaxed);
            let ahead = output.ahead.max(ahead_for_request(asked, output.capacity));
            if queued >= ahead || output.producer.slots() < 2 * device_frames {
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
        // What waits in the ring buffer and in the device's own buffer is not heard yet.
        let latency = self.shared.device_latency.load(Ordering::Relaxed) as f64 / 1e6;
        let waiting = queued as f64 / f64::from(output.sample_rate) + latency;
        // The count is heard late too: its number, and the start of the song, as they are heard.
        if self.counting.is_some() {
            let heard = renderer.count().map(|(count, given)| (count, given - waiting));
            if let Some((count, elapsed)) = heard.filter(|(count, elapsed)| *elapsed < count.length()) {
                let number = if elapsed < 0.0 { None } else { count.number(elapsed) };
                self.shared.count.store(number.unwrap_or(0) as u32, Ordering::Relaxed);
                return;
            }
            self.counting = None;
            self.shared.counting.store(false, Ordering::Relaxed);
            self.shared.count.store(0, Ordering::Relaxed);
        }
        let behind = waiting * renderer.rate();
        let rendered = renderer.position();
        let mut heard = rendered - behind;
        // Just after the loop went back to its start, what is heard is still before its end.
        // Only apply wrap compensation if playback did not just enter the loop from before `region.start()`.
        if let Some(region) = renderer.loop_region()
            && rendered >= region.start()
            && rendered < region.start() + behind
            && heard < region.start()
            && self.shared.position() >= region.start()
        {
            heard = region.end() - (region.start() - heard);
        }
        self.shared.set_position(MixRules::clamp(heard, renderer.duration()));
    }
}

/// The names of the outputs that can play, for the settings.
pub fn output_devices() -> Vec<String> {
    let Ok(devices) = cpal::default_host().output_devices() else { return Vec::new() };
    let mut seen = std::collections::HashSet::new();
    devices.map(|device| device.to_string()).filter(|name| seen.insert(name.clone())).collect()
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
    let capacity = 2 * (f64::from(sample_rate) * MAX_AHEAD_SECONDS) as usize;
    shared.largest_request.store(0, Ordering::Relaxed);
    shared.device_latency.store(0, Ordering::Relaxed);
    let open = |buffer_size: cpal::BufferSize| {
        let config = cpal::StreamConfig { channels, sample_rate, buffer_size };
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
        Ok((stream, producer))
    };
    let asked = block_size(sample_rate);
    let (stream, producer) = match open(asked) {
        // Then let the device choose.
        Err(_) if asked != cpal::BufferSize::Default => open(cpal::BufferSize::Default)?,
        opened => opened?,
    };
    stream.play().map_err(|error| fail(error.to_string()))?;
    let block = stream.buffer_size().ok().map_or(0, |frames| frames as usize);
    let ahead = ahead_samples(sample_rate, block, capacity);
    let resampler = (sample_rate != mix_rate).then(|| Linear::new(mix_rate, sample_rate));
    let heartbeat = (shared.callbacks.load(Ordering::Relaxed), Instant::now());
    if std::env::var_os("SEPARATRON_AUDIO_DEBUG").is_some() {
        eprintln!(
            "audio: {} on {}, {sample_rate} Hz (mix {mix_rate} Hz), {format}, blocks of {block} frames, {} ms ahead",
            host.id().name(),
            device,
            ahead / 2 * 1000 / sample_rate as usize
        );
    }
    Ok(Output { _stream: stream, producer, capacity, ahead, sample_rate, mix_rate, resampler, heartbeat })
}

/// The block the device is asked for: on Linux about what browsers ask for (a device that can't is then
/// opened with its own choice); elsewhere the device's own choice.
pub(crate) fn block_size(sample_rate: u32) -> cpal::BufferSize {
    #[cfg(target_os = "linux")]
    return cpal::BufferSize::Fixed((f64::from(sample_rate) * LINUX_BLOCK_SECONDS) as u32);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = sample_rate;
        cpal::BufferSize::Default
    }
}

/// Samples (both channels) to keep in the ring buffer for a device that asked for `frames` in one callback:
/// two of those and a half, so the next one finds them while the audio thread renders, at most the ring buffer.
fn ahead_for_request(frames: usize, capacity: usize) -> usize {
    (5 * frames).min(capacity)
}

/// Samples (both channels) to keep in the ring buffer for a device that asks for `block` frames at a time:
/// `AHEAD_BLOCKS` of them, at least `AHEAD_SECONDS`, at most the ring buffer.
fn ahead_samples(sample_rate: u32, block: usize, capacity: usize) -> usize {
    let least = (f64::from(sample_rate) * AHEAD_SECONDS) as usize;
    (2 * least.max(AHEAD_BLOCKS * block)).min(capacity)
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
    let mut limiter = Limiter::new(config.sample_rate);
    let data_shared = Arc::clone(shared);
    let error_shared = Arc::clone(shared);
    device.build_output_stream(
        *config,
        move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
            let timestamp = info.timestamp();
            let latency = timestamp.playback.duration_since(timestamp.callback).min(MAX_DEVICE_LATENCY);
            data_shared.device_latency.store(latency.as_micros() as u64, Ordering::Relaxed);
            write_output(data, channels, &mut consumer, &mut limiter, &data_shared);
        },
        move |error: cpal::Error| match error.kind() {
            cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied => {}
            _ => error_shared.device_lost.store(true, Ordering::Relaxed),
        },
        None,
    )
}

/// The device callback: copies from the ring buffer, applies the master volume, measures, limits, never waits.
fn write_output<T>(
    data: &mut [T],
    channels: usize,
    consumer: &mut rtrb::Consumer<f32>,
    limiter: &mut Limiter,
    shared: &Shared,
) where
    T: SizedSample + FromSample<f32>,
{
    shared.callbacks.fetch_add(1, Ordering::Relaxed);
    shared.largest_request.fetch_max(data.len() / channels, Ordering::Relaxed);
    let asked = shared.flush_asked.load(Ordering::Acquire);
    if shared.flush_done.load(Ordering::Relaxed) != asked {
        if let Ok(chunk) = consumer.read_chunk(consumer.slots()) {
            chunk.commit_all();
        }
        shared.flush_done.store(asked, Ordering::Release);
    }
    let playing = shared.playing.load(Ordering::Relaxed);
    let gain = shared.master_gain.get();
    let (mut highest_left, mut highest_right) = (0f32, 0f32);
    for frame in data.chunks_mut(channels) {
        let (left, right) = if playing && consumer.slots() >= 2 {
            (consumer.pop().unwrap_or(0.0) * gain, consumer.pop().unwrap_or(0.0) * gain)
        } else {
            (0.0, 0.0)
        };
        highest_left = highest_left.max(left.abs());
        highest_right = highest_right.max(right.abs());
        let (left, right) = limiter.process(left, right);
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
    shared.levels.record(highest_left, highest_right);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_blocks_keep_a_tenth_of_a_second_ahead() {
        let capacity = 2 * 24_000;
        // WASAPI, Core Audio: 10 ms blocks.
        assert_eq!(ahead_samples(48_000, 480, capacity), 2 * 4_800);
        // A device that says nothing.
        assert_eq!(ahead_samples(48_000, 0, capacity), 2 * 4_800);
    }

    #[test]
    fn big_blocks_keep_four_of_them_ahead_within_the_ring_buffer() {
        let capacity = 2 * 22_050;
        // PulseAudio's 40 ms blocks at 44.1 kHz: 160 ms ahead.
        assert_eq!(ahead_samples(44_100, 1_764, capacity), 2 * 4 * 1_764);
        // PipeWire's ALSA plugin in a virtual machine, 8192 frames: the whole ring buffer.
        assert_eq!(ahead_samples(44_100, 8_192, capacity), capacity);
    }

    #[test]
    fn a_device_asking_for_more_gets_two_of_its_requests_and_a_half_ahead() {
        let capacity = 2 * 24_000;
        assert_eq!(ahead_for_request(2_048, capacity), 2 * 5_120);
        assert_eq!(ahead_for_request(16_384, capacity), capacity);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_asks_for_40_ms_blocks() {
        assert_eq!(block_size(44_100), cpal::BufferSize::Fixed(1_764));
        assert_eq!(block_size(48_000), cpal::BufferSize::Fixed(1_920));
    }
}
