use rusqlite::Connection;
use separatron_core::{SeparationPreset, SeparationState, StemKind};
use separatron_engine::SongStore;
use separatron_library::{Library, LibraryError, LibraryLocation, SCHEMA_VERSION, Song, Stem, schema};
use uuid::Uuid;

fn library() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open_in_memory(dir.path()).unwrap();
    (dir, library)
}

fn song(library: &Library, title: &str, created_at: f64) -> Song {
    let mut song = Song::new(title);
    song.created_at = created_at;
    song.source_extension = "mp3".to_owned();
    song.source_file_name = format!("{title}.mp3");
    song.duration = 180.5;
    library.add_song(&song).unwrap();
    song
}

#[test]
fn a_new_file_gets_the_whole_schema_and_opens_again() {
    let dir = tempfile::tempdir().unwrap();
    let location = LibraryLocation::for_database(&dir.path().join("Separatron.sqlite"));
    assert_eq!(location.root, dir.path().join("Separatron.library"));
    let id = {
        let library = Library::open(&location).unwrap();
        song(&library, "Take Five", 1.0).id
    };
    assert!(location.root.is_dir());
    let library = Library::open(&location).unwrap();
    assert_eq!(library.song(id).unwrap().unwrap().title, "Take Five");
    let connection = Connection::open(&location.database).unwrap();
    assert_eq!(schema::version(&connection).unwrap(), SCHEMA_VERSION);
}

#[test]
fn a_file_from_a_newer_app_is_refused_and_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("newer.sqlite");
    let connection = Connection::open(&file).unwrap();
    connection.pragma_update(None, "user_version", SCHEMA_VERSION + 1).unwrap();
    drop(connection);
    match Library::open(&LibraryLocation::for_database(&file)) {
        Err(LibraryError::NewerSchema { found, known }) => {
            assert_eq!((found, known), (SCHEMA_VERSION + 1, SCHEMA_VERSION));
        }
        other => panic!("expected NewerSchema, got {:?}", other.err()),
    }
    let connection = Connection::open(&file).unwrap();
    let tables: i64 = connection.query_row("SELECT COUNT(*) FROM sqlite_master", [], |row| row.get(0)).unwrap();
    assert_eq!(tables, 0);
}

#[test]
fn every_field_of_a_song_round_trips() {
    let (_dir, library) = library();
    let mut original = song(&library, "Été indien", 1_700_000_000.25);
    original.artist = "Joe Dassin".to_owned();
    original.notes = "Capo 2\nIntro x2".to_owned();
    original.state = SeparationState::Failed;
    original.preset = Some(SeparationPreset::Maximum);
    original.last_error = Some("Out of memory".to_owned());
    original.processing_seconds = Some(42.5);
    original.capo = 4;
    original.bpm = Some(92.5);
    original.key_shift = -3;
    library.update_song(&original).unwrap();
    assert_eq!(library.song(original.id).unwrap(), Some(original.clone()));
    assert_eq!(library.songs().unwrap(), vec![original]);
}

#[test]
fn ids_are_saved_in_capitals_like_the_song_folders() {
    let (_dir, library) = library();
    let song = song(&library, "A", 1.0);
    let folder = library.folder(song.id);
    let name = folder.path.file_name().unwrap().to_str().unwrap().to_owned();
    assert_eq!(name, name.to_uppercase());
    assert_eq!(folder.path, library.root().join("songs").join(&name));
}

#[test]
fn unknown_states_and_presets_read_as_the_swift_app_reads_them() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lib.sqlite");
    let location = LibraryLocation::for_database(&file);
    let id = song(&Library::open(&location).unwrap(), "A", 1.0).id;
    let connection = Connection::open(&file).unwrap();
    connection.execute("UPDATE song SET state = 'exploded', preset = 'huge'", []).unwrap();
    drop(connection);
    let read = Library::open(&location).unwrap().song(id).unwrap().unwrap();
    assert_eq!(read.state, SeparationState::NotSeparated);
    assert_eq!(read.preset, None);
}

