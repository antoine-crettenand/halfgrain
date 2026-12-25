# Granular video instrument

Implementation roadmap for a standalone macOS companion to Halfgrain · December 2026

**Product test** — Can you hold a single gesture from an old tape, let neighbouring moments drift into it, then release it back into motion in time with a piece of music?

Start with a person turning towards the camera. Drag across the turn until the eyes meet the lens. Hold that moment. Let small pieces of the movement repeat at slightly different times. Slowly widen the interval until several versions of the face coexist. Close it again and resume the shot. The original recording supplies every image.

Build this interaction first. If it only looks like a dissolve, improve the timing and selection of grains before adding another effect.

## 1. Scope and decisions

| Stage | What the artist can finish |
| --- | --- |
| Playable prototype · P0–P2 | Explore one short shot, freeze the read position, vary grain timing and render a repeatable study for Halfgrain. |
| Composition beta · P3–P5 | Save a performance, localise grains within the image, shape a phrase against music and render a loop. |
| 1.0 · P6–P7 | Reopen an archive project, relink media and deliver a dependable full-resolution movie on a clean Mac. |

Use a separate Git repository, binary, bundle identifier, preferences and document type. The name and file extension can wait until P3. Keep Halfgrain RC3 unchanged. The exchange format is a movie. Neither app needs the other installed.

One source selection, one output clock, one granular engine, one optional reference track. Keep editing, final audio mixing, grading, palettes, halftones and dithering in their existing tools. Defer live capture, MIDI, optical flow, feedback, multiple layers, plug-ins and node graphs. Reconsider each only after finishing a real music visual.

### What to borrow from Halfgrain

These paths refer to the Halfgrain checkout reviewed for this plan. Start with the smallest useful pieces. Preserve licence notices for copied code and avoid a shared framework until both apps have stable requirements.

| Reference | Reuse or adapt | Boundary |
| --- | --- | --- |
| `src/bin/halfgrain/design.rs`, `widgets.rs` | Typography, spacing, numeric editing, panel styling | Remove dependencies on image settings. |
| `src/bin/halfgrain/timeline/import.rs`, `timeline/transport.rs` | Trim handles, time entry, stepping, transport conventions | Separate the source range from output duration. |
| `src/bin/halfgrain/worker/`, `history.rs` | Preview cancellation, revision checks, grouped edits | Caches and transport state stay out of undo. |
| `src/motion/video.rs`, `macos/Video.swift` | Native process management, decode and encode experiments | Sequential readers alone cannot serve scattered grain requests. Preserve presentation timestamps. |
| `src/motion/export.rs`, `scripts/build-macos.sh` | Cancellation, packaging and validation patterns | No dependency on the dither pipeline or its project schema. |
| `src/bin/halfgrain/workspace/tests.rs` | Headless interaction tests | Add clock, scrub and performance-recording fixtures. |

## 2. Workspace

Use Halfgrain’s dark graphite surfaces, macOS system fonts, compact controls and warm amber selection. Keep the picture still when panels open. At launch show a quiet drop target with Open Movie and recent documents. Dropping a movie goes straight to a moving preview.

| Area | Default | Revealed on demand |
| --- | --- | --- |
| Toolbar | Open, document name, Original / Result, Undo, Redo, Render | Split comparison and preview quality |
| Left · Source | One filmstrip, trim handles, source time, Hold | Saved ranges on the same reel and takes with thumbnails |
| Centre | Fit canvas, pan and zoom | Split divider, full screen, optional grain boundaries |
| Right · Grains | Length, Density, Scatter, Speed, Mix | Envelope, reverse chance, seed, spatial controls and modulation |
| Bottom | Play, step, loop, output time, one ruler | Automation lanes and optional music waveform |
| Status | Output size, fps, zoom | Proxy status, dropped previews, cache diagnostics |

**Two clocks must be obvious.** Label the filmstrip Source and the ruler Output. A thin white marker shows the source position. Faint ticks show sampled moments. Amber marks the output playhead. Hold pins the source position while output keeps advancing. Dragging the source marker moves the read head. Dragging the output ruler seeks the composition. Neither changes trim. When paused, dragging Source auditions the current frame immediately. Releasing Hold resumes from the pinned position without jumping ahead.

**Interaction rules**

