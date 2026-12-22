#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $(uname -s) != Darwin ]]; then
    echo "Building Halfgrain.app requires macOS and Xcode command-line tools." >&2
    exit 1
fi
if [[ $# -gt 1 || (${1:-} != "" && ${1:-} != --zip) ]]; then
    echo "Usage: $0 [--zip]" >&2
    exit 2
fi
cargo build --release --locked --bin halfgrain
version=$(awk -F '"' '/^version = / {print $2; exit}' Cargo.toml)
root=${CARGO_TARGET_DIR:-target}/release
work=$(mktemp -d "$root/bundle.XXXXXX")
trap 'rm -rf "$work"' EXIT
app="$work/Halfgrain.app"
mkdir -p "$app/Contents/MacOS"
cp "$root/halfgrain" "$app/Contents/MacOS/Halfgrain"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Halfgrain</string>
<key>CFBundleExecutable</key><string>Halfgrain</string>
<key>CFBundleIdentifier</key><string>studio.halfgrain.editor</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSPrincipalClass</key><string>NSApplication</string>
<key>LSApplicationCategoryType</key><string>public.app-category.graphics-design</string>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
if [[ ${1:-} == --zip ]]; then
    ditto -c -k --keepParent "$app" "$work/Halfgrain.zip"
fi

dest="$root/Halfgrain.app"
if [[ -e "$dest" || -L "$dest" ]]; then
    if [[ -L "$dest" || ! -f "$dest/Contents/MacOS/Halfgrain" ]]; then
        echo "Unexpected item at $dest. Move it before building." >&2
        exit 1
    fi
    mv "$dest" "$work/previous.app"
fi
if ! mv "$app" "$dest"; then
    if [[ -d "$work/previous.app" ]]; then
        mv "$work/previous.app" "$dest"
    fi
    exit 1
fi
echo "$dest"
if [[ ${1:-} == --zip ]]; then
    mv "$work/Halfgrain.zip" "$root/Halfgrain.zip"
    echo "$root/Halfgrain.zip"
fi
