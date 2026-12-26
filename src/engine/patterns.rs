mod ordered;
use super::{Adjusted, Plane, fract, hash};
use crate::params::{Algorithm, Group, ScreenMap, Shape};
use std::{f64::consts::TAU, sync::LazyLock};

pub(super) type Kernel = (&'static [(isize, usize, f64)], f64);

pub(super) fn kernel(a: Algorithm) -> Option<Kernel> {
    use Algorithm::*;
    Some(match a {
        FloydSteinberg | RowWaves | ColumnWaves | ToneBands => {
            (&[(1, 0, 7.), (-1, 1, 3.), (0, 1, 5.), (1, 1, 1.)], 16.)
        }
        Horizontal | GridDiffusion => (&[(1, 0, 1.)], 1.),
        Vertical => (&[(0, 1, 1.)], 1.),
        SkipNeighbours => (&[(1, 0, 7.), (-1, 1, 5.), (0, 1, 3.), (1, 1, 1.)], 16.),
        Dispersed => (&[(1, 0, 1.), (0, 1, 1.)], 2.),
        Tilt => (&[(1, 0, 2.), (-1, 1, -2.)], 4.),
        Circuit => (&[(1, 0, -5.), (-1, 1, 60.), (1, 1, -20.)], 85.),
        FastFloyd => (&[(1, 0, 3.), (0, 1, 3.), (1, 1, 2.)], 8.),
        Atkinson => (
            &[
                (1, 0, 1.),
                (2, 0, 1.),
                (-1, 1, 1.),
                (0, 1, 1.),
                (1, 1, 1.),
                (0, 2, 1.),
            ],
            8.,
        ),
        Jarvis => (
            &[
                (1, 0, 7.),
                (2, 0, 5.),
                (-2, 1, 3.),
                (-1, 1, 5.),
                (0, 1, 7.),
                (1, 1, 5.),
                (2, 1, 3.),
                (-2, 2, 1.),
                (-1, 2, 3.),
                (0, 2, 5.),
                (1, 2, 3.),
                (2, 2, 1.),
            ],
            48.,
        ),
        Stucki => (
            &[
                (1, 0, 8.),
                (2, 0, 4.),
                (-2, 1, 2.),
                (-1, 1, 4.),
                (0, 1, 8.),
                (1, 1, 4.),
                (2, 1, 2.),
                (-2, 2, 1.),
                (-1, 2, 2.),
                (0, 2, 4.),
                (1, 2, 2.),
                (2, 2, 1.),
            ],
            42.,
        ),
        Burkes => (
            &[
                (1, 0, 8.),
                (2, 0, 4.),
                (-2, 1, 2.),
                (-1, 1, 4.),
                (0, 1, 8.),
                (1, 1, 4.),
                (2, 1, 2.),
            ],
            32.,
        ),
        Sierra => (
            &[
                (1, 0, 5.),
                (2, 0, 3.),
                (-2, 1, 2.),
                (-1, 1, 4.),
                (0, 1, 5.),
                (1, 1, 4.),
                (2, 1, 2.),
                (-1, 2, 2.),
                (0, 2, 3.),
                (1, 2, 2.),
            ],
            32.,
        ),
        SierraTwoRow => (
            &[
                (1, 0, 4.),
                (2, 0, 3.),
                (-2, 1, 1.),
                (-1, 1, 2.),
                (0, 1, 3.),
                (1, 1, 2.),
                (2, 1, 1.),
            ],
            16.,
        ),
        SierraLite => (&[(1, 0, 2.), (-1, 1, 1.), (0, 1, 1.)], 4.),
        _ => return None,
    })
}

pub(super) struct Matrix {
    n: usize,
    d: Vec<f64>,
}

impl Matrix {
    pub(super) fn at(&self, x: usize, y: usize) -> f64 {
        self.d[y % self.n * self.n + x % self.n]
    }
}

fn ranks(n: usize, levels: f64, r: &[u16]) -> Matrix {
    Matrix {
        n,
        d: r.iter().map(|&v| (f64::from(v) + 0.5) / levels).collect(),
    }
}
fn blue_noise_ranks(n: usize, seed: i64) -> Vec<u16> {
    let total = n * n;
    let spread: Vec<f32> = (0..total)
        .map(|i| {
            let (x, y) = (i % n, i / n);
            let (dx, dy) = (x.min(n - x) as f64, y.min(n - y) as f64);
            (-(dx * dx + dy * dy) / 4.5).exp() as f32
        })
        .collect();
    let (mut energy, mut on) = (vec![0f32; total], vec![false; total]);
    let put = |energy: &mut [f32], on: &mut [bool], p: usize, set: bool| {
        on[p] = set;
        let (px, py, s) = (p % n, p / n, if set { 1.0 } else { -1.0 });
        for (i, e) in energy.iter_mut().enumerate() {
            *e += s * spread[(i / n + n - py) % n * n + (i % n + n - px) % n];
        }
    };
    let tightest = |e: &[f32], on: &[bool]| {
        let mut b = (0, -1e9f32);
        for i in 0..total {
            if on[i] && e[i] > b.1 {
                b = (i, e[i])
            }
        }
        b.0
    };
    let emptiest = |e: &[f32], on: &[bool]| {
        let mut b = (0, 1e9f32);
        for i in 0..total {
            if !on[i] && e[i] < b.1 {
                b = (i, e[i])
            }
        }
        b.0
    };
    let start = total / 10;
    let (mut count, mut i) = (0, 0);
    while count < start {
        let p = (hash(i, seed) * total as f64) as usize;
        if !on[p] {
            put(&mut energy, &mut on, p, true);
            count += 1;
        }
        i += 1;
    }
    for _ in 0..400 {
        let a = tightest(&energy, &on);
        put(&mut energy, &mut on, a, false);
        let b = emptiest(&energy, &on);
        put(&mut energy, &mut on, b, true);
        if a == b {
            break;
        }
    }
    let mut rank = vec![0u16; total];
    let (e0, on0) = (energy.clone(), on.clone());
    for r in (0..start).rev() {
        let p = tightest(&energy, &on);
        put(&mut energy, &mut on, p, false);
        rank[p] = r as u16;
    }
    (energy, on) = (e0, on0);
    for r in start..total {
        let p = emptiest(&energy, &on);
        put(&mut energy, &mut on, p, true);
        rank[p] = r as u16;
    }
    rank
}

static BLUE: LazyLock<Matrix> = LazyLock::new(|| ranks(64, 4096., &blue_noise_ranks(64, 77)));

#[test]
fn stochastic_tile_matches_generator() {
    let ranks = blue_noise_ranks(64, 173);
    let bytes: Vec<_> = ranks.into_iter().flat_map(u16::to_le_bytes).collect();
    assert_eq!(
        bytes.as_slice(),
        include_bytes!("../../assets/stochastic.u16le")
    );
}

static CLUSTER: LazyLock<Matrix> = LazyLock::new(|| {
    ranks(
        6,
        36.,
        &[
            34, 29, 17, 21, 30, 35, 28, 14, 9, 16, 20, 31, 13, 8, 4, 5, 15, 19, 12, 3, 0, 1, 10,
            18, 27, 7, 2, 6, 23, 24, 33, 26, 11, 22, 25, 32,
        ],
    )
});
static PLUS: LazyLock<Matrix> = LazyLock::new(|| {
    ranks(
        5,
        5.,
        &[
            1, 4, 2, 0, 3, 2, 0, 3, 1, 4, 3, 1, 4, 2, 0, 4, 2, 0, 3, 1, 0, 3, 1, 4, 2,
        ],
    )
});
static SCAN: LazyLock<Matrix> = LazyLock::new(|| {
    ranks(
        4,
        16.,
        &[0, 2, 1, 3, 8, 10, 9, 11, 4, 6, 5, 7, 12, 14, 13, 15],
    )
});
static WEAVE: LazyLock<Matrix> = LazyLock::new(|| {
    ranks(
        4,
        16.,
        &[0, 1, 6, 15, 10, 4, 5, 11, 7, 14, 2, 3, 9, 13, 12, 8],
    )
});

pub(super) fn matrix(a: Algorithm, colour: bool) -> Option<&'static Matrix> {
    use Algorithm::*;
    Some(match a {
        Bayer2 if !colour => return None,
        a if a.group() == Group::Ordered => return ordered::lookup(a),
        Clustered => &CLUSTER,
        Plus => &PLUS,
        Scanlines => &SCAN,
        Weave => &WEAVE,
        BlueNoise => &BLUE,
        _ => return None,
    })
}

