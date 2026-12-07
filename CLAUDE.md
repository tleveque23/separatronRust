# Separatron (Rust)

A port of the Swift/SwiftUI macOS app Separatron (https://github.com/tleveque23/separatron) to Rust, with a
native iced UI, for Windows and Linux first. No Tauri, no web view.

## Layout

- `crates/separatron-core/` rules and data logic, no UI. Port of `Sources/SeparatronKit/` from the Swift
  repo: one module per Swift file, same names in snake_case, same behavior. Tests in `tests/`, ported from
  `Tests/SeparatronKitTests/`. Keep the two in step when porting more.
- `crates/separatron-app/` the iced app (binary `separatron`).
- `worker/` the Python workers, copied as-is from the Swift repo's `Worker/`. Their JSON keys are
  camelCase (`workDir`, `stemsDir`, `modelDir`); the serde types in `worker_protocol.rs`, `chords.rs`
  (`ChordJob`) and `lyrics.rs` (`LyricsJob`) must keep them.

## Rules

- Text counts are in characters as people see them (grapheme clusters, `text::char_count`), like Swift's
  `String.count`. Never use byte lengths or `chars().count()` for letters of lyrics.
- Song folders and JSON files stay compatible with the Swift app (`SongFolder`, `chords.json`, `lyrics.json`,
  peaks `SPK1` format).
- Text shown to people is in English in the core; the app will translate it (English and French).

## Check

- `cargo fmt`, `cargo clippy --all-targets` (no warnings), `cargo test`.
- `cargo run -p separatron-app` opens the window.

## Plan

1. Core logic and tests (done).
2. Worker orchestration: runtime install with uv, one song at a time, cancel (`tokio::process`).
3. Library storage (SQLite with rusqlite) replacing SwiftData.
4. Audio: decoding (symphonia), multitrack playback (cpal), speed without pitch change.
5. Screens: library, mixer with waveforms, chord lane, lyrics and their editor, settings, PDF export.
6. Installers for Windows and Linux.
