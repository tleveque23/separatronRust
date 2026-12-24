//! Writes tracks and mixes to files: WAV 24-bit here, FLAC and AAC through the FFmpeg that comes with the
//! separation engine. Port of the Swift app's `Exporter`.

use crate::AudioError;
use crate::decode::TrackReader;
use crate::mix::TrackControl;
use crate::render::{Renderer, TrackSource};
use separatron_core::ExportFormat;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Frames rendered at a time.
const BLOCK: usize = 4_096;

pub struct Exporter;

impl Exporter {
    /// Renders the audible tracks with their gain and pan into one stereo file, faster than real time.
    /// `key`: semitones from the song's own key, for the tracks that don't keep their pitch.
    /// `progress` gets 0...1. `ffmpeg` is needed for FLAC and AAC.
    pub fn render_mix(
        tracks: &[TrackSource],
        destination: &Path,
        format: ExportFormat,
        ffmpeg: Option<&Path>,
        key: i32,
        cancel: &AtomicBool,
        mut progress: impl FnMut(f64),
    ) -> Result<(), AudioError> {
        let audible: Vec<&TrackSource> = tracks.iter().filter(|track| track.gain > 0.0).collect();
        if audible.is_empty() {
            return Err(AudioError::NothingAudible);
        }
        let mut readers = Vec::new();
        let mut controls = Vec::new();
        let mut keeps_pitch = Vec::new();
        for track in audible {
            readers.push(TrackReader::open(&track.path)?);
            controls.push(Arc::new(TrackControl::new(track.gain, track.pan)));
            keeps_pitch.push(track.keeps_pitch);
        }
        let mut renderer = Renderer::new(readers, controls);
        renderer.set_keeps_pitch(keeps_pitch);
        renderer.set_key(key)?;
        let total = (renderer.duration() * f64::from(renderer.sample_rate())).ceil() as u64;
        let sample_rate = renderer.sample_rate();
        Self::write(destination, format, ffmpeg, sample_rate, total, cancel, &mut progress, |block| {
            renderer.render(block)
        })
    }

    /// Copies a track into the chosen format, moved by `semitones` (0 for a track that keeps its pitch,
    /// `KeyRules::shift_of`). A FLAC track exported as FLAC in its own key is copied as is.
    pub fn convert(
        source: &Path,
        destination: &Path,
        format: ExportFormat,
        ffmpeg: Option<&Path>,
        semitones: i32,
        cancel: &AtomicBool,
        mut progress: impl FnMut(f64),
    ) -> Result<(), AudioError> {
        let _ = std::fs::remove_file(destination);
        let is_flac = source.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("flac"));
        if format == ExportFormat::Flac && is_flac && semitones == 0 {
            std::fs::copy(source, destination).map_err(|error| AudioError::Write(error.to_string()))?;
            return Ok(());
        }
        let mut reader = ExportReader::open(source, semitones, None)?;
        let total = (reader.duration() * f64::from(reader.sample_rate())).ceil() as u64;
        let sample_rate = reader.sample_rate();
        Self::write(destination, format, ffmpeg, sample_rate, total, cancel, &mut progress, |block| {
            reader.read(block);
        })
    }

    /// Writes `total` frames from `render` as WAV, then encodes them when the format is FLAC or AAC.
    #[allow(clippy::too_many_arguments)]
    fn write(
        destination: &Path,
        format: ExportFormat,
        ffmpeg: Option<&Path>,
        sample_rate: u32,
        total: u64,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f64),
        mut render: impl FnMut(&mut [f32]),
    ) -> Result<(), AudioError> {
        let ffmpeg = match format {
            ExportFormat::Wav => None,
            _ => Some(ffmpeg.filter(|path| path.is_file()).ok_or(AudioError::NoFfmpeg)?),
        };
        let _ = std::fs::remove_file(destination);
        let wav = match ffmpeg {
            None => destination.to_owned(),
            Some(_) => temporary_wav(destination),
        };
        let result = write_wav(&wav, sample_rate, total, cancel, progress, &mut render).and_then(|()| match ffmpeg {
            Some(ffmpeg) => encode(ffmpeg, &wav, destination, format),
            None => Ok(()),
        });
        if ffmpeg.is_some() {
            let _ = std::fs::remove_file(&wav);
        }
        if result.is_err() {
            let _ = std::fs::remove_file(destination);
        }
        result
    }

    /// `folder/name`, or `folder/name 2`, `name 3`… when taken.
    pub fn unique(name: &str, folder: &Path) -> PathBuf {
        let path = Path::new(name);
        let base = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        let extension = path.extension().map(|ext| ext.to_string_lossy().into_owned());
        let mut candidate = folder.join(name);
        let mut number = 2;
        while candidate.exists() {
            let numbered = format!("{base} {number}");
            candidate = folder.join(match &extension {
                Some(extension) => format!("{numbered}.{extension}"),
                None => numbered,
            });
            number += 1;
        }
        candidate
    }

    /// Total size of the files in a folder, in bytes.
    pub fn size(folder: &Path) -> u64 {
        let Ok(entries) = std::fs::read_dir(folder) else { return 0 };
        entries
            .flatten()
            .map(|entry| match entry.file_type() {
                Ok(kind) if kind.is_dir() => Self::size(&entry.path()),
                Ok(_) => entry.metadata().map(|meta| meta.len()).unwrap_or(0),
                Err(_) => 0,
            })
            .sum()
    }
}