pub(super) struct Screen(fn(f64, f64, &Shape) -> f64);
impl Screen {
    fn new(spot: fn(f64, f64, &Shape) -> f64) -> Self {
        Self(spot)
    }
}

fn soften(spot: f64, u: f64, v: f64, s: &Shape) -> f64 {
    let k = s.roundness / 100.;
    spot * (1. - k) + u.hypot(v) * k
}

static ROUND: LazyLock<Screen> = LazyLock::new(|| {
    Screen::new(|u, v, s| {
        if s.row_shift == 0. && s.hex == 0. {
            0.5 - ((TAU * u).cos() + (TAU * v).cos()) / 4.0
        } else {
            u.hypot(v)
        }
    })
});
static CIRCLE: LazyLock<Screen> = LazyLock::new(|| Screen::new(|u, v, _| u.hypot(v)));
static DIAMOND: LazyLock<Screen> =
    LazyLock::new(|| Screen::new(|u, v, s| soften(u.abs() + v.abs(), u, v, s)));
static SQUARE: LazyLock<Screen> =
    LazyLock::new(|| Screen::new(|u, v, s| soften(u.abs().max(v.abs()), u, v, s)));
static ELLIPSE: LazyLock<Screen> = LazyLock::new(|| Screen::new(|u, v, _| u.hypot(v * 1.45)));
static GOOEY: LazyLock<Screen> = LazyLock::new(|| {
    Screen::new(|u, v, _| {
        const K: f64 = 3.2;
        let mut sum = 0.;
        for j in -1..=1 {
            for i in -1..=1 {
                sum += (-K * (u - f64::from(i)).hypot(v - f64::from(j))).exp();
            }
        }
        -sum.ln() / K
    })
});
static LINE: LazyLock<Screen> = LazyLock::new(|| Screen::new(|_, v, _| v.abs()));
static CROSS: LazyLock<Screen> = LazyLock::new(|| {
    Screen::new(|u, v, s| u.abs().min(v.abs()) + s.cross_balance / 100. * u.abs().max(v.abs()))
});
static RING: LazyLock<Screen> =
    LazyLock::new(|| Screen::new(|u, v, s| (u.hypot(v) - s.ring_radius / 100.).abs()));