#[test]
fn songs_come_oldest_first_and_search_ignores_case_and_accents() {
    let (_dir, library) = library();
    let late = song(&library, "Zombie", 30.0);
    let early = song(&library, "Été indien", 10.0);
    let mut middle = song(&library, "Africa", 20.0);
    middle.artist = "Toto".to_owned();
    library.update_song(&middle).unwrap();
    let titles: Vec<String> = library.songs().unwrap().into_iter().map(|song| song.title).collect();
    assert_eq!(titles, ["Été indien", "Africa", "Zombie"]);
    assert_eq!(library.search("ete").unwrap(), vec![early]);
    assert_eq!(library.search("toto afr").unwrap(), vec![middle]);
    assert_eq!(library.search("").unwrap().len(), 3);
    assert!(library.search("nothing").unwrap().is_empty());
    assert!(late.is_recent(30.0 + 6.0 * 24.0 * 3_600.0));
    assert!(!late.is_recent(30.0 + 8.0 * 24.0 * 3_600.0));
}

#[test]
fn editing_cleans_the_title_and_artist() {
    let (_dir, library) = library();
    let id = song(&library, "A", 1.0).id;
    library.edit_song(id, "  ", "  Miles   Davis ").unwrap();
    let edited = library.song(id).unwrap().unwrap();
    assert_eq!(edited.title, "Untitled");
    assert_eq!(edited.artist, "Miles Davis");
    library.set_notes(id, "Swing").unwrap();
    assert_eq!(library.song(id).unwrap().unwrap().notes, "Swing");
    let mut other = song(&library, "B", 2.0);
    other.artist = String::new();
    library.update_song(&other).unwrap();
    assert_eq!(library.artists().unwrap(), ["Miles Davis"]);
}

#[test]
fn a_separation_replaces_the_tracks_in_mixer_order_with_fresh_settings() {
    let (_dir, library) = library();
    let id = song(&library, "A", 1.0).id;
    library.set_separated_stems(id, &[StemKind::Vocals, StemKind::Bass], 10.0).unwrap();
    let mut vocals = library.stems(id).unwrap().into_iter().find(|stem| stem.kind() == Some(StemKind::Vocals)).unwrap();
    vocals.volume = 0.25;
    vocals.pan = -0.5;
    vocals.is_muted = true;
    library.update_stem(id, &vocals).unwrap();
    assert!(library.stems(id).unwrap().contains(&vocals));

    let kinds = SeparationPreset::Standard.final_stems();
    let mut shuffled = kinds.clone();
    shuffled.reverse();
    library.set_separated_stems(id, &shuffled, 61.5).unwrap();
    let stems = library.stems(id).unwrap();
    assert_eq!(stems.iter().map(|stem| stem.kind().unwrap()).collect::<Vec<_>>(), kinds);
    assert!(stems.iter().all(|stem| *stem == Stem::new(stem.kind().unwrap())));
    assert_eq!(library.song(id).unwrap().unwrap().processing_seconds, Some(61.5));
}

#[test]
fn tracks_mute_one_by_one_or_all_together() {
    let (_dir, library) = library();
    let id = song(&library, "A", 1.0).id;
    library.set_separated_stems(id, &[StemKind::Vocals, StemKind::Drums, StemKind::Bass], 1.0).unwrap();
    library.set_muted(id, Some(&[StemKind::Drums]), true).unwrap();
    let muted: Vec<StemKind> =
        library.stems(id).unwrap().iter().filter(|stem| stem.is_muted).filter_map(Stem::kind).collect();
    assert_eq!(muted, [StemKind::Drums]);
    library.set_muted(id, None, true).unwrap();
    assert!(library.stems(id).unwrap().iter().all(|stem| stem.is_muted));
    library.set_muted(id, None, false).unwrap();
    assert!(library.stems(id).unwrap().iter().all(|stem| !stem.is_muted));
}

