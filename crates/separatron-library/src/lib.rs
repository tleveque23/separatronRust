//! Separatron's song library, in SQLite: songs, their tracks with the mixer
//! settings, and the person's playlists. A port of the Swift app's SwiftData models
//! (`Song`, `Stem`, `Playlist` in `Sources/Separatron/Models.swift`) and of what
//! `AppModel` does with them (import, edit, delete and undo, playlists).
//!
//! The database holds the records only. A song's files live in its `SongFolder`
//! under the library root, laid out as the Swift app lays them out.
//!
//!   <support>/Separatron.sqlite      the database
//!   <support>/songs/<UUID>/          a song's files (`SongFolder`)
//!
//! `SEPARATRON_LIBRARY=<file>` uses another database, with its songs in
//! `<file without extension>.library/` (like `APP_STORE` in the Swift app).

pub mod schema;

use rusqlite::{Connection, OptionalExtension, Row, params};
use separatron_core::{
    ChordRules, KeyRules, LibraryRules, SeparationPreset, SeparationState, SongFolder, StemKind, TempoRules, text,
};
use separatron_engine::{SongInfo, SongStore};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub use schema::SCHEMA_VERSION;

/// Why the library could not be read or saved.
#[derive(Debug)]
pub enum LibraryError {
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
    /// The file was made by a newer version of the app.
    NewerSchema {
        found: i64,
        known: i64,
    },
}

impl std::fmt::Display for LibraryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LibraryError::Sqlite(error) => write!(f, "The library could not be read or saved: {error}"),
            LibraryError::Io(error) => write!(f, "The library folder could not be made: {error}"),
            LibraryError::NewerSchema { .. } => {
                write!(f, "This library was made by a newer version of Separatron. Update the app to open it.")
            }
        }
    }
}

impl std::error::Error for LibraryError {}

impl From<rusqlite::Error> for LibraryError {
    fn from(error: rusqlite::Error) -> Self {
        LibraryError::Sqlite(error)
    }
}

impl From<std::io::Error> for LibraryError {
    fn from(error: std::io::Error) -> Self {
        LibraryError::Io(error)
    }
}

pub type Result<T> = std::result::Result<T, LibraryError>;

/// Seconds since 1970, the unit of every date in the library.
pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs_f64()).unwrap_or(0.0)
}

/// How long a song counts as recent (the Recent page): a week.
pub const RECENT_SECONDS: f64 = 7.0 * 24.0 * 3_600.0;

/// A song in the library. Its files live in `SongFolder::new(root, id)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    /// A stable id for the song folder and links.
    pub id: Uuid,
    pub title: String,
    pub artist: String,
    pub notes: String,
    /// When it was imported, in seconds since 1970.
    pub created_at: f64,
    /// Name of the file the person imported, kept for display.
    pub source_file_name: String,
    /// Extension of `original.<ext>` in the song folder.
    pub source_extension: String,
    /// Length in seconds.
    pub duration: f64,
    pub state: SeparationState,
    pub preset: Option<SeparationPreset>,
    pub last_error: Option<String>,
    pub processing_seconds: Option<f64>,
    /// The fret the capo is on, 0 without one: the chords are shown as the shapes played with it.
    pub capo: i32,
    /// The tempo the person set, in beats per minute; `None`: the tempo found (`beats.json`).
    pub bpm: Option<f64>,
    /// How far the song is moved from its own key, in semitones (`KeyRules`): its tracks, the drums excepted,
    /// and its chords. The files stay as recorded.
    pub key_shift: i32,
}

impl Song {
    /// A new song, not separated yet, added now.
    pub fn new(title: &str) -> Self {
        Self {
            id: Uuid::new_v4(),
            title: title.to_owned(),
            artist: String::new(),
            notes: String::new(),
            created_at: now(),
            source_file_name: String::new(),
            source_extension: String::new(),
            duration: 0.0,
            state: SeparationState::NotSeparated,
            preset: None,
            last_error: None,
            processing_seconds: None,
            capo: 0,
            bpm: None,
            key_shift: 0,
        }
    }

    /// The semitones taken off the chords as recorded to show them: the capo less the key
    /// (`ChordRules::shapes`, `LyricsDraft::with_capo`).
    pub fn chord_offset(&self) -> i32 {
        self.capo - self.key_shift
    }

