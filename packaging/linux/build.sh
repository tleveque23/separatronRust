#!/usr/bin/env bash
# Builds the Linux packages in dist/: separatron_<version>_amd64.deb and Separatron-<version>-x86_64.AppImage.
#   packaging/linux/build.sh [deb] [appimage]     (both when none is named)
# Both hold the release binary, uv beside it (where the engine looks first) and the Python workers,
# which the app finds in worker/ beside the binary. The engine installs Python and the models
# on first use, in ~/.local/share/separatron.
#
# uv: $UV if set, else the one on PATH. appimagetool: $APPIMAGETOOL if set, else downloaded.
# Needs the ALSA headers to build (libasound2-dev) and dpkg-deb for the .deb.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
dist="$repo/dist"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/Cargo.toml" | head -1)
kinds=("$@")
[[ ${#kinds[@]} -eq 0 ]] && kinds=(deb appimage)

uv=${UV:-$(command -v uv || true)}
if [[ -z "$uv" || ! -x "$uv" ]]; then
  echo "uv not found: set UV=/path/to/uv or install it (https://docs.astral.sh/uv/)" >&2
  exit 1
fi

cd "$repo"
cargo build --release --locked -p separatron-app
binary="$repo/target/release/separatron"
mkdir -p "$dist"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The app's folder: the binary, uv and the workers side by side.
install_app() { # <folder>
  install -Dm755 "$binary" "$1/separatron"
  install -Dm755 "$uv" "$1/uv"
  mkdir -p "$1/worker"
  (cd "$repo/worker" && find . -type f ! -name '*.pyc' ! -path '*/__pycache__/*' -exec install -Dm644 {} "$1/worker/{}" \;)
}

install_desktop() { # <usr folder>
  install -Dm644 "$here/separatron.desktop" "$1/share/applications/separatron.desktop"
  install -Dm644 "$repo/crates/separatron-app/icon/separatron-256.png" "$1/share/icons/hicolor/256x256/apps/separatron.png"
  install -Dm644 "$repo/crates/separatron-app/icon/separatron.svg" "$1/share/icons/hicolor/scalable/apps/separatron.svg"
}

build_deb() {
  local root="$work/deb"
  rm -rf "$root"
  install_app "$root/usr/lib/separatron"
  mkdir -p "$root/usr/bin"
  ln -s ../lib/separatron/separatron "$root/usr/bin/separatron"
  install_desktop "$root/usr"
  local size
  size=$(du -sk "$root/usr" | cut -f1)
  mkdir -p "$root/DEBIAN"
  cat >"$root/DEBIAN/control" <<CONTROL
Package: separatron
Version: $version
Section: sound
Priority: optional
Architecture: amd64
Installed-Size: $size
Depends: libc6 (>= 2.35), libasound2 | libasound2t64, libxkbcommon-x11-0, libxkbcommon0
Recommends: libvulkan1 | libgl1
Maintainer: Separatron <tleveque23@users.noreply.github.com>
Homepage: https://github.com/tleveque23/separatronRust
Description: Split a song into tracks and play them with chords and lyrics
 Separatron splits a song into tracks (vocals, drums, bass, guitar, piano...)
 with AI models, finds its chords and lyrics, and plays the tracks together
 with a mixer. The models run in Python, installed by the app on first use.
CONTROL
  local out="$dist/separatron_${version}_amd64.deb"
  dpkg-deb --root-owner-group --build "$root" "$out"
  echo "built $out"
}

build_appimage() {
  local appdir="$work/Separatron.AppDir"
  rm -rf "$appdir"
  install_app "$appdir/usr/lib/separatron"
  install_desktop "$appdir/usr"
  cp "$here/separatron.desktop" "$appdir/separatron.desktop"
  cp "$repo/crates/separatron-app/icon/separatron-256.png" "$appdir/separatron.png"
  ln -s separatron.png "$appdir/.DirIcon"
  cat >"$appdir/AppRun" <<'APPRUN'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
exec "$here/usr/lib/separatron/separatron" "$@"
APPRUN
  chmod 755 "$appdir/AppRun"
  local tool=${APPIMAGETOOL:-}
  if [[ -z "$tool" ]]; then
    tool="$work/appimagetool"
    curl -fsSL -o "$tool" https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
    chmod 755 "$tool"
  fi
  local out="$dist/Separatron-${version}-x86_64.AppImage"
  # No FUSE on build machines: the tool runs from its extracted copy.
  ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --no-appstream "$appdir" "$out"
  echo "built $out"
}

for kind in "${kinds[@]}"; do
  case "$kind" in
    deb) build_deb ;;
    appimage) build_appimage ;;
    *) echo "unknown package: $kind (deb or appimage)" >&2; exit 1 ;;
  esac
done