#[test]
fn a_track_kind_this_version_doesnt_know_is_kept_and_sorted_last() {
    let (_dir, library) = library();
    let id = song(&library, "A", 1.0).id;
    library.set_separated_stems(id, &[StemKind::Bass], 1.0).unwrap();
    let mut future = Stem::new(StemKind::Bass);
    future.kind_raw = "theremin".to_owned();
    let deleted = library.delete_song(id).unwrap().unwrap();
    let mut with_future = deleted.clone();
    with_future.stems.insert(0, future.clone());
    library.restore_song(&with_future).unwrap();
    let stems = library.stems(id).unwrap();
    assert_eq!(stems.last(), Some(&future));
    assert_eq!(future.title(), "theremin");
    // The queue only sees the kinds it knows.
    assert_eq!(SongStore::song(&library, id).unwrap().stems, [StemKind::Bass]);
}

#[test]
fn playlists_keep_their_order_and_skip_songs_already_in() {
    let (_dir, library) = library();
    let a = song(&library, "A", 1.0).id;
    let b = song(&library, "B", 2.0).id;
    let c = song(&library, "C", 3.0).id;
    let list = library.new_playlist("Untitled Playlist", &[c, a]).unwrap();
    assert_eq!(list.name, "Untitled Playlist");
    library.add_to_playlist(list.id, &[a, b, Uuid::new_v4()]).unwrap();
    let titles = |id| library.playlist_songs(id).unwrap().into_iter().map(|song| song.title).collect::<Vec<_>>();
    assert_eq!(titles(list.id), ["C", "A", "B"]);
    library.remove_from_playlist(list.id, a).unwrap();
    assert_eq!(titles(list.id), ["C", "B"]);
    library.add_to_playlist(list.id, &[a]).unwrap();
    assert_eq!(titles(list.id), ["C", "B", "A"]);
    assert_eq!(library.songs().unwrap().len(), 3, "the songs stay in the library");
}

#[test]
fn new_playlists_get_a_free_name_and_blank_renames_keep_the_old_one() {
    let (_dir, library) = library();
    let first = library.new_playlist("Untitled Playlist", &[]).unwrap();
    let second = library.new_playlist("Untitled Playlist", &[]).unwrap();
    assert_eq!(second.name, "Untitled Playlist 2");
    assert_eq!(library.rename_playlist(first.id, "  Gig   Friday ").unwrap().as_deref(), Some("Gig Friday"));
    assert_eq!(library.rename_playlist(first.id, "   ").unwrap().as_deref(), Some("Gig Friday"));
    let names: Vec<String> = library.playlists().unwrap().into_iter().map(|list| list.name).collect();
    assert_eq!(names, ["Gig Friday", "Untitled Playlist 2"]);
    library.delete_playlist(first.id).unwrap();
    assert_eq!(library.playlists().unwrap(), vec![second]);
}

#[test]
fn deleting_a_playlist_keeps_its_songs() {
    let (_dir, library) = library();
    let a = song(&library, "A", 1.0).id;
    let list = library.new_playlist("Set", &[a]).unwrap();
    assert_eq!(library.playlists_of(a).unwrap(), vec![list.clone()]);
    library.delete_playlist(list.id).unwrap();
    assert!(library.song(a).unwrap().is_some());
    assert!(library.playlists_of(a).unwrap().is_empty());
}

#[test]
fn the_add_songs_sheet_lists_the_songs_missing_by_title() {
    let (_dir, library) = library();
    let zebra = song(&library, "zebra", 1.0).id;
    song(&library, "Apple", 2.0);
    song(&library, "Été", 3.0);
    let list = library.new_playlist("Set", &[zebra]).unwrap();
    let titles: Vec<String> = library.songs_missing_from(list.id).unwrap().into_iter().map(|song| song.title).collect();
    assert_eq!(titles, ["Apple", "Été"]);
}

