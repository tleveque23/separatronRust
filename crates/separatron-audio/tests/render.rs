mod common;

use common::*;
use separatron_audio::mix::TrackControl;
use separatron_audio::{Renderer, TrackReader};
use std::sync::Arc;

fn renderer(paths: &[&std::path::Path], gains: &[(f32, f32)]) -> (Renderer, Vec<Arc<TrackControl>>) {
    let readers = paths.iter().map(|path| TrackReader::open(path).unwrap()).collect();
    let controls: Vec<_> = gains.iter().map(|(gain, pan)| Arc::new(TrackControl::new(*gain, *pan))).collect();
    (Renderer::new(readers, controls.clone()), controls)
}

#[test]
fn mixes_the_tracks_with_their_gain_and_pan() {
    let dir = tempfile::tempdir().unwrap();
    let a = constant(dir.path(), "a.wav", 44_100, 1.0, [0.5, 0.5]);
    let b = constant(dir.path(), "b.wav", 44_100, 2.0, [0.2, 0.2]);
    let (mut renderer, controls) = renderer(&[&a, &b], &[(1.0, 0.0), (0.5, -1.0)]);
    assert_eq!(renderer.duration(), 2.0);
    let mut block = vec![0.0; 2 * 100];
    renderer.render(&mut block);
    assert!((block[0] - 0.6).abs() < 1e-6, "{}", block[0]);
    assert!((block[1] - 0.5).abs() < 1e-6, "{}", block[1]);
    // A change of the mixer is heard in the next block.
    controls[0].gain.set(0.0);
    renderer.render(&mut block);
    assert!((block[0] - 0.1).abs() < 1e-6);
    assert!(block[1].abs() < 1e-6);
    assert!((renderer.position() - 200.0 / 44_100.0).abs() < 1e-9);
}

#[test]
fn ends_with_the_longest_track() {
    let dir = tempfile::tempdir().unwrap();
    let short = constant(dir.path(), "short.wav", 44_100, 0.5, [0.5, 0.5]);
    let long = constant(dir.path(), "long.wav", 44_100, 1.0, [0.25, 0.25]);
    let (mut renderer, _) = renderer(&[&short, &long], &[(1.0, 0.0), (1.0, 0.0)]);
    let mut block = vec![0.0; 2 * 44_100 * 3 / 4];
    renderer.render(&mut block);
    // The short track ended: only the long one is left.
    assert!((block[block.len() - 1] - 0.25).abs() < 1e-6);
    assert!(!renderer.is_finished());
    renderer.render(&mut block);
    assert!(renderer.is_finished());
    assert_eq!(renderer.position(), 1.0);
}

#[test]
fn a_file_at_another_rate_is_converted() {
    let dir = tempfile::tempdir().unwrap();
    let low = sine(dir.path(), "low.wav", 22_050, 2, 1.0, 300.0, 0.5);
    let high = constant(dir.path(), "high.wav", 44_100, 1.0, [0.0, 0.0]);
    let (mut renderer, _) = renderer(&[&low, &high], &[(1.0, 0.0), (1.0, 0.0)]);
    assert_eq!(renderer.sample_rate(), 44_100);
    let mut block = vec![0.0; 2 * 44_100 / 2];
    renderer.render(&mut block);
    assert!((frequency(&block, 44_100) - 300.0).abs() < 6.0);
}

#[test]
fn seek_goes_to_the_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ramp.wav");
    write_wav(&path, 44_100, 2, 2.0, |frame, _| frame as f32 / 1_000_000.0);
    let (mut renderer, _) = renderer(&[&path], &[(1.0, 0.0)]);
    renderer.seek(1.0).unwrap();
    assert_eq!(renderer.position(), 1.0);
    let mut block = vec![0.0; 2];
    renderer.render(&mut block);
    assert_eq!(block[0], 44_100.0 / 1_000_000.0);
    // Inside the song.
    renderer.seek(-3.0).unwrap();
    assert_eq!(renderer.position(), 0.0);
    renderer.seek(99.0).unwrap();
    assert_eq!(renderer.position(), 2.0);
}

/// Renders `seconds` of output and returns it, after one second to settle.
fn play(renderer: &mut Renderer, seconds: f64) -> Vec<f32> {
    let rate = renderer.sample_rate() as f64;
    let mut settle = vec![0.0; 2 * rate as usize / 2];
    renderer.render(&mut settle);
    let mut out = vec![0.0; 2 * (seconds * rate) as usize];
    for block in out.chunks_mut(2 * 512) {
        renderer.render(block);
    }
    out
}

#[test]
fn slower_and_faster_keep_the_pitch() {
    let dir = tempfile::tempdir().unwrap();
    let tone = sine(dir.path(), "tone.wav", 44_100, 2, 6.0, 440.0, 0.5);
    for rate in [0.5, 0.75, 1.25, 1.5] {
        let (mut renderer, _) = renderer(&[&tone], &[(1.0, 0.0)]);
        renderer.set_rate(rate).unwrap();
        assert_eq!(renderer.position(), 0.0, "starts where it was at {rate}");
        let out = play(&mut renderer, 2.0);
        let hz = frequency(&out, 44_100);
        assert!((hz - 440.0).abs() < 8.0, "{hz} Hz at {rate}");
        assert!(rms(&out) > 0.3, "the level stays at {rate}: {}", rms(&out));
        // 2.5 seconds of output at this speed.
        let expected = 2.5 * rate;
        assert!((renderer.position() - expected).abs() < 0.02, "{} s at {rate}, not {expected}", renderer.position());
    }
}

#[test]
fn changing_speed_carries_on_from_the_same_place() {
    let dir = tempfile::tempdir().unwrap();
    let tone = sine(dir.path(), "tone.wav", 44_100, 2, 10.0, 440.0, 0.5);
    let (mut renderer, _) = renderer(&[&tone], &[(1.0, 0.0)]);
    let mut block = vec![0.0; 2 * 44_100];
    renderer.render(&mut block);
    renderer.set_rate(0.7).unwrap();
    assert!((renderer.position() - 1.0).abs() < 1e-6);
    renderer.render(&mut block);
    assert!((renderer.position() - 1.7).abs() < 0.01, "{}", renderer.position());
    renderer.set_rate(0.8).unwrap();
    renderer.render(&mut block);
    assert!((renderer.position() - 2.5).abs() < 0.02, "{}", renderer.position());
    renderer.set_rate(1.0).unwrap();
    let at = renderer.position();
    renderer.render(&mut block);
    assert!((renderer.position() - at - 1.0).abs() < 1e-6);
    // Speeds snap to steps of 5 % between 50 and 150 %.
    renderer.set_rate(3.0).unwrap();
    assert_eq!(renderer.rate(), 1.5);
}

#[test]
fn a_stretched_song_still_ends() {
    let dir = tempfile::tempdir().unwrap();
    let tone = sine(dir.path(), "tone.wav", 44_100, 2, 1.0, 440.0, 0.5);
    let (mut renderer, _) = renderer(&[&tone], &[(1.0, 0.0)]);
    renderer.set_rate(1.5).unwrap();
    let mut block = vec![0.0; 2 * 512];
    let mut blocks = 0;
    while !renderer.is_finished() {
        renderer.render(&mut block);
        blocks += 1;
        assert!(blocks < 200, "never finished");
    }
    // About 1 / 1.5 s of output.
    let seconds = blocks as f64 * 512.0 / 44_100.0;
    assert!((seconds - 1.0 / 1.5).abs() < 0.05, "{seconds}");
}
