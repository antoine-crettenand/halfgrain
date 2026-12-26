# Halfgrain · Refactoring checks

25 December 2026 · [Plan](refactoring-plan.md) · [Development checks](development.md#preview-performance-and-regression-checks)

## What changed

Preview requests and results now have one owner in [preview.rs](../src/bin/halfgrain/preview.rs). A palette draft can restore the settled texture and its ink coverage together. Playback and temporary previews still use separate worker queues. Changing documents, Adjusted or Solo invalidates outstanding results. Palette extraction keeps its own revision.

The [image control module](../src/params/image_controls.rs) supplies the rules for Hue, Saturation and Blur. The render cache and timeline palette key now use the same [adjustment inputs](../src/engine.rs) that the image stage reads. Negative noise denoises the source. Positive noise and finishing effects leave the adjusted image reusable. Project fields, colour math, control order and render quality settings are unchanged.

## Verification

| Build | Standard Rust | Extra FFmpeg | Reference files matched |
|---|---:|---:|---:|
| Original development snapshot | 485 | 7 | 62 captured |
| Preview changes alone | 490 | 7 | 62 / 62 |
| Both phases isolated | 497 | 7 | 62 / 62 |
| Combined workspace with concurrent Overprint edits | 500 | 7 | 62 / 62 |

Each standard run deferred ten checks. Seven used FFmpeg. The baseline and combined builds also ran the two large-image checks and the animation benchmark separately. A 182 MP TIFF opened and Full previews matched decoded PNGs at 12, 24 and 50 MP. Formatting, Clippy with warnings denied, whitespace checks and three notice tests passed.

Four ordering tests ran against the original preview code before extraction. A fifth covers failure recovery. The [ordering cases](../src/bin/halfgrain/workspace/tests/preview.rs) inject worker results directly, including stale stills and video frames during a seek. Existing headless editor tests exercise canvas geometry, drag release, Adjusted, Solo, palette cancellation, Phosphor history and undo. Three cache tests ran before changing the implementation. Other new cases cover validation, history labels, animation, restart and project reopen.

**Concurrent work.** During verification, separate Overprint edits changed Solo from greyscale to ink on paper and revised picker selection. Applying only the concurrent engine changes to the original snapshot changed exactly four Solo PNGs. The other 58 files stayed identical. Both isolated phases used the untouched original manifest. The combined build used the independently rendered coloured Solo set. A picker position test failed during those edits and passed in both completed combined runs. The refactor includes no visual redesign.

**macOS.** Both ad hoc signed packages passed archive, signature, icon, notice, document event and AVFoundation timing checks. Native movie round-trip and timeline playback failed on both builds in the restricted runner. Direct helper checks failed to decode H.264 (AVFoundation −11821) or encode H.264 and ProRes (−11834). FFmpeg passed separately. Native playback and export still need verification on a Mac with those codecs available. UI checks ran through egui's headless harness.

## Timing

Same Apple Silicon Mac, optimised development profile, six Rayon threads, one benchmark at a time. Values are the median of three runs of each existing benchmark. Each slider uses 32 timed changes. Video uses a rotating tonal halftone and 60 timed frames after warm-up. These measurements exclude GPU presentation.

| Slider | Baseline median / p95, ms | Combined median / p95, ms |
|---|---:|---:|
| Draft hue | 5.77 / 6.01 | 5.70 / 6.05 |
| Draft spread | 2.96 / 3.12 | 2.98 / 3.12 |
| Draft halftone angle | 7.30 / 7.67 | 7.32 / 7.52 |
| Standard hue | 14.99 / 16.11 | 14.69 / 15.01 |
| Standard spread | 4.47 / 4.59 | 4.55 / 4.68 |
| Standard halftone angle | 26.34 / 27.73 | 26.42 / 27.32 |

| H.264, no smoothing | First frame, ms | Steady median, ms | Steady p95, ms | Throughput, fps |
|---|---:|---:|---:|---:|
| 1080p Draft | 57.9 → 59.4 | 10.07 → 9.88 | 10.47 → 10.25 | 99.3 → 100.6 |
| 1080p Standard | 77.3 → 78.6 | 26.61 → 26.94 | 27.26 → 27.69 | 37.6 → 37.1 |
| 4K Draft | 101.9 → 104.7 | 9.94 → 9.96 | 10.17 → 10.33 | 100.9 → 100.3 |
| 4K Standard | 125.9 → 125.7 | 28.85 → 28.74 | 29.66 → 29.65 | 34.6 → 34.5 |

The arrows run from baseline to combined. Median peak resident memory was 160 → 165 MiB for sliders, 779 → 779 MiB at 1080p and 3,292 → 3,304 MiB at 4K. Peak memory comes from the child process via macOS wait4.

At 50% smoothing, 1080p Standard p95 increased from 27.84 to 30.62 ms. A first alternating run varied enough to miss five 30 fps deadlines in one combined trial. Four more paired trials with alternating order gave a median of 27.17 → 27.69 ms and p95 of 27.72 → 28.31 ms. Both builds met the 30 fps deadline on all 240 frames in that follow-up. At 4K with 50% smoothing the initial median was 29.92 → 30.15 ms and p95 was 30.63 → 31.07 ms.

A final isolation run measured 1080p Standard with 50% smoothing at 27.43 ms for the baseline, 27.92 ms after phase 1, 27.48 ms after phase 2 and 27.95 ms in the combined workspace. The benchmark calls the worker directly, bypassing desktop preview state. These measurements do not identify a single cause for the small slowdown. The initial p95 spike did not persist across trials.

## Packed sources, history and frame selection

26 December 2026 · Linux x86-64, two cores, FFmpeg 6.1 · Compared with the workspace as it stood on 25 December

Eight-bit pictures without a colour profile now stay packed in memory. Pictures with an ICC profile and deeper formats still use floats. Four copies of a 4900 × 5880 px JPEG without a profile were open during the memory check. Values are medians.

| Measurement | Before | After |
|---|---:|---:|
| Memory for four open pictures, MiB | 1,452 | 463 |
| Open one picture, ms | 888 | 369 |
| Export with Blur 20, ms | 2,603 | 2,082 |
| Plain export, ms | 855 | 858 |
| 1600 × 900 video frame, Standard preview, ms | 90.4 | 92.4 |

All 62 reference files matched byte for byte before and after on this machine. That run predates the merge with the Contour density limit. The two large-image checks passed. Six of the seven FFmpeg checks passed. `movies_report_colour_and_preserve_native_pixels` fails with FFmpeg 6.1 before and after, because the ProRes stream reports no colour range. macOS packaging, native codecs and the animation benchmark were not run.

## Code distribution

The combined working tree contains 44,974 code lines across Rust, Objective-C, Swift, Python and shell. Counts exclude 2,068 blank and 141 comment-only lines. Embedded catalogue declarations count as code. Binary assets, project fixtures, dependencies and build output are excluded. Rust test-only items are counted separately even inside production modules.

| Production area | Lines |
|---|---:|
| Rendering | 7,592 |
| Browsers, inspector and export UI | 3,648 |
| Palettes, picker and styles | 2,998 |
| Desktop timeline | 2,238 |
| Documents and history | 1,938 |
| Canvas, layout and widgets | 1,851 |
| Motion, video and sequence export | 1,689 |
| App, preview and workers | 1,580 |
| Parameter model and colour | 1,546 |
| File formats, projects and exports | 1,421 |
| Native macOS | 281 |
| **Production** | **26,782** |

The 17,813 test and verification lines comprise 9,115 desktop, 6,846 integration, 1,641 library, 22 native and 189 verification script lines. Build tools and the standalone preview benchmark account for 379 more lines. The isolated refactor added 210 production lines and 384 test lines to the original 26,545 production and 17,310 test lines.

## Reproduce the comparison

The workspace Git index was read-only. An isolated local repository captured the uncommitted development files, including the version 2 fixtures, before any refactoring. The working branch and index stayed untouched. The two verified Git bundles and reference outputs live under the ignored `.metrics/refactor/` directory. Keep that directory with this checkout to repeat the comparisons. A fresh clone alone lacks those local files.

| Snapshot | Local revision |
|---|---|
| Parent in the working repository | `cbd1461ce39c3934e73a63dce4455500f25dab3a` |
| Baseline | `dec739189358d8575734fa032916e003b412f6e4` |
| Phase 1 | `11272189f0c948ae5745457cf93e0ccf0af63d58` |
| Phase 2 | `4a7b44bd337817a012e71e965fb4be323b60ae3e` |
| Additional still-to-video test coverage | `55710735773a02ada4b6b136d171801b55bfaa93` |

Run from the repository root with the locked Rust dependencies cached and FFmpeg installed. The commands create an isolated checkout. The harness compares all PNGs, proof and plate files, masks, source settings, extracted inks and both trimmed sequences. Both Full previews and decoded exports must agree.

```sh
evidence="$PWD/.metrics/refactor"
work=$(mktemp -d)
git clone --no-hardlinks . "$work/source"
git -C "$work/source" fetch "$evidence/baseline.bundle" HEAD
git -C "$work/source" switch --detach FETCH_HEAD
git -C "$work/source" fetch "$evidence/phases.bundle" HEAD
for rev in dec7391 1127218 5571073
do
    git -C "$work/source" switch --detach "$rev"
    "$evidence/check-refs.sh" "$work/source" "$work/$rev"
done
"$evidence/check-refs.sh" "$PWD" "$work/combined" "$evidence/companion/manifest.txt"
```

The original manifest SHA-256 is `8caffc84da94f589f4c3996233766c7b6c9d79fa69e0efd5adecf362f20f1ef3`. Input settings, dimensions, movie backend and export details are in `reference-notes.md` beside the harness. The `logs` directory retains individual test names, skipped checks, timing runs and native errors. Its suite prefixes are `baseline`, `pure1all`, `pure2` and `integrated`. The original timing runs use `baseline` and `final`. The alternating comparisons use the suffixes `pair` and `quiet`, and the four isolated runs use `isolate`.
