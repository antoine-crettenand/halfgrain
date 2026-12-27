use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Print {
    pub enabled: bool,
    pub bypassed: bool,
    pub paper: Rgb,
    pub grain: f64,
    pub fibre: f64,
    pub density: f64,
    pub gain: f64,
    pub softness: f64,
    pub pressure: f64,
    pub dropout: f64,
    pub streaks: f64,
    pub seed: usize,
    pub plates: [[f64; 3]; 4],
    pub drift: f64,
}
impl Default for Print {
    fn default() -> Self {
        Self {
            enabled: false,
            bypassed: false,
            paper: [255; 3],
            grain: 0.,
            fibre: 1.,
            density: 100.,
            gain: 0.,
            softness: 0.,
            pressure: 0.,
            dropout: 0.,
            streaks: 0.,
            seed: 1,
            plates: [[0.; 3]; 4],
            drift: 0.,
        }
    }
}
impl Print {
    pub fn present(&self) -> bool {
        self.enabled || self.bypassed
    }

    pub(crate) fn sanitise(&mut self) {
        for x in [
            &mut self.grain,
            &mut self.gain,
            &mut self.softness,
            &mut self.pressure,
            &mut self.dropout,
            &mut self.streaks,
            &mut self.drift,
        ] {
            *x = x.clamp(0., 100.);
        }
        self.density = self.density.clamp(0., 200.);
        self.fibre = self.fibre.clamp(0.25, 12.);
        for row in &mut self.plates {
            for x in row {
                *x = x.clamp(-60., 60.);
            }
        }
        self.seed = self.seed.min(99999);
    }
}

pub const STOCKS: [(&str, Rgb, f64, f64); 7] = [
    ("Smooth white", [255, 255, 255], 0., 1.),
    ("Ivory", [250, 244, 222], 12., 1.5),
    ("Newsprint", [218, 213, 193], 32., 1.),
    ("Uncoated", [243, 241, 232], 21., 1.5),
    ("Recycled", [209, 202, 181], 48., 2.),
    ("Kraft", [193, 149, 99], 42., 2.5),
    ("Cotton", [249, 247, 240], 25., 3.),
];

pub(super) fn composite(
    p: &Params,
    plate: Option<(&[u8], &[u32; 16])>,
    pixels: &mut [u32],
    w: usize,
    cover: (usize, usize),
) {
    let s = &p.print;
    let h = pixels.len() / w;
    let sx = cover.0 as f64 / w as f64;
    let sy = cover.1 as f64 / h as f64;
    let unit = cover.0.max(cover.1) as f64 / BASE_SIDE as f64;
    let seed = (s.seed % 100000) as i64 * 7919;
    let transforms = s
        .plates
        .map(|[x, y, deg]| (x * unit, y * unit, deg.to_radians().sin_cos()));
    let shift = plate.is_some() && (s.drift != 0. || s.plates != [[0.; 3]; 4]) && !p.knockout;
    let registration = plate.filter(|_| shift).map(|(masks, mixes)| Registration {
        masks,
        mixes,
        transforms,
        cover,
        w,
        h,
        sx,
        sy,
    });
    let spread = s.gain > 0. || s.softness > 0.;
    let original = (spread && registration.is_none()).then(|| pixels.to_vec());
    let paper = s.paper.map(|v| v as f64 / 255.);
    pixels.par_chunks_mut(w).enumerate().for_each(|(j, row)| {
        let y = (j as f64 + 0.5) * sy;
        let roller = (y * 0.019 + seed as f64).sin() * s.pressure * 0.0025;
        let offsets = registration.as_ref().map(|_| {
            std::array::from_fn(|k| {
                s.drift * 0.12 * unit * (y * 0.006 + k as f64 * 2. + seed as f64).sin()
            })
        });
        let registered = registration.as_ref().zip(offsets);
        for (i, v) in row.iter_mut().enumerate() {
            let alpha = *v & 0xff000000;
            if alpha == 0 {
                continue;
            }
            let x = (i as f64 + 0.5) * sx;
            let read = |ix, iy| match registered {
                Some((plates, ref drift)) => plates.sample(ix, iy, drift),
                None => original.as_ref().map_or(*v, |src| src[iy * w + ix]),
            };
            let centre = read(i, j);
            let rgb = if spread {
                s.spread(centre, (i, j), (w, h), read)
            } else {
                to_f64(unpack(centre))
            };
            *v = alpha | (s.on_paper(rgb, paper, x, y, seed, roller) & 0xffffff);
        }
    });
}

struct Registration<'a> {
    masks: &'a [u8],
    mixes: &'a [u32; 16],
    transforms: [(f64, f64, (f64, f64)); 4],
    cover: (usize, usize),
    w: usize,
    h: usize,
    sx: f64,
    sy: f64,
}

