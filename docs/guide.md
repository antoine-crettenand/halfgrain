# Using Halfgrain

## Workspace controls

Press ⌘\ to hide the side panels. Press it again to restore the previous layout. Hold O to check the original. In Split view, double-click the divider to centre it.

Click a slider value to type a precise number. Enter commits the change and Escape cancels it. Drag the number to adjust it, or hold Shift while dragging for finer control. Double-click a slider label to restore its default.

## Library

Click **Library** in the toolbar. The first time you open it, you’ll see **My styles** if you have saved styles, or **Style presets** if you haven’t. Halfgrain remembers the last tab you used until you quit. Opening the library pauses playback and keeps the timeline in place.

- In **Style presets**, hover over a treatment to see how it was made. Try **Riso duo**, **Riso trio** or **Riso quartet** for two, three or four editable ink plates.
- In **My styles**, enter a name and click **Save current** to reuse the live editor settings across projects. To save a preset with your own adjustments, apply it first and make your edits. Use **JSON…** to load or save settings as a file.
- In **Project variations**, click **Capture** to keep a look in this project. You can also press ⌘K while editing.

Each tile previews a centre crop of the picture, with up to eight colour chips and a motion label when motion is enabled. Select a tile and click **Apply**, or double-click it. Press ⌘Z to undo.

Select a tile and open **Actions**, or right-click it. **Add to variations** copies a style into this project. **Save as style…** makes a variation available across projects. Both leave the canvas unchanged. You can also rename, duplicate or delete your own tiles.

## Pattern size and pixel size

Hover over a tile in **Patterns** to see how its preview is made. Hover over the options in the **Pattern** inspector to compare variants before choosing one. You can turn these hints on or off with **File → Show tooltips**.

**Pixel size** controls the pixel grid for every pattern. Click its padlock to keep the same grid when switching patterns. **Pattern size** adjusts the spacing of marks independently where available. Its lock carries through patterns without that control. Option-click a padlock to release all locks. Halftones start at Pattern size 3 with Pixel size 1. Remembered settings and locks take precedence.

## Palette collections

The **Palettes** tab offers 60 palettes. **Small press** contains eight original two- to four-ink palettes. The other five collections use 52 palettes from the Dithertone Pro 5.0 preset previews. Swatches run from dark to light. Click a heading to fold it or a tile to apply its colours in Indexed mode. Hover over a swatch to see its hex value. Use the arrow keys to browse either grid. Navigation skips folded collections.

Choose **Current image** at the bottom of the browser to extract colours from the picture. To keep the current Indexed palette in Halfgrain, click **+** beside **My palettes**, enter a name and click **Save**.

The folder button beside **+** opens **Import palette…** and **Export palette…**. Import applies the file in Indexed mode. Export writes the enabled inks in their current order, using the printed colours and counting merged inks once. Both commands support ASE, GPL, PAL, HEX, TXT, JSON and PNG palette strips. To extract colours from a different picture, use **Colour → Palette → From file…** in the inspector.

## Adjust palette

In **Colour**, choose **Indexed**. Open the **Palette** dropdown and choose **Adjust palette…**. The two strips compare the original inks with the adjusted ones. The canvas keeps its current view until an ink changes.

- **Harmony** follows the hues of locked inks. If no active coloured ink is locked, it uses the strongest group of hues in the palette. **Analogous** brings nearby hues together. **Complementary**, **Split complementary** and **Triadic** distribute inks around the colour wheel. **Monochromatic** gives coloured inks a shared hue.
- **Amount** blends the chosen harmony with the original hues. Choosing **Original** restores the starting colours and resets all adjustments. You can then use the sliders without applying a harmony.
- **Hue rotation** turns the hues together. **Saturation** changes their intensity. **Temperature** shifts coloured inks towards blue or amber. **Contrast** changes the difference between light and dark inks. Neutral greys stay neutral.

Locked and disabled inks stay unchanged. Merged inks share one colour and show a lock if any member is locked. Option-click the visible swatch to unlock the whole group. Halfgrain keeps the original colours for pixel matching, along with ink order and any two-colour assignments.

