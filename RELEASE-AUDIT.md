# Halfgrain 1.0 RC3 licensing update

23 December 2026 · Apple silicon · Ad hoc signed candidate

The [notice review](notices/README.md) covers all 129 normal dependency versions in each macOS inventory, including 24 reviewed fallbacks. The signed ZIP passed the resource comparison. RC3 replaces the undocumented stochastic tile and updates the Stochastic test references. The other pattern fingerprints are unchanged. The owner confirmed the origin of the sample image.

The previous RC findings below are historical. The updated RC3 build includes the [MIT License](LICENSE) for Halfgrain and separate third-party notices. Keep this candidate separate from stable until the release checks are complete. The host video run, GUI smoke test, hosted CI, Developer ID distribution and clean-machine verification remain separate from the notice review.

---

# Halfgrain 1.0 RC2 update

23 December 2026 · Apple silicon · Local testing only

RC2 incorporates the menu regression fix below. The desktop suite passed 99 tests. The full automatic run passed 248 tests plus two FFmpeg integration tests. The app and helper remain ad hoc signed. The icon, bundled font notices, archive checksum, document event simulation and native timing checks passed. The new ZIP needs its own host video run and Finder smoke test.

The app uses one master PNG for the native bundle and runtime icons. The build collects dependency texts from Cargo archives. Twenty-four package versions in the arm64 inventory lack top-level license files. Their declarations and upstream URLs appear in the notice inventory. Review those sources and the embedded sample and stochastic tile before public release. No app license has been selected.

The original RC1 findings below are historical. The Git index was read-only during RC2 preparation. A binary source patch against 3166e08 accompanies the local build. Commit the complete working tree and validate hosted CI before tagging.

---

# Halfgrain 1.0 RC1 release audit

23 December 2026 · Apple silicon · Local testing only

Hold public 1.0. The candidate passed the exercised rendering and file workflows, but a native menu command can edit a document after the user dismisses Export. Complete the distribution checks below on a new candidate.

## Candidate identity

- Archive `Halfgrain-1.0.0-rc.1-arm64.zip`, SHA-256 `c6643b785c94efa062f3bb3a12bf81a3faace6b9d725150d8c1d7bcb186c2350`. This identifies the rebuild after the CoreVideo fix. Earlier ZIPs used the same filename.
- About version `1.0.0-rc.1`, bundle version `1.0.0fc1`, short version `1.0.0`, identifier `studio.halfgrain.editor`. Both executables target macOS 11 on arm64. Compatibility on the minimum OS remains untested.
- The app and helper have ad hoc signatures. Archive integrity, architecture, document declarations, a simulated document event and AVFoundation timing passed.

## Release findings

1. **Deferred menu edits.** In an isolated test, queue the native Invert action during Export, process events, dismiss Export and process another frame. The image inverts on that last frame. In `projects.rs`, `project_events` returns before consuming queued menu commands. In `main.rs`, `workspace_input` also skips the handler during import. An isolated patch drains blocked commands and preserves subsequent edits. It passed all 99 non-ignored desktop tests including the new regression. The patch leaves blocked commands inert. Check menu availability and Quit behavior during both dialogs before adopting it.
2. **Source reproducibility.** HEAD `3166e08` is 0.9.0. The audit began with 29 modified and 11 untracked files, including the build script, native sources, Rust modules, version and test scripts, and v1 fixtures. A test copy without the fixtures failed three tests. Review and commit the complete candidate, preserve executable modes, and require a fresh checkout CI pass before tagging. Give the next build a distinct version.
3. **Distribution material.** No bundled third-party notices or app icon were present. The repository has no top-level app license or Cargo license declaration. Decide distribution terms separately from dependency acknowledgements. The locked arm64 normal dependency tree contains 145 external package versions including procedural macros. This is an inventory, not a list of linked binaries. Review the crate notices and embedded fonts, especially `epaint_default_fonts` (Hack, Noto Emoji, Ubuntu Light, egui icons and emoji icons). Include the selected notices in the signed bundle. README credits Unscii. Record the source and redistribution basis for the embedded sample photograph and stochastic tile. No rights determination was made.
4. **Public package.** Verify a Developer ID build, notarization, stapling, signature and checksum of the final archive. Install that exact download on a clean Mac without Homebrew. Check real Finder launches, app identity, icon, About, and access to native codecs. No upload or signing identity change was performed.

## Workflow evidence

The audit reran 98 desktop, 4 v1 compatibility and 13 studio tests successfully. They cover editing and undo, snapshots, multiple documents, recovery, stale saves, damaged archives, symbolic links, rendering and export. The earlier host run of this rebuilt ZIP passed native movie round-trip and three consecutive trim, audio and playback runs. The previous full suite and stress results are separate from this targeted rerun.

Desktop permissions prevented direct GUI testing. On a clean Mac, open a project from Finder cold and again with another document active. Change a pattern and ink, undo and redo, save a copy, reopen it and compare the preview and exported PNG. Verify that cancelling Export or video import never applies a delayed edit. Confirm that closing a modified document offers a safe way back, then trim a movie with audio and check the output in a separate player.