    /// True when it was added in the last week (the Recent page).
    pub fn is_recent(&self, now: f64) -> bool {
        self.created_at > now - RECENT_SECONDS
    }
}

/// The longest name of a track, in letters.
const MAX_TRACK_NAME: usize = 60;

/// One separated track of a song, with its mixer settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Stem {
    /// The `StemKind` raw value. Kept as written, so a kind this version doesn't know
    /// survives a round trip.
    pub kind_raw: String,
    /// 0...1
    pub volume: f64,
    /// -1 (left) ... 1 (right)
    pub pan: f64,
    pub is_muted: bool,
    /// The name the person gave the track, `None` for its own.
    pub name: Option<String>,
    /// Taken out of its group (Drums, Guitars) by the person.
    pub is_ungrouped: bool,
}

impl Stem {
    /// A track at full volume, centered, on.
    pub fn new(kind: StemKind) -> Self {
        Self {
            kind_raw: kind.raw_value().to_owned(),
            volume: 1.0,
            pan: 0.0,
            is_muted: false,
            name: None,
            is_ungrouped: false,
        }
    }

    pub fn kind(&self) -> Option<StemKind> {
        StemKind::from_raw(&self.kind_raw)
    }

    /// The track's own name, or its raw kind when this version doesn't know it. Shown only when the
    /// person gave it no `name`.
    pub fn title(&self) -> &str {
        self.kind().map(StemKind::display_name).unwrap_or(&self.kind_raw)
    }
}

/// A list of songs the person makes. Deleting it keeps the songs.
#[derive(Debug, Clone, PartialEq)]
pub struct Playlist {
    pub id: Uuid,
    pub name: String,
    pub created_at: f64,
}

/// A deleted song with its tracks and its place in each playlist, kept so Edit > Undo can put it back.
#[derive(Debug, Clone, PartialEq)]
pub struct DeletedSong {
    pub song: Song,
    pub stems: Vec<Stem>,
    /// The names given to its tracks, by kind: also those of tracks it doesn't show now.
    pub track_names: Vec<(String, String)>,
    /// The kinds of its tracks taken out of their group.
    pub ungrouped: Vec<String>,
    /// The playlists it was in, with its place in each.
    pub playlists: Vec<(Uuid, i64)>,
}

/// Where the database and the song folders are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryLocation {
    pub database: PathBuf,
    /// The folder holding `songs/`.
    pub root: PathBuf,
}

impl LibraryLocation {
    /// The real library, beside the engine in the app's data folder. `SEPARATRON_LIBRARY=<file>`
    /// uses another one (tests, experiments).
    pub fn standard() -> Self {
        match std::env::var_os("SEPARATRON_LIBRARY").filter(|value| !value.is_empty()) {
            Some(file) => Self::for_database(Path::new(&file)),
            None => {
                let support = separatron_engine::paths::support_root();
                Self { database: support.join("Separatron.sqlite"), root: support }
            }
        }
    }

    /// Another database, with its songs in `<file without extension>.library/`.
    pub fn for_database(file: &Path) -> Self {
        Self { database: file.to_owned(), root: file.with_extension("library") }
    }
}

/// The library. Every call is one statement or one transaction, saved at once.
/// Cheap to share in an `Arc`: calls from other threads wait their turn.
pub struct Library {
    connection: Mutex<Connection>,
    root: PathBuf,
}

/// The song columns, in the order `read_song` reads them.
const SONG_COLUMNS: &str = "id, title, artist, notes, created_at, source_file_name, source_extension, duration, \
                            state, preset, last_error, processing_seconds, capo, bpm, key_shift";

