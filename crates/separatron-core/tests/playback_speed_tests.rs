use separatron_core::*;

#[test]
fn speed_steps_and_stops_at_the_ends() {
    assert_eq!(PlaybackSpeed::faster(1.0), 1.05);
    assert_eq!(PlaybackSpeed::slower(1.0), 0.95);
    assert_eq!(PlaybackSpeed::faster(1.5), 1.5);
    assert_eq!(PlaybackSpeed::slower(0.5), 0.5);
}

#[test]
fn speed_never_drifts() {
    let mut rate = PlaybackSpeed::NORMAL;
    for _ in 0..7 {
        rate = PlaybackSpeed::slower(rate);
    }
    for _ in 0..7 {
        rate = PlaybackSpeed::faster(rate);
    }
    assert_eq!(rate, PlaybackSpeed::NORMAL);
    assert_eq!(PlaybackSpeed::snapped(0.83), 0.85);
    assert_eq!(PlaybackSpeed::label(0.85), "85%");
}
