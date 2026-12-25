use super::{Adjusted, Source, adjust, hash};
use crate::params::{Params, Rgb, Swatch};
use rayon::prelude::*;
use std::collections::HashSet;

fn oklab(c: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = c.map(|v| {
        let v = v / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.4122 * r + 0.5363 * g + 0.0514 * b).cbrt();
    let m = (0.2119 * r + 0.6807 * g + 0.1074 * b).cbrt();
    let s = (0.0883 * r + 0.2817 * g + 0.63 * b).cbrt();
    [
        0.2105 * l + 0.7936 * m - 0.0041 * s,
        1.978 * l - 2.4286 * m + 0.4506 * s,
        0.0259 * l + 0.7828 * m - 0.8087 * s,
    ]
}
fn linear_rgb([l, a, b]: [f64; 3]) -> [f64; 3] {
    let x = (l + 0.3963 * a + 0.2158 * b).powi(3);
    let y = (l - 0.1056 * a - 0.0639 * b).powi(3);
    let z = (l - 0.0895 * a - 1.2915 * b).powi(3);
    [
        4.0767 * x - 3.3077 * y + 0.231 * z,
        -1.2684 * x + 2.6098 * y - 0.3413 * z,
        -0.0042 * x - 0.7034 * y + 1.7076 * z,
    ]
}
fn from_oklab(lab: [f64; 3]) -> Rgb {
    linear_rgb(lab).map(|v| {
        (255.0
            * (if v <= 0.0031 {
                12.92 * v
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            })
            .clamp(0.0, 1.0))
        .round() as u8
    })
}

const MAX_COLOURS: usize = 64;
const MASS: f64 = 0.75;

fn dist(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum()
}

fn contrast(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    (a[0] - b[0]).powi(2) + 4. * ((a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2))
}

pub(crate) struct Clusters(Vec<([f64; 3], f64)>);

const SAMPLES: usize = 32768;

fn samples(a: &Adjusted, count: usize, salt: usize) -> Vec<[f64; 3]> {
    let total = a.w * a.h;
    (0..total.min(count))
        .map(|i| {
            if total <= count {
                i
            } else {
                let jitter = hash((i + salt * 1_000_003) as i64, 5);
                (((i as f64 + jitter) * total as f64 / count as f64) as usize).min(total - 1)
            }
        })
        .filter(|&i| a.alpha.as_ref().is_none_or(|al| al[i] > 0.))
        .map(|i| oklab([a.rgb[0][i], a.rgb[1][i], a.rgb[2][i]].map(f64::from)))
        .collect()
}

impl Clusters {
    pub(super) fn new(a: &Adjusted) -> Self {
        Self::from_points(samples(a, SAMPLES, 0))
    }

    pub(crate) fn sequence(
        frames: impl ExactSizeIterator<Item = crate::files::Result<Adjusted>>,
    ) -> crate::files::Result<Self> {
        let share = SAMPLES / frames.len().max(1);
        let mut points = Vec::with_capacity(SAMPLES);
        for (k, frame) in frames.enumerate() {
            points.extend(samples(&frame?, share, k));
        }
        Ok(Self::from_points(points))
    }

    fn from_points(mut pts: Vec<[f64; 3]>) -> Self {
        if pts.is_empty() {
            pts.push([0.0; 3]);
        }
        let mut centres = vec![
            pts.iter()
                .copied()
                .reduce(|a, c| if c[0] < a[0] { c } else { a })
                .unwrap(),
        ];
        let mut near: Vec<f64> = pts.iter().map(|p| dist(p, &centres[0])).collect();
        while centres.len() < MAX_COLOURS {
            let sum: f64 = near.iter().sum();
            if sum < 1e-9 {
                break;
            }
            let mut t = hash(centres.len() as i64, 9) * sum;
            let mut pick = near.len() - 1;
            for (i, d) in near.iter().enumerate() {
                t -= d;
                if t <= 0.0 {
                    pick = i;
                    break;
                }
            }
            let c = pts[pick];
            centres.push(c);
            near.iter_mut()
                .zip(&pts)
                .for_each(|(d, p)| *d = d.min(dist(p, &c)));
        }
        let mut mass = vec![0.0; centres.len()];
        for _ in 0..12 {
            let nearest: Vec<usize> = pts
                .par_iter()
                .map(|p| {
                    (0..centres.len())
                        .min_by(|&i, &j| dist(p, &centres[i]).total_cmp(&dist(p, &centres[j])))
                        .unwrap()
                })
                .collect();
            let mut sums = vec![[0f64; 4]; centres.len()];
            for (p, k) in pts.iter().zip(nearest) {
                for i in 0..3 {
                    sums[k][i] += p[i];
                }
                sums[k][3] += 1.0;
            }
            for ((c, m), s) in centres.iter_mut().zip(&mut mass).zip(&sums) {
                if s[3] > 0.0 {
                    *c = [s[0] / s[3], s[1] / s[3], s[2] / s[3]];
                }
                *m = s[3];
            }
        }
        Self(centres.into_iter().zip(mass).filter(|c| c.1 > 0.).collect())
    }

    pub(crate) fn swatches(&self, p: &Params) -> Vec<Swatch> {
        let mut inks = self.extract(p);
        p.apply_ink_edits(&mut inks);
        inks
    }

    pub(super) fn extract(&self, p: &Params) -> Vec<Swatch> {
        let mut reserved = p.locked.clone();
        let needs_active = reserved.iter().all(|ink| p.disabled_inks.contains(ink));
        let limit = p.colours.saturating_sub(usize::from(needs_active));
        for &colour in &p.disabled_inks {
            if reserved.len() < limit && !reserved.contains(&colour) {
                reserved.push(colour);
            }
        }
        let mut inks: Vec<_> = self
            .palette(p.colours, &reserved)
            .into_iter()
            .map(Swatch::new)
            .collect();
        for ink in &mut inks {
            ink.off = p.disabled_inks.contains(&ink.source);
        }
        if inks.iter().all(|ink| ink.off)
            && let Some(first) = inks.first_mut()
        {
            first.off = false;
        }
        inks
    }

    fn palette(&self, n: usize, locked: &[Rgb]) -> Vec<Rgb> {
        let mut c = self.0.clone();
        while c.len() > n.max(1) {
            let mut best = (f64::INFINITY, 0, 0);
            for i in 0..c.len() {
                for j in i + 1..c.len() {
                    let (a, b) = (c[i].1.powf(MASS), c[j].1.powf(MASS));
                    let cost = a * b / (a + b) * contrast(&c[i].0, &c[j].0);
                    if cost < best.0 {
                        best = (cost, i, j);
                    }
                }
            }
            let (from, m) = c.remove(best.2);
            let (to, k) = &mut c[best.1];
            *to = std::array::from_fn(|i| (to[i] * *k + from[i] * m) / (*k + m));
            *k += m;
        }
        let mut seen = HashSet::new();
        let mut free: Vec<Rgb> = c
            .into_iter()
            .map(|c| from_oklab(c.0))
            .filter(|c| seen.insert(*c))
            .collect();
        seen.clear();
        let mut waiting: Vec<Rgb> = locked.iter().copied().filter(|c| seen.insert(*c)).collect();
        let mut out = waiting.clone();
        let lab = |c: Rgb| oklab(c.map(f64::from));
        while !waiting.is_empty() && !free.is_empty() {
            let mut best = (f64::INFINITY, 0, 0);
            for (i, a) in waiting.iter().enumerate() {
                for (j, b) in free.iter().enumerate() {
                    let d = dist(&lab(*a), &lab(*b));
                    if d < best.0 {
                        best = (d, i, j);
                    }
                }
            }
            waiting.remove(best.1);
            free.remove(best.2);
        }
        out.extend(free);
        out.sort_by(|a, b| lab(*a)[0].total_cmp(&lab(*b)[0]));
        out
    }
}

impl Params {
    pub(super) fn apply_ink_edits(&self, inks: &mut [Swatch]) {
        if self.ink_edits.is_empty() {
            return;
        }
        let mut best = vec![f64::INFINITY; inks.len()];
        let mut samples = None;
        for &(source, print) in &self.ink_edits {
            if let Some(i) = inks.iter().position(|ink| ink.source == source) {
                best[i] = 0.;
                inks[i].print = print;
                continue;
            }
            let lab = oklab(source.map(f64::from));
            let colours = samples.get_or_insert_with(|| {
                inks.iter()
                    .map(|ink| oklab(ink.source.map(f64::from)))
                    .collect::<Vec<_>>()
            });
            let closest = colours
                .iter()
                .enumerate()
                .map(|(i, c)| (i, dist(&lab, c)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, distance)) = closest
                && distance < best[i]
            {
                best[i] = distance;
                inks[i].print = print;
            }
        }
    }
}

pub fn extract_palette(src: &Source, params: &Params, n: usize) -> Vec<Rgb> {
    let params = params.clone().sanitised();
    Clusters::new(&adjust(src, &params.adjustments())).palette(n, &[])
}

/// Full palette indices for the dark and light marks. An unavailable assignment
/// falls back to matching black and white against the original swatch colours.
pub fn indexed_pair(swatches: &[Swatch], assigned: Option<[usize; 2]>) -> Option<[usize; 2]> {
    let available = |i: usize| swatches.get(i).is_some_and(Swatch::active);
    if let Some([dark, light]) = assigned
        && dark != light
        && available(dark)
        && available(light)
    {
        return assigned;
    }

    // A merged source still participates in matching, but its visible target
    // owns the printed colour. All-disabled palettes follow palette_system.
    let all_off = swatches.iter().all(|s| s.off);
    let candidates = swatches.iter().enumerate().filter_map(|(i, s)| {
        let index = s.merged.unwrap_or(i);
        let target = swatches.get(index)?;
        (target.merged.is_none() && (all_off || (!s.off && !target.off)))
            .then(|| (index, s.source.map(f64::from)))
    });
    Some([
        PaletteMatcher::nearest([0.; 3], candidates.clone())?,
        PaletteMatcher::nearest([255.; 3], candidates)?,
    ])
}

pub(super) struct PaletteMatcher {
    pub(super) colours: Vec<[f64; 3]>,
}

impl PaletteMatcher {
    pub(super) fn get(&self, c: [f64; 3]) -> usize {
        Self::nearest(c, self.colours.iter().copied().enumerate()).unwrap_or(0)
    }
    fn nearest(c: [f64; 3], candidates: impl Iterator<Item = (usize, [f64; 3])>) -> Option<usize> {
        let c = c.map(|v| v.clamp(0., 255.));
        let mut best = (f64::INFINITY, None);
        for (i, p) in candidates {
            let rm = (c[0] + p[0]) / 512.;
            let d = (2. + rm) * (c[0] - p[0]).powi(2)
                + 4. * (c[1] - p[1]).powi(2)
                + (3. - rm) * (c[2] - p[2]).powi(2);
            if d < best.0 {
                best = (d, Some(i));
            }
        }
        best.1
    }
}

pub(super) struct InkPair {
    light: usize,
    dark: usize,
    share: f64,
}

impl InkPair {
    pub(super) fn at(&self, threshold: f64) -> usize {
        if threshold < self.share {
            self.light
        } else {
            self.dark
        }
    }
}

impl PaletteMatcher {
    pub(super) fn pair(&self, c: [f64; 3], strength: f64) -> InkPair {
        let c = c.map(|v| v.clamp(0., 255.));
        let nearest = self.get(c);
        let a = self.colours[nearest];
        if strength == 0. || a == c {
            return InkPair {
                light: nearest,
                dark: nearest,
                share: 0.,
            };
        }
        let delta = [0, 1, 2].map(|j| c[j] - a[j]);
        let weights = [2. + c[0] / 256., 4., 3. - c[0] / 256.];
        let dot = |u: [f64; 3], v: [f64; 3]| {
            weights[0] * u[0] * v[0] + weights[1] * u[1] * v[1] + weights[2] * u[2] * v[2]
        };
        let mut best = dot(delta, delta);
        let (mut other, mut fraction) = (nearest, 0.);
        for (i, b) in self.colours.iter().enumerate() {
            if i == nearest {
                continue;
            }
            let line = [0, 1, 2].map(|j| b[j] - a[j]);
            let len = dot(line, line);
            if len == 0. {
                continue;
            }
            let t = (dot(delta, line) / len).clamp(0., 1.);
            let residual = [0, 1, 2].map(|j| delta[j] - t * line[j]);
            let cost = dot(residual, residual) + 0.001 * t * (1. - t) * len;
            if cost < best {
                best = cost;
                other = i;
                fraction = t;
            }
        }
        let weight = fraction * strength;
        let b = self.colours[other];
        let luminance = |[r, g, b]: [f64; 3]| super::lum(r, g, b);
        let reverse = luminance(a) > luminance(b) || (luminance(a) == luminance(b) && a > b);
        if reverse {
            InkPair {
                light: nearest,
                dark: other,
                share: 1. - weight,
            }
        } else {
            InkPair {
                light: other,
                dark: nearest,
                share: weight,
            }
        }
    }
}

pub fn oklch(c: Rgb) -> [f64; 3] {
    let [l, a, b] = oklab(c.map(f64::from));
    [l, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.)]
}