pub(super) fn halftone(a: Algorithm) -> Option<(&'static Screen, f64, f64)> {
    use Algorithm::*;
    Some(match a {
        Dots45 => (&ROUND, 45., 0.),
        GrainyDots => (&ROUND, 22.5, 0.45),
        Diamond => (&DIAMOND, 45., 0.),
        Ellipse => (&ELLIPSE, 45., 0.),
        Circle => (&CIRCLE, 45., 0.),
        Gooey => (&GOOEY, 45., 0.),
        Square => (&SQUARE, 0., 0.),
        Lines45 => (&LINE, 45., 0.),
        LinesFlat => (&LINE, 0., 0.),
        Crosshatch => (&CROSS, 45., 0.),
        Rings => (&RING, 22.5, 0.),
        _ => return None,
    })
}

const GLYPHS: [[u8; 7]; 10] = [
    [0; 7],
    [0, 0, 0, 0, 0, 0, 4],
    [0, 0, 4, 0, 0, 4, 0],
    [0, 0, 0, 14, 0, 0, 0],
    [0, 0, 4, 31, 4, 0, 0],
    [0, 0, 14, 17, 17, 14, 0],
    [17, 17, 10, 4, 10, 17, 17],
    [24, 25, 2, 4, 8, 19, 3],
    [10, 10, 31, 10, 31, 10, 10],
    [31, 21, 31, 21, 31, 21, 31],
];

pub(super) fn contour_cycles(depth: f64) -> f64 {
    4.0 + 36.0 * depth.abs()
}

pub(super) struct Field<'a> {
    pub(super) map: Option<&'a ScreenMap>,
    pub(super) algo: Algorithm,
    pub(super) adj: &'a Adjusted,
    pub(super) soft: Option<&'a Plane>,
    pub(super) contour_frequency: Option<&'a Plane>,
    pub(super) matrix: Option<&'static Matrix>,
    pub(super) ranks: Vec<Ranks>,
    pub(super) screen: Option<(&'static Screen, f64, f64)>,
    pub(super) scale: (f64, f64),
    pub(super) rotation: [(f64, f64); 4],
    pub(super) step: f64,
    pub(super) period: f64,
    pub(super) size: f64,
    pub(super) depth: f64,
    pub(super) shape: &'a Shape,
    pub(super) cmyk: bool,
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) span: (f64, f64),
}

const SPOT_LEVELS: usize = 512;
const TIE_LEVELS: usize = 256;
const BINS: usize = SPOT_LEVELS * TIE_LEVELS;
pub(super) struct Ranks {
    prefix: Vec<u32>,
    levels: Vec<u16>,
    width: usize,
    inverse: f64,
}

pub(super) fn interpolate_noise(x: f64, y: f64, sample: impl Fn(i64, i64) -> f64) -> f64 {
    let (i, j) = (x.floor(), y.floor());
    let ease = |t: f64| t * t * (3. - 2. * t);
    let (fx, fy) = (ease(x - i), ease(y - j));
    let (i, j) = (i as i64, j as i64);
    let row = |j: i64| sample(i, j) * (1. - fx) + sample(i + 1, j) * fx;
    row(j) * (1. - fy) + row(j + 1) * fy
}

