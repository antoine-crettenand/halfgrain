# Halfgrain

Halfgrain is a desktop app for dithering and halftoning images and animations.

## 0.9.0 feature freeze

Until 1.0, prioritize correctness, performance, compatibility and macOS distribution. Defer new creative features. Keep Cargo.lock, assets/ and tests/ (including reference fixtures) in Git so a fresh checkout can build and run the regression suite.

GitHub Actions checks formatting, Clippy, tests and the ad hoc signed macOS ZIP on pushes and pull requests. The video tests require FFmpeg and ffprobe. The animation benchmark and high-memory image test are manual checks.

## Build and test

Install Rust 1.92 or newer. Use the Visual Studio C++ build tools on Windows, Xcode command-line tools on macOS or a desktop portal for Linux file dialogs.

    cargo run --release
    cargo run --release -- photo.jpg
    cargo fmt --all -- --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo test --locked --all-targets
    cargo test --locked --bin halfgrain --test studio -- --ignored --skip animation_preview_benchmark

The desktop executable is `target/release/halfgrain`.

### Preview performance and regression checks

    cargo build --locked --example preview
    /usr/bin/time -l target/debug/examples/preview
    target/debug/examples/preview --halftone
    cargo test --locked --lib preview_tests
    cargo test --locked --bin halfgrain animation_preview_benchmark -- --ignored --nocapture
    cargo test --locked --bin halfgrain workspace::

The benchmark runs a 2560 × 1440 synthetic image through Draft and Standard previews. Each slider gets one warm-up and 32 timed changes. Hue and spread use eight automatic inks. Angle uses a tonal halftone. Pass `--halftone` to isolate the angle sweep from 1° through 33° at both qualities. The median and 95th percentile measure rendering and palette work, excluding the UI, worker queue and texture upload. Repeat runs on an idle machine with the same build profile and thread count.

On macOS, the timing command reports peak resident memory in bytes for the whole benchmark process. On Linux use `/usr/bin/time -v` for KiB. Run the executable directly so compiler memory stays out of the measurement.

Run the animation benchmark alone with FFmpeg and libx264 installed. It rotates a tonal halftone over a still and a generated 1080p H.264 clip at 30 fps. It measures 60 consecutive frames after five warm-up frames for each quality and smoothing setting. First-frame time is reported separately. Total latency includes timeline sampling, worker dispatch, decoding and CPU image conversion. Render time covers the engine alone. The 24 and 30 fps counts compare each request with the corresponding deadline. Actual display cadence also depends on scheduling, GPU uploads and presentation.

The preview tests compare decoded PNG pixels with all four quality settings for small images. Larger inputs use per-quality reference checksums because proxies can change the pixel pattern. Workspace interaction tests share a headless egui harness in `src/bin/halfgrain/workspace/tests.rs`. Run one group with a filter such as `workspace::tests::colour`.

### Build the macOS app

From the repository root, build and launch Halfgrain with these commands.

    ./scripts/build-macos.sh
    open target/release/Halfgrain.app

The script builds for the current Mac, signs the bundle ad hoc and verifies the signature. You can drag the app into Applications. To also create `target/release/Halfgrain.zip`, run `./scripts/build-macos.sh --zip` or `./scripts/package-macos.sh`. With a custom `CARGO_TARGET_DIR`, look in its `release` folder instead.

Movie import uses separately installed FFmpeg and ffprobe. Public distribution requires Developer ID signing and notarization.

## Projects and snapshots

Press ⌘S to save a **.halfgrain** project with the original image embedded. **File → Save linked copy** keeps the source at its current absolute path. Use **Relink project** to locate a moved original. The source checksum has to match.

- Press ⌘K to capture a treatment. Snapshots store settings. Their thumbnails and still exports use the base image, including when the timeline is open. Edit its name below the thumbnail. Click to restore, Shift-click for split comparison, or right-click to duplicate, export or delete. Use **End comparison** to restore the source as the reference.
- Ordinary images share the batch settings. Projects and imported movies keep individual settings. Undo and redo cover settings, timeline edits, clip trims, snapshot creation and deletion. Saving records settings, snapshots, custom screens and timeline keys. Undo history ends when you close the project.
- A dot beside File marks unsaved changes. Every 30 seconds the app stores local recovery settings for edited files, including those without a saved project. After an interruption, reopen the same project or source to recover the draft. For movies, select the same starting frame so the poster checksum matches. Recovery stores settings only. Keep the original media available.

