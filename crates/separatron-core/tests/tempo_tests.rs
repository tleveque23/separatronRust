use separatron_core::*;
use std::path::Path;

#[test]
fn tempo_comes_from_the_beats() {
    // 120 BPM, the model's 20 ms steps: gaps of 0.50 and 0.52 around 0.508 (118 BPM).
    let even: Vec<f64> = (0..40).map(|index| index as f64 * 0.5).collect();
    assert_eq!(TempoRules::bpm(&even), Some(120.0));
    let mut time = 0.3;
    let mut steady = Vec::new();
    for index in 0..200 {
        steady.push(time);
        time += if index % 5 < 3 { 0.50 } else { 0.52 };
    }
    assert_eq!(TempoRules::bpm(&steady), Some(118.1));
    // A missed beat (a gap twice as long) does not count.
    let missed: Vec<f64> = even.iter().enumerate().filter(|(index, _)| *index != 10).map(|(_, time)| *time).collect();
    assert_eq!(TempoRules::bpm(&missed), Some(120.0));
    assert_eq!(TempoRules::bpm(&[0.0, 0.5, 1.0]), None);
}

#[test]
fn tempo_labels_and_typing() {
    assert_eq!(TempoRules::label(120.0), "120");
    assert_eq!(TempoRules::label(92.5), "92.5");
    assert_eq!(TempoRules::label(92.04), "92");
    assert_eq!(TempoRules::parse("92,5"), Some(92.5));
    assert_eq!(TempoRules::parse(" 140 BPM "), Some(140.0));
    assert_eq!(TempoRules::parse("12"), None);
    assert_eq!(TempoRules::parse("fast"), None);
    assert_eq!(TempoRules::clamp(500.0), 300.0);
}

#[test]
fn tap_tempo() {
    assert_eq!(TempoRules::tapped(&[10.0]), None);
    assert_eq!(TempoRules::tapped(&[10.0, 10.5, 11.0, 11.5]), Some(120.0));
    // A long pause starts over: only the last taps count.
    assert_eq!(TempoRules::tapped(&[1.0, 1.5, 5.0, 5.6, 6.2]), Some(100.0));
}

#[test]
fn bar_length_from_the_first_beats() {
    let beats: Vec<f64> = (0..24).map(|index| index as f64 * 0.5).collect();
    let waltz = BeatsFile { beats: beats.clone(), downbeats: (0..8).map(|index| index as f64 * 1.5).collect() };
    assert_eq!(TempoRules::beats_per_bar(&waltz), 3);
    assert_eq!(TempoRules::beats_per_bar(&BeatsFile { beats, downbeats: Vec::new() }), 4);
}

#[test]
fn found_beats_keep_one_pulse() {
    // 120 BPM: a missed beat (2.5), a half-time stretch (4 to 6), a beat heard twice (3.12).
    let beats = [0.5, 1.0, 1.5, 2.0, 3.0, 3.12, 3.5, 4.0, 5.0, 6.0, 6.5, 7.0];
    let even: Vec<f64> = (1..=14).map(|index| index as f64 * 0.5).collect();
    assert_eq!(TempoRules::steady(&beats, 0.5), even);
    // A pulse that slows down a little stays where the band is.
    assert_eq!(TempoRules::steady(&[0.0, 0.5, 1.0, 2.2, 2.8], 0.5), [0.0, 0.5, 1.0, 1.6, 2.2, 2.8]);

    // In the grid, every bar is accented, also where the model missed its first beat (4.5).
    let file = BeatsFile { beats: beats.to_vec(), downbeats: vec![0.5, 2.5, 6.5] };
    let grid = TempoRules::grid(Some(&file), None, 7.0);
    assert_eq!(grid.iter().map(|beat| beat.time).collect::<Vec<_>>(), even);
    let accented: Vec<f64> = grid.iter().filter(|beat| beat.is_downbeat).map(|beat| beat.time).collect();
    assert_eq!(accented, [0.5, 2.5, 4.5, 6.5]);
}

#[test]
fn grid_follows_the_beats_found_or_the_tempo_set() {
    let file = BeatsFile { beats: vec![0.4, 0.9, 1.41, 1.9, 2.4, 2.9], downbeats: vec![0.9, 2.9] };
    let found = TempoRules::grid(Some(&file), None, 3.0);
    assert_eq!(found.iter().map(|beat| beat.time).collect::<Vec<_>>(), file.beats);
    assert_eq!(found.iter().map(|beat| beat.is_downbeat).collect::<Vec<_>>(), [false, true, false, false, false, true]);

    // Set to 60 BPM: one beat a second from the first downbeat, back to the start too.
    let set = TempoRules::grid(Some(&file), Some(60.0), 4.0);
    assert_eq!(set.iter().map(|beat| beat.time).collect::<Vec<_>>(), [0.9, 1.9, 2.9, 3.9]);
    assert_eq!(set.iter().map(|beat| beat.is_downbeat).collect::<Vec<_>>(), [true, false, false, false]);
    let early = TempoRules::grid(Some(&BeatsFile { beats: Vec::new(), downbeats: vec![1.25] }), Some(120.0), 2.0);
    assert_eq!(early.iter().map(|beat| beat.time).collect::<Vec<_>>(), [0.25, 0.75, 1.25, 1.75]);
    assert_eq!(early.iter().map(|beat| beat.is_downbeat).collect::<Vec<_>>(), [false, false, true, false]);
    // Without beats found: from the start.
    assert_eq!(
        TempoRules::grid(None, Some(120.0), 1.0).iter().map(|beat| beat.time).collect::<Vec<_>>(),
        [0.0, 0.5, 1.0]
    );
    assert!(TempoRules::grid(None, None, 10.0).is_empty());
}

