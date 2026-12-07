mod common;

use common::*;
use separatron_audio::{audio_info, build_peaks, load_or_build_peaks};
use separatron_core::Peaks;

#[test]
fn reads_the_length_of_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tone.wav");
    write_wav(&path, 44_100, 2, 1.5, |frame, _| (frame as f32 * 0.01).sin() * 0.5);
    let info = audio_info(&path).unwrap();
    assert!((info.duration - 1.5).abs() < 1e-3);
    assert_eq!(info.title, None);
}

#[test]
fn a_file_that_isnt_audio_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.mp3");
    std::fs::write(&path, b"not audio at all").unwrap();
    assert!(audio_info(&path).is_err());
}

#[test]
fn peaks_follow_the_loudness() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("half.wav");
    // Silent first half, loud second half.
    write_wav(&path, 44_100, 1, 2.0, |frame, _| if frame < 44_100 { 0.0 } else { 0.8 });
    let peaks = build_peaks(&path).unwrap();
    assert!((peaks.duration() - 2.0).abs() < 0.05);
    let columns = peaks.columns(0.0, 2.0, 4);
    assert_eq!(columns[0], (0.0, 0.0));
    assert!((columns[3].1 - 0.8).abs() < 1e-3);
}

#[test]
fn peaks_are_cached_beside_the_song_and_rebuilt_when_the_audio_changes() {
    let dir = tempfile::tempdir().unwrap();
    let audio = dir.path().join("stems/vocals.wav");
    let cache = dir.path().join("peaks/vocals.bin");
    std::fs::create_dir_all(audio.parent().unwrap()).unwrap();
    write_wav(&audio, 44_100, 1, 0.5, |_, _| 0.5);
    let first = load_or_build_peaks(&audio, &cache).unwrap();
    let saved = Peaks::decode(&std::fs::read(&cache).unwrap()).unwrap();
    assert_eq!(saved, first);
    // A newer audio file (a new separation) is read again.
    std::thread::sleep(std::time::Duration::from_millis(20));
    write_wav(&audio, 44_100, 1, 0.5, |_, _| 0.25);
    let second = load_or_build_peaks(&audio, &cache).unwrap();
    assert!((second.maxs()[0] - 0.25).abs() < 1e-3);
}
