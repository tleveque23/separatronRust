//! The microphone, for the tuner: a thread opens an input (cpal: WASAPI, Core Audio, PulseAudio or ALSA),
//! turns its samples into readings (`core::TunerListener`), and sends them. Nothing is kept. And the bell
//! that rings when a string is in tune. From the Mac app's `TunerModel.swift`.

use crate::player::block_size;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use separatron_core::{TunerChime, TunerListener, TunerReading};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// What the microphone's thread says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MicrophoneEvent {
    /// It is open; the readings follow.
    Listening,
    /// What was heard, and when.
    Heard(TunerReading, Instant),
    /// Open, but it gives nothing but zeros: what a system does when it doesn't let the app listen (or
    /// hasn't been answered yet).
    Mute,
    /// The system doesn't let the app listen.
    Refused,
    /// No microphone, or it didn't start.
    Failed,
}

/// An open microphone; dropping it closes it.
#[derive(Debug)]
pub struct Microphone {
    events: Receiver<MicrophoneEvent>,
    stop: Arc<AtomicBool>,
}

/// How often the thread looks at the samples.
const TURN: Duration = Duration::from_millis(10);
/// Zeros for this long: opened again, as a stream opened before the person said yes may stay mute.
const REOPEN_AFTER: Duration = Duration::from_secs(2);
/// Then the app is told, once a person had time to answer the system.
const MUTE_AFTER: Duration = Duration::from_secs(5);
/// No more tries after this.
const GIVE_UP_AFTER: Duration = Duration::from_secs(120);

impl Microphone {
    /// Opens the input with this name, or the system's when there is none or it is gone. Never waits: the
    /// system may ask the person first.
    pub fn open(name: Option<String>) -> Self {
        let (sender, events) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = std::thread::Builder::new().name("microphone".to_owned());
        let failed = sender.clone();
        if thread.spawn(move || listen(name.as_deref(), &sender, &stopped)).is_err() {
            let _ = failed.send(MicrophoneEvent::Failed);
        }
        Self { events, stop }
    }

    /// What came since the last call.
    pub fn events(&self) -> impl Iterator<Item = MicrophoneEvent> + '_ {
        self.events.try_iter()
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The names of the inputs, for the tuner's settings.
pub fn input_devices() -> Vec<String> {
    let Ok(devices) = cpal::default_host().input_devices() else { return Vec::new() };
    let mut names: Vec<String> = devices.map(|device| device.to_string()).collect();
    names.dedup();
    names
}

struct Input {
    _stream: cpal::Stream,
    samples: rtrb::Consumer<f32>,
    rate: f64,
    channels: usize,
    lost: Arc<AtomicBool>,
}

fn listen(name: Option<&str>, events: &Sender<MicrophoneEvent>, stop: &AtomicBool) {
    let started = Instant::now();
    let mut said_mute = false;
    let mut heard_sound = false;
    let mut was_open = false;
    while !stop.load(Ordering::Relaxed) {
        let mut input = match open_input(name) {
            Ok(input) => input,
            Err(error) => {
                let refused = error.kind() == cpal::ErrorKind::PermissionDenied;
                let _ = events.send(if refused { MicrophoneEvent::Refused } else { MicrophoneEvent::Failed });
                return;
            }
        };
        if !was_open && events.send(MicrophoneEvent::Listening).is_err() {
            return;
        }
        was_open = true;
        let opened = Instant::now();
        let mut listener = TunerListener::new(input.rate, input.channels);
        // Until it is unplugged, or stays mute.
        loop {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            if input.lost.load(Ordering::Relaxed) {
                // The system needs a moment to choose another one.
                std::thread::sleep(Duration::from_millis(500));
                break;
            }
            let ready = input.samples.slots();
            let ready = ready - ready % input.channels;
            if let Ok(chunk) = input.samples.read_chunk(ready)
                && ready > 0
            {
                let (first, second) = chunk.as_slices();
                let samples = [first, second].concat();
                chunk.commit_all();
                heard_sound |= samples.iter().any(|sample| *sample != 0.0);
                for reading in listener.add(&samples) {
                    if events.send(MicrophoneEvent::Heard(reading, Instant::now())).is_err() {
                        return;
                    }
                }
            }
            if !heard_sound {
                if !said_mute && started.elapsed() >= MUTE_AFTER {
                    said_mute = true;
                    let _ = events.send(MicrophoneEvent::Mute);
                }
                if opened.elapsed() >= REOPEN_AFTER && started.elapsed() < GIVE_UP_AFTER {
                    break;
                }
            }
            std::thread::sleep(TURN);
        }
    }
}

fn open_input(name: Option<&str>) -> Result<Input, cpal::Error> {
    let host = cpal::default_host();
    let named = name.and_then(|name| host.input_devices().ok()?.find(|device| device.to_string() == name));
    let device = named
        .or_else(|| host.default_input_device())
        .ok_or_else(|| cpal::Error::from(cpal::ErrorKind::DeviceNotAvailable))?;
    let default = device.default_input_config()?;
    let channels = usize::from(default.channels()).max(1);
    let (producer, samples) = rtrb::RingBuffer::new(default.sample_rate() as usize * channels);
    let lost = Arc::new(AtomicBool::new(false));
    let mut config = default.config();
    config.buffer_size = block_size(config.sample_rate);
    let stream = match default.sample_format() {
        SampleFormat::F32 => read::<f32>(&device, config, producer, &lost),
        SampleFormat::F64 => read::<f64>(&device, config, producer, &lost),
        SampleFormat::I16 => read::<i16>(&device, config, producer, &lost),
        SampleFormat::I24 => read::<cpal::I24>(&device, config, producer, &lost),
        SampleFormat::I32 => read::<i32>(&device, config, producer, &lost),
        SampleFormat::U16 => read::<u16>(&device, config, producer, &lost),
        SampleFormat::U8 => read::<u8>(&device, config, producer, &lost),
        _ => Err(cpal::ErrorKind::UnsupportedConfig.into()),
    }?;
    stream.play()?;
    if std::env::var_os("SEPARATRON_AUDIO_DEBUG").is_some() {
        eprintln!("audio: microphone {device}, {} Hz, {channels} channels", default.sample_rate());
    }
    Ok(Input { _stream: stream, samples, rate: f64::from(default.sample_rate()), channels, lost })
}

/// The device's callback only copies.
fn read<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut producer: rtrb::Producer<f32>,
    lost: &Arc<AtomicBool>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let lost = Arc::clone(lost);
    device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            // Whole blocks, so the channels never shift.
            if producer.slots() >= data.len() {
                for sample in data {
                    let _ = producer.push(f32::from_sample(*sample));
                }
            }
        },
        move |error: cpal::Error| match error.kind() {
            cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied => {}
            _ => lost.store(true, Ordering::Relaxed),
        },
        None,
    )
}