- Space plays or pauses. Arrows step one output frame. Hold O to see the source at the current read position. ⌘\\ restores or hides panels. ⌘K captures a take. Use standard macOS save and undo shortcuts.
- Click a number to type, Shift-drag for precision, double-click a label to reset. One drag produces one undo entry. Escape restores the starting value. Ignore transport shortcuts during text entry.
- Preserve Halfgrain’s 13 pt body, 11.5 pt numeric style, 22 pt control height, 6 × 5 pt spacing, #242424 panels and #EFB364 accent. Use system fonts through the platform. Keep focus visible and pair colour with labels or shapes.
- Start around 220 pt left and 268 pt right. Test at 1280 × 800 and 1512 × 982, including Retina scaling. Collapse secondary controls before shrinking the picture. No resizing on disclosure or during playback.
- Keep modulation depth beside its target. Show a subtle moving tick over the slider while its base value remains editable. No permanent routing matrix. A take stores settings and automation, never a duplicate movie.

## 3. Grain engine specification

A grain is a short playback of a source interval. It has a birth time on the output clock, a lifetime, a source anchor, a signed playback rate and a fade envelope. A spatial grain also has a mask. Start with full-frame grains so timing can be judged independently.

| Control | Initial setting | Behaviour |
| --- | --- | --- |
| Position | Trim start | Source read head, adjustable on the filmstrip |
| Hold | Off | Stops read-head travel. Grains continue to play. |
| Length | 320 ms | 1 output frame to 2 s, rounded to whole output frames |
| Density | 6 grains/s | 0.5–24 births/s, evenly spaced initially |
| Scatter | ±80 ms | Random source offset within ±0–2 s, bounded by the selected range |
| Speed | 1× | −2× to +2× inside each grain. At zero each grain holds its own sample. |
| Mix | 100% | Blend from the unprocessed read head to the grain result |
| Advanced | Hann, 0% reverse, seed 1 | Add a hard gate, reverse probability and a reproducible variation button after the core works |

### Reference algorithm

1. Represent output time as frame index × rational frame duration. Keep source timestamps as integer ticks with a time base. Treat all trims as half-open intervals. Decode by presentation order. Choose the latest frame whose timestamp is at or before the requested time. Clamp before the first valid sample.
2. Precompute the read-head path from transport events. Default travel is 1×. Hold sets travel to zero. A source drag writes an absolute anchor. Wrap ordinary travel within the trim. Reflect individual grain reads at the edges to avoid pulling in unrelated shots. Handle a one-frame selection as constant.
3. Place a birth at output zero. For variable density, accumulate births per frame in fixed-point and emit on integer crossings. Assign stable sequential IDs. For non-looping playback, schedule enough negative-time births to cover one maximum lifetime before frame zero. Extend the starting controls backwards and evaluate the same read path. Loop mode uses the periodic schedule in P5.
4. At birth b, latch length L, speed v, scatter, reverse probability and mask parameters. Derive independent random values from project seed, grain ID and field ID with a specified versioned generator. Changing mask size must never change the selected source times.
5. For output time t in [b, b + L), read source time head(b) + offset + v × (t − b), reflected into the trim. Use the selected direction once per grain. For a new Hold gesture, let grains already in flight finish naturally. Weight sample k of N by sin²(π × (k + 0.5) / N). A one-frame grain has weight one.
6. Multiply each weight by its spatial mask. Accumulate linear-light RGB in grain ID order and divide by total weight per pixel. When weight is zero use the dry frame. Blend the result with dry using Mix. Convert to the output colour space once. Define Mix 0 as an exact dry bypass.
7. Seeking, playback, still inspection and export consume the same immutable plan. Index active intervals by output frame. Rebuild from the earliest affected event when editing. Keep an independent slow evaluator as the test oracle.

**Worked example.** At 25 fps, 320 ms lasts eight frames. At five births per second, grains start five frames apart. Hold at 10.00 s with zero scatter and speed 1×. At output frame 6, the grains born at frames 0 and 5 read 10.24 s and 10.04 s respectively. At speed zero both read 10.00 s. This is the first golden test.

**Avoid the blur trap.** Display estimated overlap as Length in seconds × Density inside Advanced. Let sparse schedules expose the dry signal. Offer a hard envelope for crisp cuts. Compare the same gesture with a single grain, two overlapping grains and six. If the picture becomes uniformly soft, reduce overlap or introduce local masks. Never silently change the artist’s settings.

