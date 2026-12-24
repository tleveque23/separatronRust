mod common;

use common::*;
use separatron_audio::mix::{AtomicF32, TrackControl};
use separatron_audio::render::MetronomeControl;
use separatron_audio::{Renderer, TrackReader};
use separatron_core::{Beat, LoopRegion, MetronomeSound};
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

#[test]
fn a_loop_region_plays_over_and_over_with_no_gap() {
    let dir = tempfile::tempdir().unwrap();
    // The sample's value is its time, so the frames show where the tracks are.
    let ramp = dir.path().join("ramp.wav");
    write_wav(&ramp, 1_000, 2, 2.0, |frame, _| frame as f32 / 2_000.0);
    let (mut renderer, _) = renderer(&[&ramp], &[(1.0, 0.0)]);
    let region = separatron_core::LoopRegion::new(0.5, 1.0, renderer.duration()).unwrap();
    renderer.set_loop(Some(region));
    renderer.seek(0.9).unwrap();
    let mut block = vec![0.0; 2 * 200];
    renderer.render(&mut block);
    // 0.9 to 1.0, then 0.5 to 0.6 right after.
    assert!((block[2 * 99] - 0.999 / 2.0).abs() < 1e-3, "{}", block[2 * 99]);
    assert!((block[2 * 100] - 0.5 / 2.0).abs() < 1e-3, "{}", block[2 * 100]);
    assert!((renderer.position() - 0.6).abs() < 1e-9, "{}", renderer.position());
    assert!(!renderer.is_finished());
    for _ in 0..20 {
        renderer.render(&mut block);
    }
    assert!(region.contains(renderer.position()));
}

#[test]
fn the_metronome_clicks_on_the_beats_after_the_speed_change() {
    use std::sync::atomic::Ordering;
    let dir = tempfile::tempdir().unwrap();
    let silent = constant(dir.path(), "silent.wav", 44_100, 4.0, [0.0, 0.0]);
    let (mut renderer, _) = renderer(&[&silent], &[(1.0, 0.0)]);
    let control = Arc::new(MetronomeControl::default());
    control.gain.set(1.0);
    renderer.set_metronome_control(Arc::clone(&control));
    renderer.set_metronome_beats(vec![Beat { time: 0.5, is_downbeat: true }, Beat { time: 1.0, is_downbeat: false }]);
    let first_sound = |block: &[f32]| block.chunks(2).position(|frame| frame[0].abs() > 1e-4);
    let mut block = vec![0.0; 2 * 44_100];
    // Off: silence.
    renderer.render(&mut block);
    assert_eq!(first_sound(&block), None);
    // On, at normal speed: the first click at 0.5 s, the second at 1.0 s.
    control.on.store(true, Ordering::Relaxed);
    renderer.seek(0.0).unwrap();
    renderer.render(&mut block);
    let first = first_sound(&block).unwrap();
    assert!((first as i64 - 22_050).abs() <= 2, "{first}");
    let accent = block[2 * 22_050..2 * 22_050 + 400].iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
    assert_eq!(first_sound(&block[2 * 30_000..]), None);
    // The second click at 1.0 s opens the next block, not as loud (not the first beat of a bar).
    renderer.render(&mut block);
    assert!(first_sound(&block).is_some_and(|frame| frame <= 2));
    let normal = block[..800].iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
    assert!(normal < accent, "{normal} {accent}");
    // At half speed, the song's 0.5 s is heard after a second; the click is as loud and sharp.
    renderer.set_rate(0.5).unwrap();
    renderer.seek(0.0).unwrap();
    renderer.set_metronome_sound(MetronomeSound::Beep);
    let mut long = vec![0.0; 2 * 44_100 * 3 / 2];
    renderer.render(&mut long);
    let at = first_sound(&long).unwrap();
    assert!((at as i64 - 44_100).abs() <= 3, "{at}");
    assert!(accent > 0.5);
}

/// Beats every `period` from `first`, four in a bar.
fn song_beats(first: f64, period: f64) -> Vec<Beat> {
    (0..40).map(|index| Beat { time: first + f64::from(index) * period, is_downbeat: index % 4 == 0 }).collect()
}

