use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotionKind {
    #[default]
    Off,
    Roll,
    Drift,
    Ripple,
    Crawl,
    Shimmer,
    Pulse,
    Beam,
}

impl MotionKind {
    pub const ALL: [MotionKind; 8] = [
        MotionKind::Off,
        MotionKind::Roll,
        MotionKind::Drift,
        MotionKind::Ripple,
        MotionKind::Crawl,
        MotionKind::Shimmer,
        MotionKind::Pulse,
        MotionKind::Beam,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Roll => "Roll",
            Self::Drift => "Drift",
            Self::Ripple => "Ripple",
            Self::Crawl => "Crawl",
            Self::Shimmer => "Shimmer",
            Self::Pulse => "Pulse",
            Self::Beam => "Beam",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Self::Off => "The dots only move with the picture",
            Self::Roll => "Bands roll down the picture, like a drifting TV picture",
            Self::Drift => "Waves travel across the picture along an angle",
            Self::Ripple => "Rings spread out from the centre",
            Self::Crawl => "An ordered pattern marches diagonally through the dots",
            Self::Shimmer => "Patches of grain flicker on and off",
            Self::Pulse => "The whole picture breathes lighter and darker",
            Self::Beam => "A bright scan line sweeps down, like a tube screen refreshing",
        }
    }
    pub fn preview(self, time: f64) -> [u8; 48 * 48] {
        let t = Temporal {
            kind: self,
            scale: 34.,
            amount: 40.,
            ..Temporal::default()
        };
        let field = Wobble::field(t, time, 48, 48);
        std::array::from_fn(|i| {
            let (x, y) = (i % 48, i / 48);
            let tone = 0.22 + x as f64 / 86. + field.at(x, y);
            if tone > bayer8(x as i64, y as i64) {
                219
            } else {
                35
            }
        })
    }

    pub fn has_angle(self) -> bool {
        self == Self::Drift
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Temporal {
    pub kind: MotionKind,
    pub amount: f64,
    pub scale: f64,
    pub speed: f64,
    pub angle: f64,
}

impl Default for Temporal {
    fn default() -> Self {
        Self {
            kind: MotionKind::Off,
            amount: 30.,
            scale: 8.,
            speed: 0.5,
            angle: 30.,
        }
    }
}

impl Temporal {
    pub(crate) fn sanitise(&mut self) {
        let fix = |v: &mut f64, lo: f64, hi: f64, d: f64| {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { d };
        };
        let d = Self::default();
        fix(&mut self.amount, 0., 100., d.amount);
        fix(&mut self.scale, 0.5, 100., d.scale);
        fix(&mut self.speed, -4., 4., d.speed);
        fix(&mut self.angle, -360., 360., d.angle);
    }

    fn active(&self) -> bool {
        self.kind != MotionKind::Off && self.amount > 0.
    }
}

pub(super) struct Wobble {
    t: Temporal,
    phase: f64,
    wavelength: f64,
    w: f64,
    h: f64,
    cos: f64,
    sin: f64,
}

impl Wobble {
    pub(super) fn new(p: &Params, w: usize, h: usize) -> Option<Self> {
        let t = p.temporal;
        if !t.active() || w == 0 || h == 0 {
            return None;
        }
        Some(Self::field(t, p.time, w, h))
    }

    fn field(t: Temporal, time: f64, w: usize, h: usize) -> Self {
        let long = w.max(h) as f64;
        Self {
            t,
            phase: time * t.speed,
            wavelength: (t.scale / 100. * long).max(1.),
            w: w as f64,
            h: h as f64,
            cos: t.angle.to_radians().cos(),
            sin: t.angle.to_radians().sin(),
        }
    }

    pub(super) fn at(&self, x: usize, y: usize) -> f64 {
        use std::f64::consts::TAU;
        let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
        let l = self.wavelength;
        let step = (self.phase * 8.).floor();
        let m = match self.t.kind {
            MotionKind::Off => 0.,
            MotionKind::Roll => (TAU * (fy / l - self.phase)).sin(),
            MotionKind::Drift => (TAU * ((fx * self.cos + fy * self.sin) / l - self.phase)).sin(),
            MotionKind::Ripple => {
                let r = ((fx - self.w / 2.).powi(2) + (fy - self.h / 2.).powi(2)).sqrt();
                (TAU * (r / l - self.phase)).sin()
            }
            MotionKind::Crawl => {
                let cell = (l / 8.).max(1.);
                let s = step as i64;
                let cx = (fx / cell).floor() as i64 + s;
                let cy = (fy / cell).floor() as i64 + s;
                bayer8(cx, cy) * 2. - 1.
            }
            MotionKind::Shimmer => {
                let cell = (l / 4.).max(1.);
                let (cx, cy) = ((fx / cell).floor() as i64, (fy / cell).floor() as i64);
                hash(cx + step as i64 * 7919, cy - step as i64 * 104_729) * 2. - 1.
            }
            MotionKind::Pulse => (TAU * self.phase).sin(),
            MotionKind::Beam => {
                let pos = self.phase.rem_euclid(1.) * (self.h + 2. * l) - l;
                let d = (fy - pos) / (l / 2.);
                2. * (-d * d).exp() - 0.25
            }
        };
        m * self.t.amount / 100.
    }
}

fn bayer8(x: i64, y: i64) -> f64 {
    let (x, y) = (x.rem_euclid(8) as u32, y.rem_euclid(8) as u32);
    let mut v = 0;
    for bit in (0..3).rev() {
        let (xb, yb) = ((x >> bit) & 1, (y >> bit) & 1);
        v = v * 4 + ((xb ^ yb) << 1 | yb);
    }
    (f64::from(v) + 0.5) / 64.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_previews_animate_except_off() {
        for kind in MotionKind::ALL {
            let initial = kind.preview(0.);
            assert!(initial.contains(&35) && initial.contains(&219));
            assert_eq!(
                initial == kind.preview(0.5),
                kind == MotionKind::Off,
                "{kind:?}"
            );
        }
    }

    #[test]
    fn motion_fields_are_repeatable_and_move_with_time() {
        let mut p = Params::default();
        assert!(Wobble::new(&p, 32, 32).is_none());
        for kind in MotionKind::ALL.into_iter().skip(1) {
            p.temporal.kind = kind;
            let field = |time| {
                let mut params = p.clone();
                params.time = time;
                let wobble = Wobble::new(&params, 32, 32).unwrap();
                (0..32).map(|i| wobble.at(i, 31 - i)).collect::<Vec<_>>()
            };
            assert_ne!(field(0.), field(0.75), "{kind:?}");
            assert_eq!(field(0.75), field(0.75));
        }
    }
}
