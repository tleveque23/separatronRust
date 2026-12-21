use separatron_core::*;

/// Reads Audacity's binary XML back as text, as Audacity's own reader understands it: the
/// dictionary's names, then the fields of each type.
fn decode(dict: &[u8], doc: &[u8]) -> String {
    let bytes: Vec<u8> = dict.iter().chain(doc).copied().collect();
    let mut names = std::collections::HashMap::new();
    let (mut at, mut out, mut open) = (0usize, String::new(), false);
    let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
    let i32_at = |at: usize| i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    while at < bytes.len() {
        let kind = bytes[at];
        at += 1;
        match kind {
            0 => {
                assert_eq!(bytes[at], 1, "UTF-8 strings");
                at += 1;
            }
            15 => {
                let (id, len) = (u16_at(at), u16_at(at + 2));
                names.insert(id, String::from_utf8(bytes[at + 4..at + 4 + len].to_vec()).unwrap());
                at += 4 + len;
            }
            1 => {
                if open {
                    out.push('>');
                }
                out += &format!("<{}", names[&u16_at(at)]);
                open = true;
                at += 2;
            }
            2 => {
                out += &if open { "/>".to_owned() } else { format!("</{}>", names[&u16_at(at)]) };
                open = false;
                at += 2;
            }
            12 => {
                at += 4 + i32_at(at) as usize;
            }
            _ => {
                let name = &names[&u16_at(at)];
                at += 2;
                let value = match kind {
                    3 => {
                        let len = i32_at(at) as usize;
                        at += 4 + len;
                        String::from_utf8(bytes[at - len..at].to_vec()).unwrap()
                    }
                    4 | 6 | 8 => {
                        at += 4;
                        i32_at(at - 4).to_string()
                    }
                    5 => {
                        at += 1;
                        bytes[at - 1].to_string()
                    }
                    7 => {
                        at += 8;
                        i64::from_le_bytes(bytes[at - 8..at].try_into().unwrap()).to_string()
                    }
                    10 => {
                        at += 12;
                        f64::from_le_bytes(bytes[at - 12..at - 4].try_into().unwrap()).to_string()
                    }
                    other => panic!("field type {other}"),
                };
                out += &format!(" {name}=\"{value}\"");
            }
        }
    }
    out
}

fn track(name: &str, kind: StemKind, volume: f64, pan: f64, muted: bool) -> DawTrack {
    DawTrack { name: name.to_owned(), kind, volume, pan, muted }
}

fn project() -> DawProject {
    DawProject {
        title: "Fast Car".to_owned(),
        sample_rate: 44_100,
        bpm: Some(104.0),
        tracks: vec![
            track("Vocals", StemKind::Vocals, 0.5, -0.5, false),
            track("Bass", StemKind::Bass, 1.0, 0.0, true),
        ],
        chords: vec![DawLabel { start: 0.5, end: 2.0, title: "C".to_owned() }],
        lyrics: vec![DawLabel { start: 1.0, end: 3.0, title: "You got a fast car".to_owned() }],
        label_tracks: ["Chords".to_owned(), "Lyrics".to_owned()],
    }
}

#[test]
fn the_audacity_document_has_a_stereo_pair_per_track_and_the_labels() {
    let channel = |blocks: Vec<(i64, usize)>| AudacityChannel { blocks };
    let channels = vec![
        vec![channel(vec![(1, 262_144), (3, 10)]), channel(vec![(2, 262_144), (4, 10)])],
        vec![channel(vec![(5, 100)]), channel(vec![(6, 100)])],
    ];
    let (dict, doc) = AudacityDocument::build(&project(), &channels, AudacityVersion::Aup3);
    let xml = decode(&dict, &doc);
    assert!(xml.starts_with(
        "<project xmlns=\"http://audacity.sourceforge.net/xml/\" version=\"1.3.0\" audacityversion=\"3.0.0\" rate=\"44100\" time_signature_tempo=\"104\""
    ));
    // The left channel is linked to the right one; the volume is squared like the mixer's.
    assert!(xml.contains(
        "<wavetrack name=\"Vocals\" isSelected=\"0\" channel=\"0\" linked=\"1\" mute=\"0\" solo=\"0\" rate=\"44100\" gain=\"0.25\" pan=\"-0.5\""
    ));
    assert!(xml.contains("<wavetrack name=\"Vocals\" isSelected=\"0\" channel=\"1\" linked=\"0\""));
    assert!(xml.contains("<wavetrack name=\"Bass\" isSelected=\"0\" channel=\"0\" linked=\"1\" mute=\"1\""));
    assert!(xml.contains(
        "<sequence maxsamples=\"262144\" sampleformat=\"262159\" numsamples=\"262154\"><waveblock start=\"0\" blockid=\"1\"/><waveblock start=\"262144\" blockid=\"3\"/></sequence>"
    ));
    assert!(xml.contains(
        "<labeltrack name=\"Chords\" isSelected=\"0\" numlabels=\"1\"><label t=\"0.5\" t1=\"2\" title=\"C\"/></labeltrack>"
    ));
    assert!(xml.contains("<labeltrack name=\"Lyrics\" isSelected=\"0\" numlabels=\"1\"><label t=\"1\" t1=\"3\" title=\"You got a fast car\"/>"));
    assert!(xml.ends_with("</project>"));
    // Only Audacity 4 has the tracks' colors.
    assert!(!xml.contains("color"));
    let (dict, doc) = AudacityDocument::build(&project(), &channels, AudacityVersion::Aup4);
    assert!(decode(&dict, &doc).contains("color=\"#FF2D55\""));
}

