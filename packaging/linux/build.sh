#!/usr/bin/env bash
# Builds the Linux packages in dist/, for this computer's processor (x86_64 or aarch64):
# separatron_<version>_<amd64|arm64>.deb, separatron-<version>-1.<arch>.rpm and
# Separatron-<version>-<arch>.AppImage.
#   packaging/linux/build.sh [deb] [rpm] [appimage]     (all three when none is named)
# Both hold the release binary, uv beside it (where the engine looks first) and the Python workers,
# which the app finds in worker/ beside the binary. The engine installs Python and the models
# on first use, in ~/.local/share/separatron.
#
# On aarch64, diffq has no wheel on PyPI: build one first into worker/wheels with
# build_diffq_wheel.sh (Docker), so that people need no C compiler. The engine installs it.
#
# uv: $UV if set, else the one on PATH. appimagetool: $APPIMAGETOOL if set, else downloaded.
# Needs the ALSA headers to build (libasound2-dev), dpkg-deb for the .deb, rpmbuild for the .rpm.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
dist="$repo/dist"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/Cargo.toml" | head -1)
kinds=("$@")
[[ ${#kinds[@]} -eq 0 ]] && kinds=(deb rpm appimage)
arch=$(uname -m)
case "$arch" in
  x86_64) deb_arch=amd64 ;;
  aarch64 | arm64) arch=aarch64 deb_arch=arm64 ;;
  *) echo "unsupported processor: $arch" >&2; exit 1 ;;
esac
if [[ $arch == aarch64 ]] && ! ls "$repo"/worker/wheels/diffq-*aarch64.whl >/dev/null 2>&1; then
  echo "no diffq wheel in worker/wheels: people will need a C compiler (run build_diffq_wheel.sh first)" >&2
fi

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
  install_licenses "$1/licenses"
}

# The app's license and those of what it includes (THIRD-PARTY-NOTICES.md).
install_licenses() { # <folder>
  install -Dm644 "$repo/LICENSE" "$1/LICENSE"
  install -Dm644 "$repo/THIRD-PARTY-NOTICES.md" "$1/THIRD-PARTY-NOTICES.md"
  for file in "$repo"/licenses/*; do install -Dm644 "$file" "$1/$(basename "$file")"; done
  install -Dm644 "$repo/crates/separatron-audio/vendor/signalsmith-stretch/LICENSE.txt" "$1/signalsmith-stretch.txt"
  install -Dm644 "$repo/crates/separatron-audio/vendor/signalsmith-linear/LICENSE.txt" "$1/signalsmith-linear.txt"
  install -Dm644 "$repo/crates/separatron-app/fonts/OFL.txt" "$1/inter-ofl.txt"
  install -Dm644 "$repo/crates/separatron-app/fonts/LIBERATION-OFL.txt" "$1/liberation-mono-ofl.txt"
  install -Dm644 "$repo/crates/separatron-app/fonts/LUCIDE-LICENSE.txt" "$1/lucide.txt"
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
Architecture: $deb_arch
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
  local out="$dist/separatron_${version}_${deb_arch}.deb"
  dpkg-deb --root-owner-group --build "$root" "$out"
  echo "built $out"
}

build_rpm() {
  local top="$work/rpm" root="$work/rpm-root"
  rm -rf "$top" "$root"
  install_app "$root/usr/lib/separatron"
  mkdir -p "$root/usr/bin"
  ln -s ../lib/separatron/separatron "$root/usr/bin/separatron"
  install_desktop "$root/usr"
  mkdir -p "$top/SPECS"
  cat >"$top/SPECS/separatron.spec" <<SPEC
Name: separatron
Version: $version
Release: 1
Summary: Split a song into tracks and play them with chords and lyrics
License: Proprietary
URL: https://github.com/tleveque23/separatronRust
# The files are built already: no debug package, no stripping, no automatic requirements.
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none
AutoReqProv: no
Requires: alsa-lib, libxkbcommon, libxkbcommon-x11

%description
Separatron splits a song into tracks (vocals, drums, bass, guitar, piano...)
with AI models, finds its chords and lyrics, and plays the tracks together
with a mixer. The models run in Python, installed by the app on first use.

%install
mkdir -p %{buildroot}
cp -a $root/. %{buildroot}/

%files
/usr/lib/separatron
/usr/bin/separatron
/usr/share/applications/separatron.desktop
/usr/share/icons/hicolor/256x256/apps/separatron.png
/usr/share/icons/hicolor/scalable/apps/separatron.svg
SPEC
  rpmbuild -bb --quiet --define "_topdir $top" --target "$arch" "$top/SPECS/separatron.spec"
  local built out="$dist/separatron-${version}-1.${arch}.rpm"
  built=$(find "$top/RPMS" -name '*.rpm' | head -1)
  cp "$built" "$out"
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
    curl -fsSL -o "$tool" "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$arch.AppImage"
    chmod 755 "$tool"
  fi
  local out="$dist/Separatron-${version}-${arch}.AppImage"
  # No FUSE on build machines: the tool runs from its extracted copy.
  ARCH=$arch APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --no-appstream "$appdir" "$out"
  echo "built $out"
}

for kind in "${kinds[@]}"; do
  case "$kind" in
    deb) build_deb ;;
    rpm) build_rpm ;;
    appimage) build_appimage ;;
    *) echo "unknown package: $kind (deb, rpm or appimage)" >&2; exit 1 ;;
  esac
done
