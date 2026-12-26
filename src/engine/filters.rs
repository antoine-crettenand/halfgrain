use super::{Adjusted, Adjustments, Plane, Source};
use rayon::prelude::*;

pub(super) fn box_blur(p: &[f32], w: usize, h: usize, r: usize) -> Plane {
    let k = 1.0 / (2 * r + 1) as f64;
    let mut t = vec![0f32; p.len()];
    t.par_chunks_mut(w)
        .zip(p.par_chunks(w))
        .for_each(|(out, row)| {
            let mut s = f64::from(row[0]) * (r + 1) as f64;
            for i in 0..r {
                s += f64::from(row[i.min(w - 1)]);
            }
            for x in 0..w {
                s += f64::from(row[(x + r).min(w - 1)]) - f64::from(row[x.saturating_sub(r + 1)]);
                out[x] = (s * k) as f32;
            }
        });
    let mut out = vec![0f32; p.len()];
    let mut s: Vec<f64> = (0..w).map(|x| f64::from(t[x]) * (r + 1) as f64).collect();
    for i in 0..r {
        let row = &t[i.min(h - 1) * w..][..w];
        s.iter_mut().zip(row).for_each(|(s, v)| *s += f64::from(*v));
    }
    for y in 0..h {
        let add = &t[(y + r).min(h - 1) * w..][..w];
        let sub = &t[y.saturating_sub(r + 1) * w..][..w];
        for (x, o) in out[y * w..][..w].iter_mut().enumerate() {
            s[x] += f64::from(add[x]) - f64::from(sub[x]);
            *o = (s[x] * k) as f32;
        }
    }
    out
}

fn radius(sigma: f64) -> usize {
    (((4.0 * sigma * sigma + 1.).sqrt() - 1.) / 2.)
        .round()
        .max(1.) as usize
}

pub(super) fn blur(p: &[f32], w: usize, h: usize, sigma: f64) -> Plane {
    let r = radius(sigma);
    box_blur(&box_blur(&box_blur(p, w, h, r), w, h, r), w, h, r)
}

// Keep the tone that sets line width intact. Smooth only the guide that
// positions the lines, where too few samples fall within a contour cycle.
pub(super) fn limit_contours(
    guide: &mut [f32],
    adj: &Adjusted,
    samples: (usize, usize),
    cycles: f64,
) -> Option<Plane> {
    let (w, h) = (adj.w, adj.h);
    // The guide can be smaller than an enlarged export, or larger than a
    // preview. Measure frequency on the grid that will actually be drawn.
    let sx = cycles * w as f64 / samples.0 as f64;
    let sy = cycles * h as f64 / samples.1 as f64;
    let sigma = sx.max(sy).min(w.max(h) as f64);
    let mut weight = vec![0f32; guide.len()];
    weight.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, v) in row.iter_mut().enumerate() {
            let i = y * w + x;
            let delta = |x: usize, y: usize| {
                let j = y * w + x;
                if adj.alpha.as_ref().is_some_and(|a| a[i] == 0. || a[j] == 0.) {
                    0.
                } else {
                    (guide[i] - guide[j]).abs()
                }
            };
            let dx = delta(x.saturating_sub(1), y).max(delta((x + 1).min(w - 1), y));
            let dy = delta(x, y.saturating_sub(1)).max(delta(x, (y + 1).min(h - 1)));
            // Start at six samples per cycle and reach full strength at four.
            let frequency = (dx * sx as f32).max(dy * sy as f32) / 255.;
            *v = (12. * frequency - 2.).clamp(0., 1.);
        }
    });
    if weight.iter().all(|&v| v == 0.) {
        return None;
    }
    feather(&mut weight, w, (2. * sigma) as f32);
    let smooth = weighted_filter(guide, adj.alpha.as_deref(), |p| blur(p, w, h, sigma));
    guide
        .par_iter_mut()
        .zip(smooth)
        .zip(&weight)
        .for_each(|((v, soft), &t)| {
            *v += (soft - *v) * t * t * (3. - 2. * t);
        });
    // Measure the remaining cycles per output pixel perpendicular to the
    // lines. Reuse the feather buffer and leave untouched regions alone.
    weight.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, v) in row.iter_mut().enumerate() {
            if *v == 0. {
                continue;
            }
            let i = y * w + x;
            let at = |j| {
                if adj.alpha.as_ref().is_some_and(|a| a[j] == 0.) {
                    guide[i]
                } else {
                    guide[j]
                }
            };
            let dx = at(y * w + (x + 1).min(w - 1)) - at(y * w + x.saturating_sub(1));
            let dy = at((y + 1).min(h - 1) * w + x) - at(y.saturating_sub(1) * w + x);
            let rate = (dx * sx as f32).hypot(dy * sy as f32) / (2. * 255.);
            *v = rate * (4. * *v).min(1.);
        }
    });
    Some(weight)
}

// Fade the correction out across the blur footprint to avoid a new edge.
fn feather(weight: &mut [f32], w: usize, radius: f32) {
    let decay = 1. / radius;
    weight.par_chunks_mut(w).for_each(|row| {
        for x in 1..w {
            row[x] = row[x].max(row[x - 1] - decay);
        }
        for x in (0..w - 1).rev() {
            row[x] = row[x].max(row[x + 1] - decay);
        }
    });
    for i in w..weight.len() {
        weight[i] = weight[i].max(weight[i - w] - decay);
    }
    for i in (0..weight.len() - w).rev() {
        weight[i] = weight[i].max(weight[i + w] - decay);
    }
}

