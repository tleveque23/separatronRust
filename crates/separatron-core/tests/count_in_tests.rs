use separatron_core::{Beat, CountIn};

/// Beats every `period` from `first`, `meter` in a bar.
fn beats(first: f64, period: f64, meter: usize) -> Vec<Beat> {
    (0..64).map(|index| Beat { time: first + index as f64 * period, is_downbeat: index % meter == 0 }).collect()
}

fn numbers(count: &CountIn) -> Vec<usize> {
    count.clicks().iter().map(|click| click.number).collect()
}

fn times(count: &CountIn) -> Vec<f64> {
    count.clicks().iter().map(|click| click.time).collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn counts_a_bar_down_to_the_song() {
    let count = CountIn::new(&beats(0.0, 0.5, 4), 0.0, 1.0, 1);
    assert_eq!(numbers(&count), [4, 3, 2, 1]);
    assert_eq!(times(&count), [0.0, 0.5, 1.0, 1.5]);
    assert_eq!(count.clicks().iter().map(|click| click.is_last).collect::<Vec<_>>(), [false, false, false, true]);
    assert!(near(count.length(), 2.0));
}

#[test]
fn follows_the_meter_and_the_bars() {
    assert_eq!(numbers(&CountIn::new(&beats(0.0, 0.5, 3), 0.0, 1.0, 1)), [3, 2, 1]);
    let two = CountIn::new(&beats(0.0, 0.5, 4), 0.0, 1.0, 2);
    assert_eq!(numbers(&two), [4, 3, 2, 1, 4, 3, 2, 1]);
    assert_eq!(two.clicks().iter().filter(|click| click.is_last).count(), 1);
    // Two beats a bar: too short to come in on.
    assert_eq!(CountIn::new(&beats(0.0, 0.5, 2), 0.0, 1.0, 1).clicks().len(), 4);
}

#[test]
fn follows_the_speed() {
    let count = CountIn::new(&beats(0.0, 0.5, 4), 0.0, 0.5, 1);
    assert!(near(count.clicks()[1].time, 1.0));
    assert!(near(count.length(), 4.0));
}

/// The next beat of the song is one beat after the last click, wherever playback starts.
#[test]
fn lines_up_with_the_next_beat() {
    let song = beats(1.2, 0.5, 4);
    let last = song.last().unwrap().time;
    let positions = [
        0.0,
        0.1,
        0.19,
        0.3,
        0.7,
        1.19,
        1.2,
        1.21,
        1.3,
        5.45,
        5.69,
        5.7,
        5.72,
        last - 0.1,
        last,
        last + 0.2,
        last + 3.3,
    ];
    for position in positions {
        for rate in [0.5, 1.0, 1.5] {
            let count = CountIn::new(&song, position, rate, 1);
            // The song starts within a beat after the last click, never before it.
            let wait = (count.length() - count.clicks().last().unwrap().time) * rate;
            assert!((0.03 - 1e-6..=0.53 + 1e-6).contains(&wait), "{wait} from {position}");
            let beats_away = (position - wait - 1.2) / 0.5;
            assert!(near(beats_away, beats_away.round()), "from {position}");
        }
    }
}

#[test]
fn without_beats_counts_seconds() {
    let count = CountIn::new(&[], 12.0, 0.75, 1);
    assert_eq!(times(&count), [0.0, 1.0, 2.0, 3.0]);
    assert_eq!(count.length(), 4.0);
}

#[test]
fn shows_the_number_being_counted() {
    let count = CountIn::new(&beats(0.0, 0.5, 4), 0.0, 1.0, 1);
    assert_eq!(count.number(-0.05), Some(4));
    assert_eq!(count.number(0.49), Some(4));
    assert_eq!(count.number(0.5), Some(3));
    assert_eq!(count.number(1.99), Some(1));
    assert_eq!(count.number(2.0), None);
}

#[test]
fn the_sound_is_short_and_its_last_one_louder() {
    let peak = |samples: &[f32]| samples.iter().fold(0f32, |peak, sample| peak.max(sample.abs()));
    let normal = CountIn::samples(48_000.0, false);
    let last = CountIn::samples(48_000.0, true);
    assert_eq!(normal.len(), 3_360);
    assert!(peak(&normal) <= 1.0 && peak(&last) <= 1.0);
    assert!(peak(&last) > peak(&normal));
    assert!(normal.last().unwrap().abs() < 0.01);
}
