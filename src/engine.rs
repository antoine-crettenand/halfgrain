use crate::params::*;
use rayon::prelude::*;
mod beam;
mod composition;
mod detail;
mod diffusion;
pub mod effects;
mod filters;
mod glyph;
mod layers;
mod overprint;
pub(crate) use overprint::screened_grey;
pub use overprint::unscreened_plates;
mod palette;
mod patterns;
mod pipeline;
mod plan;
#[cfg(test)]
mod preview_tests;
pub mod print;
mod screens;
mod transition;
mod variations;
pub(crate) use variations::VariationCache;
pub mod temporal;
mod threshold;
use filters::{blur, encoded, filter_channel, linear, weighted_filter};
use palette::PaletteMatcher;
pub use palette::{ChromaRamp, extract_palette, gamut_map, indexed_pair, oklch};
pub(crate) use palette::{Clusters, mix_oklab};
use patterns::{Field, Kernel, halftone, kernel, matrix};
pub(crate) use plan::MAX_PIXELS;
use std::f64::consts::PI;
use std::sync::Arc;

pub use pipeline::{RenderContext, RenderRequest};
pub use plan::{
    Layout, Quality, dither_grid, dot_spacing, layout, native_available, pixels_hide_pattern,
};
use plan::{RenderPlan, cell_step, period};
use threshold::{Tones, binary_mark, grain};

type Plane = Vec<f32>;

fn lum(r: f64, g: f64, b: f64) -> f64 {
    0.299 * r + 0.587 * g + 0.114 * b
}
pub(crate) fn pack(c: [f64; 3]) -> u32 {
    let b = |v: f64| v.round().clamp(0.0, 255.0) as u32;
    0xff00_0000 | b(c[2]) << 16 | b(c[1]) << 8 | b(c[0])
}
pub fn unpack(p: u32) -> Rgb {
    [p as u8, (p >> 8) as u8, (p >> 16) as u8]
}
fn to_f64(c: Rgb) -> [f64; 3] {
    c.map(f64::from)
}
fn pack_lum(p: u32) -> f64 {
    let [r, g, b] = to_f64(unpack(p));
    lum(r, g, b)
}
fn hash(x: i64, y: i64) -> f64 {
    let h = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263));
    let h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    f64::from(h ^ (h >> 16)) / 4_294_967_296.0
}
fn fract(v: f64) -> f64 {
    v - v.floor()
}

pub struct Source {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) w: usize,
    pub(crate) h: usize,
    pub(crate) rgb: [Plane; 3],
    pub(crate) alpha: Option<Plane>,
}

pub(crate) const BASE_SIDE: usize = 1600;

impl Source {
    pub fn new(width: usize, height: usize, w: usize, h: usize, rgba: &[u8]) -> Self {
        Self::from_bytes::<4>(width, height, w, h, rgba)
    }

    pub(crate) fn from_bytes<const N: usize>(
        width: usize,
        height: usize,
        w: usize,
        h: usize,
        bytes: &[u8],
    ) -> Self {
        assert_eq!(bytes.len(), w * h * N);
        let (pixels, _) = bytes.as_chunks::<N>();
        let plane = |c: usize| {
            let read = |p: &[u8; N]| f32::from(p[c]);
            if pixels.len() < 65536 {
                pixels.iter().map(read).collect::<Plane>()
            } else {
                pixels.par_iter().with_min_len(32768).map(read).collect()
            }
        };
        let alpha = (N == 4 && pixels.iter().any(|p| p[3] != 255))
            .then(|| pixels.iter().map(|p| f32::from(p[3]) / 255.).collect());
        Self {
            width,
            height,
            w,
            h,
            rgb: [plane(0), plane(1), plane(2)],
            alpha,
        }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    pub fn raster_size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    pub fn has_alpha(&self) -> bool {
        self.alpha.is_some()
    }

    #[inline]
    pub fn rgb_at(&self, x: usize, y: usize) -> [f32; 3] {
        assert!(x < self.w && y < self.h);
        self.rgb.each_ref().map(|plane| plane[y * self.w + x])
    }

    #[inline]
    pub fn rgba8(&self, x: usize, y: usize) -> [u8; 4] {
        let [r, g, b] = self.rgb_at(x, y).map(|v| v.round() as u8);
        let a = self
            .alpha
            .as_ref()
            .map_or(255, |a| (a[y * self.w + x] * 255.).round() as u8);
        [r, g, b, a]
    }

    fn unit(&self) -> f64 {
        (self.width.max(self.height) as f64 / BASE_SIDE as f64).max(1.0)
    }
}

#[derive(Clone)]
pub(crate) struct Adjusted {
    w: usize,
    h: usize,
    rgb: [Plane; 3],
    y: Plane,
    alpha: Option<Plane>,
}

impl Adjusted {
    fn sample(&self, p: &[f32], fx: f64, fy: f64) -> f64 {
        sample(p, self.w, self.h, fx, fy, self.alpha.as_deref())
    }
}

fn sample(p: &[f32], w: usize, h: usize, fx: f64, fy: f64, alpha: Option<&[f32]>) -> f64 {
    let axis = |x: f64, n: usize| {
        let v = (x - 0.5).clamp(0., (n - 1) as f64);
        let i = v as usize;
        [(i, 1. - v.fract()), ((i + 1).min(n - 1), v.fract())]
    };
    let (mut sum, mut weight) = (0., 0.);
    for (y, dy) in axis(fy, h) {
        for (x, dx) in axis(fx, w) {
            let i = y * w + x;
            let k = dx * dy * alpha.map_or(1., |a| f64::from(a[i]));
            sum += f64::from(p[i]) * k;
            weight += k;
        }
    }
    if weight > 0. { sum / weight } else { 0. }
}

/// The adjustment stage and its cache compare exactly the same inputs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Adjustments {
    linear_filters: bool,
    black: f64,
    mid: f64,
    white: f64,
    out_low: f64,
    out_high: f64,
    sharpen: f64,
    sharpen_threshold: f64,
    median: f64,
    gaussian: f64,
    grain_seed: usize,
    radius: f64,
    denoise: f64,
    blur: f64,
    invert: bool,
    hue: f64,
    saturation: f64,
    effects: Vec<effects::Effect>,
}

