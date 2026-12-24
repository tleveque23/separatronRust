#!/bin/zsh
# Builds dist/Separatron.app: the release binary, Info.plist, the Mac app's icon, the Python
# workers and uv, signed ad hoc. Run it on a Mac from anywhere: packaging/macos/bundle.sh [--open]
#
# The icon is the Swift app's Icon Composer file (AppIcon.icon, copied from
# separatron/Icon/AppIcon.icon), compiled by actool (Xcode 26) into Assets.car (Liquid Glass)
# and AppIcon.icns. Without actool, AppIcon.icns is made from AppIcon-1024.png (flat).
# The app uses the same data folder as `cargo run`: ~/Library/Application Support/Separatron.
set -euo pipefail
here=${0:A:h}
repo=${here:h:h}
app="$repo/dist/Separatron.app"
contents="$app/Contents"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/Cargo.toml" | head -1)

cd "$repo"
cargo build --release -p separatron-app

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
rm -rf "$app"
mkdir -p "$contents/MacOS" "$contents/Resources"
cp "$repo/target/release/separatron" "$contents/MacOS/separatron"

# The icon. actool needs the file to be named AppIcon.icon to match --app-icon.
if xcrun actool "$here/AppIcon.icon" --compile "$work" --platform macosx \
    --minimum-deployment-target 26.0 --app-icon AppIcon \
    --output-partial-info-plist "$work/partial.plist" \
    --output-format human-readable-text --errors --warnings >"$work/actool.log" 2>&1 \
  && [[ -f "$work/Assets.car" && -f "$work/AppIcon.icns" ]]; then
  cp "$work/Assets.car" "$work/AppIcon.icns" "$contents/Resources/"
else
  echo "actool made no icon, using the flat AppIcon-1024.png:" >&2
  cat "$work/actool.log" >&2 || true
  iconset="$work/AppIcon.iconset"
  mkdir -p "$iconset"
  for size in 16 32 128 256 512; do
    sips -z $size $size "$here/AppIcon-1024.png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
    sips -z $((size * 2)) $((size * 2)) "$here/AppIcon-1024.png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
  done
  iconutil -c icns "$iconset" -o "$contents/Resources/AppIcon.icns"
fi

# The workers, found by the engine in ../Resources/worker.
rsync -a --exclude __pycache__ --exclude '*.pyc' "$repo/worker/" "$contents/Resources/worker/"

# The app's license and those of what it includes (THIRD-PARTY-NOTICES.md).
licenses="$contents/Resources/licenses"
mkdir -p "$licenses"
cp "$repo/LICENSE" "$repo/THIRD-PARTY-NOTICES.md" "$repo"/licenses/* "$licenses/"
cp "$repo/crates/separatron-audio/vendor/signalsmith-stretch/LICENSE.txt" "$licenses/signalsmith-stretch.txt"
cp "$repo/crates/separatron-audio/vendor/signalsmith-linear/LICENSE.txt" "$licenses/signalsmith-linear.txt"
cp "$repo/crates/separatron-app/fonts/OFL.txt" "$licenses/inter-ofl.txt"
cp "$repo/crates/separatron-app/fonts/LIBERATION-OFL.txt" "$licenses/liberation-mono-ofl.txt"
cp "$repo/crates/separatron-app/fonts/LUCIDE-LICENSE.txt" "$licenses/lucide.txt"

# uv beside the binary, where the engine looks first (else PATH, ~/.local/bin, Homebrew).
if uv_path=$(command -v uv); then
  cp "$uv_path" "$contents/MacOS/uv"
else
  echo "uv not found: the app will look for it in ~/.local/bin and Homebrew" >&2
fi

cat >"$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Separatron</string>
  <key>CFBundleDisplayName</key><string>Separatron</string>
  <key>CFBundleIdentifier</key><string>com.separatron.rust</string>
  <key>CFBundleExecutable</key><string>separatron</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleIconName</key><string>AppIcon</string>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleLocalizations</key><array><string>en</string><string>fr</string></array>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSMicrophoneUsageDescription</key><string>The tuner listens to your guitar or ukulele. Nothing is recorded.</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
</dict>
</plist>
PLIST
# Why the tuner asks for the microphone, in French too.
mkdir -p "$contents/Resources/en.lproj" "$contents/Resources/fr.lproj"
echo '"NSMicrophoneUsageDescription" = "The tuner listens to your guitar or ukulele. Nothing is recorded.";' \
  >"$contents/Resources/en.lproj/InfoPlist.strings"
echo '"NSMicrophoneUsageDescription" = "L’accordeur écoute votre guitare ou votre ukulélé. Rien n’est enregistré.";' \
  >"$contents/Resources/fr.lproj/InfoPlist.strings"
printf 'APPL????' >"$contents/PkgInfo"

# Ad hoc signature: runs on this Mac (not notarized, so not for other Macs without a right-click > Open).
[[ -f "$contents/MacOS/uv" ]] && codesign --force --sign - "$contents/MacOS/uv"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
# Finder and the Dock pick up the new icon.
touch "$app"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$app" || true

echo "built $app ($version)"
if [[ "${1:-}" == "--open" ]]; then
  open "$app"
fi
