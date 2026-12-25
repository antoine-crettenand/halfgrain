use super::{
    Field, Grid, Mode, Params, Plane, System, Tones, filters, hash, process_inks, temporal,
};
use rayon::prelude::*;

struct Beam {
    gap: usize,
    width: f64,
    fade: f64,
    radius: usize,
    amplitude: f64,
    wave: usize,
}

impl Beam {
    fn displacement(&self, offset: f64) -> f64 {
        let half = self.amplitude.abs() * 0.5;
        if self.wave == 1 || half == 0. {
            return offset;
        }
        let v = (offset / half).clamp(-1., 1.);
        half * match self.wave {
            2 => {
                if v.abs() <= 0.33 {
                    0.
                } else {
                    v.signum()
                }
            }
            3 => 2. * v.abs() - 1.,
            _ => (1.5 * (v + 1.)) % 2. - 1.,
        }
    }

    fn pass(
        &self,
        grid: Grid,
        vertical: bool,
        guide: &[f32],
        ink: Option<&[f32]>,
        colour: Option<&[f32]>,
        out: &mut [f32],
    ) {
        let (length, count, along, across) = if vertical {
            (grid.h, grid.w, grid.w, 1)
        } else {
            (grid.w, grid.h, 1, grid.w)
        };
        let mut sums = vec![0.; length + 1];
        for line in (0..count).step_by(self.gap) {
            let top = line.saturating_sub(2);
            let end = (line + 3).min(count);
            for x in 0..length {
                let sum: f64 = (top..end)
                    .map(|y| f64::from(guide[y * across + x * along]))
                    .sum();
                sums[x + 1] = sums[x] + (sum / (end - top) as f64 - 0.5) * self.amplitude;
            }
            let mut last = 0.;
            for x in 0..length {
                let start = x.saturating_sub(self.radius);
                let end = (x + self.radius + 1).min(length);
                let raw = (sums[end] - sums[start]) / (end - start) as f64;
                last = if x == 0 {
                    raw
                } else {
                    raw.clamp(last - 0.9, last + 0.9)
                };
                let index = line * across + x * along;
                let v = f64::from(ink.unwrap_or(guide)[index]);
                if v < 0.06 {
                    continue;
                }
                let gain = if self.fade > 0. {
                    ((v - 0.06) / self.fade).min(1.)
                } else {
                    1.
                };
                let centre = line as f64 + self.displacement(last);
                let reach = self.width * (1. + 1.5 * gain) + 0.5;
                let first = (centre - reach).ceil().max(0.) as usize;
                let stop = ((centre + reach).floor() + 1.).clamp(0., count as f64) as usize;
                let intensity = gain * colour.map_or(1., |plane| f64::from(plane[index]));
                for y in first..stop {
                    let coverage = intensity * (reach - (centre - y as f64).abs()).clamp(0., 1.);
                    let cell = &mut out[y * across + x * along];
                    *cell = cell.max(coverage as f32);
                }
            }
        }
    }
}

pub(super) fn render(p: &Params, sys: &System, field: &Field, tones: &Tones) -> Vec<u32> {
    let grid = tones.grid;
    let Grid { w, h, .. } = grid;
    let s = &p.shape;
    let unit = field.period / (field.step * s.beam_gap);
    let gap = (field.period / field.step).round().max(1.) as usize;
    let beam = Beam {
        gap,
        width: s.beam_width * unit,
        fade: s.beam_fade * 0.008,
        radius: (gap as f64 * s.beam_smooth * 0.04).round().max(1.) as usize,
        amplitude: field.depth * gap as f64 * 5.,
        wave: s.beam_wave.round() as usize,
    };
    let blur = (s.beam_blur.max(1.) * unit)
        .round()
        .clamp(1., w.max(h) as f64) as usize;
    let axis = s.beam_axis.round() as usize;
    let wobble = temporal::Wobble::new(p, w, h);
    let mut guide = if p.mode == Mode::Rgb {
        vec![]
    } else {
        vec![0.; w * h]
    };
    let mut alpha = field
        .adj
        .alpha
        .as_ref()
        .filter(|_| !guide.is_empty())
        .map(|_| vec![0.; w * h]);
    let mut channels: Vec<Plane> = if p.mode == Mode::Tonal {
        vec![]
    } else {
        vec![vec![0.; w * h]; sys.channels()]
    };
    for i in 0..w * h {
        let (x, y) = (i % w, i / w);
        let Some(v) = tones.at(field, x, y, None) else {
            continue;
        };
        let shift = (hash(x as i64, y as i64) - 0.5) * p.noise.max(0.) * 2.
            + wobble.as_ref().map_or(0., |m| m.at(x, y) * 128.);
        let v = v.map(|c| (c + shift).clamp(0., 255.));
        if let Some(value) = guide.get_mut(i) {
            *value = (v[3] / 255.) as f32;
        }
        if let Some(a) = &mut alpha {
            a[i] = tones.opacity(field.adj, x, y) as f32;
        }
        let inks = if p.mode == Mode::Cmyk {
            process_inks([v[0], v[1], v[2]])
        } else {
            v
        };
        for (plane, c) in channels.iter_mut().zip(inks) {
            plane[i] = (c / 255.) as f32;
        }
    }
    let guide = if p.mode == Mode::Rgb {
        Vec::new()
    } else {
        filters::weighted_filter(&guide, alpha.as_deref(), |plane| {
            filters::box_blur(plane, w, h, blur)
        })
    };
    let mut coverage = vec![0.; w * h];
    let mut out = vec![0; w * h];
    for k in 0..sys.channels() {
        coverage.fill(0.);
        let channel = channels.get(k).map(Vec::as_slice);
        let guide = guide.as_slice();
        let (path, ink, colour) = match p.mode {
            Mode::Tonal | Mode::Overprint => (guide, None, None),
            Mode::Cmyk => (guide, channel, None),
            Mode::Rgb => (channel.expect("RGB channel"), None, channel),
            Mode::Indexed => (guide, None, channel),
        };
        if axis != 2 {
            beam.pass(grid, false, path, ink, colour, &mut coverage);
        }
        if axis != 1 {
            beam.pass(grid, true, path, ink, colour, &mut coverage);
        }
        for (i, &v) in coverage.iter().enumerate() {
            match sys {
                System::Tonal { colours, .. } => {
                    out[i] = colours[(v * (colours.len() - 1) as f32).round() as usize]
                }
                System::Cmyk { .. } => out[i] |= 16 | (u32::from(v >= 0.5) << k),
                _ => out[i] |= ((v * 255.).round() as u32) << (8 * k),
            }
        }
    }
    match sys {
        System::Palette { print, lut, .. } => out
            .par_iter_mut()
            .for_each(|c| *c = print[lut.get(super::to_f64(super::unpack(*c)))]),
        System::Rgb { .. } => out.iter_mut().for_each(|c| *c |= 0xff00_0000),
        _ => {}
    }
    out
}
