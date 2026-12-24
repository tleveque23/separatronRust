use crate::library::SongFolder;
use crate::stem_kind::StemKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// A guitar track split into acoustic guitar, electric guitar, and what the model put in neither.
/// The three together are the guitar track again. The worker writes how loud each one is in
/// `<song>/guitar-split.json`, and the rules here say which of them the mixer shows.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GuitarSplit {
    /// The loudest second of the guitar track and of each part, in dBFS (RMS), by track kind.
    pub loudest: BTreeMap<String, f64>,
}

/// What a split found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuitarSplitResult {
    /// Both sorts of guitar: these tracks, in order.
    Split(Vec<StemKind>),
    /// Only one sort of guitar (or none it knows): the guitar track says it all.
    Single(Option<StemKind>),
}

impl GuitarSplit {
    /// The model: MVSep Mega 53 (Roman Solovyev), only its two guitar outputs.
    pub const MODEL: &'static str = "mvsep_mega53_guitars.pt";
    /// The model's outputs, and "remainder": the guitar track less the two.
    pub const MODEL_STEMS: [(&'static str, StemKind); 3] = [
        ("acoustic-guitar", StemKind::AcousticGuitar),
        ("electric-guitar", StemKind::ElectricGuitar),
        ("remainder", StemKind::OtherGuitar),
    ];
    pub const PARTS: [StemKind; 3] = [StemKind::AcousticGuitar, StemKind::ElectricGuitar, StemKind::OtherGuitar];

    /// A part is nearly silent when its loudest second is this far under the guitar track's…
    const QUIET_UNDER_GUITAR: f64 = 30.0;
    /// …or under this level.
    const QUIET: f64 = -60.0;

    pub fn load(path: &Path) -> Option<GuitarSplit> {
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    /// The split made before, when its files are still there: splitting again takes no time.
    pub fn saved(folder: &SongFolder) -> Option<GuitarSplit> {
        let split = Self::load(&folder.guitar_split())?;
        Self::PARTS.iter().all(|part| folder.stem(*part).is_file()).then_some(split)
    }

    /// True when nobody would hear this part. A part without a level counts as heard.
    pub fn is_quiet(&self, part: StemKind) -> bool {
        let Some(level) = self.loudest.get(part.raw_value()) else { return false };
        let guitar = self.loudest.get(StemKind::Guitar.raw_value()).copied().unwrap_or(0.0);
        *level < Self::QUIET || *level < guitar - Self::QUIET_UNDER_GUITAR
    }

    pub fn result(&self) -> GuitarSplitResult {
        match (self.is_quiet(StemKind::AcousticGuitar), self.is_quiet(StemKind::ElectricGuitar)) {
            (false, false) => GuitarSplitResult::Split(self.parts()),
            (false, true) => GuitarSplitResult::Single(Some(StemKind::AcousticGuitar)),
            (true, false) => GuitarSplitResult::Single(Some(StemKind::ElectricGuitar)),
            (true, true) => GuitarSplitResult::Single(None),
        }
    }

    /// The tracks to show: both guitars, and the remainder when it can be heard.
    pub fn parts(&self) -> Vec<StemKind> {
        Self::PARTS.into_iter().filter(|part| *part != StemKind::OtherGuitar || !self.is_quiet(*part)).collect()
    }
}
