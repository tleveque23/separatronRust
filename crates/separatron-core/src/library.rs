use crate::stem_kind::StemKind;
use crate::text;
use std::cmp::Ordering;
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

    /// Title from a file name: no extension, no CD track number in front, underscores as spaces,
    /// single spaces. "01_My  Song.mp3" gives "My Song". Empty gives "Untitled".
    pub fn title_from_file_name(name: &str) -> String {
        let base = match name.rfind('.') {
            Some(index) if index > 0 => &name[..index],
            _ => name,
        };
        Self::clean_title(&Self::without_track_number(base).replace('_', " "))
    }

    /// The name without the track number a CD rip puts in front: "01 Song", "01 - Song", "1. Song",
    /// "03_Song", "12 Song", and the disc's number too, "1-02 Song". A number that belongs to the
    /// title stays: one digit and a space ("7 Seconds"), four digits ("1979"), a number in a number
    /// ("2-4-6-8 Motorway", "1.5 Miles"), and a name that is only a number.
    pub fn without_track_number(name: &str) -> &str {
        let is_separator = |c: char| matches!(c, ' ' | '.' | '_' | '-' | ')');
        let mut rest = name.trim_start();
        // The disc's number: one digit and a dash right before the track's number.
        let bytes = rest.as_bytes();
        if bytes.len() > 2 && bytes[0].is_ascii_digit() && bytes[1] == b'-' && bytes[2].is_ascii_digit() {
            rest = &rest[2..];
        }
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=3).contains(&digits) {
            return name;
        }
        let after_number = &rest[digits..];
        let title = after_number.trim_start_matches(is_separator);
        let separator = &after_number[..after_number.len() - title.len()];
        let has_mark = separator.chars().any(|c| c != ' ');
        let ok = !separator.is_empty()
            && (digits > 1 || has_mark)
            && (separator.contains(' ') || !title.starts_with(|c: char| c.is_ascii_digit()))
            && title.chars().any(char::is_alphabetic);
        if ok { title } else { name }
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

/// What a list of songs is sorted by (View > Sort By, and the sort menu over the list).
/// Recent is always the newest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SongSortField {
    #[default]
    DateAdded,
    Title,
    Artist,
    Duration,
}

impl SongSortField {
    pub const ALL: [SongSortField; 4] = [Self::DateAdded, Self::Title, Self::Artist, Self::Duration];

    /// The order a field starts in when it is chosen: the newest first, the others A to Z or
    /// the shortest first.
    pub fn starts_ascending(self) -> bool {
        self != Self::DateAdded
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::DateAdded => "Date Added",
            Self::Title => "Title",
            Self::Artist => "Artist",
            Self::Duration => "Duration",
        }
    }
}

/// What a song is sorted on; `created_at` in seconds since 1970.
#[derive(Debug, Clone, Copy)]
pub struct SongSortKey<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub duration: f64,
    pub created_at: f64,
}

pub struct SongSortRules;

impl SongSortRules {
    /// The songs in the order of `field`, ascending or not. Text is compared as people read it
    /// (case and accents ignored, "Song 2" before "Song 10"); songs without an artist come last
    /// either way; equal songs go by title, then the newest first.
    pub fn sort<T>(items: &mut [T], field: SongSortField, ascending: bool, key: impl Fn(&T) -> SongSortKey<'_>) {
        items.sort_by(|a, b| Self::compare(key(a), key(b), field, ascending));
    }

    /// Where `a` goes against `b`.
    pub fn compare(a: SongSortKey, b: SongSortKey, field: SongSortField, ascending: bool) -> Ordering {
        let first = match field {
            SongSortField::DateAdded => a.created_at.total_cmp(&b.created_at),
            SongSortField::Title => text::standard_compare(a.title, b.title),
            SongSortField::Duration => a.duration.total_cmp(&b.duration),
            SongSortField::Artist => {
                let (a_empty, b_empty) = (a.artist.trim().is_empty(), b.artist.trim().is_empty());
                if a_empty != b_empty {
                    return if a_empty { Ordering::Greater } else { Ordering::Less };
                }
                text::standard_compare(a.artist, b.artist)
            }
        };
        let first = if ascending { first } else { first.reverse() };
        first.then_with(|| text::standard_compare(a.title, b.title)).then_with(|| b.created_at.total_cmp(&a.created_at))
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

    /// The guitar positions chosen for the song's chords, as `SongGuitarChords`.
    pub fn guitar(&self) -> PathBuf {
        self.path.join("guitar.json")
    }

    /// How loud each part of the split guitar track is, as a `GuitarSplit`.
    pub fn guitar_split(&self) -> PathBuf {
        self.path.join("guitar-split.json")
    }

    /// The sections the person set or changed in the chord grid, as a `SectionsFile`.
    pub fn sections(&self) -> PathBuf {
        self.path.join("sections.json")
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

/// One version's release notes shown in the update dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseNote {
    pub version: String,
    pub body: String,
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

    /// Keeps the "What's New" part of a GitHub release body, stopping before install tables or known limits.
    /// A body in two languages has the English first, then a line `---`, then the French.
    pub fn extract_notes(body: &str, french: bool) -> String {
        const STOP_PREFIXES: &[&str] =
            &["## install", "## installer", "## download", "## télécharger", "## known", "## limites"];
        let lines: Vec<&str> = body.lines().collect();
        let lines = match lines.iter().position(|line| line.trim() == "---") {
            Some(middle) if french => &lines[middle + 1..],
            Some(middle) => &lines[..middle],
            None => &lines[..],
        };
        let mut kept = Vec::new();
        for raw in lines {
            let lower = raw.trim().to_lowercase();
            if STOP_PREFIXES.iter().any(|prefix| lower.starts_with(prefix)) {
                break;
            }
            kept.push(*raw);
        }
        kept.join("\n").trim().to_owned()
    }

    /// True when a heading of the notes names this version ("## New in 1.5.0").
    fn has_heading(notes: &str, version: &str) -> bool {
        notes.lines().any(|line| line.starts_with('#') && line.split_whitespace().any(|word| word == version))
    }

    /// Collects release notes for `latest_tag` from `(tag, body)` pairs, newest first.
    /// For a patch/minor update (e.g. 1.5.1), includes that version and all earlier releases in the
    /// same `major.minor` series (e.g. 1.5.0).
    pub fn collect_notes(releases: &[(&str, &str)], latest_tag: &str, french: bool) -> Vec<ReleaseNote> {
        let Some(mut latest) = Self::version(latest_tag) else { return Vec::new() };
        latest.resize(latest.len().max(3), 0);
        let is_patch = latest[2] > 0;
        let mut parsed: Vec<(Vec<u32>, &str, &str)> = releases
            .iter()
            .filter_map(|&(tag, body)| {
                let mut v = Self::version(tag)?;
                v.resize(v.len().max(3), 0);
                Some((v, tag, body))
            })
            .collect();
        parsed.sort_by(|a, b| b.0.cmp(&a.0));
        let mut notes = Vec::new();
        for (v, tag, body) in parsed {
            let include = tag == latest_tag || (is_patch && v[0] == latest[0] && v[1] == latest[1] && v[2] < latest[2]);
            if !include {
                continue;
            }
            let version = tag.trim().trim_start_matches(['v', 'V']);
            // Notes that already have the earlier versions, each under its heading: not twice.
            if notes.iter().any(|note: &ReleaseNote| Self::has_heading(&note.body, version)) {
                continue;
            }
            let text = Self::extract_notes(body, french);
            if !text.is_empty() {
                notes.push(ReleaseNote { version: version.to_owned(), body: text });
            }
        }
        notes
    }
}