#[test]
fn undo_puts_a_deleted_song_back_with_its_tracks_and_playlist_places() {
    let (_dir, library) = library();
    let a = song(&library, "A", 1.0).id;
    let b = song(&library, "B", 2.0).id;
    let c = song(&library, "C", 3.0).id;
    let list = library.new_playlist("Set", &[a, b, c]).unwrap();
    let gone = library.new_playlist("Gone", &[b]).unwrap();
    library.set_separated_stems(b, &[StemKind::Vocals, StemKind::Drums], 5.0).unwrap();
    library.set_muted(b, Some(&[StemKind::Drums]), true).unwrap();
    library.set_state(b, SeparationState::Separating, None).unwrap();
    let before_stems = library.stems(b).unwrap();

    let deleted = library.delete_song(b).unwrap().unwrap();
    assert!(library.song(b).unwrap().is_none());
    assert!(library.stems(b).unwrap().is_empty());
    assert_eq!(library.playlist_songs(list.id).unwrap().len(), 2);
    assert!(library.delete_song(b).unwrap().is_none());
    // A separation stopped by the deletion comes back as not separated.
    assert_eq!(deleted.song.state, SeparationState::NotSeparated);

    library.delete_playlist(gone.id).unwrap();
    library.add_to_playlist(list.id, &[a]).unwrap();
    library.restore_song(&deleted).unwrap();
    assert_eq!(library.song(b).unwrap().unwrap(), deleted.song);
    assert_eq!(library.stems(b).unwrap(), before_stems);
    let titles: Vec<String> = library.playlist_songs(list.id).unwrap().into_iter().map(|song| song.title).collect();
    assert_eq!(titles, ["A", "B", "C"]);
    assert_eq!(library.playlists_of(b).unwrap(), vec![list]);
}

#[test]
fn the_queue_reads_and_saves_songs_through_the_library() {
    let (_dir, library) = library();
    let mut record = song(&library, "Take Five", 1.0);
    record.artist = "Dave Brubeck".to_owned();
    library.update_song(&record).unwrap();
    let id = record.id;
    assert_eq!(library.song_ids(), vec![id]);

    library.set_preset(id, Some(SeparationPreset::Fast)).unwrap();
    SongStore::set_state(&library, id, SeparationState::Failed, Some("No GPU".to_owned()));
    let read = library.song(id).unwrap().unwrap();
    assert_eq!((read.state, read.last_error.as_deref()), (SeparationState::Failed, Some("No GPU")));
    SongStore::set_state(&library, id, SeparationState::Separated, None);
    assert_eq!(library.song(id).unwrap().unwrap().last_error, None);
    SongStore::set_preset(&library, id, SeparationPreset::Maximum);
    SongStore::replace_stems(&library, id, vec![StemKind::Vocals, StemKind::Instrumental], 12.0);

    let info = SongStore::song(&library, id).unwrap();
    assert_eq!(info.folder, library.folder(id));
    assert_eq!(info.source_extension, "mp3");
    assert_eq!(info.preset, Some(SeparationPreset::Maximum));
    assert_eq!(info.state, SeparationState::Separated);
    assert_eq!(info.stems, [StemKind::Vocals, StemKind::Instrumental]);
    assert_eq!((info.title.as_str(), info.artist.as_str(), info.duration), ("Take Five", "Dave Brubeck", 180.5));
    assert_eq!(library.song(id).unwrap().unwrap().processing_seconds, Some(12.0));

    library.delete_song(id).unwrap();
    assert!(SongStore::song(&library, id).is_none());
    assert!(library.song_ids().is_empty());
}

