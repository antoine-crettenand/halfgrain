use super::video::{Pipe, Process, ffmpeg};
use super::{Format, FrameRaster, Timeline, VideoReader};
use crate::{
    engine::{self, RenderedFrame, Source},
    files::{self, Result},
    params::{Params, Swatch},
};
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
    process::{Command, Stdio},
};

struct Sequence<'a> {
    timeline: &'a Timeline,
    movie: Option<super::MovieIdentity>,
    src: &'a Source,
    base: &'a Params,
    inks: Option<&'a [Swatch]>,
    raster: FrameRaster,
    progress: &'a mut dyn FnMut(usize),
    cancelled: &'a dyn Fn() -> bool,
}

impl Timeline {
    pub fn export_until(
        &self,
        src: &Source,
        base: &Params,
        dest: &Path,
        mut progress: impl FnMut(usize),
        cancelled: impl Fn() -> bool,
    ) -> Result<()> {
        self.validate()?;
        if cancelled() {
            return Err("Export cancelled".into());
        }
        if self.lossless_mp4() && !super::lossless_mp4_available() {
            return Err(
                "Lossless MP4 requires FFmpeg with libx264rgb. Choose Compatible or PNG frames."
                    .into(),
            );
        }
        self.format.check_destination(dest)?;
        let movie = self.movie_for_export(&cancelled)?;
        let raster = self.raster(src, base)?;
        let inks = self
            .sequence_palette_until(src, base, &cancelled)?
            .or_else(|| {
                self.automatic_palette(base).then(|| {
                    // A constant input uses exactly the full-resolution still extraction.
                    let first = self.sample(base, self.start_frame);
                    let picture = engine::adjust(src, &first.adjustments());
                    engine::Clusters::new(&picture).swatches(&first)
                })
            });
        if cancelled() {
            return Err("Export cancelled".into());
        }

        Sequence {
            timeline: self,
            movie,
            src,
            base,
            inks: inks.as_deref(),
            raster,
            progress: &mut progress,
            cancelled: &cancelled,
        }
        .write(dest)
    }
}

impl Format {
    fn check_destination(self, dest: &Path) -> Result<()> {
        if dest.exists() {
            return Err("Choose a new file or sequence folder".into());
        }
        if let Some(ext) = self.extension()
            && !dest
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case(ext))
        {
            return Err(format!("Use a .{ext} destination for {}", self.label()).into());
        }
        if self.needs_movie_encoder() && !super::movie_export_available() {
            return Err("Movie encoding requires the macOS app bundle or FFmpeg".into());
        }
        Ok(())
    }
}

