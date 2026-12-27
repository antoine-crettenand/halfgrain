use super::*;
use Algorithm::*;
mod masks;
mod tiles;
use masks::{Stamp, letter};
use std::collections::HashMap;

struct Cells<'a> {
    a: Algorithm,
    s: &'a Shape,
    cols: usize,
    rows: usize,
    cw: usize,
    ch: usize,
    mw: usize,
    mh: usize,
    ink: Vec<f32>,
    bins: Vec<f32>,
    edges: Vec<[f32; 3]>,
}
fn random(x: i32, y: i32, seed: u32, lane: u32) -> f64 {
    let mut n = (x as u32).wrapping_mul(374761393)
        ^ (y as u32).wrapping_mul(668265263)
        ^ seed.wrapping_mul(1274126177)
        ^ lane.wrapping_mul(1911520717);
    n = (n ^ (n >> 15)).wrapping_mul(2246822519);
    n = (n ^ (n >> 13)).wrapping_mul(3266489917);
    (n ^ (n >> 16)) as f64 / 4294967296.
}

fn diffuse(w: usize, h: usize, amount: f64, mut choose: impl FnMut(usize, f64) -> f64) {
    let mut row = vec![0f32; w + 2];
    let mut next = vec![0f32; w + 2];
    for y in 0..h {
        let dir = if y % 2 == 0 { 1 } else { -1 };
        for j in 0..w {
            let x = if dir == 1 { j + 1 } else { w - j };
            let e = choose(y * w + x - 1, row[x] as f64) * amount / 1600.;
            let forward = x.wrapping_add_signed(dir);
            row[forward] = (row[forward] as f64 + 7. * e) as f32;
            for (i, k) in [(x.wrapping_add_signed(-dir), 3.), (x, 5.), (forward, 1.)] {
                next[i] = (next[i] as f64 + k * e) as f32;
            }
        }
        std::mem::swap(&mut row, &mut next);
        next.fill(0.);
    }
}
fn nearest(stamps: &[Stamp], v: f64) -> usize {
    let i = stamps.partition_point(|s| s.ink < v).min(stamps.len() - 1);
    if i > 0 && (stamps[i - 1].ink - v).abs() <= (stamps[i].ink - v).abs() {
        i - 1
    } else {
        i
    }
}
impl Cells<'_> {
    fn seed(&self) -> u32 {
        self.s.glyph_seed.round() as u32
    }
    fn xy(&self, i: usize) -> (i32, i32) {
        ((i % self.cols) as i32, (i / self.cols) as i32)
    }
    fn edge(&self, i: usize) -> (f64, f64) {
        let [angle, strength, coherence] = self.edges[i].map(f64::from);
        let factor = if self.a == EdgeAscii {
            0.35 + 0.65 * coherence
        } else {
            coherence
        };
        (angle, strength * factor)
    }
    fn directions(&mut self, luma: &[f32], w: usize, h: usize) {
        let at = |x: usize, y: usize| luma[y * w + x] as f64;
        for i in 0..self.ink.len() {
            let (left, top) = (i % self.cols * self.cw, i / self.cols * self.ch);
            let (mut xx, mut xy, mut yy, mut n) = (0., 0., 0., 0.);
            for y in top..h.min(top + self.ch) {
                for x in left..w.min(left + self.cw) {
                    let dx = 0.5 * (at((x + 1).min(w - 1), y) - at(x.saturating_sub(1), y));
                    let dy = 0.5 * (at(x, (y + 1).min(h - 1)) - at(x, y.saturating_sub(1)));
                    xx += dx * dx;
                    xy += dx * dy;
                    yy += dy * dy;
                    n += 1.;
                }
            }
            let delta = (xx - yy).hypot(2. * xy);
            let major = (xx + yy + delta) / 2.;
            let scale = (self.cw + self.ch) as f64 / 2.;
            let strength = (2.2 * (major * scale / n).sqrt()).min(1.);
            let coherence = if xx + yy > 1e-12 {
                delta / (xx + yy)
            } else {
                0.
            };
            let angle = (0.5 * (2. * xy).atan2(xx - yy) + PI / 2.).rem_euclid(PI);
            self.edges
                .push([angle as f32, strength as f32, coherence as f32]);
        }
    }
    fn sample(&mut self, p: &Params, f: &Field, t: &Tones, light: bool) {
        let (w, h) = (t.grid.w, t.grid.h);
        let (bx, by) = match self.a {
            Braille => (2, 4),
            Teletext => (2, self.s.glyph_grid.round() as usize + 1),
            Structure | Petscii => (self.cw.min(8), self.ch.min(8)),
            _ => (1, 1),
        };
        if bx * by > 1 {
            self.bins.resize(bx * by * self.ink.len(), 0.);
        }
        let mut luma = matches!(self.a, EdgeAscii | Maze | Truchet).then(|| vec![0f32; w * h]);
        let wobble = temporal::Wobble::new(p, t.grid);
        for i in 0..self.ink.len() {
            let (left, top) = (i % self.cols * self.cw, i / self.cols * self.ch);
            let mut sum = [0.; 64];
            let mut weights = [0.; 64];
            for y in top..h.min(top + self.ch) {
                for x in left..w.min(left + self.cw) {
                    let opacity = t.opacity(f.adj, x, y);
                    if opacity <= 0. {
                        continue;
                    }
                    let v = t.sample(f.adj, t.grid.centre(x, y));
                    let tone = if p.mode == Mode::Tonal {
                        ink_tone(v[3], p)
                    } else {
                        lum(v[0], v[1], v[2])
                    };
                    let noise = if p.noise > 0. {
                        (grain(f, x, y) - 0.5) * p.noise * 2.
                    } else {
                        0.
                    };
                    let value =
                        (tone + noise + wobble.as_ref().map_or(0., |a| a.at(x, y) * 128.)) / 255.;
                    let value = value as f32;
                    if let Some(l) = &mut luma {
                        l[y * w + x] = value;
                    }
                    let bin = (y - top) * by / self.ch * bx + (x - left) * bx / self.cw;
                    sum[bin] += value as f64 * opacity;
                    weights[bin] += opacity;
                }
            }
            let ink = |v: f64| {
                if light {
                    v.clamp(0., 1.)
                } else {
                    1. - v.clamp(0., 1.)
                }
            };
            let total = weights.iter().sum::<f64>();
            if total > 0. {
                self.ink[i] = ink(sum.iter().sum::<f64>() / total) as f32;
            }
            if bx * by > 1 {
                for k in 0..bx * by {
                    self.bins[i * bx * by + k] = if weights[k] > 0. {
                        ink(sum[k] / weights[k]) as f32
                    } else {
                        self.ink[i]
                    };
                }
            }
        }
        if let Some(l) = luma {
            self.directions(&l, w, h);
        }
    }

    fn characters(&self, p: &Params) -> (Vec<Stamp>, Vec<usize>) {
        let mut stamps = masks::ramp(self, p);
        let mut selected = vec![0; self.ink.len()];
        let n = stamps.len();
        if self.a == MatrixRain {
            for (i, id) in selected.iter_mut().enumerate() {
                let (x, y) = self.xy(i);
                let rand = |y, l| random(x, y, self.seed(), l);
                let length = self.s.glyph_trail;
                let period = (length * (1.15 + 0.7 * rand(0, 3))).round() as i32 + 1;
                let offset = (rand(1, 4) * period as f64) as i32 - y;
                let age = offset.rem_euclid(period) as f64;
                let rain = self.s.glyph_rain / 100.;
                let strength = 1. - rain + rain * (1. - age / length).max(0.).sqrt();
                let threshold = 0.5
                    + (0.96 * rand(offset.div_euclid(period), 7) - 0.48) * self.s.glyph_dither
                        / 100.;
                *id = if self.ink[i] as f64 * strength < threshold {
                    n
                } else {
                    (rand(y, 5) * (n / 2) as f64) as usize
                        + if age == 0. && rain > 0. { n / 2 } else { 0 }
                };
            }
            stamps.push(Stamp::new(self, |_, _| false));
            return (stamps, selected);
        }
        if self.a == EdgeAscii {
            stamps.extend("-\\|/".chars().map(|c| letter(self, c, 1., false).unwrap()));
        }
        let lo = stamps[0].ink;
        let span = stamps[n - 1].ink - lo;
        diffuse(self.cols, self.rows, self.s.glyph_dither, |i, err| {
            if self.a == EdgeAscii {
                let (angle, strength) = self.edge(i);
                if strength >= 1. - 0.0092 * self.s.glyph_edges {
                    selected[i] = n + (angle * 4. / PI).round() as usize % 4;
                    return 0.;
                }
            }
            let value =
                ((lo + span * self.ink[i] as f64 * self.s.glyph_fill / 100.) as f32) as f64 + err;
            let mut best = nearest(&stamps[..n], value);
            if matches!(self.a, Structure | Petscii) {
                let detail = self.s.glyph_detail / 100.;
                let count = self.mw.min(8) * self.mh.min(8);
                let bins = if count == 1 {
                    &self.ink[i..i + 1]
                } else {
                    &self.bins[i * count..(i + 1) * count]
                };
                best = structure_match(
                    stamps.as_slice(),
                    bins,
                    self.mw.min(8),
                    value,
                    err / span.max(0.001),
                    detail,
                );
            }
            selected[i] = best;
            value - stamps[best].ink
        });
        (stamps, selected)
    }

    fn typography(&self, p: &Params) -> (Vec<Stamp>, Vec<usize>) {
        let mut stamps = vec![];
        let mut selected = vec![0; self.ink.len()];
        let mut cache = HashMap::new();
        let mut sequence = vec![];
        for ch in p.glyph_text.chars().take(256) {
            if let Some(&id) = cache.get(&ch) {
                sequence.push(id);
                continue;
            }
            if letter(self, ch, 1., false).is_none() {
                continue;
            }
            let start = stamps.len();
            cache.insert(ch, start);
            sequence.push(start);
            stamps.push(Stamp::new(self, |_, _| false));
            for k in 1..=14 {
                stamps.push(letter(self, ch, k as f64 / 14., false).unwrap());
            }
            stamps[start..].sort_by(|a, b| a.ink.total_cmp(&b.ink));
        }
        if sequence.is_empty() {
            stamps.push(Stamp::new(self, |_, _| false));
            return (stamps, selected);
        }
        diffuse(self.cols, self.rows, self.s.glyph_dither, |i, err| {
            let start = sequence[i % sequence.len()];
            let max = stamps[start + 14].ink;
            if max == 0. {
                selected[i] = start;
                return 0.;
            }
            let v = (self.ink[i] as f64 * max) as f32 as f64 + err;
            selected[i] = start + nearest(&stamps[start..start + 15], v);
            v - stamps[selected[i]].ink
        });
        (stamps, selected)
    }
}

