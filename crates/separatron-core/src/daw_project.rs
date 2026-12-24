//! A song's tracks as a project another audio app opens: Audacity (`.aup3`, `.aup4`) or SoundCraft
//! (`.scraft`). The documents and the audio blocks' summaries are made here; the audio crate reads
//! the tracks and writes the files. The same as the Swift app's `DAWProject.swift`.
//!
//! Neither format has a published specification. The Audacity project is a SQLite database: the
//! project as a binary XML document (names in a dictionary, values in their own types), and the
//! audio in blocks of up to 262 144 float samples, each with its summaries for the waveform.
//! Audacity 4 opens `.aup3` too, converting it; Audacity 3 doesn't open `.aup4`. A SoundCraft
//! session is a JSON document with its audio in `Audio Files/` beside it; we write version 1,
//! which every SoundCraft reads.

use crate::chords::{ChordRules, ChordSpan};
use crate::lyrics::LyricLine;
use crate::stem_kind::StemKind;
use serde_json::{Value, json};

/// A track of the project: one stem, as it is set in the mixer.
#[derive(Debug, Clone, PartialEq)]
pub struct DawTrack {
    pub name: String,
    pub kind: StemKind,
    /// The mixer's volume, 0...1 (its slider, not yet squared).
    pub volume: f64,
    /// -1 (left) ... 1 (right)
    pub pan: f64,
    pub muted: bool,
}

impl DawTrack {
    /// The track's gain, 0...1, as the mixer plays it when on.
    pub fn gain(&self) -> f64 {
        crate::mix_rules::MixRules::gain(self.volume, false)
    }

    /// The gain in decibels, -144 for silence (SoundCraft's lowest).
    pub fn gain_db(&self) -> f64 {
        let gain = self.gain();
        if gain <= 0.0 { -144.0 } else { (20.0 * gain.log10()).clamp(-144.0, 12.0) }
    }
}

/// A label on the timeline: a chord, or a line of the lyrics.
#[derive(Debug, Clone, PartialEq)]
pub struct DawLabel {
    pub start: f64,
    pub end: f64,
    pub title: String,
}

/// What goes in the project besides the audio.
#[derive(Debug, Clone, PartialEq)]
pub struct DawProject {
    pub title: String,
    pub sample_rate: u32,
    /// The song's tempo, when known.
    pub bpm: Option<f64>,
    pub tracks: Vec<DawTrack>,
    /// The chords as the app shows them (as shapes with a capo), in time order.
    pub chords: Vec<DawLabel>,
    /// The lines of the lyrics, in time order.
    pub lyrics: Vec<DawLabel>,
    /// The names of the chords' and the lyrics' label tracks, in the person's language.
    pub label_tracks: [String; 2],
}

impl DawProject {
    /// The chord labels: one per chord, named as the app shows it with the song's capo.
    pub fn chord_labels(spans: &[ChordSpan], capo: i32) -> Vec<DawLabel> {
        ChordRules::shapes(spans, capo)
            .iter()
            .filter_map(|span| {
                span.name().map(|name| DawLabel { start: span.start, end: span.end.max(span.start), title: name })
            })
            .collect()
    }

    /// The lyric labels: one per line that has words.
    pub fn lyric_labels(lines: &[LyricLine]) -> Vec<DawLabel> {
        lines
            .iter()
            .filter_map(|line| {
                let text = line.text();
                let text = text.trim();
                (!text.is_empty()).then(|| DawLabel {
                    start: line.start,
                    end: line.end.max(line.start),
                    title: text.to_owned(),
                })
            })
            .collect()
    }
}

/// The color of a track kind in the projects, the same as its waveform in the app.
pub fn track_color(kind: StemKind) -> [u8; 3] {
    use StemKind::*;
    match kind {
        Vocals | LeadVocals => [255, 45, 85],
        BackingVocals => [175, 82, 222],
        Instrumental => [0, 122, 255],
        Drums | Kick | Snare | Toms => [255, 149, 0],
        Hihat | Ride | Crash => [255, 204, 0],
        Bass => [88, 86, 214],
        Guitar | AcousticGuitar => [52, 199, 89],
        ElectricGuitar => [0, 199, 190],
        Piano => [48, 176, 199],
        OtherGuitar | Other => [142, 142, 147],
    }
}

// MARK: - Audacity

