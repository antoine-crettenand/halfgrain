use crate::engine::{self, RenderRequest, RenderedFrame, Samples, Source};
use crate::params::{Params, hex};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufWriter, Cursor, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod netpbm;
mod print;
pub use print::PrintOptions;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub struct Picture {
    pub source: Arc<Source>,
    pub proxy: Arc<Source>,
    pub view: RgbaImage,
}

const DECODE_BYTES: u64 = engine::MAX_PIXELS as u64 * 16 + (512 << 20);

pub(crate) fn image_decoder<'a, R: BufRead + Seek + 'a>(
    reader: ImageReader<R>,
    limits: image::Limits,
) -> Result<Box<dyn ImageDecoder + 'a>> {
    let mut reader = reader.with_guessed_format()?;
    if reader.format() == Some(image::ImageFormat::Pnm) {
        let mut decoder = netpbm::decoder(reader.into_inner())?;
        decoder.set_limits(limits)?;
        return Ok(Box::new(decoder));
    }
    reader.limits(limits);
    Ok(Box::new(reader.into_decoder()?))
}

fn decode<R: BufRead + Seek>(reader: ImageReader<R>) -> Result<Picture> {
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(DECODE_BYTES);
    let mut decoder = image_decoder(reader, limits)?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > engine::MAX_PIXELS as u64 {
        return Err("Input must contain 1 to 200 million pixels".into());
    }
    let orientation = decoder.orientation()?;
    let icc = decoder.icc_profile()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    prepare_with_profile(img, icc.as_deref())
}

fn prepare_with_profile(img: DynamicImage, icc: Option<&[u8]>) -> Result<Picture> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 || w > engine::MAX_PIXELS / h {
        return Err("Invalid source size".into());
    }
    let source = Arc::new(match (img, icc) {
        (DynamicImage::ImageRgb8(rgb), None) => Source::from_bytes::<3>(w, h, w, h, &rgb),
        (DynamicImage::ImageRgba8(rgba), None) => Source::new(w, h, w, h, &rgba),
        (img, profile) => float_source(img, profile)?,
    });
    let proxy = if w.max(h) > engine::BASE_SIDE {
        Arc::new(source.proxy())
    } else {
        source.clone()
    };
    let view = RgbaImage::from_fn(proxy.w as u32, proxy.h as u32, |x, y| {
        image::Rgba(proxy.rgba8(x as usize, y as usize))
    });
    Ok(Picture {
        source,
        proxy,
        view,
    })
}

fn float_source(img: DynamicImage, icc: Option<&[u8]>) -> Result<Source> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut rgba = img.into_rgba32f();
    if let Some(bytes) = icc {
        crate::colour::convert_input(&mut rgba, bytes)?;
    }
    let channel =
        |k: usize| Samples::Floats(rgba.pixels().map(|p| p[k].clamp(0., 1.) * 255.).collect());
    let alpha = rgba
        .pixels()
        .any(|p| p[3] < 1.)
        .then(|| Samples::Floats(rgba.pixels().map(|p| p[3].clamp(0., 1.)).collect()));
    Ok(Source {
        width: w,
        height: h,
        w,
        h,
        rgb: std::array::from_fn(channel),
        alpha,
    })
}

pub fn open(path: &Path) -> Result<Picture> {
    decode(ImageReader::open(path)?)
}
pub fn open_bytes(bytes: &[u8]) -> Result<Picture> {
    decode(ImageReader::new(Cursor::new(bytes)))
}

pub fn destination_key(path: &Path) -> Result<String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let canonical = if path.exists() {
        path.canonicalize()?
    } else {
        parent
            .canonicalize()?
            .join(path.file_name().ok_or("Missing filename")?)
    };
    let s = canonical.to_string_lossy();
    Ok(if cfg!(any(target_os = "macos", windows)) {
        s.to_lowercase()
    } else {
        s.into_owned()
    })
}

fn preflight<'a>(outputs: impl IntoIterator<Item = &'a Path>) -> Result<()> {
    let mut used = HashSet::new();
    for path in outputs {
        if path.try_exists()? {
            return Err(format!("Destination already exists: {}", path.display()).into());
        }
        if !used.insert(destination_key(path)?) {
            return Err(format!("Duplicate destination: {}", path.display()).into());
        }
    }
    Ok(())
}

