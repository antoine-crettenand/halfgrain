# Halfgrain

A little macOS app for dithering images and video.

I like the point where you can see every dot up close, then step back and the whole picture falls into place. I built Halfgrain to play with that distance.

## Try it on the pear

Open Halfgrain and you’ll find a still life waiting for you. Pick **Dots** and a palette from **Small press**. Turn up **Pattern size** until the shadow on the pear starts to break apart.

Press **⌘K** to keep a snapshot, then switch to **Atkinson**. Shift-click the snapshot to compare the two. Hold **O** to see the original.

If you like where it’s going, save a `.halfgrain` project with **⌘S**. You can also export a PNG, take the individual inks into another app, or open the timeline and put the dots in motion.

## Build it on your Mac

You’ll need Rust 1.92 or newer and the Xcode Command Line Tools. Run these commands from the project folder.

```sh
./scripts/build-macos.sh
open target/release/Halfgrain.app
```

The app comes with native video support. If you have FFmpeg and ffprobe installed, Halfgrain will use them for a wider range of formats.

**1.0 RC3** · Older projects still open. If you used **Stochastic**, expect the dots to land in slightly different places.

[User guide](docs/guide.md) · [Development notes](docs/development.md) · [MIT license](LICENSE) · [Third-party notices](notices/README.md)