impl Registration<'_> {
    fn sample(&self, ix: usize, iy: usize, drift: &[f64; 4]) -> u32 {
        let Self {
            masks,
            mixes,
            ref transforms,
            cover,
            w,
            h,
            sx,
            sy,
        } = *self;
        let (u, v) = (
            (ix as f64 + 0.5) * sx - cover.0 as f64 / 2.,
            (iy as f64 + 0.5) * sy - cover.1 as f64 / 2.,
        );
        let mut mask = 0;
        for (k, &(dx, dy, (sin, cos))) in transforms.iter().enumerate() {
            let a = ((u - dx) * cos + (v - dy) * sin + cover.0 as f64 / 2. - drift[k]) / sx;
            let b = ((v - dy) * cos - (u - dx) * sin + cover.1 as f64 / 2.) / sy;
            if a >= 0. && b >= 0. && a < w as f64 && b < h as f64 {
                mask |= masks[b as usize * w + a as usize] & (1 << k);
            }
        }
        mixes[mask as usize]
    }
}

impl Print {
    fn spread(
        &self,
        centre: u32,
        (i, j): (usize, usize),
        (w, h): (usize, usize),
        read: impl Fn(usize, usize) -> u32,
    ) -> [f64; 3] {
        let mut rgb = to_f64(unpack(centre));
        let mut darkest = centre;
        let mut sum = [0.; 3];
        for (a, b) in [
            (i.saturating_sub(1), j),
            ((i + 1).min(w - 1), j),
            (i, j.saturating_sub(1)),
            (i, (j + 1).min(h - 1)),
        ] {
            let mut neighbour = read(a, b);
            if neighbour >> 24 == 0 {
                neighbour = centre;
            }
            if pack_lum(neighbour) < pack_lum(darkest) {
                darkest = neighbour;
            }
            for (out, c) in sum.iter_mut().zip(unpack(neighbour)) {
                *out += c as f64;
            }
        }
        for k in 0..3 {
            rgb[k] += (unpack(darkest)[k] as f64 - rgb[k]) * self.gain * 0.01;
            rgb[k] += (sum[k] * 0.25 - rgb[k]) * self.softness * 0.008;
        }

        rgb
    }
    fn on_paper(
        &self,
        rgb: [f64; 3],
        paper: [f64; 3],
        x: f64,
        y: f64,
        seed: i64,
        roller: f64,
    ) -> u32 {
        let fibre = self.fibre.max(0.25);
        let grain = (hash((x / fibre) as i64 + seed, (y / fibre) as i64) * 0.7
            + hash((x / fibre / 6.) as i64, (y / fibre) as i64 + seed) * 0.3
            - 0.5)
            * self.grain
            * 0.003;
        let wear = hash(x as i64, seed) * self.streaks * 0.005;
        let density = if hash(x as i64 + seed, y as i64 + 199) < self.dropout * 0.01 {
            0.
        } else {
            self.density * 0.01 * (1. + roller - wear)
        };
        let result = std::array::from_fn(|k| {
            let reflect = (rgb[k] / 255.).powf(2.2);
            let ink = (1. - (1. - reflect) * density).clamp(0., 1.);
            (255. * ink.powf(1. / 2.2) * paper[k] * (1. + grain)).clamp(0., 255.)
        });

        pack(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_respects_transparency_and_dropout_preserves_alpha() {
        let mut p = Params::default();
        let render = |params: &Params| {
            let mut px = [0xff000000, 0x80ffffff, 0x00112233, 0xffffffff];
            composite(params, None, &mut px, 4, (4, 1));
            px
        };
        p.print.gain = 100.;
        assert_eq!(render(&p), [0xff000000, 0x80000000, 0x00112233, 0xffffffff]);
        p.print.gain = 0.;
        p.print.softness = 100.;
        assert_eq!(render(&p), [0xff333333, 0x80cccccc, 0x00112233, 0xffffffff]);
        p.print.dropout = 100.;
        p.print.paper = [80, 100, 120];
        assert_eq!(render(&p), [0xff786450, 0x80786450, 0x00112233, 0xff786450]);
    }

    #[test]
    fn registration_moves_only_the_selected_plate_and_respects_knockout() {
        let mut p = Params::default();
        let mixes = std::array::from_fn(|i| 0xff000000 | (i as u32 * 0x10101));
        let masks = [3, 0, 1];
        let original = masks.map(|m| mixes[m as usize]);
        let mut px = original;
        let cover = (BASE_SIDE, BASE_SIDE);
        p.print.plates[0][0] = BASE_SIDE as f64 / 3.;
        composite(&p, Some((&masks, &mixes)), &mut px, 3, cover);
        assert_eq!(px, [mixes[2], mixes[1], mixes[0]]);
        p.knockout = true;
        px = original;
        composite(&p, Some((&masks, &mixes)), &mut px, 3, cover);
        assert_eq!(px, original);
    }
}
