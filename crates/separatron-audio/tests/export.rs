mod common;

use common::*;
use separatron_audio::{AudioError, Exporter, TrackSource};
use separatron_core::ExportFormat;
use std::sync::atomic::AtomicBool;

fn source(name: &str, path: std::path::PathBuf, gain: f32, pan: f32) -> TrackSource {
    TrackSource { name: name.to_owned(), path, gain, pan }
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
        Exporter::convert(&tone, &out, format, Some(&ffmpeg), &AtomicBool::new(false)).unwrap();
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
    Exporter::convert(&flac, &copy, ExportFormat::Flac, None, &AtomicBool::new(false)).unwrap();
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
