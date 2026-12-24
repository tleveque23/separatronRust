# Third-party notices

Separatron is under the MIT license (`LICENSE`). It includes the work of others, each under its own
license. The packages for Windows, Linux and macOS carry these files in their `licenses` folder.

## Bundled with the app

| What | Used for | License | File |
|---|---|---|---|
| [Signalsmith Stretch](https://github.com/Signalsmith-Audio/signalsmith-stretch) | Speed without pitch change | MIT | `crates/separatron-audio/vendor/signalsmith-stretch/LICENSE.txt` |
| [Signalsmith Linear](https://github.com/Signalsmith-Audio/linear) | The FFT of the time stretch | MIT | `crates/separatron-audio/vendor/signalsmith-linear/LICENSE.txt` |
| [Inter](https://rsms.me/inter/) | The app's font, the lyrics PDF | SIL Open Font License 1.1 | `crates/separatron-app/fonts/OFL.txt` |
| [Liberation Mono](https://github.com/liberationfonts/liberation-fonts) | The preview of the Word export | SIL Open Font License 1.1 | `crates/separatron-app/fonts/LIBERATION-OFL.txt` |
| [Lucide](https://lucide.dev) | Icons | ISC | `crates/separatron-app/fonts/LUCIDE-LICENSE.txt` |
| [chords-db](https://github.com/tombatossals/chords-db) | Guitar chord shapes | MIT | `licenses/chords-db.txt` |
| [uv](https://github.com/astral-sh/uv) | Installs the separation engine | MIT or Apache 2.0 | `licenses/uv-MIT.txt` |
| The Rust crates the app is built with | Everything else | MIT, Apache 2.0, BSD, ISC, Zlib, MPL 2.0, Unicode, CDLA | `licenses/rust-crates.html` |

`licenses/rust-crates.html` lists every crate and its license text. Make it again when the dependencies
change: `packaging/licenses.sh` (needs `cargo install cargo-about`).

## Installed by the engine, not part of the app

The engine downloads these from PyPI or their own sites when it is installed, each under its own license:
Python, PyTorch, audio-separator, Demucs, lv-chordia, Beat This!, stable-ts and OpenAI Whisper (MIT or BSD),
FFmpeg (LGPL or GPL, from imageio-ffmpeg), yt-dlp (Unlicense) and Deno (MIT). The guitars are split with
MVSep Mega 53 Stems by Roman Solovyev (ZFTurbo), downloaded from the releases of
[Music-Source-Separation-Training](https://github.com/ZFTurbo/Music-Source-Separation-Training) (MIT; the model's
own terms aren't stated). Some separation models, such as
the RoFormer and DrumSep models from Ultimate Vocal Remover, have their own terms: check them before any use
other than personal.

## Formats written by the app

The Audacity export writes the project format of [Audacity](https://www.audacityteam.org) (GPL), and the
SoundCraft export the session format of [SoundCraft](https://github.com/storytold/soundcraft) (MIT or
Apache 2.0). Separatron writes them with its own code; no code of either app is included. Audacity is a
trademark of Muse Group, named here only to say which files the app writes.
