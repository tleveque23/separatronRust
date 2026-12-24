//! Fills an empty test library with the sample songs of the Swift app's snapshots (`SeedData.swift`): songs in
//! every state, two separated ones with made-up tracks, chords and lyrics (not a real song's), and a playlist.
//! For screenshots and trying the screens without real songs:
//!
//! `SEPARATRON_LIBRARY=/tmp/seed/Separatron.sqlite cargo run -p separatron-library --example seed_library -- [capo]`
//!
//! The tracks are 8 kHz mono noise shaped like their instrument in a waveform, written as FLAC with `ffmpeg` when
//! it is on `PATH` (else as WAV in the `.flac` file, which the player reads too). `capo` puts a capo on the
//! 12-track song, `SEED_KEY=2` before the command moves it to another key. Refuses to run without `SEPARATRON_LIBRARY` in the temp folder, or on a library with songs.

use separatron_core::{BeatsFile, GuitarSplit, SeparationPreset, SeparationState, StemKind, TempoRules};
use separatron_core::{ChordRules, ChordSpan, LyricLine, LyricWord, LyricsFile, LyricsSource};
use separatron_library::{Library, LibraryLocation, Song};
use std::path::{Path, PathBuf};

const DAY: f64 = 86_400.0;

/// Title, artist, seconds, preset, state, days ago.
type Sample = (&'static str, &'static str, f64, Option<SeparationPreset>, SeparationState, f64);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let capo: i32 = std::env::args().nth(1).map(|fret| fret.parse()).transpose()?.unwrap_or(0);
    let with_guitars = std::env::args().nth(2).is_some_and(|word| word == "guitars");
    let database = std::env::var_os("SEPARATRON_LIBRARY").map(PathBuf::from).ok_or("set SEPARATRON_LIBRARY")?;
    let temp = std::env::temp_dir().canonicalize()?;
    let inside_temp = database.parent().and_then(|parent| parent.canonicalize().ok()).is_some_and(|parent| {
        parent.starts_with(&temp) || parent.starts_with("/tmp") || parent.starts_with("/private/tmp")
    });
    if !inside_temp {
        return Err("SEPARATRON_LIBRARY must be in the temp folder".into());
    }
    let library = Library::open(&LibraryLocation::for_database(&database))?;
    if !library.songs()?.is_empty() {
        return Err("the library already has songs: seed an empty one".into());
    }
    let now = separatron_library::now();
    let samples: [Sample; 6] = [
        ("Bohemian Rhapsody", "Queen", 355.0, Some(SeparationPreset::Maximum), SeparationState::Separated, 0.0),
        ("Hotel California", "Eagles", 391.0, Some(SeparationPreset::Standard), SeparationState::Separated, 1.0),
        (
            "A very long rehearsal take recorded at the studio on Tuesday night",
            "",
            1_284.0,
            None,
            SeparationState::NotSeparated,
            2.0,
        ),
        ("Superstition", "Stevie Wonder", 266.0, Some(SeparationPreset::Fast), SeparationState::Separating, 3.0),
        (
            "Take Five",
            "The Dave Brubeck Quartet",
            324.0,
            Some(SeparationPreset::Standard),
            SeparationState::Failed,
            12.0,
        ),
        ("Clair de lune", "Claude Debussy", 300.0, None, SeparationState::NotSeparated, 30.0),
    ];
    let mut practice = Vec::new();
    for (index, (title, artist, seconds, preset, state, days_ago)) in samples.into_iter().enumerate() {
        let mut song = Song::new(title);
        song.artist = artist.to_owned();
        song.duration = seconds;
        song.source_file_name = format!("{title}.flac");
        song.source_extension = "flac".to_owned();
        song.preset = preset;
        song.created_at = now - days_ago * DAY - index as f64 * 60.0;
        let folder = library.folder(song.id);
        // Every song gets an original, so the player has something to load.
        write_track(StemKind::Other, seconds, &folder.original("flac"))?;
        library.add_song(&song)?;
        if state == SeparationState::Separated
            && let Some(preset) = preset
        {
            let kinds = preset.final_stems();
            for kind in &kinds {
                write_track(*kind, seconds, &folder.stem(*kind))?;
            }
            library.set_separated_stems(
                song.id,
                &kinds,
                if preset == SeparationPreset::Maximum { 312.0 } else { 104.0 },
            )?;
            // `guitars`: the split of the first song's guitar track, as the model leaves it.
            if with_guitars && preset == SeparationPreset::Maximum {
                for part in GuitarSplit::PARTS {
                    write_track(part, seconds, &folder.stem(part))?;
                }
                let levels = [(StemKind::Guitar, -18.0), (StemKind::AcousticGuitar, -24.0)];
                let levels =
                    levels.into_iter().chain([(StemKind::ElectricGuitar, -21.0), (StemKind::OtherGuitar, -26.0)]);
                let split =
                    GuitarSplit { loudest: levels.map(|(kind, level)| (kind.raw_value().to_owned(), level)).collect() };
                std::fs::write(folder.guitar_split(), serde_json::to_vec(&split)?)?;
                library.split_guitar(song.id, &split.parts())?;
            }
            // A few mixer settings, to show tracks that are off.
            for mut stem in library.stems(song.id)? {
                match (preset, stem.kind()) {
                    (SeparationPreset::Maximum, Some(StemKind::Crash)) => stem.is_muted = true,
                    (SeparationPreset::Maximum, Some(StemKind::Guitar)) => {
                        stem.volume = 0.6;
                        stem.pan = -0.5;
                    }
                    (SeparationPreset::Standard, Some(StemKind::Drums | StemKind::Other)) => stem.is_muted = true,
                    _ => continue,
                }
                library.update_stem(song.id, &stem)?;
            }
            ChordRules::save(&sample_chords(seconds), &folder.chords())?;
            sample_lyrics(seconds).save(&folder.lyrics())?;
            if preset == SeparationPreset::Maximum && capo != 0 {
                library.set_capo(song.id, capo)?;
            }
            // `SEED_KEY=2` moves the 12-track song two semitones up.
            if preset == SeparationPreset::Maximum
                && let Some(key) = std::env::var("SEED_KEY").ok().and_then(|key| key.parse().ok())
            {
                library.set_key_shift(song.id, key)?;
            }
            // The kick plays every half second: 120 BPM, a bar every 2 s. The other song has no beats yet,
            // to show Find Tempo.
            if preset == SeparationPreset::Maximum {
                let beats: Vec<f64> =
                    (0..).map(|index| f64::from(index) * 0.5).take_while(|time| *time < seconds).collect();
                let downbeats = beats.iter().copied().filter(|time| time % 2.0 == 0.0).collect();
                TempoRules::save(&BeatsFile { beats, downbeats }, &folder.beats())?;
            }
        }
        let error = (state == SeparationState::Failed).then_some("The model couldn’t be downloaded.");
        library.set_state(song.id, state, error)?;
        if ["Bohemian Rhapsody", "Take Five"].contains(&title) {
            practice.push(song.id);
        }
        println!("{title}");
    }
    library.new_playlist("Practice", &practice)?;
    println!("in {}", library.root().display());
    Ok(())
}

