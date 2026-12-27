use super::*;
use crate::params::Mode;
use rayon::prelude::*;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PrintOptions {
    pub dpi: u16,
    pub unscreened: bool,
    pub proof: bool,
    #[serde(skip)]
    pub names: [String; 4],
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            dpi: 300,
            unscreened: false,
            proof: false,
            names: Default::default(),
        }
    }
}

impl PrintOptions {
    pub fn validate(&self) -> Result<()> {
        if self.dpi == 0 {
            return Err("Choose a positive print resolution.".into());
        }
        for (i, name) in self.names.iter().enumerate() {
            if name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
                || name.chars().any(char::is_control)
                || matches!(name.trim(), "." | "..")
                || name.chars().count() > 48
            {
                return Err(format!("Choose a valid filename for Ink {}.", i + 1).into());
            }
        }
        Ok(())
    }
}

pub(super) fn stage_plates(
    src: &Source,
    p: &Params,
    dir: &Path,
    stem: &str,
    options: &PrintOptions,
) -> Result<Vec<Pending>> {
    validate_stem(stem)?;
    options.validate()?;
    if p.mode != Mode::Overprint {
        return Err("Print separations require Overprint.".into());
    }
    let p = p.clone().sanitised();
    let size = engine::layout(src, &p, p.output)?.size;
    let inks = &p.overprint.inks;
    let paths = inks
        .iter()
        .enumerate()
        .map(|(i, ink)| {
            let name = match options.names[i].trim() {
                "" => hex(ink.colour),
                name => name.to_owned(),
            };
            dir.join(format!("{stem}-plate-{:02}-{name}.png", i + 1))
        })
        .collect::<Vec<_>>();
    let proof_path = dir.join(format!("{stem}-proof.png"));
    fs::create_dir_all(dir)?;
    preflight(
        paths
            .iter()
            .chain(options.proof.then_some(&proof_path))
            .map(PathBuf::as_path),
    )?;

    let mut pending = Vec::new();
    let mut proof = options.proof.then(|| vec![[255_u8; 3]; size.0 * size.1]);
    let mut write_plate = |i: usize, grey: &[u8]| -> Result<()> {
        pending.push(print_png(
            &paths[i],
            size,
            options.dpi,
            png::ColorType::Grayscale,
            grey,
        )?);
        if let Some(rgb) = &mut proof {
            // Build the proof from the exported densities, including alpha and ink opacity.
            let ink = inks[i].colour;
            rgb.par_iter_mut().zip(grey).for_each(|(pixel, &level)| {
                let density = f64::from(255 - level) / 255.;
                for (channel, colour) in pixel.iter_mut().zip(ink) {
                    let tint = 1. - density * f64::from(255 - colour) / 255.;
                    *channel = (f64::from(*channel) * tint).round() as u8;
                }
            });
        }
        Ok(())
    };

    if options.unscreened {
        engine::unscreened_plates(src, &p, size, write_plate)?;
    } else {
        let frame = RenderRequest::production(src, &p, p.output)
            .clean()
            .render()?;
        let masks = frame.masks.as_ref().ok_or("Missing ink separations")?;
        let mut grey = vec![0; masks.len()];
        for (i, ink) in inks.iter().enumerate() {
            grey.par_iter_mut()
                .zip(masks)
                .zip(&frame.px)
                .for_each(|((out, mask), pixel)| {
                    *out = engine::screened_grey(*mask, *pixel, i, ink.opacity);
                });
            write_plate(i, &grey)?;
        }
    }
    if let Some(rgb) = proof {
        pending.push(print_png(
            &proof_path,
            size,
            options.dpi,
            png::ColorType::Rgb,
            rgb.as_flattened(),
        )?);
    }
    Ok(pending)
}

fn print_png(
    path: &Path,
    (width, height): (usize, usize),
    dpi: u16,
    colour: png::ColorType,
    bytes: &[u8],
) -> Result<Pending> {
    stage(path, |file| {
        let mut encoder = png::Encoder::new(file, width as u32, height as u32);
        encoder.set_color(colour);
        encoder.set_depth(png::BitDepth::Eight);
        if colour == png::ColorType::Rgb {
            encoder.set_source_srgb(png::SrgbRenderingIntent::RelativeColorimetric);
        }
        let ppm = (f64::from(dpi) / 0.0254).round() as u32;
        encoder.set_pixel_dims(Some(png::PixelDimensions {
            xppu: ppm,
            yppu: ppm,
            unit: png::Unit::Meter,
        }));
        let mut writer = encoder.write_header()?;
        let mut stream = writer.stream_writer()?;
        stream.write_all(bytes)?;
        stream.finish()?;
        writer.finish()?;
        Ok(())
    })
}
