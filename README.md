# Halfgrain

A little macOS app for dithering images and video.

I like the point where you can see every dot up close, then step back and the whole picture falls into place. I built Halfgrain to play with that distance.

## Try it on the pear

Open Halfgrain and you’ll find a still life waiting for you. Pick **Dots** and a palette from **Small press**. Turn up **Pattern size** until the shadow on the pear starts to break apart.

Press **⌘K** to keep this version of the pear, then switch to **Atkinson**. Open **Library → Project variations**, right-click the first tile and choose **Compare**. Drag the divider to see how the two patterns handle the shadow. Hold **O** to see the original.

If you like where it’s going, save a `.halfgrain` project with **⌘S**. You can also export a PNG, take the individual inks into another app, or open the timeline and put the dots in motion.

## Build it on your Mac

You’ll need Rust 1.95 or newer and the Xcode Command Line Tools. Run these commands from the project folder.

```sh
./scripts/build-macos.sh
open target/release/Halfgrain.app
```

The app comes with native video support. If you have FFmpeg and ffprobe installed, Halfgrain will use them for a wider range of formats.

**Development build** · This build reads and writes version 3 projects. Use the matching earlier build to open version 1 or 2 files.

[User guide](docs/guide.md) · [Development notes](docs/development.md) · [MIT license](LICENSE) · [Third-party notices](notices/README.md)
