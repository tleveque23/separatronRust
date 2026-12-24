//! Changes the speed and keeps the pitch, or moves the pitch by semitones: Signalsmith Stretch (vendor/), through csrc/stretch.cpp.

use std::ffi::{c_double, c_float, c_int};

#[repr(C)]
struct RawStretch {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn separatron_stretch_new(channels: c_int, sample_rate: c_float) -> *mut RawStretch;
    fn separatron_stretch_free(handle: *mut RawStretch);
    fn separatron_stretch_reset(handle: *mut RawStretch);
    fn separatron_stretch_input_latency(handle: *const RawStretch) -> c_int;
    fn separatron_stretch_output_latency(handle: *const RawStretch) -> c_int;
    fn separatron_stretch_seek(handle: *mut RawStretch, input: *const c_float, frames: c_int, rate: c_double);
    fn separatron_stretch_set_transpose(handle: *mut RawStretch, semitones: c_float);
    fn separatron_stretch_process(
        handle: *mut RawStretch,
        input: *const c_float,
        input_frames: c_int,
        output: *mut c_float,
        output_frames: c_int,
    );
}

/// A time stretcher for interleaved audio. Give it more input than output to play faster.
pub struct Stretch {
    raw: *mut RawStretch,
    channels: usize,
}

// The C++ object has no thread affinity; `&mut self` keeps one thread at a time on it.
unsafe impl Send for Stretch {}

impl Stretch {
    /// The default preset: blocks of 120 ms, a step of 30 ms.
    pub fn new(channels: usize, sample_rate: u32) -> Self {
        let ch = c_int::try_from(channels).expect("channels out of range");
        assert!(ch > 0, "a stretch needs at least one channel");
        assert!(sample_rate >= 100, "sample_rate must be at least 100 Hz");
        let raw = unsafe { separatron_stretch_new(ch, sample_rate as c_float) };
        assert!(!raw.is_null(), "failed to initialize time stretcher");
        Self { raw, channels }
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Forgets the audio it was given.
    pub fn reset(&mut self) {
        unsafe { separatron_stretch_reset(self.raw) }
    }

    /// How far ahead of the processing time the input is, in frames.
    pub fn input_latency(&self) -> usize {
        usize::try_from(unsafe { separatron_stretch_input_latency(self.raw) }).unwrap_or(0)
    }

    /// How far behind the processing time the output is, in frames.
    pub fn output_latency(&self) -> usize {
        usize::try_from(unsafe { separatron_stretch_output_latency(self.raw) }).unwrap_or(0)
    }

    /// Starts again from new input without a fade in: give it `input_latency()` frames from where playback
    /// starts, and the processing time is at the first of them.
    pub fn seek(&mut self, input: &[f32], rate: f64) {
        let frames = c_int::try_from(input.len() / self.channels).expect("frame count exceeds c_int");
        unsafe { separatron_stretch_seek(self.raw, input.as_ptr(), frames, rate) }
    }

    /// Moves the pitch by this many semitones, whatever the speed; 0 keeps it.
    pub fn set_transpose(&mut self, semitones: i32) {
        unsafe { separatron_stretch_set_transpose(self.raw, semitones as c_float) }
    }

    /// Turns `input` into `output` (both interleaved). The ratio of their lengths is the speed.
    pub fn process(&mut self, input: &[f32], output: &mut [f32]) {
        let input_frames = c_int::try_from(input.len() / self.channels).expect("input frame count exceeds c_int");
        let output_frames = c_int::try_from(output.len() / self.channels).expect("output frame count exceeds c_int");
        unsafe {
            separatron_stretch_process(self.raw, input.as_ptr(), input_frames, output.as_mut_ptr(), output_frames)
        }
    }
}

impl Drop for Stretch {
    fn drop(&mut self) {
        unsafe { separatron_stretch_free(self.raw) }
    }
}
