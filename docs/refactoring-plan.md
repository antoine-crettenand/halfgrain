# Halfgrain refactoring plan

**25 December 2026 · Phases 0–2 implemented · Phases 3–4 extracted, with one check open in each** · [Verification and baseline](refactoring-verification.md)

Preview state now owns which worker results can replace the canvas and when a palette draft can restore the displayed frame. Hue, Saturation and Blur share control definitions. Document history and timeline sampling now have single owners too. Unticked items below are still to do.

Keep the current Rust and egui stack, compact interface, rendering algorithms and macOS helper. Preserve the behaviour of the agreed development build. Leave older project formats and retired effects unsupported. Any intentional change to pixels, controls or file formats belongs in a separate feature or bug fix.

## Sequence and effort

Estimates are developer-days for one developer using coding assistance, including tests and review. Re-estimate after the first working change. The full plan assumes the existing engine stays in place.

| Phase | Deliverable | Days | Cumulative |
|---|---|---:|---:|
| 0 | Reproducible starting point | 1–2 | 1–2 |
| 1 | One owner for preview requests and displayed results | 2–4 | 3–6 |
| 2 | Shared rules for image adjustments and their caches | 2–4 | 5–10 |
| 3 | Predictable undo and failed-save recovery | 2–4 | 7–14 |
| 4 | Shared frame selection for playback and export | 2–4 | 9–18 |
| 5 | Final verification and removal of superseded paths | 1–2 | 10–20 |

**First decision point — after phase 2.** Stop there if preview changes stay local and adding an adjustment no longer requires several independent definitions. Prioritise phase 3 if document handling is changing, or phase 4 if animation is next. Neither depends on the other. Run the final checks for whichever work ships.

## 0. Establish the baseline