fn fit_chroma(l: f64, c: f64, hue: f64) -> [f64; 3] {
    let (b, a) = hue.to_radians().sin_cos();
    let lab = |x| [l.clamp(0., 1.), x * a, x * b];
    let (mut lo, mut hi) = (0., c.max(0.));
    for _ in 0..14 {
        let mid = (lo + hi) / 2.;
        if linear_rgb(lab(mid)).iter().all(|v| (0.0..=1.).contains(v)) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lab(lo)
}

pub fn gamut_map(l: f64, c: f64, hue: f64) -> Rgb {
    from_oklab(fit_chroma(l, c, hue))
}

pub struct ChromaRamp([f64; 3]);

impl ChromaRamp {
    pub fn new(lightness: f64, hue: f64) -> Self {
        Self(fit_chroma(lightness, 0.4, hue))
    }

    pub fn max_chroma(&self) -> f64 {
        self.0[1].hypot(self.0[2])
    }

    pub fn rgb(&self, fraction: f64) -> Rgb {
        let [l, a, b] = self.0;
        let t = fraction.clamp(0., 1.);
        from_oklab([l, a * t, b * t])
    }
}

pub(crate) fn mix_oklab(a: Rgb, b: Rgb, t: f64) -> Rgb {
    if t <= 0. {
        return a;
    }
    if t >= 1. {
        return b;
    }
    let (p, q) = (oklab(a.map(f64::from)), oklab(b.map(f64::from)));
    from_oklab([0, 1, 2].map(|k| p[k] + (q[k] - p[k]) * t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::Mode;
    #[test]
    fn oklab_round_trip_keeps_greys_neutral() {
        for v in 0..=255u8 {
            let grey = from_oklab(oklab([f64::from(v); 3]));
            assert!(grey.iter().all(|c| c.abs_diff(v) <= 1), "{v}: {grey:?}");
        }
        for c in [[220, 40, 30], [30, 160, 70], [20, 50, 200], [240, 200, 20]] {
            let back = from_oklab(oklab(c.map(f64::from)));
            assert!(
                (0..3).all(|i| back[i].abs_diff(c[i]) <= 2),
                "{c:?}: {back:?}"
            );
        }
    }
    #[test]
    fn adding_a_colour_splits_one_swatch() {
        let pic = crate::files::open(std::path::Path::new("assets/sample.jpg")).unwrap();
        let p = Params {
            mode: Mode::Rgb,
            ..Params::default()
        };
        let clusters = Clusters::new(&adjust(&pic.source, &p.adjustments()));
        let mut last = clusters.palette(2, &[]);
        for n in 3..=64 {
            let next = clusters.palette(n, &[]);
            assert_eq!(next.len(), n);
            let kept = last.iter().filter(|c| next.contains(c)).count();
            assert!(kept >= n - 2, "{n}: kept {kept}");
            last = next;
        }
    }

    #[test]
    fn disabled_inks_survive_resampling_and_leave_an_active_colour() {
        let pic = crate::files::open(std::path::Path::new("assets/sample.jpg")).unwrap();
        let mut p = Params {
            mode: Mode::Indexed,
            colours: 8,
            ..Params::default()
        };
        let small = Clusters::new(&adjust(&pic.source.proxy_to(128), &p.adjustments()));
        let full = Clusters::new(&adjust(&pic.source, &p.adjustments()));
        let ink = small.swatches(&p)[2].source;
        p.disabled_inks.push(ink);
        for count in [8, 12, 2] {
            p.colours = count;
            for clusters in [&small, &full] {
                let inks = clusters.swatches(&p);
                assert_eq!(inks.len(), count);
                assert!(inks.iter().any(|s| s.source == ink && s.off));
                assert!(inks.iter().any(|s| !s.off));
            }
        }
        p.disabled_inks = full.palette(2, &[]);
        assert!(full.swatches(&p).iter().any(|s| !s.off));
    }

    #[test]
    fn locked_colours_replace_only_their_nearest_swatch() {
        let pic = crate::files::open(std::path::Path::new("assets/sample.jpg")).unwrap();
        let p = Params {
            mode: Mode::Rgb,
            ..Params::default()
        };
        let clusters = Clusters::new(&adjust(&pic.source, &p.adjustments()));
        let plain = clusters.palette(8, &[]);
        assert_eq!(clusters.palette(8, &[plain[2], plain[5]]), plain);
        let brand = [1, 2, 250];
        let with = clusters.palette(8, &[brand]);
        assert!(with.contains(&brand) && with.len() == 8);
        assert_eq!(with.iter().filter(|c| plain.contains(c)).count(), 7);
        let many: Vec<Rgb> = (0..5).map(|v| [v * 50; 3]).collect();
        assert_eq!(clusters.palette(3, &many).len(), 5);
    }
}
