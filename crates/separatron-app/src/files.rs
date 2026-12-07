//! File work for the library, run off the window's thread: reading the files to import, copying them
//! into song folders, and setting a deleted song's folder aside until it can't be undone any more.

use separatron_core::{LibraryRules, SeparationPreset, SongFolder};
use separatron_library::{Library, Song};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// A file about to be imported, with the title and artist the import sheet shows.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportDraft {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
}

impl ImportDraft {
    pub fn file_name(&self) -> String {
        self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

/// The audio files among `paths`. Folders are searched (hidden files skipped), files kept as given.
pub fn audio_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            let mut found = Vec::new();
            collect(path, &mut found);
            found.sort();
            files.extend(found);
        } else if path.is_file() {
            files.push(path.clone());
        }
    }
    files
}

fn collect(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            collect(&path, found);
        } else if LibraryRules::is_audio_file(&path) {
            found.push(path);
        }
    }
}

/// A draft per playable file, titled from its tags or its file name; the names of the others.
pub fn make_drafts(paths: &[PathBuf]) -> (Vec<ImportDraft>, Vec<String>) {
    let mut drafts = Vec::new();
    let mut failures = Vec::new();
    for file in audio_files(paths) {
        match separatron_audio::audio_info(&file) {
            Ok(info) => {
                let title = info
                    .title
                    .map(|title| LibraryRules::clean_title(&title))
                    .unwrap_or_else(|| LibraryRules::title_from_file_name(&file_name(&file)));
                drafts.push(ImportDraft { path: file, title, artist: info.artist.unwrap_or_default() });
            }
            Err(_) => failures.push(file_name(&file)),
        }
    }
    (drafts, failures)
}

/// Copies the files into the library and adds a song for each, with the drafts' title and artist.
/// Returns the songs added, and the names of the files that couldn't be.
pub fn import(library: &Library, drafts: &[ImportDraft], preset: Option<SeparationPreset>) -> (Vec<Uuid>, Vec<String>) {
    let mut added = Vec::new();
    let mut failures = Vec::new();
    for draft in drafts {
        let mut song = Song::new(&LibraryRules::clean_title(&draft.title));
        song.artist = LibraryRules::clean_text(&draft.artist);
        song.preset = preset;
        song.source_file_name = draft.file_name();
        song.source_extension =
            draft.path.extension().map(|ext| ext.to_string_lossy().to_lowercase()).unwrap_or_default();
        let folder = library.folder(song.id);
        let destination = folder.original(&song.source_extension);
        let copied = std::fs::create_dir_all(&folder.path)
            .and_then(|_| std::fs::copy(&draft.path, &destination))
            .map_err(|error| error.to_string())
            .and_then(|_| separatron_audio::audio_info(&destination).map_err(|error| error.to_string()));
        match copied {
            Ok(info) => {
                song.duration = info.duration;
                if library.add_song(&song).is_ok() {
                    added.push(song.id);
                    continue;
                }
                let _ = std::fs::remove_dir_all(&folder.path);
                failures.push(draft.file_name());
            }
            Err(_) => {
                let _ = std::fs::remove_dir_all(&folder.path);
                failures.push(draft.file_name());
            }
        }
    }
    (added, failures)
}

/// Where deleted songs' folders wait, so Undo can put them back.
fn deleted_root(root: &Path) -> PathBuf {
    root.join("deleted")
}

/// Moves a deleted song's folder aside. Nothing to move is fine.
pub fn set_aside(root: &Path, id: Uuid) -> std::io::Result<()> {
    let folder = SongFolder::new(root, id).path;
    if !folder.exists() {
        return Ok(());
    }
    let aside = deleted_root(root).join(folder.file_name().unwrap_or_default());
    std::fs::create_dir_all(deleted_root(root))?;
    if aside.exists() {
        std::fs::remove_dir_all(&aside)?;
    }
    std::fs::rename(folder, aside)
}

/// Puts a song's folder back after Undo.
pub fn put_back(root: &Path, id: Uuid) -> std::io::Result<()> {
    let folder = SongFolder::new(root, id).path;
    let aside = deleted_root(root).join(folder.file_name().unwrap_or_default());
    if !aside.exists() {
        return Ok(());
    }
    std::fs::rename(aside, folder)
}

/// Sends the folders set aside to the system's trash (Recycle Bin on Windows). One that can't go
/// there stays aside, and is tried again next time.
pub fn empty_deleted(root: &Path) {
    let Ok(entries) = std::fs::read_dir(deleted_root(root)) else { return };
    let folders: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    for folder in folders {
        let _ = trash::delete(&folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_wav(path: &Path, seconds: f64) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 8_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(path, spec).unwrap();
        for _ in 0..(seconds * 8_000.0) as usize {
            writer.write_sample(0i16).unwrap();
        }
        writer.finalize().unwrap();
    }

    #[test]
    fn folders_are_searched_for_audio_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("album/disc 2")).unwrap();
        write_wav(&dir.path().join("album/b.wav"), 0.1);
        write_wav(&dir.path().join("album/disc 2/a.wav"), 0.1);
        std::fs::write(dir.path().join("album/cover.jpg"), b"jpg").unwrap();
        std::fs::write(dir.path().join("album/.hidden.wav"), b"x").unwrap();
        let files = audio_files(&[dir.path().join("album")]);
        let names: Vec<String> = files.iter().map(|path| file_name(path)).collect();
        assert_eq!(names, ["b.wav", "a.wav"]);
    }

    #[test]
    fn drafts_are_titled_from_the_file_name_and_unreadable_files_are_named() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("01_My  Song.wav"), 0.2);
        std::fs::write(dir.path().join("broken.mp3"), b"not audio").unwrap();
        let (drafts, failures) = make_drafts(&[dir.path().join("01_My  Song.wav"), dir.path().join("broken.mp3")]);
        assert_eq!(drafts.len(), 1);
        assert_eq!(drafts[0].title, "01 My Song");
        assert_eq!(failures, ["broken.mp3"]);
    }

    #[test]
    fn import_copies_the_file_into_a_song_folder() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("Take Five.WAV");
        write_wav(&source, 0.5);
        let library = Library::open_in_memory(&dir.path().join("lib")).unwrap();
        let draft = ImportDraft { path: source, title: " Take  Five ".to_owned(), artist: "Dave  Brubeck".to_owned() };
        let (added, failures) = import(&library, &[draft], Some(SeparationPreset::Fast));
        assert!(failures.is_empty());
        let song = library.song(added[0]).unwrap().unwrap();
        assert_eq!(song.title, "Take Five");
        assert_eq!(song.artist, "Dave Brubeck");
        assert_eq!(song.source_extension, "wav");
        assert_eq!(song.preset, Some(SeparationPreset::Fast));
        assert!((song.duration - 0.5).abs() < 0.01);
        assert!(library.folder(song.id).original("wav").is_file());
    }

    #[test]
    fn a_deleted_songs_folder_waits_aside_until_undo_puts_it_back() {
        let dir = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4();
        let folder = SongFolder::new(dir.path(), id);
        std::fs::create_dir_all(&folder.path).unwrap();
        std::fs::write(folder.original("mp3"), b"x").unwrap();
        set_aside(dir.path(), id).unwrap();
        assert!(!folder.path.exists());
        put_back(dir.path(), id).unwrap();
        assert!(folder.original("mp3").is_file());
    }
}