struct Temp(PathBuf, Option<PathBuf>);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
        if let Some(dir) = &self.1 {
            let _ = fs::remove_dir(dir);
        }
    }
}

pub(crate) struct Pending {
    tmp: Temp,
    path: PathBuf,
}

impl Pending {
    pub(crate) fn metadata(&self) -> Result<fs::Metadata> {
        Ok(fs::metadata(&self.tmp.0)?)
    }

    pub(crate) fn replace(self) -> Result<()> {
        fs::rename(&self.tmp.0, &self.path)?;
        Ok(())
    }
}

pub(crate) fn publish(files: Vec<Pending>) -> Result<Vec<PathBuf>> {
    preflight(files.iter().map(|file| file.path.as_path()))?;
    let mut published: Vec<PathBuf> = Vec::with_capacity(files.len());
    for file in files {
        if let Err(err) = fs::hard_link(&file.tmp.0, &file.path) {
            let mut message = format!("Cannot publish {}: {err}", file.path.display());
            for path in published.iter().rev() {
                if let Err(e) = fs::remove_file(path) {
                    message.push_str(&format!("\nCannot remove {}: {e}", path.display()));
                }
            }
            return Err(message.into());
        }
        published.push(file.path);
    }
    Ok(published)
}

fn temporary_path(path: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    path.with_file_name(format!(
        ".halfgrain-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

pub(crate) fn stage_movie(path: &Path, write: impl FnOnce(&Path) -> Result<()>) -> Result<Pending> {
    let ext = path.extension().ok_or("Missing movie extension")?;
    let dir = temporary_path(path);
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&dir)?;
    let tmp = Temp(dir.join("movie").with_extension(ext), Some(dir));
    write(&tmp.0)?;
    let movie = File::options().write(true).open(&tmp.0)?;
    if movie.metadata()?.len() == 0 {
        return Err("Empty movie".into());
    }
    movie.sync_all()?;
    Ok(Pending {
        tmp,
        path: path.to_path_buf(),
    })
}

pub(crate) fn stage(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> Result<()>,
) -> Result<Pending> {
    let tmp = temporary_path(path);
    let mut file = BufWriter::new(File::create_new(&tmp)?);
    let tmp = Temp(tmp, None);
    write(&mut file)?;
    file.flush()?;
    file.get_ref().sync_all()?;
    drop(file);
    Ok(Pending {
        tmp,
        path: path.to_path_buf(),
    })
}

fn png_rows(
    file: &mut BufWriter<File>,
    f: &RenderedFrame,
    fast: bool,
    pixel: impl Fn(usize, u32) -> u32,
) -> Result<()> {
    let palette = index_colours(f.px.iter().enumerate().map(|(i, &v)| pixel(i, v)));
    let mut e = png::Encoder::new(file, f.width as u32, f.height as u32);
    let depth = match &palette {
        Some((colours, _)) => match colours.len() {
            0..=2 => 1,
            3..=4 => 2,
            5..=16 => 4,
            _ => 8,
        },
        None => 8,
    };
    if let Some((colours, _)) = &palette {
        e.set_color(png::ColorType::Indexed);
        e.set_palette(
            colours
                .iter()
                .flat_map(|c| {
                    let [r, g, b, _] = c.to_le_bytes();
                    [r, g, b]
                })
                .collect::<Vec<u8>>(),
        );
        if colours.iter().any(|c| c >> 24 != 255) {
            e.set_trns(colours.iter().map(|c| (c >> 24) as u8).collect::<Vec<u8>>());
        }
    } else {
        e.set_color(png::ColorType::Rgba);
    }
    e.set_source_srgb(png::SrgbRenderingIntent::RelativeColorimetric);
    e.set_depth(match depth {
        1 => png::BitDepth::One,
        2 => png::BitDepth::Two,
        4 => png::BitDepth::Four,
        _ => png::BitDepth::Eight,
    });
    if fast {
        e.set_compression(png::Compression::Fast);
    }
    let mut w = e.write_header()?;
    let mut s = w.stream_writer()?;
    let mut bytes = Vec::with_capacity(f.width * 4);
    for (y, row) in f.px.chunks_exact(f.width).enumerate() {
        let offset = y * f.width;
        bytes.clear();
        if let Some((_, index)) = &palette {
            let per = 8 / depth;
            for (x, chunk) in row.chunks(per).enumerate() {
                let mut b = 0u8;
                for (k, v) in chunk.iter().enumerate() {
                    b |= index[&pixel(offset + x * per + k, *v)] << (8 - depth * (k + 1));
                }
                bytes.push(b);
            }
        } else {
            for (x, &v) in row.iter().enumerate() {
                bytes.extend(pixel(offset + x, v).to_le_bytes());
            }
        }
        s.write_all(&bytes)?;
    }
    s.finish()?;
    w.finish()?;
    Ok(())
}

fn index_colours(values: impl Iterator<Item = u32>) -> Option<(Vec<u32>, HashMap<u32, u8>)> {
    let mut colours = Vec::new();
    let mut index = HashMap::new();
    let mut last = None;
    for v in values {
        if last == Some(v) {
            continue;
        }
        last = Some(v);
        if let std::collections::hash_map::Entry::Vacant(slot) = index.entry(v) {
            if colours.len() == 256 {
                return None;
            }
            slot.insert(colours.len() as u8);
            colours.push(v);
        }
    }
    Some((colours, index))
}

pub enum ExportKind {
    Image(PathBuf),
    Vector {
        path: PathBuf,
        black: bool,
    },
    Layers {
        dir: PathBuf,
        stem: String,
    },
    Print {
        dir: PathBuf,
        stem: String,
        options: PrintOptions,
    },
}

pub fn export_batch(
    jobs: &[(Arc<Source>, ExportKind, Params)],
    mut progress: impl FnMut(usize),
) -> Result<Vec<PathBuf>> {
    if jobs.is_empty() {
        return Err("No pictures to export".into());
    }
    let mut paths = Vec::new();
    for (src, kind, p) in jobs {
        engine::layout(src, p, p.output)?;
        if let ExportKind::Image(path) | ExportKind::Vector { path, .. } = kind {
            paths.push(path.as_path());
        }
    }
    preflight(paths)?;
    let mut pending = Vec::with_capacity(jobs.len());
    for (i, (src, kind, p)) in jobs.iter().enumerate() {
        progress(i + 1);
        match kind {
            ExportKind::Image(path) => pending.push(stage_image(src, p, path)?),
            ExportKind::Vector { path, black } => pending.push(stage_svg(src, p, path, *black)?),
            ExportKind::Layers { dir, stem } => pending.extend(stage_layers(src, p, dir, stem)?),
            ExportKind::Print { dir, stem, options } => {
                pending.extend(print::stage_plates(src, p, dir, stem, options)?)
            }
        }
    }
    publish(pending)
}

fn stage_image(src: &Source, p: &Params, path: &Path) -> Result<Pending> {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if extension.eq_ignore_ascii_case("svg") {
        return stage_svg(src, p, path, false);
    }
    if !extension.eq_ignore_ascii_case("png") {
        return Err("Use a .png or .svg extension".into());
    }
    stage_rendered(
        &RenderRequest::production(src, p, p.output).render()?,
        path,
        false,
    )
}

fn stage_svg(src: &Source, p: &Params, path: &Path, black: bool) -> Result<Pending> {
    let f = RenderRequest::production(src, p, p.output)
        .clean()
        .render()?;
    let svg = crate::vector::svg(&f, p, black);
    stage(path, |file| {
        file.write_all(svg.as_bytes())?;
        Ok(())
    })
}

pub(crate) fn stage_rendered(f: &RenderedFrame, path: &Path, fast: bool) -> Result<Pending> {
    stage(path, |file| png_rows(file, f, fast, |_, v| v))
}

enum Layer<'a> {
    Plate(&'a [u8], usize, u32),
    Ink(u32),
}

impl Layer<'_> {
    fn pixel(&self, i: usize, v: u32) -> u32 {
        let alpha = v & 0xff00_0000;
        match self {
            Self::Plate(masks, k, colour) if alpha != 0 && masks[i] & (1 << k) != 0 => {
                colour | alpha
            }
            Self::Ink(colour) if v & 0xffffff == *colour => v,
            _ => 0,
        }
    }
}

fn ink_layers<'a>(f: &'a RenderedFrame, p: &Params) -> Result<Vec<(String, Layer<'a>)>> {
    if let (Some(masks), Some(mixes)) = (&f.masks, &f.cmyk) {
        return Ok(f
            .plate_labels()
            .iter()
            .enumerate()
            .map(|(k, &name)| {
                let colour = mixes[1 << k] & 0xffffff;
                let name = if f.is_overprint() {
                    hex(engine::unpack(colour))
                } else {
                    name.to_owned()
                };
                (name, Layer::Plate(masks, k, colour))
            })
            .collect());
    }
    let mut counts = HashMap::new();
    for &v in &f.px {
        if v >> 24 == 0 {
            continue;
        }
        *counts.entry(v & 0xffffff).or_insert(0usize) += 1;
        if counts.len() > 64 {
            let help = if p.has_continuous_rgb() {
                "Switch to Indexed to limit the colours."
            } else if p.uses_rgb_steps() {
                "Set Steps per channel to 4 or fewer."
            } else {
                "Reduce the number of enabled inks."
            };
            return Err(format!("Ink layers support up to 64 colours. {help}").into());
        }
    }
    let mut all: Vec<_> = counts.into_iter().collect();
    all.sort_by_key(|&(c, n)| (std::cmp::Reverse(n), c));
    Ok(all
        .into_iter()
        .map(|(c, _)| (hex(engine::unpack(c)), Layer::Ink(c)))
        .collect())
}