## Timeline

Open a video or choose **Video input…** in the timeline. Drag the amber handles to trim the clip, or scrub inside the selection to preview a frame without changing the range. Start and End accept seconds or timecodes. End is exclusive. **Full clip** resets the range for videos up to 36,000 frames. **Details** shows the linked source and original duration.

Open **File → Timeline** and choose **Animate** to create a track at the current frame. Drag the ruler to preview, click a key to jump to it, or type a frame number beside the arrows. Space plays or pauses. The arrow keys step one frame at a time.

Choose **Edit live** to use the inspector values. Change a setting and click **Set key** to record the animated values at this frame. **Remove key** clears this frame across all tracks. Click a track name to change interpolation, repeat playback or remove that track.

**Advanced** contains sequence length, frame rate, smoothing, seed variation and dot motion. Imported video sets the frame rate. Use **Trim…** to change the source range or **Advanced → Unlink video** to return to the still image. **Render…** opens the format and destination options.

## Pattern size and pixel size

**Pixel size** controls the pixel grid for every pattern. Click its padlock to keep the same grid when switching patterns. **Pattern size** adjusts the spacing of marks independently where available. Its lock carries through patterns without that control. Option-click a padlock to release all locks.

## Palette collections

The **Palettes** tab groups 52 palettes from the Dithertone Pro 5.0 preset previews into five collections by mood. Swatches run from dark to light. Click a heading to fold it or a tile to apply its colours in Indexed mode. Hover over a swatch to see its hex value.

**Extract from current image** builds a palette from the picture. In Indexed mode, enter a name and click **Save** to keep the current inks in **Saved palettes**.

## Effects and paper

Click **+** beside **Before dithering** to change the source picture or beside **After dithering** to change the dithered result. The divider names the active pattern. Halfgrain processes up to 16 effects in the order shown.

Drag the dotted handle to reorder an effect or move it across the divider. Controls fold while you drag and return to their previous state when you release. The line marks the insertion point. **Paper and ink** is available under **After dithering** and stays immediately below the divider.

Click the eye beside **Before dithering** or choose **Adjusted** on the canvas to see Image adjustments and enabled before-effects. Hold **O** to check the original. Click the eye again for the dithered result. Changing views leaves exports unchanged.

Click an active effect’s name to fold its controls. The checkbox bypasses it without losing its settings. Click **✕** to remove an effect. Undo restores its settings and position. **Clear all effects** in either **+** menu removes the entire stack, including Paper and ink.

- **Look:** Glow, Chromatic aberration, CRT lines, Blur, Sharpen, Median and Gaussian noise.
- **Glitch:** Pixel sort, Slice shift, Channel shift and Block glitch. Pixel sort, Slice shift and Block glitch at full Repeat only move pixels, so after dithering they keep exactly your inks. Slice shift, Channel shift and Block glitch use a seed. Pixel sort uses the selected tone range and direction.

Use **Median** before dithering to remove isolated specks with a 3 × 3 filter. **Gaussian noise** adds monochrome grain. Open **Advanced** to change its seed. The grain stays fixed across equal-sized frames. **Sharpen** uses an unsharp mask. Open **Advanced** to widen its radius or raise the threshold to leave subtle texture alone.

Adjustable sizes are relative to a picture 1600 pixels on its long side, so the preview matches the export. Ink layers and SVG leave out effects after dithering, and Paper and ink. In settings files they are the `effects` list, for example `{"effects":[{"kind":"glow","before":false,"amount":60,"size":8,"spread":50}]}`.

### Automatic palettes

Extraction groups the picture into up to 64 clusters in OKLab and merges them in a fixed order. Adding a colour splits one swatch in two and leaves the others in place. Small clusters count for more than their area, so rare vivid details tend to keep an ink.