#[test]
fn no_label_tracks_without_chords_or_lyrics() {
    let project = DawProject { chords: Vec::new(), lyrics: Vec::new(), bpm: None, ..project() };
    let channels = vec![vec![AudacityChannel::default(), AudacityChannel::default()]; 2];
    let xml = {
        let (dict, doc) = AudacityDocument::build(&project, &channels, AudacityVersion::Aup3);
        decode(&dict, &doc)
    };
    assert!(!xml.contains("labeltrack"));
    assert!(!xml.contains("time_signature_tempo"));
}

#[test]
fn names_are_in_the_dictionary_once() {
    let mut xml = BinaryXml::new();
    xml.start("a");
    xml.int("n", 1);
    xml.start("a");
    xml.end("a");
    xml.end("a");
    let (dict, doc) = xml.finish();
    assert_eq!(dict, [0, 1, 15, 0, 0, 1, 0, b'a', 15, 1, 0, 1, 0, b'n']);
    assert_eq!(doc, [1, 0, 0, 4, 1, 0, 1, 0, 0, 0, 1, 0, 0, 2, 0, 0, 2, 0, 0]);
}

fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks(4).map(|chunk| f32::from_le_bytes(chunk.try_into().unwrap())).collect()
}

#[test]
fn block_summaries_cover_every_256_and_65536_samples() {
    // 132 300 samples, as in a 3 s block at 44.1 kHz: 517 frames of 256, padded to 768; 3 of 64k.
    let samples: Vec<f32> = (0..132_300).map(|i| ((i % 100) as f32 / 50.0) - 1.0).collect();
    let block = AudacityBlock::new(&samples);
    assert_eq!(block.samples.len(), 132_300 * 4);
    let summary256 = floats(&block.summary256);
    assert_eq!(summary256.len(), 768 * 3);
    assert_eq!(&summary256[517 * 3..518 * 3], [f32::MAX, -f32::MAX, 0.0]);
    assert_eq!(summary256[0], -1.0);
    assert!((summary256[1] - 0.98).abs() < 1e-6);
    let summary64k = floats(&block.summary64k);
    assert_eq!(summary64k.len(), 9);
    assert_eq!((block.min, block.max), (-1.0, summary256[1]));
    // A steady wave: the full 64k frames' RMS is the block's. The last one, as in Audacity, divides by
    // its 256-frames less the missing part of its last one (5 - 0.203), which weighs that one more.
    let rms = block.rms;
    assert!((rms - 0.5774).abs() < 0.001, "{rms}");
    for frame in summary64k.chunks(3).take(2) {
        assert!((frame[2] - rms).abs() < 0.001, "{summary64k:?}");
    }
    let last: f32 = summary256[512 * 3..517 * 3].chunks(3).map(|frame| frame[2] * frame[2]).sum();
    assert!((summary64k[8] - (last / (5.0 - (1.0 - 204.0 / 256.0))).sqrt()).abs() < 1e-6);
}

#[test]
fn a_silent_block_is_zero() {
    let block = AudacityBlock::new(&[0.0; 10]);
    assert_eq!((block.min, block.max, block.rms), (0.0, 0.0, 0.0));
    assert_eq!(block.summary64k.len(), 12);
}

#[test]
fn audacity_versions() {
    assert_eq!(AudacityVersion::Aup3.user_version(), 0x0300_0000);
    assert_eq!(AudacityVersion::Aup4.user_version(), 0x0400_0000);
    assert_eq!(AudacityFormat::APPLICATION_ID, 0x4155_4459);
    assert_eq!(AudacityVersion::from_raw("aup4"), Some(AudacityVersion::Aup4));
    assert_eq!(ExportNaming::project_file("AC/DC", AudacityVersion::Aup3.file_extension()), "AC DC.aup3");
}

