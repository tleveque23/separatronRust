/// How the mixer settings of a track become what is heard.
pub struct MixRules;

impl MixRules {
    /// Gain for a track, 0...1. A track that is off (muted) is silent.
    /// The volume slider is squared, so it feels even to the ear.
    pub fn gain(volume: f64, is_muted: bool) -> f64 {
        if is_muted {
            return 0.0;
        }
        let clamped = volume.clamp(0.0, 1.0);
        clamped * clamped
    }

    /// How far the master volume goes: 200 %, four times the gain (+12 dB), for a song recorded too softly.
    pub const MAX_MASTER_VOLUME: f64 = 2.0;

    /// Gain for the whole mix, 0...4: the master volume, 0...2, squared like a track's. Above 100 % it
    /// amplifies; the level meter shows when that goes too far.
    pub fn master_gain(volume: f64) -> f64 {
        let clamped = if volume.is_finite() { volume.clamp(0.0, Self::MAX_MASTER_VOLUME) } else { 1.0 };
        clamped * clamped
    }

    /// A playback position kept inside the song.
    pub fn clamp(seconds: f64, duration: f64) -> f64 {
        if !(duration > 0.0) || !seconds.is_finite() {
            return 0.0;
        }
        seconds.clamp(0.0, duration)
    }

    /// Pan in words for screen readers: "Center", "Left 40%", "Right 100%".
    pub fn pan_description(pan: f64) -> String {
        let percent = (pan.clamp(-1.0, 1.0) * 100.0).round() as i64;
        if percent.abs() < 2 {
            return "Center".to_owned();
        }
        if percent < 0 { format!("Left {}%", -percent) } else { format!("Right {percent}%") }
    }

    /// "1:05" or "1:05:09" for long recordings. Rounds down to the second.
    pub fn timecode(seconds: f64) -> String {
        let total = if seconds.is_finite() { seconds.max(0.0) as i64 } else { 0 };
        let (hours, minutes, secs) = (total / 3_600, total / 60 % 60, total % 60);
        if hours > 0 { format!("{hours}:{minutes:02}:{secs:02}") } else { format!("{minutes}:{secs:02}") }
    }
}