impl Params {
    pub(crate) fn adjustments(&self) -> Adjustments {
        use crate::params::image_controls::{BLUR, HUE, SATURATION};
        Adjustments {
            linear_filters: self.linear_filters,
            black: self.black,
            mid: self.mid,
            white: self.white,
            out_low: self.out_low,
            out_high: self.out_high,
            sharpen: self.sharpen,
            sharpen_threshold: self.sharpen_threshold,
            median: self.median,
            gaussian: self.gaussian,
            grain_seed: self.grain_seed,
            radius: self.radius,
            // Positive noise is added during dithering.
            denoise: (-self.noise).max(0.),
            blur: BLUR.effective(self),
            invert: self.invert,
            hue: HUE.effective(self),
            saturation: SATURATION.effective(self),
            // Timeline tracks can raise a zero amount at a later frame.
            effects: self.effects.iter().filter(|e| e.before).copied().collect(),
        }
    }
}

fn input_levels(black: f64, mid: f64, white: f64) -> impl Fn(f32) -> f64 {
    let span = (white - black).max(1.);
    let gamma = if (black, mid, white) == (0., 128., 255.) {
        1.
    } else {
        0.5f64.ln() / ((mid - black) / span).clamp(0.02, 0.98).ln()
    };
    move |v| {
        let t = ((f64::from(v) - black) / span).clamp(0., 1.);
        if gamma == 1. { t } else { t.powf(gamma) }
    }
}

fn image_transform(p: &Adjustments) -> impl Fn([f32; 3]) -> [f64; 3] {
    let input = input_levels(p.black, p.mid, p.white);
    let level = move |v: f32| {
        let v = p.out_low + input(v) * (p.out_high - p.out_low);
        if p.invert { 255. - v } else { v }
    };

    let colour = colour_transform(p.hue, p.saturation);
    move |rgb| colour(rgb.map(&level))
}

fn colour_transform(hue: f64, saturation: f64) -> impl Fn([f64; 3]) -> [f64; 3] {
    let (sin, cos) = (hue * PI / 180.0).sin_cos();
    let sat = 1.0 + saturation / 100.0;
    move |mut c| {
        if hue != 0. || saturation != 0. {
            let [r, g, b] = c;
            let y = lum(r, g, b);
            let (ci, cq) = (
                0.596 * r - 0.274 * g - 0.322 * b,
                0.211 * r - 0.523 * g + 0.312 * b,
            );
            let (i2, q2) = ((ci * cos - cq * sin) * sat, (ci * sin + cq * cos) * sat);
            c = [
                y + 0.956 * i2 + 0.621 * q2,
                y - 0.272 * i2 - 0.647 * q2,
                y - 1.106 * i2 + 1.703 * q2,
            ];
        }
        c.map(|v| v.clamp(0.0, 255.0))
    }
}

pub(crate) fn adjust(src: &Source, p: &Adjustments) -> Adjusted {
    let (w, h) = (src.w, src.h);
    let rows = (4_000_000 / w).max(1);
    let mut rgb = std::array::from_fn(|k| filter_channel(src, p, k, rows));
    let transform = image_transform(p);
    let transform_pixel = |r: &mut f32, g: &mut f32, b: &mut f32| {
        let c = transform([*r, *g, *b]);
        [*r, *g, *b] = c.map(|v| v as f32);
        c
    };
    let mut alpha = src.alpha.clone();
    let [red, green, blue] = &mut rgb;
    let pixels = red.par_iter_mut().zip(green).zip(blue);
    let filtered =
        p.median > 0. || p.gaussian > 0. || p.effects.iter().any(effects::Effect::active);
    let y = if filtered {
        pixels.for_each(|((r, g), b)| {
            transform_pixel(r, g, b);
        });
        let [r, g, b] = &mut rgb;
        let mut layer = effects::Layer {
            w,
            h,
            planes: vec![r, g, b],
        };
        if let Some(a) = &mut alpha {
            layer.planes.push(a);
        }
        effects::apply_before(p, &mut layer);
        let [r, g, b] = &rgb;
        (0..w * h)
            .into_par_iter()
            .map(|i| lum(f64::from(r[i]), f64::from(g[i]), f64::from(b[i])) as f32)
            .collect()
    } else {
        pixels
            .map(|((r, g), b)| {
                let [r, g, b] = transform_pixel(r, g, b);
                lum(r, g, b) as f32
            })
            .collect()
    };
    Adjusted {
        w,
        h,
        rgb,
        y,
        alpha,
    }
}