/// A made-up track that looks like its instrument in a waveform: 8 kHz mono noise shaped by an envelope per kind.
fn write_track(kind: StemKind, seconds: f64, path: &Path) -> std::io::Result<()> {
    let rate = 8_000u32;
    let frames = (seconds * rate as f64) as usize;
    let mut seed: u32 = 0x9E37_79B9u32.wrapping_add(kind.sort_index() as u32);
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f64 / (1u32 << 24) as f64 * 2.0 - 1.0
    };
    let pulse = |t: f64, period: f64, offset: f64, decay: f64| {
        let phase = (t - offset) % period;
        if phase < 0.0 { 0.0 } else { (-phase * decay).exp() }
    };
    let mut samples = Vec::with_capacity(frames * 2);
    for frame in 0..frames {
        let t = frame as f64 / rate as f64;
        let section = (t / 24.0) as usize % 4;
        let envelope = match kind {
            StemKind::Kick => 0.9 * pulse(t, 0.5, 0.0, 18.0),
            StemKind::Snare => 0.7 * pulse(t, 1.0, 0.5, 14.0),
            StemKind::Toms if section == 3 => 0.6 * pulse(t, 0.25, 0.0, 10.0),
            StemKind::Toms => 0.0,
            StemKind::Hihat => 0.25 * pulse(t, 0.25, 0.0, 30.0),
            StemKind::Ride if section == 2 => 0.3 * pulse(t, 0.5, 0.0, 4.0),
            StemKind::Ride => 0.02,
            StemKind::Crash => 0.6 * pulse(t, 24.0, 0.0, 1.2),
            StemKind::Drums => 0.8 * pulse(t, 0.5, 0.0, 18.0).max(pulse(t, 0.25, 0.0, 30.0) * 0.3),
            StemKind::Vocals | StemKind::LeadVocals if section == 1 => 0.05,
            StemKind::Vocals | StemKind::LeadVocals => {
                0.7 * (std::f64::consts::PI * t / 4.0).sin().max(0.0) * (0.6 + 0.4 * (t * 3.0).sin())
            }
            StemKind::BackingVocals if section >= 2 => 0.4 * (std::f64::consts::PI * t / 8.0).sin().max(0.0),
            StemKind::BackingVocals => 0.0,
            StemKind::Bass => 0.5 + 0.15 * (t * 2.0).sin(),
            StemKind::Guitar if section == 0 => 0.2,
            StemKind::Guitar => 0.55 * (0.7 + 0.3 * (t * 0.7).sin()),
            StemKind::AcousticGuitar => 0.4 * pulse(t, 0.5, 0.0, 5.0),
            StemKind::ElectricGuitar if section == 0 => 0.0,
            StemKind::ElectricGuitar => 0.5 * (0.7 + 0.3 * (t * 0.7).sin()),
            StemKind::OtherGuitar => 0.08 + 0.05 * (t * 0.3).sin(),
            StemKind::Piano if section == 1 => 0.6 * pulse(t, 1.5, 0.0, 2.0),
            StemKind::Piano => 0.1 * pulse(t, 3.0, 0.0, 2.0),
            StemKind::Other | StemKind::Instrumental => 0.15 + 0.1 * (t * 0.2).sin(),
        };
        let value = (envelope * noise()).clamp(-1.0, 1.0);
        samples.extend_from_slice(&((value * i16::MAX as f64) as i16).to_le_bytes());
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let wav = path.with_extension("seed.wav");
    std::fs::write(&wav, wav_file(rate, &samples))?;
    let encoded = std::process::Command::new("ffmpeg")
        .args(["-loglevel", "error", "-y", "-i"])
        .arg(&wav)
        .arg(path)
        .status()
        .is_ok_and(|status| status.success());
    if encoded { std::fs::remove_file(&wav) } else { std::fs::rename(&wav, path) }
}

