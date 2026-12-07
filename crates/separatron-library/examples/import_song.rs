//! Copies a song folder (the Swift app's or this app's: `original.<ext>`, `stems/<kind>.flac`, …) into a
//! test library, to try the player and the screens with real songs:
//!
//! `SEPARATRON_LIBRARY=/tmp/sep/Separatron.sqlite cargo run -p separatron-library --example import_song -- <song folder> "Title" ["Artist"]`
//!
//! Refuses to run without `SEPARATRON_LIBRARY` in the temp folder, so the real library stays untouched.

use separatron_core::{SeparationState, StemKind};
use separatron_library::{Library, LibraryLocation, Song};
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(source), Some(title)) = (args.next(), args.next()) else {
        return Err("usage: import_song <song folder> <title> [artist]".into());
    };
    let artist = args.next().unwrap_or_default();
    let database = std::env::var_os("SEPARATRON_LIBRARY").map(PathBuf::from).ok_or("set SEPARATRON_LIBRARY")?;
    let temp = std::env::temp_dir().canonicalize()?;
    let inside_temp = |path: &Path| {
        path.parent().and_then(|parent| parent.canonicalize().ok()).is_some_and(|parent| {
            parent.starts_with(&temp) || parent.starts_with("/tmp") || parent.starts_with("/private/tmp")
        })
    };
    if !inside_temp(&database) {
        return Err("SEPARATRON_LIBRARY must be in the temp folder".into());
    }
    let library = Library::open(&LibraryLocation::for_database(&database))?;
    let source = Path::new(&source);
    let original = std::fs::read_dir(source)?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.file_stem().is_some_and(|stem| stem == "original"));
    let mut song = Song::new(&title);
    song.artist = artist;
    if let Some(original) = &original {
        song.source_extension = original.extension().unwrap_or_default().to_string_lossy().into_owned();
        song.source_file_name = format!("{title}.{}", song.source_extension);
    }
    let folder = library.folder(song.id);
    copy_folder(source, &folder.path)?;
    let kinds: Vec<StemKind> = StemKind::ALL.into_iter().filter(|kind| folder.stem(*kind).is_file()).collect();
    library.add_song(&song)?;
    if !kinds.is_empty() {
        library.set_separated_stems(song.id, &kinds, 0.0)?;
        library.set_state(song.id, SeparationState::Separated, None)?;
    }
    println!("{} ({} tracks) in {}", song.title, kinds.len(), folder.path.display());
    Ok(())
}

fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)?.flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
