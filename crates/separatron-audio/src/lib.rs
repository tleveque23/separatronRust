//! Separatron's audio: decoding (symphonia), multitrack playback (cpal), speed without pitch change
//! (Signalsmith Stretch, vendored), and export. Port of the Swift app's `Audio/MultitrackPlayer.swift`
//! and `Audio/Exporter.swift`.

pub mod analysis;
pub mod daw_export;
pub mod decode;
pub mod export;
pub mod level;
pub mod microphone;
pub mod mix;
pub mod player;
pub mod render;
pub mod resample;
pub mod stretch;

pub use analysis::{AudioInfo, audio_info, build_peaks, load_or_build_peaks};
pub use daw_export::DawExporter;
pub use decode::TrackReader;
pub use export::Exporter;
pub use level::{LevelTap, Limiter};
pub use microphone::{Microphone, MicrophoneEvent, input_devices, ring_bell};
pub use player::{Player, PlayerState, output_devices};
pub use render::{Renderer, TrackSource};

use std::path::PathBuf;

/// What went wrong with audio, in English (the app translates).
#[derive(Debug, Clone, PartialEq)]
pub enum AudioError {
    Open {
        path: PathBuf,
        detail: String,
    },
    Decode {
        path: PathBuf,
        detail: String,
    },
    Output(String),
    /// Export: every track is off.
    NothingAudible,
    Write(String),
    /// Export: FLAC and AAC need the FFmpeg of the separation engine.
    NoFfmpeg,
    Cancelled,
}

impl std::fmt::Display for AudioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AudioError::Open { path, detail } => write!(f, "Can’t open {}: {detail}", path.display()),
            AudioError::Decode { path, detail } => write!(f, "Can’t read {}: {detail}", path.display()),
            AudioError::Output(detail) => write!(f, "The audio output doesn’t respond: {detail}"),
            AudioError::NothingAudible => write!(f, "No track is audible: turn a track on."),
            AudioError::Write(detail) => write!(f, "Rendering the mix failed. {detail}"),
            AudioError::NoFfmpeg => write!(f, "FLAC and AAC need the separation engine: install it in Settings."),
            AudioError::Cancelled => write!(f, "Cancelled."),
        }
    }
}

impl std::error::Error for AudioError {}
