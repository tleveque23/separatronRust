mod common;

use common::*;
use rusqlite::Connection;
use separatron_audio::{AudioError, DawExporter};
use separatron_core::{AudacityVersion, DawLabel, DawProject, DawTrack, StemKind};
use std::sync::atomic::AtomicBool;

fn project() -> DawProject {
    let track = |name: &str, kind| DawTrack { name: name.to_owned(), kind, volume: 1.0, pan: 0.0, muted: false };
    DawProject {
        title: "Fast Car".to_owned(),
        sample_rate: 0,
        bpm: Some(104.0),
        tracks: vec![track("Vocals", StemKind::Vocals), track("Bass", StemKind::Bass)],
        chords: vec![DawLabel { start: 0.0, end: 1.0, title: "C".to_owned() }],
        lyrics: Vec::new(),
        label_tracks: ["Chords".to_owned(), "Lyrics".to_owned()],
    }
}

fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks(4).map(|chunk| f32::from_le_bytes(chunk.try_into().unwrap())).collect()
}

#[test]
fn an_audacity_project_holds_every_sample_in_blocks() {
    let dir = tempfile::tempdir().unwrap();
    // 7 s at 44.1 kHz: two full blocks of 262 144 and one of 44 412, per channel.
    let vocals = write_and_return(dir.path(), "vocals.wav", |frame, channel| {
        (frame % 1_000) as f32 / 1_000.0 * if channel == 0 { 1.0 } else { -1.0 }
    });
    let bass = constant(dir.path(), "bass.wav", 44_100, 1.0, [0.25, 0.5]);
    for version in AudacityVersion::ALL {
        let out = dir.path().join(format!("Fast Car.{}", version.file_extension()));
        let mut reports = Vec::new();
        DawExporter::audacity(
            &project(),
            &[vocals.clone(), bass.clone()],
            0,
            &out,
            version,
            &AtomicBool::new(false),
            |done| reports.push(done),
        )
        .unwrap();
        assert_eq!(reports.last(), Some(&1.0));
        let db = Connection::open(&out).unwrap();
        let pragma = |name: &str| db.query_row(&format!("PRAGMA {name}"), [], |row| row.get::<_, i64>(0)).unwrap();
        assert_eq!(pragma("application_id"), 0x4155_4459);
        assert_eq!(pragma("user_version"), i64::from(version.user_version()));
        // Left, right, left, right…: the vocals' 3 blocks per channel, then the bass's 1.
        let blocks: Vec<(i64, i64, Vec<u8>)> = db
            .prepare("SELECT blockid, sampleformat, samples FROM sampleblocks ORDER BY blockid")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(blocks.len(), 8);
        assert!(blocks.iter().all(|(_, format, _)| *format == 0x4_000F));
        let lengths: Vec<usize> = blocks.iter().map(|(_, _, samples)| samples.len() / 4).collect();
        assert_eq!(lengths, [262_144, 262_144, 262_144, 262_144, 44_412, 44_412, 44_100, 44_100]);
        let left = floats(&blocks[2].2);
        let right = floats(&blocks[3].2);
        // Frame 262 144 + 1 500 of a ramp that repeats every 1 000 frames.
        assert_eq!((left[1_500], right[1_500]), (0.644, -0.644));
        assert_eq!(floats(&blocks[7].2)[0], 0.5);
        let (dict, doc): (Vec<u8>, Vec<u8>) = db
            .query_row("SELECT dict, doc FROM project WHERE id = 1", [], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap();
        assert!(dict.starts_with(&[0, 1]));
        assert!(doc.windows(6).any(|window| window == b"Vocals"));
        assert!(doc.windows(6).any(|window| window == b"Chords"));
    }
}

fn write_and_return(dir: &std::path::Path, name: &str, sample: impl Fn(usize, usize) -> f32) -> std::path::PathBuf {
    let path = dir.join(name);
    write_wav(&path, 44_100, 2, 568_700.0 / 44_100.0, sample);
    path
}

#[test]
fn a_soundcraft_session_is_a_folder_with_its_audio() {
    let dir = tempfile::tempdir().unwrap();
    let vocals = constant(dir.path(), "vocals.wav", 48_000, 1.0, [0.25, 0.5]);
    let bass = constant(dir.path(), "bass.wav", 48_000, 0.5, [0.1, 0.1]);
    let mut project = project();
    // Two tracks of one name get two files.
    project.tracks[1].name = "Vocals".to_owned();
    let folder =
        DawExporter::soundcraft(&project, &[vocals, bass], 0, dir.path(), &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(folder, dir.path().join("Fast Car"));
    let session: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(folder.join("Fast Car.scraft")).unwrap()).unwrap();
    assert_eq!(session["sample_rate"], 48_000);
    let sources = session["sources"].as_array().unwrap();
    assert_eq!(sources[0]["path"], "Audio Files/Vocals.wav");
    assert_eq!(sources[1]["path"], "Audio Files/Vocals 2.wav");
    assert_eq!(sources[1]["frames"], 24_000);
    let mut reader = hound::WavReader::open(folder.join("Audio Files/Vocals.wav")).unwrap();
    let spec = reader.spec();
    assert_eq!((spec.channels, spec.bits_per_sample, spec.sample_rate), (2, 32, 48_000));
    assert_eq!(reader.duration(), 48_000);
    let first: Vec<f32> = reader.samples::<f32>().take(2).map(Result::unwrap).collect();
    assert_eq!(first, [0.25, 0.5]);
    // A second export goes in a new folder.
    let again = DawExporter::soundcraft(
        &project,
        &[dir.path().join("vocals.wav"), dir.path().join("bass.wav")],
        0,
        dir.path(),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(again, dir.path().join("Fast Car 2"));
}

#[test]
fn a_cancelled_export_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let vocals = constant(dir.path(), "vocals.wav", 44_100, 1.0, [0.25, 0.5]);
    let out = dir.path().join("Fast Car.aup3");
    let cancel = AtomicBool::new(true);
    let result = DawExporter::audacity(
        &project(),
        &[vocals.clone(), vocals.clone()],
        0,
        &out,
        AudacityVersion::Aup3,
        &cancel,
        |_| {},
    );
    assert!(matches!(result, Err(AudioError::Cancelled)));
    assert!(!out.exists());
    let result = DawExporter::soundcraft(&project(), &[vocals.clone(), vocals], 0, dir.path(), &cancel, |_| {});
    assert!(matches!(result, Err(AudioError::Cancelled)));
    assert!(!dir.path().join("Fast Car").exists());
}

#[test]
fn a_session_in_another_key_moves_every_track_but_the_drums() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = project();
    project.tracks[1] = DawTrack { name: "Drums".to_owned(), kind: StemKind::Drums, ..project.tracks[1].clone() };
    // The second track at another rate: it is converted to the first one's.
    let vocals = sine(dir.path(), "vocals.wav", 44_100, 2, 2.0, 440.0, 0.5);
    let drums = sine(dir.path(), "drums.wav", 48_000, 2, 2.0, 900.0, 0.5);
    let export = |project: &DawProject, paths: &[std::path::PathBuf]| {
        let folder = DawExporter::soundcraft(project, paths, 2, dir.path(), &AtomicBool::new(false), |_| {}).unwrap();
        ["Vocals.wav", "Drums.wav"].map(|name| {
            let mut reader = hound::WavReader::open(folder.join("Audio Files").join(name)).unwrap();
            assert_eq!(reader.spec().sample_rate, 44_100);
            let samples: Vec<f32> = reader.samples::<f32>().map(Result::unwrap).collect();
            assert!((samples.len() as i64 / 2 - 88_200).abs() <= 2, "{}", samples.len() / 2);
            frequency(&samples[44_100..132_300], 44_100)
        })
    };
    let [vocals_hz, drums_hz] = export(&project, &[vocals, drums]);
    assert!((vocals_hz - 493.88).abs() < 3.0, "{vocals_hz}");
    assert!((drums_hz - 900.0).abs() < 3.0, "{drums_hz}");
}
