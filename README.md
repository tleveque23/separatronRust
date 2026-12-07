# Separatron (Rust)

[Version française plus bas](#français)

A port of [Separatron](https://github.com/tleveque23/separatron), the app that splits a song into tracks
(vocals, drums, bass, guitar, piano…) and plays them back together with chords and lyrics, to Rust with a
native UI ([iced](https://iced.rs)), for Windows and Linux (and macOS).

The AI models still run in the Python workers of the original app (`worker/`): audio-separator for the
tracks, lv-chordia for the chords, stable-ts (Whisper) for the lyrics. The app sends them a JSON job on stdin
and reads JSON lines on stdout.

## State

- `crates/separatron-core`: the rules and data logic of the Swift app's `SeparatronKit`, ported module by
  module (presets, worker protocol, chords, lyrics and their editor, printed sheet, peaks, timeline, mix
  rules, library and export names), with all of its unit tests.
- `crates/separatron-app`: a first iced window that shows the separation presets.

Next: run the workers (`tokio::process`), the library database (SQLite), audio playback (cpal, symphonia,
time-stretch), the screens, and installers.

## Build

```sh
cargo test                       # the core's tests
cargo run -p separatron-app      # the window
```

On Linux, the window needs the usual desktop libraries (`libxkbcommon-x11`, Wayland or X11).

## Français

Le portage de Separatron en Rust, avec une interface native (iced), pour Windows et Linux (et macOS).
Les modèles d'IA restent dans les workers Python de l'app d'origine (`worker/`).

- `crates/separatron-core` : la logique de `SeparatronKit` (préréglages, protocole des workers, accords,
  paroles et leur éditeur, feuille imprimée, crêtes, ligne de temps, règles du mixeur, noms de fichiers),
  avec tous ses tests.
- `crates/separatron-app` : une première fenêtre iced.

`cargo test` lance les tests, `cargo run -p separatron-app` ouvre la fenêtre.
