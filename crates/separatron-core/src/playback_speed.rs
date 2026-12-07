/// Playback speed as a rate: 1 is normal, 0.5 is half speed. The pitch stays the same.
pub struct PlaybackSpeed;

impl PlaybackSpeed {
    pub const NORMAL: f64 = 1.0;
    pub const MIN: f64 = 0.5;
    pub const MAX: f64 = 1.5;
    const STEPS_PER_UNIT: f64 = 20.0;
    /// One press of Faster or Slower: 5 %.
    pub const STEP: f64 = 1.0 / Self::STEPS_PER_UNIT;

    /// One step faster, up to the top of the range.
    pub fn faster(rate: f64) -> f64 {
        Self::snapped(rate + Self::STEP)
    }

    /// One step slower, down to the bottom of the range.
    pub fn slower(rate: f64) -> f64 {
        Self::snapped(rate - Self::STEP)
    }

    /// A rate inside the range, on a step, so repeated presses never drift.
    pub fn snapped(rate: f64) -> f64 {
        // Dividing a whole number of steps gives exact values like 0.95.
        let on_step = (rate * Self::STEPS_PER_UNIT).round() / Self::STEPS_PER_UNIT;
        on_step.clamp(Self::MIN, Self::MAX)
    }

    /// "100%", "85%": the speed as people read it.
    pub fn label(rate: f64) -> String {
        format!("{}%", (rate * 100.0).round() as i64)
    }
}
