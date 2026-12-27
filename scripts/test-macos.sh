#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
root=${CARGO_TARGET_DIR:-target}/release
work=$(mktemp -d "$root/verify.XXXXXX")
trap 'rm -rf "$work"' EXIT
unzip -tq "$root/Halfgrain.zip"
ditto -x -k "$root/Halfgrain.zip" "$work"
app="$work/Halfgrain.app"
plist="$app/Contents/Info.plist"
helper="$app/Contents/Helpers/HalfgrainVideo"
codesign --verify --deep --strict "$app"
codesign --verify --strict "$helper"
source scripts/macos-version.sh
arch=$(lipo -archs "$app/Contents/MacOS/Halfgrain")
test "$(lipo -archs "$helper")" = "$arch"
archive="Halfgrain-$version-$arch.zip"
cmp "$root/Halfgrain.zip" "$root/$archive"
(cd "$root" && shasum -a 256 -c "$archive.sha256")
test "$(plutil -extract CFBundleShortVersionString raw "$plist")" = "$short_version"
test "$(plutil -extract CFBundleVersion raw "$plist")" = "$build_version"
test "$(plutil -extract CFBundleDocumentTypes.0.LSItemContentTypes.0 raw "$plist")" = studio.halfgrain.project
resources="$app/Contents/Resources"
cmp LICENSE "$resources/LICENSE.txt"
test "$(plutil -extract NSHumanReadableCopyright raw "$plist")" = "Copyright © 2026 Antoine Crettenand"
test "$(plutil -extract CFBundleIconFile raw "$plist")" = Halfgrain.icns
iconutil -c iconset "$resources/Halfgrain.icns" -o "$work/Check.iconset"
cmp assets/Halfgrain.png "$work/Check.iconset/icon_512x512@2x.png"
python3 - "$work/Check.iconset" <<'CHECK'
from pathlib import Path
import subprocess
import sys

# Check decoded margins. A malformed small icon can still extract as an opaque PNG.
for points in (16, 32, 128, 256, 512):
    for scale, suffix in ((1, ""), (2, "@2x")):
        path = Path(sys.argv[1]) / f"icon_{points}x{points}{suffix}.png"
        size = points * scale
        alpha = subprocess.check_output([
            "ffmpeg", "-nostdin", "-v", "error", "-i", path, "-vf",
            "format=rgba,alphaextract", "-f", "rawvideo", "-",
        ])
        if len(alpha) != size * size:
            raise SystemExit(f"Unexpected dimensions for {path.name}")
        middle = size // 2
        margin = int(size * 100 / 1024 + 0.5)
        for line in (alpha[middle * size:(middle + 1) * size], alpha[middle::size]):
            if any((a >= 128) != (margin <= i < size - margin) for i, a in enumerate(line)):
                raise SystemExit(f"Unexpected visible size or alignment for {path.name}")
CHECK
case $arch in
    arm64) target=aarch64-apple-darwin ;;
    x86_64) target=x86_64-apple-darwin ;;
    *) echo "Unsupported bundle architecture $arch" >&2; exit 1 ;;
esac
python3 scripts/notices.py "$target" > "$work/expected-notices.txt"
cmp "$work/expected-notices.txt" "$resources/ThirdPartyNotices.txt"
grep -q 'fonts/UFL.txt' "$resources/ThirdPartyNotices.txt"
grep -q 'fonts/OFL.txt' "$resources/ThirdPartyNotices.txt"
python3 - "$plist" <<'CHECK'
from pathlib import Path
import sys
binary = Path(sys.argv[1]).parent / "MacOS" / "Halfgrain"
if Path("assets/Halfgrain.png").read_bytes() not in binary.read_bytes():
    raise SystemExit("Halfgrain runtime icon differs from the Finder icon")
import plistlib
with open(sys.argv[1], "rb") as stream:
    info = plistlib.load(stream)
