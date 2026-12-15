//! The level meter beside the tracks: how loud what is heard is, in decibels, with a red zone above
//! full scale. Port of the Swift app's `LevelMeter.swift`.
//!
//! The audio side only keeps the highest sample since the screen last looked (`peak`, 0...). These rules
//! turn that into what the meter draws: a bar that rises at once and falls smoothly, a mark that holds the
//! highest level a moment, and the red light that stays on a while after the sound went over.

/// The scale of the meter, in decibels of full scale (0 dB is the loudest the output plays cleanly).
pub struct LevelMeterRules;

/// The colors of the meter's zones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelZone {
    /// Green: room to spare.
    Normal,
    /// Yellow: close to full scale.
    High,
    /// Red: over full scale; the sound is squeezed by the limiter, or would distort without it.
    Over,
}

impl LevelMeterRules {
    /// The bottom of the scale: softer is shown as nothing.
    pub const FLOOR_DB: f64 = -48.0;
    /// The top of the scale: above full scale, room for the red zone (the master volume goes to +12 dB).
    pub const TOP_DB: f64 = 6.0;
    /// Where yellow starts.
    pub const HIGH_DB: f64 = -6.0;
    /// Where red starts: full scale.
    pub const OVER_DB: f64 = 0.0;
    /// The marks of the scale, top to bottom.
    pub const TICKS: [f64; 6] = [6.0, 0.0, -6.0, -12.0, -24.0, -48.0];
    /// How fast the bar falls, in dB a second.
    pub const FALL_DB_PER_SECOND: f64 = 24.0;
    /// How long the mark stays at the highest level before it falls with the bar.
    pub const HOLD_SECONDS: f64 = 1.5;
    /// How long the red light stays on after the sound went over full scale.
    pub const OVER_SECONDS: f64 = 2.0;

    /// Decibels of an amplitude (1 is full scale); silence is `-inf`.
    pub fn decibels(amplitude: f64) -> f64 {
        if amplitude > 0.0 { 20.0 * amplitude.log10() } else { f64::NEG_INFINITY }
    }

    /// The amplitude of a level in decibels.
    pub fn amplitude(decibels: f64) -> f64 {
        10f64.powf(decibels / 20.0)
    }

    /// Where a level sits on the meter: 0 at the bottom, 1 at the top, even in decibels.
    pub fn fraction(decibels: f64) -> f64 {
        if !(decibels > Self::FLOOR_DB) {
            return 0.0;
        }
        ((decibels - Self::FLOOR_DB) / (Self::TOP_DB - Self::FLOOR_DB)).min(1.0)
    }

    /// The zone of a level.
    pub fn zone(decibels: f64) -> LevelZone {
        if decibels > Self::OVER_DB {
            LevelZone::Over
        } else if decibels >= Self::HIGH_DB {
            LevelZone::High
        } else {
            LevelZone::Normal
        }
    }

    /// The tick's label: "+6", "0", "-12".
    pub fn tick_label(decibels: f64) -> String {
        let rounded = decibels.round() as i64;
        if rounded > 0 { format!("+{rounded}") } else { rounded.to_string() }
    }
}

/// One channel of the meter as it is drawn, updated about 30 times a second with the highest sample heard
/// since the last update.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeterChannel {
    /// The bar, in dB.
    pub level: f64,
    /// The mark at the highest recent level, in dB.
    pub hold: f64,
    /// Seconds (any clock) until the mark starts to fall.
    hold_until: f64,
    /// Seconds until the red light goes off.
    over_until: f64,
    /// When the channel was last updated, `None` before the first update.
    last: Option<f64>,
}

impl Default for MeterChannel {
    fn default() -> Self {
        Self {
            level: f64::NEG_INFINITY,
            hold: f64::NEG_INFINITY,
            hold_until: f64::NEG_INFINITY,
            over_until: f64::NEG_INFINITY,
            last: None,
        }
    }
}

impl MeterChannel {
    /// Takes the highest sample (an amplitude) heard since the last update, at `now` in seconds.
    pub fn update(&mut self, peak: f64, now: f64) {
        let elapsed = self.last.map_or(0.0, |last| (now - last).max(0.0));
        self.last = Some(now);
        let heard = LevelMeterRules::decibels(peak);
        let fallen = self.level - LevelMeterRules::FALL_DB_PER_SECOND * elapsed;
        self.level = Self::quiet_below_floor(heard.max(fallen));
        if heard >= self.hold {
            self.hold = heard;
            self.hold_until = now + LevelMeterRules::HOLD_SECONDS;
        } else if now >= self.hold_until {
            let falling = self.hold - LevelMeterRules::FALL_DB_PER_SECOND * elapsed;
            self.hold = Self::quiet_below_floor(falling.max(self.level));
        }
        if heard > LevelMeterRules::OVER_DB {
            self.over_until = now + LevelMeterRules::OVER_SECONDS;
        }
    }

    /// Whether the red light is on at `now`.
    pub fn is_over(&self, now: f64) -> bool {
        now < self.over_until
    }

    /// Turns the red light off (a click on it).
    pub fn clear_over(&mut self) {
        self.over_until = f64::NEG_INFINITY;
    }

    /// Whether the meter shows nothing: below the scale, no mark, no red light.
    pub fn is_quiet(&self, now: f64) -> bool {
        self.level == f64::NEG_INFINITY && self.hold == f64::NEG_INFINITY && !self.is_over(now)
    }

    fn quiet_below_floor(decibels: f64) -> f64 {
        if decibels > LevelMeterRules::FLOOR_DB { decibels } else { f64::NEG_INFINITY }
    }
}