Click a swatch to edit its colour. Click it again to close the editor. **Spectrum** pairs a hue strip with saturation and brightness. **RGB** offers three gradient sliders with editable 0–255 values. **Swatches** gives you five rows of tints and shades plus a neutral scale. You can paste a six-digit hex colour in any view.

In Indexed mode, **Sample** temporarily shows the original image. Click a pixel to apply its colour to the selected ink, or press Esc to cancel.

Option-click to lock or unlock the colour for automatic palettes. A locked colour replaces the swatch nearest to it. You can also lock an ink in a custom palette and then choose **Extract from current image** to extract the rest around it. Locks are part of the settings, so undo, styles and JSON files include them.

Editing an ink changes its printed colour while keeping its original colour for pixel matching. This works with presets and **Current image**. The **Colours** slider stays available. Changing the count or adjusting the image can generate a different palette. When an original colour is missing, the closest extracted colour in OKLab carries the edit. Choose **Extract from current image** again to clear the edits.

Right-click an ink to disable it. Right-click again to restore it. The **Colours** slider counts all swatches, including disabled inks. Locked colours take priority when reducing the count, and at least one ink stays active.

Shift-click to select multiple inks. Command-click the destination ink to merge the selection into it. Hold Option and right-click an ink to remove it. Adding, removing or merging inks turns an automatic palette into a custom palette. Use ⌘Z to undo.

Hover over a swatch to see the share of the visible picture in that ink. In CMYK the shares can add up to more than 100% because inks overlap. The figures describe the preview.

## Choosing a dither

The browser has **40 tiles in eight sections**. Select a tile, then use the selector at the top of the inspector to try its variants. Hover over a tile to see the active variant and the number of options. The tile keeps its name and position while its preview follows your selection. Each project remembers its choices.

| Section | Tiles | Where to find variants |
|---|---|---|
| Diffusion | Floyd–Steinberg, Atkinson, Jarvis, Directional, Circuit, Wave diffusion | Jarvis includes Stucki, Burkes and the Sierra kernels. Directional combines horizontal, vertical and grid modulation. Find Tilt under Circuit and Tone bands under Wave diffusion. |
| Ordered | Bayer, Clustered, Textile, Grid | Bayer includes rows and columns. Textile includes Stitch and Weave. Grid includes Clock, Cyber and Bytewav. |
| Halftone | Dots, Grainy dots, Lines, Crosshatch, Rings, Print screen | Dots offers six calibrated shapes. Print screen offers calibrated coverage and adjustable dot gain. Lines offers 0° and 45° base angles. The Angle slider adds an offset to either base. |
| Grain | Blue noise, Static, Xerox | Choose Stochastic under Blue noise or Xerox grain under Xerox. |
| Engraving | Mezzotint, Burin, Adaptive hatch, Cross engraving, Woodcut, Stipple | Adaptive hatch also offers Variable hatch and Bitslash. |
| Modulation | Wave, Contour, Spiral, Ripple, Beam, Scanlines | Find Line warp under Wave, Topography under Contour and both beam methods under Beam. |
| Typography | ASCII, Braille, Retro type, Typewriter, Type Halftone | ASCII includes Edge ASCII, Matrix and Custom ASCII. Retro type offers PETSCII and Teletext. Typewriter includes Text. |
| Experimental | Flow field, Mosaic, Generative, Custom screen | Mosaic offers Round, Brick, Diamond and Square. Generative includes Reaction, Cellular, Voronoi, Truchet, Maze, Glyph Circuit and Topographic. |

Classic diffusion scans left to right by default. Enable **Alternate row direction** to reverse every other row. Modulation **Weight** extends bright marks backwards along each scan. For the former Medium and Heavy rows, start with horizontal Modulation at weights 1 and 2 respectively. The new formula can change the result. For Skip 4 or Skip 5, choose **Floyd–Steinberg → Skip diffusion** and set **Distance** to 4 or 5. Tilt and Circuit can increase contrast. Bayer rows and columns keep one position black in each eight-cell tile. Mosaics use two tones, even in colour modes. Line warp preserves the sampled colour in RGB mode.

