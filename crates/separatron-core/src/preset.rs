use crate::stem_kind::StemKind;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One model run: it reads the mix (input `None`) or a track made by an
/// earlier step, and writes the listed tracks.
#[derive(Debug, Clone, PartialEq)]
pub struct SeparationStep {
    pub input: Option<StemKind>,
    /// File name of the model for audio-separator.
    pub model: &'static str,
    /// Model stem name, lowercased, to the track it becomes. Stems not
    /// listed are dropped (like the vocals HTDemucs finds in an instrumental).
    pub model_stems: BTreeMap<&'static str, StemKind>,
    /// What the step does, for the progress label.
    pub label: &'static str,
}

impl SeparationStep {
    pub fn outputs(&self) -> Vec<StemKind> {
        let set: BTreeSet<StemKind> = self.model_stems.values().copied().collect();
        set.into_iter().collect() // `StemKind`'s order is the mixer order.
    }
}

/// How hard to work on a song: more steps give more tracks and take longer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SeparationPreset {
    Fast,
    Standard,
    Maximum,
}

impl SeparationPreset {
    pub const ALL: [SeparationPreset; 3] =
        [SeparationPreset::Fast, SeparationPreset::Standard, SeparationPreset::Maximum];

    pub const ROFORMER_VOCALS: &'static str = "model_bs_roformer_ep_317_sdr_12.9755.ckpt";
    pub const KARAOKE: &'static str = "mel_band_roformer_karaoke_aufr33_viperx_sdr_10.1956.ckpt";
    pub const DEMUCS6: &'static str = "htdemucs_6s.yaml";
    pub const DRUM_SEP: &'static str = "MDX23C-DrumSep-aufr33-jarredou.ckpt";

    pub fn raw_value(self) -> &'static str {
        match self {
            SeparationPreset::Fast => "fast",
            SeparationPreset::Standard => "standard",
            SeparationPreset::Maximum => "maximum",
        }
    }

    /// The preset saved as `raw_value`, as the Swift app's `SeparationPreset(rawValue:)`.
    pub fn from_raw(raw: &str) -> Option<SeparationPreset> {
        Self::ALL.into_iter().find(|preset| preset.raw_value() == raw)
    }

    pub fn display_name(self) -> &'static str {
        match self {
            SeparationPreset::Fast => "Fast",
            SeparationPreset::Standard => "Standard",
            SeparationPreset::Maximum => "Maximum",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            SeparationPreset::Fast => "6 tracks with HTDemucs. Under a minute.",
            SeparationPreset::Standard => "6 tracks, with better vocals from RoFormer.",
            SeparationPreset::Maximum => "12 tracks: lead vocals, backing vocals, and drums in detail.",
        }
    }

    pub fn steps(self) -> Vec<SeparationStep> {
        use StemKind::*;
        let vocals = SeparationStep {
            input: None,
            model: Self::ROFORMER_VOCALS,
            model_stems: BTreeMap::from([("vocals", Vocals), ("instrumental", Instrumental)]),
            label: "vocals and instrumental",
        };
        let instruments =
            BTreeMap::from([("drums", Drums), ("bass", Bass), ("guitar", Guitar), ("piano", Piano), ("other", Other)]);
        let instruments_step = SeparationStep {
            input: Some(Instrumental),
            model: Self::DEMUCS6,
            model_stems: instruments.clone(),
            label: "instruments",
        };
        match self {
            SeparationPreset::Fast => {
                let mut all = instruments;
                all.insert("vocals", Vocals);
                vec![SeparationStep { input: None, model: Self::DEMUCS6, model_stems: all, label: "6 tracks" }]
            }
            SeparationPreset::Standard => vec![vocals, instruments_step],
            SeparationPreset::Maximum => vec![
                vocals,
                SeparationStep {
                    input: Some(Vocals),
                    model: Self::KARAOKE,
                    model_stems: BTreeMap::from([("vocals", LeadVocals), ("instrumental", BackingVocals)]),
                    label: "lead and backing vocals",
                },
                instruments_step,
                SeparationStep {
                    input: Some(Drums),
                    model: Self::DRUM_SEP,
                    model_stems: BTreeMap::from([
                        ("kick", Kick),
                        ("snare", Snare),
                        ("toms", Toms),
                        ("hh", Hihat),
                        ("ride", Ride),
                        ("crash", Crash),
                    ]),
                    label: "drums in detail",
                },
            ],
        }
    }

    /// The tracks shown in the mixer: every output that no later step splits again.
    pub fn final_stems(self) -> Vec<StemKind> {
        let steps = self.steps();
        let split: BTreeSet<StemKind> = steps.iter().filter_map(|step| step.input).collect();
        let mut stems: Vec<StemKind> =
            steps.iter().flat_map(SeparationStep::outputs).filter(|kind| !split.contains(kind)).collect();
        stems.sort_by_key(|kind| kind.sort_index());
        stems
    }

    /// The model files the preset needs, in the order of the steps.
    pub fn model_files(self) -> Vec<&'static str> {
        let mut seen: Vec<&'static str> = Vec::new();
        for step in self.steps() {
            if !seen.contains(&step.model) {
                seen.push(step.model);
            }
        }
        seen
    }

    /// Approximate download size of a model, in bytes.
    pub fn model_size(model: &str) -> i64 {
        match model {
            Self::ROFORMER_VOCALS => 640_000_000,
            Self::KARAOKE => 913_000_000,
            Self::DEMUCS6 => 55_000_000,
            Self::DRUM_SEP => 438_000_000,
            _ => 0,
        }
    }

    /// Bytes still to download before the first separation, given the model files on disk.
    pub fn download_size(self, present: &BTreeSet<String>) -> i64 {
        self.model_files().into_iter().filter(|model| !present.contains(*model)).map(Self::model_size).sum()
    }
}

/// Where a song is in the separation process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SeparationState {
    NotSeparated,
    Queued,
    Separating,
    Separated,
    Failed,
}

impl SeparationState {
    pub const ALL: [SeparationState; 5] = [
        SeparationState::NotSeparated,
        SeparationState::Queued,
        SeparationState::Separating,
        SeparationState::Separated,
        SeparationState::Failed,
    ];

    /// The name saved in the library, as the Swift app's `rawValue`.
    pub fn raw_value(self) -> &'static str {
        match self {
            SeparationState::NotSeparated => "notSeparated",
            SeparationState::Queued => "queued",
            SeparationState::Separating => "separating",
            SeparationState::Separated => "separated",
            SeparationState::Failed => "failed",
        }
    }

    /// The state saved as `raw_value`. An unknown name gives None (the app reads it as not separated).
    pub fn from_raw(raw: &str) -> Option<SeparationState> {
        Self::ALL.into_iter().find(|state| state.raw_value() == raw)
    }

    pub fn display_name(self) -> &'static str {
        match self {
            SeparationState::NotSeparated => "Not Separated",
            SeparationState::Queued => "Waiting",
            SeparationState::Separating => "Separating…",
            SeparationState::Separated => "Separated",
            SeparationState::Failed => "Failed",
        }
    }
}
