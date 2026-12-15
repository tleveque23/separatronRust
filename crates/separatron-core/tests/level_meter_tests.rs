use separatron_core::*;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn decibels_of_amplitudes() {
    assert!(close(LevelMeterRules::decibels(1.0), 0.0));
    assert!(close(LevelMeterRules::decibels(0.5), -6.020599913279624));
    assert!(close(LevelMeterRules::decibels(4.0), 12.041199826559248));
    assert_eq!(LevelMeterRules::decibels(0.0), f64::NEG_INFINITY);
    assert!(close(LevelMeterRules::amplitude(-6.020599913279624), 0.5));
}

#[test]
fn scale_and_zones() {
    assert_eq!(LevelMeterRules::fraction(f64::NEG_INFINITY), 0.0);
    assert_eq!(LevelMeterRules::fraction(-60.0), 0.0);
    assert_eq!(LevelMeterRules::fraction(-48.0), 0.0);
    assert!(close(LevelMeterRules::fraction(0.0), 48.0 / 54.0));
    assert_eq!(LevelMeterRules::fraction(6.0), 1.0);
    assert_eq!(LevelMeterRules::fraction(12.0), 1.0);
    assert_eq!(LevelMeterRules::zone(-20.0), LevelZone::Normal);
    assert_eq!(LevelMeterRules::zone(-6.0), LevelZone::High);
    assert_eq!(LevelMeterRules::zone(0.0), LevelZone::High);
    assert_eq!(LevelMeterRules::zone(0.1), LevelZone::Over);
    let labels: Vec<String> = LevelMeterRules::TICKS.iter().map(|tick| LevelMeterRules::tick_label(*tick)).collect();
    assert_eq!(labels, ["+6", "0", "-6", "-12", "-24", "-48"]);
}

#[test]
fn the_bar_rises_at_once_and_falls_smoothly() {
    let mut channel = MeterChannel::default();
    assert!(channel.is_quiet(0.0));
    channel.update(1.0, 0.0);
    assert!(close(channel.level, 0.0));
    // A tenth of a second of silence: 2.4 dB lower.
    channel.update(0.0, 0.1);
    assert!(close(channel.level, -2.4));
    // Softer than the falling bar: it keeps falling.
    channel.update(0.25, 0.2);
    assert!(close(channel.level, -4.8));
    // Louder again: at once.
    channel.update(2.0, 0.3);
    assert!(close(channel.level, LevelMeterRules::decibels(2.0)));
    // Long silence: nothing shown.
    channel.update(0.0, 10.0);
    assert_eq!(channel.level, f64::NEG_INFINITY);
    assert!(channel.is_quiet(10.0));
}

#[test]
fn the_mark_holds_the_highest_level() {
    let mut channel = MeterChannel::default();
    channel.update(1.0, 0.0);
    channel.update(0.1, 1.0);
    assert!(close(channel.hold, 0.0), "held for 1.5 s");
    channel.update(0.1, 1.6);
    assert!(channel.hold < 0.0 && channel.hold >= channel.level, "falls after, never under the bar");
    channel.update(0.0, 20.0);
    assert_eq!(channel.hold, f64::NEG_INFINITY);
}

#[test]
fn the_red_light_stays_on_two_seconds() {
    let mut channel = MeterChannel::default();
    channel.update(0.99, 0.0);
    assert!(!channel.is_over(0.0));
    channel.update(1.5, 1.0);
    assert!(channel.is_over(1.0));
    channel.update(0.1, 2.9);
    assert!(channel.is_over(2.9));
    channel.update(0.1, 3.1);
    assert!(!channel.is_over(3.1));
    channel.update(2.0, 4.0);
    channel.clear_over();
    assert!(!channel.is_over(4.0));
}