pub(super) fn noise(x: f64, y: f64, seed: i64) -> f64 {
    interpolate_noise(x, y, |i, j| hash(i + seed * 7919, j + seed * 104_729))
}

pub(super) fn erosion(x: f64, y: f64, size: f64, s: &Shape) -> (f64, f64) {
    let seed = s.seed.round() as i64 * 8 + 5;
    let at = |seed| {
        noise(x / size / 1.5, y / size / 1.5, seed) * 0.6
            + noise(x / size / 5., y / size / 5., seed + 1) * 0.4
            - 0.5
    };
    let reach = s.erosion / 100. * size * 9.;
    (at(seed) * reach, at(seed + 10) * reach)
}

pub(super) fn rotation(algorithm: Algorithm, degrees: f64, shape: &Shape) -> (f64, f64) {
    use Algorithm::*;
    let symmetry = match algorithm {
        LinesFlat | Lines45 | Ellipse if shape.is_symmetric() => 180.,
        a if a.group() == crate::params::Group::Halftone && shape.is_symmetric() => 90.,
        _ => 360.,
    };
    let a = degrees.rem_euclid(symmetry);
    match a {
        0. => (1., 0.),
        90. => (0., 1.),
        180. => (-1., 0.),
        270. => (0., -1.),
        _ => {
            let (s, c) = a.to_radians().sin_cos();
            (c, s)
        }
    }
}

