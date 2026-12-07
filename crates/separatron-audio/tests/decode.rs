mod common;

use common::*;
use separatron_audio::TrackReader;

#[test]
fn reads_every_frame_of_a_stereo_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ramp.wav");
    write_wav(&path, 44_100, 2, 0.5, |frame, channel| frame as f32 / 100_000.0 * if channel == 0 { 1.0 } else { -1.0 });
    let mut reader = TrackReader::open(&path).unwrap();
    assert_eq!(reader.sample_rate(), 44_100);
    assert!((reader.duration() - 0.5).abs() < 1e-6);
    let mut all = Vec::new();
    let mut block = vec![0.0; 2 * 1_000];
    loop {
        let frames = reader.read(&mut block);
        all.extend_from_slice(&block[..2 * frames]);
        if frames < 1_000 {
            // The rest of the block is silence.
            assert!(block[2 * frames..].iter().all(|s| *s == 0.0));
            break;
        }
    }
    assert_eq!(all.len(), 2 * 22_050);
    assert_eq!(&all[2 * 1_234..2 * 1_234 + 2], &[0.01234, -0.01234]);
}

#[test]
fn a_mono_file_plays_on_both_sides() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mono.wav");
    write_wav(&path, 48_000, 1, 0.1, |_, _| 0.25);
    let mut reader = TrackReader::open(&path).unwrap();
    let mut block = vec![0.0; 2 * 10];
    assert_eq!(reader.read(&mut block), 10);
    assert!(block.iter().all(|s| *s == 0.25));
}

#[test]
fn seeks_to_the_exact_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ramp.wav");
    write_wav(&path, 44_100, 2, 2.0, |frame, _| frame as f32 / 1_000_000.0);
    let mut reader = TrackReader::open(&path).unwrap();
    let mut block = vec![0.0; 2 * 4];
    reader.seek(1.5).unwrap();
    reader.read(&mut block);
    assert_eq!(block[0], 66_150.0 / 1_000_000.0);
    // Back to the start.
    reader.seek(0.0).unwrap();
    reader.read(&mut block);
    assert_eq!(block[0], 0.0);
    assert_eq!(block[2], 1.0 / 1_000_000.0);
    // Past the end: silence.
    reader.seek(5.0).ok();
    assert_eq!(reader.read(&mut block), 0);
}

#[test]
fn reads_flac_made_by_ffmpeg() {
    // The stems are FLAC. Skipped where FFmpeg isn't installed.
    let Ok(ffmpeg) = which("ffmpeg") else { return };
    let dir = tempfile::tempdir().unwrap();
    let wav = sine(dir.path(), "tone.wav", 44_100, 2, 1.0, 440.0, 0.5);
    let flac = dir.path().join("tone.flac");
    let status = std::process::Command::new(ffmpeg)
        .args(["-y", "-v", "error", "-i"])
        .arg(&wav)
        .args(["-c:a", "flac", "-sample_fmt", "s16"])
        .arg(&flac)
        .status()
        .unwrap();
    assert!(status.success());
    let mut reader = TrackReader::open(&flac).unwrap();
    assert!((reader.duration() - 1.0).abs() < 1e-3);
    reader.seek(0.5).unwrap();
    let mut block = vec![0.0; 2 * 8_820];
    assert_eq!(reader.read(&mut block), 8_820);
    assert!((frequency(&block, 44_100) - 440.0).abs() < 10.0);
}

#[test]
fn a_missing_file_says_so() {
    let error = TrackReader::open(std::path::Path::new("/nowhere/bass.flac")).err().unwrap();
    assert!(error.to_string().contains("bass.flac"));
}

fn which(program: &str) -> Result<std::path::PathBuf, ()> {
    let paths = std::env::var_os("PATH").ok_or(())?;
    std::env::split_paths(&paths).map(|dir| dir.join(program)).find(|path| path.is_file()).ok_or(())
}