/// A whole track to write to a file, as recorded or moved to another key.
pub(crate) enum ExportReader {
    AsRecorded(Box<TrackReader>),
    Moved {
        renderer: Box<Renderer>,
        /// Frames left to give.
        left: u64,
    },
}

impl ExportReader {
    /// Opens a track moved by `semitones`, giving frames at `rate`, or at the file's own.
    pub fn open(path: &Path, semitones: i32, rate: Option<u32>) -> Result<Self, AudioError> {
        let mut reader = TrackReader::open(path)?;
        let rate = rate.unwrap_or(reader.sample_rate());
        if semitones == 0 {
            reader.set_output_rate(rate);
            return Ok(Self::AsRecorded(Box::new(reader)));
        }
        let mut renderer = Renderer::at_rate(vec![reader], vec![Arc::new(TrackControl::new(1.0, 0.0))], rate);
        renderer.set_key(semitones)?;
        let left = (renderer.duration() * f64::from(rate)).round() as u64;
        Ok(Self::Moved { renderer: Box::new(renderer), left })
    }

    /// The file's own rate.
    pub fn sample_rate(&self) -> u32 {
        match self {
            Self::AsRecorded(reader) => reader.sample_rate(),
            Self::Moved { renderer, .. } => renderer.sample_rate(),
        }
    }

    pub fn duration(&self) -> f64 {
        match self {
            Self::AsRecorded(reader) => reader.duration(),
            Self::Moved { renderer, .. } => renderer.duration(),
        }
    }

    /// Fills `out` (interleaved stereo) and returns how many frames are the track's; the rest is silence.
    pub fn read(&mut self, out: &mut [f32]) -> usize {
        match self {
            Self::AsRecorded(reader) => reader.read(out),
            Self::Moved { renderer, left } => {
                let frames = (*left).min(out.len() as u64 / 2) as usize;
                let (track, silence) = out.split_at_mut(2 * frames);
                if frames > 0 {
                    renderer.render(track);
                }
                silence.fill(0.0);
                *left -= frames as u64;
                frames
            }
        }
    }
}

fn temporary_wav(destination: &Path) -> PathBuf {
    let mut name = destination.file_name().unwrap_or_default().to_owned();
    name.push(".separatron-tmp.wav");
    destination.with_file_name(name)
}

fn write_wav(
    path: &Path,
    sample_rate: u32,
    total: u64,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64),
    render: &mut dyn FnMut(&mut [f32]),
) -> Result<(), AudioError> {
    let fail = |error: hound::Error| AudioError::Write(error.to_string());
    let spec =
        hound::WavSpec { channels: 2, sample_rate, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
    let mut writer = hound::WavWriter::create(path, spec).map_err(fail)?;
    let mut block = vec![0.0f32; 2 * BLOCK];
    let mut written = 0u64;
    let mut reported = 0.0;
    const FULL_SCALE: f32 = 8_388_607.0;
    while written < total {
        if cancel.load(Ordering::Relaxed) {
            drop(writer);
            let _ = std::fs::remove_file(path);
            return Err(AudioError::Cancelled);
        }
        let frames = (total - written).min(BLOCK as u64) as usize;
        render(&mut block[..2 * frames]);
        for sample in &block[..2 * frames] {
            let value = (sample.clamp(-1.0, 1.0) * FULL_SCALE).round() as i32;
            writer.write_sample(value).map_err(fail)?;
        }
        written += frames as u64;
        let done = written as f64 / total.max(1) as f64;
        if done - reported > 0.01 {
            reported = done;
            progress(done);
        }
    }
    writer.finalize().map_err(fail)?;
    progress(1.0);
    Ok(())
}

/// FLAC, or AAC 256 kbps in an .m4a, from a WAV file.
fn encode(ffmpeg: &Path, wav: &Path, destination: &Path, format: ExportFormat) -> Result<(), AudioError> {
    let mut command = std::process::Command::new(ffmpeg);
    command.args(["-y", "-v", "error", "-i"]).arg(wav);
    match format {
        ExportFormat::Flac => command.args(["-c:a", "flac"]),
        ExportFormat::Aac => command.args(["-c:a", "aac", "-b:a", "256k"]),
        ExportFormat::Wav => command.args(["-c:a", "pcm_s24le"]),
    };
    command.arg(destination);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window flashing up.
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().map_err(|error| AudioError::Write(error.to_string()))?;
    if output.status.success() {
        Ok(())
    } else {
        let detail = String::from_utf8_lossy(&output.stderr);
        Err(AudioError::Write(detail.lines().last().unwrap_or("FFmpeg failed.").to_owned()))
    }
}