/// The frames where a click starts: the first sound after at least 100 ms of silence.
fn onsets(stereo: &[f32], rate: u32) -> Vec<usize> {
    let mut found = Vec::new();
    let mut last_sound: Option<usize> = None;
    for (frame, pair) in stereo.as_chunks::<2>().0.iter().enumerate() {
        if pair[0].abs() > 1e-3 {
            if last_sound.is_none_or(|last| frame - last > rate as usize / 10) {
                found.push(frame);
            }
            last_sound = Some(frame);
        }
    }
    found
}

/// The count is part of the stream: every click, the first one too, and the song start on their exact sample,
/// with 12 tracks, at any speed, one bar or two.
#[test]
fn the_count_is_exact_with_twelve_tracks_at_any_speed() {
    let dir = tempfile::tempdir().unwrap();
    let rate = 44_100;
    let path = constant(dir.path(), "track.wav", rate, 12.0, [0.05, 0.05]);
    let paths = vec![path.as_path(); 12];
    for speed in [0.5, 0.75, 1.0, 1.5] {
        for bars in [1, 2] {
            let (mut renderer, controls) = renderer(&paths, &[(1.0, 0.0); 12]);
            controls.iter().for_each(|control| control.gain.set(0.0));
            renderer.set_metronome_beats(song_beats(0.2, 0.5));
            renderer.set_rate(speed).unwrap();
            renderer.start_count(bars, 0.1);
            // From 0, the first beat 0.2 s later: the song starts 0.3 s of it after the last click.
            let start = ((0.1 + (bars as f64 * 2.0 - 0.2) / speed) * f64::from(rate)).round() as usize;
            let mut counted = Vec::new();
            let mut block = vec![0.0; 2 * 512];
            while counted.len() / 2 + 512 <= start {
                assert_eq!(renderer.position(), 0.0, "the song waits");
                renderer.render(&mut block);
                counted.extend_from_slice(&block);
            }
            let clicks = onsets(&counted, rate);
            assert_eq!(clicks.len(), 4 * bars, "{speed} {bars}");
            for (index, click) in clicks.iter().enumerate() {
                let expected = (0.1 + index as f64 * 0.5 / speed) * f64::from(rate);
                // The first sample of the sound is a zero.
                assert!((*click as f64 - expected).abs() <= 3.0, "{speed} {bars}: {click} for {expected}");
            }
            // The song's own frames start right after the count.
            renderer.render(&mut block);
            let played = (counted.len() / 2 + 512 - start) as f64 / f64::from(rate) * speed;
            assert!((renderer.position() - played).abs() < 1e-3 + 1.0 / f64::from(rate), "{speed}: {played}");
        }
    }
}

/// At 100 % the first sample of the song is where the count ends, whatever the size of the blocks.
#[test]
fn the_song_starts_on_the_sample_the_count_ends() {
    let dir = tempfile::tempdir().unwrap();
    let path = constant(dir.path(), "song.wav", 44_100, 4.0, [0.5, 0.5]);
    for size in [1, 333, 512, 44_100] {
        let (mut renderer, _) = renderer(&[&path], &[(1.0, 0.0)]);
        renderer.set_count_gain(Arc::new(AtomicF32::new(0.0)));
        renderer.set_metronome_beats(song_beats(0.0, 0.5));
        renderer.start_count(1, 0.1);
        let mut out = Vec::new();
        let mut block = vec![0.0; 2 * size];
        while out.len() < 2 * 100_000 {
            renderer.render(&mut block);
            out.extend_from_slice(&block);
        }
        let first = out.as_chunks::<2>().0.iter().position(|frame| frame[0] != 0.0);
        assert_eq!(first, Some(4_410 + 88_200), "blocks of {size}");
    }
}