**Reset** returns the draft to its starting point. **Cancel** or Escape discards it. **Apply** commits one edit. If you started from **Current image**, the adjusted inks become a custom palette. Press ⌘Z to return to automatic extraction.

## Automatic palettes

Extraction groups the picture into up to 64 clusters in OKLab and merges them in a fixed order. Adding a colour splits one swatch in two and leaves the others in place. Small clusters count for more than their area, so rare vivid details tend to keep an ink.

Click a swatch to open the floating colour picker. Click another swatch to switch inks. Click the same swatch again, click outside the picker or press Esc to close it. **Spectrum** pairs a hue strip with saturation and brightness. **Tones** lets you change hue from left to right and lightness from top to bottom. Hold Shift while dragging to keep the ink’s lightness steady. Use the strip below to go from grey to vivid, or pick a grey directly from the left edge. **RGB** offers three gradient sliders with editable 0–255 values. You can paste a six-digit hex colour in any view.

In Indexed mode, **Sample** temporarily shows the original image. Click a pixel to apply its colour to the selected ink, or press Esc to cancel.

Option-click to lock or unlock the colour for automatic palettes. A locked colour replaces the swatch nearest to it. You can also lock an ink in a custom palette and then choose **Current image** to extract the rest around it. Locks are part of the settings, so undo, styles and JSON files include them.

Editing an ink changes its printed colour while keeping its original colour for pixel matching. This works with presets and **Current image**. The **Colours** slider stays available. Changing the count or adjusting the image can generate a different palette. When an original colour is missing, the closest extracted colour in OKLab carries the edit. Choose **Current image** again to clear the edits.

Right-click an ink to disable it. Right-click again to restore it. The **Colours** slider counts all swatches, including disabled inks. Locked colours take priority when reducing the count, and at least one ink stays active.

Shift-click to select multiple inks. Command-click the destination ink to merge the selection into it. Hold Option and right-click an ink to remove it. Adding, removing or merging inks turns an automatic palette into a custom palette. Use ⌘Z to undo.

Hover over a swatch to see the share of the visible picture in that ink. In CMYK the shares can add up to more than 100% because inks overlap. The figures describe the preview.

## Choosing a dither

The browser has **41 tiles in eight sections**. Select a tile, then use the selector at the top of the inspector to try its variants. Hover over a tile to see the active variant and the number of options. The tile keeps its name and position while its preview follows your selection. Each project remembers its choices.

| Section | Tiles | Where to find variants |
|---|---|---|
| Diffusion | Floyd–Steinberg, Atkinson, Jarvis, Directional, Circuit, Wave diffusion | Jarvis includes Stucki, Burkes and the Sierra kernels. Directional combines horizontal, vertical and grid modulation. Find Tilt under Circuit and Tone bands under Wave diffusion. |
| Ordered | Bayer, Clustered, Textile, Grid | Bayer includes rows and columns. Textile includes Stitch and Weave. Grid includes Clock, Cyber and Bytewav. |
| Halftone | Dots, Grainy dots, Lines, Crosshatch, Rings, Print screen | Dots offers six calibrated shapes. Print screen offers calibrated coverage and adjustable dot gain. Lines offers 0° and 45° base angles. The Angle slider adds an offset to either base. |
| Grain | Blue noise, Static, Grain Touch, Xerox | Choose Stochastic under Blue noise or Xerox grain under Xerox. |
| Engraving | Mezzotint, Burin, Adaptive hatch, Cross engraving, Woodcut, Stipple | Adaptive hatch also offers Variable hatch and Bitslash. |
| Modulation | Wave, Contour, Spiral, Ripple, Beam, Scanlines | Find Line warp under Wave, Topography under Contour and both beam methods under Beam. |
| Typography | ASCII, Braille, Retro type, Typewriter, Type Halftone | ASCII includes Edge ASCII, Matrix and Custom ASCII. Retro type offers PETSCII and Teletext. Typewriter includes Text. |
| Experimental | Flow field, Mosaic, Generative, Custom screen | Mosaic offers Round, Brick, Diamond and Square. Generative includes Reaction, Cellular, Voronoi, Truchet, Maze, Glyph Circuit and Topographic. |