impl Field<'_> {
    fn spot(&self, x: f64, y: f64, k: usize, screen: &Screen) -> (f64, [i32; 2]) {
        let shape = self.shape;
        let (c, s) = self.rotation[k];
        let (wide, tall) = self.scale;
        let along = (x * c + y * s) / self.period;
        let across = (y * c - x * s) / self.period + shape.sway_at(along);
        let (row_shift, squeeze) = if shape.hex >= 0.5 {
            (50., 0.75f64.sqrt())
        } else {
            (shape.row_shift, 1.)
        };
        let across = across * tall / squeeze + shape.shift_y / 100.;
        let along = along * wide + shape.shift_x / 100.;
        let cell = |next: f64| {
            let row = across.floor() + next;
            let col = if row_shift == 0. {
                along
            } else {
                along + row.rem_euclid(2.) * row_shift / 100.
            };
            let value = (screen.0)(
                fract(col) - 0.5,
                (fract(across) - 0.5 - next) * squeeze,
                shape,
            );
            (value, [col.floor() as i32, row as i32])
        };
        let mut best = cell(0.);
        if row_shift != 0. {
            for candidate in [cell(-1.), cell(1.)] {
                if candidate.0 < best.0 {
                    best = candidate;
                }
            }
        }
        best
    }

    pub(super) fn screen_cell(&self, x: usize, y: usize) -> [i32; 2] {
        if let Some((screen, _, _)) = self.screen {
            let (x, y) = self.spot_point(x, y);
            self.spot(x, y, 0, screen).1
        } else {
            super::screens::coordinates(self, x, y, 0).map(|v| v.floor() as i32)
        }
    }

    fn spot_point(&self, x: usize, y: usize) -> (f64, f64) {
        ((x as f64 + 0.75) * self.step, (y as f64 + 0.75) * self.step)
    }

    fn key(x: usize, y: usize, k: usize, level: usize) -> (usize, f64) {
        let tie = BLUE.d[((y + 23 * k) % 64) * 64 + (x + 37 * k) % 64] * TIE_LEVELS as f64;
        (level * TIE_LEVELS + tie as usize, tie.fract())
    }

    fn spot_level(&self, x: usize, y: usize, k: usize) -> usize {
        let (xi, yi) = (x, y);
        let (x, y) = self.spot_point(x, y);
        let shape = self.shape;
        let mut grain = shape.grain / 100.;
        let mut value = if self.algo.group() == Group::Screens {
            grain = 0.;
            super::screens::distance(self, xi, yi, k)
        } else if let Some((screen, _, natural)) = self.screen {
            grain += natural;
            self.spot(x, y, k, screen).0
        } else if matches!(self.algo.group(), Group::Engraving | Group::Experimental) {
            self.engrave(x, y, k).clamp(0., 1.)
        } else if self.algo == Algorithm::GrainTouch {
            self.grain_touch(x, y, k)
        } else {
            grain = 0.;
            self.toner(x, y, k)
        };
        if grain > 0. {
            let g = self.size * 0.6 * shape.grain_size / 100.;
            let rank = BLUE.d[(y / g) as usize % 64 * 64 + (x / g) as usize % 64];
            value = (value + grain * 1.6 * rank) / (1. + grain * 1.6);
        }
        (value * (SPOT_LEVELS - 1) as f64).round() as usize
    }

    fn grain_touch(&self, x: f64, y: f64, plate: usize) -> f64 {
        let seed = self.shape.seed.round() as i64 * 4 + plate as i64;
        let (u, v) = (
            (0.8 * x + 0.6 * y) / (2.4 * self.size),
            (0.8 * y - 0.6 * x) / (2.4 * self.size),
        );
        let (col, row) = (u.floor() as i64, v.floor() as i64);
        // The highest ranks start as isolated ink droplets. As the tone darkens,
        // their rough edges grow together, leaving pinholes in the shadows.
        let mut nearest = 2.0_f64;
        for j in row - 1..=row + 1 {
            for i in col - 1..=col + 1 {
                let dx = u - i as f64 - hash(i + seed * 7919, j);
                let dy = v - j as f64 - hash(i, j + seed * 104_729 + 43);
                nearest = nearest.min(dx * dx + dy * dy);
            }
        }
        let edge = noise(3.4 * u, 3.4 * v, seed + 11) - 0.5;
        let pressure = noise(x / (8. * self.size), y / (8. * self.size), seed + 71) - 0.5;
        (0.65 - 0.38 * nearest.sqrt() + 0.16 * edge + 0.4 * pressure * self.shape.cluster / 100.)
            .clamp(0., 1.)
    }

    fn toner(&self, x: f64, y: f64, plate: usize) -> f64 {
        let (x, y) = (x / self.size, y / self.size);
        let seed = self.shape.seed.round() as i64 * 8 + plate as i64;
        let clumps = self.shape.cluster / 100. * 0.7;
        let fine = noise(x / 1.1, y / 1.1, seed) * 0.6 + noise(x / 0.5, y / 0.5, seed + 100) * 0.4;
        let coarse =
            noise(x / 4., y / 4., seed + 200) * 0.6 + noise(x / 11., y / 11., seed + 300) * 0.4;
        fine * (1. - clumps) + coarse * clumps
    }

    fn is_ranked(&self) -> bool {
        self.screen.is_some()
            || (self.algo.group() == Group::Screens
                && self.algo != Algorithm::Stochastic
                && self.shape.calibrate >= 0.5)
            || matches!(self.algo, Algorithm::Xerox | Algorithm::GrainTouch)
            || matches!(self.algo.group(), Group::Engraving | Group::Experimental)
    }

    fn histogram(
        &self,
        w: usize,
        rows: std::ops::Range<usize>,
        k: usize,
        mut output: Option<&mut [u16]>,
    ) -> Vec<u32> {
        let start = rows.start;
        let mut counts = vec![0u32; BINS + 1];
        for y in rows {
            for x in 0..w {
                let level = self.spot_level(x, y, k);
                if let Some(buffer) = &mut output {
                    buffer[(y - start) * w + x] = level as u16;
                }
                counts[Self::key(x, y, k, level).0 + 1] += 1;
            }
        }
        counts
    }

    fn count_levels(&self, w: usize, h: usize, k: usize, levels: &mut [u16]) -> Vec<u32> {
        use rayon::prelude::*;
        if w * h < 65_536 {
            return self.histogram(w, 0..h, k, None);
        }
        let batch = match w * h {
            ..=1_048_576 => 65_536usize,
            1_048_577..=4_194_304 => 131_072,
            _ => 262_144,
        };
        let rows = batch
            .div_ceil(w)
            .max(h.div_ceil(rayon::current_num_threads() * 2));
        let merge = |mut a: Vec<u32>, b: Vec<u32>| {
            for (v, n) in a.iter_mut().zip(b) {
                *v += n;
            }
            a
        };
        if !levels.is_empty() {
            levels
                .par_chunks_mut(rows * w)
                .enumerate()
                .map(|(i, chunk)| {
                    self.histogram(w, i * rows..((i + 1) * rows).min(h), k, Some(chunk))
                })
                .reduce_with(merge)
        } else {
            (0..h.div_ceil(rows))
                .into_par_iter()
                .map(|i| self.histogram(w, i * rows..((i + 1) * rows).min(h), k, None))
                .reduce_with(merge)
        }
        .unwrap()
    }

    pub(super) fn calibrate(&mut self, w: usize, h: usize, channels: usize) {
        if !self.is_ranked() {
            return;
        }
        for k in 0..channels {
            // Reuse the exact quantised spot levels during rasterisation. Bound the
            // scratch space to 8 MiB and keep large exports on the streaming path.
            let cache = (self.screen.is_some() || self.algo == Algorithm::GrainTouch)
                && channels == 1
                && self.shape.rotate_tile < 0.5
                && (65_536..=4_194_304).contains(&(w * h));
            let mut levels = if cache { vec![0u16; w * h] } else { Vec::new() };
            let mut prefix = self.count_levels(w, h, k, &mut levels);
            for i in 1..=BINS {
                prefix[i] += prefix[i - 1];
            }
            self.ranks.push(Ranks {
                prefix,
                levels,
                width: w,
                inverse: 1. / (w * h) as f64,
            });
        }
    }

    pub(super) fn ranked(&self, x: usize, y: usize, k: usize) -> f64 {
        let ranks = &self.ranks[k];
        let level = if ranks.levels.is_empty() {
            self.spot_level(x, y, k)
        } else {
            usize::from(ranks.levels[y * ranks.width + x])
        };
        let (bin, tie) = Self::key(x, y, k, level);
        let first = ranks.prefix[bin];
        let count = ranks.prefix[bin + 1] - first;
        let tie = if count == 1 { 0.5 } else { tie };
        (f64::from(first) + f64::from(count) * tie) * ranks.inverse
    }

    fn soft(&self, x: f64, y: f64) -> f64 {
        let s = self.soft.expect("modulation needs a smoothed tone plane");
        self.adj.sample(
            s,
            x * self.adj.w as f64 / self.span.0,
            y * self.adj.h as f64 / self.span.1,
        ) / 255.0
    }

    pub(super) fn at(&self, xi: usize, yi: usize, tone: f64, plate: usize) -> f64 {
        use Algorithm::*;
        let (xi, yi) = if self.shape.rotate_tile >= 0.5 {
            (7 - yi % 8, xi)
        } else {
            (xi, yi)
        };
        if let Some(m) = self.matrix {
            let s = if self.algo == BlueNoise {
                23
            } else {
                usize::from(self.cmyk)
            };
            return m.at(xi + plate * s * 2, yi + plate * s);
        }
        let shape = self.shape;
        let tri = |v: f64| shape.profile(v);
        let (x, y, p) = (
            (xi as f64 + 0.5) * self.step,
            (yi as f64 + 0.5) * self.step,
            self.period,
        );
        let (cos, sin) = self.rotation[plate];
        if self.is_ranked() {
            return self.ranked(xi, yi, plate);
        }
        let off = if self.cmyk { plate as f64 * 0.25 } else { 0.0 };
        let polar = || {
            let cx = x - self.width / 2.0 - self.width * shape.centre_x / 100.;
            let cy = y - self.height / 2.0 - self.height * shape.centre_y / 100.;
            let along = cx * cos + cy * sin;
            let across = cy * cos - cx * sin + shape.sway_at(along / p) * p;
            let (wide, tall) = self.scale;
            let (u, v) = (along * wide, across * tall);
            let reach = self.width.hypot(self.height) / 2.;
            (shape.radius(u, v, reach) / p, v.atan2(u) / TAU)
        };
        match self.algo {
            Bayer2 => [f64::INFINITY, 0.5, 0.25, 0.75][yi % 2 * 2 + xi % 2],
            BayerHorizontal | BayerVertical => {
                let (u, v) = if self.algo == BayerHorizontal {
                    (xi, yi)
                } else {
                    (yi, xi)
                };
                let rank = [8, 4, 1, 5, 6, 2, 7, 3][v % 2 * 4 + u % 4];
                if rank == 8 {
                    f64::INFINITY
                } else {
                    f64::from(rank) / 8.
                }
            }
            Static => hash((xi + plate * 991) as i64, yi as i64),
            FineWeave => fract(
                52.982_918_9
                    * fract(0.067_110_56 * (xi + plate * 7) as f64 + 0.005_837_15 * yi as f64),
            ),
            Wave => tri((y * cos - x * sin) / p
                + shape.sway_at((x * cos + y * sin) / p)
                + self.soft(x, y) * 9.0 * self.depth),
            Beam => {
                let (height, stripe) = shape.beam_spacing();
                let along = x * cos + y * sin;
                let sway = shape.sway_at(along / p);
                let band = ((y * cos - x * sin) / p / height + sway / height).floor();
                let across = (band + 0.5) * p * height - sway * p;
                tri((x * cos + y * sin) / p / stripe
                    + self.soft(along * cos - across * sin, along * sin + across * cos)
                        * 12.0
                        * self.depth
                    + (band as i64 & 1) as f64 * shape.stagger / 100.)
            }
            Contour => {
                let phase = self.soft(x, y) * contour_cycles(self.depth) + off;
                let Some(frequency) = self.contour_frequency else {
                    return tri(phase);
                };
                let rate = self.adj.sample(
                    frequency,
                    x * self.adj.w as f64 / self.span.0,
                    y * self.adj.h as f64 / self.span.1,
                );
                let share = tone.min(1. - tone).clamp(0.0625, 0.25);
                shape.contour_profile(phase, 2. * rate / share)
            }
            Ripple => tri(polar().0 + self.soft(x, y) * 9.0 * self.depth + off),
            Spiral => {
                let (radius, turn) = polar();
                tri(radius + turn * shape.arms.round() + self.soft(x, y) * 4.0 * self.depth + off)
            }
            Text => {
                let dot = p / 3.0;
                let glyph = GLYPHS[(tone * 9.0).round().clamp(0.0, 9.0) as usize];
                let (i, j) = (
                    (xi as f64 * self.step / dot) as usize % 6,
                    (yi as f64 * self.step / dot) as usize % 8,
                );
                if i < 5 && j < 7 && glyph[j] >> (4 - i) & 1 == 1 {
                    -1.0
                } else {
                    2.0
                }
            }
            _ => 0.5,
        }
    }
}

