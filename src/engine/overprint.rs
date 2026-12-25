use super::*;

// Project onto the ink's chroma relative to the other plates. For two inks
// these are opposite axes. Neutral source pixels give every plate the same input.
fn separation_axis(inks: &[SpotInk], index: usize) -> [f32; 3] {
    let mut diff = [0.; 3];
    let colour = inks[index].separation_colour().map(f32::from);
    for other in inks {
        let rgb = other.separation_colour().map(f32::from);
        for k in 0..3 {
            diff[k] += colour[k] - rgb[k];
        }
    }
    let neutral = diff.iter().sum::<f32>() / 3.;
    let axis = diff.map(|v| v - neutral);
    let length = axis
        .iter()
        .map(|v| v * v)
        .sum::<f32>()
        .sqrt()
        .max(32. * (inks.len() - 1) as f32);
    axis.map(|v| v / length * 0.74)
}

fn tones(adj: &Adjusted, inks: &[SpotInk], index: usize) -> Plane {
    let ink = inks[index];
    let axis = separation_axis(inks, index);
    let levels = input_levels(ink.black, ink.mid, ink.white);
    let identity = (ink.black, ink.mid, ink.white) == (0., 128., 255.);
    let [r, g, b] = &adj.rgb;
    adj.y
        .par_iter()
        .enumerate()
        .map(|(i, luma)| {
            let chroma = axis[0] * (r[i] - g[i]) + axis[2] * (b[i] - g[i]);
            let v = luma - chroma;
            let v = if identity {
                v.clamp(0., 255.)
            } else {
                (255. * levels(v)) as f32
            };
            if ink.invert { 255. - v } else { v }
        })
        .collect()
}

pub(super) fn separate(adj: &Adjusted, inks: &[SpotInk], index: usize) -> Adjusted {
    Adjusted {
        w: adj.w,
        h: adj.h,
        y: tones(adj, inks, index),
        rgb: Default::default(),
        alpha: adj.alpha.clone(),
    }
}

pub(super) fn nearest_ink(inks: &[SpotInk], samples: &Adjusted, idx: usize) -> u8 {
    let colour = if samples.alpha.as_ref().is_some_and(|a| a[idx] == 0.) {
        [255.; 3]
    } else {
        samples.rgb.each_ref().map(|plane| plane[idx])
    };
    let mut closest = 0;
    let mut best = f32::INFINITY;
    for (i, ink) in inks.iter().enumerate() {
        if ink.opacity > 0. {
            let [r, g, b] = ink.separation_colour().map(f32::from);
            let distance =
                (r - colour[0]).powi(2) + (g - colour[1]).powi(2) + (b - colour[2]).powi(2);
            if distance < best {
                best = distance;
                closest = 1 << i;
            }
        }
    }
    closest
}

pub(super) fn mixes(inks: &[SpotInk], knockout: bool) -> [u32; 16] {
    let mut mixes = [0; 16];
    if !knockout {
        mixes[0] = pack([255.; 3]);
    }
    for (mask, mix) in mixes.iter_mut().enumerate().take(1 << inks.len()).skip(1) {
        let mut rgb = [255.; 3];
        for (i, ink) in inks.iter().enumerate() {
            if mask & (1 << i) != 0 {
                for (v, c) in rgb.iter_mut().zip(ink.colour) {
                    let channel = (255. - (255. - f64::from(c)) * ink.opacity / 100.).round();
                    *v = *v * channel / 255.;
                }
            }
        }
        *mix = pack(rgb);
    }
    mixes
}

pub(super) fn apply_inks(pixels: &mut [u32], masks: &mut [u8], mixes: &[u32; 16], visible: u8) {
    pixels.par_iter_mut().zip(masks).for_each(|(v, mask)| {
        let alpha = *v & 0xff000000;
        if alpha == 0 {
            *mask = 0;
            *v = 0;
            return;
        }
        *mask &= visible;
        *v = mixes[*mask as usize] & (alpha | 0xffffff);
    });
}