/// A 16-bit mono WAV file around these samples.
fn wav_file(rate: u32, samples: &[u8]) -> Vec<u8> {
    let mut data = Vec::with_capacity(44 + samples.len());
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16u32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&rate.to_le_bytes());
    data.extend_from_slice(&(rate * 2).to_le_bytes());
    data.extend_from_slice(&2u16.to_le_bytes());
    data.extend_from_slice(&16u16.to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    data.extend_from_slice(samples);
    data
}

/// A chord progression over the whole song, two seconds a chord, with a slash chord and a 7th.
fn sample_chords(seconds: f64) -> Vec<ChordSpan> {
    let progression = ["C:maj", "G:maj/3", "A:min", "F:maj", "C:maj", "G:7", "C:maj", "N"];
    let step = 2.0;
    (0..)
        .map(|index| index as f64 * step)
        .take_while(|start| *start < seconds)
        .enumerate()
        .map(|(index, start)| ChordSpan {
            start,
            end: (start + step).min(seconds),
            chord: progression[index % progression.len()].to_owned(),
        })
        .collect()
}

/// Made-up lyrics (not a real song's): verses of four lines, a word every 0.6 s, a line every 8 s, an
/// instrumental break between verses.
fn sample_lyrics(seconds: f64) -> LyricsFile {
    let verse = [
        "Morning light across the quiet harbor",
        "Boats are waiting for the tide to turn",
        "Every rope and every sail remembers",
        "All the roads we took and had to learn",
    ];
    let mut lines = Vec::new();
    let mut start = 4.0;
    while start + 32.0 < seconds {
        for text in verse {
            let words: Vec<LyricWord> = text
                .split(' ')
                .enumerate()
                .map(|(index, word)| LyricWord {
                    text: word.to_owned(),
                    start: start + index as f64 * 0.6,
                    end: start + index as f64 * 0.6 + 0.5,
                })
                .collect();
            let end = words.last().map_or(start, |word| word.end);
            lines.push(LyricLine { start, end, words });
            start += 8.0;
        }
        start += 16.0;
    }
    LyricsFile { source: LyricsSource::Lrclib, language: Some("en".to_owned()), lines }
}