pub(super) fn render(p: &Params, sys: &System, f: &Field, t: &Tones, dark: bool) -> Vec<u32> {
    let (w, h) = (t.grid.w, t.grid.h);
    let s = &p.shape;
    let a = p.algorithm;
    let natural = match a {
        Braille => 0.5,
        Teletext => 2. / (1. + s.glyph_grid.round()),
        _ if s.glyph_font.round() == 6. => 0.5,
        _ => 1.,
    };
    let ch = (f.period / f.step).round().clamp(2., 8192.) as usize;
    let cw = (ch as f64 * natural * s.glyph_aspect / 100.)
        .round()
        .max(1.) as usize;
    let (cols, rows) = (w.div_ceil(cw), h.div_ceil(ch));
    let mut g = Cells {
        a,
        s,
        cw,
        ch,
        cols,
        rows,
        mw: cw.min(128),
        mh: ch.min(128),
        ink: vec![0.; cols * rows],
        bins: vec![],
        edges: vec![],
    };
    let light = (p.mode == Mode::Tonal && !dark) ^ (s.glyph_negative >= 0.5);
    g.sample(p, f, t, light);
    if a == Typewriter {
        return tiles::typewriter(&g, w, h)
            .into_iter()
            .enumerate()
            .map(|(i, bit)| {
                if t.opacity(f.adj, i % w, i / w) <= 0. {
                    0
                } else {
                    binary_mark(sys, light == (bit != 0))
                }
            })
            .collect();
    }
    let (stamps, ids) = match a {
        Braille | Teletext | Maze | Truchet | Topographic | GlyphCircuit => tiles::build(&g),
        TypeHalftone => g.typography(p),

        _ => g.characters(p),
    };
    let colours = [binary_mark(sys, !light), binary_mark(sys, light)];
    let mut out = vec![0; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, px) in row.iter_mut().enumerate() {
            if t.opacity(f.adj, x, y) <= 0. {
                continue;
            }
            let id = ids[y / ch * cols + x / cw];
            let bit = stamps[id].bits[(y % ch * g.mh / ch) * g.mw + x % cw * g.mw / cw];
            *px = colours[bit as usize];
        }
    });
    out
}

