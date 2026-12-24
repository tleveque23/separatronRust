mod common;

use common::*;
use separatron_audio::{AudioError, Exporter, TrackSource};
use separatron_core::ExportFormat;
use std::sync::atomic::AtomicBool;

fn source(name: &str, path: std::path::PathBuf, gain: f32, pan: f32) -> TrackSource {
    TrackSource { name: name.to_owned(), path, gain, pan, keeps_pitch: false }
}

#[test]
fn the_mix_is_a_24_bit_wav_with_the_mixer_settings() {
    let dir = tempfile::tempdir().unwrap();
    let a = constant(dir.path(), "a.wav", 44_100, 1.0, [0.5, 0.5]);
    let b = constant(dir.path(), "b.wav", 48_000, 1.5, [0.25, 0.25]);
    let muted = constant(dir.path(), "c.wav", 44_100, 3.0, [0.9, 0.9]);
    let out = dir.path().join("Song (mix).wav");
    let mut reports = Vec::new();
    Exporter::render_mix(
        &[source("A", a, 1.0, 1.0), source("B", b, 1.0, 0.0), source("C", muted, 0.0, 0.0)],
        &out,
        ExportFormat::Wav,
        None,
        0,
        &AtomicBool::new(false),
        |done| reports.push(done),
    )
    .unwrap();
    assert_eq!(reports.last(), Some(&1.0));
    let mut reader = hound::WavReader::open(&out).unwrap();
    let spec = reader.spec();
    assert_eq!((spec.channels, spec.bits_per_sample, spec.sample_rate), (2, 24, 48_000));
    // The muted 3 s track doesn't make it longer.
    assert_eq!(reader.duration(), 72_000);
    let samples: Vec<i32> = reader.samples::<i32>().map(Result::unwrap).collect();
    let full = 8_388_607.0;
    // A is panned right: its left side is gone.
    assert!(((samples[2_000] as f64 / full) - 0.25).abs() < 1e-3);
    assert!(((samples[2_001] as f64 / full) - 0.75).abs() < 1e-3);
}

#[test]
fn nothing_audible_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let a = constant(dir.path(), "a.wav", 44_100, 1.0, [0.5, 0.5]);
    let result = Exporter::render_mix(
        &[source("A", a, 0.0, 0.0)],
        &dir.path().join("mix.wav"),
        ExportFormat::Wav,
        None,
        0,
        &AtomicBool::new(false),
        |_| {},
    );
    assert_eq!(result, Err(AudioError::NothingAudible));
}

#[test]
fn flac_and_aac_need_ffmpeg() {
    let dir = tempfile::tempdir().unwrap();
    let a = constant(dir.path(), "a.wav", 44_100, 1.0, [0.5, 0.5]);
    let out = dir.path().join("mix.flac");
    let result = Exporter::render_mix(
        &[source("A", a, 1.0, 0.0)],
        &out,
        ExportFormat::Flac,
        Some(&dir.path().join("no-ffmpeg")),
        0,
        &AtomicBool::new(false),
        |_| {},
    );
    assert_eq!(result, Err(AudioError::NoFfmpeg));
    assert!(!out.exists());
}

#[test]
fn cancel_leaves_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let a = constant(dir.path(), "a.wav", 44_100, 1.0, [0.5, 0.5]);
    let out = dir.path().join("mix.wav");
    let result = Exporter::render_mix(
        &[source("A", a, 1.0, 0.0)],
        &out,
        ExportFormat::Wav,
        None,
        0,
        &AtomicBool::new(true),
        |_| {},
    );
    assert_eq!(result, Err(AudioError::Cancelled));
    assert!(!out.exists());
}