fn resample(p: &[f32], w: usize, h: usize, gw: usize, gh: usize, sx: f64, sy: f64) -> Plane {
    if sx == 1.0 && sy == 1.0 && gw == w && gh == h {
        return p.to_vec();
    }
    resample_with((w, h), (gw, gh), (sx, sy), |i| p[i])
}

fn resample_with(
    (w, h): (usize, usize),
    (gw, gh): (usize, usize),
    (sx, sy): (f64, f64),
    sample: impl Fn(usize) -> f32 + Sync,
) -> Plane {
    let spans = |n: usize, count: usize, scale: f64| {
        (0..count)
            .map(|i| {
                let a = (i as f64 * scale).min(n as f64);
                let b = ((i + 1) as f64 * scale).min(n as f64);
                (a, b, a as usize..b.ceil() as usize)
            })
            .collect::<Vec<_>>()
    };
    let xs = spans(w, gw, sx);
    let ys = spans(h, gh, sy);
    let mut out = vec![0.; gw * gh];
    out.par_chunks_mut(gw)
        .zip(ys)
        .for_each(|(row, (top, bottom, yr))| {
            for (v, (left, right, xr)) in row.iter_mut().zip(&xs) {
                let mut sum = 0.;
                for y in yr.clone() {
                    let dy = bottom.min((y + 1) as f64) - top.max(y as f64);
                    for x in xr.clone() {
                        let dx = right.min((x + 1) as f64) - left.max(x as f64);
                        sum += dx * dy * f64::from(sample(y * w + x));
                    }
                }
                *v = (sum / ((right - left) * (bottom - top)).max(f64::EPSILON)) as f32;
            }
        });
    out
}

fn resize(p: &[f32], (w, h): (usize, usize), (gw, gh): (usize, usize)) -> Plane {
    resample(p, w, h, gw, gh, w as f64 / gw as f64, h as f64 / gh as f64)
}

pub(crate) const CMYK_INK: [[f64; 3]; 4] = [
    [0., 160., 220.],
    [228., 20., 120.],
    [255., 228., 20.],
    [28., 26., 30.],
];
pub(crate) const PLATE_NAMES: [&str; 4] = ["cyan", "magenta", "yellow", "black"];

fn ink_tone(v: f64, p: &Params) -> f64 {
    if p.inks != 1 || p.highlights_amount == 50. {
        return v;
    }
    let dark = pack_lum(pack(to_f64(p.background))) <= 127.;
    let coverage = if dark { v } else { 255. - v };
    let density = p.highlights_amount / 50.;
    let mapped = (coverage * density).min(255.);
    if dark { mapped } else { 255. - mapped }
}

fn to_cmyk([r, g, b]: [f64; 3]) -> [f64; 4] {
    let k0 = 255.0 - r.max(g).max(b);
    let k = k0 * (k0 / 255.);
    let d = if k == 255.0 { 1.0 } else { 255.0 - k };
    let ink = |v: f64| ((255.0 - v - k) / d * 255.0).clamp(0.0, 255.0);
    [ink(r), ink(g), ink(b), k]
}

enum System {
    Tonal {
        colours: Vec<u32>,
        nodes: Vec<f64>,
    },
    Rgb {
        nodes: Vec<f64>,
    },
    Cmyk {
        mixes: [u32; 16],
    },
    Palette {
        print: Vec<u32>,
        lut: PaletteMatcher,
        slot_luma: Option<Vec<f64>>,
    },
}

impl System {
    // Resolve overlaps by the first key's brightness, even when two inks print identically.
    fn diffusion_slots(&mut self, p: &Params) -> Option<Vec<u32>> {
        if p.algorithm != Algorithm::GridDiffusion && p.shape.mod_weight <= 0. {
            return None;
        }
        let Self::Palette {
            print, slot_luma, ..
        } = self
        else {
            return None;
        };
        let reference = p.recolour_reference.as_ref()?;
        let inks = p.palette.as_ref()?;
        if reference.len() != inks.len() {
            return None;
        }
        let all_off = inks.iter().all(|s| s.off);
        let mut luma = vec![0.];
        for (ink, &[r, g, b]) in inks.iter().zip(reference) {
            if all_off || !ink.off {
                luma.push(lum(r.into(), g.into(), b.into()));
            }
        }
        *slot_luma = Some(luma);
        let ids = (1..=print.len() as u32).collect();
        Some(std::mem::replace(print, ids))
    }

