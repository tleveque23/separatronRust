//! The database's tables, and the migrations that bring an older file up to date.
//!
//! `PRAGMA user_version` holds the number of migrations applied. Each migration runs
//! in one transaction with the version change, so a file is never half migrated.
//! A file made by a newer app (a higher version) is refused, not changed.
//!
//! Add a migration at the end of `MIGRATIONS`; never change one that shipped.

use crate::LibraryError;
use rusqlite::Connection;

/// Each entry is one version of the schema. Version 1 is the Swift app's models:
/// `Song`, `Stem` (a song's tracks and their mixer settings), and `Playlist`.
///
/// Ids are the uuids in capitals, as the Swift app names the song folders.
/// Dates are seconds since 1970 (UTC). States and presets are the Swift raw values.
const MIGRATIONS: &[&str] = &[
    // 1: songs, tracks, playlists.
    "
    CREATE TABLE song (
        id                 TEXT PRIMARY KEY NOT NULL,
        title              TEXT NOT NULL,
        artist             TEXT NOT NULL DEFAULT '',
        notes              TEXT NOT NULL DEFAULT '',
        created_at         REAL NOT NULL,
        source_file_name   TEXT NOT NULL DEFAULT '',
        source_extension   TEXT NOT NULL DEFAULT '',
        duration           REAL NOT NULL DEFAULT 0,
        state              TEXT NOT NULL DEFAULT 'notSeparated',
        preset             TEXT,
        last_error         TEXT,
        processing_seconds REAL
    ) STRICT;

    CREATE TABLE stem (
        song_id  TEXT NOT NULL REFERENCES song(id) ON DELETE CASCADE,
        kind     TEXT NOT NULL,
        volume   REAL NOT NULL DEFAULT 1,
        pan      REAL NOT NULL DEFAULT 0,
        is_muted INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (song_id, kind)
    ) STRICT;

    CREATE TABLE playlist (
        id         TEXT PRIMARY KEY NOT NULL,
        name       TEXT NOT NULL,
        created_at REAL NOT NULL
    ) STRICT;

    CREATE TABLE playlist_song (
        playlist_id TEXT NOT NULL REFERENCES playlist(id) ON DELETE CASCADE,
        song_id     TEXT NOT NULL REFERENCES song(id) ON DELETE CASCADE,
        position    INTEGER NOT NULL,
        PRIMARY KEY (playlist_id, song_id)
    ) STRICT;

    CREATE INDEX playlist_song_by_song ON playlist_song(song_id);
    ",
    // 2: the capo's fret on each song, 0 without one.
    "
    ALTER TABLE song ADD COLUMN capo INTEGER NOT NULL DEFAULT 0 CHECK (capo BETWEEN 0 AND 11);
    ",
    // 3: the tempo the person set, in beats per minute; NULL: the tempo found (beats.json).
    "
    ALTER TABLE song ADD COLUMN bpm REAL CHECK (bpm IS NULL OR bpm BETWEEN 30 AND 300);
    ",
    // 4: the capo down to -4, for a guitar tuned lower. SQLite can't change a CHECK: a new column takes the old
    // one's values and name. The table itself stays, so nothing that refers to its songs is deleted.
    "
    ALTER TABLE song ADD COLUMN new_capo INTEGER NOT NULL DEFAULT 0 CHECK (new_capo BETWEEN -4 AND 11);
    UPDATE song SET new_capo = capo;
    ALTER TABLE song DROP COLUMN capo;
    ALTER TABLE song RENAME COLUMN new_capo TO capo;
    ",
    // 5: the names the person gives to tracks, by kind of track. Apart from `stem`, whose rows a separation
    // or a split of the guitars replaces.
    "
    CREATE TABLE track_name (
        song_id TEXT NOT NULL REFERENCES song(id) ON DELETE CASCADE,
        kind    TEXT NOT NULL,
        name    TEXT NOT NULL,
        PRIMARY KEY (song_id, kind)
    ) STRICT;
    ",
    // 6: the tracks the person took out of their group (Drums, Guitars), by kind of track.
    "
    CREATE TABLE track_ungrouped (
        song_id TEXT NOT NULL REFERENCES song(id) ON DELETE CASCADE,
        kind    TEXT NOT NULL,
        PRIMARY KEY (song_id, kind)
    ) STRICT;
    ",
    // 7: how far the song is moved from its own key, in semitones; 0 as recorded.
    "
    ALTER TABLE song ADD COLUMN key_shift INTEGER NOT NULL DEFAULT 0 CHECK (key_shift BETWEEN -6 AND 6);
    ",
];

/// The schema version this app writes.
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

/// The version of the schema in the file: 0 for a new file.
pub fn version(connection: &Connection) -> rusqlite::Result<i64> {
    connection.pragma_query_value(None, "user_version", |row| row.get(0))
}

/// Applies the migrations the file lacks, each in its own transaction.
pub fn migrate(connection: &mut Connection) -> Result<(), LibraryError> {
    let found = version(connection)?;
    if !(0..=SCHEMA_VERSION).contains(&found) {
        return Err(LibraryError::NewerSchema { found, known: SCHEMA_VERSION });
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(found as usize) {
        let transaction = connection.transaction()?;
        transaction.execute_batch(sql)?;
        transaction.pragma_update(None, "user_version", index as i64 + 1)?;
        transaction.commit()?;
    }
    Ok(())
}