Classic diffusion scans left to right by default. Enable **Alternate row direction** to reverse every other row. Modulation **Weight** extends bright marks backwards along each scan. Choose **Floyd–Steinberg → Skip diffusion** and set **Distance** to control how far the error travels. Tilt and Circuit can increase contrast. Bayer rows and columns keep one position black in each eight-cell tile. Mosaics use two tones, even in colour modes. Line warp preserves the sampled colour in RGB mode.

In Tonal mode, **Line warp** uses ink and paper. **Beam modulation** uses the swatches directly, so it has no ink strength sliders. In RGB it skips the guide blur. **Text** ignores Ink bleed. When two patterns share a setting, the inspector keeps it available if either pattern uses it.

If **Contour** lines break into speckles at sharp edges, turn on **Pattern → Advanced → Density limit**. It smooths the paths of crowded lines. Leave it off for the original texture. In Overprint, set it separately for each ink. Overlapping inks can still create dark colours.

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

The six bitmap faces in `assets/unscii.hex` come from [Unscii by viznut](https://viznut.fi/unscii/) and are public domain. Transparent pixels carry no weight. Masks larger than 128 pixels per axis are sampled from a bounded raster cache. Saved images start their grid at the image origin.

### Ink and paper

ASCII, Braille, Retro type, Typewriter, Type Halftone, Mosaic and the Truchet, Maze, Glyph Circuit and Topographic variants use two colours per pass. The **Text** variant under Typewriter supports the full palette.

- **Tonal** gives you one ink and paper. You can make the paper transparent. RGB and CMYK switch temporarily to Tonal using black and white or the black plate and its paper.
- **Indexed** keeps the full palette. Click **Ink** or **Paper** to assign an enabled swatch. The arrows between them swap the two colours. Choose **Auto** in either menu to match the original swatches nearest black and white. Choosing a new palette resets the pair to Auto.
- **Overprint** keeps each plate independent. Each pattern controls where its ink prints.

Try **ASCII** with **Small press → Signal red**. Choose **#E53528** under **Ink** to print red characters on cream paper. Switching between two-colour patterns keeps that pair. Returning to a standard pattern restores your previous colour mode, palette, ink locks and colour settings. A pattern split keeps the full set of modes if either pattern needs them.

For a dot-matrix effect, try **Cell shape → Round** with **Pixel size** at 4 and **Pattern size** at 7. This rounds the pixels inside each mark. At small output sizes the corners can look square.

## Overprint

Choose **Colour → Mode → Overprint**. Start with blue and vermilion or click a swatch to change it. Use **+** beside the swatches to add a third or fourth ink. Halfgrain separates the adjusted image into one plate per ink and multiplies the colours wherever marks overlap. Choose **Transparent** to leave bare paper clear.

In **Pattern**, select an ink and choose a pattern in the left browser. Ink 1 keeps the current pattern, Ink 2 starts with Dots, and new inks start with Grain Touch. A parameter’s padlock links that value across all inks whose patterns support it.

**Grain → Grain Touch** creates irregular clusters of dots. Increase **Pattern size** for coarser marks. Open **Pattern → Advanced** to change **Clustering** or try a different **Seed**. Each ink gets its own arrangement, even with identical settings. Grain stays fixed between frames unless you animate it.

**Coverage** fills gaps with the closest enabled ink. At 0% the original marks stand alone. At 50% roughly half the gaps receive ink. At 100% every gap gets ink if any ink is enabled. The added marks follow the same grid as Channel shift and preserve source transparency.

### Adjust a plate

Selecting an ink in **Pattern** also selects it in **Colour**. Click a swatch or use the tabs in **Colour → Advanced** to edit any ink while keeping the current pattern controls in place.

- **Solo** shows just the selected ink in its own colour on white or transparent paper. Click another ink to inspect it, then turn Solo off to see the composite. Solo affects only the preview.
- **Levels** sets the black point, midpoint and white point for that ink. **Invert** reverses its light and dark areas. On a black-and-white portrait, try lowering the blue plate’s white point to confine it to shadows, then raise the pink plate’s midpoint to bring colour into the face.
- **Lock separations** keeps the current ink assignments while you change swatches. Turn it off to separate the image again using the new colours. Levels, pattern and registration remain editable.
- **Opacity** controls ink strength. X and Y offsets move the plate in output pixels. Rotation turns the entire plate around its centre. Pattern angle changes the direction of the marks within it.
- **Remove ink** removes the selected plate and its pattern when there are more than two. If you remove Ink 1, the next plate takes its place as the reference for grid effects and timeline tracks.

For paper colour and texture, add **Effects → Paper and ink**.

## Split by tone or detail

Open **Pattern → Split by** and choose **Tone** or **Detail**. Select either side, then pick its pattern in the left browser. The first side keeps your current pattern. The second starts with Stipple.

- **Tone** uses **Shadows** below the brightness you set with **Split point** and **Highlights** above it.
- **Detail** looks at local contrast in the adjusted picture. **Smooth** covers even areas, whether dark or light. **Detailed** picks up edges and texture. Raise **Sensitivity** to pick up subtler changes. At 0% the whole picture uses Smooth. At 100% it uses Detailed.

Try **Dots** at Pattern size 10 on the sample still life. Choose **Detail**, click **Detailed** and select **Atkinson** at Pixel size 2. Start at 50% Sensitivity and watch the pear’s stem as you lower it. The dots spread across the pear while the stem stays finely drawn.

Switching between Tone and Detail keeps both patterns, the selected side, locks and inks. Each mode remembers its own slider value. **Pattern → Advanced → Softness** scatters the transition between patterns while keeping individual ink colours intact. Set it to zero for a hard boundary. Choose **Off** to use only the first pattern and keep the second for later.

Lock a parameter to link its value across both patterns wherever they support it. Edits on either side update the other. Unlock it to adjust each side independently. If linking changes the other pattern, Undo restores both previous values and removes the link. This also applies to Overprint. A lock click that leaves the values unchanged stays out of undo history. Applying a style or variation keeps its settings. A lock follows the new value when the patterns agree and releases when they differ.

Set the colours in **Colour**. Each side that uses a two-colour pattern gets its own row. You can edit either row while working on the other pattern.

- In **Indexed**, both sides share one palette. Choose **Ink** and **Paper** below the swatches. Swap and **Auto** affect only that row. Selecting a different palette resets both rows to Auto. With ASCII in Shadows and Bayer in Highlights, Bayer can still use every enabled swatch. **Spread** disappears when both sides use two colours.
- In **Tonal**, pick a separate ink for each two-colour side. Lettering also has an ink amount slider. Both sides share **Paper** and **Transparent**.

Try **Small press → Signal red** with ASCII in Shadows and Braille in Highlights. Set the Shadows ink to navy and the Highlights ink to red. Keep cream paper on both sides.

Grid-aligned effects such as Channel shift use the first pattern’s pixel size across the combined image. Timeline pattern tracks also control the first pattern, **Shadows** or **Smooth**. In Overprint, both use **Ink 1**.

**Overprint** is disabled while either split is active. Choose **Off** under **Pattern → Split by** to select Overprint. To use a split again, leave Overprint and choose Tone or Detail.

## Effects and paper

Click **+** in **Effects** to change the dithered result. To change the source first, choose **Before dithering** in the same menu. A divider with the pattern name separates the two stages. Halfgrain processes up to 16 effects in the order shown.

Drag the dotted handle to reorder an effect or move it across the divider. Controls fold while you drag and return to their previous state when you release. The line marks the insertion point. **Paper and ink** always runs first after dithering.

Click the eye in the **Effects** header to see the image with adjustments and any effects applied before dithering. Hold **O** to check the original. Click the eye again for the dithered result. Changing views leaves exports unchanged.

Click an active effect’s name to fold its controls. The checkbox bypasses it without losing its settings. Click **✕** to remove an effect. Undo restores its settings and position. **Clear all effects** in the **+** menu removes the entire stack, including Paper and ink.

For a first pass, try **Floyd–Steinberg** with two inks. Add **Pixel erosion** after dithering and turn up Wear until single dots start to disappear. Add **Glow** underneath it to light the surviving dots.

- **Light** includes Glow, Phosphor, Scanlines and Chromatic aberration. Phosphor shades the gaps between dots. Open **Advanced** for an RGB mask and Persistence. Persistence keeps light from preceding frames during sequential playback and animation export. Trails reset on a seek and at the start of every loop, including **Seamless loop**.
- **Ink** includes Pixel erosion and Ink separation. In Tonal or Indexed, pick an ink slot to shift by whole pixels. The slot follows palette changes. Unavailable slots keep their number. If two slots print the same colour, both move together. For the cleanest edges, place these effects above the light effects. Phosphor and both ink effects stay after dithering.
- **Distortion** is available on either side of the divider. Pixel sort starts with the full tonal range. Slice shift moves whole bands. Choose **Advanced → Shift → Channel** to tear a single colour channel instead. Block glitch repeats neighbouring blocks or samples a single pixel. Both choices keep the existing inks.

Use **Image** for Blur, Sharpen and Denoise / noise. Open **Image → Advanced** for Median and Gaussian noise. Median removes isolated specks. Gaussian noise adds fine grain that stays fixed across equal-sized frames. When sharpening is active, Advanced also lets you adjust radius and threshold.

Grid offsets and scanline spacing count logical pixels on native exports. Phosphor pitch counts output pixels, so a larger export can show finer dots. Glow radius scales with the image. Ink layers and SVG omit Paper and ink and all effects after dithering.

## Projects and variations

Press ⌘S to save a **.halfgrain** project with the original image embedded. **File → Save linked copy** keeps the source at its current absolute path. Use **Relink project** to locate a moved original. The source checksum has to match.

For imported movies the project stores a still frame and a link to the original movie. If you move the movie, choose **Timeline → Advanced → Relink video…**, select the original and save the project. This keeps the trim and keys. Halfgrain checks movie details and samples the file at three points to flag changes. Keep the original file, as these checks can miss edits elsewhere in the movie.

- In **Library → Project variations**, select a tile and choose **Actions → Compare** to see it alongside the current picture. For video, both sides show the paused frame. Moving to a different frame ends the comparison. **End comparison** returns to the dithered view. Thumbnails and **Export PNG…** use the base image even when the timeline is open.
- Ordinary images share the batch settings. Projects and imported movies keep individual settings. Undo and redo cover settings, timeline edits, clip trims, variation creation, renaming and deletion. Saving records settings, variations, custom screens and timeline keys. Undo history ends when you close the project.
- A dot beside File marks unsaved changes. Every 30 seconds the app stores local recovery settings for edited files, including those without a saved project. After an interruption, reopen the same project or source to recover the draft. For movies, select the same starting frame so the poster checksum matches. Recovery stores settings only. Keep the original media available.
- If Halfgrain cannot read a draft, it keeps the original recovery data in local preferences and continues saving new edits. Other readable drafts remain available.

### Project format and safe saves

This build reads and writes version 3 projects. Open older files in the build that saved them. A custom screen used by several variations or keys is stored once. Each key keeps its own settings even if you edit or delete the original variation.

The app checks the file identity on macOS, modification time and size before replacing an open project. If the file has changed or disappeared, choose **Save As** and pick a different filename. Save As also lets you keep a symbolic link intact. These checks cannot coordinate simultaneous writers. Avoid editing the same project in two instances.

## Timeline

Click **Timeline** beside **Library** in the top toolbar to show or hide the timeline.

Open a video or choose **Video input…** in the timeline. Drag the amber handles to trim the clip, or scrub inside the selection to preview a frame without changing the range. Start and End accept seconds or timecodes. End is exclusive. **Full clip** resets the range for videos up to 36,000 frames. **Details** shows the linked source and original duration.

Choose **Animate** to create a track at the current frame. The menu shows parameters used by the current look or by variations on the timeline. Switching patterns keeps existing tracks. Drag the ruler to preview, click a key to jump to it, or type a frame number beside the arrows. Space plays or pauses. The arrow keys step one frame at a time.

Choose **Edit live** to use the inspector values. Change a setting and click **Set key** to record the animated values at this frame. Only tracks that apply to both the live settings and a rendered look are recorded. **Remove key** clears this frame across all tracks. Click a track name to change interpolation, repeat playback or remove that track.

In Indexed mode, **Animate → Palette** and **Set key** copy the current inks. **Current image** stays automatic. If extraction is still running, wait for the palette before recording. Merged inks follow the printed colour of their visible swatch.

**Advanced** contains sequence length, starting frame, frame rate, smoothing, seed variation and seamless looping. Imported video sets the frame rate. Use **Trim…** to change the source range or **Advanced → Unlink video** to return to the still image. **Render…** exports the sequence. **Export** in the top toolbar uses the live picture, even when playback is paused on a different look.

**Vary seed** changes random marks on each frame, including seeded glyphs, both sides of a split, every Overprint ink and Gaussian noise. Returning to a frame gives the same marks. **Seamless loop** keeps the seeds fixed. If a track has no keys inside the loop, it holds its last earlier key. A closing variation with identical settings completes the return even if its name differs.

For a still image, turn on **Seamless loop** and raise **Smoothing** to reduce flicker in diffusion patterns. Each frame uses the same reference print, made at **Starting frame** with Motion off. Try 50% first. Higher values hold more dots in place and can soften the movement. **0%** leaves the animation unchanged.

Imported video and stills with **Seamless loop** off use the previous frame for smoothing. **Recolour** and variation transitions pause smoothing and keep your setting.

For continuous grain, choose **Crawl** or **Shimmer** in **Motion**. Crawl moves the texture diagonally. Shimmer lets individual dots brighten and fade in place. Both work with **Seamless loop**. Adjust **Strength** for contrast and **Motion → Advanced → Scale** for grain size.

### Split motion by ink

Open **Timeline**, choose a motion in the left browser, then set **Motion → Split by → Ink** in the inspector. **Selected** keeps your current motion. **Remaining** starts on **Off**. Checked swatches belong to Selected. All other swatches belong to Remaining.

Try **Shimmer** with the **Signal red** palette from **Small press** in Indexed mode. Check red, then uncheck navy. Leave Remaining on Off to keep the navy and cream dots still. To give them a slow wave, click **Remaining** and choose **Drift** in the left browser.

Each side has its own Strength, Speed and advanced controls where applicable. Use **Animate → Selected strength** or **Remaining strength** to keyframe them separately. **Seamless loop** fits each speed to the playback range. Setting **Split by** to **Off** applies the Selected motion to the whole print and keeps both settings for later.

- **Indexed** and **Tonal** use the colour each dot would print with Motion off, before finishing effects. Identical print colours share a swatch. Selections follow ink slots through colour edits and palette keyframes. Choosing a different Indexed palette clears the selection.
- **Overprint** and **CMYK** assign each plate independently. Where two inks overlap, the mixed colour can change while a stationary plate holds its marks. Use **Solo** in Overprint to check one plate.
- **RGB** has no ink selector. One motion covers the picture.

The split only controls Motion. Video, keyframes, **Vary seed** and effects such as Glow can still change other parts of the picture.

### Variation transitions

To save a moving look, open **Timeline**, choose a tile in **Motion** and click **Capture** beside **Preview**. The playhead stays in place. Each variation stores its own motion settings. Changing motion during a transition switches to **Edit live** and leaves existing keys intact.

With two or more looks, open **Library → Project variations → Transition…**. Select **From**, **To** and a reveal order. **All variations** spaces three or more looks evenly in capture order. **Add to timeline** opens a preview halfway between the first two keys. Press Space to play. If **Seamless loop** is on when you add the keys, the last interval returns to the first look. Choose **Edit transition** to revisit the sequence.

- Right-click a variation and choose **Add to timeline** to place a copy at the playhead, or at the starting frame if the timeline is closed. Halfgrain asks before replacing an existing variation key. You can also choose **Animate → Variations** on the timeline. Renaming or deleting the original leaves the key intact.
- Drag keys to change the timing. Click the **Variations** track name to change the reveal order, cell size, interpolation and repeat. **Darks first**, **Lights first** and **Detail first** follow the source image. **Scatter** uses a fixed random order. **Sweep** adds an angle and **Radial** adds a centre point.
- Each cell switches between finished prints. When both variations share a pixel grid, each dithered pixel switches as a whole, even if **Cell size** is smaller than **Pixel size**. Existing parameter and palette tracks still apply to both looks where supported. Smoothing and Phosphor persistence are inactive during these transitions so scrubbing gives the same result in either direction.
- **Capture** and ⌘K save a single look, including a transition between identical stills. If the frame blends two different looks, choose **Edit live** or move to a variation key first. To keep the animation, save a **.halfgrain** project. **Render…** exports the sequence at **Source** or **Custom** size so every pattern uses one canvas.

## Video support

For **ProRes** and both **MP4** modes, **Auto** enlarges small native dither grids after rendering. Each pixel becomes a solid 4×4 block for grids up to 480 × 270, or a 2×2 block for larger grids up to 1920 × 1080. These limits also apply in portrait orientation. Larger grids keep their original size. Choose **Native → 1×** for one output pixel per cell. Compatible MP4 pads odd dimensions to even numbers.

In **Render → MP4**, choose **Compatible** for sharing.

Choose **Lossless** to preserve every rendered RGB value at the selected size, including odd dimensions. This requires FFmpeg with `libx264rgb`. QuickTime and Finder may show pink highlights and green shadows with this RGB H.264 profile. For Mac playback, choose **ProRes → Auto**. To check the original RGB values, decode the lossless file with FFmpeg. MP4 drops transparency and encodes audio as AAC. Choose PNG frames for transparency.

The packaged app includes a Swift helper that uses AVFoundation for MOV, MP4 and M4V input, H.264 MP4 and ProRes 4444 MOV export, and trimmed AAC audio. Codec availability depends on the Mac. Native decoding, scaling and encoding can differ from FFmpeg. When both FFmpeg and ffprobe are installed, Halfgrain prefers them for consistency with earlier projects and for additional formats such as MKV, WebM and AVI. Restart after installing them. Unbundled Cargo builds use external tools. GIF, WebP and PNG sequence output from stills works without either movie backend.

## Export resolution

Choose PNG, SVG or Ink layers, then select **Export…** to pick a destination. Hover over the output dimensions to see the source dimensions and dither grid. With several pictures open, PNG offers a batch option that uses each picture’s own settings.

**Auto** selects Source for Overprint and both pattern splits because the patterns can have different grids. Custom size is also available. For single patterns, Auto selects Native for square-cell dithering, including any pattern with a Pixel size above 1. It selects Source for mosaics, screens, glyphs, halftones, Beam modulation, other modulation patterns, Grain Touch, Xerox and Text at Pixel size 1, and for round dots and bleeding cells.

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

CMYK splits the picture into cyan, magenta, yellow and black and mixes the 16 overlap colours on screen. **Ink layers** in Export writes one transparent PNG per ink for compositing in other tools. Overprint produces two to four layers and CMYK produces four. Use Multiply to combine those layers. Other modes produce one layer per colour, up to 64.

**Line warp** and **Beam modulation** use continuous RGB colour. Choose **Indexed** to limit the number of inks. **Steps per channel** and **Spread** appear only when at least one active pattern uses them.

### Print separations

In Overprint, choose **Export → Ink layers → Print**. Enter the width or height in millimetres. Changing DPI keeps the physical size fixed. These settings leave your normal PNG size alone.

| Plates | When to use them |
|---|---|
| Screened | Keep Halfgrain’s dots, grain, patterns and Coverage exactly as rendered at the chosen dimensions. |
| Unscreened | Give the printer continuous greyscale tones to screen on the machine. This skips Halfgrain’s patterns and Coverage. |

Both options write a flat greyscale PNG for each ink, including levels, opacity and registration. Check the offsets and rotation before printing if you added them for a digital effect. White means no ink. The files omit paper texture and finishing effects.

Open **Advanced** to give the plates names or **Include colour proof**. Blank names use the swatch’s hex colour. Names and physical size apply to the current document session. The proof combines the exported densities on white. It approximates overlap on screen. Check the studio’s file and screening requirements before sending the plates.

## File safety and limits

Inputs and exports are limited to 200 megapixels each. Oversized requests fail without reducing the requested scale. Filters use overlapping strips. Source planes and adjusted pixels remain in memory. Large files and many open documents can require several gigabytes of RAM.

Export to new filenames. A batch stages all files before publishing any of them. The destination must support hard links. If publication fails, Halfgrain tries to remove any outputs it already created and reports cleanup errors. Saving an existing project replaces that file atomically.
