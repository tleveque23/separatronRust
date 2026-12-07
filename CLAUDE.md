# Separatron (Rust)

A port of the Swift/SwiftUI macOS app Separatron (https://github.com/tleveque23/separatron) to Rust, with a
native iced UI, for Windows and Linux first. No Tauri, no web view.

## Layout

- `crates/separatron-core/` rules and data logic, no UI. Port of `Sources/SeparatronKit/` from the Swift
  repo: one module per Swift file, same names in snake_case, same behavior. Tests in `tests/`, ported from
  `Tests/SeparatronKitTests/`. Keep the two in step when porting more.
- `crates/separatron-engine/` the engine, port of the Swift app's `Sources/Separatron/Engine/`:
  `install.rs` (packages per system), `paths.rs` (runtime and models folders, venv layout),
  `process.rs` (runs a tool with tokio, stdout lines, stderr tail, cancel stops its children),
  `runtime.rs` (`EngineRuntime`: install with uv, check, run the workers), `queue.rs` (one song at a time,
  then chords and lyrics; the app reads and saves songs through `SongStore`).
  Tests use `src/bin/fake_worker.rs` and a fake `Engine`. The real install and a Fast separation:
  `SEPARATRON_TEST_RUNTIME=/tmp/sep [SEPARATRON_TEST_AUDIO=song.mp3] cargo test -p separatron-engine --test real_engine -- --ignored --nocapture`.
- `crates/separatron-library/` the song library in SQLite (rusqlite, SQLite bundled), port of the Swift app's
  SwiftData models `Song`, `Stem`, `Playlist` and what `AppModel` does with them. `Library` implements the
  engine's `SongStore`. Schema and migrations in `schema.rs` (`PRAGMA user_version`; add a migration at the end,
  never change one that shipped; a newer file is refused). Ids are uuids in capitals (like the song folders),
  dates are seconds since 1970, states and presets are the Swift raw values. Database
  `<data>/Separatron.sqlite`, songs in `<data>/songs/`; `SEPARATRON_LIBRARY=<file>` uses another one, with its
  songs in `<file>.library/`. Tests in `tests/` (in-memory and on-disk databases, the queue with the library).
- `crates/separatron-audio/` audio, port of the Swift app's `Audio/MultitrackPlayer.swift` and `Exporter.swift`:
  `decode.rs` (`TrackReader`, symphonia, stereo f32, sample-accurate seek), `mix.rs` (gain and pan, atomics the
  audio thread reads), `render.rs` (`Renderer`: mixes the tracks, then the time stretch when the speed isn't
  100 %; no device, shared by the player, the export and the tests), `stretch.rs` (Signalsmith Stretch, MIT,
  headers in `vendor/`, C interface in `csrc/stretch.cpp`, built with `cc`: no bindgen, no libclang),
  `player.rs` (`Player`: cpal output, an audio thread renders 100 ms ahead into an rtrb ring buffer, the
  callback only copies and applies the master volume), `export.rs` (`Exporter`: WAV 24-bit with hound, FLAC
  and AAC through the engine's FFmpeg), `resample.rs` (linear, only for a file or device at another rate).
  Linux builds need the ALSA headers (`libasound2-dev`). Sound on the real device:
  `cargo test -p separatron-audio --test player -- --ignored --nocapture`.
- `crates/separatron-app/` the iced app (binary `separatron`). `player_panel.rs` is a first player for the
  library's songs. Try it with real songs in a test library:
  `SEPARATRON_LIBRARY=/tmp/sep/Separatron.sqlite cargo run -p separatron-library --example import_song -- <song folder> "Title"`,
  then `SEPARATRON_LIBRARY=/tmp/sep/Separatron.sqlite cargo run -p separatron-app`.
- `worker/` the Python workers, copied as-is from the Swift repo's `Worker/`. Their JSON keys are
  camelCase (`workDir`, `stemsDir`, `modelDir`); the serde types in `worker_protocol.rs`, `chords.rs`
  (`ChordJob`) and `lyrics.rs` (`LyricsJob`) must keep them.

## Rules

- Text counts are in characters as people see them (grapheme clusters, `text::char_count`), like Swift's
  `String.count`. Never use byte lengths or `chars().count()` for letters of lyrics.
- Song folders and JSON files stay compatible with the Swift app (`SongFolder`, `chords.json`, `lyrics.json`,
  peaks `SPK1` format).
- Text shown to people is in English in the core; the app will translate it (English and French).

## Engine

- Runtime in `<data>/runtime` (`%LOCALAPPDATA%\Separatron`, `~/.local/share/separatron`), models in `<data>/models`.
  `SEPARATRON_RUNTIME=<folder in the temp folder>` tests a first install. `SEPARATRON_WORKER_DIR` points at the scripts.
- uv is found next to the app, on `PATH`, or in `~/.local/bin`. PyTorch: `uv pip install --torch-backend auto`
  (CUDA with an NVIDIA driver, else CPU); `audio-separator[gpu]` when `nvidia-smi` is found.
- diffq: Windows gets `diffq-fixed` from audio-separator; Linux x86_64 overrides `diffq` away and installs
  `diffq-fixed` (both have cp312 wheels); other Linux builds diffq from source (needs a C compiler).
- FFmpeg comes from imageio-ffmpeg, linked (copied on Windows) into the venv's `bin`/`Scripts`.

## Check

- `cargo fmt`, `cargo clippy --all-targets` (no warnings), `cargo test`.
- `cargo run -p separatron-app` opens the window.

## Plan

1. Core logic and tests (done).
2. Worker orchestration: runtime install with uv, one song at a time, cancel (`tokio::process`) (done; LRCLIB lookup left for the lyrics screens).
3. Library storage (SQLite with rusqlite) replacing SwiftData (done; moving song folders to the trash on delete left for the screens).
4. Audio: decoding (symphonia), multitrack playback (cpal), speed without pitch change (Signalsmith Stretch),
   export (done; the export sheet, peaks and the device choice are left for the screens).
5. Screens: library, mixer with waveforms, chord lane, lyrics and their editor, settings, PDF export.
6. Installers for Windows and Linux.