#[test]
fn flac_and_aac_with_ffmpeg() {
    let Some(ffmpeg) = std::env::var_os("PATH")
        .and_then(|paths| std::env::split_paths(&paths).map(|dir| dir.join("ffmpeg")).find(|path| path.is_file()))
    else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let tone = sine(dir.path(), "tone.wav", 44_100, 2, 1.0, 440.0, 0.5);
    for format in [ExportFormat::Flac, ExportFormat::Aac] {
        let out = dir.path().join(format!("Song - Bass.{}", format.file_extension()));
        Exporter::convert(&tone, &out, format, Some(&ffmpeg), 0, &AtomicBool::new(false), |_| {}).unwrap();
        let mut reader = separatron_audio::TrackReader::open(&out).unwrap();
        assert!((reader.duration() - 1.0).abs() < 0.05, "{format:?} {}", reader.duration());
        let mut block = vec![0.0; 2 * 22_050];
        reader.seek(0.25).unwrap();
        reader.read(&mut block);
        assert!((frequency(&block, 44_100) - 440.0).abs() < 10.0, "{format:?}");
        assert!(!dir.path().join(format!("Song - Bass.{}.separatron-tmp.wav", format.file_extension())).exists());
    }
    // FLAC to FLAC is a copy.
    let flac = dir.path().join("Song - Bass.flac");
    let copy = dir.path().join("copy.flac");
    Exporter::convert(&flac, &copy, ExportFormat::Flac, None, 0, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(std::fs::read(&flac).unwrap(), std::fs::read(&copy).unwrap());
}

#[test]
fn unique_names_count_up() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(Exporter::unique("Song (mix).wav", dir.path()), dir.path().join("Song (mix).wav"));
    std::fs::write(dir.path().join("Song (mix).wav"), b"x").unwrap();
    std::fs::write(dir.path().join("Song (mix) 2.wav"), b"xy").unwrap();
    assert_eq!(Exporter::unique("Song (mix).wav", dir.path()), dir.path().join("Song (mix) 3.wav"));
    std::fs::create_dir(dir.path().join("Song - tracks")).unwrap();
    assert_eq!(Exporter::unique("Song - tracks", dir.path()), dir.path().join("Song - tracks 2"));
    assert_eq!(Exporter::size(dir.path()), 3);
}

/// The samples of a WAV file, left side, 1 at full scale, and its frames.
fn left(path: &std::path::Path) -> Vec<f32> {
    let mut reader = hound::WavReader::open(path).unwrap();
    reader.samples::<i32>().step_by(2).map(|sample| sample.unwrap() as f32 / 8_388_607.0).collect()
}

fn hz(left: &[f32]) -> f64 {
    let stereo: Vec<f32> = left.iter().flat_map(|sample| [*sample, *sample]).collect();
    frequency(&stereo, 44_100)
}

#[test]
fn a_track_exported_in_another_key_keeps_its_length_and_its_place() {
    let dir = tempfile::tempdir().unwrap();
    // Silence, then a tone from 1 s to 2 s.
    let tone = dir.path().join("tone.wav");
    write_wav(&tone, 44_100, 2, 3.0, |frame, _| {
        let time = frame as f64 / 44_100.0;
        if (1.0..2.0).contains(&time) { 0.5 * (std::f64::consts::TAU * 440.0 * time).sin() as f32 } else { 0.0 }
    });
    for (semitones, expected) in [(0, 440.0), (3, 523.25), (-5, 329.63)] {
        let out = dir.path().join("out.wav");
        let mut last = 0.0;
        let cancel = AtomicBool::new(false);
        Exporter::convert(&tone, &out, ExportFormat::Wav, None, semitones, &cancel, |done| last = done).unwrap();
        assert_eq!(last, 1.0);
        let samples = left(&out);
        assert_eq!(samples.len(), 3 * 44_100, "{semitones}");
        let found = hz(&samples[44_100 * 5 / 4..44_100 * 7 / 4]);
        assert!((found - expected).abs() < 4.0, "{found} Hz at {semitones}, not {expected}");
        // Silence before and after, but for the edges the stretch rounds.
        let loudest = |range: std::ops::Range<usize>| samples[range].iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
        assert!(loudest(0..44_100 * 9 / 10) < 0.01 && loudest(44_100 * 21 / 10..3 * 44_100) < 0.01, "{semitones}");
    }
}

#[test]
fn a_mix_in_another_key_leaves_the_drums() {
    let dir = tempfile::tempdir().unwrap();
    let bass = sine(dir.path(), "bass.wav", 44_100, 2, 2.0, 220.0, 0.5);
    let drums = sine(dir.path(), "drums.wav", 44_100, 2, 2.0, 900.0, 0.5);
    let out = dir.path().join("mix.wav");
    let mix = |bass_gain: f32, drums_gain: f32| {
        let mut sources =
            [source("Bass", bass.clone(), bass_gain, 0.0), source("Drums", drums.clone(), drums_gain, 0.0)];
        sources[1].keeps_pitch = true;
        Exporter::render_mix(&sources, &out, ExportFormat::Wav, None, 2, &AtomicBool::new(false), |_| {}).unwrap();
        left(&out)
    };
    let (only_bass, only_drums, both) = (mix(1.0, 0.0), mix(0.0, 1.0), mix(1.0, 1.0));
    let middle = 44_100 / 2..44_100 * 3 / 2;
    assert_eq!(both.len(), 88_200);
    assert!((hz(&only_bass[middle.clone()]) - 246.94).abs() < 2.0);
    assert!((hz(&only_drums[middle.clone()]) - 900.0).abs() < 2.0);
    for index in middle {
        assert!((both[index] - only_bass[index] - only_drums[index]).abs() < 1e-4);
    }
}
