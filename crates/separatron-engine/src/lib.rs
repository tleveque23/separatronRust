//! Separatron's engine: installs the Python runtime with uv, runs the Python
//! workers (separation, chords, lyrics) with tokio, and queues the songs.
//!
//! A port of `EngineRuntime`, `ProcessRunner`, and `SeparationQueue` from the Swift
//! app's `Sources/Separatron/Engine/`. Text shown to people is in English; the app translates it.

pub mod install;
pub mod lrclib;
pub mod paths;
pub mod process;
pub mod queue;
pub mod runtime;
pub mod updates;

pub use install::{InstallPlan, NvidiaGpu};
pub use paths::{Arch, EnginePaths, Platform, Target};
pub use process::{Command, ProcessOutput, RunError};
pub use queue::{
    Analysis, AnalysisJob, Engine, QueueHandle, QueueOptions, QueueSnapshot, SongInfo, SongStore, start as start_queue,
};
pub use runtime::{EngineError, EngineRuntime, EngineStatus, WorkerScript};