/// The Audacity project versions people choose from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudacityVersion {
    /// `.aup3`: opened by Audacity 3 and 4 (which converts it).
    Aup3,
    /// `.aup4`: Audacity 4's own, which Audacity 3 doesn't open.
    Aup4,
}

impl AudacityVersion {
    pub const ALL: [AudacityVersion; 2] = [AudacityVersion::Aup3, AudacityVersion::Aup4];

    pub fn display_name(self) -> &'static str {
        match self {
            AudacityVersion::Aup3 => "Audacity 3 and 4 (.aup3)",
            AudacityVersion::Aup4 => "Audacity 4 (.aup4)",
        }
    }

    pub fn file_extension(self) -> &'static str {
        match self {
            AudacityVersion::Aup3 => "aup3",
            AudacityVersion::Aup4 => "aup4",
        }
    }

    /// `PRAGMA user_version`: the oldest Audacity that reads the file, packed as four bytes. Audacity
    /// refuses a newer one, and updates an older one when it opens it.
    pub fn user_version(self) -> u32 {
        match self {
            AudacityVersion::Aup3 => 3 << 24,
            AudacityVersion::Aup4 => 4 << 24,
        }
    }

    pub fn from_raw(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|version| version.file_extension() == raw)
    }
}

/// The Audacity project file's layout.
pub struct AudacityFormat;

impl AudacityFormat {
    /// `PRAGMA application_id`: "AUDY".
    pub const APPLICATION_ID: i32 = i32::from_be_bytes(*b"AUDY");
    /// Float samples, the format of every block.
    pub const FLOAT_SAMPLES: i64 = 0x0004_000F;
    /// The most samples in a block of floats (1 MB).
    pub const MAX_BLOCK_SAMPLES: usize = 262_144;

    /// The tables, as Audacity makes them.
    pub const SCHEMA: &'static str = "\
        CREATE TABLE IF NOT EXISTS project (id INTEGER PRIMARY KEY, dict BLOB, doc BLOB);\
        CREATE TABLE IF NOT EXISTS autosave (id INTEGER PRIMARY KEY, dict BLOB, doc BLOB);\
        CREATE TABLE IF NOT EXISTS sampleblocks (blockid INTEGER PRIMARY KEY AUTOINCREMENT, sampleformat INTEGER, \
        summin REAL, summax REAL, sumrms REAL, summary256 BLOB, summary64k BLOB, samples BLOB);";
}

/// One block of samples with what Audacity keeps to draw it quickly: min, max and RMS for every 256
/// samples and every 65 536 samples, and for the whole block.
#[derive(Debug, Clone, PartialEq)]
pub struct AudacityBlock {
    pub min: f32,
    pub max: f32,
    pub rms: f32,
    /// Little-endian floats, (min, max, rms) per 256 samples, padded to 256 of them per 64k.
    pub summary256: Vec<u8>,
    /// Little-endian floats, (min, max, rms) per 65 536 samples.
    pub summary64k: Vec<u8>,
    /// The samples, little-endian floats.
    pub samples: Vec<u8>,
}