impl Sequence<'_> {
    fn write(mut self, dest: &Path) -> Result<()> {
        let staged = match self.timeline.format {
            Format::Frames => return self.pngs(dest),
            Format::Gif => files::stage(dest, |file| self.gif(file))?,
            Format::Webp => files::stage(dest, |file| self.webp(file))?,
            Format::Mp4 | Format::ProRes => self.stage_movie(dest)?,
        };
        self.publish(vec![staged])
    }

    fn stage_movie(&mut self, dest: &Path) -> Result<files::Pending> {
        if self.timeline.lossless_mp4() {
            files::stage_movie(dest, |path| self.movie(path, LOSSLESS_MP4))
        } else if let Some(cmd) = super::video::native() {
            files::stage_movie(dest, |path| self.native_movie(cmd, path))
        } else {
            let options = if self.timeline.format == Format::Mp4 {
                MP4
            } else {
                PRO_RES
            };
            files::stage_movie(dest, |path| self.movie(path, options))
        }
    }

    fn publish(&self, pending: Vec<files::Pending>) -> Result<()> {
        if (self.cancelled)() {
            return Err("Export cancelled".into());
        }
        files::publish(pending)?;
        Ok(())
    }

    fn render(&mut self, mut write: impl FnMut(usize, RenderedFrame) -> Result<()>) -> Result<()> {
        let src = self.src;
        let timeline = self.timeline;
        let mut decoder = timeline
            .clip
            .as_ref()
            .map(|clip| {
                VideoReader::open_linked(
                    &clip.path,
                    src.size(),
                    timeline.fps,
                    clip.start(timeline.fps) + timeline.start_frame,
                    timeline.output_frames(),
                    self.movie,
                )
            })
            .transpose()?;
        let mut bytes = Vec::new();
        let mut memory = engine::Memory::default();
        let smoothing = timeline.smoothing_amount(self.base.mode);
        let reference = timeline.smoothing_reference(src, self.base, self.inks, Some(&self.raster));
        let mut renderer = engine::RenderContext::default();
        let mut variations = engine::VariationCache::default();
        for frame in 0..timeline.output_frames() {
            if (self.cancelled)() {
                return Err("Export cancelled".into());
            }
            (self.progress)(frame);
            let decoded;
            let input = if let Some(dec) = &mut decoder {
                dec.read_until(&mut bytes, self.cancelled)?;
                decoded = Source::new(src.width, src.height, src.width, src.height, &bytes);
                &decoded
            } else {
                src
            };
            let position = timeline.start_frame + frame;
            let image = if let Some(pair) = timeline.composite_frame(self.base, position, self.inks)
            {
                if decoder.is_some() {
                    variations = engine::VariationCache::transient();
                }
                variations.render(input, &pair, None, |p| {
                    if (self.cancelled)() {
                        return Err("Export cancelled".into());
                    }
                    renderer.render(engine::RenderRequest::production(input, p, p.output))
                })?
            } else {
                let p =
                    timeline.live_frame(input, self.base, self.inks, Some(&self.raster), position);
                renderer.render(
                    engine::RenderRequest::production(input, &p, p.output).animation(
                        smoothing,
                        &mut memory,
                        reference.as_ref(),
                    ),
                )?
            };

            write(frame, image)?;
        }
        if let Some(dec) = &mut decoder {
            dec.finish(self.cancelled)?;
        }
        if (self.cancelled)() {
            return Err("Export cancelled".into());
        }
        Ok(())
    }

    fn rgba(&mut self, mut write: impl FnMut(usize, Vec<u8>) -> Result<()>) -> Result<()> {
        self.render(|frame, image| {
            write(
                frame,
                image.px.into_iter().flat_map(u32::to_le_bytes).collect(),
            )
        })
    }

    fn pngs(&mut self, dest: &Path) -> Result<()> {
        std::fs::create_dir(dest)?;
        let mut pending = Vec::new();
        let result = self
            .render(|frame, image| {
                let path = dest.join(format!("{:06}.png", frame + 1));
                pending.push(files::stage_rendered(&image, &path, true)?);
                Ok(())
            })
            .and_then(|()| self.publish(pending));
        if result.is_err() {
            let _ = std::fs::remove_dir(dest);
        }
        result
    }

    fn gif(&mut self, file: &mut BufWriter<File>) -> Result<()> {
        let (w, h) = self.raster.size;
        let (width, height) = (w as u32, h as u32);
        let fps = self.timeline.fps;
        use image::codecs::gif::{GifEncoder, Repeat};
        if fps > 100 {
            return Err("GIF supports up to 100 fps".into());
        }
        let mut encoder = GifEncoder::new_with_speed(file, 10);
        encoder.set_repeat(Repeat::Infinite)?;
        self.rgba(|n, bytes| {
            let img =
                image::RgbaImage::from_raw(width, height, bytes).ok_or("Invalid frame size")?;
            encoder.encode_frame(image::Frame::from_parts(
                img,
                0,
                0,
                image::Delay::from_numer_denom_ms(10 * delay(n, 100, fps), 1),
            ))?;
            Ok(())
        })
    }

    fn webp(&mut self, file: &mut BufWriter<File>) -> Result<()> {
        let (w, h) = self.raster.size;
        let (width, height) = (w as u32, h as u32);
        let fps = self.timeline.fps;
        use image::ImageEncoder;
        use std::io::{Seek, SeekFrom};
        file.write_all(b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\x12\0\0\0")?;
        let dimensions = [
            (width - 1).to_le_bytes()[..3].to_vec(),
            (height - 1).to_le_bytes()[..3].to_vec(),
        ]
        .concat();
        file.write_all(&dimensions)?;
        file.write_all(b"ANIM\x06\0\0\0\0\0\0\0\0\0")?;
        self.rgba(|n, bytes| {
            let mut still = Vec::new();
            image::codecs::webp::WebPEncoder::new_lossless(&mut still).write_image(
                &bytes,
                width,
                height,
                image::ExtendedColorType::Rgba8,
            )?;
            if still.get(12..16) != Some(b"VP8L") {
                return Err("Expected lossless WebP".into());
            }
            let chunk = &still[12..];
            file.write_all(b"ANMF")?;
            file.write_all(&(16 + chunk.len() as u32).to_le_bytes())?;
            file.write_all(&[0; 6])?;
            file.write_all(&dimensions)?;
            file.write_all(&delay(n, 1000, fps).to_le_bytes()[..3])?;
            file.write_all(&[2])?;
            file.write_all(chunk)?;
            if file.stream_position()? > u32::MAX as u64 {
                return Err("Animated WebP exceeds 4 GB".into());
            }
            Ok(())
        })?;
        let size = file.stream_position()? as u32 - 8;
        file.seek(SeekFrom::Start(4))?;
        file.write_all(&size.to_le_bytes())?;

        Ok(())
    }

    fn native_movie(&mut self, mut cmd: Command, path: &Path) -> Result<()> {
        let (w, h) = self.raster.movie_size();
        let t = self.timeline;
        let first = t
            .clip
            .as_ref()
            .map_or(0, |c| c.start(t.fps) + t.start_frame);
        cmd.arg(if t.format == Format::Mp4 {
            "mp4"
        } else {
            "prores"
        })
        .arg(path)
        .args([w, h, t.fps, t.output_frames(), first].map(|v| v.to_string()));
        if let Some(clip) = &t.clip {
            cmd.arg(&clip.path);
        }
        self.encode(cmd)
    }

    fn movie(&mut self, path: &Path, options: &[&str]) -> Result<()> {
        let (w, h) = self.raster.movie_size();
        let timeline = self.timeline;
        let mut cmd = ffmpeg();
        cmd.args([
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{w}x{h}"),
            "-r",
            &timeline.fps.to_string(),
        ])
        .args(SRGB)
        .args(["-colorspace", "rgb", "-color_range", "pc", "-i", "pipe:0"]);
        if let Some(clip) = &timeline.clip {
            let first = clip.start(timeline.fps) + timeline.start_frame;
            let origin = self.movie.map_or(0., super::MovieIdentity::origin);
            cmd.args([
                "-ss",
                &format!("{:.9}", origin + first as f64 / timeline.fps as f64),
            ])
            .arg("-i")
            .arg(&clip.path)
            .args([
                "-map",
                "0:v",
                "-map",
                "1:a:0?",
                "-c:a",
                "aac",
                "-t",
                &format!(
                    "{:.9}",
                    timeline.output_frames() as f64 / timeline.fps as f64
                ),
            ]);
        }
        cmd.args(SRGB)
            .args(if timeline.lossless_mp4() {
                ["-colorspace", "rgb", "-color_range", "pc"]
            } else {
                ["-colorspace", "bt709", "-color_range", "tv"]
            })
            .args(options)
            .arg("-n")
            .arg(path);
        self.encode(cmd)
    }

    fn encode(&mut self, mut cmd: Command) -> Result<()> {
        let message = if self.timeline.lossless_mp4() {
            "FFmpeg could not encode lossless RGB. Check libx264rgb support and output size."
        } else if super::video::native().is_some() {
            "macOS could not encode this movie. Try PNG frames or install FFmpeg and ffprobe."
        } else {
            "FFmpeg could not encode this movie. Check the codec and output size."
        };
        let write_error = move |e: std::io::Error| {
            if e.kind() == std::io::ErrorKind::BrokenPipe {
                std::io::Error::new(e.kind(), message)
            } else {
                e
            }
        };
        let mut enc = Process(cmd.stdin(Stdio::piped()).spawn()?);
        {
            let mut input = BufWriter::new(enc.0.stdin.take().unwrap());
            let cancelled = self.cancelled;
            let scale = self.raster.movie_scale();
            let width = self.raster.size.0;
            let mut row = Vec::with_capacity(width * scale * 4);
            let frames = Pipe::new(move |image: RenderedFrame| {
                for pixels in image.px.chunks_exact(width) {
                    row.clear();
                    for pixel in pixels {
                        let rgba = pixel.to_le_bytes();
                        for _ in 0..scale {
                            row.extend_from_slice(&rgba);
                        }
                    }
                    for _ in 0..scale {
                        input.write_all(&row).map_err(write_error)?;
                    }
                }
                input.flush().map_err(write_error)
            });
            self.render(|_, image| frames.run(image, cancelled))?;
        }
        if !enc.finish(self.cancelled)? {
            return Err(message.into());
        }
        Ok(())
    }
}

