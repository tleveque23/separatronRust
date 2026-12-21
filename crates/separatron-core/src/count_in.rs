//! The count before the song starts ("4, 3, 2, 1"). Port of `CountIn.swift`.

use crate::tempo::{Beat, TempoRules};
use std::collections::HashMap;

/// One click of the count.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CountInClick {
    /// Seconds after the first click.
    pub time: f64,
    /// What is counted: the beats left in the bar, down to 1.
    pub number: usize,
    /// The last click before the song, louder.
    pub is_last: bool,
}

/// The count before the song: its clicks, in seconds as they are heard, and how long after the first one the
/// song starts.
#[derive(Debug, Clone, PartialEq)]
pub struct CountIn {
    clicks: Vec<CountInClick>,
    length: f64,
}

impl CountIn {
    /// How many bars people can count.
    pub const BAR_CHOICES: [usize; 2] = [1, 2];
    /// The volumes in the count's menu; its slider has the ones between.
    pub const VOLUME_CHOICES: [f64; 5] = [1.0, 0.8, 0.6, 0.4, 0.2];
    /// Without beats, one count a second.
    const PLAIN_PERIOD: f64 = 1.0;
    /// A beat this close before the playhead is the one it is on.
    const TOLERANCE: f64 = 0.03;

    /// The count before playing from `position`: `bars` bars of the song's beats (`TempoRules::grid`), so its
    /// next beat falls one beat after the last click, at the speed played. Between two beats the song starts
    /// between the last click and that beat, where the band is. Without beats, four counts, one a second.
    pub fn new(beats: &[Beat], position: f64, rate: f64, bars: usize) -> Self {
        let Some(period) = Self::period(beats, position).filter(|_| rate > 0.0) else {
            return Self::counted(4, bars, Self::PLAIN_PERIOD, 0.0);
        };
        // How long before the next beat the song starts, less than a beat: the beats go on at the same
        // pulse before the first one and after the last one.
        let index = TempoRules::first_index_at_or_after(position - Self::TOLERANCE, beats);
        let next = beats[index.min(beats.len() - 1)].time;
        let mut lead = (next - position) % period;
        if lead < -Self::TOLERANCE {
            lead += period;
        }
        if lead >= period - Self::TOLERANCE && next - position >= period - Self::TOLERANCE {
            lead -= period;
        }
        Self::counted(Self::counts(beats), bars, period / rate, lead / rate)
    }

    fn counted(count: usize, bars: usize, period: f64, lead: f64) -> Self {
        let total = count * bars.max(1);
        let clicks = (0..total)
            .map(|index| CountInClick {
                time: index as f64 * period,
                number: count - index % count,
                is_last: index == total - 1,
            })
            .collect();
        Self { clicks, length: total as f64 * period - lead }
    }

    pub fn clicks(&self) -> &[CountInClick] {
        &self.clicks
    }

    /// Seconds from the first click to the start of the song.
    pub fn length(&self) -> f64 {
        self.length
    }

    /// The number to show `elapsed` seconds after the first click; `None` once the song plays.
    pub fn number(&self, elapsed: f64) -> Option<usize> {
        if !(elapsed < self.length) {
            return None;
        }
        self.clicks.iter().rev().find(|click| click.time <= elapsed).or(self.clicks.first()).map(|click| click.number)
    }

    /// The gap between the beats around `position`: the median of the next eight (the last ones near the end).
    fn period(beats: &[Beat], position: f64) -> Option<f64> {
        if beats.len() < 2 {
            return None;
        }
        let first = TempoRules::first_index_at_or_after(position, beats).min(beats.len().saturating_sub(9));
        let near = &beats[first..(first + 9).min(beats.len())];
        let mut gaps: Vec<f64> =
            near.windows(2).map(|pair| pair[1].time - pair[0].time).filter(|gap| *gap > 0.0).collect();
        gaps.sort_by(f64::total_cmp);
        gaps.get(gaps.len() / 2).copied()
    }

    /// How many beats are counted: a bar, as most of the song's bars are; two bars when they have two beats;
    /// 4 when unknown.
    fn counts(beats: &[Beat]) -> usize {
        let bars: Vec<usize> =
            beats.iter().enumerate().filter(|(_, beat)| beat.is_downbeat).map(|(index, _)| index).collect();
        let mut found: HashMap<usize, usize> = HashMap::new();
        for pair in bars.windows(2) {
            *found.entry(pair[1] - pair[0]).or_default() += 1;
        }
        // The most bars; on a tie, the shorter bar (as the Swift app).
        let meter = found.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map_or(4, |(meter, _)| meter);
        if (3..=12).contains(&meter) { meter } else { 4 }
    }

    /// The count's sound: two drumsticks hit together, unlike the metronome's sounds. Mono, at `rate`
    /// samples a second; the last count is louder and higher. The Swift app makes the same one.
    pub fn samples(rate: f64, last: bool) -> Vec<f32> {
        use std::f64::consts::PI;
        const LENGTH: f64 = 0.07;
        // Each partial: its frequency, its level, and how fast it dies away.
        const PARTIALS: [(f64, f64, f64); 4] =
            [(1_850.0, 0.40, 0.014), (3_130.0, 0.30, 0.009), (4_710.0, 0.18, 0.006), (7_350.0, 0.12, 0.003)];
        let (pitch, gain) = if last { (1.2, 0.95) } else { (1.0, 0.65) };
        (0..((LENGTH * rate) as usize).max(1))
            .map(|index| {
                let t = index as f64 / rate;
                let value: f64 = PARTIALS
                    .iter()
                    .map(|(frequency, level, decay)| {
                        level * (2.0 * PI * frequency * pitch * t).sin() * (-t / decay).exp()
                    })
                    .sum();
                (value * (t / 0.000_4).min(1.0) * gain) as f32
            })
            .collect()
    }
}