#[test]
fn the_library_is_shared_between_threads() {
    let (_dir, library) = library();
    let library = std::sync::Arc::new(library);
    let threads: Vec<_> = (0..8)
        .map(|index| {
            let library = std::sync::Arc::clone(&library);
            std::thread::spawn(move || song(&library, &format!("Song {index}"), index as f64).id)
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    assert_eq!(library.songs().unwrap().len(), 8);
}

#[test]
fn the_capo_is_kept_with_the_song_and_stays_on_the_neck() {
    let (_dir, library) = library();
    let id = song(&library, "Capo", 1.0).id;
    assert_eq!(library.song(id).unwrap().unwrap().capo, 0);
    library.set_capo(id, 3).unwrap();
    assert_eq!(library.song(id).unwrap().unwrap().capo, 3);
    library.set_capo(id, 40).unwrap();
    assert_eq!(library.song(id).unwrap().unwrap().capo, 11);
    // Below 0, a guitar tuned lower.
    library.set_capo(id, -4).unwrap();
    assert_eq!(library.song(id).unwrap().unwrap().capo, -4);
    library.set_capo(id, -9).unwrap();
    assert_eq!(library.song(id).unwrap().unwrap().capo, -4);
}

#[test]
fn the_key_is_kept_with_the_song_and_stays_in_range() {
    let (_dir, library) = library();
    let id = song(&library, "Key", 1.0).id;
    let shift = |library: &Library| library.song(id).unwrap().unwrap().key_shift;
    assert_eq!(shift(&library), 0);
    for (asked, kept) in [(2, 2), (40, 6), (-40, -6), (0, 0)] {
        library.set_key_shift(id, asked).unwrap();
        assert_eq!(shift(&library), kept, "{asked}");
    }
    // Up a tone with the capo on 3: the chords as recorded, one semitone lower.
    library.set_capo(id, 3).unwrap();
    library.set_key_shift(id, 2).unwrap();
    assert_eq!(library.song(id).unwrap().unwrap().chord_offset(), 1);
}

#[test]
fn the_tempo_set_is_kept_with_the_song_and_stays_in_range() {
    let (_dir, library) = library();
    let id = song(&library, "Tempo", 1.0).id;
    assert_eq!(library.song(id).unwrap().unwrap().bpm, None);
    library.set_bpm(id, Some(92.54)).unwrap();
    assert_eq!(library.song(id).unwrap().unwrap().bpm, Some(92.5));
    library.set_bpm(id, Some(900.0)).unwrap();
    assert_eq!(library.song(id).unwrap().unwrap().bpm, Some(300.0));
    library.set_bpm(id, None).unwrap();
    assert_eq!(library.song(id).unwrap().unwrap().bpm, None);
}

#[test]
fn a_library_from_before_the_capo_opens_with_no_capo_on_its_songs() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("v1.sqlite");
    let connection = Connection::open(&file).unwrap();
    // The song table as version 1 made it, with one song.
    connection
        .execute_batch(
            "CREATE TABLE song (
                id TEXT PRIMARY KEY NOT NULL, title TEXT NOT NULL, artist TEXT NOT NULL DEFAULT '',
                notes TEXT NOT NULL DEFAULT '', created_at REAL NOT NULL, source_file_name TEXT NOT NULL DEFAULT '',
                source_extension TEXT NOT NULL DEFAULT '', duration REAL NOT NULL DEFAULT 0,
                state TEXT NOT NULL DEFAULT 'notSeparated', preset TEXT, last_error TEXT, processing_seconds REAL
            ) STRICT;
            INSERT INTO song (id, title, created_at) VALUES ('0F6B4D8E-2C1A-4B7E-9D3F-5A6C7B8D9E0F', 'Vieux', 1.0);",
        )
        .unwrap();
    connection.pragma_update(None, "user_version", 1).unwrap();
    drop(connection);
    let library = Library::open(&LibraryLocation::for_database(&file)).unwrap();
    let songs = library.songs().unwrap();
    assert_eq!(songs.len(), 1);
    assert_eq!((songs[0].title.as_str(), songs[0].capo, songs[0].bpm), ("Vieux", 0, None));
    drop(library);
    assert_eq!(schema::version(&Connection::open(&file).unwrap()).unwrap(), SCHEMA_VERSION);
}

