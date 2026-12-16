#!/bin/sh
# Build "Inhuman Resources.app" in target/. Drag it to Applications if you want to keep it there.
set -eu
cd "$(dirname "$0")"
# For the parcel at the door (src/update.rs): the git folder, and the newest commits in this version.
OFFICE_GIT="$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null || true)"
OFFICE_BUILT="$(git rev-parse HEAD 2>/dev/null || true) $(git merge-base HEAD origin/main 2>/dev/null || true)"
export OFFICE_GIT OFFICE_BUILT
cargo build --release
app="target/Inhuman Resources.app"
icons="$(mktemp -d)/icon.iconset"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$icons"
cp target/release/inhuman-resources "$app/Contents/MacOS/"
cp LICENSE "$app/Contents/Resources/"
for size in 16 32 128 256 512; do
  sips -z $size $size assets/icon.png --out "$icons/icon_${size}x$size.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) assets/icon.png --out "$icons/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/icon.icns"
rm -r "$(dirname "$icons")"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Inhuman Resources</string>
  <key>CFBundleIdentifier</key><string>local.inhuman-resources</string>
  <key>CFBundleExecutable</key><string>inhuman-resources</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
echo "$PWD/$app"