/// The song's next beat comes one beat after the last click, then the metronome goes on from it.
#[test]
fn the_metronome_goes_on_from_the_count() {
    let dir = tempfile::tempdir().unwrap();
    let rate = 44_100;
    let path = constant(dir.path(), "silence.wav", rate, 12.0, [0.0, 0.0]);
    let (mut renderer, _) = renderer(&[&path], &[(1.0, 0.0)]);
    let metronome = Arc::new(MetronomeControl::default());
    metronome.on.store(true, std::sync::atomic::Ordering::Relaxed);
    metronome.gain.set(1.0);
    renderer.set_metronome_control(metronome);
    renderer.set_metronome_beats(song_beats(0.2, 0.5));
    renderer.seek(1.0).unwrap();
    renderer.start_count(1, 0.1);
    let mut out = vec![0.0; 2 * 4 * rate as usize];
    renderer.render(&mut out);
    let clicks = onsets(&out, rate);
    assert_eq!(clicks.len(), 8);
    for (index, click) in clicks.iter().enumerate() {
        let expected = (0.1 + index as f64 * 0.5) * f64::from(rate);
        assert!((*click as f64 - expected).abs() <= 5.0, "{index}: {click} for {expected}");
    }
}

#[test]
fn a_loop_counts_once_and_a_seek_calls_the_count_off() {
    let dir = tempfile::tempdir().unwrap();
    let path = constant(dir.path(), "song.wav", 44_100, 4.0, [0.5, 0.5]);
    let (mut renderer, _) = renderer(&[&path], &[(1.0, 0.0)]);
    renderer.set_metronome_beats(song_beats(0.0, 0.5));
    renderer.set_loop(LoopRegion::new(1.0, 1.5, 4.0));
    renderer.seek(1.0).unwrap();
    renderer.start_count(1, 0.1);
    let mut count = vec![0.0; 2 * (4_410 + 88_200)];
    renderer.render(&mut count);
    assert_eq!(renderer.position(), 1.0);
    // Three turns of the loop, with no silence and no more clicks than the end of the last one.
    let mut turns = vec![0.0; 2 * 66_150];
    renderer.render(&mut turns);
    assert!(turns.iter().all(|sample| *sample == 0.5));
    // During a count, a seek goes there without it.
    renderer.start_count(1, 0.1);
    renderer.render(&mut turns[..1_000]);
    renderer.seek(1.2).unwrap();
    assert!(renderer.count().is_none());
    renderer.render(&mut turns[..1_000]);
    assert!(turns[..1_000].iter().all(|sample| *sample == 0.5));
}

/// The first frame louder than `level`.
fn onset(stereo: &[f32], level: f32) -> usize {
    stereo.chunks(2).position(|frame| frame[0].abs() > level).unwrap()
}

#[test]
fn another_key_moves_the_pitch_at_any_speed() {
    let dir = tempfile::tempdir().unwrap();
    let tone = sine(dir.path(), "tone.wav", 44_100, 2, 6.0, 440.0, 0.5);
    for (rate, key) in [(1.0, 6), (1.0, -6), (0.75, 2), (1.5, -3)] {
        let (mut renderer, _) = renderer(&[&tone], &[(1.0, 0.0)]);
        renderer.set_rate(rate).unwrap();
        renderer.set_key(key).unwrap();
        assert_eq!(renderer.position(), 0.0, "starts where it was");
        let out = play(&mut renderer, 2.0);
        let (hz, expected) = (frequency(&out, 44_100), 440.0 * 2f64.powf(f64::from(key) / 12.0));
        // Under a quarter of a semitone.
        assert!((12.0 * (hz / expected).log2()).abs() < 0.25, "{hz} Hz at {rate} {key}, not {expected}");
        assert!((renderer.position() - 2.5 * rate).abs() < 0.02, "{} at {rate} {key}", renderer.position());
    }
}