## 4. Technical foundation

Start with Rust, eframe/egui, serde and a CPU reference compositor. Use the same UI conventions as Halfgrain. Benchmark before selecting a GPU backend. If blending dominates, prototype wgpu on Metal against the CPU reference. If seeking dominates, fix decode locality first. Keep the grain scheduler independent of the renderer.

| Module | Responsibility | Main invariant |
| --- | --- | --- |
| project | Versioned document, edits, history, relinking | No decoded frames in saved state |
| media | Probe, timestamp index, field handling, proxy creation, decoder | Every sample retains source identity and time |
| score | Read path, modulation, births and interval index | Same project and frame yield the same ordered sample requests |
| render | Sampling, masks, colour conversion and compositing | Resolution changes leave timing and geometry intact |
| preview | Transport, worker queue, cache and presentation | Stale results never replace a newer revision |
| export | Offline frame iteration, encoder and verification | Every requested frame is written exactly once |
| desktop | Canvas, inspector, menus, keyboard and dialogs | UI never blocks on decode or disk I/O |

### Archive media and memory

- Probe rotation, field order, pixel aspect, colour matrix, transfer, range, frame timestamps and audio offset. Display ambiguous metadata in Import Details. Offer explicit overrides and preserve them in the project.
- Start with progressive SDR. For interlaced tape, inspect a moving edge at 100%. Provide field-order override and a tested deinterlace path before temporal sampling. Until supported, explain the limitation and require a progressive transfer. Preserve 4:3 display geometry even with non-square samples. Flag unsupported HDR.
- Index the selected interval, never the entire reel in RAM. Use short sequential decode runs, a disk proxy keyed by media identity and import settings, and a byte-limited memory cache. Deduplicate identical sample requests. Prioritise visible frames, then prefetch likely future requests. Cancel obsolete jobs on trim or seek.
- A 960 × 540 RGBA8 frame takes about 1.98 MiB. Eight seconds at 25 fps takes about 396 MiB. Start with a 512 MiB decoded preview cache and a separate bounded queue for staging. Account for GPU copies, linear buffers and decoder surfaces independently. Evict by bytes and expose a disk-cache cleanup action.
- At full resolution, sort missing reads into source runs, then blend in stable ID order. Stream or tile accumulation when the active set exceeds memory. Never decode a long-GOP movie from the beginning for every grain. Never substitute proxies in a final render.
- Store temporary proxies locally. Close decoders and release file handles on cancel, relink or document close. No network dependency.

## 5. Delivery sequence

Estimates are planning ranges for one developer familiar with Halfgrain, in focused working days. Re-estimate after measuring P2. Each stage ends with a usable build and a recorded decision to proceed, simplify or revisit.

### P0 · Establish the visual test · 1–2 days

- Choose three 8–15 second transfers with a face turning, a fixed camera and moving pedestrians, and moving water or lights. Keep private footage out of Git. Create synthetic frame-number, moving-bar, hard-cut and colour-patch fixtures.
- Create the separate repository, build script, minimal window and test runner. Establish one 25 fps progressive test path and a reproducible release benchmark command.
- Save a straight export and a simple repeated-frame loop as comparison material. Apply identical Halfgrain settings to both.

**Exit** — A clean checkout opens the fixture. Record source dimensions, timing, colour and the baseline handoff. No creative controls yet.

### P1 · Prove the grain model · 3–5 days

- Implement the clock, trim, read path, deterministic generator, envelopes and CPU renderer. Predecode only a short bounded proxy. Add a developer-only frame-plan inspector.
- Render the worked example, reverse, held, sparse and overlapping cases. Produce one ten-second study as an image sequence and encode a review movie.
- Test random seeks against sequential output, one-frame sources, first and last frames, seed stability, zero weight and the dry bypass.

**Exit** — Render twice and compare raw frame hashes on the same build. Verify no samples escape trim. Watch the three studies both raw and dithered. If the gesture disappears into blur, tune birth spacing and envelopes here.

### P2 · Make it playable · 4–6 days

