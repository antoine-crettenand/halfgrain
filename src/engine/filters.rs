use super::{Adjustments, Plane, Source};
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
        return src.rgb[channel].clone();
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
        let alpha = src.alpha.as_ref().map(|a| &a[range.clone()]);
        let input = &src.rgb[channel][range];
        let mut c = if p.linear_filters {
            input.iter().copied().map(linear).collect()
        } else {
            input.to_vec()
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