impl Library {
    /// Opens the library, making its folder and database when they don't exist,
    /// and brings an older database up to date.
    pub fn open(location: &LibraryLocation) -> Result<Self> {
        if let Some(folder) = location.database.parent()
            && !folder.as_os_str().is_empty()
        {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::create_dir_all(&location.root)?;
        let connection = Connection::open(&location.database)?;
        // Readers don't wait for a write, and a crash never leaves half a write.
        connection.pragma_update(None, "journal_mode", "WAL")?;
        Self::prepare(connection, location.root.clone())
    }

    /// A library that lives in memory only, for tests. Its songs' folders are under `root`.
    pub fn open_in_memory(root: &Path) -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?, root.to_owned())
    }

    fn prepare(mut connection: Connection, root: PathBuf) -> Result<Self> {
        connection.pragma_update(None, "foreign_keys", true)?;
        let _ = connection.pragma_update(None, "synchronous", "NORMAL");
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        schema::migrate(&mut connection)?;
        Ok(Self { connection: Mutex::new(connection), root })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves the connection usable: SQLite rolls back.
        self.connection.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The folder holding `songs/`.
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn folder(&self, id: Uuid) -> SongFolder {
        SongFolder::new(&self.root, id)
    }

    // MARK: Songs

    /// Adds a song (after its file was copied into its folder).
    pub fn add_song(&self, song: &Song) -> Result<()> {
        insert_song(&self.db(), song)?;
        Ok(())
    }

    /// None once the song was deleted.
    pub fn song(&self, id: Uuid) -> Result<Option<Song>> {
        let sql = format!("SELECT {SONG_COLUMNS} FROM song WHERE id = ?1");
        Ok(self.db().query_row(&sql, [key(id)], read_song).optional()?)
    }

    /// Every song, oldest first.
    pub fn songs(&self) -> Result<Vec<Song>> {
        let sql = format!("SELECT {SONG_COLUMNS} FROM song ORDER BY created_at, rowid");
        query_songs(&self.db(), &sql, [])
    }

    /// The songs that match the search field (every word in the title or the artist,
    /// case and accents ignored), oldest first.
    pub fn search(&self, query: &str) -> Result<Vec<Song>> {
        let mut songs = self.songs()?;
        songs.retain(|song| LibraryRules::matches(query, &song.title, &song.artist));
        Ok(songs)
    }

    /// Saves every field of a song that exists.
    pub fn update_song(&self, song: &Song) -> Result<()> {
        self.db().execute(
            "UPDATE song SET title = ?2, artist = ?3, notes = ?4, created_at = ?5, source_file_name = ?6,
                 source_extension = ?7, duration = ?8, state = ?9, preset = ?10, last_error = ?11,
                 processing_seconds = ?12, capo = ?13, bpm = ?14, key_shift = ?15
             WHERE id = ?1",
            params![
                key(song.id),
                song.title,
                song.artist,
                song.notes,
                song.created_at,
                song.source_file_name,
                song.source_extension,
                song.duration,
                song.state.raw_value(),
                song.preset.map(SeparationPreset::raw_value),
                song.last_error,
                song.processing_seconds,
                song.capo,
                song.bpm,
                song.key_shift,
            ],
        )?;
        Ok(())
    }

    /// Sets the song's tempo (`None` goes back to the tempo found), kept within `TempoRules`' range.
    pub fn set_bpm(&self, id: Uuid, bpm: Option<f64>) -> Result<()> {
        let bpm = bpm.map(TempoRules::clamp);
        self.db().execute("UPDATE song SET bpm = ?2 WHERE id = ?1", params![key(id), bpm])?;
        Ok(())
    }

    /// Puts the capo of a song on a fret (0 takes it off), kept within `ChordRules::CAPO_FRETS`.
    pub fn set_capo(&self, id: Uuid, fret: i32) -> Result<()> {
        let fret = fret.clamp(*ChordRules::CAPO_FRETS.start(), *ChordRules::CAPO_FRETS.end());
        self.db().execute("UPDATE song SET capo = ?2 WHERE id = ?1", params![key(id), fret])?;
        Ok(())
    }

    /// Moves a song `semitones` from its own key (0 brings it back), kept within `KeyRules::RANGE`.
    pub fn set_key_shift(&self, id: Uuid, semitones: i32) -> Result<()> {
        let semitones = KeyRules::clamped(semitones);
        self.db().execute("UPDATE song SET key_shift = ?2 WHERE id = ?1", params![key(id), semitones])?;
        Ok(())
    }

    /// Saves the title and artist typed in the Edit Song sheet, cleaned.
    pub fn edit_song(&self, id: Uuid, title: &str, artist: &str) -> Result<()> {
        self.db().execute(
            "UPDATE song SET title = ?2, artist = ?3 WHERE id = ?1",
            params![key(id), LibraryRules::clean_title(title), LibraryRules::clean_text(artist)],
        )?;
        Ok(())
    }

    pub fn set_notes(&self, id: Uuid, notes: &str) -> Result<()> {
        self.db().execute("UPDATE song SET notes = ?2 WHERE id = ?1", params![key(id), notes])?;
        Ok(())
    }

    /// Every artist in the library, for the artist field's suggestions.
    pub fn artists(&self) -> Result<Vec<String>> {
        let db = self.db();
        let mut statement = db.prepare("SELECT artist FROM song WHERE artist <> '' ORDER BY created_at, rowid")?;
        let artists = statement.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(artists)
    }

    /// Deletes a song, its tracks, and its places in the playlists, and returns what
    /// Undo needs to put it back. None when there was no such song. The song's folder
    /// stays: the app moves it to the trash.
    pub fn delete_song(&self, id: Uuid) -> Result<Option<DeletedSong>> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        let sql = format!("SELECT {SONG_COLUMNS} FROM song WHERE id = ?1");
        let Some(mut song) = transaction.query_row(&sql, [key(id)], read_song).optional()? else {
            return Ok(None);
        };
        // A separation stopped by the deletion comes back as not separated.
        if matches!(song.state, SeparationState::Queued | SeparationState::Separating) {
            song.state = SeparationState::NotSeparated;
        }
        let stems = read_stems(&transaction, id)?;
        let track_names = read_track_names(&transaction, id)?;
        let ungrouped = read_ungrouped(&transaction, id)?;
        let playlists = {
            let mut statement =
                transaction.prepare("SELECT playlist_id, position FROM playlist_song WHERE song_id = ?1")?;
            statement
                .query_map([key(id)], |row| Ok((read_uuid(row, 0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        transaction.execute("DELETE FROM song WHERE id = ?1", [key(id)])?;
        transaction.commit()?;
        Ok(Some(DeletedSong { song, stems, track_names, ungrouped, playlists }))
    }

    /// Puts a deleted song back, with its tracks, in the playlists that still exist, at its place.
    pub fn restore_song(&self, deleted: &DeletedSong) -> Result<()> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        insert_song(&transaction, &deleted.song)?;
        for stem in &deleted.stems {
            insert_stem(&transaction, deleted.song.id, stem)?;
        }
        for (kind, name) in &deleted.track_names {
            write_track_name(&transaction, deleted.song.id, kind, Some(name))?;
        }
        for kind in &deleted.ungrouped {
            write_ungrouped(&transaction, deleted.song.id, kind, true)?;
        }
        for (playlist, position) in &deleted.playlists {
            let exists: bool = transaction.query_row(
                "SELECT EXISTS (SELECT 1 FROM playlist WHERE id = ?1)",
                [key(*playlist)],
                |row| row.get(0),
            )?;
            if !exists {
                continue;
            }
            transaction.execute(
                "UPDATE playlist_song SET position = position + 1 WHERE playlist_id = ?1 AND position >= ?2",
                params![key(*playlist), position],
            )?;
            transaction.execute(
                "INSERT INTO playlist_song (playlist_id, song_id, position) VALUES (?1, ?2, ?3)",
                params![key(*playlist), key(deleted.song.id), position],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    // MARK: Tracks

    /// The song's tracks in mixer order; kinds this version doesn't know come last.
    pub fn stems(&self, id: Uuid) -> Result<Vec<Stem>> {
        Ok(read_stems(&self.db(), id)?)
    }

    /// Saves a track's volume, pan, and mute.
    pub fn update_stem(&self, id: Uuid, stem: &Stem) -> Result<()> {
        self.db().execute(
            "UPDATE stem SET volume = ?3, pan = ?4, is_muted = ?5 WHERE song_id = ?1 AND kind = ?2",
            params![key(id), stem.kind_raw, stem.volume, stem.pan, stem.is_muted],
        )?;
        Ok(())
    }

    /// Turns these tracks of the song off or on; every track when `kinds` is None.
    pub fn set_muted(&self, id: Uuid, kinds: Option<&[StemKind]>, muted: bool) -> Result<()> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        match kinds {
            None => {
                transaction.execute("UPDATE stem SET is_muted = ?2 WHERE song_id = ?1", params![key(id), muted])?;
            }
            Some(kinds) => {
                for kind in kinds {
                    transaction.execute(
                        "UPDATE stem SET is_muted = ?3 WHERE song_id = ?1 AND kind = ?2",
                        params![key(id), kind.raw_value(), muted],
                    )?;
                }
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// New tracks after a separation: replaces the old ones (with their settings), keeps
    /// how long it took.
    pub fn set_separated_stems(&self, id: Uuid, kinds: &[StemKind], seconds: f64) -> Result<()> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        transaction.execute("DELETE FROM stem WHERE song_id = ?1", [key(id)])?;
        for kind in kinds {
            insert_stem(&transaction, id, &Stem::new(*kind))?;
        }
        transaction.execute("UPDATE song SET processing_seconds = ?2 WHERE id = ?1", params![key(id), seconds])?;
        transaction.commit()?;
        Ok(())
    }

    /// Splits the guitar track: these parts take its place, each with its volume, pan and mute, so the
    /// song sounds the same. Nothing for a song without a guitar track.
    pub fn split_guitar(&self, id: Uuid, parts: &[StemKind]) -> Result<bool> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        let Some(guitar) = read_stems(&transaction, id)?.into_iter().find(|stem| stem.kind() == Some(StemKind::Guitar))
        else {
            return Ok(false);
        };
        if parts.is_empty() {
            return Ok(false);
        }
        delete_stem(&transaction, id, StemKind::Guitar)?;
        for part in parts {
            insert_stem(&transaction, id, &Stem { kind_raw: part.raw_value().to_owned(), ..guitar.clone() })?;
        }
        transaction.commit()?;
        Ok(true)
    }

    /// Joins the parts of a split guitar track again: the guitar track is back. It keeps their volume
    /// and pan when they all have the same, and is off only when they all are.
    pub fn join_guitars(&self, id: Uuid) -> Result<bool> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        let parts: Vec<Stem> = read_stems(&transaction, id)?
            .into_iter()
            .filter(|stem| stem.kind().is_some_and(StemKind::is_guitar_part))
            .collect();
        let Some(first) = parts.first() else { return Ok(false) };
        let mut guitar = Stem::new(StemKind::Guitar);
        if parts.iter().all(|stem| stem.volume == first.volume && stem.pan == first.pan) {
            guitar.volume = first.volume;
            guitar.pan = first.pan;
        }
        guitar.is_muted = parts.iter().all(|stem| stem.is_muted);
        for part in parts.iter().filter_map(Stem::kind) {
            delete_stem(&transaction, id, part)?;
            // Split again, they are all in their group.
            write_ungrouped(&transaction, id, part.raw_value(), false)?;
        }
        insert_stem(&transaction, id, &guitar)?;
        transaction.commit()?;
        Ok(true)
    }

    /// Names a track of the song; an empty name gives it its own name back. The name stays with the
    /// song: a new separation or a split keeps it for the track of the same kind.
    pub fn rename_track(&self, id: Uuid, kind: StemKind, name: &str) -> Result<()> {
        let name = LibraryRules::clean_text(name);
        let name = text::prefix(&name, MAX_TRACK_NAME);
        let name = Some(name.trim()).filter(|name| !name.is_empty());
        write_track_name(&self.db(), id, kind.raw_value(), name)?;
        Ok(())
    }

    /// The name the person gave this kind of track in the song.
    pub fn track_name(&self, id: Uuid, kind: StemKind) -> Result<Option<String>> {
        let names = read_track_names(&self.db(), id)?;
        Ok(names.into_iter().find(|(raw, _)| raw == kind.raw_value()).map(|(_, name)| name))
    }

    /// Takes tracks out of their group (Drums, Guitars), or puts them back. Like a name, it stays with the
    /// song: a new separation keeps it.
    pub fn set_ungrouped(&self, id: Uuid, kinds: &[StemKind], ungrouped: bool) -> Result<()> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        for kind in kinds {
            write_ungrouped(&transaction, id, kind.raw_value(), ungrouped)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Sets the state and the error shown for it (`None` clears it).
    pub fn set_state(&self, id: Uuid, state: SeparationState, error: Option<&str>) -> Result<()> {
        self.db().execute(
            "UPDATE song SET state = ?2, last_error = ?3 WHERE id = ?1",
            params![key(id), state.raw_value(), error],
        )?;
        Ok(())
    }

    pub fn set_preset(&self, id: Uuid, preset: Option<SeparationPreset>) -> Result<()> {
        self.db().execute(
            "UPDATE song SET preset = ?2 WHERE id = ?1",
            params![key(id), preset.map(SeparationPreset::raw_value)],
        )?;
        Ok(())
    }

    // MARK: Playlists

    /// Every playlist, by name.
    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        let db = self.db();
        let mut statement = db.prepare("SELECT id, name, created_at FROM playlist")?;
        let mut playlists = statement.query_map([], read_playlist)?.collect::<rusqlite::Result<Vec<_>>>()?;
        playlists.sort_by(|a, b| text::standard_compare(&a.name, &b.name));
        Ok(playlists)
    }

    pub fn playlist(&self, id: Uuid) -> Result<Option<Playlist>> {
        Ok(self
            .db()
            .query_row("SELECT id, name, created_at FROM playlist WHERE id = ?1", [key(id)], read_playlist)
            .optional()?)
    }

    /// Adds a playlist named `base_name`, or `base_name 2`… when that name is taken,
    /// with these songs. The app passes "Untitled Playlist" in the person's language.
    pub fn new_playlist(&self, base_name: &str, songs: &[Uuid]) -> Result<Playlist> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        let taken: Vec<String> = {
            let mut statement = transaction.prepare("SELECT name FROM playlist")?;
            statement.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        let playlist =
            Playlist { id: Uuid::new_v4(), name: LibraryRules::unique_name(base_name, &taken), created_at: now() };
        transaction.execute(
            "INSERT INTO playlist (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![key(playlist.id), playlist.name, playlist.created_at],
        )?;
        append_songs(&transaction, playlist.id, songs)?;
        transaction.commit()?;
        Ok(playlist)
    }

    /// A blank name keeps the old one. Returns the name kept.
    pub fn rename_playlist(&self, id: Uuid, name: &str) -> Result<Option<String>> {
        let clean = LibraryRules::clean_text(name);
        if !clean.is_empty() {
            self.db().execute("UPDATE playlist SET name = ?2 WHERE id = ?1", params![key(id), clean])?;
        }
        Ok(self.playlist(id)?.map(|playlist| playlist.name))
    }

    /// Deletes the playlist. Its songs stay in the library.
    pub fn delete_playlist(&self, id: Uuid) -> Result<()> {
        self.db().execute("DELETE FROM playlist WHERE id = ?1", [key(id)])?;
        Ok(())
    }

    /// The playlist's songs, in its order.
    pub fn playlist_songs(&self, id: Uuid) -> Result<Vec<Song>> {
        let columns = SONG_COLUMNS.split(", ").map(|column| format!("s.{column}")).collect::<Vec<_>>().join(", ");
        let sql = format!(
            "SELECT {columns} FROM playlist_song p JOIN song s ON s.id = p.song_id
             WHERE p.playlist_id = ?1 ORDER BY p.position, p.rowid"
        );
        query_songs(&self.db(), &sql, [key(id)])
    }

    /// The playlists the song is in, by name.
    pub fn playlists_of(&self, song: Uuid) -> Result<Vec<Playlist>> {
        let db = self.db();
        let mut statement = db.prepare(
            "SELECT p.id, p.name, p.created_at FROM playlist p JOIN playlist_song s ON s.playlist_id = p.id
             WHERE s.song_id = ?1",
        )?;
        let mut playlists = statement.query_map([key(song)], read_playlist)?.collect::<rusqlite::Result<Vec<_>>>()?;
        playlists.sort_by(|a, b| text::standard_compare(&a.name, &b.name));
        Ok(playlists)
    }

    /// Adds songs that are not in the playlist yet, at its end.
    pub fn add_to_playlist(&self, id: Uuid, songs: &[Uuid]) -> Result<()> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        append_songs(&transaction, id, songs)?;
        transaction.commit()?;
        Ok(())
    }

    /// Takes the song out of the playlist. It stays in the library.
    pub fn remove_from_playlist(&self, id: Uuid, song: Uuid) -> Result<()> {
        self.db().execute("DELETE FROM playlist_song WHERE playlist_id = ?1 AND song_id = ?2", [key(id), key(song)])?;
        Ok(())
    }

    /// Library songs that are not in the playlist yet, by title (the Add Songs sheet).
    pub fn songs_missing_from(&self, id: Uuid) -> Result<Vec<Song>> {
        let sql = format!(
            "SELECT {SONG_COLUMNS} FROM song
             WHERE id NOT IN (SELECT song_id FROM playlist_song WHERE playlist_id = ?1)"
        );
        let mut songs = query_songs(&self.db(), &sql, [key(id)])?;
        songs.sort_by(|a, b| text::standard_compare(&a.title, &b.title));
        Ok(songs)
    }
}

/// The queue reads and saves songs through the library. Errors are reported on
/// stderr: the queue goes on, as the Swift app's `try? context.save()` does.
impl SongStore for Library {
    fn song(&self, id: Uuid) -> Option<SongInfo> {
        let song = report(Library::song(self, id))??;
        let stems = report(self.stems(id))?.iter().filter_map(Stem::kind).collect();
        Some(SongInfo {
            id,
            folder: self.folder(id),
            source_extension: song.source_extension,
            preset: song.preset,
            state: song.state,
            stems,
            title: song.title,
            artist: song.artist,
            duration: song.duration,
        })
    }

    fn song_ids(&self) -> Vec<Uuid> {
        let db = self.db();
        let Ok(mut stmt) = db.prepare_cached("SELECT id FROM song") else {
            return Vec::new();
        };
        let Ok(rows) = stmt.query_map([], |row| read_uuid(row, 0)) else {
            return Vec::new();
        };
        rows.flatten().collect()
    }

    fn set_preset(&self, id: Uuid, preset: SeparationPreset) {
        report(Library::set_preset(self, id, Some(preset)));
    }

    fn set_state(&self, id: Uuid, state: SeparationState, error: Option<String>) {
        report(Library::set_state(self, id, state, error.as_deref()));
    }

    fn replace_stems(&self, id: Uuid, stems: Vec<StemKind>, seconds: f64) {
        report(self.set_separated_stems(id, &stems, seconds));
    }

    fn split_guitar(&self, id: Uuid, parts: Vec<StemKind>) {
        report(Library::split_guitar(self, id, &parts));
    }
}

fn report<T>(result: Result<T>) -> Option<T> {
    result.inspect_err(|error| eprintln!("Separatron library: {error}")).ok()
}

/// A uuid as the library writes it: in capitals, like the song folders.
fn key(id: Uuid) -> String {
    id.as_hyphenated().encode_upper(&mut Uuid::encode_buffer()).to_owned()
}

fn read_uuid(row: &Row<'_>, index: usize) -> rusqlite::Result<Uuid> {
    let raw: String = row.get(index)?;
    Uuid::parse_str(&raw)
        .map_err(|error| rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, Box::new(error)))
}

fn read_song(row: &Row<'_>) -> rusqlite::Result<Song> {
    let state: String = row.get(8)?;
    let preset: Option<String> = row.get(9)?;
    Ok(Song {
        id: read_uuid(row, 0)?,
        title: row.get(1)?,
        artist: row.get(2)?,
        notes: row.get(3)?,
        created_at: row.get(4)?,
        source_file_name: row.get(5)?,
        source_extension: row.get(6)?,
        duration: row.get(7)?,
        // Like the Swift app: an unknown state reads as not separated, an unknown preset as none.
        state: SeparationState::from_raw(&state).unwrap_or(SeparationState::NotSeparated),
        preset: preset.as_deref().and_then(SeparationPreset::from_raw),
        last_error: row.get(10)?,
        processing_seconds: row.get(11)?,
        capo: row.get(12)?,
        bpm: row.get(13)?,
        key_shift: row.get(14)?,
    })
}

fn read_playlist(row: &Row<'_>) -> rusqlite::Result<Playlist> {
    Ok(Playlist { id: read_uuid(row, 0)?, name: row.get(1)?, created_at: row.get(2)? })
}

fn query_songs(db: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<Vec<Song>> {
    let mut statement = db.prepare(sql)?;
    let songs = statement.query_map(params, read_song)?.collect::<rusqlite::Result<_>>()?;
    Ok(songs)
}

fn read_stems(db: &Connection, id: Uuid) -> rusqlite::Result<Vec<Stem>> {
    let mut statement = db.prepare(
        "SELECT stem.kind, volume, pan, is_muted, track_name.name, track_ungrouped.kind IS NOT NULL
         FROM stem LEFT JOIN track_name USING (song_id, kind)
         LEFT JOIN track_ungrouped ON track_ungrouped.song_id = stem.song_id AND track_ungrouped.kind = stem.kind
         WHERE stem.song_id = ?1",
    )?;
    let mut stems = statement
        .query_map([key(id)], |row| {
            Ok(Stem {
                kind_raw: row.get(0)?,
                volume: row.get(1)?,
                pan: row.get(2)?,
                is_muted: row.get(3)?,
                name: row.get(4)?,
                is_ungrouped: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    stems.sort_by_key(|stem| stem.kind().map_or(usize::MAX, StemKind::sort_index));
    Ok(stems)
}

fn delete_stem(db: &Connection, id: Uuid, kind: StemKind) -> rusqlite::Result<()> {
    db.execute("DELETE FROM stem WHERE song_id = ?1 AND kind = ?2", params![key(id), kind.raw_value()])?;
    Ok(())
}

fn read_track_names(db: &Connection, id: Uuid) -> rusqlite::Result<Vec<(String, String)>> {
    let mut statement = db.prepare("SELECT kind, name FROM track_name WHERE song_id = ?1 ORDER BY kind")?;
    statement.query_map([key(id)], |row| Ok((row.get(0)?, row.get(1)?)))?.collect()
}

fn write_track_name(db: &Connection, id: Uuid, kind: &str, name: Option<&str>) -> rusqlite::Result<()> {
    match name {
        Some(name) => db.execute(
            "INSERT OR REPLACE INTO track_name (song_id, kind, name) VALUES (?1, ?2, ?3)",
            params![key(id), kind, name],
        )?,
        None => db.execute("DELETE FROM track_name WHERE song_id = ?1 AND kind = ?2", params![key(id), kind])?,
    };
    Ok(())
}

fn read_ungrouped(db: &Connection, id: Uuid) -> rusqlite::Result<Vec<String>> {
    let mut statement = db.prepare("SELECT kind FROM track_ungrouped WHERE song_id = ?1 ORDER BY kind")?;
    statement.query_map([key(id)], |row| row.get(0))?.collect()
}

fn write_ungrouped(db: &Connection, id: Uuid, kind: &str, ungrouped: bool) -> rusqlite::Result<()> {
    let sql = if ungrouped {
        "INSERT OR IGNORE INTO track_ungrouped (song_id, kind) VALUES (?1, ?2)"
    } else {
        "DELETE FROM track_ungrouped WHERE song_id = ?1 AND kind = ?2"
    };
    db.execute(sql, params![key(id), kind])?;
    Ok(())
}

fn insert_song(db: &Connection, song: &Song) -> rusqlite::Result<()> {
    let sql = format!(
        "INSERT INTO song ({SONG_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"
    );
    db.execute(
        &sql,
        params![
            key(song.id),
            song.title,
            song.artist,
            song.notes,
            song.created_at,
            song.source_file_name,
            song.source_extension,
            song.duration,
            song.state.raw_value(),
            song.preset.map(SeparationPreset::raw_value),
            song.last_error,
            song.processing_seconds,
            song.capo,
            song.bpm,
            song.key_shift,
        ],
    )?;
    Ok(())
}

fn insert_stem(db: &Connection, id: Uuid, stem: &Stem) -> rusqlite::Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO stem (song_id, kind, volume, pan, is_muted) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![key(id), stem.kind_raw, stem.volume, stem.pan, stem.is_muted],
    )?;
    Ok(())
}

/// Adds the songs not in the playlist yet at its end, in the order given.
/// Ids of songs that don't exist are skipped.
fn append_songs(db: &Connection, playlist: Uuid, songs: &[Uuid]) -> rusqlite::Result<()> {
    let mut next: i64 = db.query_row(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_song WHERE playlist_id = ?1",
        [key(playlist)],
        |row| row.get(0),
    )?;
    for song in songs {
        let added = db.execute(
            "INSERT OR IGNORE INTO playlist_song (playlist_id, song_id, position)
             SELECT ?1, id, ?3 FROM song WHERE id = ?2",
            params![key(playlist), key(*song), next],
        )?;
        next += added as i64;
    }
    Ok(())
}
