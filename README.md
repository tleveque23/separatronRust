# Separatron (Rust)

[Version française plus bas](#français) · **Website: [tleveque23.github.io/separatron](https://tleveque23.github.io/separatron/)**

> **On a Mac?** There is an optimized macOS-only version, in Swift and SwiftUI, with the AI models on the Apple Silicon GPU: [Separatron for the Mac](https://github.com/tleveque23/separatron).

Separatron splits a song into tracks (vocals, backing vocals, drums, bass, guitar, piano…), then plays them back
together with a waveform, volume, pan, and an on/off switch for each track, the chords as the song plays, and the
lyrics with their chords. Everything runs on your computer, with no online service.

This is the port of [Separatron for the Mac](https://github.com/tleveque23/separatron) to Rust, with a native UI
([iced](https://iced.rs)), for **Windows and Linux** (and macOS). The app is in English and French.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/tracks-dark.png">
  <img alt="Fast Car by Tracy Chapman split into 6 tracks: the play bar on top with the tempo (104 BPM), then each track with its switch, solo button, volume, pan and waveform, the Metronome track under them, the level meter at the right, and the chord lane at the bottom" src="docs/screenshots/tracks.png">
</picture>

## What it does

- **Library**: import audio files (MP3, WAV, AIFF, FLAC, CAF, M4A) with File > Import or by dropping them on the window. A
  sheet asks for the title, the artist (the library's artists are suggested as you type) and the separation preset.
  Edit a song's title, artist and notes in the inspector, search, sort, and delete (with undo). The + button over the
  list offers a file or a YouTube link; the sort menu (or View) sorts the songs by date added, title, artist or
  duration, and Recent always shows the newest first. On import, a CD track number in front of the file name
  ("01 Song") is left out.
- **Import from YouTube** (File > Import from YouTube, Ctrl+Shift+O): paste the link of a song on YouTube Music or
  YouTube, and Separatron downloads the best audio YouTube offers with [yt-dlp](https://github.com/yt-dlp/yt-dlp), then
  imports and separates it. AAC is kept as it is; Opus becomes a FLAC file, with no quality lost. For Premium quality and
  songs that need an account, choose in Settings > Engine the browser where you're signed in to YouTube (on Windows,
  Firefox: Chrome keeps its session locked). yt-dlp is installed in the engine at the first download and updates itself
  once a day. Downloading is for your personal use only, as YouTube's terms require.
- **Playlists** in the sidebar: add songs from a song's menu or with Add Songs to Playlist. A song can be in several
  lists. The library column hides (Ctrl+Alt+S).
- **Separation** with three presets, one song at a time, with the progress of each step and cancel. Separate a song
  again with another preset from the toolbar.
- **Multitrack player**: volume, pan, an on/off switch (M) and a solo button (S) for each track, all tracks on or
  off in one click, a master volume up to 200 % for a song recorded too softly (a limiter keeps it from crackling,
  a double-click puts it back at 100 %), a level meter at the right of the tracks (green, yellow near the top, red
  when it is too loud, with a light that stays red two seconds), loop, and speed from 50 % to 150 % with the same pitch
  ([Signalsmith Stretch](https://signalsmith-audio.co.uk/code/stretch/)). Click or drag in the ruler or a waveform to
  move the playhead, Shift-scroll to move along the song, Ctrl-scroll to zoom. The drum parts fold under one Drums row.
- **Split the guitars**: the icon beside the Guitar track makes an acoustic and an electric track of it, and a
  remainder, so nothing is lost; join them again at any time. Right-click any track to rename
  it (or double-click its name), or to take it out of its group, Drums or Guitars, and put it back.
- **Chords** under the tracks (View > Show Chords, Ctrl+Shift+K), found on your computer by
  [lv-chordia](https://github.com/openmirlab/lv-chordia) after each separation. Click a chord to go there.
- **Chord diagrams** under the tracks, with the chords shown (View > Show Chord Diagrams, Ctrl+Shift+G, or their checkbox): how to play each
  chord on the guitar, live, the chord playing in the middle and the ones before and after fading on each side. Drag
  the top edge to make them bigger; with a capo, the shapes you play.
- **Change a chord**: double-click it to pick the right one, go through its positions on the neck, or draw your own,
  barre included (see below).
- **Tempo, loop and metronome**: the song's tempo in BPM in the player bar, found on your computer by
  [Beat This!](https://github.com/CPJKU/beat_this) after each separation; click it to set another one (typed, halved,
  doubled or tapped). Drag on the time ruler to loop a part, on the beats; I and O set its ends. The **Loop** checkbox
  in the player bar turns it off and on: the part stays on the ruler, dimmed, until Clear Loop (Ctrl+Shift+L, or a
  right-click on the ruler). A Metronome track
  under the others (Ctrl+B) clicks on the beats, with its volume and its sound, in time at any speed.
- **Change the key**: play a song up to 6 semitones higher or lower at the same speed, live, with the drums as they
  were; the chords follow everywhere (see below).
- **Count-in** (its checkbox right of the playhead slider, or Ctrl+Alt+Shift+B): 4, 3, 2, 1 with drumsticks before the
  song starts, a large number over the page, one bar or two at the song's tempo and the speed you play it.
- **Tuner** (Tools > Tuner, Ctrl+Shift+T, or the tuning fork in the toolbar) for guitar and ukulele, from
  [FretBinder](https://apps.apple.com/ca/app/fretbinder/id6800051428): 16 tunings, finds the string you play, a needle in cents, and a bell when it is
  in tune. It listens to the microphone or an audio interface only while it is open.
- **Lyrics with chords**, **a capo**, **an editor** and **a PDF**: see below.
- **Export** the tracks one by one, or the mix as you hear it, as 24-bit WAV, FLAC or AAC (Ctrl+E) Or open them in another audio app: an **Audacity** project (.aup3 for Audacity 3 and 4, or .aup4) or a **SoundCraft** session, a track for each with the mixer's volume and pan, and the chords and lyrics as labels or markers.
- **What’s New** opens by itself the first time a newer version starts (Help > What’s New in Separatron), and the app
  tells you at launch when a new version is out, with the list of what it brings and a Download
  button.
- **Settings** (Ctrl+,): language, light or dark, accent color, default preset, the chords, the lyrics online, the
  sound output, the engine and its models.

## Change the key

The **Key** button in the toolbar (or Song > Raise Key and Lower Key, Ctrl+Alt+Shift+↑ and Ctrl+Alt+Shift+↓) plays the
song up to 6 semitones higher or lower, at the same speed, as it plays: to sing it in your range, or to play it with
easier chords. The menu names the key when the chords tell it, and Ctrl+Alt+Shift+0 goes back to the original one. The
drums keep their pitch, so they still sound like drums.

Every chord you see is then the one you hear: in the chord lane, the diagrams, the grid, the lyrics, the editor and
the PDFs, which print the change under the title. It works with a capo too: the chords show the shapes to play.
Exports are in the new key, or in the original one if you untick the box. Each song keeps its own key, and its files
don't change.

<img alt="Fast Car played two semitones higher: the Key button in the toolbar shows the change, and the chords and their diagrams are those of the new key" src="docs/screenshots/key-dark.png">

## Split the guitars

Once a song is separated, click the icon beside the **Guitar** track (or Track > Split the Guitars…,
Ctrl+Alt+Shift+G). It becomes a group, **Guitars**, with an **Acoustic** track and an **Electric** track, and a
**Remainder** for what belongs to neither when it can be heard: together they are exactly the Guitar track again. The
song stays playable while it works: about two minutes for a 5-minute song on a recent Mac, longer on a computer
without a graphics card. The first time, the model is downloaded (about 100 MB). The icon beside **Guitars** joins
them again.

It tells the sort of guitar, not who plays: two electric guitars stay together, and when only one sort is found,
Separatron says so and leaves the track as it is.

<img alt="Mother by Pink Floyd with its guitars split: the Guitars row, open, with an Acoustic, an Electric and a Remainder track under it, each with its switch, solo button, volume, pan and waveform" src="docs/screenshots/guitars-dark.png">

**Names and groups.** Right-click any track to rename it (exports use the name), or to take it out of its group, Drums
or Guitars: it gets its own row under the group, and the same menu puts it back. Groups can be renamed too.

## Chord diagrams

Show the chords (Ctrl+Shift+K), then tick **Chord Diagrams** under the tracks (or View > Show Chord Diagrams,
Ctrl+Shift+G): each chord's guitar diagram, live. The chord playing is in the middle; the ones before and after fade on
each side, and the row slides to the next chord as it starts. Drag the top edge to make the diagrams bigger, and click
one to go to that chord. With a capo, they show the shapes you play.

<img alt="Chord diagrams on Fast Car, in dark mode: under the tracks, the Chord Diagrams checkbox, then the guitar diagrams of the chords, the one playing in the middle and the others fading on each side, above the chord lane" src="docs/screenshots/chord-diagrams-dark.png">

### Change a chord

Not the right chord, or another way to play it? **Double-click a chord** in the lane at the bottom (or Song > Change
Chord…, Ctrl+Alt+G). Search for it (Am7, F#m, D/F#) or choose its root, its kind and its bass, then go through its
positions on the neck with ← and →. Save changes the chord there, or every one like it in the song, and keeps the
position you chose.

<img alt="Change Chord open on F♯m in Fast Car: the search, the root notes, the kinds of chord, the bass, and the chord's guitar diagram with a barre, position 1 of 3, between two arrows" src="docs/screenshots/change-chord-dark.png">

**New Position** and **Edit Position** draw your own: click a string at a fret to put a finger there, click again to
number it, click over the nut to open or mute a string, and tick **Barre** to hold the strings of a fret with one
finger. Your positions are kept for every song. Song > Revert to Original Lyrics and Chords… puts back the chords as
they were found, and Find Chords Again (Ctrl+Alt+K) asks before it replaces the ones you changed.

<img alt="A new position for F♯m being drawn: a barre on fret 2 with the Barre checkbox ticked, fingers 3 and 4 on fret 4, the first fret and the notes of the six strings" src="docs/screenshots/new-position-dark.png">

## Chord grid

Ctrl+3 (View > Chord Grid, or the grid button of the toolbar) shows the chords in a grid, as on Chordify: a box per
beat, four bars a row, the chord written where it changes, and the parts of the song (Intro, Verse, Chorus…) at the
left. The beat playing is lit and the grid follows the song. Click a beat to play from there, drag over beats to loop
them, double-click a box to change its chord or to add one, and right-click a box to change, add or remove its chord.

The parts are guessed from the lyrics and the chords heard again, then they are yours: right-click a bar to **Split
Section Here**, change its kind, rename it, or **Merge** it with the one before or after; click a label for its panel,
and drag a label to move where its part starts. Ctrl+Z and Ctrl+Shift+Z undo and redo, and Song > Guess Sections
Again… starts over.

<img alt="The chord grid of Fast Car, in dark mode: the parts of the song at the left, a box per beat, four bars a row, the chord written where it changes and the beat playing lit" src="docs/screenshots/chord-grid-dark.png">

**The grid as a PDF.** File > Export Chord Grid as PDF (Ctrl+Alt+P, or PDF in the toolbar of the grid) shows the pages
beside their options: one or two columns, the text size, the top and bottom margins, and Letter or A4. The title, the
artist, the capo and the tempo go on top, and each part keeps its rows together in a column when they fit.

<img alt="Export Chord Grid as PDF on Fast Car: the options at the left (columns, font size, margins, paper) and the preview of the page at the right, the grid with its parts" src="docs/screenshots/chord-grid-pdf-dark.png">

## Export to Audacity or SoundCraft

Export (Ctrl+E) also makes a project for your audio editor. Choose **Audacity** for one project file: .aup3, which
Audacity 3 and 4 open, or .aup4, Audacity 4's own. Choose **SoundCraft** for a session in a new folder, with the tracks
in 32-bit WAV beside it. Pick the tracks; each one keeps the mixer's volume and pan, the muted ones stay muted, and the
chords (as shapes with a capo) and the lyrics come along as label tracks in Audacity or markers in SoundCraft. The tempo
goes with them.

<img alt="The Export window over Fast Car with Audacity chosen: the version of the project, the tracks to export, and the chords and lyrics as label tracks" src="docs/screenshots/export-daw-dark.png">

## Lyrics and chords

Ctrl+1 and Ctrl+2 switch between the tracks and the lyrics (View > Tracks, View > Lyrics, or the toolbar).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/lyrics-dark.png">
  <img alt="Lyrics mode on Fast Car: each line with its chords above its words, the line being sung lit word by word, the player on top, and at the bottom the Tracks button beside the chord lane" src="docs/screenshots/lyrics.png">
</picture>

- **The lyrics take the whole view**, with each chord above the word sung when it starts. The line being sung lights
  up word by word and the view follows it. A click on a line plays from it.
- **At the top**, the same player as over the tracks: play, the playhead, loop, the volume and the speed stay in the
  same place in both views.
- **At the bottom**, the Tracks button sits beside the chord lane. It (Ctrl+T) opens every track with its switch, solo
  button and volume over the lyrics.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/lyrics-tracks-dark.png">
  <img alt="The track controls over the lyrics: each track with its switch, solo button and volume, and All Off and All On" src="docs/screenshots/lyrics-tracks.png">
</picture>

**Where the lyrics come from.** The first time you open the lyrics of a song, the app looks for the text on
[LRCLIB](https://lrclib.net), a free lyrics database, with the song's title and artist (nothing else is sent; turn it
off in Settings > General), then times each word on the vocals with [stable-ts](https://github.com/jianfch/stable-ts).
When LRCLIB doesn't have the song, Whisper hears the words in the vocals, on your computer. The first time downloads
the Whisper model (about 1.6 GB). With an NVIDIA card it runs on CUDA, and on a Mac on its GPU: about 6 s for a
4-minute song on an M2 Max. On the processor alone, a few minutes. Song > Find Lyrics Again (Ctrl+Alt+L) starts over.

**Capo.** The Capo button in the toolbar puts one on fret 1 to 11 (or -1 to -4), and Song > Raise Capo and Lower Capo
(Ctrl+Alt+↑ and Ctrl+Alt+↓) move it a fret at a time (Ctrl+Alt+0: no capo). Every chord you see, over the lyrics, in
the chord lane, in the editor and in the PDF, is then the shape you play: with a capo on 3, an E♭ shows as C. The
shapes are spelled in the key they make, and each song keeps its own capo. The chords found in the song
(`chords.json`) don't change. Below 0, down to -4, it is for a guitar tuned lower: at -1, tuned a half step down, an E♭
shows as E.

**Correct the lyrics and chords.** Edit in the toolbar, or Song > Edit Lyrics and Chords (Ctrl+Alt+E). Click a chord
to rename or delete it, move it with ← and → (Ctrl+Alt+← and Ctrl+Alt+→), or drag it over any letter, past the end of
a line, or before the first one; + adds one. Click a line to type in it: Return cuts it in two, Backspace at its
start joins it to the line above, and the chords go with their words. Save (Ctrl+S) keeps the changes at once;
leaving with changes asks first. Revert to Original (Ctrl+Alt+Shift+E) puts back the words, the chord positions, or
both, as they were found.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/lyrics-edit-dark.png">
  <img alt="The lyrics being edited: a hint on clicking and dragging, each chord in a small button above its letter, + after each line, and Cancel and Save in the toolbar" src="docs/screenshots/lyrics-edit.png">
</picture>

**Lyrics and chords as a PDF or a Word document.** File > Export Lyrics as PDF or Word (Ctrl+Shift+E, or PDF in the
toolbar) shows the pages beside their options: PDF or Word, one or two columns, the font size, bold chords, the top and bottom margins, and Letter or A4
(as your region by default). Ctrl+- and Ctrl++ zoom the preview, Ctrl+0 shows a whole page. Every chord is over its
letter, and the PDF prints the capo under the title. Word makes a .docx to edit in Word, LibreOffice or Google Docs:
its letters are all as wide (Courier New), so each chord stays exactly over its letter, and the preview shows them so.
The PDF or the document can then be imported into an app like [FretBinder](https://apps.apple.com/ca/app/fretbinder/id6800051428?l=fr-CA), a digital binder for scores, tabs
and chord charts.

<img alt="Page 1 of a lyrics PDF: the title, the artist and Capo 3 on top, then two columns of lyrics with each chord in bold over its word" src="docs/screenshots/lyrics-pdf.png" width="480">

## Tuner

Tools > Tuner (Ctrl+Shift+T, or the tuning fork in the toolbar) tunes a guitar or a ukulele, with the computer's
microphone or an audio interface. Choose one of 16 tunings (standard, drop D, DADGAD, open tunings, a half step down…
and four for the ukulele) and play a string: the needle shows how far it is, in cents, and says whether to tighten or
loosen it. Hold the note, and a bell rings when it is in tune. With **Auto**, it finds the string you play. The song
pauses, and the microphone is on only while the tuner is open: nothing is recorded. It comes from
[FretBinder](https://apps.apple.com/ca/app/fretbinder/id6800051428), by the same developer.

<img alt="The tuner on a guitar in standard tuning: the headstock with its six strings, the note heard, and the needle that shows how far it is from the right pitch" src="docs/screenshots/tuner-dark.png" width="360">

## Presets

| Preset | Tracks | Models | Download on first use |
|---|---|---|---|
| Fast | 6: vocals, drums, bass, guitar, piano, other | HTDemucs 6s | 55 MB |
| Standard | 6: the same, with better vocals | BS-RoFormer, then HTDemucs 6s on the instrumental | 695 MB |
| Maximum | 12: lead vocals, backing vocals, kick, snare, toms, hi-hat, ride, crash, bass, guitar, piano, other | BS-RoFormer, Mel-RoFormer Karaoke, HTDemucs 6s, MDX23C DrumSep | 2 GB |

The models run on an NVIDIA card with CUDA when there is one (the app installs PyTorch for CUDA when it finds
`nvidia-smi`), on the Apple GPU on a Mac, and on the processor otherwise, which is much slower with Standard and
Maximum.

## System requirements

| | Minimum | Recommended |
|---|---|---|
| System | Windows 10 or 11 (64-bit), Linux with glibc 2.35 (Ubuntu 22.04, Fedora 36 or newer), macOS on Apple silicon | |
| Processor | 64-bit, 4 cores (x86_64 or ARM64) | 8 cores or more |
| Memory | 8 GB | 16 GB, for Maximum on the processor |
| Disk | 5 GB: the engine (about 1 GB, 4 to 5 GB with CUDA), the models (up to 2 GB for Maximum, 1.6 GB for the lyrics) | 10 GB or more: a song separated with Maximum takes about 250 MB |
| Graphics card | None: everything runs on the processor | NVIDIA with 4 GB of memory or more, GeForce GTX 900 series or newer (compute capability 5.0) |
| Internet | For the first install, the models' first download and LRCLIB lyrics | |

**NVIDIA cards.** A GeForce RTX (20 series and newer) gets PyTorch's newest CUDA build. Older cards (GeForce GTX 900
and 10 series, Quadro P, Titan V) get its CUDA 12.6 build, the last one that runs on them. A card with less than 4 GB
(GeForce MX150, MX250, GTX 1050 2 GB) or older than the GTX 900 series isn't used: the models run on the processor,
and the app installs the smaller processor build. Before each separation the app checks that the card runs PyTorch and
has the memory, and when a model still fails on it (out of memory), that model runs again on the processor. An engine
installed before version 0.1.5 on an older card: Settings > Engine > Reinstall gives it the build for that card.
AMD and Intel graphics aren't used: the processor runs the models.

**On the processor only**, Fast takes a few minutes for a song, and Standard, Maximum and the lyrics much longer.

## Install

Download the file for your system from the [latest release](https://github.com/tleveque23/separatronRust/releases/latest).

| System | File | How |
|---|---|---|
| Windows 10 and 11 (64-bit) | `Separatron-<version>-windows-x64-setup.exe` | Run it. It installs for you only, in `%LOCALAPPDATA%\Programs\Separatron`, with no administrator rights, and adds Separatron to the Start menu. The installer isn't signed: SmartScreen warns the first time (More info, then Run anyway). |
| Windows, without installing | `Separatron-<version>-windows-x64.zip` | Unzip it anywhere and run `separatron.exe`. Keep `uv.exe` and `worker\` beside it. |
| Ubuntu, Debian, Mint… (22.04 or newer) | `separatron_<version>_amd64.deb` (x86_64) or `separatron_<version>_arm64.deb` (ARM) | `sudo apt install ./separatron_<version>_<arch>.deb` |
| Fedora, openSUSE and other RPM systems | `separatron-<version>-1.x86_64.rpm` or `separatron-<version>-1.aarch64.rpm` | `sudo dnf install ./separatron-<version>-1.<arch>.rpm` |
| Any other Linux (glibc 2.35 or newer) | `Separatron-<version>-x86_64.AppImage` or `Separatron-<version>-aarch64.AppImage` | `chmod +x Separatron-*.AppImage`, then run it. |
| macOS on Apple silicon | `Separatron-<version>-macos-arm64.zip` | Unzip it and move Separatron to Applications. It is signed ad hoc, not notarized: the first time, right-click the app and choose Open. |

`SHA256SUMS.txt` in the release has the checksum of each file. Installing a new version over the old one keeps your
library, the engine and the models.

**The engine.** Each package brings [uv](https://github.com/astral-sh/uv) and the Python workers. On the first
separation (or ahead of time in Settings > Engine), the app installs its engine with uv: Python 3.12, PyTorch (for
CUDA with an NVIDIA driver, else for the processor), [audio-separator](https://github.com/nomadkaraoke/python-audio-separator),
lv-chordia, Beat This!, stable-ts and FFmpeg (from imageio-ffmpeg). That takes an internet connection, a few minutes, and about
1 GB (several GB with CUDA). Then each preset downloads its models the first time. Nothing else to install: no Python,
no FFmpeg, no compiler (on Linux ARM, the package brings a prebuilt diffq wheel).

On Linux the app needs ALSA for the sound and X11 or Wayland; the `.deb` and `.rpm` pull in what they need.

## Where the data lives

| System | Folder |
|---|---|
| Windows | `%LOCALAPPDATA%\Separatron` |
| Linux | `~/.local/share/separatron` |
| macOS | `~/Library/Application Support/Separatron` |

- `Separatron.sqlite`: the library (songs, tracks, playlists), and `settings.json` beside it.
- `songs/<id>/`: the original file, the tracks as FLAC, the waveform cache, the chords (`chords.json`) and the lyrics
  (`lyrics.json`). The song folders are the same as the Mac app's.
- `runtime/`: the Python engine. `models/`: the downloaded models (delete them in Settings > Engine).

A deleted song is set aside until you undo or delete another one, then goes to the system trash.

## Keyboard shortcuts

Every action is also in the menu bar of the window, with its shortcut. On a Mac, Ctrl is ⌘ and Alt is ⌥. Help >
Keyboard Shortcuts (Ctrl+/) shows them in the app, and Help > Separatron Help (F1) explains every feature.

| Action | Shortcut |
|---|---|
| Import | Ctrl+O |
| Import from YouTube | Ctrl+Shift+O |
| New playlist / add songs to it / remove from it | Ctrl+N / Ctrl+Shift+A / Ctrl+Alt+Delete |
| Export / export the lyrics as a PDF or a Word document | Ctrl+E / Ctrl+Shift+E |
| Export the chord grid as a PDF | Ctrl+Alt+P |
| Find | Ctrl+F |
| Delete song / undo | Delete / Ctrl+Z |
| Show in folder | Ctrl+Shift+R |
| Separate / cancel | Ctrl+Enter / Ctrl+. |
| Play / pause | Space |
| Go to start / back 5 s / forward 5 s | Ctrl+← / ← / → |
| Loop | Ctrl+L |
| Loop start / end / clear | I / O / Ctrl+Shift+L |
| Metronome | Ctrl+B |
| Count-in | Ctrl+Alt+Shift+B |
| Set tempo / find the tempo again | Ctrl+Shift+B / Ctrl+Alt+B |
| Slower / faster / normal speed | Ctrl+[ / Ctrl+] / Ctrl+0 |
| Louder / softer | Ctrl+↑ / Ctrl+↓ |
| Previous / next track | Alt+↑ / Alt+↓ |
| Chosen track on or off / solo | M / S |
| All tracks off / on | Ctrl+Alt+Shift+M / Ctrl+Shift+M |
| Show or hide the drum parts | Ctrl+Shift+D |
| Split or join the guitars | Ctrl+Alt+Shift+G |
| Show or hide the guitar tracks | Ctrl+Shift+J |
| Rename the chosen track | Ctrl+Alt+N |
| Take the chosen track out of its group, or put it back | Ctrl+Alt+Shift+J |
| Zoom in / out | Ctrl++ / Ctrl+- |
| Tracks / lyrics / chord grid / track controls over the lyrics | Ctrl+1 / Ctrl+2 / Ctrl+3 / Ctrl+T |
| Undo / redo a section change | Ctrl+Z / Ctrl+Shift+Z |
| Show the chords | Ctrl+Shift+K |
| Show the chord diagrams | Ctrl+Shift+G |
| Change the chord | Ctrl+Alt+G |
| Find the chords / the lyrics again | Ctrl+Alt+K / Ctrl+Alt+L |
| Raise / lower / remove the capo | Ctrl+Alt+↑ / Ctrl+Alt+↓ / Ctrl+Alt+0 |
| Raise / lower the key / original key | Ctrl+Alt+Shift+↑ / Ctrl+Alt+Shift+↓ / Ctrl+Alt+Shift+0 |
| Edit the lyrics and chords / save / cancel | Ctrl+Alt+E / Ctrl+S / Ctrl+Alt+. |
| Move the chosen chord | Ctrl+Alt+← / Ctrl+Alt+→ |
| Revert to the original lyrics and chords | Ctrl+Alt+Shift+E |
| Library column / inspector | Ctrl+Alt+S / Ctrl+I |
| Settings / quit | Ctrl+, / Ctrl+Q |
| Tuner | Ctrl+Shift+T |
| Help / keyboard shortcuts | F1 / Ctrl+/ |

## Known limits

- Without an NVIDIA card with 4 GB or more (or a Mac), Standard and Maximum and the lyrics take a while: everything runs on the processor.

## Build from source

You need [Rust](https://rustup.rs) (stable) and, for the separation, [uv](https://github.com/astral-sh/uv) on your
`PATH` (or in `~/.local/bin`).

```sh
git clone https://github.com/tleveque23/separatronRust.git
cd separatronRust
cargo run --release -p separatron-app
```

- **Linux**: the ALSA headers and a C++ compiler: `sudo apt install build-essential libasound2-dev pkg-config`
  (Fedora: `sudo dnf install gcc-c++ alsa-lib-devel`).
- **Windows**: the Visual Studio Build Tools (Desktop development with C++).
- **macOS**: Xcode or its command line tools.

The app finds the Python workers in `worker/` beside the sources. Check a change with:

```sh
cargo fmt
cargo clippy --all-targets      # no warnings
cargo test
```

To try the screens without real songs, seed a test library (made-up tracks, chords and lyrics, and a capo on 3 for
the 12-track song), then open it. The library must be in the temp folder, so your own library is never touched:

```sh
SEPARATRON_LIBRARY=/tmp/seed/Separatron.sqlite cargo run -p separatron-library --example seed_library -- 3
SEPARATRON_LIBRARY=/tmp/seed/Separatron.sqlite cargo run --release -p separatron-app
```

`crates/separatron-library/examples/import_song.rs` copies a real song folder into a test library the same way.
`SEPARATRON_RUNTIME=/tmp/<folder>` tries a first engine install without touching yours.

### Packages

- Linux: `packaging/linux/build.sh [deb] [rpm] [appimage]` (for this computer's processor; `UV=<uv>`,
  `APPIMAGETOOL=<appimagetool>`).
- Windows: `packaging\windows\build.ps1` (Inno Setup 6).
- macOS: `packaging/macos/bundle.sh [--open]` builds `dist/Separatron.app`.
- Release: set the version in `Cargo.toml`, write `docs/release-notes/v<version>.md`, merge, then push the tag
  `v<version>`. `.github/workflows/release.yml` builds the packages on Windows, Linux (x86_64 and ARM) and macOS
  and publishes the release with `SHA256SUMS.txt`.

## How it is made

```text
crates/separatron-core/      rules and data logic, no UI (port of the Mac app's SeparatronKit, with its tests)
crates/separatron-engine/    installs the engine with uv, runs the workers one song at a time, LRCLIB
crates/separatron-library/   the library in SQLite (rusqlite, bundled)
crates/separatron-audio/     decoding (symphonia), playback (cpal), time stretch, export
crates/separatron-app/       the iced app: screens, menus, settings, English and French
worker/                      the Python workers: separation, chords, lyrics
packaging/                   Windows, Linux and macOS packages
```

The app sends each worker a JSON job on stdin and reads JSON events on stdout, one per line, like the Mac app.

## Licenses

Separatron is under the [MIT license](LICENSE). What it includes, and the licenses of those parts, are in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md); the packages carry them in their `licenses` folder.

Separatron builds on audio-separator, Demucs, lv-chordia, Beat This!, stable-ts and OpenAI Whisper (MIT), and
MVSep Mega 53 Stems by Roman Solovyev for the guitars. Some community models,
such as the RoFormer and DrumSep models from Ultimate Vocal Remover, have their own terms: check them before any use
other than personal. Lyrics from LRCLIB belong to their authors and are for personal use. The packages include
[uv](https://github.com/astral-sh/uv) (MIT or Apache 2.0); the engine installs FFmpeg (LGPL or GPL) from PyPI, which is
not part of the app, and downloads songs with [yt-dlp](https://github.com/yt-dlp/yt-dlp) (Unlicense) and
[Deno](https://deno.com) (MIT), installed from PyPI. The app bundles [Signalsmith Stretch](https://github.com/Signalsmith-Audio/signalsmith-stretch)
(MIT), the [Inter](https://rsms.me/inter/) and [Liberation Mono](https://github.com/liberationfonts/liberation-fonts) fonts (OFL) and
[Lucide](https://lucide.dev) icons (ISC), and guitar chord shapes from [chords-db](https://github.com/tombatossals/chords-db)
(MIT, `licenses/chords-db.txt`).

Most screenshots show a real song, Fast Car by Tracy Chapman, separated in the app on a Mac. The others come from the seed
library: its tracks, chords and lyrics are made up.

---

<a id="français"></a>

# Separatron (Rust, français)

[English version above](#separatron-rust) · **Site web : [tleveque23.github.io/separatron](https://tleveque23.github.io/separatron/?lang=fr)**

> **Sur Mac ?** Il existe une version optimisée pour macOS seulement, en Swift et SwiftUI, avec les modèles d'IA sur le processeur graphique Apple Silicon : [Separatron pour Mac](https://github.com/tleveque23/separatron).

Separatron sépare un morceau en pistes (voix, chœurs, batterie, basse, guitare, piano…), puis les fait jouer ensemble
avec, pour chaque piste, sa forme d'onde, son volume, son panoramique et un interrupteur, les accords pendant la
lecture, et les paroles avec leurs accords. Tout se passe sur votre ordinateur, sans service en ligne.

C'est le portage de [Separatron pour Mac](https://github.com/tleveque23/separatron) en Rust, avec une interface native
([iced](https://iced.rs)), pour **Windows et Linux** (et macOS). L'app est en français et en anglais : elle suit la
langue du système, ou celle choisie dans Réglages > Général.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/fr/tracks-dark.png">
  <img alt="Fast Car de Tracy Chapman séparé en 6 pistes : la barre de lecture en haut avec le tempo (104 BPM), puis chaque piste avec son interrupteur, son bouton solo, son volume, son panoramique et sa forme d'onde, la piste Métronome dessous, le vumètre à droite, et la bande d'accords en bas" src="docs/screenshots/fr/tracks.png">
</picture>

## Ce que fait l'app

- **Bibliothèque** : importez des fichiers audio (MP3, WAV, AIFF, FLAC, CAF, M4A) avec Fichier > Importer ou en les
  glissant sur la fenêtre. Une feuille demande le titre, l'artiste (les artistes de la bibliothèque sont proposés) et
  le préréglage de séparation. On modifie le titre, l'artiste et les notes dans l'inspecteur, on cherche, on trie, et
  on supprime (avec annulation). Le bouton + au-dessus de la liste propose un fichier ou un lien YouTube ; le menu de
  tri (ou Présentation) trie les morceaux par date d'ajout, titre, artiste ou durée, et Récents montre toujours les
  derniers en premier. À l'importation, le numéro de piste d'un CD au début du nom du fichier (« 01 Titre ») est retiré.
- **Importer depuis YouTube** (Fichier > Importer depuis YouTube, Ctrl+Maj+O) : collez le lien d'un morceau sur
  YouTube Music ou YouTube, et Separatron télécharge le meilleur son proposé par YouTube avec
  [yt-dlp](https://github.com/yt-dlp/yt-dlp), puis l'importe et le sépare. L'AAC est gardé tel quel ; l'Opus devient un
  fichier FLAC, sans perte de qualité. Pour la qualité Premium et les morceaux qui demandent un compte, choisissez dans
  Réglages > Moteur le navigateur où vous êtes connecté à YouTube (sous Windows, Firefox : Chrome verrouille sa
  session). yt-dlp s'installe dans le moteur au premier téléchargement et se met à jour une fois par jour. Le
  téléchargement est réservé à votre usage personnel, comme l'exigent les conditions de YouTube.
- **Listes de lecture** dans la barre latérale. Un morceau peut être dans plusieurs listes. La colonne de la
  bibliothèque se masque (Ctrl+Alt+S).
- **Séparation** avec trois préréglages, un morceau à la fois, avec la progression de chaque étape et l'annulation.
- **Lecteur multipiste** : volume, panoramique, interrupteur (M) et solo (S) pour chaque piste, tout activer ou tout
  désactiver, volume général jusqu'à 200 % pour un morceau enregistré trop bas (un limiteur l'empêche de grésiller, un
  double-clic le remet à 100 %), un vumètre à droite des pistes (vert, jaune près du haut, rouge quand c'est trop fort,
  avec un voyant qui reste rouge deux secondes), boucle, et vitesse de 50 % à 150 % sans changer la hauteur. Un clic ou un glissement
  dans la règle ou une forme d'onde déplace la tête de lecture ; Maj+molette fait défiler, Ctrl+molette zoome. Les
  parties de batterie se replient dans une rangée Batterie.
- **Séparer les guitares** : l'icône à côté de la piste Guitare en fait une piste acoustique et une piste électrique, et
  un reste : rien n'est perdu, et on les réunit à tout moment. Un clic droit sur une piste permet de la renommer (un
  double-clic sur son nom aussi), ou de la sortir de son groupe, Batterie ou Guitares, et de l'y remettre.
- **Accords** sous les pistes (Présentation > Afficher les accords, Ctrl+Maj+K), trouvés sur votre ordinateur par
  lv-chordia après chaque séparation. Un clic sur un accord y amène la lecture.
- **Diagrammes d'accords** sous les pistes, avec les accords affichés (Présentation > Afficher les diagrammes d'accords, Ctrl+Maj+G, ou leur case
  à cocher) : comment jouer chaque accord à la guitare, en direct, l'accord joué au milieu, les précédents et les
  suivants qui s'estompent de chaque côté. Tirez le bord du haut pour les agrandir ; avec un capo, les formes à jouer.
- **Changer un accord** : double-cliquez dessus pour choisir le bon, parcourir ses positions sur le manche, ou dessiner
  les vôtres, barré compris (voir plus bas).
- **Tempo, boucle et métronome** : le tempo du morceau en BPM dans la barre du lecteur, trouvé sur votre ordinateur par
  Beat This! après chaque séparation ; un clic permet d'en choisir un autre (tapé, divisé, doublé ou battu). Glissez
  sur la règle du temps pour boucler une partie, sur les temps ; I et O placent ses bords. La case
  **Lire en boucle** de la barre du lecteur l'arrête et la reprend : la partie reste sur la règle, estompée, jusqu'à
  Effacer la boucle (Ctrl+Maj+L, ou un clic droit sur la règle). Une piste Métronome sous les
  autres (Ctrl+B) bat les temps, avec son volume et son son, en mesure à toutes les vitesses.
- **Changer la tonalité** : jouez un morceau jusqu'à 6 demi-tons plus haut ou plus bas à la même vitesse, en direct,
  avec la batterie telle quelle ; les accords suivent partout (voir plus bas).
- **Décompte** (sa case à droite de la ligne de temps, ou Ctrl+Alt+Maj+B) : 4, 3, 2, 1 aux baguettes avant le départ du
  morceau, un grand chiffre sur la page, une ou deux mesures au tempo du morceau et à la vitesse choisie.
- **Accordeur** (Outils > Accordeur, Ctrl+Maj+T, ou le diapason dans la barre d'outils) pour guitare et ukulélé, venu de
  [FretBinder](https://apps.apple.com/ca/app/fretbinder/id6800051428) : 16 accordages, il trouve la corde jouée, une aiguille en
  cents, et une cloche quand elle est juste. Il n'écoute le micro que pendant qu'il est ouvert.
- **Exportation** des pistes une par une, ou du mélange tel qu'on l'entend, en WAV 24 bits, FLAC ou AAC (Ctrl+E) Ou ouvrez-les dans une autre app audio : un projet **Audacity** (.aup3 pour Audacity 3 et 4, ou .aup4) ou une session **SoundCraft**, une piste pour chacune avec le volume et le panoramique du mélangeur, et les accords et les paroles en étiquettes ou en marqueurs.
- **Nouveautés** s'ouvre de lui-même au premier lancement d'une version plus récente (Aide > Nouveautés de la
  version), et l'app vous prévient au lancement quand une nouvelle version est sortie, avec la liste de
  ses nouveautés et un bouton Télécharger.
- **Réglages** (Ctrl+,) : langue, clair ou sombre, couleur d'accent, préréglage par défaut, accords, paroles en ligne,
  sortie audio, moteur et modèles.

## Changer la tonalité

Le bouton **Tonalité** de la barre d'outils (ou Morceau > Monter la tonalité et Baisser la tonalité, Ctrl+Alt+Maj+↑ et
Ctrl+Alt+Maj+↓) joue le morceau jusqu'à 6 demi-tons plus haut ou plus bas, à la même vitesse, pendant la lecture :
pour le chanter dans votre registre, ou le jouer avec des accords plus faciles. Le menu nomme la tonalité quand les
accords la donnent, et Ctrl+Alt+Maj+0 revient à celle d'origine. La batterie garde sa hauteur : elle sonne toujours
comme une batterie.

Chaque accord affiché est alors celui que vous entendez : dans la bande d'accords, les diagrammes, la grille, les
paroles, l'éditeur et les PDF, qui indiquent le changement sous le titre. Le capo fonctionne aussi : les accords
montrent les formes à jouer. Les exportations sont dans la nouvelle tonalité, ou dans celle d'origine si vous décochez
la case. Chaque morceau garde sa tonalité, et ses fichiers ne changent pas.

<img alt="Fast Car joué deux demi-tons plus haut : le bouton Tonalité de la barre d'outils montre le changement, et les accords et leurs diagrammes sont ceux de la nouvelle tonalité" src="docs/screenshots/fr/key-dark.png">

## Séparer les guitares

Une fois un morceau séparé, cliquez sur l'icône à côté de la piste **Guitare** (ou Piste > Séparer les guitares…,
Ctrl+Alt+Maj+G). Elle devient un groupe, **Guitares**, avec une piste **Acoustique** et une piste **Électrique**, et
un **Reste** pour ce qui n'appartient à aucune des deux quand il s'entend : ensemble, elles redonnent exactement la
piste Guitare. Le morceau reste écoutable pendant ce temps : environ deux minutes pour un morceau de 5 minutes sur un
Mac récent, plus longtemps sur un ordinateur sans carte graphique. La première fois, le modèle est téléchargé (environ
100 Mo). L'icône à côté de **Guitares** les réunit.

L'app distingue les sortes de guitare, pas les musiciens : deux guitares électriques restent ensemble, et quand il n'y
a qu'une sorte, Separatron le dit et laisse la piste telle quelle.

<img alt="Mother de Pink Floyd avec ses guitares séparées : la rangée Guitares, ouverte, avec les pistes Acoustique, Électrique et Reste dessous, chacune avec son interrupteur, son bouton solo, son volume, son panoramique et sa forme d'onde" src="docs/screenshots/fr/guitars-dark.png">

**Noms et groupes.** Un clic droit sur une piste permet de la renommer (les exportations utilisent ce nom), ou de la
sortir de son groupe, Batterie ou Guitares : elle a alors sa propre rangée sous le groupe, et le même menu l'y remet.
Les groupes peuvent aussi être renommés.

## Diagrammes d'accords

Affichez les accords (Ctrl+Maj+K), puis cochez **Diagrammes d'accords** sous les pistes (ou Présentation > Afficher les
diagrammes d'accords, Ctrl+Maj+G) : le diagramme de guitare de chaque accord, en direct. L'accord joué est au milieu ;
les précédents et les suivants s'estompent de chaque côté, et la rangée glisse vers l'accord suivant quand il commence.
Tirez le bord du haut pour agrandir les diagrammes, et cliquez sur l'un d'eux pour aller à cet accord. Avec un capo, ils
montrent les formes à jouer.

<img alt="Les diagrammes d'accords sur Fast Car, en mode sombre : sous les pistes, la case Diagrammes d'accords, puis les diagrammes de guitare des accords, celui qui joue au milieu et les autres qui s'estompent de chaque côté, au-dessus de la bande d'accords" src="docs/screenshots/fr/chord-diagrams-dark.png">

### Changer un accord

Ce n'est pas le bon accord, ou vous le jouez autrement ? **Double-cliquez sur un accord** dans la bande du bas (ou
Morceau > Changer l'accord…, Ctrl+Alt+G). Cherchez-le (Am7, F#m, D/F#) ou choisissez sa note, sa sorte et sa basse,
puis parcourez ses positions sur le manche avec ← et →. Enregistrer change l'accord à cet endroit, ou tous les mêmes
accords du morceau, et garde la position choisie.

<img alt="Changer l'accord ouvert sur le F♯m de Fast Car : la recherche, les notes, les sortes d'accords, la basse, et le diagramme de guitare de l'accord avec un barré, position 1 sur 3, entre deux flèches" src="docs/screenshots/fr/change-chord-dark.png">

**Nouvelle position** et **Modifier la position** permettent de dessiner les vôtres : cliquez sur une corde à une case
pour y poser un doigt, cliquez encore pour le numéroter, cliquez au-dessus du sillet pour laisser une corde à vide ou
la rendre muette, et cochez **Barré** pour tenir les cordes d'une case avec un seul doigt. Vos positions sont gardées
pour tous les morceaux. Morceau > Revenir aux paroles et accords d'origine… remet les accords trouvés, et Trouver les
accords de nouveau (Ctrl+Alt+K) demande avant de remplacer ceux que vous avez changés.

<img alt="Une nouvelle position de F♯m en cours de dessin : un barré à la case 2 avec la case Barré cochée, les doigts 3 et 4 à la case 4, la première case et les notes des six cordes" src="docs/screenshots/fr/new-position-dark.png">

## Grille d'accords

Ctrl+3 (Présentation > Grille d'accords, ou le bouton de la grille dans la barre d'outils) montre les accords dans une
grille, comme sur Chordify : une case par temps, quatre mesures par ligne, l'accord écrit là où il change, et les
parties du morceau (Intro, Couplet, Refrain…) à gauche. Le temps joué s'allume et la grille suit le morceau. Cliquez sur
un temps pour jouer à partir de là, glissez sur des temps pour les boucler, double-cliquez sur une case pour changer
son accord ou en ajouter un, et cliquez avec le bouton droit sur une case pour changer, ajouter ou supprimer son accord.

Les parties sont devinées à partir des paroles et des accords entendus de nouveau, puis elles sont à vous : cliquez
avec le bouton droit sur une mesure pour **Diviser la section ici**, changer son type, la renommer ou la **Regrouper**
avec la précédente ou la suivante ; cliquez sur une étiquette pour son panneau, et glissez-la pour déplacer le début de
sa partie. Ctrl+Z et Ctrl+Maj+Z annulent et rétablissent, et Morceau > Deviner les sections à nouveau… recommence.

<img alt="La grille d'accords de Fast Car, en mode sombre : les parties du morceau à gauche, une case par temps, quatre mesures par ligne, l'accord écrit là où il change et le temps joué allumé" src="docs/screenshots/fr/chord-grid-dark.png">

**La grille en PDF.** Fichier > Exporter la grille d'accords en PDF (Ctrl+Alt+P, ou PDF dans la barre d'outils de la
grille) montre les pages à côté de leurs options : une ou deux colonnes, la taille du texte, les marges du haut et du
bas, Lettre ou A4. Le titre, l'artiste, le capo et le tempo sont en haut, et chaque partie garde ses lignes ensemble
dans une colonne quand elles y tiennent.

<img alt="Exporter la grille d'accords en PDF sur Fast Car : les options à gauche (colonnes, taille du texte, marges, papier) et l'aperçu de la page à droite, la grille avec ses parties" src="docs/screenshots/fr/chord-grid-pdf-dark.png">

## Exporter vers Audacity ou SoundCraft

Exporter (Ctrl+E) fait aussi un projet pour votre logiciel audio. Choisissez **Audacity** pour un seul fichier de
projet : .aup3, qu'Audacity 3 et 4 ouvrent, ou .aup4, le format d'Audacity 4. Choisissez **SoundCraft** pour une session
dans un nouveau dossier, avec les pistes en WAV 32 bits à côté. Choisissez les pistes ; chacune garde le volume et le
panoramique du mélangeur, les pistes coupées restent coupées, et les accords (en formes avec un capo) et les paroles
suivent en pistes d'étiquettes dans Audacity ou en marqueurs dans SoundCraft. Le tempo suit aussi.

<img alt="La fenêtre Exporter sur Fast Car avec Audacity choisi : la version du projet, les pistes à exporter, et les accords et les paroles en pistes d'étiquettes" src="docs/screenshots/fr/export-daw-dark.png">

## Paroles et accords

Ctrl+1 et Ctrl+2 passent des pistes aux paroles.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/fr/lyrics-dark.png">
  <img alt="Le mode paroles sur Fast Car : chaque ligne avec ses accords au-dessus de ses mots, la ligne chantée qui s'allume mot par mot, le lecteur en haut, et en bas le bouton Pistes à côté de la bande d'accords" src="docs/screenshots/fr/lyrics.png">
</picture>

- **Les paroles prennent toute la vue**, avec chaque accord au-dessus du mot chanté quand il commence. La ligne chantée
  s'allume mot par mot et la vue la suit. Un clic sur une ligne lance la lecture à cet endroit.
- **En haut**, le même lecteur qu'au-dessus des pistes : lecture, tête de lecture, boucle, volume et vitesse restent
  à la même place dans les deux vues.
- **En bas**, le bouton Pistes est à côté de la bande d'accords. Il (Ctrl+T) ouvre chaque piste avec son interrupteur,
  son bouton solo et son volume par-dessus les paroles.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/fr/lyrics-tracks-dark.png">
  <img alt="Les pistes par-dessus les paroles : chaque piste avec son interrupteur, son bouton solo et son volume, et Tout désactiver et Tout activer" src="docs/screenshots/fr/lyrics-tracks.png">
</picture>

**D'où viennent les paroles.** La première fois qu'on ouvre les paroles d'un morceau, l'app cherche le texte sur
[LRCLIB](https://lrclib.net) avec le titre et l'artiste (rien d'autre n'est envoyé ; on peut couper cette recherche dans
Réglages > Général), puis cale chaque mot sur la voix avec stable-ts. Quand LRCLIB n'a pas le morceau, Whisper
reconnaît les mots dans la voix, sur votre ordinateur. La première fois, l'app télécharge le modèle Whisper (environ
1,6 Go). Il tourne sur CUDA avec une carte NVIDIA, et sur le processeur graphique d'un Mac : environ 6 s pour un morceau de
4 minutes sur un M2 Max. Sur le processeur seul, quelques minutes.

**Capo.** Le bouton Capo de la barre d'outils en met un sur la case 1 à 11 (ou -1 à -4), et Morceau > Monter le capo et Descendre le
capo (Ctrl+Alt+↑ et Ctrl+Alt+↓) le déplacent d'une case (Ctrl+Alt+0 : sans capo). Chaque accord affiché, sur les
paroles, dans la bande d'accords, dans l'éditeur et dans le PDF, est alors la forme à jouer : avec un capo en case 3,
un E♭ s'affiche C. Chaque morceau garde son capo, et `chords.json` garde les accords tels qu'ils sonnent. Sous 0,
jusqu'à -4, c'est pour une guitare accordée plus bas : à -1, accordée un demi-ton plus bas, un E♭ s'affiche E.

**Corriger les paroles et les accords.** Modifier dans la barre d'outils, ou Morceau > Modifier les paroles et les
accords (Ctrl+Alt+E). Un clic sur un accord le renomme, le supprime ou le déplace avec ← et → ; on le glisse aussi sur
n'importe quelle lettre, après la fin d'une ligne ou avant la première ; + en ajoute un. Un clic sur une ligne permet
d'y taper : Retour la coupe en deux, Retour arrière à son début la joint à la ligne du dessus, et les accords suivent
leurs mots. Enregistrer (Ctrl+S) ; quitter avec des modifications demande d'abord. Revenir à l'original
(Ctrl+Alt+Maj+E) remet les mots, la position des accords, ou les deux.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/fr/lyrics-edit-dark.png">
  <img alt="Les paroles en cours de modification : une aide sur les clics et le glisser, chaque accord dans un petit bouton au-dessus de sa lettre, un + après chaque ligne, et Annuler et Enregistrer dans la barre d'outils" src="docs/screenshots/fr/lyrics-edit.png">
</picture>

**Les paroles et les accords en PDF ou en document Word.** Fichier > Exporter les paroles en PDF ou Word (Ctrl+Maj+E,
ou PDF dans la barre d'outils) montre les pages à côté de leurs options : PDF ou Word, une ou deux colonnes, taille de la police, accords en gras, marges du haut
et du bas, Lettre ou A4. Chaque accord est au-dessus de sa lettre, et le PDF indique le capo sous le titre. Word donne
un .docx à modifier dans Word, LibreOffice ou Google Docs : toutes ses lettres ont la même largeur (Courier New), donc
chaque accord reste exactement au-dessus de sa lettre, et l'aperçu les montre ainsi. Le PDF ou le document peut ensuite
être importé dans une application comme [FretBinder](https://apps.apple.com/ca/app/fretbinder/id6800051428?l=fr-CA), un cartable numérique pour partitions, tablatures et
grilles d'accords.

**Aide.** Aide > Aide de Separatron (F1) explique chaque fonction, en français et en anglais, et Aide > Raccourcis
clavier (Ctrl+/) présente les raccourcis de tous les menus.

## Accordeur

Outils > Accordeur (Ctrl+Maj+T, ou le diapason dans la barre d'outils) accorde une guitare ou un ukulélé, avec le
micro de l'ordinateur ou une interface audio. Choisissez l'un des 16 accordages (standard, drop D, DADGAD, accordages
ouverts, un demi-ton plus bas… et quatre pour le ukulélé) et jouez une corde : l'aiguille montre l'écart, en cents, et
dit s'il faut tendre ou détendre la corde. Tenez la note, et une cloche sonne quand elle est juste. Avec **Auto**, il
trouve la corde que vous jouez. Le morceau se met en pause, et le micro n'est ouvert que pendant que l'accordeur est
affiché : rien n'est enregistré. Il vient de [FretBinder](https://apps.apple.com/ca/app/fretbinder/id6800051428), du
même développeur.

<img alt="L'accordeur sur une guitare en accordage standard : la tête avec ses six cordes, la note entendue, et l'aiguille qui montre l'écart avec la note juste" src="docs/screenshots/fr/tuner-dark.png" width="360">

## Configuration requise

| | Minimum | Recommandé |
|---|---|---|
| Système | Windows 10 ou 11 (64 bits), Linux avec glibc 2.35 (Ubuntu 22.04, Fedora 36 ou plus récent), macOS sur Apple silicon | |
| Processeur | 64 bits, 4 cœurs (x86_64 ou ARM64) | 8 cœurs ou plus |
| Mémoire | 8 Go | 16 Go, pour Maximum sur le processeur |
| Disque | 5 Go : le moteur (environ 1 Go, 4 à 5 Go avec CUDA), les modèles (jusqu'à 2 Go pour Maximum, 1,6 Go pour les paroles) | 10 Go ou plus : un morceau séparé avec Maximum prend environ 250 Mo |
| Carte graphique | Aucune : tout tourne sur le processeur | NVIDIA avec 4 Go de mémoire ou plus, GeForce GTX série 900 ou plus récente (compute capability 5.0) |
| Internet | Pour la première installation, le premier téléchargement des modèles et les paroles de LRCLIB | |

**Cartes NVIDIA.** Une GeForce RTX (série 20 et plus récentes) reçoit la version CUDA la plus récente de PyTorch. Les
cartes plus anciennes (GeForce GTX séries 900 et 10, Quadro P, Titan V) reçoivent sa version CUDA 12.6, la dernière qui
tourne sur elles. Une carte de moins de 4 Go (GeForce MX150, MX250, GTX 1050 2 Go) ou plus ancienne que la série GTX 900
n'est pas utilisée : les modèles tournent sur le processeur, et l'app installe la version processeur, plus légère. Avant
chaque séparation, l'app vérifie que la carte fait tourner PyTorch et a assez de mémoire, et quand un modèle échoue
quand même sur elle (mémoire épuisée), ce modèle repart sur le processeur. Un moteur installé avant la version 0.1.5
sur une carte ancienne : Réglages > Moteur > Réinstaller lui donne la version pour cette carte. Les cartes AMD et Intel
ne sont pas utilisées : le processeur fait tourner les modèles.

**Sur le processeur seul**, Rapide prend quelques minutes pour un morceau, et Standard, Maximum et les paroles bien plus.

## Installer

Téléchargez le fichier de votre système dans la [dernière version](https://github.com/tleveque23/separatronRust/releases/latest).

| Système | Fichier | Comment |
|---|---|---|
| Windows 10 et 11 (64 bits) | `Separatron-<version>-windows-x64-setup.exe` | Le lancer. Il installe pour vous seul, dans `%LOCALAPPDATA%\Programs\Separatron`, sans droits d'administrateur. L'installateur n'est pas signé : SmartScreen avertit la première fois (Informations complémentaires, puis Exécuter quand même). |
| Windows, sans installer | `Separatron-<version>-windows-x64.zip` | Le décompresser et lancer `separatron.exe` (garder `uv.exe` et `worker\` à côté). |
| Ubuntu, Debian, Mint… (22.04 ou plus récent) | `separatron_<version>_amd64.deb` (x86_64) ou `_arm64.deb` (ARM) | `sudo apt install ./separatron_<version>_<arch>.deb` |
| Fedora, openSUSE et autres RPM | `separatron-<version>-1.x86_64.rpm` ou `.aarch64.rpm` | `sudo dnf install ./separatron-<version>-1.<arch>.rpm` |
| Autres Linux (glibc 2.35 ou plus récent) | `Separatron-<version>-x86_64.AppImage` ou `-aarch64.AppImage` | `chmod +x Separatron-*.AppImage`, puis le lancer. |
| macOS sur Apple Silicon | `Separatron-<version>-macos-arm64.zip` | Le décompresser et mettre Separatron dans Applications. Signée ad hoc, non notarisée : la première fois, clic droit sur l'app, puis Ouvrir. |

Installer une nouvelle version par-dessus l'ancienne garde la bibliothèque, le moteur et les modèles.

**Le moteur.** Chaque paquet contient uv et les workers Python. À la première séparation (ou à l'avance dans
Réglages > Moteur), l'app installe son moteur avec uv : Python 3.12, PyTorch (pour CUDA avec un pilote NVIDIA, sinon
pour le processeur), audio-separator, lv-chordia, Beat This!, stable-ts et FFmpeg. Il faut une connexion Internet, quelques minutes
et environ 1 Go (plusieurs Go avec CUDA). Chaque préréglage télécharge ensuite ses modèles la première fois. Rien
d'autre à installer.

Les données sont dans `%LOCALAPPDATA%\Separatron` (Windows), `~/.local/share/separatron` (Linux) ou
`~/Library/Application Support/Separatron` (macOS) ; les dossiers des morceaux sont les mêmes que ceux de l'app pour Mac.

## Limites connues

- Sans carte NVIDIA de 4 Go ou plus (ou un Mac), Standard, Maximum et les paroles prennent du temps : tout tourne sur le processeur.

## Compiler à partir des sources

Il faut [Rust](https://rustup.rs) et, pour la séparation, [uv](https://github.com/astral-sh/uv) dans le `PATH`.
Sous Linux, aussi `build-essential libasound2-dev pkg-config` (Fedora : `gcc-c++ alsa-lib-devel`) ; sous Windows, les
Build Tools de Visual Studio.

```sh
git clone https://github.com/tleveque23/separatronRust.git
cd separatronRust
cargo run --release -p separatron-app
```

`cargo fmt`, `cargo clippy --all-targets` et `cargo test` vérifient un changement. La bibliothèque d'exemple
(`seed_library`, voir plus haut) montre les écrans sans vrais morceaux, sans toucher à votre bibliothèque. Les paquets
se construisent avec `packaging/` ; une version se publie en poussant le tag `v<version>`.

## Licences

Separatron est sous [licence MIT](LICENSE). Ce qu'il contient et les licences de ces éléments sont dans
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) ; les paquets les ont dans leur dossier `licenses`.
