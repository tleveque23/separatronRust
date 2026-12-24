mod common;

use common::*;
use separatron_audio::{Player, TrackSource};
use separatron_core::Beat;
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// One test at a time on the output device.
static DEVICE: Mutex<()> = Mutex::new(());

fn source(name: &str, path: std::path::PathBuf) -> TrackSource {
    TrackSource { name: name.to_owned(), path, gain: 1.0, pan: 0.0, keeps_pitch: false }
}

#[test]
fn load_names_the_missing_files() {
    let dir = tempfile::tempdir().unwrap();
    let bass = constant(dir.path(), "bass.wav", 44_100, 2.0, [0.1, 0.1]);
    let mut player = Player::new();
    let missing = player.load(&[source("Vocals", dir.path().join("vocals.flac")), source("Bass", bass)]);
    assert_eq!(missing, vec!["Vocals".to_owned()]);
    assert!(player.has_tracks());
    assert_eq!(player.duration(), 2.0);
    // The mixer of the second track reaches its control; the missing one is ignored.
    player.set_track(1, 0.5, -0.5, false);
    assert_eq!(player.gain(1), Some(0.25));
    player.set_track(1, 0.5, -0.5, true);
    assert_eq!(player.gain(1), Some(0.0));
    player.set_track(0, 1.0, 0.0, false);
    assert_eq!(player.gain(0), None);

    player.seek(5.0);
    assert_eq!(player.position(), 2.0);
    player.skip(-0.5);
    assert_eq!(player.position(), 1.5);
    player.return_to_start();
    assert_eq!(player.position(), 0.0);

    // Nothing to play: play does nothing.
    let missing = player.load(&[source("Original", dir.path().join("original.mp3"))]);
    assert_eq!(missing, vec!["Original".to_owned()]);
    assert!(!player.has_tracks());
    player.play();
    assert!(!player.is_playing());
}

#[test]
fn speed_and_volume_stay_in_range() {
    let mut player = Player::new();
    player.set_rate(0.1);
    assert_eq!(player.rate(), 0.5);
    player.set_rate(1.234);
    assert_eq!(player.rate(), 1.25);
    player.set_master_volume(1.5);
    assert_eq!(player.master_volume(), 1.5);
    player.set_master_volume(3.0);
    assert_eq!(player.master_volume(), 2.0);
    player.set_master_volume(-1.0);
    assert_eq!(player.master_volume(), 0.0);
    assert_eq!(player.take_levels(), (0.0, 0.0));
    player.set_looping(true);
    assert!(player.is_looping());
}

/// Plays through the real output device: `cargo test -p separatron-audio --test player -- --ignored`.
#[test]
#[ignore = "plays sound on the default output device"]
fn plays_through_the_output_device() {
    let _device = DEVICE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let tone = sine(dir.path(), "tone.wav", 44_100, 2, 4.0, 440.0, 0.1);
    let low = sine(dir.path(), "low.wav", 44_100, 2, 4.0, 220.0, 0.1);
    let mut player = Player::new();
    assert!(player.load(&[source("Tone", tone), source("Low", low)]).is_empty());
    player.play();
    sleep(Duration::from_millis(1_000));
    assert_eq!(player.error(), None);
    let state = player.state();
    println!("after 1 s at 100 %: {:.3} s", state.position);
    assert!(state.is_playing);
    assert!((state.position - 1.0).abs() < 0.2, "{}", state.position);

    // Half speed, same pitch.
    player.set_rate(0.5);
    let before = player.position();
    sleep(Duration::from_millis(1_000));
    let moved = player.position() - before;
    println!("1 s at 50 %: moved {moved:.3} s");
    assert!((moved - 0.5).abs() < 0.15, "{moved}");

    // Pause keeps the place.
    player.pause();
    sleep(Duration::from_millis(100));
    let paused = player.position();
    sleep(Duration::from_millis(300));
    assert_eq!(player.position(), paused);

    // Mute one track, solo-like, then seek near the end and loop.
    player.set_track(1, 1.0, 0.0, true);
    player.set_rate(1.0);
    player.set_looping(true);
    player.seek(3.5);
    player.play();
    sleep(Duration::from_millis(1_000));
    let looped = player.position();
    println!("looped to {looped:.3} s");
    assert!(player.is_playing());
    assert!(looped < 1.0, "{looped}");

    // Without the loop it stops at the start.
    player.set_looping(false);
    player.seek(3.7);
    sleep(Duration::from_millis(800));
    assert!(!player.is_playing());
    assert_eq!(player.position(), 0.0);
}

