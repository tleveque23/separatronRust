use separatron_core::*;

#[test]
fn builds_one_bucket_per_256_samples() {
    let mut builder = PeaksBuilder::new(44_100.0);
    let left: Vec<f32> = (0..600).map(|i| (i % 256) as f32 / 256.0).collect();
    let right: Vec<f32> = (0..600).map(|i| -((i % 256) as f32) / 512.0).collect();
    builder.append(&[&left[..100], &right[..100]]);
    builder.append(&[&left[100..], &right[100..]]);
    let peaks = builder.finish();
    assert_eq!(peaks.count(), 3);
    assert_eq!(peaks.maxs()[0], 255.0 / 256.0);
    assert_eq!(peaks.mins()[0], -255.0 / 512.0);
    assert_eq!(peaks.maxs()[2], 87.0 / 256.0);
}

#[test]
fn columns_take_the_extremes() {
    let peaks = Peaks::new(256.0, vec![-0.1, -0.5, -0.2, 0.0], vec![0.1, 0.2, 0.9, 0.0]);
    // 1 bucket per second here, 4 seconds in 2 columns.
    let columns = peaks.columns(0.0, 4.0, 2);
    assert_eq!(columns[0], (-0.5, 0.2));
    assert_eq!(columns[1], (-0.2, 0.9));
    // Past the end there is nothing.
    assert_eq!(peaks.columns(10.0, 12.0, 1)[0], (0.0, 0.0));
}

#[test]
fn encodes_and_decodes() {
    let peaks = Peaks::new(48_000.0, vec![-1.0, -0.25], vec![0.5, 1.0]);
    assert_eq!(Peaks::decode(&peaks.encoded()), Some(peaks.clone()));
    assert_eq!(Peaks::decode(b"nope"), None);
    let encoded = peaks.encoded();
    assert_eq!(Peaks::decode(&encoded[..encoded.len() - 1]), None);
}

#[test]
fn timeline_zoom_keeps_the_anchor() {
    let mut window = TimelineWindow::default();
    window.zoom_by(4.0, 50.0, 100.0);
    assert_eq!(window.zoom(), 4.0);
    assert_eq!(window.length(100.0), 25.0);
    assert!((window.fraction_of(50.0, 100.0) - 0.5).abs() < 1e-9);
}

#[test]
fn timeline_stays_inside_the_song() {
    let mut window = TimelineWindow::default();
    window.zoom_by(2.0, 100.0, 100.0);
    assert_eq!(window.start(), 50.0);
    window.pan(30.0, 100.0);
    assert_eq!(window.start(), 50.0);
    window.pan(-80.0, 100.0);
    assert_eq!(window.start(), 0.0);
    window.zoom_by(0.01, 10.0, 100.0);
    assert!(window.zoom() == 1.0 && window.start() == 0.0);
}

#[test]
fn timeline_follows_the_playhead() {
    let mut window = TimelineWindow::new(4.0, 0.0);
    window.follow(10.0, 100.0);
    assert_eq!(window.start(), 0.0);
    window.follow(30.0, 100.0);
    assert!((window.start() - 28.75).abs() < 1e-9);
}