impl AudacityBlock {
    pub fn new(samples: &[f32]) -> Self {
        let count = samples.len();
        if count == 0 {
            return Self {
                min: 0.0,
                max: 0.0,
                rms: 0.0,
                summary256: Vec::new(),
                summary64k: Vec::new(),
                samples: Vec::new(),
            };
        }
        let frames64k = count.div_ceil(65_536);
        let frames256 = frames64k * 256;
        let used256 = count.div_ceil(256);

        let mut summary256 = Vec::with_capacity(frames256 * 3);
        let mut total_squares = 0.0_f64;
        for chunk in samples.chunks(256) {
            let (mut min, mut max, mut squares) = (chunk[0], chunk[0], 0.0_f32);
            for &sample in chunk {
                min = min.min(sample);
                max = max.max(sample);
                squares += sample * sample;
            }
            total_squares += f64::from(squares);
            summary256.extend([min, max, (squares / chunk.len() as f32).sqrt()]);
        }
        // Frames past the samples count for nothing: a min above every sample, a max below.
        for _ in used256..frames256 {
            summary256.extend([f32::MAX, -f32::MAX, 0.0]);
        }

        // The last 64k frame's RMS is over the 256-frames it holds, the last one counted in part.
        let partial = if count.is_multiple_of(256) { 0.0 } else { 1.0 - (count % 256) as f64 / 256.0 };
        let used_in_last = (used256 - (frames64k - 1) * 256) as f64;
        let mut summary64k = Vec::with_capacity(frames64k * 3);
        for frame in summary256.chunks(256 * 3).take(frames64k).enumerate() {
            let (index, values) = frame;
            let (mut min, mut max, mut squares) = (f32::MAX, -f32::MAX, 0.0_f32);
            for triple in values.chunks(3) {
                min = min.min(triple[0]);
                max = max.max(triple[1]);
                squares += triple[2] * triple[2];
            }
            let count = if index + 1 < frames64k { 256.0 } else { used_in_last - partial };
            summary64k.extend([min, max, (f64::from(squares) / count).sqrt() as f32]);
        }

        let min = summary64k.chunks(3).map(|triple| triple[0]).fold(f32::MAX, f32::min);
        let max = summary64k.chunks(3).map(|triple| triple[1]).fold(-f32::MAX, f32::max);
        let rms = if count == 0 { 0.0 } else { (total_squares / count as f64).sqrt() as f32 };
        Self {
            min: if count == 0 { 0.0 } else { min },
            max: if count == 0 { 0.0 } else { max },
            rms,
            summary256: floats(&summary256),
            summary64k: floats(&summary64k),
            samples: floats(samples),
        }
    }
}

fn floats(values: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 4);
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

/// Audacity's binary XML: a dictionary of the names, then the document, names by number.
#[derive(Debug, Default)]
pub struct BinaryXml {
    names: std::collections::HashMap<String, u16>,
    dict: Vec<u8>,
    doc: Vec<u8>,
}

mod field {
    pub const CHAR_SIZE: u8 = 0;
    pub const START_TAG: u8 = 1;
    pub const END_TAG: u8 = 2;
    pub const STRING: u8 = 3;
    pub const INT: u8 = 4;
    pub const BOOL: u8 = 5;
    pub const LONG: u8 = 6;
    pub const LONG_LONG: u8 = 7;
    pub const SIZE_T: u8 = 8;
    pub const DOUBLE: u8 = 10;
    pub const RAW: u8 = 12;
    pub const NAME: u8 = 15;
}

impl BinaryXml {
    pub fn new() -> Self {
        // Strings are UTF-8: one byte per character unit.
        Self { names: std::collections::HashMap::new(), dict: vec![field::CHAR_SIZE, 1], doc: Vec::new() }
    }

    fn name(&mut self, name: &str) {
        let id = match self.names.get(name) {
            Some(&id) => id,
            None => {
                let id = u16::try_from(self.names.len()).unwrap_or(u16::MAX);
                self.names.insert(name.to_owned(), id);
                self.dict.push(field::NAME);
                self.dict.extend(id.to_le_bytes());
                self.dict.extend((u16::try_from(name.len()).unwrap_or(u16::MAX)).to_le_bytes());
                self.dict.extend(name.as_bytes());
                id
            }
        };
        self.doc.extend(id.to_le_bytes());
    }

    pub fn raw(&mut self, text: &str) {
        self.doc.push(field::RAW);
        self.doc.extend((text.len() as i32).to_le_bytes());
        self.doc.extend(text.as_bytes());
    }

    pub fn start(&mut self, tag: &str) {
        self.doc.push(field::START_TAG);
        self.name(tag);
    }

    pub fn end(&mut self, tag: &str) {
        self.doc.push(field::END_TAG);
        self.name(tag);
    }

    pub fn string(&mut self, name: &str, value: &str) {
        self.doc.push(field::STRING);
        self.name(name);
        let clean: String = value
            .chars()
            .filter(|&c| !matches!(c, '\u{0000}'..='\u{0008}' | '\u{000B}' | '\u{000C}' | '\u{000E}'..='\u{001F}' | '\u{FFFE}' | '\u{FFFF}'))
            .collect();
        self.doc.extend((i32::try_from(clean.len()).unwrap_or(i32::MAX)).to_le_bytes());
        self.doc.extend(clean.as_bytes());
    }

    pub fn int(&mut self, name: &str, value: i32) {
        self.doc.push(field::INT);
        self.name(name);
        self.doc.extend(value.to_le_bytes());
    }

    pub fn bool(&mut self, name: &str, value: bool) {
        self.doc.push(field::BOOL);
        self.name(name);
        self.doc.push(u8::from(value));
    }