pub(super) fn generated(a: Algorithm, seed: i64) -> Option<ScreenMap> {
    const N: usize = 96;
    if !matches!(a, Algorithm::Reaction | Algorithm::Cellular) {
        return None;
    }
    let mut samples = vec![0; N * N];
    if a == Algorithm::Cellular {
        for (i, v) in samples[..N].iter_mut().enumerate() {
            *v = u8::from(hash(i as i64, seed) > 0.5);
        }
        for row in 1..N {
            for x in 0..N {
                let at = |dx: usize| samples[(row - 1) * N + (x + dx) % N];
                let bits = 4 * at(N - 1) + 2 * at(0) + at(1);
                samples[row * N + x] = (30 >> bits) & 1;
            }
        }
        for v in &mut samples {
            *v *= 255;
        }
    } else {
        let mut state = vec![[1f32, 0.]; N * N];
        for y in 0..N {
            for x in 0..N {
                if hash((x / 4) as i64 + seed, (y / 4) as i64) > 0.87 {
                    state[y * N + x] = [0.5, 0.25];
                }
            }
        }
        let mut next = state.clone();
        for _ in 0..360 {
            for (i, out) in next.iter_mut().enumerate() {
                let x = i % N;
                let y = i / N;
                let [u, v] = state[i];
                let lap = |k: usize| {
                    state[y * N + (x + 1) % N][k]
                        + state[y * N + (x + N - 1) % N][k]
                        + state[(i + N) % (N * N)][k]
                        + state[(i + N * N - N) % (N * N)][k]
                        - 4. * state[i][k]
                };
                let reaction = u * v * v;
                *out = [
                    u + 0.16 * lap(0) - reaction + 0.0367 * (1. - u),
                    v + 0.08 * lap(1) + reaction - 0.1016 * v,
                ];
            }
            std::mem::swap(&mut next, &mut state);
        }
        for (v, [_, b]) in samples.iter_mut().zip(state) {
            *v = (b * 550.) as u8;
        }
    }
    Some(ScreenMap {
        width: N,
        height: N,
        samples,
    })
}
impl Field<'_> {
    fn engrave(&self, x: f64, y: f64, k: usize) -> f64 {
        use Algorithm::*;
        let s = self.shape;
        let seed = s.seed as i64 + 101 * k as i64;
        let (c, t) = self.rotation[k];
        let u = (x * c + y * t) / self.period;
        let v = (y * c - x * t) / self.period;
        let tri = |q: f64| s.profile(q);
        match self.algo {
            Mezzotint => {
                let worms = (2. * noise(u * 2.2, v * 2.2, seed) - 1.).abs();
                let pits = noise(u * 8., v * 8., seed + 3);
                worms * 0.62 + pits * 0.38
            }
            Burin => {
                let line = v.floor();
                let rhythm = hash(line as i64, seed) * TAU;
                let swell = (u * 0.7 + rhythm).sin();
                let drift = 0.09 * (TAU * u / 11. + rhythm).sin();
                tri(v + drift + s.sway_at(u)) * (1.3 - 0.3 * swell) / 1.6
            }
            Hatch | EtchedCross | Woodcut => {
                let r = self.period * 0.45;
                let dx = self.soft(x + r, y) - self.soft(x - r, y);
                let dy = self.soft(x, y + r) - self.soft(x, y - r);
                let angle = 0.5 * (2. * dx * dy).atan2(dy * dy - dx * dx + 0.012);
                let (sn, cs) = angle.sin_cos();
                let across = v * cs - u * sn;
                let along = u * cs + v * sn;
                let line = tri(across + s.sway_at(along));
                match self.algo {
                    Hatch => line,
                    EtchedCross => line.min(tri(along + s.sway_at(across))),
                    _ => {
                        let (across, along) = (across * 0.5, along * 0.5);
                        let wobble = 0.2 * noise(along * 0.45, across * 3., seed);
                        let line = (across + wobble).floor();
                        let start = hash(line as i64, seed + 7) * 5.;
                        let taper = (std::f64::consts::PI * fract(along * 0.3 + start)).sin();
                        let cut = tri(across + wobble) * (2.6 - 1.6 * taper)
                            + 0.08 * noise(u * 5., v * 5., seed + 1);
                        cut / 2.7
                    }
                }
            }
            Stipple | Voronoi => {
                let mut first = 10f64;
                let mut second = 10f64;
                for j in -1..=1 {
                    for i in -1..=1 {
                        let (a, b) = (u.floor() as i64 + i, v.floor() as i64 + j);
                        let dx = u - a as f64 - hash(a + seed, b);
                        let dy = v - b as f64 - hash(a, b + seed + 101);
                        let d = dx * dx + dy * dy;
                        if d < first {
                            second = first;
                            first = d;
                        } else {
                            second = second.min(d);
                        }
                    }
                }
                if self.algo == Stipple {
                    first.sqrt()
                } else {
                    second.sqrt() - first.sqrt()
                }
            }
            Flow => {
                tri(v + 3.2 * noise(u / 5., v / 5., seed) + 0.4 * noise(u / 2., v / 2., seed + 13))
            }
            Topography => tri(self.soft(x, y) * 14. + v * 0.15),
            ThresholdMap | Reaction | Cellular => {
                if let Some(m) = self.map {
                    let i = (u * 4.).floor().rem_euclid(m.width as f64) as usize;
                    let j = (v * 4.).floor().rem_euclid(m.height as f64) as usize;
                    f64::from(m.samples[j * m.width + i]) / 255.
                } else {
                    tri(u).max(tri(v) * 0.7)
                }
            }
            _ => unreachable!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::Group;

    #[test]
    fn flat_tone_sweep() {
        let (w, h) = (128, 128);
        let dummy = Adjusted {
            w,
            h,
            rgb: Default::default(),
            y: vec![],
            alpha: None,
        };
        let mut worst = (0., String::new());
        let plain = Shape::default();
        let bent = Shape {
            stretch: 60.,
            row_shift: 50.,
            shift_x: 20.,
            sway: 40.,
            grain: 30.,
            roundness: 50.,
            ring_radius: 60.,
            cross_balance: 100.,
            ..Shape::default()
        };
        let honeycomb = Shape {
            hex: 1.,
            ..Shape::default()
        };
        for &algo in Group::Halftone.members() {
            let screen = halftone(algo);
            for period in (2..=52)
                .map(f64::from)
                .chain([2.4, 2.5, 3.75, 7.5, 12.7, 64., 100., 128.])
            {
                for (angle, shape) in [0., 15., 22.5, 45., 75., 90.]
                    .map(|a| (a, &plain))
                    .into_iter()
                    .chain([
                        (0., &bent),
                        (22.5, &bent),
                        (0., &honeycomb),
                        (30., &honeycomb),
                    ])
                {
                    let mut field = Field {
                        map: None,
                        algo,
                        adj: &dummy,
                        soft: None,
                        contour_frequency: None,
                        matrix: None,
                        ranks: vec![],
                        screen,
                        scale: shape.scale(),
                        rotation: [rotation(algo, angle + screen.unwrap().1, shape); 4],
                        step: 1.,
                        period,
                        size: 1.,
                        depth: 0.,
                        shape,
                        cmyk: false,
                        width: w as f64,
                        height: h as f64,
                        span: (w as f64, h as f64),
                    };
                    field.calibrate(w, h, 1);
                    let mut hits = [0usize; 256];
                    for y in 0..h {
                        for x in 0..w {
                            let t = field.at(x, y, 0., 0);
                            assert!((0.0..1.).contains(&t));
                            hits[(t * 255.).floor() as usize + 1] += 1;
                        }
                    }
                    let mut count = 0;
                    for (level, n) in hits.into_iter().enumerate() {
                        count += n;
                        let err = (count as f64 / (w * h) as f64 - level as f64 / 255.).abs();
                        if err > worst.0 {
                            worst = (err, format!("{algo:?} {period}px {angle}deg level {level}"));
                        }
                    }
                }
            }
        }
        eprintln!("Largest coverage error: {worst:?}");
        assert!(worst.0 < 0.001, "{worst:?}");
    }
}
