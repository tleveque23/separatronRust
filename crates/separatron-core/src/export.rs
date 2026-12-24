use crate::library::LibraryRules;
use crate::text;
use serde::{Deserialize, Serialize};

/// File formats for exported tracks and mixes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    Wav,
    Flac,
    Aac,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 3] = [ExportFormat::Wav, ExportFormat::Flac, ExportFormat::Aac];

    pub fn display_name(self) -> &'static str {
        match self {
            ExportFormat::Wav => "WAV 24-bit",
            ExportFormat::Flac => "FLAC (lossless, smaller)",
            ExportFormat::Aac => "AAC 256 kbps (for sharing)",
        }
    }

    pub fn file_extension(self) -> &'static str {
        match self {
            ExportFormat::Wav => "wav",
            ExportFormat::Flac => "flac",
            ExportFormat::Aac => "m4a",
        }
    }
}

/// What to export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExportKind {
    /// One file per chosen track, in a new folder.
    Tracks,
    /// One file with the tracks as they sound in the mixer.
    Mix,
    /// An Audacity project: one track per chosen track, with the mixer's settings.
    Audacity,
    /// A SoundCraft session, in a new folder with its audio.
    SoundCraft,
}

impl ExportKind {
    pub fn display_name(self) -> &'static str {
        match self {
            ExportKind::Tracks => "Separate Tracks",
            ExportKind::Mix => "Current Mix",
            ExportKind::Audacity => "Audacity",
            ExportKind::SoundCraft => "SoundCraft",
        }
    }

    /// Whether the person chooses the tracks: every kind but the mix, which takes what is heard.
    pub fn chooses_tracks(self) -> bool {
        self != ExportKind::Mix
    }
}

/// File and folder names for exports, safe for every file system.
pub struct ExportNaming;

impl ExportNaming {
    /// The tracks' names, each one different as a file name: a second "Solo" is "Solo 2".
    /// Two tracks can have the same name once the person renames them.
    pub fn unique(names: &[String]) -> Vec<String> {
        let mut taken: Vec<String> = Vec::new();
        names
            .iter()
            .map(|name| {
                let unique = LibraryRules::unique_name(&Self::safe(name), &taken);
                taken.push(unique.clone());
                unique
            })
            .collect()
    }

    /// No path separators, Windows-forbidden characters, or control characters, single spaces, at most 120 characters.
    pub fn safe(name: &str) -> String {
        let cleaned: String = name
            .chars()
            .map(|c| {
                if c.is_control() || matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let words = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
        let shortened = text::prefix(&words, 120);
        let trimmed = shortened.trim_matches(['.', ' ']);
        if trimmed.is_empty() {
            return "Untitled".to_owned();
        }
        // Guard Windows reserved device names (CON, PRN, AUX, NUL, COM1-9, LPT1-9).
        let stem = trimmed.split('.').next().unwrap_or(trimmed).to_ascii_uppercase();
        let is_reserved = matches!(
            stem.as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        );
        if is_reserved { format!("_{trimmed}") } else { trimmed.to_owned() }
    }

    /// "Hotel California - Bass.wav"
    pub fn track_file(song: &str, track: &str, format: ExportFormat) -> String {
        format!("{} - {}.{}", Self::safe(song), Self::safe(track), format.file_extension())
    }

    /// "Hotel California (mix).wav"
    pub fn mix_file(song: &str, format: ExportFormat) -> String {
        format!("{} (mix).{}", Self::safe(song), format.file_extension())
    }

    /// "Hotel California.aup3"
    pub fn project_file(song: &str, extension: &str) -> String {
        format!("{}.{}", Self::safe(song), extension)
    }

    /// "Bass.wav", a track's file in a SoundCraft session.
    pub fn session_track_file(track: &str) -> String {
        format!("{}.wav", Self::safe(track))
    }

    /// "Hotel California - tracks"
    pub fn folder(song: &str) -> String {
        format!("{} - tracks", Self::safe(song))
    }
}