#[test]
fn beats_in_a_time_span_and_snapping() {
    let beats: Vec<Beat> = [0.5, 1.0, 1.5, 2.0].iter().map(|&time| Beat { time, is_downbeat: false }).collect();
    let times = |slice: &[Beat]| slice.iter().map(|beat| beat.time).collect::<Vec<_>>();
    assert_eq!(times(TempoRules::beats_between(1.0, 2.0, &beats)), [1.0, 1.5]);
    assert!(TempoRules::beats_between(2.1, 3.0, &beats).is_empty());
    assert_eq!(TempoRules::snap(1.2, &beats), 1.0);
    assert_eq!(TempoRules::snap(1.3, &beats), 1.5);
    assert_eq!(TempoRules::snap(9.0, &beats), 2.0);
    assert_eq!(TempoRules::snap(1.2, &[]), 1.2);
}

#[test]
fn loop_region_wraps_playback() {
    let region = LoopRegion::new(12.0, 10.0, 60.0).unwrap();
    assert_eq!((region.start(), region.end()), (10.0, 12.0));
    assert_eq!(region.wrap(11.0), 11.0);
    assert_eq!(region.wrap(12.5), 10.5);
    assert_eq!(region.wrap(15.0), 11.0);
    assert_eq!(LoopRegion::new(5.0, 5.1, 60.0), None);
    assert_eq!(LoopRegion::new(50.0, 90.0, 60.0).map(|region| region.end()), Some(60.0));
    assert_eq!(region.label(), "0:10 – 0:12");
    // A block that goes past the end plays the start of the loop after it.
    assert_eq!(LoopRegion::spans(Some(&region), 11.5, 1.0), [(11.5, 12.0, 0.0), (10.0, 10.5, 0.5)]);
    assert_eq!(LoopRegion::spans(Some(&region), 9.0, 0.5), [(9.0, 9.5, 0.0)]);
    assert_eq!(LoopRegion::spans(None, 11.5, 1.0), [(11.5, 12.5, 0.0)]);
}

#[test]
fn metronome_sounds_are_short_and_accented() {
    for sound in MetronomeSound::ALL {
        let normal = sound.samples(48_000.0, false);
        let accent = sound.samples(48_000.0, true);
        assert!(normal.len() > 100 && normal.len() < 48_000 / 10);
        assert!(normal.iter().all(|sample| sample.abs() <= 1.0));
        let peak = |samples: &[f32]| samples.iter().fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        assert!(peak(&accent) > peak(&normal));
        assert!(normal.last().unwrap().abs() < 0.05);
        assert_eq!(MetronomeSound::from_raw(sound.raw_value()), Some(sound));
    }
}

#[test]
fn tempo_job_keys_and_beats_file() {
    let job = TempoJob::new(Path::new("/a/song.mp3"), Path::new("/m"), Path::new("/a/beats.json"));
    let json = serde_json::to_string(&job).unwrap();
    assert!(json.contains("\"modelDir\"") && json.contains("\"output\""));
    let file: BeatsFile = serde_json::from_str(r#"{"beats": [0.5, 1.0], "downbeats": [0.5]}"#).unwrap();
    assert_eq!(file.downbeats, [0.5]);
    let folder = SongFolder::new(Path::new("/lib"), uuid::Uuid::nil());
    assert_eq!(folder.beats(), folder.path.join("beats.json"));
}

/// Like "Au pays des sapins géants": a bar every 1.75 s (4 beats at about 137 BPM). The model hears every beat for
/// 50 s, then one in two, and misses one first beat in two after that.
fn half_heard() -> BeatsFile {
    let beat = 1.75 / 4.0;
    let mut beats = Vec::new();
    let mut downbeats = Vec::new();
    for index in 0..400 {
        let time = 0.64 + index as f64 * beat;
        if time > 200.0 {
            break;
        }
        if time < 50.0 || index % 2 == 0 {
            beats.push((time * 1000.0).round() / 1000.0);
        }
        if index % 4 == 0 && (time < 50.0 || index % 8 == 0) {
            downbeats.push((time * 1000.0).round() / 1000.0);
        }
    }
    BeatsFile { beats, downbeats }
}

#[test]
fn found_tempo_takes_the_faster_pulse_when_bars_have_two_beats() {
    let file = half_heard();
    assert_eq!(TempoRules::bpm(&file.beats).map(|bpm| bpm.round()), Some(69.0));
    assert_eq!(TempoRules::found_bpm(&file).map(|bpm| bpm.round()), Some(137.0));
    let grid = TempoRules::grid(Some(&file), None, 200.0);
    let downbeats: Vec<usize> = (0..grid.len()).filter(|&index| grid[index].is_downbeat).collect();
    assert!(downbeats.windows(2).all(|pair| pair[1] - pair[0] == 4), "{downbeats:?}");
    // A song really heard at its speed keeps it: every beat found, a first beat every 4.
    let steady = BeatsFile {
        beats: (0..100).map(|index| index as f64 * 0.5).collect(),
        downbeats: (0..25).map(|index| index as f64 * 2.0).collect(),
    };
    assert_eq!(TempoRules::found_bpm(&steady), Some(120.0));
}