    pub fn long(&mut self, name: &str, value: i32) {
        self.doc.push(field::LONG);
        self.name(name);
        self.doc.extend(value.to_le_bytes());
    }

    pub fn long_long(&mut self, name: &str, value: i64) {
        self.doc.push(field::LONG_LONG);
        self.name(name);
        self.doc.extend(value.to_le_bytes());
    }

    pub fn size(&mut self, name: &str, value: u32) {
        self.doc.push(field::SIZE_T);
        self.name(name);
        self.doc.extend(value.to_le_bytes());
    }

    /// A double; `digits` is how many to show in text, -1 for all.
    pub fn double(&mut self, name: &str, value: f64, digits: i32) {
        self.doc.push(field::DOUBLE);
        self.name(name);
        self.doc.extend(value.to_le_bytes());
        self.doc.extend(digits.to_le_bytes());
    }

    /// The `dict` and `doc` columns of the project table.
    pub fn finish(self) -> (Vec<u8>, Vec<u8>) {
        (self.dict, self.doc)
    }
}

/// The audio of one channel of a track: its blocks' ids and lengths, in order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AudacityChannel {
    pub blocks: Vec<(i64, usize)>,
}

impl AudacityChannel {
    pub fn samples(&self) -> usize {
        self.blocks.iter().map(|(_, length)| length).sum()
    }
}

/// The project document of an Audacity project.
pub struct AudacityDocument;

impl AudacityDocument {
    /// The document for `project`, its tracks' channels in `channels` (one or two per track), with a
    /// label track for the chords and one for the lyrics when there are any.
    pub fn build(
        project: &DawProject,
        channels: &[Vec<AudacityChannel>],
        version: AudacityVersion,
    ) -> (Vec<u8>, Vec<u8>) {
        let mut xml = BinaryXml::new();
        for raw in [
            "<?xml ",
            "version=\"1.0\" ",
            "standalone=\"no\" ",
            "?>\n",
            "<!DOCTYPE ",
            "project ",
            "PUBLIC ",
            "\"-//audacityproject-1.3.0//DTD//EN\" ",
            "\"http://audacity.sourceforge.net/xml/audacityproject-1.3.0.dtd\" ",
            ">\n",
        ] {
            xml.raw(raw);
        }
        let rate = f64::from(project.sample_rate);
        xml.start("project");
        xml.string("xmlns", "http://audacity.sourceforge.net/xml/");
        xml.string("version", "1.3.0");
        xml.string("audacityversion", "3.0.0");
        xml.double("rate", rate, -1);
        if let Some(bpm) = project.bpm.filter(|bpm| bpm.is_finite() && *bpm > 0.0) {
            xml.double("time_signature_tempo", bpm, -1);
            xml.int("time_signature_upper", 4);
            xml.int("time_signature_lower", 4);
        }
        xml.start("tags");
        xml.end("tags");

        for (track, channels) in project.tracks.iter().zip(channels) {
            let stereo = channels.len() == 2;
            for (index, channel) in channels.iter().enumerate() {
                xml.start("wavetrack");
                xml.string("name", &track.name);
                xml.bool("isSelected", false);
                // 0 left, 1 right, 2 mono; the left channel of a stereo pair is linked to the right.
                xml.int("channel", if stereo { index as i32 } else { 2 });
                xml.int("linked", i32::from(stereo && index == 0));
                xml.bool("mute", track.muted);
                xml.bool("solo", false);
                if version == AudacityVersion::Aup4 {
                    let [r, g, b] = track_color(track.kind);
                    xml.string("color", &format!("#{r:02X}{g:02X}{b:02X}"));
                }
                xml.double("rate", rate, -1);
                xml.double("gain", track.gain(), -1);
                xml.double("pan", track.pan.clamp(-1.0, 1.0), -1);
                xml.long("sampleformat", AudacityFormat::FLOAT_SAMPLES as i32);

                xml.start("waveclip");
                xml.double("offset", 0.0, 8);
                xml.string("name", &track.name);
                xml.start("sequence");
                xml.size("maxsamples", AudacityFormat::MAX_BLOCK_SAMPLES as u32);
                xml.size("sampleformat", AudacityFormat::FLOAT_SAMPLES as u32);
                xml.long_long("numsamples", channel.samples() as i64);
                let mut start = 0_i64;
                for (block, length) in &channel.blocks {
                    xml.start("waveblock");
                    xml.long_long("start", start);
                    xml.long_long("blockid", *block);
                    xml.end("waveblock");
                    start += *length as i64;
                }
                xml.end("sequence");
                xml.start("envelope");
                xml.size("numpoints", 0);
                xml.end("envelope");
                xml.end("waveclip");
                xml.end("wavetrack");
            }
        }

        let [chords, lyrics] = &project.label_tracks;
        for (name, labels) in [(chords, &project.chords), (lyrics, &project.lyrics)] {
            if labels.is_empty() {
                continue;
            }
            xml.start("labeltrack");
            xml.string("name", name);
            xml.bool("isSelected", false);
            xml.int("numlabels", labels.len() as i32);
            for label in labels {
                xml.start("label");
                xml.double("t", label.start, 8);
                xml.double("t1", label.end, 8);
                xml.string("title", &label.title);
                xml.end("label");
            }
            xml.end("labeltrack");
        }
        xml.end("project");
        xml.finish()
    }
}

