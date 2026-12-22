use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffectKind {
    Glow,
    Chromatic,
    Crt,
    Blur,
    Sharpen,
    Median,
    Noise,
    Sort,
    Slices,
    Split,
    Blocks,
}

pub struct Control {
    pub label: &'static str,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub suffix: &'static str,
    pub hint: &'static str,
}

const fn control(
    label: &'static str,
    min: f64,
    max: f64,
    default: f64,
    suffix: &'static str,
    hint: &'static str,
) -> Option<Control> {
    Some(Control {
        label,
        min,
        max,
        default,
        suffix,
        hint,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Field {
    Amount,
    Size,
    Spread,
    Angle,
}

impl Field {
    pub const ALL: [Field; 4] = [Field::Amount, Field::Size, Field::Spread, Field::Angle];
}

impl EffectKind {
    pub const ALL: [EffectKind; 11] = [
        EffectKind::Glow,
        EffectKind::Chromatic,
        EffectKind::Crt,
        EffectKind::Blur,
        EffectKind::Sharpen,
        EffectKind::Median,
        EffectKind::Noise,
        EffectKind::Sort,
        EffectKind::Slices,
        EffectKind::Split,
        EffectKind::Blocks,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Glow => "Glow",
            Self::Chromatic => "Chromatic aberration",
            Self::Crt => "CRT lines",
            Self::Blur => "Blur",
            Self::Sharpen => "Sharpen",
            Self::Median => "Median",
            Self::Noise => "Gaussian noise",
            Self::Sort => "Pixel sort",
            Self::Slices => "Slice shift",
            Self::Split => "Channel shift",
            Self::Blocks => "Block glitch",
        }
    }

    pub fn is_glitch(self) -> bool {
        matches!(self, Self::Sort | Self::Slices | Self::Split | Self::Blocks)
    }

    pub fn has_direction(self) -> bool {
        matches!(self, Self::Sort | Self::Slices | Self::Split)
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Glow => {
                "Light colours bleed into their surroundings, like a screen or a lit print"
            }
            Self::Chromatic => "Red and blue drift apart along an angle, like a cheap lens",
            Self::Crt => "Dark lines across the picture, like a tube screen",
            Self::Blur => {
                "Softens the picture. Before dithering it calms detail; after it melts the dots"
            }
            Self::Median => {
                "Remove isolated specks while keeping edges sharp. Try it before dithering"
            }
            Self::Noise => "Add fine monochrome grain. The pattern stays fixed across frames",
            Self::Sharpen => {
                "Crisper edges. Before dithering it sets how much detail the dots keep"
            }
            Self::Sort => {
                "Runs of pixels within a tone range are sorted from dark to light. Keeps the inks"
            }
            Self::Slices => "Bands of the picture slide sideways and wrap around. Keeps the inks",
            Self::Split => "One colour channel of a band slides on its own, a digital tear",
            Self::Blocks => {
                "Square blocks repeat their neighbour or flatten into one colour, like broken compression"
            }
        }
    }

    pub fn controls(self) -> [Option<Control>; 4] {
        match self {
            Self::Glow => [
                control("Strength", 0., 100., 50., "%", "How bright the glow gets"),
                control("Radius", 0.5, 40., 6., "", "How far light spreads"),
                control("Threshold", 0., 95., 55., "%", "Only tones above this glow"),
                None,
            ],
            Self::Chromatic => [
                control(
                    "Strength",
                    0.,
                    100.,
                    100.,
                    "%",
                    "Mix with the unshifted picture",
                ),
                control("Offset", 0., 25., 2., "", "How far red and blue move"),
                None,
                control("Angle", 0., 360., 0., "°", "Which way they move"),
            ],
            Self::Crt => [
                control("Darkness", 0., 100., 45., "%", "How dark the lines are"),
                control(
                    "Spacing",
                    0.5,
                    25.,
                    2.,
                    "",
                    "Distance from one line to the next",
                ),
                control(
                    "Softness",
                    0.,
                    100.,
                    30.,
                    "%",
                    "Hard bars at 0, soft waves at 100",
                ),
                None,
            ],
            Self::Blur => [
                control(
                    "Strength",
                    0.,
                    100.,
                    100.,
                    "%",
                    "Mix with the sharp picture",
                ),
                control("Radius", 0.25, 40., 2., "", "How far it smears"),
                None,
                None,
            ],
            Self::Median => [
                control(
                    "Strength",
                    0.,
                    100.,
                    100.,
                    "%",
                    "Blend in the median of a 3 × 3 neighbourhood",
                ),
                None,
                None,
                None,
            ],
            Self::Noise => [
                control(
                    "Strength",
                    0.,
                    100.,
                    5.,
                    "%",
                    "Standard deviation as a percentage of the full tonal range",
                ),
                None,
                None,
                None,
            ],
            Self::Sharpen => [
                control("Strength", 0., 300., 80., "%", "How much edges are lifted"),
                control("Radius", 0.25, 20., 1., "", "Size of the detail it lifts"),
                control(
                    "Threshold",
                    0.,
                    100.,
                    0.,
                    "%",
                    "Ignore small differences to avoid sharpening noise",
                ),
                None,
            ],
            Self::Sort => [
                control(
                    "Range",
                    0.,
                    100.,
                    40.,
                    "%",
                    "How wide a tone range is sorted",
                ),
                control(
                    "Run length",
                    1.,
                    100.,
                    30.,
                    "%",
                    "Longest sorted run, as a share of the line",
                ),
                control(
                    "Tone",
                    0.,
                    100.,
                    55.,
                    "%",
                    "Middle of the sorted range, dark to light",
                ),
                None,
            ],
            Self::Slices => [
                control(
                    "Offset",
                    0.,
                    100.,
                    12.,
                    "%",
                    "Furthest a band moves, as a share of the width",
                ),
                control("Band height", 0.5, 60., 8., "", "Typical height of a band"),
                control("Chance", 0., 100., 35., "%", "Share of bands that move"),
                None,
            ],
            Self::Split => [
                control(
                    "Offset",
                    0.,
                    100.,
                    6.,
                    "%",
                    "Furthest a channel moves, as a share of the width",
                ),
                control("Band height", 0.5, 60., 10., "", "Typical height of a band"),
                control("Chance", 0., 100., 30., "%", "Share of bands that tear"),
                None,
            ],
            Self::Blocks => [
                control("Chance", 0., 100., 18., "%", "Share of blocks that break"),
                control("Block size", 1., 60., 16., "", "Width of one block"),
                control(
                    "Repeat",
                    0.,
                    100.,
                    60.,
                    "%",
                    "Repeat a neighbour at 100, flatten at 0",
                ),
                None,
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Effect {
    pub kind: EffectKind,
    pub on: bool,
    pub before: bool,
    pub amount: f64,
    pub size: f64,
    pub spread: f64,
    pub angle: f64,
    pub vertical: bool,
    pub seed: u32,
    pub id: u32,
}

impl Default for Effect {
    fn default() -> Self {
        Self::new(EffectKind::Glow)
    }
}

impl Effect {
    pub fn new(kind: EffectKind) -> Self {
        let c = kind.controls();
        let v = |i: usize| c[i].as_ref().map_or(0., |c| c.default);
        Self {
            kind,
            on: true,
            before: false,
            amount: v(0),
            size: v(1),
            spread: v(2),
            angle: v(3),
            vertical: false,
            seed: 1,
            id: 0,
        }
    }

    pub fn get(&self, f: Field) -> f64 {
        match f {
            Field::Amount => self.amount,
            Field::Size => self.size,
            Field::Spread => self.spread,
            Field::Angle => self.angle,
        }
    }

    pub fn get_mut(&mut self, f: Field) -> &mut f64 {
        match f {
            Field::Amount => &mut self.amount,
            Field::Size => &mut self.size,
            Field::Spread => &mut self.spread,
            Field::Angle => &mut self.angle,
        }
    }

    pub(crate) fn sanitise(&mut self) {
        let controls = self.kind.controls();
        for (f, c) in Field::ALL.into_iter().zip(controls) {
            let v = self.get_mut(f);
            *v = match c {
                Some(c) if v.is_finite() => v.clamp(c.min, c.max),
                Some(c) => c.default,
                None => 0.,
            };
        }
    }

    pub fn active(&self) -> bool {
        self.on && self.amount > 0.
    }
}

pub(super) struct Layer<'a> {
    pub(super) w: usize,
    pub(super) h: usize,
    pub(super) planes: Vec<&'a mut [f32]>,
}

pub(super) fn apply(effects: &[Effect], before: bool, layer: &mut Layer) {
    let long = layer.w.max(layer.h) as f64;
    let scale = long / BASE_SIDE as f64;
    for e in effects.iter().filter(|e| e.before == before && e.active()) {
        let mut e = *e;
        e.sanitise();
        run(&e, scale, layer);
    }
}

pub(super) fn apply_packed(
    effects: &[Effect],
    px: &mut [u32],
    w: usize,
    h: usize,
    planes: &mut [Vec<f32>; 4],
) {
    if !effects.iter().any(|e| !e.before && e.active()) || w == 0 || h == 0 {
        return;
    }
    for (k, plane) in planes.iter_mut().enumerate() {
        plane.clear();
        plane.extend(px.iter().map(|v| (v >> (8 * k) & 0xff) as f32));
    }
    {
        let [r, g, b, a] = &mut *planes;
        let mut layer = Layer {
            w,
            h,
            planes: vec![r, g, b, a],
        };
        apply(effects, false, &mut layer);
    }
    let [r, g, b, a] = &planes;
    px.par_iter_mut().enumerate().for_each(|(i, v)| {
        let q = |x: f32| x.round().clamp(0., 255.) as u32;
        let alpha = q(a[i]);
        *v = if alpha == 0 {
            0
        } else {
            q(r[i]) | q(g[i]) << 8 | q(b[i]) << 16 | alpha << 24
        };
    });
}

fn run(e: &Effect, scale: f64, l: &mut Layer) {
    let amount = e.amount / 100.;
    let px = |v: f64, min: f64| (v * scale).max(min);
    match e.kind {
        EffectKind::Median => median(l, amount as f32),
        EffectKind::Noise => {
            let [r, g, b, ..] = &mut l.planes[..] else {
                unreachable!()
            };
            r.par_iter_mut()
                .zip(g.par_iter_mut())
                .zip(b.par_iter_mut())
                .enumerate()
                .for_each(|(i, ((r, g), b))| {
                    let (x, y) = (i % l.w, i / l.w);
                    let radius = (-2. * (1. - rnd(e.seed, x, y)).ln()).sqrt();
                    let angle = std::f64::consts::TAU * rnd(e.seed ^ 0xa511e9b3, x, y);
                    let delta = (radius * angle.cos() * amount * 255.) as f32;
                    for v in [r, g, b] {
                        *v = (*v + delta).clamp(0., 255.);
                    }
                });
        }
        EffectKind::Blur | EffectKind::Sharpen => {
            let r = px(e.size, 0.25);
            let (rgb, other) = l.planes.split_at_mut(3);
            let alpha = other
                .first()
                .map(|a| &a[..])
                .filter(|a| a.iter().any(|v| *v != a[0]));
            let weights = alpha.map(|a| blur_plane(a, l.w, l.h, r));
            for plane in rgb {
                let soft = match (alpha, &weights) {
                    (Some(a), Some(weights)) => {
                        let premultiplied: Vec<_> =
                            plane.iter().zip(a).map(|(v, k)| v * k).collect();
                        let mut blurred = blur_plane(&premultiplied, l.w, l.h, r);
                        super::filters::unpremultiply(&mut blurred, weights);
                        blurred
                    }
                    _ => blur_plane(plane, l.w, l.h, r),
                };
                if e.kind == EffectKind::Blur {
                    mix(plane, &soft, amount as f32);
                } else {
                    let threshold = (e.spread * 255. / 100.) as f32;
                    plane.par_iter_mut().zip(&soft).for_each(|(v, s)| {
                        let detail = *v - s;
                        if detail.abs() >= threshold {
                            *v = (*v + detail * amount as f32).clamp(0., 255.);
                        }
                    });
                }
            }
        }
        EffectKind::Glow => {
            let threshold = (e.spread / 100. * 255.) as f32;
            let span = (255. - threshold).max(1.);
            let (w, h) = (l.w, l.h);
            let light: Vec<f32> = (0..w * h)
                .into_par_iter()
                .map(|i| {
                    let y = lum(
                        f64::from(l.planes[0][i]),
                        f64::from(l.planes[1][i]),
                        f64::from(l.planes[2][i]),
                    ) as f32;
                    let opacity = l
                        .planes
                        .get(3)
                        .map_or(1., |a| if e.before { a[i] } else { a[i] / 255. });
                    ((y - threshold) / span).clamp(0., 1.) * opacity
                })
                .collect();
            let r = px(e.size, 0.5);
            let k = (amount * 1.6) as f32;
            for plane in l.planes.iter_mut().take(3) {
                let lit: Vec<f32> = plane.iter().zip(&light).map(|(v, m)| v * m).collect();
                let halo = blur_plane(&lit, w, h, r);
                plane.par_iter_mut().zip(&halo).for_each(|(v, g)| {
                    let g = (g * k / 255.).min(1.);
                    *v = 255. - (255. - *v) * (1. - g);
                });
            }
        }
        EffectKind::Chromatic => {
            let d = e.size * scale;
            let (dx, dy) = (
                (e.angle.to_radians().cos() * d).round() as isize,
                (e.angle.to_radians().sin() * d).round() as isize,
            );
            if (dx, dy) == (0, 0) {
                return;
            }
            for (c, sign) in [(0, -1), (2, 1)] {
                let shifted = shift(l.planes[c], l.w, l.h, sign * dx, sign * dy);
                mix(l.planes[c], &shifted, amount as f32);
            }
        }
        EffectKind::Crt => {
            let period = px(e.size * 2., 2.);
            let soft = (e.spread / 100.) as f32;
            let dark = amount as f32;
            let w = l.w;
            for plane in l.planes.iter_mut().take(3) {
                plane.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
                    let phase = ((y as f64 + 0.5) / period).fract() as f32;
                    let hard = if phase >= 0.5 { 1. } else { 0. };
                    let wave = 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos();
                    let k = 1. - dark * (hard + (wave - hard) * soft);
                    for v in row {
                        *v *= k;
                    }
                });
            }
        }
        EffectKind::Sort => sort(e, l),
        EffectKind::Slices | EffectKind::Split => slices(e, scale, l),
        EffectKind::Blocks => blocks(e, scale, l),
    }
}

fn median(l: &mut Layer, strength: f32) {
    let (w, h) = (l.w, l.h);
    let (rgb, other) = l.planes.split_at_mut(3);
    let alpha = other.first();
    for plane in rgb {
        let src = plane.to_vec();
        plane.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for (x, v) in row.iter_mut().enumerate() {
                let mut samples = [0f32; 9];
                let mut n = 0;
                for yy in [y.saturating_sub(1), y, (y + 1).min(h - 1)] {
                    for xx in [x.saturating_sub(1), x, (x + 1).min(w - 1)] {
                        let i = yy * w + xx;
                        if alpha.is_none_or(|a| a[i] > 0.) {
                            samples[n] = src[i];
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    samples[..n].sort_unstable_by(f32::total_cmp);
                    let mid = (samples[(n - 1) / 2] + samples[n / 2]) * 0.5;
                    *v += (mid - *v) * strength;
                }
            }
        });
    }
}

fn rnd(seed: u32, a: usize, b: usize) -> f64 {
    hash(
        a as i64 + i64::from(seed) * 7919,
        b as i64 - i64::from(seed) * 104_729,
    )
}

fn mix(v: &mut [f32], to: &[f32], k: f32) {
    v.par_iter_mut()
        .zip(to)
        .for_each(|(v, t)| *v += (t - *v) * k);
}

fn shift(p: &[f32], w: usize, h: usize, dx: isize, dy: isize) -> Vec<f32> {
    let clamp = |v: isize, n: usize| v.clamp(0, n as isize - 1) as usize;
    (0..w * h)
        .into_par_iter()
        .map(|i| {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            p[clamp(y - dy, h) * w + clamp(x - dx, w)]
        })
        .collect()
}

fn blur_plane(p: &[f32], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    let r = ((((12. * sigma * sigma / 3.) + 1.).sqrt() - 1.) / 2.)
        .round()
        .max(0.) as usize;
    let mut a = p.to_vec();
    if r == 0 {
        let k = ((sigma * sigma) / 2.).min(1. / 3.) as f32;
        let tap = |src: &[f32], i: usize, step: usize, at: usize, n: usize| {
            let prev = if at > 0 { src[i - step] } else { src[i] };
            let next = if at + 1 < n { src[i + step] } else { src[i] };
            src[i] * (1. - 2. * k) + (prev + next) * k
        };
        let b: Vec<f32> = (0..w * h).map(|i| tap(&a, i, 1, i % w, w)).collect();
        a = (0..w * h).map(|i| tap(&b, i, w, i / w, h)).collect();
        return a;
    }
    let mut b = vec![0f32; w * h];
    for _ in 0..3 {
        boxes(&a, &mut b, w, h, r, true);
        boxes(&b, &mut a, w, h, r, false);
    }
    a
}

fn boxes(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize, rows: bool) {
    let (n, lines) = if rows { (w, h) } else { (h, w) };
    let at = move |line: usize, i: usize| if rows { line * w + i } else { i * w + line };
    let out: Vec<(usize, Vec<f32>)> = (0..lines)
        .into_par_iter()
        .map(|line| {
            let get = |i: isize| src[at(line, i.clamp(0, n as isize - 1) as usize)];
            let width = (2 * r + 1) as f32;
            let mut sum: f32 = (-(r as isize)..=r as isize).map(get).sum();
            let mut row = Vec::with_capacity(n);
            for i in 0..n as isize {
                row.push(sum / width);
                sum += get(i + r as isize + 1) - get(i - r as isize);
            }
            (line, row)
        })
        .collect();
    for (line, row) in out {
        for (i, v) in row.into_iter().enumerate() {
            dst[at(line, i)] = v;
        }
    }
}

fn line(l: &Layer, vertical: bool, n: usize) -> Vec<usize> {
    if vertical {
        (0..l.h).map(|y| y * l.w + n).collect()
    } else {
        (0..l.w).map(|x| n * l.w + x).collect()
    }
}

fn permute(l: &mut Layer, from: &[usize]) {
    for plane in l.planes.iter_mut() {
        let old = plane.to_vec();
        plane
            .par_iter_mut()
            .zip(from)
            .for_each(|(v, &j)| *v = old[j]);
    }
}

fn sort(e: &Effect, l: &mut Layer) {
    let centre = e.spread / 100. * 255.;
    let half = e.amount / 100. * 255. / 2.;
    let (lo, hi) = (centre - half, centre + half);
    let lines = if e.vertical { l.w } else { l.h };
    let length = if e.vertical { l.h } else { l.w };
    let longest = ((e.size / 100. * length as f64).round() as usize).max(2);
    let tone: Vec<f64> = (0..l.w * l.h)
        .map(|i| {
            lum(
                f64::from(l.planes[0][i]),
                f64::from(l.planes[1][i]),
                f64::from(l.planes[2][i]),
            )
        })
        .collect();
    let mut from: Vec<usize> = (0..l.w * l.h).collect();
    for n in 0..lines {
        let idx = line(l, e.vertical, n);
        let mut start = 0;
        while start < idx.len() {
            if !(lo..=hi).contains(&tone[idx[start]]) {
                start += 1;
                continue;
            }
            let mut end = start;
            while end < idx.len() && end - start < longest && (lo..=hi).contains(&tone[idx[end]]) {
                end += 1;
            }
            let mut run: Vec<usize> = idx[start..end].to_vec();
            run.sort_by(|a, b| tone[*a].total_cmp(&tone[*b]));
            for (k, &src) in run.iter().enumerate() {
                from[idx[start + k]] = src;
            }
            start = end;
        }
    }
    permute(l, &from);
}

fn slices(e: &Effect, scale: f64, l: &mut Layer) {
    let split = e.kind == EffectKind::Split;
    let (lines, length) = if e.vertical { (l.w, l.h) } else { (l.h, l.w) };
    let band = (e.size * scale).max(1.);
    let reach = e.amount / 100. * length as f64;
    let chance = e.spread / 100.;
    let mut column = Vec::new();
    let mut n = 0;
    let mut b = 0;
    while n < lines {
        let height = ((band * (0.4 + 1.2 * rnd(e.seed, b, 1))).round() as usize).max(1);
        if rnd(e.seed, b, 2) < chance {
            let offset = ((rnd(e.seed, b, 3) * 2. - 1.) * reach).round() as isize;
            let shift = offset.rem_euclid(length as isize) as usize;
            let channel = (rnd(e.seed, b, 4) * 3.) as usize % 3;
            for (c, plane) in l.planes.iter_mut().enumerate() {
                if shift == 0 || (split && c != channel) {
                    continue;
                }
                for m in n..(n + height).min(lines) {
                    if e.vertical {
                        column.clear();
                        column.extend(plane[m..].iter().step_by(l.w).copied());
                        column.rotate_right(shift);
                        for (v, &new) in plane[m..].iter_mut().step_by(l.w).zip(&column) {
                            *v = new;
                        }
                    } else {
                        plane[m * l.w..(m + 1) * l.w].rotate_right(shift);
                    }
                }
            }
        }
        n += height;
        b += 1;
    }
}

fn blocks(e: &Effect, scale: f64, l: &mut Layer) {
    let size = ((e.size * scale).round() as usize).max(2);
    let (cols, rows) = (l.w.div_ceil(size), l.h.div_ceil(size));
    let chance = e.amount / 100.;
    let repeat = e.spread / 100.;
    let (w, h) = (l.w, l.h);
    for by in 0..rows {
        for bx in 0..cols {
            if rnd(e.seed, bx, by * 2 + 11) >= chance {
                continue;
            }
            let cells = || {
                let (x0, y0) = (bx * size, by * size);
                (y0..(y0 + size).min(h))
                    .flat_map(move |y| (x0..(x0 + size).min(w)).map(move |x| (x, y)))
            };
            if rnd(e.seed, bx, by * 2 + 12) < repeat {
                if bx == 0 && by == 0 {
                    continue;
                }
                let (fx, fy) = if bx > 0 { (size, 0) } else { (0, size) };
                for plane in l.planes.iter_mut() {
                    for (x, y) in cells() {
                        let (sx, sy) = (x.saturating_sub(fx), y.saturating_sub(fy));
                        plane[y * w + x] = plane[sy * w + sx];
                    }
                }
            } else {
                let (rgb, other) = l.planes.split_at_mut(3);
                for plane in rgb {
                    let (mut sum, mut weight) = (0f32, 0f32);
                    for (x, y) in cells() {
                        let i = y * w + x;
                        let a = other.first().map_or(1., |alpha| alpha[i]);
                        sum += plane[i] * a;
                        weight += a;
                    }
                    let mean = if weight > 0. { sum / weight } else { 0. };
                    for (x, y) in cells() {
                        plane[y * w + x] = mean;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(effect: Effect, w: usize, src: &[f32], alpha: &mut [f32]) -> [Vec<f32>; 3] {
        let mut rgb = [src.to_vec(), src.to_vec(), src.to_vec()];
        let [r, g, b] = &mut rgb;
        run(
            &effect,
            1.,
            &mut Layer {
                w,
                h: src.len() / w,
                planes: vec![r, g, b, alpha],
            },
        );
        rgb
    }

    #[test]
    fn median_removes_isolated_specks_and_ignores_transparent_neighbours() {
        let mut src = [40.; 25];
        for row in src.chunks_mut(5) {
            row[3..].fill(210.);
        }
        let clean = src;
        src[11] = 255.;
        let mut alpha = [255.; 25];
        let effect = Effect::new(EffectKind::Median);
        assert_eq!(render(effect, 5, &src, &mut alpha)[0], clean);
        alpha.fill(0.);
        alpha[11] = 128.;
        let original = alpha;
        assert_eq!(render(effect, 5, &src, &mut alpha)[0][11], 255.);
        assert_eq!(alpha, original);
    }

    #[test]
    fn gaussian_grain_is_neutral_repeatable_and_seeded() {
        let mut effect = Effect::new(EffectKind::Noise);
        let src = vec![128.; 256 * 256];
        let mut alpha = vec![255.; src.len()];
        let [r, g, b] = render(effect, 256, &src, &mut alpha);
        assert_eq!(r, g);
        assert_eq!(r, b);
        assert!(r == render(effect, 256, &src, &mut alpha)[0]);
        effect.seed += 1;
        assert!(r != render(effect, 256, &src, &mut alpha)[0]);
        let mean = r.iter().sum::<f32>() / r.len() as f32;
        let variance = r.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / r.len() as f32;
        assert!((mean - 128.).abs() < 0.3);
        assert!((variance.sqrt() - 12.75).abs() < 0.3);
    }

    #[test]
    fn sharpen_threshold_protects_low_contrast_detail() {
        let mut effect = Effect::new(EffectKind::Sharpen);
        let src = [80., 82., 80., 80., 80., 180., 180.];
        let mut alpha = [255.; 7];
        assert!(render(effect, 7, &src, &mut alpha)[0][1] > 82.);
        effect.spread = 5.;
        let [r, _, _] = render(effect, 7, &src, &mut alpha);
        assert_eq!(r[1], 82.);
        assert!(r[4] < 80. && r[5] > 180.);
    }
}
