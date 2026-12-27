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
export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-11.0}
cargo build --release --locked --bin halfgrain
source scripts/macos-version.sh
root=${CARGO_TARGET_DIR:-target}/release
work=$(mktemp -d "$root/bundle.XXXXXX")
trap 'rm -rf "$work"' EXIT
app="$work/Halfgrain.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers" "$root/swift-cache"
helper="$app/Contents/Helpers/HalfgrainVideo"
arch=$(lipo -archs "$root/halfgrain")
xcrun swiftc -O -target "$arch-apple-macosx$MACOSX_DEPLOYMENT_TARGET" \
    -module-cache-path "$root/swift-cache" macos/Video.swift macos/VideoTiming.swift -o "$helper"
cp "$root/halfgrain" "$app/Contents/MacOS/Halfgrain"
resources="$app/Contents/Resources"
mkdir -p "$resources"
cp LICENSE "$resources/LICENSE.txt"
python3 scripts/icon.py "$resources/Halfgrain.icns"
case $arch in
    arm64) target=aarch64-apple-darwin ;;
    x86_64) target=x86_64-apple-darwin ;;
    *) echo "Unsupported bundle architecture $arch" >&2; exit 1 ;;
esac
python3 scripts/notices.py "$target" > "$resources/ThirdPartyNotices.txt"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIconFile</key><string>Halfgrain.icns</string>
<key>NSHumanReadableCopyright</key><string>Copyright © 2026 Antoine Crettenand</string>
<key>CFBundleName</key><string>Halfgrain</string>
<key>CFBundleExecutable</key><string>Halfgrain</string>
<key>CFBundleIdentifier</key><string>studio.halfgrain.editor</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$short_version</string>
<key>CFBundleVersion</key><string>$build_version</string>
<key>CFBundleDisplayName</key><string>Halfgrain</string>
<key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
<key>CFBundleDocumentTypes</key>
<array>
    <dict>
        <key>CFBundleTypeName</key><string>Halfgrain Project</string>
        <key>CFBundleTypeRole</key><string>Editor</string>
        <key>LSHandlerRank</key><string>Owner</string>
        <key>LSItemContentTypes</key><array><string>studio.halfgrain.project</string></array>
    </dict>
    <dict>
        <key>CFBundleTypeName</key><string>Image or Movie</string>
        <key>CFBundleTypeRole</key><string>Viewer</string>
        <key>LSHandlerRank</key><string>Alternate</string>
        <key>LSItemContentTypes</key><array>
            <string>public.png</string><string>public.jpeg</string><string>public.tiff</string>
            <string>com.compuserve.gif</string><string>org.webmproject.webp</string>
            <string>com.microsoft.bmp</string><string>studio.halfgrain.netpbm</string>
            <string>com.apple.quicktime-movie</string>
            <string>public.mpeg-4</string><string>com.apple.m4v-video</string>
        </array>
    </dict>
</array>
<key>UTImportedTypeDeclarations</key>
<array><dict>
    <key>UTTypeIdentifier</key><string>studio.halfgrain.netpbm</string>
    <key>UTTypeDescription</key><string>Netpbm image</string>
    <key>UTTypeConformsTo</key><array><string>public.image</string></array>
    <key>UTTypeTagSpecification</key><dict>
        <key>public.filename-extension</key><array>
            <string>ppm</string><string>pgm</string><string>pbm</string><string>pam</string><string>pnm</string>
        </array>
    </dict>
</dict></array>
<key>UTExportedTypeDeclarations</key>
<array><dict>
    <key>UTTypeIdentifier</key><string>studio.halfgrain.project</string>
    <key>UTTypeDescription</key><string>Halfgrain Project</string>
    <key>UTTypeConformsTo</key><array><string>public.data</string><string>public.composite-content</string></array>
    <key>UTTypeTagSpecification</key><dict>
        <key>public.filename-extension</key><array><string>halfgrain</string></array>
    </dict>
</dict></array>
<key>NSHighResolutionCapable</key><true/>
<key>NSPrincipalClass</key><string>NSApplication</string>
<key>LSApplicationCategoryType</key><string>public.app-category.graphics-design</string>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
identity=${HALFGRAIN_SIGN_IDENTITY:--}
sign=(--force --sign "$identity" --options runtime)
if [[ "$identity" != "-" ]]; then
    sign+=(--timestamp)
fi
codesign "${sign[@]}" --identifier studio.halfgrain.video "$helper"
codesign "${sign[@]}" "$app"
codesign --verify --deep --strict "$app"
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
    archive="Halfgrain-$version-$arch.zip"
    cp "$root/Halfgrain.zip" "$root/$archive"
    (cd "$root" && shasum -a 256 "$archive" > "$archive.sha256")
    echo "$root/$archive"
fi