project = info["UTExportedTypeDeclarations"][0]
assert project["UTTypeIdentifier"] == "studio.halfgrain.project"
assert project["UTTypeTagSpecification"]["public.filename-extension"] == ["halfgrain"]
netpbm = next(t for t in info["UTImportedTypeDeclarations"] if t["UTTypeIdentifier"] == "studio.halfgrain.netpbm")
assert "public.image" in netpbm["UTTypeConformsTo"]
assert set(netpbm["UTTypeTagSpecification"]["public.filename-extension"]) == {"ppm", "pgm", "pbm", "pam", "pnm"}
assert any(netpbm["UTTypeIdentifier"] in t["LSItemContentTypes"] for t in info["CFBundleDocumentTypes"])
CHECK
xcrun clang -fobjc-arc -framework AppKit macos/DocumentsTest.m -o "$work/DocumentsTest"
"$work/DocumentsTest"
echo "Verified Halfgrain $version, icons, notices, document events and signed bundle"
ffmpeg -nostdin -v error -f lavfi -i testsrc2=size=96x64:rate=10:duration=1 -c:v libx264 "$work/check.mp4"
PATH=/usr/bin:/bin "$helper" probe "$work/check.mp4" | awk '$1 == 10 && $2 == 1 && $3 == 96 && $4 == 64 && $5 == 0 {ok=1} END{exit !ok}'
ffmpeg -nostdin -v error -itsoffset 0.5 -f lavfi -i testsrc2=size=96x64:rate=10:duration=1 \
    -f lavfi -i anullsrc=r=48000:d=1.5 -c:v libx264 -bf 0 -fps_mode passthrough -c:a pcm_s16le "$work/delayed.mov"
PATH=/usr/bin:/bin "$helper" probe "$work/delayed.mov" | awk '$1 == 10 && $2 == 1 && $5 == 0.5 {ok=1} END{exit !ok}'
xcrun swiftc -target "$arch-apple-macosx11.0" -module-cache-path "$root/swift-cache" \
    macos/VideoTiming.swift macos/VideoTimingTest.swift -o "$work/VideoTimingTest"
"$work/VideoTimingTest" "$work/delayed.mov"
echo "Verified AVFoundation timing without external video tools"
if [[ "${1:-}" == "--probe-only" ]]; then exit 0; fi
cargo test --locked --bin halfgrain --test studio --test movie_timing --no-run --message-format=json > "$work/tests.jsonl"
python3 - "$work" <<'PY'
import json, os, pathlib, shutil, subprocess, sys
work = pathlib.Path(sys.argv[1])
tests = {"studio": "movie_roundtrip", "movie_timing": "trim_preserves_flash_and_click", "halfgrain": "workspace::tests::timeline::trim_and_play_video"}
executables = {}
for row in (work / "tests.jsonl").read_text().splitlines():
    item = json.loads(row)
    if item.get("executable") and item["profile"]["test"]:
        executables[item["target"]["name"]] = item["executable"]
contents = work / "Native test.app" / "Contents"
(contents / "MacOS").mkdir(parents=True)
shutil.copytree(work / "Halfgrain.app" / "Contents" / "Helpers", contents / "Helpers")
failed = False
for name, test in tests.items():
    runner = contents / "MacOS" / name
    shutil.copy2(executables[name], runner)
    attempts = 3 if name == "halfgrain" else 1
    for attempt in range(1, attempts + 1):
        print(f"Running {test} ({attempt}/{attempts})", flush=True)
        result = subprocess.run([runner, "--exact", test, "--ignored"],
                                env=dict(os.environ, HALFGRAIN_TEST_NATIVE="1", TMPDIR=str(work.resolve())),
                                capture_output=True, text=True)
        print(result.stdout)
        if result.returncode or "1 passed" not in result.stdout:
            print(result.stderr, file=sys.stderr)
            failed = True
            continue
        for line in result.stderr.splitlines():
            if name != "studio" or line != "Video ended before the requested frame":
                print(line, file=sys.stderr)

if not failed:
    print("Verified native movie export, short-input rejection, track offsets, trim and playback")
    sys.exit(0)

print("Native integration failed. Checking codecs independently with the packaged helper.", flush=True)
helper = work / "Halfgrain.app/Contents/Helpers/HalfgrainVideo"
def check(label, *args, data=None):
    try:
        result = subprocess.run([helper, *args], input=data, capture_output=True,
                                env=dict(os.environ, PATH="/usr/bin:/bin"), timeout=45)
    except subprocess.TimeoutExpired:
        print(f"{label} timed out")
        return
    if result.returncode:
        print(f"{label} failed ({result.returncode})", result.stderr.decode(errors="replace"))
    elif data is None and len(result.stdout) != 96 * 64 * 4 * 10:
        print(f"{label} returned incomplete or unexpected frame data")
    elif data is not None and (not args[1].is_file() or not args[1].stat().st_size):
        print(f"{label} produced no file")
    else:
        print(f"{label} succeeded")

check("H.264 decode", "read", work / "check.mp4", "10", "0", "10", "96", "64")
pixels = bytes([80, 90, 100, 255]) * 96 * 64 * 10
for codec, filename in [("mp4", "output.mp4"), ("prores", "output.mov")]:
    check(f"{codec} encode", codec, work / filename, "96", "64", "10", "10", "0", data=pixels)
print("If codecs fail in a restricted runner, repeat ./scripts/test-macos.sh in a regular macOS Terminal.")
sys.exit(1)
PY