/// The database as 1.4.0 wrote it (version 3), where the capo stopped at 0.
const VERSION_3: &str = "
    CREATE TABLE song (
        id TEXT PRIMARY KEY NOT NULL, title TEXT NOT NULL, artist TEXT NOT NULL DEFAULT '',
        notes TEXT NOT NULL DEFAULT '', created_at REAL NOT NULL, source_file_name TEXT NOT NULL DEFAULT '',
        source_extension TEXT NOT NULL DEFAULT '', duration REAL NOT NULL DEFAULT 0,
        state TEXT NOT NULL DEFAULT 'notSeparated', preset TEXT, last_error TEXT, processing_seconds REAL
    ) STRICT;
    CREATE TABLE stem (
        song_id TEXT NOT NULL REFERENCES song(id) ON DELETE CASCADE, kind TEXT NOT NULL,
        volume REAL NOT NULL DEFAULT 1, pan REAL NOT NULL DEFAULT 0, is_muted INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (song_id, kind)
    ) STRICT;
    CREATE TABLE playlist (id TEXT PRIMARY KEY NOT NULL, name TEXT NOT NULL, created_at REAL NOT NULL) STRICT;
    CREATE TABLE playlist_song (
        playlist_id TEXT NOT NULL REFERENCES playlist(id) ON DELETE CASCADE,
        song_id TEXT NOT NULL REFERENCES song(id) ON DELETE CASCADE, position INTEGER NOT NULL,
        PRIMARY KEY (playlist_id, song_id)
    ) STRICT;
    CREATE INDEX playlist_song_by_song ON playlist_song(song_id);
    ALTER TABLE song ADD COLUMN capo INTEGER NOT NULL DEFAULT 0 CHECK (capo BETWEEN 0 AND 11);
    ALTER TABLE song ADD COLUMN bpm REAL CHECK (bpm IS NULL OR bpm BETWEEN 30 AND 300);
    INSERT INTO song (id, title, artist, notes, created_at, source_file_name, source_extension, duration, state,
                      preset, processing_seconds, capo, bpm)
        VALUES ('0F6B4D8E-2C1A-4B7E-9D3F-5A6C7B8D9E0F', 'Vieux', 'Moi', 'Note', 1.5, 'vieux.mp3', 'mp3', 61.0,
                'separated', 'standard', 12.0, 3, 92.5),
               ('1F6B4D8E-2C1A-4B7E-9D3F-5A6C7B8D9E0F', 'Autre', '', '', 2.0, '', '', 0, 'notSeparated',
                NULL, NULL, 0, NULL);
    INSERT INTO stem VALUES ('0F6B4D8E-2C1A-4B7E-9D3F-5A6C7B8D9E0F', 'vocals', 0.5, -0.25, 1),
                            ('0F6B4D8E-2C1A-4B7E-9D3F-5A6C7B8D9E0F', 'bass', 1, 0, 0);
    INSERT INTO playlist VALUES ('2F6B4D8E-2C1A-4B7E-9D3F-5A6C7B8D9E0F', 'Liste', 3.0);
    INSERT INTO playlist_song VALUES ('2F6B4D8E-2C1A-4B7E-9D3F-5A6C7B8D9E0F', '0F6B4D8E-2C1A-4B7E-9D3F-5A6C7B8D9E0F', 0),
                                     ('2F6B4D8E-2C1A-4B7E-9D3F-5A6C7B8D9E0F', '1F6B4D8E-2C1A-4B7E-9D3F-5A6C7B8D9E0F', 1);
    PRAGMA user_version = 3;";