- [x] Capture the current source, Overprint and print export modules, tests, version 2 fixtures and assets in an isolated baseline commit. Record the exact revision. Keep subsequent Solo and picker changes separate.
- [x] Confirm the baseline builds from a clean checkout. The repository script uses `git archive HEAD`, which excludes local edits and untracked files. Run it only once the intended baseline is committed.
- [x] Record passing, failing and skipped tests by backend. The previous cleanup passed 481 Rust checks. The working tree has since gained plate and print export work. Establish a fresh count and retain the actual test names.
- [x] Save reference outputs for a fixed image, an automatic Indexed palette, an Overprint plate set and a trimmed variation loop. Record the source, settings, quality, output size and movie backend so each comparison is repeatable.
- [x] Run the [existing benchmarks](development.md#preview-performance-and-regression-checks) three times on the same idle Mac. Record median and p95 slider latency, first video frame, steady playback and peak memory. Include Standard halftone and 4K video startup.

**Exit when** another checkout can reproduce the baseline. Record any pre-existing failure separately. Keep the original frames and expected checksums fixed throughout this work.

## 1. Put preview decisions in one place

Start in [main.rs](../src/bin/halfgrain/main.rs), [worker.rs](../src/bin/halfgrain/worker.rs) and [palette adjustment](../src/bin/halfgrain/palettes/adjust.rs).

**First change, tests only.** Deliver synthetic results to `accept_preview` and `reject_preview` in a controlled order. Reuse existing cancellation and playback tests. Add missing cases without relying on worker timing.

| Sequence | Required result |
|---|---|
| Request stills A and B, receive A first | A can appear while B remains pending. Only B can update the final extracted palette. |
| Display B, then receive A or its failure | B stays visible. Its quality, error state and coverage stay intact. |
| Seek video, switch documents, toggle Adjusted or change the solo plate | A result from the previous frame or invalidated view cannot replace the requested view. |
| Cancel a palette draft | Restore the settled texture, coverage and playhead. If the original render was pending, request a fresh preview at the selected quality. |
| Apply the draft, then undo | Apply records one edit. Undo restores the prior inks and assignments. Temporary previews leave Phosphor history intact. |

- [x] Extract a private `PreviewState` in the desktop app. Move request numbering, result acceptance, invalidation and quality decisions first. Keep palette extraction's `revision` separate from preview request IDs.
- [x] Move displayed texture, coverage, pending status and error handling behind that state. Give palette editing explicit operations to capture and restore a settled preview. Keep texture upload on the UI thread.
- [x] Keep the existing transient and playback worker queues. Preserve `PreviewContent::Live` and `Variations`. Adjusted shows the live image during a transition. Solo remains temporary and never enters history or exports.

**Exit when** palette, timeline and document code can invalidate or restore a preview without writing request counters directly. All ordering cases pass, including during drag and release.

## 2. Make an image adjustment safe to change

Use **Saturation** as the first complete example. The adjustment stage now reads [Adjustments](../src/engine.rs) directly. These inputs also identify the cached image and contribute to the timeline's automatic palette key.

- [x] Add a test that reuses one `RenderContext` while changing Saturation and returning to its original value. Compare each step with a fresh render on a colourful source. Include automatic Indexed inks and an inactive Tonal case.
- [x] Use a small typed definition for the scalar's range, step, default, unit and applicability. Reuse it in the inspector, validation, history and timeline where the rules coincide. Follow the [shape controls](../src/shape.rs) example. Keep the current serialized field names.
- [x] Replace the partially populated `Params` cache key with explicit adjustment inputs. Make the adjustment stage consume those inputs so a newly read value also participates in cache equality. Adapt both [AdjustCache](../src/engine/pipeline.rs) and [Timeline::palette_key](../src/motion.rs). Preserve the distinction between denoising and added noise, effect order and palette-specific dependencies.
- [x] Repeat for Hue and Blur. Extend the approach only where it removes duplication. Keep coupled black, midpoint and white limits together. Leave specialised ink, pattern and effect controls with their existing owners.

**Exit when** the three controls agree on defaults, limits, labels and availability. Cached and fresh pixels and inks match. Changing only a finishing effect still reuses the adjusted image. Check project reopen, restart, undo and animation for the pilot controls.

## 3. Separate edit history from document ownership

- [x] In [history.rs](../src/bin/halfgrain/history.rs), test the chronological choice between shared settings and document-local timeline or variation edits. Use the same selection for the undo hint and the operation itself. Keep both histories and their existing ownership.
- [x] In [DocumentStore](../src/bin/halfgrain/projects/store.rs), extract the decision inside `rejoin_batch`. Compare each editor with the saved baseline, including the latest undo and redo record IDs. Cover keeping the batch, adopting the detached editor and preserving two divergent editors. Let the store move editors and let the app update the UI.
- [x] Exercise the difficult case. Begin saving image A as a project, edit A, switch to B, edit B and undo B. Fail A's save while B is active. Redo on B must work without changing A. Verify recovery after further independent edits to both documents.
- [ ] Check that dragging creates one edit, switching the selected ink or solo plate creates none, and undoing a plate removal restores its locks and a valid selection. Save immediately after changing Seamless loop and reopen the project.

**Exit when** the UI can report a save result without deciding which settings or history survive. External file changes still prevent overwrite. A failed save or document switch loses no edits.

## 4. Share frame selection across playback and export

[Timeline::sample](../src/motion.rs) already applies tracks and motion. The remaining choices are spread across the [desktop timeline](../src/bin/halfgrain/timeline.rs), [worker](../src/bin/halfgrain/worker.rs) and [sequence export](../src/motion/export.rs).

- [ ] Compare the first, middle, last and wraparound frames of a trimmed loop. Include a variation transition on moving video, Recolour, automatic inks, a reused effect ID with a different kind and a seek with Phosphor enabled.
- [x] Extract the shared decision for one timeline position. Resolve the look or variation pair, sequence palette and output grid once. Keep proxy quality, Adjusted, solo and palette drafts in the preview path. Keep file writing, cancellation, audio and codec handling in export.
- [x] Move video reader, timing and poster functions alongside the existing video backend in a separate mechanical change. Keep the Rust entry points used by the app and integration tests. Skip this move if it requires changing decoder behaviour.

**Exit when** Full previews and lossless sequence frames agree at matching dimensions, input and history. Both variation looks use the same decoded frame. Draft and Standard retain their own reference checks. The last frame advances naturally into the first without inserting a duplicate.

## 5. Verify and finish

Run focused tests during each change and the standard suite after each phase. Split mechanical file moves from changes to behaviour. If a comparison fails, isolate or revert the smallest affected change and retain the failing case. Never update a reference just to make a refactor pass.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo test --locked --bin halfgrain --test studio --test mp4 --test variation_transitions -- --ignored --skip animation_preview_benchmark
git diff --check
```

- [ ] Repeat the clean-checkout run with `./scripts/with-clean-checkout.sh cargo test --locked --all-targets`. Run the [large-image and animation checks](development.md#preview-performance-and-regression-checks) separately. Investigate any repeatable regression beyond baseline variation before merging.
- [ ] Compare print masks, screened and unscreened plates, DPI and proof output. Confirm a failed print export leaves no partial set. Run the project save, relink, recovery and restart cases with both embedded and linked sources.
- [ ] Build with `./scripts/package-macos.sh` and verify using `./scripts/test-macos.sh` on a Mac with native codecs available. The earlier restricted run could probe timing but could not decode H.264 or encode H.264 and ProRes. Record native and FFmpeg results separately.
- [ ] Open the packaged app from Finder. Check panel geometry and shortcuts, drag an Image slider, cancel a palette edit, switch solo plates, scrub a transition, save, reopen and export. Compare with the baseline.
- [ ] Remove superseded helpers as their last callers move. Update [development notes](development.md) with the final owners of preview state, adjustment inputs, history and frame selection. Leave no duplicate implementation or compatibility adapter behind.