#[test]
fn the_drums_keep_their_pitch_and_stay_in_step() {
    let dir = tempfile::tempdir().unwrap();
    // The same bursts of a tone in both tracks, every half second.
    let burst = dir.path().join("burst.wav");
    write_wav(&burst, 44_100, 2, 4.0, |frame, _| {
        let time = frame as f64 / 44_100.0;
        if (0.25..0.45).contains(&(time % 0.5)) {
            0.5 * (std::f64::consts::TAU * 1_000.0 * time).sin() as f32
        } else {
            0.0
        }
    });
    for rate in [0.5, 1.0, 1.5] {
        let track = |key: i32, bass: f32, drums: f32| {
            let (mut renderer, _) = renderer(&[&burst, &burst], &[(bass, 0.0), (drums, 0.0)]);
            renderer.set_keeps_pitch(vec![false, true]);
            renderer.set_rate(rate).unwrap();
            renderer.set_key(key).unwrap();
            let mut out = vec![0.0; 2 * 44_100];
            for block in out.chunks_mut(2 * 512) {
                renderer.render(block);
            }
            out
        };
        // The burst begins at 0.25 s of the song.
        let expected = (0.25 / rate * 44_100.0) as i64;
        let (moved, kept, own) = (track(4, 1.0, 0.0), track(4, 0.0, 1.0), track(0, 0.0, 1.0));
        for (name, sound) in [("moved", &moved), ("kept", &kept)] {
            let late = onset(sound, 0.25) as i64 - expected;
            assert!(late.abs() < 44_100 / 50, "{name} is {late} frames off at {rate}");
        }
        let apart = onset(&moved, 0.25) as i64 - onset(&kept, 0.25) as i64;
        assert!(apart.abs() < 44_100 / 100, "{apart} frames apart at {rate}");
        let inside = 2 * (expected as usize + 4_000)..2 * (expected as usize + 5_500);
        assert!((frequency(&kept[inside.clone()], 44_100) - 1_000.0).abs() < 40.0);
        assert!((frequency(&moved[inside], 44_100) - 1_259.9).abs() < 50.0);
        // The drums sound as they do in the song's own key.
        let difference = kept.iter().zip(&own).fold(0.0f32, |most, (a, b)| most.max((a - b).abs()));
        assert!(difference < if rate == 1.0 { 0.05 } else { 1e-6 }, "{difference} at {rate}");
    }
}

#[test]
fn changing_the_key_carries_on_from_the_same_place() {
    let dir = tempfile::tempdir().unwrap();
    let tone = sine(dir.path(), "tone.wav", 44_100, 2, 10.0, 440.0, 0.5);
    let (mut renderer, _) = renderer(&[&tone], &[(1.0, 0.0)]);
    let mut block = vec![0.0; 2 * 44_100];
    for (key, position) in [(0, 1.0), (2, 2.0), (3, 3.0), (-1, 4.0), (0, 5.0)] {
        renderer.set_key(key).unwrap();
        renderer.render(&mut block);
        assert!((renderer.position() - position).abs() < 1e-6, "{} at {key}", renderer.position());
        let hz = frequency(&block[44_100..], 44_100);
        assert!((hz - 440.0 * 2f64.powf(f64::from(key) / 12.0)).abs() < 5.0, "{hz} at {key}");
    }
    // In its own key, the sound is the file's again.
    renderer.seek(2.0).unwrap();
    renderer.render(&mut block);
    let expected = 0.5 * (std::f64::consts::TAU * 440.0 * 100.0 / 44_100.0).sin() as f32;
    assert!((block[2 * 100] - expected).abs() < 1e-3);
    renderer.set_key(40).unwrap();
    assert_eq!(renderer.key(), 6);
}

#[test]
fn a_loop_in_another_key_keeps_its_length() {
    let dir = tempfile::tempdir().unwrap();
    let tone = sine(dir.path(), "tone.wav", 44_100, 2, 4.0, 440.0, 0.5);
    let (mut renderer, _) = renderer(&[&tone, &tone], &[(1.0, 0.0), (0.0, 0.0)]);
    renderer.set_keeps_pitch(vec![false, true]);
    let region = LoopRegion::new(1.0, 2.0, renderer.duration()).unwrap();
    renderer.set_loop(Some(region));
    renderer.seek(1.5).unwrap();
    renderer.set_key(2).unwrap();
    let mut block = vec![0.0; 2 * 44_100];
    renderer.render(&mut block);
    assert!((renderer.position() - 1.5).abs() < 1e-6, "{}", renderer.position());
    assert!((frequency(&block, 44_100) - 493.88).abs() < 5.0);
    // No gap where it wraps.
    for part in block.chunks(2 * 441) {
        assert!(rms(part) > 0.2, "{}", rms(part));
    }
}
