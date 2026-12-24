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
  then the beats (`beats.json`, Beat This!, `worker/separatron_beats.py`), chords and lyrics, their workers' `progress` events in `QueueSnapshot::analysis_progress`; the app reads and saves songs through `SongStore`), `lrclib.rs` (lyrics lookup on
  lrclib.net with reqwest and rustls: no OpenSSL to install; `cargo test -p separatron-engine --test lrclib_tests -- --ignored`), `updates.rs` (the latest release on GitHub, checked at launch unless `SEPARATRON_LIBRARY` is set; `UpdateRules` in the core compares versions; the app shows a dialog with Download and the release's notes, `UpdateRules::collect_notes`: a patch version's with those of its x.y; the notes files have the English, a line `---`, then the French, and what comes after `## Install` isn't shown).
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
  audio thread reads), `render.rs` (`Renderer`: mixes the tracks (the loop region wraps there, no gap), then the metronome's clicks after
  the time stretch, so they stay sharp at any speed; before the song, the count (`core::CountIn`, `start_count`): its silence and
  its clicks are frames of the same stream, so the song starts on the exact sample; the time stretch when the speed isn't
  100 %; no device, shared by the player, the export and the tests), `stretch.rs` (Signalsmith Stretch, MIT,
  headers in `vendor/`, C interface in `csrc/stretch.cpp`, built with `cc`: no bindgen, no libclang),
  `daw_export.rs` (`DawExporter`: an Audacity project, one SQLite file, or a SoundCraft session, a folder with its
  tracks in 32-bit float WAV; the documents from `core::daw_project`),
  `level.rs` (`LevelTap`: the highest sample per channel since the screen looked, atomics; `Limiter`: keeps the output under full scale, the master volume goes to 200 %), `player.rs` (`Player`: cpal output, an audio thread renders ahead into an rtrb ring buffer, at least 100 ms
  and four of the device's blocks or two and a half of its largest request, the callback only copies and applies
  the master volume; only `toggle_playback` counts before the song, not seeks, loop returns or `play`, a pause calls the count off,
  a seek or a new speed starts it again, and `PlayerState::count` is the number heard now, the device's delay taken off; on Linux cpal's PulseAudio host first (pure Rust, PipeWire's pipewire-pulse, the browsers'
  path), ALSA without a server, both asked for 40 ms blocks: ALSA's default through PipeWire, two small blocks,
  was choppy in a VM; `SEPARATRON_AUDIO_DEBUG=1` prints the output opened), `export.rs` (`Exporter`: WAV 24-bit with hound, FLAC
  and AAC through the engine's FFmpeg), `resample.rs` (linear, only for a file or device at another rate).
  Linux builds need the ALSA headers (`libasound2-dev`). Sound on the real device:
  `cargo test -p separatron-audio --test player -- --ignored --nocapture`.
- `crates/separatron-app/` the iced app (binary `separatron`), port of the Swift app's `ContentView` and
  `AppModel`. `main.rs` (`App`: state, messages, update, keyboard shortcuts; the queue runs on its own tokio
  runtime, `runtime()`), `sidebar.rs` (All, Recent, playlists), `song_list.rs` (search, rows, empty states; the + menu, a file or a YouTube link, and the sort menu, also in View: `core::SongSortRules`, kept in the settings, Recent always the newest first),
  `detail.rs` (toolbar, separate and progress pages, inspector), `mixer.rs` (transport bar and track lanes,
  wraps `separatron_audio::Player`; the tempo button in the bar opens the tempo panel, Ctrl+Shift+B, overlaid by
  `detail.rs`; the Metronome track under the others, Ctrl+B, kept in the settings; `core::tempo` has the rules:
  `TempoRules::grid` gives the player its beats, `Song.bpm` (migration 3) a tempo set; I, O and Ctrl+Shift+L the loop, its checkbox (an icon when the bar is narrow) turns it off and keeps the part, a right click on the ruler clears it; the count before the song, Ctrl+Alt+Shift+B, its checkbox right of the position
  slider, an icon when the bar is narrow, its length and volume in the menu beside it, `count_in_menu`, and in the tempo
  panel, kept in the settings; `mixer::BarForm` chooses what the bar shows in its width and places that menu and the tempo panel, keep its widths as the widgets'; `count_number` is the
  large number over the page; `SEPARATRON_SHOW=count-in-menu`, `tempo` or `count-in`, in silence, opens them),
  `chord_diagrams.rs` (View > Show Chord Diagrams, Ctrl+Shift+G, or its checkbox: the guitar chord
  diagrams under the lanes, only with the chords shown, the chord playing in the middle, the others fading; the top edge dragged sets the height,
  both in the settings; `core::guitar_chords` has the shapes, `guitar_chords.txt` from chords-db (MIT,
  `licenses/chords-db.txt`), made by the Swift repo's `tools/make_guitar_chords.py`, the same table as the Mac app's,
  and the row's rules, `ChordDiagramStrip`; a double click on a chord in the chord lane, or Song > Change Chord… Ctrl+Alt+G, opens
  `chord_picker.rs`: a search, the root, quality and bass, the chord's positions (up to 8 per chord in the table) with ← →,
  New/Edit Position drawn on the diagram, with a Barre checkbox (`GuitarChordEditor::set_barre`); `core::guitar_chord_edit` has the rules: the song's chosen positions in
  `<song>/guitar.json`, the person's own and corrected positions in `<root>/guitar-chords.json` (the Mac app's same files),
  the chord changed in `chords.json` after a copy as found, like the lyrics editor; Find Chords Again warns when the
  chords were changed), `chord_grid.rs` (View > Chord Grid, Ctrl+3: the chords in a grid, a box per beat of `TempoRules::grid`, four bars a row, the section labels at the left; click seeks, a drag loops, a double click opens Change Chord, a right click the section menu (split, kind, rename, merge), a click on a label its panel, a drag on a label moves the section's start, Ctrl+Z/Ctrl+Shift+Z undo and redo section changes; File > Export Chord Grid as PDF, Ctrl+Alt+P, or the PDF button of the grid page: `grid_pdf.rs` draws it with krilla (`core::chord_grid_pdf` lays out the pages, a section's rows kept together in a column when they fit), shown in `pdf_sheet.rs` with its own columns, size and margins (`GridPdfOptions`, in the settings), `SEPARATRON_PDF_OUT=/tmp/grid cargo test -p separatron-app grid_pdf` writes two to look at; `core::chord_grid` has the rules and the hit-testing (`ChordGridGeometry`), `core::sections` the sections in `<song>/sections.json`, guessed from the lyrics until changed, the Mac app's same file), `level_meter.rs` (the level meter in its column at the right of the lanes, canvas; `core::level_meter` has the scale and the bars' fall, hold and red light, the same as the Swift app's `LevelMeter.swift`; measured in the device callback after the master volume, before the limiter), `waveform.rs` (canvas lanes and ruler: click or drag to seek, drag on the ruler to choose the loop, on the beats
  unless Alt; the metronome's `Beats` lane; Shift-scroll
  to move, Ctrl/⌘-scroll to zoom), `chord_lane.rs` (canvas chord boxes, lined up with the waveforms when the
  names fit, else their own scale; click a chord to go there), `lyrics_view.rs` (Lyrics page: the transport bar on top, as over the tracks, without zoom; chords above the
  words, sung words lit, follows the song, click a line to go there; the bar under it: the track controls' button and the chords; Ctrl+1/Ctrl+2 switch Tracks
  and Lyrics, Ctrl+Shift+K shows the chords; the toolbar's Capo menu and Ctrl+Alt+↑/↓/0 put a capo on the song, `Song.capo`, -4 to 11 (`ChordRules::CAPO_FRETS`; below 0 a guitar tuned lower), and every view shows `ChordRules::shapes`, while `chords.json` stays as it sounds), `lyrics_editor.rs` (Edit on the Lyrics page, Ctrl+Alt+E: chords
  as chips over the words, a chord opens under its line to rename, move with ← →, or delete, and is dragged to
  any letter, after a line or before the first one; a click on a line types in it, the caret where it was clicked,
  with Return to cut and Backspace to join; the lines are one widget, `editor_lines.rs` (`iced::advanced`: words
  measured with the paragraph's cosmic-text runs, the typed line's text editor drawn invisible under the words,
  caret and selection it draws, so nothing moves); Save Ctrl+S, leaving with changes asks; Revert to Original
  Ctrl+Alt+Shift+E; saved by the queue, `queue::save_edit`), `export_sheet.rs` (Export > Tracks, Mix, Audacity or SoundCraft, Ctrl+E: `core::daw_project` has the formats, written
  without a spec: Audacity's `.aup3` (`user_version` 3.0.0.0, opened by Audacity 3 and 4) and `.aup4` (4.0.0.0), a SQLite
  file with the project as binary XML and the audio in blocks of 262 144 floats with their summaries; SoundCraft's `.scraft`
  JSON, version 1, beside `Audio Files/`, checked against SoundCraft's own `craft-scraft-format` crate; the chords and lyrics
  as label tracks or markers; keep it in step with the Swift app's `DAWProject.swift`),
  `lyrics_pdf.rs` (the lyrics PDF with krilla in the bundled Inter, `fonts/`, OFL, which has no ♯ ♭: chords print as # and b; its pages drawn with hayro for
  the preview; `SEPARATRON_PDF_OUT=/tmp/lyrics cargo test -p separatron-app lyrics_pdf` writes one to look at),
  `youtube_sheet.rs` (File > Import from YouTube, Ctrl+Shift+O: one link field, empty (never the clipboard),
  the preset, the download's progress; then the song is imported and separated; `core::download` reads the links
  and the events, `EngineRuntime::ensure_downloader` installs yt-dlp and Deno in the venv at the first download and
  updates them once a day (`<runtime>/downloader-updated`), and a failure YouTube may have caused is tried again once
  after an update; Settings > Engine > YouTube picks the browser whose session is used, `--cookies-from-browser`),
  `pdf_sheet.rs` (Export > Lyrics as PDF or Word, Ctrl+Shift+E: PDF or Word, options beside the preview, zoom Ctrl+-/+/0;
  the Word document is `core::lyrics_docx`: rows of Courier New letters, chords over their letters with spaces, a
  stored zip written by hand, Word columns and keep-with-next paragraphs; the preview draws those rows in the bundled
  Liberation Mono, as wide; `SEPARATRON_DOCX_OUT=/tmp/lyrics cargo test -p separatron-core --test lyrics_docx_tests`
  writes two to open, `soffice --headless --convert-to pdf` renders them), `help.rs` (Help > Separatron Help, F1: `help/en.md`
  and `help/fr.md`, `# ` `## ` `- ` `**bold**` `[link](url)`; Help > Keyboard Shortcuts, Ctrl+/: the menus' own items
  and shortcuts; keep the help in step with the Mac app's `HelpView.swift`; Help > What’s New in Separatron: `whats_new/en.md` and `fr.md`,
  rewritten for each version from `docs/release-notes/` (a patch version keeps the text of the versions before it in the same x.y: 1.4.2 lists
  what's new in 1.4.2, then 1.4.1, then 1.4.0, the newest first, always, Thierry's rule; a new x.y starts afresh), opened by itself at the first launch of a newer version
  (`core::WhatsNewRules`, `whats_new_seen` in the settings; never with `SEPARATRON_LIBRARY`) and with the hidden Ctrl+Alt+Shift+N; Help > About Separatron: icon, version, and the Buy Me a Coffee button
  (`help::coffee_button`, `icon/buy_me_a_coffee.svg`, `style::coffee`), also on top of What’s New; on a Mac only, `help::fretbinder_link`, the same developer's app, as in the Swift app), `dialogs.rs` (import sheet, confirmations, add songs, banner), `files.rs`
  (import copies, deleted song folders set aside in `<root>/deleted/` until Undo or the next deletion, then the
  system trash), `style.rs` (4 pt grid, colors per track kind, widget styles), `settings.rs` (Settings, Ctrl+,:
  General, Engine, Appearance; saved in `settings.json` beside the library; light, dark or the system's, and the
  accent colors of the Mac app's `Theme.swift`), `menu.rs` (the menu bar in the window: File, Edit, Song,
  Playback, Track, View, Help; every action has an item and its shortcut, shown as ⌘ ⌥ ⇧ on a Mac), `i18n.rs` and
  `fr.rs` (English and French, see Languages), `icons.rs` (Lucide icons, ISC, a subset in `fonts/lucide.ttf`, in
  place of the Mac app's SF Symbols; the play button is a filled circle drawn on a canvas). The toolbar is the Mac
  app's: Tracks | Lyrics, Edit and PDF on the Lyrics page, Separate (a menu under it), Export, Chords, inspector.
  The library column hides (Ctrl+Alt+S, kept in the settings); the Lyrics page's Tracks button (Ctrl+T) opens the
  track controls over the lyrics.
  The song in another key (the toolbar's Key menu, Song > Raise Key, Lower Key, Original Key, Ctrl+Alt+Shift+↑/↓/0): `Song.key_shift` (migration 7), -6 to 6
  semitones; `core::key_rules` guesses the key's name from all the chords. `chords.json` stays as recorded: every view shows chord + key - capo, so give
  `Song::chord_offset` (never `Song.capo`) to `ChordRules::shapes` and `LyricsDraft::with_capo`. `Renderer::set_key` mixes the drums (`StemKind::keeps_pitch`,
  `TrackSource::keeps_pitch`) apart, each side through its own `Stretch`, so they stay in step and the drums keep their pitch. Exports take a `key`
  (`ExportReader` gives a whole track moved, with no delay and the same length). In a narrow window the Key and Capo buttons get shorter (`App::is_narrow`).
  `SEED_KEY=2` before the `seed_library` command moves its 12-track song.
  Try it with real songs in a test library:
  `SEPARATRON_LIBRARY=/tmp/sep/Separatron.sqlite cargo run -p separatron-library --example import_song -- <song folder> "Title"`,
  then `SEPARATRON_LIBRARY=/tmp/sep/Separatron.sqlite cargo run -p separatron-app`.
  Or the Swift app's sample songs (made-up tracks, chords and lyrics, a playlist; `-- 3` puts a capo on the 12-track
  song): `SEPARATRON_LIBRARY=/tmp/seed/Separatron.sqlite cargo run -p separatron-library --example seed_library -- 3`.
  On a Mac, a copy of a real library is shot as is: `SEPARATRON_LIBRARY=<copy> SEPARATRON_SELECT="Fast Car" SEPARATRON_POSITION=80
  SEPARATRON_WINDOW=1360x968` (only with a test library; `SEPARATRON_SHOW=grid-pdf` with `"gridMode": true` opens Export Chord Grid as PDF), `"appearance": "dark"` in its `settings.json`, then `screencapture -o -l <window id>`.
  The README screenshots (`docs/screenshots/`, `fr/` in French) show a real song, Fast Car, from the Mac bundle on
  Thierry's library, window 1360x1000 points (2720x2000 px), `screencapture -o -l <window>`; only `lyrics-pdf.png`
  still comes from the sample songs. The sample library on Xvfb works too, at 1360x1000 with
  `WINIT_X11_SCALE_FACTOR=2` (French: `"language": "french"` in its `settings.json`). On Linux without a screen:
  `Xvfb :99 &` then `DISPLAY=:99` (needs `libxkbcommon-x11-0`), `xdotool` to click (`windowfocus` before keys),
  `import -window root shot.png` to look at it. Install `mesa-vulkan-drivers` first: without a GPU iced falls
  back to its tiny-skia renderer, which draws sheets under the dimmed window and text past its clip (not seen with wgpu).
- The tuner (Tools > Tuner, Ctrl+Shift+T), from FretBinder (the same developer's app, Swift and Flutter), as in the Mac app:
  `core::tuner_tuning` (16 tunings), `tuner_pitch` (85 ms frames, band-pass, McLeod Pitch Method, the bell's samples),
  `tuner_engine` (the string followed, AUTO, the countdown and the lock; clock and sound from outside, same numbers as
  FretBinder's), `tuner_headstock` (drawings and places); `separatron_audio::microphone` (a thread opens the input, sends
  readings, opens it again while it gives only zeros: macOS does that until the person allows it; `ring_bell`);
  `tuner.rs` in the app (`Dialog::Tuner`; the microphone closes whenever that dialog is gone, see `App::update`; the needle
  moves in its canvas, with no message). Pictures of its states without a window:
  `SEPARATRON_TUNER_OUT=<folder> [SEPARATRON_TUNER_FRENCH=1] cargo test -p separatron-app tuner`.
- `packaging/macos/bundle.sh` builds `dist/Separatron.app` on a Mac (`--open` opens it): release binary,
  Info.plist (`com.separatron.rust`), the Swift app's icon (`AppIcon.icon` compiled by actool, else the flat
  `AppIcon-1024.png`), `worker/` in `Contents/Resources/worker`, uv beside the binary, signed ad hoc. Same data
  folder as `cargo run`. The window icon on Windows and Linux: `crates/separatron-app/icon/` (flat, from the SVG there).
- `packaging/linux/build.sh [deb] [rpm] [appimage]` builds, for this computer's processor (x86_64 or aarch64),
  `dist/separatron_<v>_<amd64|arm64>.deb`, `dist/separatron-<v>-1.<arch>.rpm` and `dist/Separatron-<v>-<arch>.AppImage`:
  the binary, uv and `worker/` side by side in `/usr/lib/separatron` (with `/usr/bin/separatron` a link) or in the
  AppImage, `separatron.desktop` (app id `separatron`, set in `main.rs`) and the icon. `UV=<uv>`, `APPIMAGETOOL=<tool>`.
  On aarch64, `packaging/linux/build_diffq_wheel.sh` (Docker, manylinux_2_28) first puts a diffq wheel in `worker/wheels/`
  (not in git): PyPI has none there; the engine installs it (`InstallPlan::with_local_wheels`).
- `packaging/windows/build.ps1` builds `dist/Separatron-<v>-windows-x64-setup.exe` (Inno Setup 6, `separatron.iss`:
  per user in `%LOCALAPPDATA%\Programs\Separatron`, no admin, `RedirectionGuard=no`: the app it opens at the end
  inherits it, and uv then can't go through its own junctions, os error 448) and a `.zip` of the same folder: `separatron.exe`, `uv.exe`,
  `worker\`. `build.rs` puts `icon/separatron.ico` in the exe; release builds have no console window.
- Release: `.github/workflows/release.yml` builds the three systems' packages on a pull request that touches packaging
  (as artifacts) and, for a tag `v*`, publishes them in a GitHub release with `docs/release-notes/<tag>.md` and
  `SHA256SUMS.txt`. uv is the latest release, downloaded by the workflow. Linux builds run on ubuntu-22.04 and
  ubuntu-22.04-arm (glibc 2.35); the `.rpm` is installed in a Fedora container. `.github/workflows/engine.yml` runs the
  real engine test (install and a Fast separation of a generated WAV) on Windows with RedirectionGuard on and on Linux aarch64.
- Splitting the guitars (Track > Split the Guitars…, Ctrl+Alt+Shift+G, or the icon beside the Guitar track):
  `worker/separatron_guitar.py`, the same file as the Swift app's, runs from `separatron_worker.py` when the step's model is
  `GuitarSplit::MODEL`: MVSep Mega 53's two guitar outputs, 102 MB read by HTTP ranges out of the author's 1.4 GB release, on the
  Guitar track. It writes `acousticGuitar`, `electricGuitar`, `otherGuitar` (the guitar less the two: 24-bit, the sum is exact) and, last,
  `<song>/guitar-split.json` (their levels). `core::guitar_split` says which tracks show (a nearly silent one doesn't) and when one
  sort only was found. It is an `Analysis` of the queue, so the song plays meanwhile; `Library::split_guitar` and `join_guitars` swap the
  tracks, `guitar.flac` stays, so splitting again is immediate. A track's own name is `Stem.name` (table `track_name`, migration 5; it
  survives splits and new separations): show tracks with `mixer::track_name`.
  A right click on a track or a group's row (`context_menu.rs`, a widget around the row; the items in `mixer::track_menu` and `group_menu`) renames it, takes it out
  of its group or puts it back (Track menu, Ctrl+Alt+Shift+J): `Stem.is_ungrouped`, table `track_ungrouped`, migration 6; `mixer::rows` gives the mixer's lines in order. Sample: `seed_library -- 0 guitars`.
  `SEPARATRON_GUITAR_CHECKPOINT=<the author's file>` skips the download.
- `worker/` the Python workers, copied from the Swift repo's `Worker/` (`separatron_download.py`: one song from
  YouTube with yt-dlp, AAC kept, Opus made FLAC; a real download: `SEPARATRON_TEST_YOUTUBE=<link>` with the real
  engine test); one fix since: `separatron_lyrics.py`
  finds the language from a log-mel spectrogram (it always fell back to English). Since then, with LRCLIB's synced lyrics (`LyricsJob::line_times`, `LRCLib::pick` keeps them when the plain lines are the synced ones), each line is aligned alone in its own time: aligned on the whole song, stable-ts can lose the vocals and pile up every later line (Pink Floyd's "Mother" at 1:08); without them, an alignment with more than a quarter of its words without length is heard instead (transcribed). Whisper runs on CUDA when PyTorch sees an NVIDIA card, on the Mac's GPU (MPS: the sparse alignment heads stay on the CPU, the DTW gets a CPU copy; 5 times faster than the CPU on an M2 Max), else the CPU; a GPU failure runs it again on the CPU, and the JSON files are written in UTF-8. Their JSON keys are
  camelCase (`workDir`, `stemsDir`, `modelDir`); the serde types in `worker_protocol.rs`, `chords.rs`
  (`ChordJob`) and `lyrics.rs` (`LyricsJob`) must keep them.

- License: MIT (`LICENSE`). `THIRD-PARTY-NOTICES.md` lists what the app includes; the packages copy it, `LICENSE` and the
  licenses of the bundled parts into their `licenses` folder (keep the three packaging scripts in step). `licenses/rust-crates.html`
  lists every crate: `packaging/licenses.sh` (cargo-about) after a dependency change. About links to the notices.

## Rules

- Text: the bundled Inter (`style::FONT`, regular, medium, semibold and bold in `fonts/`, the closest to the Mac's SF Pro),
  13 px for body text (`style::BODY`). Never `Font::DEFAULT`: `style::medium()`, `style::semibold()`, `style::bold()`
  (with the system's font, Windows has no medium face and cosmic-text picked Marlett, a symbol font).
- Look: the Mac app's. `style::theme` makes the palette (macOS's grays and system colors, the accent, the Mac's blue for
  System); widgets take a style from `style.rs` (`primary_button`, `secondary_button`, `tinted_button`, `segment`,
  `field`, `search_field`, `popup`, `slider`, `switch`, `scrollbar`, `tooltip`, `list_row`): no iced default style,
  no hard-coded color in a view.
- Text counts are in characters as people see them (grapheme clusters, `text::char_count`), like Swift's
  `String.count`. Never use byte lengths or `chars().count()` for letters of lyrics.
- Song folders and JSON files stay compatible with the Swift app (`SongFolder`, `chords.json`, `lyrics.json`,
  peaks `SPK1` format).
- Text shown to people is in English in the core; the app translates it (English and French).

## Languages

- Write UI text in English, inside `t("…")`, or `crate::tr!("… {name} …", name = value)` with values to fill in.
  A text from the core or the engine (a preset, a track kind, a state, a stage, an error) goes through
  `i18n::t_str`; a progress label through `i18n::progress_label`.
- Add the French of each new text to `fr.rs` (the Mac app's `Localization/Localizable.xcstrings` has most of
  them; "song" is "morceau"). `cargo test -p separatron-app i18n` fails on a text without its French, and on a
  French text that loses a `{value}`.
- The language follows the system, or Settings > General > Language, at once.
- Snapshots in French: `"language": "french"` in the test library's `settings.json`.

## Engine

- Runtime in `<data>/runtime` (`%LOCALAPPDATA%\Separatron`, `~/.local/share/separatron`), models in `<data>/models`.
  `SEPARATRON_RUNTIME=<folder in the temp folder or /tmp>` tests a first install. `SEPARATRON_WORKER_DIR` points at the scripts.
- uv is found next to the app, on `PATH`, or in `~/.local/bin`. Install: `uv python install 3.12`, then the venv from
  `--python 3.12.<patch>` (the real folder, never uv's minor version link, which is removed: on Windows it is a
  junction that RedirectionGuard refuses). PyTorch: `uv pip install --torch-backend auto`
  (CUDA with an NVIDIA driver, else CPU); `audio-separator[gpu]` when `nvidia-smi` is found.
- Old or small NVIDIA cards (`NvidiaGpu`, from `nvidia-smi --query-gpu=compute_cap,memory.total`): below compute
  capability 7.5 `--torch-backend cu126` (PyTorch's cu128+ builds have no code for Maxwell, Pascal, Volta); below
  3500 MiB or 5.0 the CPU builds. `runtime/torch-backend.txt` keeps the build: Reinstall with another one makes the venv
  again. The workers check the card too (`worker/separatron_gpu.py`: one CUDA op, the memory) and use the CPU when it
  fails; a step that fails with a CUDA error runs again on the CPU, and the next steps too.
- diffq: Windows gets `diffq-fixed` from audio-separator; Linux x86_64 overrides `diffq` away and installs
  `diffq-fixed` (both have cp312 wheels); other Linux builds diffq from source (needs a C compiler).
- FFmpeg comes from imageio-ffmpeg, linked (copied on Windows) into the venv's `bin`/`Scripts`.

## Check

- `cargo fmt`, `cargo clippy --all-targets` (no warnings), `cargo test`.
- `cargo run -p separatron-app` opens the window.
- After each new feature, always open the Swift and the Rust version on Thierry's Mac, without being asked, so he can
  try it: built in `/tmp` from the feature's branch, each on a copy of his library (`packaging/macos/bundle.sh`, then
  `open -n --env SEPARATRON_LIBRARY=/tmp/<x>-libs/rust.sqlite --env SEPARATRON_VOLUME=0 dist/Separatron.app`, the songs and `settings.json` in
  `/tmp/<x>-libs/rust.library/`, copied with `cp -c`). Leave both open and say what to try. Never his real library or
  his installed app.

## Plan

1. Core logic and tests (done).
2. Worker orchestration: runtime install with uv, one song at a time, cancel (`tokio::process`) (done).
3. Library storage (SQLite with rusqlite) replacing SwiftData (done; moving song folders to the trash on delete left for the screens).
4. Audio: decoding (symphonia), multitrack playback (cpal), speed without pitch change (Signalsmith Stretch),
   export (done; the export sheet, peaks and the device choice are left for the screens).
5. Screens, in four PRs: library, playlists, import, separation, mixer with waveforms (done); chord lane, lyrics
   and LRCLIB (done); lyrics editor, PDF and audio export windows (done; chords are dragged or moved with arrows); settings,
   French, menus (done).
6. Installers for Windows and Linux, and the release workflow (done; v0.1.0 is the first release).
