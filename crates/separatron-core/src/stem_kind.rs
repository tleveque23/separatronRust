use serde::{Deserialize, Serialize};

/// Every kind of track the separation models can produce.
/// The variant order is the order of the tracks in the mixer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StemKind {
    Vocals,
    LeadVocals,
    BackingVocals,
    Instrumental,
    Drums,
    Kick,
    Snare,
    Toms,
    Hihat,
    Ride,
    Crash,
    Bass,
    Guitar,
    Piano,
    Other,
}

impl StemKind {
    pub const ALL: [StemKind; 15] = [
        StemKind::Vocals,
        StemKind::LeadVocals,
        StemKind::BackingVocals,
        StemKind::Instrumental,
        StemKind::Drums,
        StemKind::Kick,
        StemKind::Snare,
        StemKind::Toms,
        StemKind::Hihat,
        StemKind::Ride,
        StemKind::Crash,
        StemKind::Bass,
        StemKind::Guitar,
        StemKind::Piano,
        StemKind::Other,
    ];

    /// The name in files and in the worker protocol: "leadVocals", "hihat".
    pub fn raw_value(self) -> &'static str {
        match self {
            StemKind::Vocals => "vocals",
            StemKind::LeadVocals => "leadVocals",
            StemKind::BackingVocals => "backingVocals",
            StemKind::Instrumental => "instrumental",
            StemKind::Drums => "drums",
            StemKind::Kick => "kick",
            StemKind::Snare => "snare",
            StemKind::Toms => "toms",
            StemKind::Hihat => "hihat",
            StemKind::Ride => "ride",
            StemKind::Crash => "crash",
            StemKind::Bass => "bass",
            StemKind::Guitar => "guitar",
            StemKind::Piano => "piano",
            StemKind::Other => "other",
        }
    }

    pub fn from_raw(raw: &str) -> Option<StemKind> {
        Self::ALL.into_iter().find(|kind| kind.raw_value() == raw)
    }

    pub fn display_name(self) -> &'static str {
        match self {
            StemKind::Vocals => "Vocals",
            StemKind::LeadVocals => "Lead Vocals",
            StemKind::BackingVocals => "Backing Vocals",
            StemKind::Instrumental => "Instrumental",
            StemKind::Drums => "Drums",
            StemKind::Kick => "Kick",
            StemKind::Snare => "Snare",
            StemKind::Toms => "Toms",
            StemKind::Hihat => "Hi-Hat",
            StemKind::Ride => "Ride",
            StemKind::Crash => "Crash",
            StemKind::Bass => "Bass",
            StemKind::Guitar => "Guitar",
            StemKind::Piano => "Piano",
            StemKind::Other => "Other",
        }
    }

    /// A part of the drum kit. The mixer groups these under Drums.
    pub fn is_drum_part(self) -> bool {
        matches!(
            self,
            StemKind::Kick | StemKind::Snare | StemKind::Toms | StemKind::Hihat | StemKind::Ride | StemKind::Crash
        )
    }

    /// Position in the mixer.
    pub fn sort_index(self) -> usize {
        Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0)
    }

    /// File name of the track in a song's stems folder.
    pub fn file_name(self) -> String {
        format!("{}.flac", self.raw_value())
    }
}