#[test]
fn a_library_from_before_the_negative_capo_keeps_everything() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("v3.sqlite");
    Connection::open(&file).unwrap().execute_batch(VERSION_3).unwrap();
    let library = Library::open(&LibraryLocation::for_database(&file)).unwrap();
    let id = uuid::Uuid::parse_str("0F6B4D8E-2C1A-4B7E-9D3F-5A6C7B8D9E0F").unwrap();
    let song = library.song(id).unwrap().unwrap();
    assert_eq!((song.title.as_str(), song.artist.as_str(), song.notes.as_str()), ("Vieux", "Moi", "Note"));
    assert_eq!((song.created_at, song.duration, song.processing_seconds), (1.5, 61.0, Some(12.0)));
    assert_eq!((song.source_file_name.as_str(), song.source_extension.as_str()), ("vieux.mp3", "mp3"));
    assert_eq!((song.state, song.preset), (SeparationState::Separated, Some(SeparationPreset::Standard)));
    assert_eq!((song.capo, song.bpm, song.key_shift), (3, Some(92.5), 0));
    let stems = library.stems(id).unwrap();
    assert_eq!(stems.len(), 2);
    let vocals = stems.iter().find(|stem| stem.kind_raw == "vocals").unwrap();
    assert_eq!((vocals.volume, vocals.pan, vocals.is_muted), (0.5, -0.25, true));
    let playlists = library.playlists().unwrap();
    assert_eq!(playlists.len(), 1);
    let titles: Vec<String> =
        library.playlist_songs(playlists[0].id).unwrap().into_iter().map(|song| song.title).collect();
    assert_eq!(titles, ["Vieux", "Autre"]);
    library.set_capo(id, -4).unwrap();
    assert_eq!(library.song(id).unwrap().unwrap().capo, -4);
    drop(library);

    let connection = Connection::open(&file).unwrap();
    assert_eq!(schema::version(&connection).unwrap(), SCHEMA_VERSION);
    let count = |sql: &str| connection.query_row(sql, [], |row| row.get::<_, i64>(0)).unwrap();
    assert_eq!(count("SELECT count(*) FROM pragma_foreign_key_check"), 0);
    assert_eq!(count("SELECT count(*) FROM pragma_foreign_key_list('stem') WHERE \"table\" = 'song'"), 1);
    assert_eq!(count("SELECT count(*) FROM sqlite_master WHERE name = 'playlist_song_by_song'"), 1);
    // The limits still hold in the file itself.
    for wrong in ["capo = -5", "capo = 12", "capo = NULL", "bpm = 900", "key_shift = 7", "key_shift = -7"] {
        assert!(connection.execute(&format!("UPDATE song SET {wrong}"), []).is_err(), "{wrong}");
    }
    // Deleting a song still takes its tracks and its place in the playlist.
    connection.pragma_update(None, "foreign_keys", true).unwrap();
    connection.execute("DELETE FROM song WHERE title = 'Vieux'", []).unwrap();
    assert_eq!((count("SELECT count(*) FROM stem"), count("SELECT count(*) FROM playlist_song")), (0, 1));
}

#[test]
fn a_split_guitar_keeps_its_place_and_its_settings_and_can_be_joined() {
    let (_dir, library) = library();
    let id = song(&library, "Mother", 1.0).id;
    library.set_separated_stems(id, &[StemKind::Vocals, StemKind::Guitar, StemKind::Other], 10.0).unwrap();
    let mut guitar = Stem::new(StemKind::Guitar);
    (guitar.volume, guitar.pan) = (0.6, -0.5);
    library.update_stem(id, &guitar).unwrap();
    let kinds =
        |library: &Library| -> Vec<StemKind> { library.stems(id).unwrap().iter().filter_map(Stem::kind).collect() };

    assert!(!library.join_guitars(id).unwrap(), "nothing to join");
    assert!(!library.split_guitar(id, &[]).unwrap());
    assert!(library.split_guitar(id, &[StemKind::AcousticGuitar, StemKind::ElectricGuitar]).unwrap());
    let split = [StemKind::Vocals, StemKind::AcousticGuitar, StemKind::ElectricGuitar, StemKind::Other];
    let mut sorted = split.to_vec();
    sorted.sort_by_key(|kind| kind.sort_index());
    assert_eq!(kinds(&library), sorted);
    for stem in library.stems(id).unwrap().iter().filter(|stem| stem.kind().unwrap().is_guitar_part()) {
        assert_eq!((stem.volume, stem.pan, stem.is_muted), (0.6, -0.5, false));
    }
    assert!(!library.split_guitar(id, &[StemKind::AcousticGuitar]).unwrap(), "already split");

    assert!(library.join_guitars(id).unwrap());
    let joined = library.stems(id).unwrap().into_iter().find(|stem| stem.kind() == Some(StemKind::Guitar)).unwrap();
    assert_eq!((joined.volume, joined.pan), (0.6, -0.5));
    assert!(!kinds(&library).iter().any(|kind| kind.is_guitar_part()));
}

