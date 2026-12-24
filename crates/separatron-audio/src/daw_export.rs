//! Writes a song's tracks as a project for another audio app: an Audacity project (one SQLite file)
//! or a SoundCraft session (a folder with its audio). The documents come from the core's
//! `daw_project`. Port of the Swift app's `DAWExporter`.

use crate::AudioError;
use crate::export::ExportReader;
use rusqlite::{Connection, params};
use separatron_core::{
    AudacityBlock, AudacityChannel, AudacityDocument, AudacityFormat, AudacityVersion, DawProject, ExportNaming,
    KeyRules, SoundCraftSession, SoundCraftSource,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Frames read at a time.
const BLOCK: usize = 4_096;

/// Writes projects for other audio apps.
pub struct DawExporter;

impl DawExporter {
    /// The tracks' readers, moved by `key` semitones but for those that keep their pitch, all at the first
    /// one's rate, and that rate.
    fn open(project: &DawProject, paths: &[PathBuf], key: i32) -> Result<(Vec<ExportReader>, u32), AudioError> {
        let mut readers = Vec::new();
        let mut rate = None;
        for (track, path) in project.tracks.iter().zip(paths) {
            let reader = ExportReader::open(path, KeyRules::shift_of(track.kind, key), rate)?;
            rate.get_or_insert(reader.sample_rate());
            readers.push(reader);
        }
        Ok((readers, rate.ok_or(AudioError::NothingAudible)?))
    }

    /// Reads a whole track, one stereo block at a time, giving each block to `take`. Returns its frames.
    fn read_all(
        reader: &mut ExportReader,
        cancel: &AtomicBool,
        mut take: impl FnMut(&[f32]) -> Result<(), AudioError>,
    ) -> Result<u64, AudioError> {
        let mut block = vec![0.0f32; 2 * BLOCK];
        let mut frames = 0u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(AudioError::Cancelled);
            }
            let read = reader.read(&mut block);
            if read == 0 {
                return Ok(frames);
            }
            take(&block[..2 * read])?;
            frames += read as u64;
        }
    }

    /// An Audacity project of the tracks in `paths` (the same order as `project.tracks`), with the
    /// chords and the lyrics as label tracks. `key`: semitones from the song's own key, the drums excepted.
    /// `progress` gets 0...1.
    pub fn audacity(
        project: &DawProject,
        paths: &[PathBuf],
        key: i32,
        destination: &Path,
        version: AudacityVersion,
        cancel: &AtomicBool,
        mut progress: impl FnMut(f64),
    ) -> Result<(), AudioError> {
        let (mut readers, rate) = Self::open(project, paths, key)?;
        let project = DawProject { sample_rate: rate, ..project.clone() };
        let _ = std::fs::remove_file(destination);
        let result = Self::write_audacity(&project, &mut readers, destination, version, cancel, &mut progress);
        if result.is_err() {
            let _ = std::fs::remove_file(destination);
        }
        result
    }

    fn write_audacity(
        project: &DawProject,
        readers: &mut [ExportReader],
        destination: &Path,
        version: AudacityVersion,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f64),
    ) -> Result<(), AudioError> {
        let fail = |error: rusqlite::Error| AudioError::Write(error.to_string());
        let mut db = Connection::open(destination).map_err(fail)?;
        db.execute_batch(&format!(
            "PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF; PRAGMA page_size = 65536; PRAGMA application_id = {}; PRAGMA user_version = {};",
            AudacityFormat::APPLICATION_ID,
            version.user_version()
        ))
        .map_err(fail)?;
        db.execute_batch(AudacityFormat::SCHEMA).map_err(fail)?;

        let transaction = db.transaction().map_err(fail)?;
        let mut channels = Vec::new();
        {
            let mut insert = transaction
                .prepare(
                    "INSERT INTO sampleblocks (sampleformat, summin, summax, sumrms, summary256, summary64k, samples) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                )
                .map_err(fail)?;
            let mut store = |samples: &[f32]| -> Result<(i64, usize), AudioError> {
                let block = AudacityBlock::new(samples);
                insert
                    .execute(params![
                        AudacityFormat::FLOAT_SAMPLES,
                        f64::from(block.min),
                        f64::from(block.max),
                        f64::from(block.rms),
                        block.summary256,
                        block.summary64k,
                        block.samples
                    ])
                    .map_err(fail)?;
                Ok((transaction.last_insert_rowid(), samples.len()))
            };
            let count = readers.len();
            for (index, reader) in readers.iter_mut().enumerate() {
                let (mut left, mut right) = (AudacityChannel::default(), AudacityChannel::default());
                let size = AudacityFormat::MAX_BLOCK_SAMPLES;
                let (mut left_samples, mut right_samples) = (Vec::with_capacity(size), Vec::with_capacity(size));
                let duration = reader.duration().max(0.001) * f64::from(project.sample_rate);
                let mut frames = 0u64;
                Self::read_all(reader, cancel, |block| {
                    for frame in block.as_chunks::<2>().0 {
                        left_samples.push(frame[0]);
                        right_samples.push(frame[1]);
                        if left_samples.len() == size {
                            left.blocks.push(store(&left_samples)?);
                            right.blocks.push(store(&right_samples)?);
                            left_samples.clear();
                            right_samples.clear();
                        }
                    }
                    frames += (block.len() / 2) as u64;
                    progress(((index as f64 + (frames as f64 / duration).min(1.0)) / count as f64).min(0.99));
                    Ok(())
                })?;
                if !left_samples.is_empty() {
                    left.blocks.push(store(&left_samples)?);
                    right.blocks.push(store(&right_samples)?);
                }
                channels.push(vec![left, right]);
            }
        }
        let (dict, doc) = AudacityDocument::build(project, &channels, version);
        transaction
            .execute("INSERT INTO project (id, dict, doc) VALUES (1, ?1, ?2)", params![dict, doc])
            .map_err(fail)?;
        transaction.commit().map_err(fail)?;
        db.close().map_err(|(_, error)| fail(error))?;
        progress(1.0);
        Ok(())
    }

    /// A SoundCraft session in a new folder `<folder>/<title>`: `<title>.scraft` and the tracks as
    /// 32-bit float WAV files in `Audio Files/`. Returns the session's folder.
    pub fn soundcraft(
        project: &DawProject,
        paths: &[PathBuf],
        key: i32,
        folder: &Path,
        cancel: &AtomicBool,
        mut progress: impl FnMut(f64),
    ) -> Result<PathBuf, AudioError> {
        let (mut readers, rate) = Self::open(project, paths, key)?;
        let project = DawProject { sample_rate: rate, ..project.clone() };
        let target = crate::Exporter::unique(&ExportNaming::safe(&project.title), folder);
        let result = Self::write_soundcraft(&project, &mut readers, &target, cancel, &mut progress);
        if result.is_err() {
            let _ = std::fs::remove_dir_all(&target);
        }
        result.map(|()| target)
    }

    fn write_soundcraft(
        project: &DawProject,
        readers: &mut [ExportReader],
        target: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f64),
    ) -> Result<(), AudioError> {
        let io = |error: std::io::Error| AudioError::Write(error.to_string());
        let wav = |error: hound::Error| AudioError::Write(error.to_string());
        let audio = target.join(SoundCraftSession::AUDIO_FOLDER);
        std::fs::create_dir_all(&audio).map_err(io)?;
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: project.sample_rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut sources = Vec::new();
        let mut taken: Vec<String> = Vec::new();
        let count = readers.len();
        for (index, (reader, track)) in readers.iter_mut().zip(&project.tracks).enumerate() {
            // Two tracks of the same name get "Bass.wav" and "Bass 2.wav".
            let mut file = ExportNaming::session_track_file(&track.name);
            let mut number = 2;
            while taken.iter().any(|name| name.eq_ignore_ascii_case(&file)) {
                file = ExportNaming::session_track_file(&format!("{} {number}", track.name));
                number += 1;
            }
            taken.push(file.clone());
            let mut writer = hound::WavWriter::create(audio.join(&file), spec).map_err(wav)?;
            let duration = reader.duration().max(0.001) * f64::from(project.sample_rate);
            let mut written = 0u64;
            let frames = Self::read_all(reader, cancel, |block| {
                for sample in block {
                    writer.write_sample(*sample).map_err(wav)?;
                }
                written += (block.len() / 2) as u64;
                progress(((index as f64 + (written as f64 / duration).min(1.0)) / count as f64).min(0.99));
                Ok(())
            })?;
            writer.finalize().map_err(wav)?;
            sources.push(SoundCraftSource { file, channels: 2, frames });
        }
        let session = SoundCraftSession::json(project, &sources);
        let file = target.join(ExportNaming::project_file(&project.title, SoundCraftSession::EXTENSION));
        std::fs::write(file, session).map_err(io)?;
        progress(1.0);
        Ok(())
    }
}
