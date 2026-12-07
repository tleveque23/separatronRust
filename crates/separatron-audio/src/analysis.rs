//! What the screens read of an audio file: its length and tags (import), and its waveform peaks,
//! cached in the song folder (`peaks/<kind>.bin`, the Swift app's `SPK1` format).

use crate::{AudioError, TrackReader};
use separatron_core::Peaks;
use separatron_core::peaks::PeaksBuilder;
use std::fs::File;
use std::path::Path;
use std::time::SystemTime;
use symphonia::core::formats::FormatOptions;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, MetadataRevision, StandardTag};

/// The length of an audio file and the title and artist its tags carry.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AudioInfo {
    /// Seconds.
    pub duration: f64,
    pub title: Option<String>,
    pub artist: Option<String>,
}

/// Reads the length and the tags. Fails when the file isn't audio this app can play.
pub fn audio_info(path: &Path) -> Result<AudioInfo, AudioError> {
    let reader = TrackReader::open(path)?;
    let mut info = AudioInfo { duration: reader.duration(), ..AudioInfo::default() };
    if info.duration <= 0.0 {
        info.duration = decoded_length(path)?;
    }
    if let Ok(revision) = tags(path) {
        for tag in revision.iter().flat_map(|revision| revision.media.tags.iter()) {
            match &tag.std {
                Some(StandardTag::TrackTitle(value)) if info.title.is_none() => info.title = clean(value),
                Some(StandardTag::Artist(value)) if info.artist.is_none() => info.artist = clean(value),
                _ => {}
            }
        }
    }
    Ok(info)
}

fn clean(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// Every metadata revision of the file: tags before the audio (ID3v2) and in the container.
fn tags(path: &Path) -> Result<Vec<MetadataRevision>, AudioError> {
    let fail = |detail: String| AudioError::Open { path: path.to_owned(), detail };
    let file = File::open(path).map_err(|error| fail(error.to_string()))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|ext| ext.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, stream, FormatOptions::default(), MetadataOptions::default())
        .map_err(|error| fail(error.to_string()))?;
    let mut metadata = format.metadata();
    let mut revisions = Vec::new();
    if let Some(revision) = metadata.current() {
        revisions.push(revision.clone());
    }
    while !metadata.is_latest() {
        metadata.pop();
        if let Some(revision) = metadata.current() {
            revisions.push(revision.clone());
        }
    }
    Ok(revisions)
}

/// The length of a file whose header doesn't say, by decoding it.
fn decoded_length(path: &Path) -> Result<f64, AudioError> {
    let mut reader = TrackReader::open(path)?;
    let mut block = vec![0.0f32; 2 * 8_192];
    let mut frames = 0usize;
    loop {
        let read = reader.read(&mut block);
        if read == 0 {
            break;
        }
        frames += read;
    }
    Ok(frames as f64 / f64::from(reader.sample_rate()))
}

/// The peaks of a whole file, read in blocks of about 1.5 s.
pub fn build_peaks(path: &Path) -> Result<Peaks, AudioError> {
    let mut reader = TrackReader::open(path)?;
    let mut builder = PeaksBuilder::new(f64::from(reader.sample_rate()));
    let mut block = vec![0.0f32; 2 * 65_536];
    let mut left = Vec::with_capacity(65_536);
    let mut right = Vec::with_capacity(65_536);
    loop {
        let frames = reader.read(&mut block);
        if frames == 0 {
            break;
        }
        left.clear();
        right.clear();
        for frame in block[..2 * frames].as_chunks::<2>().0 {
            left.push(frame[0]);
            right.push(frame[1]);
        }
        builder.append(&[&left, &right]);
    }
    Ok(builder.finish())
}

/// The peaks from the cache when it is newer than the audio, else built and saved there.
/// A cache that can't be written only costs a rebuild next time.
pub fn load_or_build_peaks(audio: &Path, cache: &Path) -> Result<Peaks, AudioError> {
    let audio_date = modified(audio)
        .ok_or_else(|| AudioError::Open { path: audio.to_owned(), detail: "file not found".to_owned() })?;
    if modified(cache).is_some_and(|date| date >= audio_date)
        && let Some(peaks) = std::fs::read(cache).ok().and_then(|bytes| Peaks::decode(&bytes))
    {
        return Ok(peaks);
    }
    let peaks = build_peaks(audio)?;
    if let Some(folder) = cache.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let temporary = cache.with_extension("tmp");
    if std::fs::write(&temporary, peaks.encoded()).is_ok() {
        let _ = std::fs::rename(&temporary, cache);
    }
    Ok(peaks)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|metadata| metadata.modified()).ok()
}