/// A song at another sample rate than the one before plays at its own speed: the output follows its rate.
/// `cargo test -p separatron-audio --test player -- --ignored`.
#[test]
#[ignore = "plays sound on the default output device"]
fn a_song_at_another_rate_plays_at_its_speed() {
    let _device = DEVICE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().unwrap();
    // The sample library's made-up tracks are at 8 kHz, real songs at 44.1 or 48 kHz.
    let low_rate = sine(dir.path(), "low_rate.wav", 8_000, 1, 4.0, 440.0, 0.1);
    let song = sine(dir.path(), "song.wav", 44_100, 2, 4.0, 220.0, 0.1);
    let mut player = Player::new();
    for (rate, path) in [(8_000, low_rate.clone()), (44_100, song), (8_000, low_rate)] {
        assert!(player.load(&[source("Track", path)]).is_empty());
        player.play();
        sleep(Duration::from_millis(1_000));
        assert_eq!(player.error(), None);
        let position = player.position();
        println!("{rate} Hz: 1 s played {position:.3} s");
        assert!((position - 1.0).abs() < 0.2, "{rate} Hz: {position}");
        player.pause();
    }
}

/// The count through the real device, silent: the numbers in time, the song waiting at its start, then playing.
/// `cargo test -p separatron-audio --test player -- --ignored`.
#[test]
#[ignore = "opens the default output device"]
fn counts_before_the_song_on_the_device() {
    let _device = DEVICE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let path = sine(dir.path(), "song.wav", 44_100, 2, 20.0, 220.0, 0.1);
    let mut player = Player::new();
    player.set_master_volume(0.0);
    let sources: Vec<_> = (0..12).map(|index| source(&format!("Track {index}"), path.clone())).collect();
    assert!(player.load(&sources).is_empty());
    let beats = (0..40).map(|index| Beat { time: f64::from(index) * 0.5, is_downbeat: index % 4 == 0 }).collect();
    player.set_metronome_beats(beats);
    player.set_count_in_on(true);
    for rate in [1.0, 0.75] {
        player.set_rate(rate);
        player.toggle_playback();
        let begin = Instant::now();
        let mut seen: Vec<(u32, f64)> = Vec::new();
        let position = loop {
            let state = player.state();
            assert!(state.is_playing && begin.elapsed() < Duration::from_secs(8));
            if let Some(number) = state.count {
                assert_eq!(state.position, 0.0);
                if seen.last().is_none_or(|(last, _)| *last != number) {
                    seen.push((number, begin.elapsed().as_secs_f64()));
                }
            } else if !seen.is_empty() {
                break state.position;
            }
            sleep(Duration::from_millis(1));
        };
        let song = begin.elapsed().as_secs_f64();
        println!("{rate}: {seen:.3?}, song at {song:.3} s from {position:.3}");
        assert_eq!(seen.iter().map(|(number, _)| *number).collect::<Vec<_>>(), [4, 3, 2, 1]);
        let first = seen[0].1;
        for (index, (_, time)) in seen.iter().enumerate() {
            assert!((time - first - index as f64 * 0.5 / rate).abs() < 0.05, "{seen:?}");
        }
        assert!((song - first - 2.0 / rate).abs() < 0.05 && position < 0.06);
        player.pause();
        player.seek(0.0);
        sleep(Duration::from_millis(100));
    }
    // A pause during the count calls it off, and the song has not moved; a seek starts it again there.
    player.toggle_playback();
    sleep(Duration::from_millis(400));
    player.toggle_playback();
    sleep(Duration::from_millis(100));
    let state = player.state();
    assert_eq!((state.position, state.is_playing, state.count), (0.0, false, None));
    player.toggle_playback();
    sleep(Duration::from_millis(1_200));
    assert_ne!(player.state().count, Some(4));
    player.seek(5.0);
    sleep(Duration::from_millis(500));
    assert_eq!((player.state().position, player.state().count), (5.0, Some(4)));
    // `play` never counts.
    player.pause();
    player.play();
    sleep(Duration::from_millis(500));
    assert_eq!(player.state().count, None);
    assert!(player.position() > 5.1);
}