// MARK: - SoundCraft

/// A track's audio file in a SoundCraft session.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundCraftSource {
    /// The file's name in `Audio Files/`.
    pub file: String,
    pub channels: u16,
    pub frames: u64,
}

/// A SoundCraft session document, version 1.
pub struct SoundCraftSession;

impl SoundCraftSession {
    pub const EXTENSION: &'static str = "scraft";
    pub const AUDIO_FOLDER: &'static str = "Audio Files";
    pub const FORMAT_VERSION: u32 = 1;

    /// The two panners of a stereo track for a balance, -1...1: the far one moves toward the near one.
    pub fn stereo_pan(pan: f64) -> [f64; 2] {
        let pan = if pan.is_finite() { pan.clamp(-1.0, 1.0) } else { 0.0 };
        if pan >= 0.0 { [-1.0 + 2.0 * pan, 1.0] } else { [-1.0, 1.0 + 2.0 * pan] }
    }

    /// The session's JSON: one track per source, then markers for the lyrics (first ruler) and the
    /// chords (second ruler).
    pub fn json(project: &DawProject, sources: &[SoundCraftSource]) -> String {
        let rate = u64::from(project.sample_rate);
        let samples = |seconds: f64| (seconds.max(0.0) * rate as f64).round() as u64;
        let mut next_id = 1_u64;
        let mut alloc = || {
            let id = next_id;
            next_id += 1;
            id
        };

        let mut source_values = Vec::new();
        let mut track_values = Vec::new();
        for (track, source) in project.tracks.iter().zip(sources) {
            let source_id = alloc();
            source_values.push(json!({
                "id": source_id,
                "name": track.name,
                "path": format!("{}/{}", Self::AUDIO_FOLDER, source.file),
                "channels": source.channels,
                "frames": source.frames,
                "sample_rate": project.sample_rate,
                "format": "Wav",
                "time_reference": 0,
                "unsaved": false
            }));
            let track_id = alloc();
            let clip_id = alloc();
            let fade = json!({ "len": 0, "shape": "EqualPower", "curvature": 0.0 });
            let stereo = source.channels == 2;
            let pan: Vec<f64> =
                if stereo { Self::stereo_pan(track.pan).to_vec() } else { vec![track.pan.clamp(-1.0, 1.0)] };
            track_values.push(json!({
                "id": track_id,
                "name": track.name,
                "kind": "Audio",
                "format": if stereo { "Stereo" } else { "Mono" },
                "color": track_color(track.kind),
                "height": "Medium",
                "playlists": [{
                    "name": track.name,
                    "clips": [{
                        "id": clip_id,
                        "name": track.name,
                        "start": 0,
                        "length": source.frames.max(1),
                        "content": { "Audio": { "source": source_id, "offset": 0 } },
                        "gain_db": 0.0,
                        "gain_env": [],
                        "fade_in": fade,
                        "fade_out": fade,
                        "muted": false,
                        "edit_locked": false,
                        "time_locked": false,
                        "rating": 0,
                        "sync_point": 0,
                        "color": null,
                        "auto_name": null,
                        "stretch": 1.0,
                        "group": null,
                        "loop_id": null
                    }]
                }],
                "active_playlist": 0,
                "mixer": {
                    "volume_db": track.gain_db(),
                    "pan": pan,
                    "mute": track.muted,
                    "solo": false,
                    "solo_safe": false,
                    "phase_invert": false,
                    "input": "None",
                    "output": "Main",
                    "inserts": vec![Value::Null; 10],
                    "sends": vec![Value::Null; 10],
                    "automation_mode": "Read",
                    "trim_db": 0.0,
                    "vca": null,
                    "surround": null
                },
                "automation": [],
                "view": "waveform",
                "hidden": false,
                "inactive": false,
                "frozen": false,
                "comments": "",
                "folder": null,
                "folder_open": true,
                "instrument": null,
                "ticks_timebase": false,
                "elastic": null,
                "pinned": false
            }));
        }

        let mut markers = Vec::new();
        let mut number = 0_u32;
        for (ruler, labels) in [(1, &project.lyrics), (2, &project.chords)] {
            for label in labels {
                number += 1;
                markers.push(json!({
                    "id": alloc(),
                    "number": number,
                    "name": label.title,
                    "kind": "Marker",
                    "start": samples(label.start),
                    "end": samples(label.start),
                    "comments": "",
                    "color": null,
                    "ruler": ruler,
                    "track": null
                }));
            }
        }

        let bpm = project.bpm.filter(|bpm| bpm.is_finite() && (20.0..=999.0).contains(bpm)).unwrap_or(120.0);
        let session = json!({
            "format_version": Self::FORMAT_VERSION,
            "name": project.title,
            "sample_rate": project.sample_rate,
            "bit_depth": "Float32",
            "frame_rate": "Fps30",
            "timecode_start": 0,
            "tempo": {
                "tempos": [{ "tick": 0, "bpm": bpm }],
                "meters": [{ "tick": 0, "numerator": 4, "denominator": 4 }],
                "first_bar": 1
            },
            "key_signatures": [],
            "tracks": track_values,
            "sources": source_values,
            "videos": [],
            "busses": [],
            "outputs": [{ "name": "Out 1-2", "first_channel": 0, "format": "Stereo" }],
            "markers": markers,
            "groups": [],
            "auto_names": {},
            "edit": Self::edit_state(rate),
            "next_id": next_id,
            "comments": "",
            "midi_originals": {}
        });
        serde_json::to_string_pretty(&session).unwrap_or_default()
    }

