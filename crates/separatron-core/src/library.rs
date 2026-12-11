use crate::stem_kind::StemKind;
use crate::text;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Rules for the song library: titles, accepted files, and where files live.
pub struct LibraryRules;

impl LibraryRules {
    /// Audio files the app imports.
    pub const AUDIO_EXTENSIONS: [&'static str; 7] = ["mp3", "wav", "aif", "aiff", "m4a", "flac", "caf"];

    pub fn is_audio_file(path: &Path) -> bool {
        path.extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| Self::AUDIO_EXTENSIONS.contains(&ext.to_lowercase().as_str()))
    }

    /// Title from a file name: no extension, underscores as spaces, single spaces.
    /// "01_My  Song.mp3" gives "01 My Song". Empty gives "Untitled".
    pub fn title_from_file_name(name: &str) -> String {
        let base = match name.rfind('.') {
            Some(index) if index > 0 => &name[..index],
            _ => name,
        };
        Self::clean_title(&base.replace('_', " "))
    }

    /// True when every word of the query is in the title or the artist,
    /// ignoring case and accents. An empty query matches everything.
    pub fn matches(query: &str, title: &str, artist: &str) -> bool {
        let haystack = text::fold(&format!("{title} {artist}"));
        query.split_whitespace().all(|word| haystack.contains(&text::fold(word)))
    }

    /// An artist or other optional text: trimmed, single spaces, empty when blank.
    pub fn clean_text(value: &str) -> String {
        value.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// Artists of the library that match what is typed, for the artist field's
    /// suggestions. One entry per name (case and accents ignored). Names with a
    /// word starting with the text come first, then names that contain it.
    /// Nothing while the field is empty or already holds the exact name.
    pub fn artist_suggestions(typed: &str, artists: &[impl AsRef<str>], limit: usize) -> Vec<String> {
        let typed = Self::clean_text(typed);
        if typed.is_empty() {
            return Vec::new();
        }
        let key = text::fold(&typed);
        let mut seen = HashSet::new();
        let mut starts: Vec<String> = Vec::new();
        let mut contains: Vec<String> = Vec::new();
        for name in artists.iter().map(|name| Self::clean_text(name.as_ref())) {
            let name_key = text::fold(&name);
            if name.is_empty() || !seen.insert(name_key.clone()) {
                continue;
            }
            if name_key == key {
                return Vec::new();
            }
            if name_key.split_whitespace().any(|word| word.starts_with(&key)) || name_key.starts_with(&key) {
                starts.push(name);
            } else if name_key.contains(&key) {
                contains.push(name);
            }
        }
        starts.sort_by(|a, b| text::standard_compare(a, b));
        contains.sort_by(|a, b| text::standard_compare(a, b));
        starts.into_iter().chain(contains).take(limit).collect()
    }

    /// `base`, or `base 2`, `base 3`… when that name is taken.
    pub fn unique_name(base: &str, taken: &[impl AsRef<str>]) -> String {
        let used: HashSet<String> = taken.iter().map(|name| name.as_ref().to_lowercase()).collect();
        if !used.contains(&base.to_lowercase()) {
            return base.to_owned();
        }
        let mut number = 2;
        while used.contains(&format!("{base} {number}").to_lowercase()) {
            number += 1;
        }
        format!("{base} {number}")
    }

    /// Trims spaces, collapses inner runs, and falls back to "Untitled".
    pub fn clean_title(value: &str) -> String {
        let cleaned = Self::clean_text(value);
        if cleaned.is_empty() { "Untitled".to_owned() } else { cleaned }
    }
}

/// Folder layout of one song inside the library root:
///   <root>/songs/<uuid>/original.<ext>
///   <root>/songs/<uuid>/stems/<kind>.flac
///   <root>/songs/<uuid>/peaks/<kind>.bin
///   <root>/songs/<uuid>/chords.json
///   <root>/songs/<uuid>/lyrics.json
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SongFolder {
    pub path: PathBuf,
}

impl SongFolder {
    /// The folder name is the id in capitals, as the Swift app writes it.
    pub fn new(root: &Path, id: Uuid) -> Self {
        let name = id.as_hyphenated().encode_upper(&mut Uuid::encode_buffer()).to_owned();
        Self { path: root.join("songs").join(name) }
    }

    pub fn original(&self, ext: &str) -> PathBuf {
        self.path.join(format!("original.{}", ext.to_lowercase()))
    }

    pub fn work(&self) -> PathBuf {
        self.path.join("work")
    }

    pub fn stems(&self) -> PathBuf {
        self.path.join("stems")
    }

    pub fn peaks(&self) -> PathBuf {
        self.path.join("peaks")
    }

    /// The chords found in the song, as `[ChordSpan]` JSON.
    pub fn chords(&self) -> PathBuf {
        self.path.join("chords.json")
    }

    /// The lyrics, timed word by word, as `LyricsFile` JSON.
    pub fn lyrics(&self) -> PathBuf {
        self.path.join("lyrics.json")
    }

    /// The beats found in the song, as a `BeatsFile`.
    pub fn beats(&self) -> PathBuf {
        self.path.join("beats.json")
    }

    /// The chords and lyrics as found, kept at the first edit for Revert to Original.
    pub fn chords_original(&self) -> PathBuf {
        self.path.join("chords.original.json")
    }

    pub fn lyrics_original(&self) -> PathBuf {
        self.path.join("lyrics.original.json")
    }

    pub fn stem(&self, kind: StemKind) -> PathBuf {
        self.stems().join(kind.file_name())
    }

    pub fn peaks_of(&self, kind: StemKind) -> PathBuf {
        self.peaks().join(format!("{}.bin", kind.raw_value()))
    }
}

/// Writes a file whole or not at all: a temporary file beside it, then a rename.
pub(crate) fn write_atomically(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".tmp-{}", Uuid::new_v4()));
    let temporary = PathBuf::from(temporary);
    std::fs::write(&temporary, data)?;
    std::fs::rename(&temporary, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temporary);
    })
}

/// When Help > What's New opens by itself: at the first launch of a version newer than the one last seen.
/// Someone who never saw it (before the window existed) but has songs used an older version; a new
/// install, without songs, has nothing to compare. Port of the Swift app's `WhatsNewRules`.
pub struct WhatsNewRules;

impl WhatsNewRules {
    pub fn shows_at_launch(last_seen: Option<&str>, installed: &str, has_songs: bool) -> bool {
        match last_seen {
            Some(last_seen) => UpdateRules::is_newer(installed, last_seen),
            None => has_songs,
        }
    }
}

/// The app's releases on GitHub: whether a newer one is out. Port of the Swift app's `UpdateRules`.
pub struct UpdateRules;

impl UpdateRules {
    /// The numbers of a version or a release tag: "v0.1.5" and "0.1.5" are `[0, 1, 5]`. `None` when it isn't one.
    pub fn version(text: &str) -> Option<Vec<u32>> {
        let text = text.trim();
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        // A pre-release ("0.2.0-beta") counts as its numbers.
        let numbers = text.split(['-', '+']).next()?;
        numbers.split('.').map(|part| part.parse().ok()).collect::<Option<Vec<u32>>>().filter(|parts| !parts.is_empty())
    }

    /// True when the release `tag` is newer than the `installed` version. 0.1 and 0.1.0 are the same.
    pub fn is_newer(tag: &str, installed: &str) -> bool {
        let (Some(mut tag), Some(mut installed)) = (Self::version(tag), Self::version(installed)) else { return false };
        let length = tag.len().max(installed.len());
        tag.resize(length, 0);
        installed.resize(length, 0);
        tag > installed
    }
}