fn validate_stem(stem: &str) -> Result<()> {
    if Path::new(stem).file_name().and_then(|s| s.to_str()) != Some(stem) {
        return Err("Expected a filename stem".into());
    }
    Ok(())
}

fn stage_layers(src: &Source, p: &Params, dir: &Path, stem: &str) -> Result<Vec<Pending>> {
    validate_stem(stem)?;
    let f = RenderRequest::production(src, p, p.output)
        .clean()
        .render()?;
    let layers = ink_layers(&f, p)?;
    fs::create_dir_all(dir)?;
    let paths: Vec<_> = layers
        .iter()
        .enumerate()
        .map(|(i, (name, _))| dir.join(format!("{stem}-{:02}-{name}.png", i + 1)))
        .collect();
    preflight(paths.iter().map(PathBuf::as_path))?;
    paths
        .iter()
        .zip(layers)
        .map(|(path, (_, layer))| {
            stage(path, |file| {
                png_rows(file, &f, false, |i, v| layer.pixel(i, v))
            })
        })
        .collect()
}

pub fn load_params(path: &Path) -> Result<Params> {
    let named = |e: &dyn std::error::Error| format!("{}: {e}", path.display());
    let text = fs::read_to_string(path).map_err(|e| named(&e))?;
    let params: Params = serde_json::from_str(&text).map_err(|e| named(&e))?;
    Ok(params.sanitised())
}
pub fn save_params(path: &Path, p: &Params) -> Result<()> {
    publish(vec![stage_settings(path, p)?])?;
    Ok(())
}
fn stage_settings(path: &Path, p: &Params) -> Result<Pending> {
    stage(path, |w| Ok(serde_json::to_writer_pretty(w, p)?))
}
pub fn stem(path: &Path) -> String {
    path.file_stem().map_or_else(
        || "image".into(),
        |s| s.to_string_lossy().replace('\\', "_"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_pass_ink_limit_suggests_only_controls_that_can_limit_the_result() {
        use crate::params::{Algorithm, Mode};
        let (w, h) = (256, 64);
        let bytes: Vec<_> = (0..w * h)
            .flat_map(|i| [i as u8, (i / w * 4) as u8, (i * 13) as u8, 255])
            .collect();
        let source = Arc::new(Source::new(w, h, w, h, &bytes));
        let dir = std::env::temp_dir().join(format!("hg-ink-limit-{}", std::process::id()));
        let export_error = |p: Params| {
            let layers = ExportKind::Layers {
                dir: dir.clone(),
                stem: "print".into(),
            };
            let error = export_batch(&[(source.clone(), layers, p)], |_| {}).unwrap_err();
            assert!(!dir.exists());
            error.to_string()
        };
        let mut p = Params {
            mode: Mode::Rgb,
            levels: 6,
            depth: 0.,
            ..Default::default()
        };
        assert!(
            export_error(p.clone())
                .to_lowercase()
                .contains("steps per channel")
        );
        for algorithm in [Algorithm::LineWarp, Algorithm::BeamModulation] {
            p.algorithm = algorithm;
            let draw = |p: &Params| {
                RenderRequest::production(&source, p, p.output)
                    .render()
                    .unwrap()
                    .px
            };
            let first = draw(&p);
            p.levels = 2;
            p.spread = 0.;
            assert!(
                draw(&p) == first,
                "{algorithm:?} must preserve continuous RGB"
            );
            let message = export_error(p.clone());
            assert!(
                message.contains("64") && message.contains("Indexed"),
                "{message}"
            );
            assert!(!message.to_lowercase().contains("steps"));
            p.mode = Mode::Indexed;
            let indexed = RenderRequest::production(&source, &p, p.output)
                .clean()
                .render()
                .unwrap();
            assert!(ink_layers(&indexed, &p).unwrap().len() <= p.colours);
            p.mode = Mode::Rgb;
            p.levels = 6;
            p.spread = 80.;
        }
        p.split.enabled = true;
        assert!(export_error(p).contains("Indexed"));
    }

    #[test]
    fn movie_staging_cleans_up_on_failure_and_preserves_newer_files() {
        let dir = std::env::temp_dir().join(format!("hg-native-stage-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("movie.mov");
        let error = stage_movie(&path, |tmp| {
            fs::write(tmp, b"partial")?;
            Err("Export cancelled".into())
        });
        assert!(error.is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let stage = || stage_movie(&path, |tmp| Ok(fs::write(tmp, b"complete")?)).unwrap();
        let pending = stage();
        fs::write(&path, b"newer").unwrap();
        assert!(publish(vec![pending]).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"newer");
        fs::remove_file(&path).unwrap();
        publish(vec![stage()]).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"complete");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn byte_sources_match_float_conversion_for_every_channel_value() {
        let rgba = RgbaImage::from_fn(257, 257, |x, y| {
            image::Rgba([x as u8, y as u8, (x + y) as u8, (x * 3 + y) as u8])
        });
        let image = DynamicImage::ImageRgba8(rgba);
        for img in [DynamicImage::ImageRgb8(image.to_rgb8()), image] {
            let expected = float_source(img.clone(), None).unwrap();
            let actual = prepare_with_profile(img, None).unwrap().source;
            let planes = |s: &Source| {
                let rgb = s.rgb.each_ref().map(Samples::to_plane);
                (rgb, s.alpha.as_ref().map(Samples::to_plane))
            };
            assert_eq!(planes(&actual), planes(&expected));
        }
    }

    #[test]
    fn interrupted_stage_leaves_the_previous_project_and_no_temporary_file() {
        let dir = std::env::temp_dir().join(format!("hg-interrupted-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("work.halfgrain");
        fs::write(&path, b"previous").unwrap();
        let result = stage(&path, |writer| {
            writer.write_all(b"partial")?;
            writer.flush()?;
            Err(std::io::Error::from(std::io::ErrorKind::StorageFull).into())
        });
        assert!(result.is_err());
        assert_eq!(fs::read(path).unwrap(), b"previous");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn batch_exports_never_overwrite_or_leave_partial_files() {
        let dir = std::env::temp_dir().join(format!("hg-rollback-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let existing = dir.join("old.json");
        fs::write(&existing, b"original").unwrap();
        let staged = |name: &str| stage_settings(&dir.join(name), &Params::default()).unwrap();
        for name in ["old.json", "new.json"] {
            assert!(publish(vec![staged("new.json"), staged(name)]).is_err());
            assert_eq!(fs::read(&existing).unwrap(), b"original");
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        }
        let first = staged("new.json");
        let last = staged("last.json");
        fs::remove_file(&last.tmp.0).unwrap();
        let error = publish(vec![first, last]).unwrap_err();
        assert!(error.to_string().contains("last.json"));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