#[test]
fn the_soundcraft_session_has_the_tracks_the_tempo_and_the_markers() {
    let sources = [
        SoundCraftSource { file: "Vocals.wav".to_owned(), channels: 2, frames: 44_100 },
        SoundCraftSource { file: "Bass.wav".to_owned(), channels: 2, frames: 44_100 },
    ];
    let session: serde_json::Value = serde_json::from_str(&SoundCraftSession::json(&project(), &sources)).unwrap();
    assert_eq!(session["format_version"], 1);
    assert_eq!(session["sample_rate"], 44_100);
    assert_eq!(session["tempo"]["tempos"][0]["bpm"], 104.0);
    let tracks = session["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0]["name"], "Vocals");
    assert_eq!(tracks[0]["color"], serde_json::json!([255, 45, 85]));
    // Volume 0.5 is a gain of 0.25: -12 dB.
    assert!((tracks[0]["mixer"]["volume_db"].as_f64().unwrap() + 12.04).abs() < 0.01);
    assert_eq!(tracks[0]["mixer"]["pan"], serde_json::json!([-1.0, 0.0]));
    assert_eq!(tracks[1]["mixer"]["mute"], true);
    let clip = &tracks[0]["playlists"][0]["clips"][0];
    assert_eq!(clip["length"], 44_100);
    let source = clip["content"]["Audio"]["source"].clone();
    let sources = session["sources"].as_array().unwrap();
    assert_eq!(sources[0]["id"], source);
    assert_eq!(sources[0]["path"], "Audio Files/Vocals.wav");
    let markers = session["markers"].as_array().unwrap();
    assert_eq!(markers.len(), 2);
    assert_eq!((markers[0]["name"].as_str(), markers[0]["ruler"].as_u64()), (Some("You got a fast car"), Some(1)));
    assert_eq!((markers[0]["start"].as_u64(), markers[0]["number"].as_u64()), (Some(44_100), Some(1)));
    assert_eq!((markers[1]["name"].as_str(), markers[1]["ruler"].as_u64()), (Some("C"), Some(2)));
    // Every id is different, and the next one is past them all.
    let mut ids: Vec<u64> = tracks.iter().chain(sources).chain(markers).map(|v| v["id"].as_u64().unwrap()).collect();
    ids.extend(tracks.iter().map(|track| track["playlists"][0]["clips"][0]["id"].as_u64().unwrap()));
    let count = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), count);
    assert_eq!(session["next_id"].as_u64(), Some(*ids.last().unwrap() + 1));
}

#[test]
fn stereo_pan_moves_the_far_side() {
    assert_eq!(SoundCraftSession::stereo_pan(0.0), [-1.0, 1.0]);
    assert_eq!(SoundCraftSession::stereo_pan(1.0), [1.0, 1.0]);
    assert_eq!(SoundCraftSession::stereo_pan(-0.5), [-1.0, 0.0]);
    assert_eq!(SoundCraftSession::stereo_pan(f64::NAN), [-1.0, 1.0]);
}

#[test]
fn labels_from_chords_and_lyrics() {
    let spans = vec![ChordSpan::new(0.0, 1.0, "D:maj"), ChordSpan::new(1.0, 2.0, "N")];
    // A capo on 2 shows D as a C shape; no chord gets no label.
    let chords = DawProject::chord_labels(&spans, 2);
    assert_eq!(chords, [DawLabel { start: 0.0, end: 1.0, title: "C".to_owned() }]);
    let lines = vec![
        LyricLine::new(1.0, 2.0, vec![LyricWord::new("Hello", 1.0, 1.5), LyricWord::new("there", 1.5, 2.0)]),
        LyricLine::new(3.0, 4.0, vec![]),
    ];
    assert_eq!(DawProject::lyric_labels(&lines), [DawLabel { start: 1.0, end: 2.0, title: "Hello there".to_owned() }]);
}

/// The project the two apps' fixtures are made from: the Swift app writes the same bytes and JSON.
fn fixture_project() -> (DawProject, Vec<Vec<AudacityChannel>>, Vec<SoundCraftSource>) {
    let channel = |blocks: Vec<(i64, usize)>| AudacityChannel { blocks };
    let channels = vec![
        vec![channel(vec![(1, 262_144), (3, 1_000)]), channel(vec![(2, 262_144), (4, 1_000)])],
        vec![channel(vec![(5, 4_410)]), channel(vec![(6, 4_410)])],
    ];
    let sources = vec![
        SoundCraftSource { file: "Vocals.wav".to_owned(), channels: 2, frames: 263_144 },
        SoundCraftSource { file: "Bass.wav".to_owned(), channels: 2, frames: 4_410 },
    ];
    (project(), channels, sources)
}

fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

/// Compares with a fixture, or writes it with `SEPARATRON_WRITE_FIXTURES=1`. The Swift app's tests read
/// copies of these files (`Tests/SeparatronKitTests/Fixtures/`).
fn check_fixture(name: &str, bytes: &[u8]) {
    let path = fixture(name);
    if std::env::var_os("SEPARATRON_WRITE_FIXTURES").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
    }
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "{name} changed: write it again and copy it to the Swift app");
}

#[test]
fn the_documents_match_the_fixtures_shared_with_the_swift_app() {
    let (project, channels, sources) = fixture_project();
    for version in AudacityVersion::ALL {
        let (dict, doc) = AudacityDocument::build(&project, &channels, version);
        check_fixture(&format!("audacity-{}.bin", version.file_extension()), &[dict, doc].concat());
    }
    check_fixture("soundcraft.scraft", SoundCraftSession::json(&project, &sources).as_bytes());
    let block: Vec<f32> = (0..70_000).map(|i| ((i * 37 % 1_000) as f32 / 500.0) - 1.0).collect();
    let block = AudacityBlock::new(&block);
    let summary = [block.min.to_le_bytes(), block.max.to_le_bytes(), block.rms.to_le_bytes()].concat();
    check_fixture("audacity-block-summaries.bin", &[summary, block.summary256, block.summary64k].concat());
}