    fn lighten(&self, a: u32, b: u32, add: bool) -> u32 {
        match self {
            Self::Tonal { colours, .. } => {
                let index = |v| colours.iter().position(|&c| c == v);
                match (index(a), index(b)) {
                    (Some(i), Some(j)) => {
                        colours[if add {
                            (i + j).min(colours.len() - 1)
                        } else {
                            i.max(j)
                        }]
                    }
                    _ => a,
                }
            }
            Self::Rgb { .. } => {
                let (a, b) = (unpack(a), unpack(b));
                pack(std::array::from_fn(|k| {
                    f64::from(if add {
                        a[k].saturating_add(b[k])
                    } else {
                        a[k].max(b[k])
                    })
                }))
            }
            Self::Palette {
                slot_luma: Some(luma),
                ..
            } => {
                if luma[b as usize] > luma[a as usize] {
                    b
                } else {
                    a
                }
            }
            Self::Palette { .. } => {
                if pack_lum(b) > pack_lum(a) {
                    b
                } else {
                    a
                }
            }
            Self::Cmyk { .. } => a & b,
        }
    }

    fn nodes(&self) -> &[f64] {
        match self {
            System::Tonal { nodes, .. } | System::Rgb { nodes } => nodes,
            System::Cmyk { .. } => &[0.0, 255.0],
            System::Palette { .. } => &[],
        }
    }
    fn channels(&self) -> usize {
        match self {
            System::Tonal { .. } => 1,
            System::Cmyk { .. } => 4,
            _ => 3,
        }
    }
    fn compose(&self, ix: &[usize; 4]) -> u32 {
        match self {
            System::Tonal { colours, .. } => colours[ix[0]],
            System::Rgb { nodes } => pack([nodes[ix[0]], nodes[ix[1]], nodes[ix[2]]]),
            System::Cmyk { .. } => 16 | (ix[0] | ix[1] << 1 | ix[2] << 2 | ix[3] << 3) as u32,
            System::Palette { print, .. } => print[ix[0]],
        }
    }
}

fn system(adj: &Adjusted, p: &Params, shaped: bool) -> (System, u32, Option<Vec<Swatch>>) {
    match p.mode {
        Mode::Overprint => unreachable!("spot inks are rendered as individual tonal passes"),
        Mode::Tonal => {
            let (sys, paper) = tonal_system(p);
            (sys, paper, None)
        }
        Mode::Rgb => {
            let n = p.levels.clamp(2, 6);
            let nodes = (0..n).map(|i| 255.0 * i as f64 / (n - 1) as f64).collect();
            (System::Rgb { nodes }, pack([0.0; 3]), None)
        }
        Mode::Cmyk => {
            let mixes = std::array::from_fn(|m| overprint(m, p.knockout));
            (System::Cmyk { mixes }, 16, None)
        }
        Mode::Indexed => {
            let swatches = match &p.palette {
                Some(fixed) => fixed.clone(),
                None => Clusters::new(adj).swatches(p),
            };
            let (sys, paper) = palette_system(&swatches, p, shaped);
            (sys, paper, Some(swatches))
        }
    }
}

pub fn light_paper(background: Rgb) -> bool {
    let [r, g, b] = to_f64(background);
    lum(r, g, b) > 127.
}

fn tonal_system(p: &Params) -> (System, u32) {
    let bg = to_f64(p.background);
    let paper = (if p.knockout { 0 } else { pack(bg) }, 1.0);
    let ink = |c: Rgb, w: f64| (pack(to_f64(c)), (w / 50.0).max(0.04));
    let (s, m, h) = (
        ink(p.shadows, p.shadows_amount),
        ink(p.midtones, p.midtones_amount),
        ink(p.highlights, p.highlights_amount),
    );
    let mut list = match p.inks {
        1 => vec![h],
        2 => vec![s, h],
        _ => vec![s, m, h],
    };
    if light_paper(p.background) {
        list.push(paper)
    } else {
        list.insert(0, paper)
    }
    let mut pos = vec![0.0];
    for i in 1..list.len() {
        pos.push(pos[i - 1] + (list[i - 1].1 + list[i].1) / 2.0);
    }
    let top = pos[pos.len() - 1];
    let sys = System::Tonal {
        colours: list.iter().map(|e| e.0).collect(),
        nodes: pos.iter().map(|v| v / top * 255.0).collect(),
    };
    (sys, paper.0)
}

pub(crate) fn black_plate_colours() -> [Rgb; 2] {
    [8, 0].map(|mask| unpack(overprint(mask, false)))
}

fn overprint(mask: usize, knockout: bool) -> u32 {
    if knockout && mask == 0 {
        return 0;
    }
    let mut c = [255.0, 253.0, 248.0];
    for (_, ink) in CMYK_INK
        .iter()
        .enumerate()
        .filter(|(i, _)| mask >> i & 1 == 1)
    {
        c = std::array::from_fn(|j| c[j] * ink[j] / 255.0);
    }
    pack(c)
}

