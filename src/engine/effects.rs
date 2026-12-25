use super::*;
use serde::{Deserialize, Serialize};

mod grid;
pub(super) use grid::Trail;

pub fn ink_choices(p: &Params, palette: Option<&[Swatch]>) -> Vec<Rgb> {
    match p.mode {
        Mode::Indexed => palette
            .unwrap_or_default()
            .iter()
            .map(|s| s.print)
            .collect(),
        Mode::Tonal => {
            let mut inks = match p.inks {
                _ if p.split_enabled() && p.two_colour() => vec![],
                1 => vec![p.highlights],
                2 => vec![p.shadows, p.highlights],
                _ => vec![p.shadows, p.midtones, p.highlights],
            };
            if p.split_enabled() {
                for light in [false, true] {
                    if p.algorithm_for(0, light).two_colour() {
                        let (ink, _) = p.split_tonal_ink(light);
                        if !inks.contains(&ink) {
                            inks.push(ink);
                        }
                    }
                }
            }
            inks
        }
        _ => Vec::new(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffectKind {
    Glow,
    Chromatic,
    Crt,
    Phosphor,
    Erosion,
    Separation,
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

impl Control {
    pub fn step(&self) -> f64 {
        if self.suffix == " px" || self.max - self.min > 50. {
            1.
        } else {
            0.25
        }
    }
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
    pub const ALL: [EffectKind; 14] = [
        EffectKind::Glow,
        EffectKind::Chromatic,
        EffectKind::Crt,
        EffectKind::Phosphor,
        EffectKind::Erosion,
        EffectKind::Separation,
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
            Self::Crt => "Scanlines",
            Self::Phosphor => "Phosphor",
            Self::Erosion => "Pixel erosion",
            Self::Separation => "Ink separation",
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

    pub fn after_only(self) -> bool {
        matches!(self, Self::Phosphor | Self::Erosion | Self::Separation)
    }

    pub fn has_seed(self) -> bool {
        matches!(
            self,
            Self::Slices | Self::Split | Self::Blocks | Self::Noise | Self::Erosion
        )
    }

    pub fn is_advanced(self, field: Field) -> bool {
        match self {
            Self::Sharpen => field != Field::Amount,
            Self::Sort => field != Field::Size,
            _ => matches!(field, Field::Spread | Field::Angle),
        }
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
            Self::Crt => "Darken regular rows of the pixel grid",
            Self::Phosphor => {
                "Light up dots with dark gaps, optional RGB stripes and a fading trail during playback"
            }
            Self::Erosion => "Wear away isolated ink pixels first, leaving dense areas intact",
            Self::Separation => {
                "Move a single ink by whole cells. The selected slot follows palette changes"
            }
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
                control(
                    "Offset",
                    0.,
                    25.,
                    1.,
                    " px",
                    "How far red and blue move in grid pixels",
                ),
                None,
                control("Angle", 0., 360., 0., "°", "Which way they move"),
            ],
            Self::Crt => [
                control("Darkness", 0., 100., 38., "%", "How dark the lines are"),
                control(
                    "Spacing",
                    2.,
                    25.,
                    3.,
                    " px",
                    "Distance between scanlines in grid pixels",
                ),
                control(
                    "Softness",
                    0.,
                    100.,
                    30.,
                    "%",
                    "Spread the shadow towards adjacent rows",
                ),
                None,
            ],
            Self::Phosphor => [
                control(
                    "Strength",
                    0.,
                    100.,
                    55.,
                    "%",
                    "Shade the gaps between lit dots",
                ),
                control(
                    "Pitch",
                    2.,
                    16.,
                    3.,
                    " px",
                    "Width of a phosphor dot in output pixels",
                ),
                control(
                    "RGB mask",
                    0.,
                    100.,
                    0.,
                    "%",
                    "Separate red, green and blue stripes at a pitch of three or more",
                ),
                control(
                    "Persistence",
                    0.,
                    95.,
                    0.,
                    "%",
                    "Light retained from the previous frame during playback and animation export",
                ),
            ],
            Self::Erosion => [
                control(
                    "Wear",
                    0.,
                    100.,
                    55.,
                    "%",
                    "Remove isolated dots first, then exposed edges",
                ),
                None,
                None,
                None,
            ],
            Self::Separation => [
                control(
                    "Distance",
                    0.,
                    25.,
                    2.,
                    " px",
                    "Move the selected ink by whole grid pixels",
                ),
                None,
                None,
                control("Angle", 0., 360., 0., "°", "Direction of the ink offset"),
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
                    100.,
                    "%",
                    "How wide a tone range is sorted",
                ),
                control(
                    "Run length",
                    1.,
                    100.,
                    3.,
                    "%",
                    "Longest sorted run, as a share of the line",
                ),
                control(
                    "Tone",
                    0.,
                    100.,
                    50.,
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
                control(
                    "Band height",
                    1.,
                    60.,
                    4.,
                    " px",
                    "Typical height of a band",
                ),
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
                control(
                    "Band height",
                    1.,
                    60.,
                    5.,
                    " px",
                    "Typical height of a band",
                ),
                control("Chance", 0., 100., 30., "%", "Share of bands that tear"),
                None,
            ],
            Self::Blocks => [
                control("Chance", 0., 100., 18., "%", "Share of blocks that break"),
                control("Block size", 1., 60., 8., " px", "Width of one block"),
                control(
                    "Repeat",
                    0.,
                    100.,
                    75.,
                    "%",
                    "Repeat a neighbour at 100, sample one pixel per block at 0",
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
    pub ink: usize,
    #[serde(default)]
    pub grid_aligned: bool,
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
            ink: 0,
            grid_aligned: true,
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

    pub fn controls(&self) -> [Option<Control>; 4] {
        let mut controls = self.kind.controls();
        if !self.grid_aligned
            && let Some(c) = controls[1].as_mut()
            && c.suffix == " px"
        {
            c.suffix = "";
            c.hint = "Original project sizing. Add this effect again for grid pixels.";
        }
        if !self.grid_aligned
            && matches!(
                self.kind,
                EffectKind::Crt | EffectKind::Slices | EffectKind::Split
            )
        {
            controls[1].as_mut().unwrap().min = 0.5;
        }
        controls
    }

    pub fn advanced_state(&self, fields: &[Option<Control>; 4]) -> Option<bool> {
        let mut available = self.kind.has_direction() || self.kind.has_seed();
        let mut modified = self.vertical
            || (self.kind.has_seed() && self.seed != 1)
            || self.kind == EffectKind::Split;
        for (field, control) in Field::ALL.into_iter().zip(fields) {
            if let Some(c) = control
                && self.kind.is_advanced(field)
            {
                available = true;
                modified |= self.get(field) != c.default;
            }
        }
        available.then_some(modified)
    }

    pub(crate) fn sanitise(&mut self) {
        self.before &= !self.kind.after_only();
        for (f, c) in Field::ALL.into_iter().zip(self.controls()) {
            let v = self.get_mut(f);
            *v = match c {
                Some(c) if v.is_finite() => v.clamp(c.min, c.max),
                Some(c) => c.default,
                None => 0.,
            };
        }
    }

    pub fn persistent(&self) -> bool {
        self.kind == EffectKind::Phosphor && self.active() && self.angle > 0.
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
        run(&e, scale, (1, 1), layer);
    }
}

pub(super) fn apply_packed(
    p: &Params,
    frame: &mut RenderedFrame,
    pitch: (usize, usize),
    planes: &mut [Vec<f32>; 4],
    mut memory: Option<&mut Memory>,
) {
    let effects = &p.effects;
    let (w, h) = (frame.width, frame.height);
    let px = &mut frame.px;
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
        let scale = w.max(h) as f64 / BASE_SIDE as f64;
        for e in effects.iter().filter(|e| !e.before && e.active()) {
            match e.kind {
                EffectKind::Erosion | EffectKind::Separation => {
                    grid::ink(e, &mut layer, pitch, p, frame.palette.as_deref())
                }
                EffectKind::Phosphor => grid::phosphor(e, &mut layer, memory.as_deref_mut()),
                _ => run(e, scale, pitch, &mut layer),
            }
        }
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

fn run(e: &Effect, scale: f64, pitch: (usize, usize), l: &mut Layer) {
    let pitch = if e.grid_aligned { pitch } else { (1, 1) };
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
            let d = if e.grid_aligned {
                e.size.round().max(1.)
            } else {
                e.size * scale
            };
            if e.size == 0. {
                return;
            }
            let (dx, dy) = (
                (e.angle.to_radians().cos() * d).round() as isize * pitch.0 as isize,
                (e.angle.to_radians().sin() * d).round() as isize * pitch.1 as isize,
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
            let period = e.size.round() as usize;
            let soft = (e.spread / 100.) as f32;
            let dark = amount as f32;
            let w = l.w;
            for plane in l.planes.iter_mut().take(3) {
                plane.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
                    let (hard, wave) = if e.grid_aligned {
                        let phase = ((y / pitch.1) % period) as f32 / period as f32;
                        (
                            if phase == 0. { 1. } else { 0. },
                            0.5 + 0.375 * (phase * std::f32::consts::TAU).cos(),
                        )
                    } else {
                        let phase = ((y as f64 + 0.5) / px(e.size * 2., 2.)).fract() as f32;
                        (
                            if phase >= 0.5 { 1. } else { 0. },
                            0.5 - 0.5 * (phase * std::f32::consts::TAU).cos(),
                        )
                    };
                    let k = 1. - dark * (hard + (wave - hard) * soft);
                    for v in row {
                        *v *= k;
                    }
                });
            }
        }
        EffectKind::Phosphor | EffectKind::Erosion | EffectKind::Separation => {
            unreachable!("post effects")
        }
        EffectKind::Sort => sort(e, l, pitch),
        EffectKind::Slices | EffectKind::Split => slices(e, pitch, scale, l),
        EffectKind::Blocks => blocks(e, pitch, scale, l),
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

fn sort(e: &Effect, l: &mut Layer, pitch: (usize, usize)) {
    let centre = e.spread / 100. * 255.;
    let half = e.amount / 100. * 255. / 2.;
    let (lo, hi) = (centre - half, centre + half);
    let lines = if e.vertical { l.w } else { l.h };
    let length = if e.vertical { l.h } else { l.w };
    let unit = if e.vertical { pitch.1 } else { pitch.0 };
    let longest = ((e.size / 100. * length as f64 / unit as f64).round() as usize).max(2) * unit;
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

fn slices(e: &Effect, pitch: (usize, usize), scale: f64, l: &mut Layer) {
    let split = e.kind == EffectKind::Split;
    let (lines, length) = if e.vertical { (l.w, l.h) } else { (l.h, l.w) };
    let (unit, cross) = if e.vertical {
        (pitch.1, pitch.0)
    } else {
        pitch
    };
    let band = if e.grid_aligned {
        e.size
    } else {
        (e.size * scale).max(1.)
    };
    let reach = e.amount / 100. * length as f64 / unit as f64;
    let chance = e.spread / 100.;
    let mut column = Vec::new();
    let mut n = 0;
    let mut b = 0;
    while n < lines {
        let height = ((band * (0.4 + 1.2 * rnd(e.seed, b, 1))).round() as usize).max(1) * cross;
        if rnd(e.seed, b, 2) < chance {
            let offset = ((rnd(e.seed, b, 3) * 2. - 1.) * reach).round() as isize * unit as isize;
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

fn blocks(e: &Effect, pitch: (usize, usize), scale: f64, l: &mut Layer) {
    let size = if e.grid_aligned {
        e.size.round() as usize
    } else {
        ((e.size * scale).round() as usize).max(2)
    };
    let (bw, bh) = (size * pitch.0, size * pitch.1);
    let (w, h) = (l.w, l.h);
    for by in 0..h.div_ceil(bh) {
        for bx in 0..w.div_ceil(bw) {
            if rnd(e.seed, bx, by * 2 + 11) >= e.amount / 100. {
                continue;
            }
            let repeat = rnd(e.seed, bx, by * 2 + 12) < e.spread / 100.;
            if repeat && bx == 0 && by == 0 {
                continue;
            }
            let (x0, y0) = (bx * bw, by * bh);
            let (x1, y1) = ((x0 + bw).min(w), (y0 + bh).min(h));
            if !repeat && !e.grid_aligned {
                let (rgb, alpha) = l.planes.split_at_mut(3);
                for plane in rgb {
                    let (mut sum, mut weight) = (0f32, 0f32);
                    for y in y0..y1 {
                        let start = y * w + x0;
                        for (i, &v) in plane[start..y * w + x1].iter().enumerate() {
                            let a = alpha.first().map_or(1., |v| v[start + i]);
                            sum += v * a;
                            weight += a;
                        }
                    }
                    let mean = if weight > 0. { sum / weight } else { 0. };
                    for y in y0..y1 {
                        plane[y * w + x0..y * w + x1].fill(mean);
                    }
                }
                continue;
            }
            let sample = ((y0 + y1) / 2) * w + (x0 + x1) / 2;
            let offset = if bx > 0 { bw } else { bh * w };
            for plane in &mut l.planes {
                let value = plane[sample];
                for y in y0..y1 {
                    let range = y * w + x0..y * w + x1;
                    if repeat {
                        plane.copy_within(range.start - offset..range.end - offset, range.start);
                    } else {
                        plane[range].fill(value);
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
            (1, 1),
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
