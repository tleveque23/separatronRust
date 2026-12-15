use separatron_core::*;

#[test]
fn gain_from_mute_and_volume() {
    for (volume, muted, expected) in [
        (1.0, false, 1.0),
        (0.5, false, 0.25),
        (1.0, true, 0.0),
        (0.5, true, 0.0),
        (1.7, false, 1.0),
        (-1.0, false, 0.0),
    ] {
        assert_eq!(MixRules::gain(volume, muted), expected);
    }
}

#[test]
fn clamps_positions() {
    assert_eq!(MixRules::clamp(-3.0, 10.0), 0.0);
    assert_eq!(MixRules::clamp(12.0, 10.0), 10.0);
    assert_eq!(MixRules::clamp(4.0, 0.0), 0.0);
    assert_eq!(MixRules::clamp(f64::NAN, 10.0), 0.0);
}

#[test]
fn timecodes() {
    for (seconds, expected) in [(0.0, "0:00"), (65.9, "1:05"), (355.0, "5:55"), (3_909.0, "1:05:09")] {
        assert_eq!(MixRules::timecode(seconds), expected);
    }
}

#[test]
fn pan_in_words() {
    assert_eq!(MixRules::pan_description(0.0), "Center");
    assert_eq!(MixRules::pan_description(0.01), "Center");
    assert_eq!(MixRules::pan_description(-0.4), "Left 40%");
    assert_eq!(MixRules::pan_description(1.5), "Right 100%");
}

#[test]
fn drum_parts_are_the_kit_pieces() {
    use StemKind::*;
    let parts: Vec<StemKind> = StemKind::ALL.into_iter().filter(|kind| kind.is_drum_part()).collect();
    assert_eq!(parts, [Kick, Snare, Toms, Hihat, Ride, Crash]);
    assert!(!Drums.is_drum_part());
}

#[test]
fn master_gain_goes_to_four_times() {
    for (volume, expected) in [(0.0, 0.0), (0.5, 0.25), (1.0, 1.0), (1.5, 2.25), (2.0, 4.0), (3.0, 4.0), (-1.0, 0.0)] {
        assert_eq!(MixRules::master_gain(volume), expected);
    }
    assert_eq!(MixRules::master_gain(f64::NAN), 1.0);
}