Halftones rank sampled spot values across the output grid before applying the image tones. A deterministic blue-noise ordering splits ties along the same contour. Calibration depends on raster geometry and screen settings, so cropping or resizing can change pixel decisions. Dots and other symmetric spots repeat every 90°, lines every 180°. CMYK uses 15°, 75°, 0° and 45° offsets for C, M, Y and K relative to the base screen and user angle. At very short periods even correct average coverage can leave too few pixels for the dot shape. The inspector says when dots are too fine.

### Indexed halftone sampling

Choose **Indexed** in Colour, then select a Halftone tile. Open **Advanced → Sampling** in the pattern inspector. This also works for Print screen.

- **Pixel** is the default. Each pixel selects its own ink pair, preserving small details and sharp edges. Different colours can appear inside a single dot.
- **Cell** averages the adjusted image within each rotated screen cell and uses a single pair of inks throughout it. Transparent pixels contribute nothing. The output keeps the original opacity. This gives cleaner dots, but boundaries can follow the grid and fine details can disappear. Lower **Pattern size** to recover detail.

A cell crossing two colours can still pick an intermediate swatch. Use **Spread** at zero for a single ink per cell. Sampling is remembered with the pattern. Stochastic has no geometric screen cells and always samples per pixel.

Indexed diffusion uses the nearest source swatch and passes on its RGB error. Ordered indexed patterns start with the nearest source swatch and choose a second swatch by projecting the input onto candidate colour segments in weighted sRGB. At the default spread, the projection sets the mixture. Spread zero selects the nearest swatch. Exact matches stay fixed. The two-colour approximation can lose colours that would need three or more swatches to reproduce.

The Patterns tab lists one pattern per distinct look. **Dots** has a **Dot shape**: Round, which stays a true circle until neighbouring dots touch near 79% ink; Euclidean, the classic print dot that squares off and meets in a checkerboard at 50%; Diamond; Square; Ellipse, whose dots join into chains first for smoother midtones; and Gooey, whose dots melt into each other. Changing the shape keeps the dots at the angle you see. **Hex grid** packs round, shaped and ring dots in a honeycomb.

Burin draws engraved lines that swell and thin along their length. Mezzotint has the worm-like burr of a rocked plate. Woodcut cuts bold gouges that taper at both ends. Spiral starts with three arms. Tone bands lays a fine diagonal texture over alternate tone bands, and Column waves draws wider, stronger columns.

### Screens and glyphs

Open **Halftone → Print screen** and use **Screen** to choose one of six geometric screens. At neutral dot gain, calibration matches the tone of a flat patch across shapes. Turn off **Advanced → Calibrate tones** for the original response, where changing shapes can change average brightness. **Grain → Blue noise → Stochastic** uses a repeating 64 × 64 rank tile.

Find character patterns under **Typography** and connected tiles under **Experimental → Generative**. Each character occupies one cell. The default height is eight pixels on images up to 1,600 pixels on the long side. Increase **Pattern size** for larger lettering or **Aspect** for wider characters. **Tone dither** controls how much error passes to adjacent cells. Matrix uses this setting to vary its column thresholds.

- **Custom ASCII** accepts up to 64 characters. Include a space for an empty cell. **As typed** follows your sequence. Otherwise the renderer orders marks by ink coverage and supplies a blank if needed. Fewer than two usable characters fall back to classic ASCII.
- **Structure** and **PETSCII** match local shapes. **Edge ASCII** follows image gradients. **Braille** samples a 2×4 grid. **Teletext** supports 2×2, 2×3 and 2×4 grids.
- **Glyph Circuit** connects neighbouring marks. **Topographic** draws contours. **Maze** and **Truchet** use edge direction and seeded randomness. **Matrix** and **Typewriter** also use a repeatable seed.
- **Type Halftone** repeats up to 256 characters and scales each letter with tone. Supported characters depend on the font. Unsupported characters are skipped.

