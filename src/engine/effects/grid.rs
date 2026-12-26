use super::*;

pub(in crate::engine) struct Trail {
    pub id: u32,
    width: usize,
    light: Vec<[f32; 3]>,
}

pub(super) fn phosphor(e: &Effect, l: &mut Layer, memory: Option<&mut Memory>) {
    let pitch = e.size.round() as usize;
    let strength = e.amount as f32 / 100.;
    let mask = if pitch >= 3 {
        e.spread as f32 / 100.
    } else {
        0.
    };
    let decay = e.angle as f32 / 100.;
    let (w, h) = (l.w, l.h);
    let mut trail = memory.filter(|_| decay > 0.).map(|m| {
        let index = m
            .trails
            .iter()
            .position(|t| t.id == e.id)
            .unwrap_or_else(|| {
                m.trails.push(Trail {
                    id: e.id,
                    width: w,
                    light: Vec::new(),
                });
                m.trails.len() - 1
            });
        let t = &mut m.trails[index];
        if t.width != w || t.light.len() != w * h {
            t.width = w;
            t.light = vec![[0.; 3]; w * h];
        }
        &mut t.light
    });
    let falloff = |v: usize| {
        let d = ((v % pitch) as f32 - (pitch / 2) as f32) / (pitch / 2) as f32;
        d * d
    };
    let (rgb, alpha) = l.planes.split_at_mut(3);
    for (c, plane) in rgb.iter_mut().enumerate() {
        for (i, v) in plane.iter_mut().enumerate() {
            let x = i % w;
            let gap = (0.45 * falloff(x) + 0.65 * falloff(i / w)).min(1.);
            let stripe = if (x % pitch) * 3 / pitch == c {
                0.
            } else {
                mask
            };
            *v *= (1. - strength * gap) * (1. - strength * stripe);
            if let Some(history) = trail.as_mut() {
                *v = v.max(history[i][c] * decay);
                history[i][c] = if alpha[0][i] > 0. { *v } else { 0. };
            }
        }
    }
}

pub(super) fn ink(
    e: &Effect,
    l: &mut Layer,
    pitch: (usize, usize),
    p: &Params,
    palette: Option<&[Swatch]>,
) {
    let Some((dark, light)) = extrema(l) else {
        return;
    };
    let paper = match (p.mode, p.knockout) {
        (Mode::Tonal | Mode::Cmyk | Mode::Overprint, true) => [0.; 4],
        (Mode::Tonal, false) => rgba(p.background),
        _ => light,
    };
    if e.kind == EffectKind::Erosion {
        erode(e, l, pitch, paper);
        return;
    }
    let inks = separation_slots(p, palette);
    let slot = e
        .ink
        .checked_sub(1)
        .and_then(|i| inks.get(i))
        .copied()
        .flatten();
    let selected = match slot {
        Some(ink) => rgba(ink),
        // A stored Indexed target can come back with a later palette or pass.
        None if e.ink != 0 && p.mode == Mode::Indexed => return,
        None if distance(dark, paper) >= distance(light, paper) => dark,
        None => light,
    };
    let fill = if paper[3] > 0. && distance(paper, selected) < 1. {
        dark
    } else {
        paper
    };
    let mask = (0..l.w * l.h)
        .map(|i| matches_ink(l.pixel(i), selected, fill, &inks))
        .collect::<Vec<_>>();
    separate(e, l, pitch, fill, &mask);
}

type Pixel = [f32; 4];

impl Layer<'_> {
    fn pixel(&self, i: usize) -> Pixel {
        std::array::from_fn(|c| self.planes[c][i])
    }

    fn put(&mut self, i: usize, value: Pixel) {
        for (plane, v) in self.planes.iter_mut().zip(value) {
            plane[i] = v;
        }
    }

    fn clear_ink(&mut self, i: usize, mut fill: Pixel) {
        if fill[3] > 0. {
            fill[3] = self.planes[3][i];
        }
        self.put(i, fill);
    }

    fn neighbour(&self, i: usize, dx: isize, dy: isize) -> Option<usize> {
        let x = (i % self.w).checked_add_signed(dx)?;
        let y = (i / self.w).checked_add_signed(dy)?;
        (x < self.w && y < self.h).then(|| y * self.w + x)
    }
}

fn rgba([r, g, b]: Rgb) -> Pixel {
    [r as f32, g as f32, b as f32, 255.]
}

fn distance(a: Pixel, b: Pixel) -> f32 {
    (0..3).map(|c| (a[c] - b[c]).powi(2)).sum()
}

fn extrema(l: &Layer) -> Option<(Pixel, Pixel)> {
    let brightness = |v: Pixel| lum(v[0] as f64, v[1] as f64, v[2] as f64);
    let mut visible = (0..l.w * l.h).map(|i| l.pixel(i)).filter(|v| v[3] > 0.);
    let first = visible.next()?;
    let (mut dark, mut light) = (first, first);
    let (mut low, mut high) = (brightness(first), brightness(first));
    for v in visible {
        let y = brightness(v);
        if y < low {
            dark = v;
            low = y;
        }
        if y > high {
            light = v;
            high = y;
        }
    }
    Some((dark, light))
}

fn matches_ink(v: Pixel, selected: Pixel, fill: Pixel, inks: &[Option<Rgb>]) -> bool {
    if v[3] == 0. {
        return false;
    }
    let d = distance(v, selected);
    d < 1.
        || (d < 4096.
            && d < distance(v, fill)
            && inks
                .iter()
                .flatten()
                .all(|&ink| distance(v, rgba(ink)) >= d))
}

fn separate(e: &Effect, l: &mut Layer, (sx, sy): (usize, usize), fill: Pixel, mask: &[bool]) {
    let offset =
        |d: f64, step: usize| (e.amount.round().max(1.) * d).round() as isize * step as isize;
    let dx = offset(e.angle.to_radians().cos(), sx);
    let dy = offset(e.angle.to_radians().sin(), sy);
    // Read each source before overwriting it, as in an overlapping copy.
    let reverse = dy > 0 || (dy == 0 && dx > 0);
    for k in 0..mask.len() {
        let i = if reverse { mask.len() - 1 - k } else { k };
        if let Some(j) = l.neighbour(i, -dx, -dy).filter(|&j| mask[j]) {
            l.put(i, l.pixel(j));
        } else if mask[i] {
            l.clear_ink(i, fill);
        }
    }
}

fn erode(e: &Effect, l: &mut Layer, (sx, sy): (usize, usize), paper: Pixel) {
    let mask: Vec<_> = (0..l.w * l.h)
        .map(|i| {
            let v = l.pixel(i);
            v[3] != 0. && (paper[3] == 0. || distance(v, paper) > 1.)
        })
        .collect();
    for (i, &marked) in mask.iter().enumerate() {
        if !marked {
            continue;
        }
        let mut exposed = 0;
        for oy in [-1, 0, 1] {
            for ox in [-1, 0, 1] {
                if let Some(j) = l.neighbour(i, ox * sx as isize, oy * sy as isize)
                    && !mask[j]
                {
                    exposed += 1;
                }
            }
        }
        let chance = e.amount / 100. * (exposed as f64 / 8.).powi(2);
        if rnd(e.seed, i % l.w / sx, i / l.w / sy) < chance {
            l.clear_ink(i, paper);
        }
    }
}