/// Rings the bell once on an output (the system's when `None`), at this volume, 0...1. Never waits.
pub fn ring_bell(output: Option<String>, volume: f64) {
    if volume.is_nan() || volume <= 0.0 {
        return;
    }
    let _ = std::thread::Builder::new().name("bell".to_owned()).spawn(move || {
        let _ = bell(output.as_deref(), volume.min(1.0) as f32);
    });
}

fn bell(output: Option<&str>, volume: f32) -> Result<(), cpal::Error> {
    let host = cpal::default_host();
    let named = output.and_then(|name| host.output_devices().ok()?.find(|device| device.to_string() == name));
    let device = named
        .or_else(|| host.default_output_device())
        .ok_or_else(|| cpal::Error::from(cpal::ErrorKind::DeviceNotAvailable))?;
    let default = device.default_output_config()?;
    let mut config = default.config();
    config.buffer_size = block_size(config.sample_rate);
    let samples: Arc<[f32]> =
        TunerChime::samples(default.sample_rate()).into_iter().map(|sample| sample * volume).collect();
    let played = Arc::new(AtomicUsize::new(0));
    let stream = match default.sample_format() {
        SampleFormat::F32 => write::<f32>(&device, config, &samples, &played),
        SampleFormat::F64 => write::<f64>(&device, config, &samples, &played),
        SampleFormat::I16 => write::<i16>(&device, config, &samples, &played),
        SampleFormat::I24 => write::<cpal::I24>(&device, config, &samples, &played),
        SampleFormat::I32 => write::<i32>(&device, config, &samples, &played),
        SampleFormat::U16 => write::<u16>(&device, config, &samples, &played),
        SampleFormat::U8 => write::<u8>(&device, config, &samples, &played),
        _ => Err(cpal::ErrorKind::UnsupportedConfig.into()),
    }?;
    stream.play()?;
    let started = Instant::now();
    while played.load(Ordering::Relaxed) < samples.len() && started.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(20));
    }
    // What the device still holds.
    std::thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn write<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    samples: &Arc<[f32]>,
    played: &Arc<AtomicUsize>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels).max(1);
    let (samples, played) = (Arc::clone(samples), Arc::clone(played));
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            let start = played.load(Ordering::Relaxed);
            let frames = data.len() / channels;
            for (index, frame) in data.chunks_mut(channels).enumerate() {
                let sample = samples.get(start + index).copied().unwrap_or(0.0);
                for (channel, out) in frame.iter_mut().enumerate() {
                    *out = T::from_sample(if channel < 2 { sample } else { 0.0 });
                }
            }
            played.store(start + frames, Ordering::Relaxed);
        },
        |_| {},
        None,
    )
}