The six bitmap faces in `assets/unscii.hex` come from [Unscii by viznut](https://viznut.fi/unscii/) and are public domain. Glyphs use two marks in every colour mode. Tonal uses the outer inks, Indexed uses the nearest black and white swatches, RGB uses black and white, and CMYK uses the black plate. Transparent pixels carry no weight. Masks larger than 128 pixels per axis are sampled from a bounded raster cache. Saved images start their grid at the image origin.

### Reproducing the checks

    cargo test --release --locked --test glyphs

The reference tests disable tone calibration for the original screen response. The packed fixtures in `tests/fixtures` were rendered with the screen and glyph functions from `app.f861cd55bd3e540305fe.js`. Each byte stores eight decisions, least significant bit first. The tests cover 256 grey levels, a window across tile boundaries, RGB patches with rotated channels and gain, and a grey ramp with a diagonal edge and flat patch for every glyph. Indexed and CMYK use Halfgrain’s colour pipeline. The preview and export checks cover all four modes.

    cargo test --release --locked --lib flat_tone_sweep -- --nocapture
    cargo test --release --locked --test screens -- --nocapture

The threshold sweep checks all 256 input levels on a 128 × 128 grid for ten screens, six angles, all integer periods from 2 to 52 pixels and eight additional periods. The tolerance is 0.1 percentage point for whole-grid coverage under neutral settings. Local patches, other raster sizes, bleed and tone edits can differ. The integration tests check equivalent rotations, scan direction, Bayer ranks, indexed mixtures and exact swatches. They also measure low-frequency blue-noise power and check CMYK fundamentals and low-frequency composite interference on neutral patches at 4, 8 and 12 pixels per period.

## Export resolution

Choose PNG, SVG or Ink layers, then select **Export…** to pick a destination. Hover over the output dimensions to see the source dimensions and dither grid. With several pictures open, PNG offers a batch option that uses each picture’s own settings.

**Auto** selects Native for square-cell dithering, including any pattern with a Pixel size above 1. It selects Source for mosaics, screens, glyphs, halftones, Beam modulation, other modulation patterns, Xerox and Text at Pixel size 1, and for round dots and bleeding cells.

| Mode | Output |
|---|---|
| Native | One pixel per dither cell, optionally repeated at 2×, 4×, 8× or 16× |
| Source | The original pixel dimensions, with edge cells cropped at the image boundary |
| Custom | Edit either dimension in pixels. Turn off Keep ratio to stretch the image |

Native retains partial cells at the right and bottom edges. Each cell averages opacity over the source pixels it covers before applying the selected alpha mode. Upscaling repeats the completed pixel, including alpha and ink masks. For example, a 6000 × 4000 image at relative size 1 has a 4-pixel cell step and exports at 1500 × 1000 in Native or 3000 × 2000 in Native 2×.

Custom samples the cell grid at output pixel centres. Dimensions smaller than the grid can skip cells. Use Native for an exact integer enlargement. Round dots and bleed require at least three output pixels per cell in both directions. Fine screens at Pixel size 1 render directly at the output size. Ink bleed thickens their shapes instead of spreading cells, so it does not rule out Native. The 200 MP limit applies to the requested dimensions.

The export dialog displays source, dither and output dimensions. Output choices persist in user settings and apply to PNG, SVG and ink layers. Custom dimensions apply to ordinary images in a batch. Native and Source are calculated per image. Projects use their own output settings.

**SVG** in Export writes the clean inks as vectors on the pixel grid: one layer per ink, merged into rectangles, sized in pixels. CMYK gives four overlapping ink layers. **Black only** merges visible inks into one black layer. It excludes the defined tonal background or unprinted CMYK paper. Indexed and RGB keep all visible pixels. For cutters, use threshold alpha to get solid paths. Fine diffusion at full resolution gives large files; larger cells, screens and fewer colours keep them small.

## Colour and output

In Indexed, RGB and CMYK modes, **Image → Hue** and **Saturation** adjust the source before palette extraction and dithering. Fixed palette inks keep their colours. Tonal mode uses brightness alone and hides both controls.

Embedded RGB and grayscale ICC profiles are converted to sRGB. Untagged images are assumed to be sRGB. Convert CMYK originals to tagged RGB before import. Wide-gamut values outside sRGB are clipped. Source planes retain floating-point precision through adjustment. Linear-light filtering is on by default. Palette matching and dithering operate on encoded values.

PNG files contain 8-bit sRGB pixels with straight alpha and an sRGB tag. Pictures with 256 colours or fewer are written as indexed PNGs, which is lossless. SVG files use pixel units. Partial transparency uses an SVG mask. CMYK layers require multiply blending support. Use at least two pixels per dot period. Dots finer than two pixels of the preview or the output show up as a false, coarser pattern, and the inspector says when that happens.

CMYK is a creative look: the picture is split into cyan, magenta, yellow and black and the 16 overlap colours are mixed on screen. **Ink layers** in Export writes one transparent PNG per ink, coloured with that ink, for compositing in other tools. In CMYK that is four layers; in other modes, one per colour, up to 64.

## File safety and limits

Inputs and exports are limited to 200 megapixels each. Oversized requests fail without reducing the requested scale. Filters use overlapping strips. Source planes and adjusted pixels remain in memory. Large files and many open documents can require several gigabytes of RAM.

Export to new filenames. A batch stages all files before publishing any of them. The destination must support hard links. If publication fails, Halfgrain tries to remove any outputs it already created and reports cleanup errors. Saving an existing project replaces that file atomically.

## Source layout

| Module | Responsibility |
|---|---|
| `src/params.rs` | User controls, serialization and validation |
| `src/shape.rs` | Pattern-specific controls and their geometry |
| `src/engine.rs` | Sampling, adjustments, ink systems and frame history |
| `src/engine/pipeline.rs` | Render requests, proxy selection, caches and finishing |
| `src/engine/plan.rs` | Logical output, sampling grid and preview budgets |
| `src/engine/diffusion.rs` | Error diffusion and temporal recall |
| `src/engine/threshold.rs` | Tone sampling, threshold patterns and dispatch to glyph and beam renderers |
| `src/engine/composition.rs` | Cell expansion, opacity and process plates |
| `src/engine/filters.rs` | Opacity-weighted strip filtering |
| `src/engine/effects.rs` | Effects before and after dithering |
| `src/engine/temporal.rs` | Motion patterns over time |
| `src/engine/patterns.rs` | Diffusion kernels, matrices and screens |
| `src/engine/palette.rs` | OKLab extraction and swatch matching |
| `src/colour.rs` | ICC input conversion |
| `src/files.rs` | Decoding, encoding, ink layers and staged writes |
| `src/vector.rs` | SVG of the inks |
| `src/bin/halfgrain/` | Desktop controls and background workers |
| `src/bin/halfgrain/export.rs` | Export dialog and resolution controls |
| `tests/` | Rendering, precision and file regression tests |

### Rendering from Rust

Use `Source::size()` for logical dimensions and `Source::raster_size()` for the stored image. Pixel coordinates for `rgb_at(x, y)` and `rgba8(x, y)` must be inside the stored image. The first returns floating-point sRGB values in the range 0–255. The second returns four bytes including alpha.

Use `RenderRequest::production(&picture.source, &params, params.output).render()?` for a still. Pass another `Output` to override the saved dimensions. Production requires a full-resolution source. Add `.clean()` before rendering for SVG or separated inks. This keeps pre-dither effects and skips paper, ink simulation and post-dither effects.

For repeated work, reuse one `RenderContext` per worker. Pass `RenderRequest::preview(&picture.source, &params, quality, max_side)` to `context.render(request)?`. The context selects a proxy and can reuse the decoded one through `context.set_proxy(&picture.source, &picture.proxy)`. For playback or animation export, add `.temporal(amount, &mut memory)` to each request, submit frames in order and clear `Memory` after a seek. Smoothing uses a value from 0 to 1.

`RenderedFrame.width` and `.height` describe the returned pixels. `.cover` gives the logical export dimensions. `.px` contains packed sRGB pixels and `.masks` holds the CMYK bits before finishing. Preview coverage is measured on the clean inks.

For multiple files, call `files::export_batch(&jobs, progress)` with one `(Arc<Source>, ExportKind, Params)` tuple per job. The callback receives the one-based job number before each render. Halfgrain stages all files before publishing them. Use `engine::extract_palette(&source, &params, count)` to sample colours after image adjustments.