    /// The Edit window as a new SoundCraft session opens it.
    fn edit_state(rate: u64) -> Value {
        json!({
            "tool": "Smart",
            "edit_mode": "Slip",
            "selection": { "start": 0, "end": 0 },
            "selected_tracks": [],
            "selected_clips": [],
            "selected_sources": [],
            "playhead": 0,
            "grid": { "Note": { "value": "Sixteenth", "dotted": false, "triplet": false } },
            "nudge": { "Seconds": 1.0 },
            "grid_follow_main": false,
            "nudge_follow_main": false,
            "grid_clips_markers": false,
            "grid_lines": true,
            "main_counter": "MinSecs",
            "sub_counter": "Samples",
            "zoom": {
                "samples_per_px": 1024.0,
                "scroll": 0,
                "waveform_zoom": 1.0,
                "presets": [64.0, 256.0, 1024.0, 4096.0, 16384.0]
            },
            "zoom_toggle": null,
            "rulers": ["bars_beats", "min_secs", "tempo", "meter", "markers"],
            "link_timeline_edit": true,
            "link_track_edit": false,
            "insertion_follows_playback": false,
            "loop_playback": false,
            "pre_post_roll": false,
            "pre_roll": rate * 2,
            "post_roll": rate * 2,
            "tab_to_transient": false,
            "automation_follows_edit": true,
            "markers_follow_edit": false,
            "layered_editing": false,
            "mirrored_midi": false,
            "click": false,
            "countoff": false,
            "countoff_bars": 2,
            "midi_merge": false,
            "record_mode": "normal",
            "loop_record": false,
            "quickpunch": false,
            "scrolling": "page",
            "solo_mode": "sip",
            "pre_fader_metering": false,
            "delay_compensation": true,
            "keyboard_focus": "commands",
            "timeline_selection": { "start": 0, "end": 0 },
            "flags": [
                "view.clip.gain_line",
                "view.clip.name",
                "view.clip.overlap_shadows",
                "view.marker.ruler_lines",
                "waveform.peak"
            ],
            "values": {}
        })
    }
}