#[test]
fn a_track_keeps_the_name_given_through_everything() {
    let (_dir, library) = library();
    let id = song(&library, "Mother", 1.0).id;
    let stems = [StemKind::Vocals, StemKind::Guitar];
    library.set_separated_stems(id, &stems, 10.0).unwrap();
    library.rename_track(id, StemKind::Guitar, "  David’s   guitar ").unwrap();
    let name = |kind| library.stems(id).unwrap().into_iter().find(|stem| stem.kind() == Some(kind)).unwrap().name;
    assert_eq!(name(StemKind::Guitar).as_deref(), Some("David’s guitar"));
    assert_eq!(name(StemKind::Vocals), None);

    library.split_guitar(id, &[StemKind::AcousticGuitar, StemKind::ElectricGuitar]).unwrap();
    assert_eq!(library.track_name(id, StemKind::Guitar).unwrap().as_deref(), Some("David’s guitar"));
    library.rename_track(id, StemKind::ElectricGuitar, "Solo").unwrap();
    library.join_guitars(id).unwrap();
    assert_eq!(name(StemKind::Guitar).as_deref(), Some("David’s guitar"));

    library.set_separated_stems(id, &stems, 10.0).unwrap();
    assert_eq!(name(StemKind::Guitar).as_deref(), Some("David’s guitar"), "a new separation keeps it");
    let deleted = library.delete_song(id).unwrap().unwrap();
    library.restore_song(&deleted).unwrap();
    assert_eq!(name(StemKind::Guitar).as_deref(), Some("David’s guitar"));
    assert_eq!(library.track_name(id, StemKind::ElectricGuitar).unwrap().as_deref(), Some("Solo"));

    library.rename_track(id, StemKind::Guitar, "  ").unwrap();
    assert_eq!(name(StemKind::Guitar), None, "an empty name gives its own back");
    library.rename_track(id, StemKind::Guitar, &"é".repeat(90)).unwrap();
    assert_eq!(name(StemKind::Guitar).unwrap().chars().count(), 60);
}

#[test]
fn a_track_taken_out_of_its_group_stays_out_until_it_is_put_back() {
    let (_dir, library) = library();
    let id = song(&library, "Mother", 1.0).id;
    let kinds = [StemKind::Kick, StemKind::Snare, StemKind::Guitar];
    library.set_separated_stems(id, &kinds, 10.0).unwrap();
    let out = || -> Vec<StemKind> {
        library.stems(id).unwrap().iter().filter(|stem| stem.is_ungrouped).filter_map(Stem::kind).collect()
    };
    assert_eq!(out(), []);
    library.set_ungrouped(id, &[StemKind::Snare], true).unwrap();
    library.set_ungrouped(id, &[StemKind::Snare], true).unwrap();
    assert_eq!(out(), [StemKind::Snare]);
    library.set_separated_stems(id, &kinds, 10.0).unwrap();
    assert_eq!(out(), [StemKind::Snare], "a new separation keeps it");
    let deleted = library.delete_song(id).unwrap().unwrap();
    library.restore_song(&deleted).unwrap();
    assert_eq!(out(), [StemKind::Snare], "Undo too");
    library.set_ungrouped(id, &[StemKind::Kick, StemKind::Snare], false).unwrap();
    assert_eq!(out(), []);

    // The guitars joined, then split again: all in their group.
    let parts = [StemKind::AcousticGuitar, StemKind::ElectricGuitar];
    library.split_guitar(id, &parts).unwrap();
    library.set_ungrouped(id, &[StemKind::ElectricGuitar], true).unwrap();
    assert_eq!(out(), [StemKind::ElectricGuitar]);
    library.join_guitars(id).unwrap();
    library.split_guitar(id, &parts).unwrap();
    assert_eq!(out(), []);
}