const PAPER_TAG: u32 = 1 << 24;

fn palette_system(swatches: &[Swatch], p: &Params, shaped: bool) -> (System, u32) {
    if p.algorithm.two_colour()
        && let Some(pair) = indexed_pair(swatches, p.ink_pair)
    {
        // A binary pass only needs the two endpoints. Keep the full palette
        // on the frame and give shaped cells the same paper as the pattern.
        let mut colours = pair.map(|i| pack(to_f64(swatches[i].print)));
        let negative = p.algorithm.group() == Group::Glyph && p.shape.glyph_negative >= 0.5;
        let paper = usize::from(!negative);
        if shaped {
            colours[paper] &= !PAPER_TAG;
        }
        let sys = System::Tonal {
            colours: colours.to_vec(),
            nodes: vec![0., 255.],
        };
        return (sys, colours[paper]);
    }
    let all_off = swatches.iter().all(|s| s.off);
    let (match_to, mut print): (Vec<_>, Vec<_>) = swatches
        .iter()
        .filter(|s| all_off || !s.off)
        .map(|s| (to_f64(s.source), pack(to_f64(s.print))))
        .unzip();
    let darkest = match_to
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| lum(a[0], a[1], a[2]).total_cmp(&lum(b[0], b[1], b[2])))
        .map_or(0, |(i, _)| {
            if shaped {
                print[i] &= !PAPER_TAG;
            }
            print[i]
        });
    let sys = System::Palette {
        print,
        lut: PaletteMatcher { colours: match_to },
        slot_luma: None,
    };
    (sys, darkest)
}

struct Rendered {
    px: Vec<u32>,
    w: usize,
    h: usize,
    step: usize,
    fine: bool,
    paper: u32,
    palette: Option<Vec<Swatch>>,
    cmyk: Option<[u32; 16]>,
}

#[derive(Clone, Copy)]
struct Grid {
    w: usize,
    h: usize,
    kx: f64,
    ky: f64,
}

impl Grid {
    fn new(src: &Source, p: &Params, target: (usize, usize), limit: f64) -> (Self, f64) {
        if !p.draws_cells() {
            let (tw, th) = (target.0 as f64, target.1 as f64);
            let f = (limit / (tw * th)).sqrt().min(1.);
            let w = (tw * f).round().max(1.) as usize;
            let h = (th * f).round().max(1.) as usize;
            let (kx, ky) = (
                src.w.min(target.0) as f64 / w as f64,
                src.h.min(target.1) as f64 / h as f64,
            );
            (Self { w, h, kx, ky }, src.width as f64 / w as f64)
        } else {
            let cell = cell_step(src, p);
            (Self::cells(src, cell), cell as f64)
        }
    }
    fn cells(src: &Source, cell: usize) -> Self {
        Self {
            w: src.width.div_ceil(cell),
            h: src.height.div_ceil(cell),
            kx: src.w as f64 / src.width as f64 * cell as f64,
            ky: src.h as f64 / src.height as f64 * cell as f64,
        }
    }
    fn centre(&self, x: usize, y: usize) -> (f64, f64) {
        ((x as f64 + 0.5) * self.kx, (y as f64 + 0.5) * self.ky)
    }
    fn average(&self, adj: &Adjusted, plane: &[f32]) -> Plane {
        resample(plane, adj.w, adj.h, self.w, self.h, self.kx, self.ky)
    }
    fn picture(&self, adj: &Adjusted, mode: Mode) -> Adjusted {
        let alpha = adj.alpha.as_ref().map(|a| self.average(adj, a));
        let channel = |c: &Plane| {
            let (Some(a), Some(averaged)) = (&adj.alpha, &alpha) else {
                return self.average(adj, c);
            };
            let weighted: Plane = c.iter().zip(a).map(|(v, k)| v * k).collect();
            let mut out = self.average(adj, &weighted);
            filters::unpremultiply(&mut out, averaged);
            out
        };
        Adjusted {
            w: self.w,
            h: self.h,
            rgb: if mode == Mode::Tonal {
                Default::default()
            } else {
                adj.rgb.each_ref().map(channel)
            },
            y: channel(&adj.y),
            alpha,
        }
    }
    fn average_colour(&self, adj: &Adjusted, plane: &[f32]) -> Plane {
        weighted_filter(plane, adj.alpha.as_deref(), |q| self.average(adj, q))
    }
}

fn reduce(adj: &Adjusted, target: (usize, usize)) -> Adjusted {
    let (w, h) = (adj.w.min(target.0), adj.h.min(target.1));
    let resize = |v: &[f32]| resize(v, (adj.w, adj.h), (w, h));
    let channel = |v: &[f32]| weighted_filter(v, adj.alpha.as_deref(), resize);
    Adjusted {
        w,
        h,
        rgb: adj.rgb.each_ref().map(|plane| {
            if plane.is_empty() {
                Plane::new()
            } else {
                channel(plane)
            }
        }),
        y: channel(&adj.y),
        alpha: adj.alpha.as_deref().map(resize),
    }
}