fn denoise(p: &[f32], w: usize, h: usize, r: usize, eps: f32, alpha: Option<&[f32]>) -> Plane {
    let avg = |p: &[f32]| weighted_filter(p, alpha, |q| box_blur(q, w, h, r));
    let mean = avg(p);
    let square = avg(&p.iter().map(|v| v * v).collect::<Plane>());
    let a: Plane = mean
        .iter()
        .zip(&square)
        .map(|(m, q)| {
            let var = (q - m * m).max(0.0);
            var / (var + eps)
        })
        .collect();
    let b: Plane = mean.iter().zip(&a).map(|(m, a)| m * (1.0 - a)).collect();
    let (a, b) = (avg(&a), avg(&b));
    p.iter()
        .zip(a.iter().zip(&b))
        .map(|(v, (a, b))| a * v + b)
        .collect()
}

pub(super) fn weighted_filter(
    p: &[f32],
    alpha: Option<&[f32]>,
    filter: impl Fn(&[f32]) -> Plane,
) -> Plane {
    let Some(a) = alpha else { return filter(p) };
    let mut result = filter(&p.iter().zip(a).map(|(v, a)| v * a).collect::<Plane>());
    unpremultiply(&mut result, &filter(a));
    result
}

pub(super) fn unpremultiply(result: &mut [f32], alpha: &[f32]) {
    for (v, &k) in result.iter_mut().zip(alpha) {
        *v = if k > 0. { *v / k } else { 0. };
    }
}

pub(super) fn linear(v: f32) -> f32 {
    let v = v / 255.;
    255. * if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}
pub(super) fn encoded(v: f32) -> f32 {
    let v = (v / 255.).clamp(0., 1.);
    if v >= 1. {
        255.
    } else {
        255. * if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        }
    }
}

pub(super) fn filter_channel(src: &Source, p: &Adjustments, channel: usize, rows: usize) -> Plane {
    let (w, h) = (src.w, src.h);
    if p.denoise == 0. && p.blur == 0. && p.sharpen == 0. {
        return src.rgb[channel].to_plane();
    }
    let side = w.max(h) as f64;
    let noise = p.denoise / 100.;
    let denoise_r = if noise > 0. {
        (side * (0.003 + noise * 0.008)).round().max(1.) as usize
    } else {
        0
    };
    let blur_sigma = (p.blur / 100. * side * 0.02).max(0.6);
    let sharp_sigma = (p.radius / 100. * side * 0.025).max(0.6);
    let halo = 2 * denoise_r
        + if p.blur > 0. {
            3 * radius(blur_sigma)
        } else {
            0
        }
        + if p.sharpen > 0. {
            3 * radius(sharp_sigma)
        } else {
            0
        };
    let mut out = Vec::with_capacity(w * h);
    for y in (0..h).step_by(rows) {
        let end = (y + rows).min(h);
        let top = y.saturating_sub(halo);
        let bottom = (end + halo).min(h);
        let range = top * w..bottom * w;
        let alpha = src.alpha.as_ref().map(|a| a.floats(range.clone()));
        let alpha = alpha.as_deref();
        let input = &src.rgb[channel];
        let mut c = if p.linear_filters {
            input.linear(range)
        } else {
            input.floats(range).into_owned()
        };
        let height = bottom - top;
        let smooth = |v: &[f32], sigma| weighted_filter(v, alpha, |q| blur(q, w, height, sigma));
        if denoise_r > 0 {
            c = denoise(
                &c,
                w,
                height,
                denoise_r,
                (noise * 45.).powi(2) as f32,
                alpha,
            );
        }
        if p.blur > 0. {
            c = smooth(&c, blur_sigma);
        }
        if p.sharpen > 0. {
            let soft = smooth(&c, sharp_sigma);
            let k = (p.sharpen / 100. * 2.5) as f32;
            for (v, s) in c.iter_mut().zip(soft) {
                if (*v - s).abs() >= (p.sharpen_threshold * 2.55) as f32 {
                    *v += (*v - s) * k;
                }
            }
        }
        let core = &c[(y - top) * w..(end - top) * w];
        if p.linear_filters {
            out.extend(core.iter().copied().map(encoded));
        } else {
            out.extend_from_slice(core);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::Params;
    #[test]
    fn strips_agree_with_whole_frame() {
        let pixels: Vec<_> = (0..123 * 85)
            .flat_map(|i| [(i % 251) as u8, 0, 0, (i % 255) as u8])
            .collect();
        let s = Source::new(123, 85, 123, 85, &pixels);
        let p = Params {
            blur: 67.,
            sharpen: 55.,
            radius: 90.,
            noise: -31.,
            ..Default::default()
        }
        .adjustments();
        let strips = filter_channel(&s, &p, 0, 13);
        let full = filter_channel(&s, &p, 0, 85);
        for (a, b) in strips.iter().zip(full) {
            assert!((a - b).abs() < 0.001, "{a} vs {b}");
        }
    }
}