fn structure_match(
    stamps: &[Stamp],
    bins: &[f32],
    width: usize,
    value: f64,
    error: f64,
    detail: f64,
) -> usize {
    let mut target = [0f32; 64];
    for (v, b) in target.iter_mut().zip(bins) {
        *v = (*b as f64 + error) as f32;
    }
    let (coarse, counts) = pool(&target[..bins.len()], width);
    let weight = detail / bins.len() as f64;
    let mut best = nearest(stamps, value);
    let mut j = best;
    let (mut left, mut right) = (best, best + 1);
    let mut loss = f64::INFINITY;
    loop {
        let stamp = &stamps[j];
        let diff = value - stamp.ink;
        let base = (1. - detail) * diff * diff;
        let mut cost = base;
        for k in 0..counts.len() {
            if cost >= loss || counts[k] == 0. {
                break;
            }
            let delta = coarse[k] as f64 - stamp.coarse[k] as f64;
            cost += counts[k] as f64 * weight * delta * delta;
        }
        if cost < loss {
            cost = base;
            for (&v, &b) in target[..bins.len()].iter().zip(&stamp.bins) {
                if cost >= loss {
                    break;
                }
                let delta = v as f64 - b as f64;
                cost += weight * delta * delta;
            }
        }
        if cost < loss || (cost == loss && j < best) {
            best = j;
            loss = cost;
        }
        let lower = if left > 0 {
            value - stamps[left - 1].ink
        } else {
            f64::INFINITY
        };
        let upper = stamps.get(right).map_or(f64::INFINITY, |s| s.ink - value);
        let d = lower.min(upper);
        if !d.is_finite() || (1. - detail) * d * d > loss {
            break;
        }
        if lower <= upper {
            left -= 1;
            j = left;
        } else {
            j = right;
            right += 1;
        }
    }
    best
}

fn pool(bins: &[f32], width: usize) -> ([f32; 16], [f32; 16]) {
    let mut sums = [0f32; 16];
    let mut counts = [0f32; 16];
    for (i, &v) in bins.iter().enumerate() {
        let k = i / width / 2 * width.div_ceil(2) + i % width / 2;
        sums[k] += v;
        counts[k] += 1.;
    }
    for (v, n) in sums.iter_mut().zip(counts) {
        *v /= n.max(1.);
    }
    (sums, counts)
}
