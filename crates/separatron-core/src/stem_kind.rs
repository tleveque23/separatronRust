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
    /// The parts of a guitar track split again (`GuitarSplit`): the acoustic guitars, the electric ones,
    /// and what the model put in neither.
    AcousticGuitar,
    ElectricGuitar,
    OtherGuitar,
    Piano,
    Other,
}

impl StemKind {
    pub const ALL: [StemKind; 18] = [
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
        StemKind::AcousticGuitar,
        StemKind::ElectricGuitar,
        StemKind::OtherGuitar,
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
            StemKind::AcousticGuitar => "acousticGuitar",
            StemKind::ElectricGuitar => "electricGuitar",
            StemKind::OtherGuitar => "otherGuitar",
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
            StemKind::AcousticGuitar => "Acoustic Guitar",
            StemKind::ElectricGuitar => "Electric Guitar",
            StemKind::OtherGuitar => "Guitar Remainder",
            StemKind::Piano => "Piano",
            StemKind::Other => "Other",
        }
    }

    /// The name in the mixer, short under its group: "Acoustic" under Guitars.
    pub fn mixer_name(self) -> &'static str {
        match self {
            StemKind::AcousticGuitar => "Acoustic",
            StemKind::ElectricGuitar => "Electric",
            StemKind::OtherGuitar => "Remainder",
            kind => kind.display_name(),
        }
    }

    /// A part of a guitar track split again. The mixer groups these under Guitars.
    pub fn is_guitar_part(self) -> bool {
        matches!(self, StemKind::AcousticGuitar | StemKind::ElectricGuitar | StemKind::OtherGuitar)
    }

    /// A part of the drum kit. The mixer groups these under Drums.
    pub fn is_drum_part(self) -> bool {
        matches!(
            self,
            StemKind::Kick | StemKind::Snare | StemKind::Toms | StemKind::Hihat | StemKind::Ride | StemKind::Crash
        )
    }

    /// A track that stays as recorded when the song is moved to another key: drums have no key, and moving
    /// them only blurs them.
    pub fn keeps_pitch(self) -> bool {
        self == StemKind::Drums || self.is_drum_part()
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