- Build the source filmstrip, Hold, transport, canvas, five controls and original comparison. Add typed entry, grouped undo, keyboard focus and panel toggling.
- Separate the UI and decode worker. Coalesce slider events, discard stale results and refresh the paused frame after every edit. At playback speed skip late presentations while maintaining the output clock.
- Add a fixed-rate movie export for the prototype. Capture a snapshot of the current settings, source anchor and Hold state and render a fixed-duration study from those values. Label it Render study so it is clear that unsaved live gestures are excluded. Test the result by opening it in Halfgrain and comparing the visible timing after a two-ink treatment.

**Exit** — Without instructions, an artist can find a gesture, suspend it, scatter it and return to normal playback. On the development Mac target 25 fps at 960 × 540 with four active grains and under 100 ms p95 input-to-visible response on a warm cache. Log actual results. Stop here for the first creative review.

### P3 · Make work recoverable · 4–6 days

- Add versioned projects, takes, undo, redo, recent files, atomic save, autosave recovery and missing-media relinking. Store the source fingerprint, relative and last-known paths, trim, import overrides, output time base, seed, engine version, events and settings.
- Validate fields on load. Refuse unsupported newer versions without rewriting them. Warn on mismatched replacement footage. Invalidate all derived data on relink.
- Replace prototype preloading with indexed proxies, bounded caching and background generation. Test long clips, variable timestamps and cancellation. Add an explicit output-duration field independent of source length.

**Exit** — Save, quit, move the source, relink, restore a take and reproduce the same plan. Scrub a long reel without memory growing with reel duration. Cancel proxy creation and reopen safely.

### P4 · Give grains a location · 3–5 days

- Add a folded Area section. Default to Full frame. First alternative is a soft horizontal band at its original spatial coordinates. Use normalised centre, height and feather. Add a seeded position spread. Let the user drag the band on the canvas.
- Keep the dry frame outside the band. For one masked grain, normalisation alone cancels the feather. Apply a separate coverage factor equal to the maximum active mask value after normalising grain colours. Multiply Mix by coverage. Test feather continuity and overlap.
- Compare a moving lake below a held skyline and a passing figure inside a narrow strip. Add soft rectangular patches only if a band cannot achieve a desired shot.

**Exit** — Outside the selected area the dry picture is unchanged. A feathered edge has no hard seam. Proxy and full resolution agree on mask position. Recheck after dithering for flicker at the boundary.

### P5 · Compose a musical phrase · 5–8 days

- First implement manual keyframes and recording of Position, Hold, Scatter and Mix. Arm Write explicitly. Touching a control writes only that lane until release. Keep each pass undoable. Simplify redundant events while preserving discontinuities and exact frame timing.
- Add one optional local reference track, waveform, offset and mute. Audio supplies the playback clock when enabled. On seek, resynchronise picture and waveform. The reference stays out of movie exports by default.
- Add a sine LFO and smooth seeded random modulation only after a recorded take can be replayed. Set depth and period beside the destination. Apply base automation, then modulation, then range limits. Sample grain parameters at birth and Mix per output frame.
- For loops, quantise the total births to an integer over the chosen cycle, distribute them by cumulative density and reuse IDs modulo that count. Repeat enough preceding cycles to include long grains. Wrap the read path and automation. Offer an optional short tail-to-head dissolve for discontinuous footage, with its effect on timing shown explicitly.

**Exit** — Record a 16-bar gesture, save and replay it, then compare offline output to the saved plan. At 100 BPM in 4/4, 16 bars last 38.4 s or 960 frames at 25 fps. Render two cycles and compare corresponding frames. Inspect the join in motion since periodic scheduling alone cannot hide a cut in the source.

### P6 · Deliver to Halfgrain · 4–7 days

- Implement offline full-resolution rendering with native ProRes MOV as the working master and H.264 MP4 for review. Validate encoder availability before starting. Keep an image sequence option for diagnostics or recovery. Offer an optional FFmpeg backend with explicit diagnostics.
- Provide a Halfgrain delivery preset. The reviewed RC3 timeline uses integer fps and accepts 1–120 fps and 2–36,000 frames. Preserve rational rates internally. For a 30000/1001 source suggest 30 fps delivery with timestamp-based resampling and the same running time to within one output frame. Display the conversion and keep a source-rate master option. Reject out-of-range deliveries before rendering and offer a shorter range.
- Check dimensions, pixel aspect, orientation, duration, colour tags and available disk space. Write to a temporary sibling, verify the decoded result, then rename. Preserve existing files on failure. Offer Reveal in Finder and Open in Halfgrain when available.
- Test progressive 25 fps, fractional NTSC, rotated clips, non-square 4:3 transfers, variable-rate sources, interlaced transfers and a hard cut. Compare native and optional decode paths separately. Document unsupported formats.