fn soft_tone(adj: &Adjusted, p: &Params, width: f64, period: f64) -> Plane {
    let smoothing = if p.algorithm.group() == Group::Modulation {
        p.shape.smoothing / 100.
    } else {
        1.
    };
    let sigma = (adj.w as f64 / width * period * 0.8 * smoothing).max(1.);
    weighted_filter(&adj.y, adj.alpha.as_deref(), |q| {
        blur(q, adj.w, adj.h, sigma)
    })
}

fn plate_angles(p: &Params) -> [f64; 4] {
    let s = &p.shape;
    match p.mode {
        _ if p.algorithm.has_centre() => [0.; 4],
        Mode::Cmyk => [s.angle_c, s.angle_m, s.angle_y, s.angle_k],
        Mode::Rgb => [15., 75., 45., 0.],
        _ => [0.; 4],
    }
}

fn dither(
    src: &Source,
    adj: &Adjusted,
    p: &Params,
    plan: &RenderPlan,
    previous: Option<(&Cells, f64)>,
) -> Rendered {
    let (mut grid, step) = (plan.grid, plan.step);
    let (target, cells) = (plan.export.size, p.draws_cells());
    let (mut sys, paper, palette) = system(adj, p, plan.export.draws_shapes(p));
    let reduced;
    let adj = if !cells && (target.0 < adj.w || target.1 < adj.h) {
        reduced = reduce(adj, target);
        &reduced
    } else {
        adj
    };

    let size = (
        src.width as f64,
        if cells {
            src.height as f64
        } else {
            step * grid.h as f64
        },
    );
    let mut span = size;
    let pixelated;
    let adj = if cells && p.algorithm.is_fine() {
        pixelated = grid.picture(adj, p.mode);
        (grid.kx, grid.ky) = (1., 1.);
        span = (step * grid.w as f64, step * grid.h as f64);
        &pixelated
    } else {
        adj
    };
    let period = period(src, p);
    let soft = p
        .algorithm
        .follows_tone()
        .then(|| soft_tone(adj, p, span.0, period));

    let px = if let Some(k) = kernel(p.algorithm) {
        let colours = sys.diffusion_slots(p);
        let mut px = diffusion::render(adj, p, &sys, k, soft.as_ref(), grid, previous);
        if let Some(colours) = colours {
            for slot in &mut px {
                if *slot != 0 {
                    *slot = colours[*slot as usize - 1];
                }
            }
        }
        px
    } else {
        let screen = halftone(p.algorithm);
        let base = screen.map_or(0.0, |s| s.1);
        let generated = patterns::generated(p.algorithm, p.shape.seed as i64);
        let mut field = Field {
            map: generated
                .as_ref()
                .or(p.screen.as_ref())
                .filter(|m| m.valid()),
            ranks: Vec::new(),
            algo: p.algorithm,
            adj,
            soft: soft.as_ref(),
            matrix: matrix(p.algorithm, matches!(p.mode, Mode::Rgb | Mode::Indexed)),
            screen,
            scale: p.shape.scale(),
            rotation: plate_angles(p)
                .map(|a| patterns::rotation(p.algorithm, base + p.angle + a, &p.shape)),
            step,
            period,
            size: p.size * src.unit(),
            depth: p.depth / 100.0,
            shape: &p.shape,
            cmyk: p.mode == Mode::Cmyk,
            width: size.0,
            height: size.1,
            span,
        };
        let screens = match sys {
            System::Palette { .. } => 1,
            _ => sys.channels(),
        };
        field.calibrate(grid.w, grid.h, screens);
        threshold::render(p, &sys, &field, grid)
    };
    Rendered {
        px,
        w: grid.w,
        h: grid.h,
        step: if cells { step as usize } else { 1 },
        fine: !cells,
        paper,
        palette,
        cmyk: match sys {
            System::Cmyk { mixes } => Some(mixes),
            _ => None,
        },
    }
}

fn process_inks(v: [f64; 3]) -> [f64; 4] {
    to_cmyk(v.map(|v| v.clamp(0., 255.)))
}

#[derive(Clone)]
pub struct RenderedFrame {
    pub cover: (usize, usize),
    pub palette: Option<Vec<Swatch>>,
    pub coverage: Vec<Coverage>,
    pub px: Vec<u32>,
    pub width: usize,
    pub height: usize,
    pub masks: Option<Vec<u8>>,
    pub cmyk: Option<[u32; 16]>,
    spot_inks: usize,
}

impl RenderedFrame {
    pub fn is_overprint(&self) -> bool {
        self.spot_inks > 0
    }

    pub(crate) fn plate_labels(&self) -> &'static [&'static str] {
        if self.is_overprint() {
            &["Ink 1", "Ink 2", "Ink 3", "Ink 4"][..self.spot_inks]
        } else {
            &PLATE_NAMES
        }
    }
}

struct Cells {
    w: usize,
    h: usize,
    px: Vec<u32>,
}

#[derive(Default)]
pub struct Memory {
    trails: Vec<effects::Trail>,
    picture: Option<Arc<Adjusted>>,
    cells: [Option<Cells>; 4],
}