// Map the output pixel centre back through the ink's registration. Offsets
// are in export pixels even when the preview is rendered at a smaller size.
fn registration(
    ink: SpotInk,
    (w, h): (usize, usize),
    cover: (usize, usize),
) -> impl Fn(usize) -> Option<(f64, f64)> {
    let (sx, sy) = (cover.0 as f64 / w as f64, cover.1 as f64 / h as f64);
    let (cx, cy) = (cover.0 as f64 / 2., cover.1 as f64 / 2.);
    let (sin, cos) = ink.angle.to_radians().sin_cos();
    move |i| {
        let x = ((i % w) as f64 + 0.5) * sx - cx - ink.x;
        let y = ((i / w) as f64 + 0.5) * sy - cy - ink.y;
        let u = (x * cos + y * sin + cx) / sx;
        let v = (y * cos - x * sin + cy) / sy;
        ((0. ..w as f64).contains(&u) && (0. ..h as f64).contains(&v)).then_some((u, v))
    }
}

pub(super) fn register(masks: &mut [u8], f: &RenderedFrame, ink: SpotInk, bit: u8) {
    if ink.opacity == 0. {
        return;
    }
    let mark = |v: u32| v != 0 && v & 0xffffff == 0;
    if (ink.x, ink.y, ink.angle) == (0., 0., 0.) {
        masks.par_iter_mut().zip(&f.px).for_each(|(m, &v)| {
            if mark(v) {
                *m |= bit;
            }
        });
        return;
    }
    let position = registration(ink, (f.width, f.height), f.cover);
    masks.par_iter_mut().enumerate().for_each(|(i, m)| {
        if let Some((u, v)) = position(i)
            && mark(f.px[v as usize * f.width + u as usize])
        {
            *m |= bit;
        }
    });
}

/// Continuous tone separations for a press that supplies its own screen.
/// Emit one plate at a time, before dithering, gap filling and paper effects.
pub fn unscreened_plates(
    src: &Source,
    p: &Params,
    size: (usize, usize),
    mut write_plate: impl FnMut(usize, &[u8]) -> crate::files::Result<()>,
) -> crate::files::Result<()> {
    let (width, height) = size;
    if p.mode != Mode::Overprint || src.raster_size() != src.size() {
        return Err("Print separations need a full-resolution Overprint image.".into());
    }
    layout(src, p, Output::Custom { width, height })?;
    if p.effects.len() > MAX_EFFECTS {
        return Err("At most 16 effects are supported".into());
    }
    let p = p.clone().sanitised();
    let adj = adjust(src, &p.adjustments());
    let (w, h) = (width.min(adj.w), height.min(adj.h));
    let (sx, sy) = (w as f64 / width as f64, h as f64 / height as f64);
    let mut plate = vec![255; width * height];
    for (index, &ink) in p.overprint.inks.iter().enumerate() {
        let mut density = tones(&adj, &p.overprint.inks, index);
        density.par_iter_mut().enumerate().for_each(|(i, v)| {
            let alpha = adj.alpha.as_ref().map_or(1., |a| a[i]);
            *v = (255. - *v) * alpha;
        });
        if (w, h) != (adj.w, adj.h) {
            density = resize(&density, (adj.w, adj.h), (w, h));
        }
        let position = registration(ink, size, size);
        plate.par_iter_mut().enumerate().for_each(|(i, grey)| {
            let amount =
                position(i).map_or(0., |(x, y)| sample(&density, w, h, x * sx, y * sy, None));
            *grey = (255. - amount * ink.opacity / 100.).round() as u8;
        });
        write_plate(index, &plate)?;
    }
    Ok(())
}

pub(crate) fn screened_grey(mask: u8, pixel: u32, index: usize, opacity: f64) -> u8 {
    if mask & (1 << index) == 0 {
        255
    } else {
        (255. - f64::from(pixel >> 24) * opacity / 100.).round() as u8
    }
}