**Exit** — Import the master into Halfgrain, inspect first, middle and last frames, apply a fixed palette and render again. Verify duration, geometry and levels. Check that dark tones survive the second pass. Cancel a render and simulate low disk space without leaving a broken destination.

### P7 · Qualify 1.0 · 3–5 days

- Profile cold open, random scrub, playback, memory, export throughput and repeated document changes. Optimise the measured bottleneck. Add GPU work as a separately estimated milestone only if necessary.
- Test keyboard navigation, reduced motion, restored window sizes, dirty-document prompts, relaunch after a crash and Finder open. Build a signed local app and verify it on a second Mac without developer tools or FFmpeg. Plan distribution signing and notarisation separately if releasing publicly.
- Ship a small original or cleared example, a one-page guide and three reproducible studies. Run formatting, Clippy, tests, fixture renders and bundle checks in CI. Keep private material local.

**Exit** — Finish one complete music visual using the app and Halfgrain. Record every workaround. Fix data loss, timing drift, unexplained preview differences and broken handoffs before adding effects.

## 6. Verification and release criteria

| Risk | Test | Pass condition |
| --- | --- | --- |
| Scrubbing changes the composition | Seek to 100 seeded random frames and compare with sequential evaluation | Same sample IDs, times, masks and CPU pixels at equal quality |
| Preview conceals a render difference | Compare full-quality paused preview with unencoded output | Exact reference pixels on CPU. For GPU, define and report a channel tolerance before adoption. |
| Tape cadence is lost | Frame-number movie with 25 and 30000/1001 time bases | No systematic drift. Every repeated or dropped sample follows the documented time mapping. |
| Seed changes unexpectedly | Toggle panels, resize viewport, save and reopen | Identical grain schedule |
| Motion feels sluggish | Log input, enqueue, decode, composite, upload and presentation timestamps | Report p50, p95 and dropped frames over 60 s, warm and cold separately |
| Memory grows with duration | Repeat a ten-minute playback and scrub test | Accounted cache stays within its budget. Resident memory plateaus after warm-up. |
| A loop clicks visually | Compare two cycles and inspect the seam against adjacent frame differences | Identical corresponding frames and no unintended visible jump |
| The artwork is fragile | Compare raw, two-ink diffusion and four-ink ordered versions | The intended gesture remains legible in at least one dithered treatment |

Benchmark at 960 × 540 and 1920 × 1080 with 1, 4 and 12 active grains. Include a long-GOP source and a ProRes source. Record Mac model, build profile, decoder, frame rate and cache state. Separate measured results from goals. Use the M3 Ultra as the development baseline, then test a lower-memory Apple silicon Mac before publishing requirements.

## 7. First creative session

Use one 12-second shot of someone walking across a fixed frame. Make the first study at 25 fps. Keep the camera still and leave all spatial processing off.

| Output | Gesture | What to look for |
| --- | --- | --- |
| 0–3 s | Let the shot play dry | Establish the original walking rhythm. |
| 3–5 s | Hold the source and raise Mix to 100%. Use 320 ms, 6 grains/s and ±80 ms scatter. | A footfall repeats while the background stays stable. |
| 5–8 s | Widen scatter to ±700 ms and slow grain speed to 0.4×. | Several phases of the same movement coexist. |
| 8–10 s | Narrow scatter and restore speed to 1×. | The person resolves into one recognisable gesture. |
| 10–12 s | Release Hold and fade Mix to zero. | Motion resumes from the held point. |

In P2, audition these gestures by hand and use fixed settings for repeatable short exports. In P5, record the entire phrase. Keep one untreated copy. Compare both under the same Halfgrain pattern and palette. Write down which moments you would actually keep in a film.

**Planning total** — 8–13 focused days to the first playable review, 27–44 days through P7. These estimates assume reuse of the macOS media bridge, local distribution and a CPU compositor that meets the prototype target. Allow a separate estimate for GPU migration, additional codecs or public distribution. The first decision is whether the gesture is worth developing after P2.