const MOTION_GATE: f32 = 16.0;

impl Memory {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    fn steady(&mut self, adj: Arc<Adjusted>, amount: f64) -> Arc<Adjusted> {
        let Some(last) = self
            .picture
            .as_mut()
            .filter(|last| (last.w, last.h) == (adj.w, adj.h))
        else {
            self.picture = Some(adj.clone());
            self.cells = Default::default();
            return adj;
        };
        let hold = (amount.clamp(0., 1.) * 0.75) as f32;
        let picture = Arc::make_mut(last);
        picture.alpha.clone_from(&adj.alpha);
        let [r, g, b] = &mut picture.rgb;
        let y = &mut picture.y;
        r.par_iter_mut()
            .zip(g.par_iter_mut())
            .zip(b.par_iter_mut())
            .zip(y.par_iter_mut())
            .enumerate()
            .for_each(|(i, (((r, g), b), y))| {
                let now = [adj.rgb[0][i], adj.rgb[1][i], adj.rgb[2][i], adj.y[i]];
                let change = (now[0] - *r)
                    .abs()
                    .max((now[1] - *g).abs())
                    .max((now[2] - *b).abs())
                    .max((now[3] - *y).abs());
                let k = hold * (1. - change / MOTION_GATE).max(0.);
                for (v, n) in [r, g, b, y].into_iter().zip(now) {
                    *v = n + (*v - n) * k;
                }
            });
        last.clone()
    }

    fn previous(&self, index: usize, amount: f64) -> Option<(&Cells, f64)> {
        self.cells[index].as_ref().map(|c| (c, amount))
    }

    fn keep(&mut self, index: usize, r: &Rendered) {
        if r.fine {
            self.cells[index] = None;
            return;
        }
        let cells = self.cells[index].get_or_insert_with(|| Cells {
            w: r.w,
            h: r.h,
            px: Vec::new(),
        });
        cells.w = r.w;
        cells.h = r.h;
        cells.px.clone_from(&r.px);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coverage {
    pub ink: Rgb,
    pub share: f64,
    pub plate: Option<&'static str>,
}

// Most prints need only a few counters. RGB Line warp and Beam modulation
// can preserve thousands of distinct colours, even within a single chunk.
enum InkCounts {
    Few(Vec<(u32, u64)>),
    Many(std::collections::HashMap<u32, u64>),
}

impl InkCounts {
    fn from_pixels(pixels: &[u32]) -> Self {
        let mut counts = Self::Few(Vec::new());
        for run in pixels.chunk_by(|a, b| a == b) {
            let alpha = u64::from(run[0] >> 24);
            if alpha > 0 {
                counts.add(run[0] & 0xffffff, alpha * run.len() as u64);
            }
        }
        counts
    }

    #[inline]
    fn add(&mut self, ink: u32, weight: u64) {
        if let Self::Few(list) = self {
            if let Some((_, count)) = list.iter_mut().find(|e| e.0 == ink) {
                *count += weight;
                return;
            }
            if list.len() < 64 {
                list.push((ink, weight));
                return;
            }
            *self = Self::Many(list.drain(..).collect());
        }
        if let Self::Many(map) = self {
            *map.entry(ink).or_default() += weight;
        }
    }

    fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Many(mut a), Self::Many(b)) => {
                a.reserve(b.len());
                for (ink, n) in b {
                    *a.entry(ink).or_default() += n;
                }
                Self::Many(a)
            }
            (mut counts, Self::Few(list)) | (Self::Few(list), mut counts) => {
                for (ink, n) in list {
                    counts.add(ink, n);
                }
                counts
            }
        }
    }
}

pub fn coverage(f: &RenderedFrame) -> Vec<Coverage> {
    if let (Some(masks), Some(mixes)) = (&f.masks, f.cmyk) {
        let visible: f64 = f.px.par_iter().map(|v| f64::from(v >> 24)).sum();
        if visible == 0. {
            return vec![];
        }
        return f
            .plate_labels()
            .iter()
            .enumerate()
            .map(|(k, &name)| Coverage {
                ink: if f.is_overprint() {
                    unpack(mixes[1 << k])
                } else {
                    CMYK_INK[k].map(|v| v as u8)
                },
                share: f
                    .px
                    .par_iter()
                    .zip(masks)
                    .filter(|(_, m)| *m >> k & 1 == 1)
                    .map(|(v, _)| f64::from(v >> 24))
                    .sum::<f64>()
                    / visible,
                plate: Some(name),
            })
            .collect();
    }
    let counts =
        f.px.par_chunks(1 << 16)
            .map(InkCounts::from_pixels)
            .reduce_with(InkCounts::merge);
    let entries = match counts {
        Some(InkCounts::Few(list)) => list,
        Some(InkCounts::Many(map)) => map.into_iter().collect(),
        None => return vec![],
    };
    // Non-plate inks are exclusive. Their weights already sum to the visible area.
    let visible = entries.iter().map(|(_, n)| n).sum::<u64>() as f64;
    let mut out: Vec<_> = entries
        .into_iter()
        .map(|(v, n)| Coverage {
            ink: unpack(v),
            share: n as f64 / visible,
            plate: None,
        })
        .collect();
    out.par_sort_unstable_by(|a, b| {
        let l = |c: &Coverage| {
            let [r, g, b] = to_f64(c.ink);
            lum(r, g, b)
        };
        l(a).total_cmp(&l(b)).then(a.ink.cmp(&b.ink))
    });
    out
}