fn delay(n: usize, rate: usize, fps: usize) -> u32 {
    let tick = |i: usize| (i * rate + fps / 2) / fps;
    (tick(n + 1) - tick(n)) as u32
}

const SRGB: &[&str] = &["-color_primaries", "bt709", "-color_trc", "iec61966-2-1"];

const LOSSLESS_MP4: &[&str] = &[
    "-c:v",
    "libx264rgb",
    "-qp",
    "0",
    "-pix_fmt",
    "rgb24",
    "-movflags",
    "write_colr",
    "-f",
    "mp4",
];

const MP4: &[&str] = &[
    "-vf",
    "pad=ceil(iw/2)*2:ceil(ih/2)*2,scale=out_color_matrix=bt709:in_range=full:out_range=tv",
    "-c:v",
    "libx264",
    "-preset",
    "veryfast",
    "-crf",
    "16",
    "-tune",
    "grain",
    "-pix_fmt",
    "yuv420p",
    "-movflags",
    "write_colr",
    "-f",
    "mp4",
];
const PRO_RES: &[&str] = &[
    "-vf",
    "scale=out_color_matrix=bt709:in_range=full:out_range=tv",
    "-c:v",
    "prores_ks",
    "-profile:v",
    "4",
    "-pix_fmt",
    "yuva444p10le",
    "-movflags",
    "write_colr",
    "-f",
    "mov",
];