impl Source {
    pub fn proxy(&self) -> Self {
        self.proxy_to(BASE_SIDE)
    }

    pub fn proxy_to(&self, side: usize) -> Self {
        let factor = (side as f64 / self.w.max(self.h) as f64).min(1.);
        let w = ((self.w as f64 * factor).round() as usize).max(1);
        let h = ((self.h as f64 * factor).round() as usize).max(1);
        let resize = |q: &[f32]| resize(q, (self.w, self.h), (w, h));
        let alpha = self.alpha.as_deref().map(resize);
        let rgb = std::array::from_fn(|k| {
            let mut small = resample_with(
                (self.w, self.h),
                (w, h),
                (self.w as f64 / w as f64, self.h as f64 / h as f64),
                |i| linear(self.rgb[k][i]) * self.alpha.as_ref().map_or(1., |a| a[i]),
            );
            for (i, v) in small.iter_mut().enumerate() {
                let a = alpha.as_ref().map_or(1., |a| a[i]);
                *v = if a > 0. { encoded(*v / a) } else { 0. };
            }
            small
        });
        Self {
            width: self.width,
            height: self.height,
            w,
            h,
            rgb,
            alpha,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adjusted_preview_stops_before_dithering_and_preserves_alpha() {
        use effects::{Effect, EffectKind};
        let mut rgba = [0, 0, 0, 255].repeat(64 * 48);
        rgba[..4].copy_from_slice(&[20, 60, 100, 128]);
        rgba[200..204].copy_from_slice(&[255; 4]);
        let src = Arc::new(Source::new(64, 48, 64, 48, &rgba));
        let mut context = RenderContext::default();
        let mut p = Params {
            effects: vec![Effect::new(EffectKind::Slices)],
            output: Output::Custom {
                width: 112,
                height: 96,
            },
            ..Default::default()
        };
        p.print.enabled = true;
        let final_frame = context
            .render(RenderRequest::preview(&src, &p, Quality::Full, 512))
            .unwrap();
        let plain = context
            .preview_adjusted(RenderRequest::preview(&src, &p, Quality::Full, 512))
            .unwrap();
        assert_eq!(plain.cover, (64, 48));
        assert_eq!(
            plain
                .px
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<_>>(),
            rgba
        );
        assert_eq!(
            context
                .render(RenderRequest::preview(&src, &p, Quality::Full, 512))
                .unwrap()
                .px,
            final_frame.px
        );
        p.effects[0].before = true;
        p.effects[0].spread = 100.;
        p.effects[0].amount = 50.;
        let shifted = context
            .preview_adjusted(RenderRequest::preview(&src, &p, Quality::Full, 512))
            .unwrap();
        assert_ne!(shifted.px, plain.px);
        p.effects[0].on = false;
        p.invert = true;
        let inverted = context
            .preview_adjusted(RenderRequest::preview(&src, &p, Quality::Full, 512))
            .unwrap();
        assert_eq!(inverted.px[0].to_le_bytes(), [235, 195, 155, 128]);
    }

    #[test]
    fn fractional_area_integrates_edge_coverage() {
        let samples = resample(&[0., 90., 240.], 3, 1, 2, 1, 1.5, 1.);
        assert_eq!(samples, [30., 190.]);
        assert_eq!(resample(&[0., 90., 240.], 1, 3, 1, 2, 1., 1.5), samples);
    }
    #[test]
    fn levels_clip_then_map_midtones_before_inversion() {
        let bytes: Vec<_> = [0, 30, 70, 190, 255]
            .into_iter()
            .flat_map(|v| [v, v, v, 255])
            .collect();
        let src = Source::new(5, 1, 5, 1, &bytes);
        let mut p = Params {
            black: 30.,
            mid: 70.,
            white: 190.,
            out_low: 10.,
            out_high: 210.,
            ..Default::default()
        };
        assert_eq!(
            adjust(&src, &p.adjustments()).rgb[0],
            [10., 10., 110., 210., 210.]
        );
        p.invert = true;
        assert_eq!(
            adjust(&src, &p.adjustments()).rgb[0],
            [245., 245., 145., 45., 45.]
        );
    }

    #[test]
    fn neutral_levels_preserve_each_channel() {
        let bytes: Vec<_> = (0..=255u8).flat_map(|v| [v, 255 - v, v / 2, 255]).collect();
        let src = Source::new(256, 1, 256, 1, &bytes);
        let p = Params {
            mode: Mode::Rgb,
            ..Default::default()
        };
        let a = adjust(&src, &p.adjustments());
        assert_eq!(a.rgb, src.rgb);
    }
}
