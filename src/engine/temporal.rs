use super::*;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_1_SQRT_2, TAU};

mod inks;
pub use inks::MotionInks;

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

    fn description(self) -> (&'static str, &'static str) {
        match self {
            Self::Off => ("Off", "The dots only move with the picture"),
            Self::Roll => (
                "Roll",
                "Bands roll down the picture, like a drifting TV picture",
            ),
            Self::Drift => ("Drift", "Waves travel across the picture along an angle"),
            Self::Ripple => ("Ripple", "Rings spread out from the centre"),
            Self::Crawl => ("Crawl", "Fine grain travels diagonally through the dots"),
            Self::Shimmer => ("Shimmer", "Fine grain glints and fades in place"),
            Self::Pulse => ("Pulse", "The dots pulse lighter and darker together"),
            Self::Beam => (
                "Beam",
                "A bright scan line sweeps down, like a tube screen refreshing",
            ),
        }
    }

    pub fn label(self) -> &'static str {
        self.description().0
    }

    pub fn hint(self) -> &'static str {
        self.description().1
    }

    pub fn preview(self, time: f64) -> [u8; 48 * 48] {
        let t = Temporal {
            kind: self,
            scale: 34.,
            amount: 40.,
            ..Temporal::default()
        };
        let field = Wobble::field(t, time, 48, 48);
        let bayer = patterns::Matrix::bayer8();
        std::array::from_fn(|i| {
            let (x, y) = (i % 48, i / 48);
            let tone = 0.22 + x as f64 / 86. + field.at(x, y);
            if tone >= bayer.at(x, y) { 219 } else { 35 }
        })
    }

    pub fn has_angle(self) -> bool {
        self == Self::Drift
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MotionSettings {
    pub kind: MotionKind,
    pub amount: f64,
    pub scale: f64,
    pub speed: f64,
    pub angle: f64,
}

impl Default for MotionSettings {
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

impl MotionSettings {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn sanitise(&mut self) {
        let fix = |v: &mut f64, lo: f64, hi: f64, d: f64| {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { d };
        };
        let d = Self::default();
        fix(&mut self.amount, 0., 100., d.amount);
        fix(&mut self.scale, 0.5, 100., d.scale);
        fix(&mut self.speed, -4., 4., d.speed);
        fix(&mut self.angle, -360., 360., d.angle);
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
    #[serde(skip_serializing_if = "MotionSettings::is_default")]
    pub other: MotionSettings,
    /// Fitted loop time for the second speed. Both sides share ordinary time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_time: Option<f64>,
    #[serde(skip_serializing_if = "MotionInks::is_empty")]
    pub inks: MotionInks,
}

impl Default for Temporal {
    fn default() -> Self {
        let MotionSettings {
            kind,
            amount,
            scale,
            speed,
            angle,
        } = MotionSettings::default();
        Self {
            kind,
            amount,
            scale,
            speed,
            angle,
            other: Default::default(),
            other_time: None,
            inks: Default::default(),
        }
    }
}

impl Temporal {
    pub fn settings(&self, second: bool) -> MotionSettings {
        if second {
            return self.other;
        }
        MotionSettings {
            kind: self.kind,
            amount: self.amount,
            scale: self.scale,
            speed: self.speed,
            angle: self.angle,
        }
    }

    pub fn set_settings(&mut self, second: bool, settings: MotionSettings) {
        if second {
            self.other = settings;
        } else {
            self.kind = settings.kind;
            self.amount = settings.amount;
            self.scale = settings.scale;
            self.speed = settings.speed;
            self.angle = settings.angle;
        }
    }

    pub fn enabled(&self, mode: Mode) -> bool {
        self.kind != MotionKind::Off
            || (self.inks.filtered(mode) && self.other.kind != MotionKind::Off)
    }

    pub(crate) fn sanitise(&mut self) {
        self.inks.sanitise();
        let mut primary = self.settings(false);
        primary.sanitise();
        self.set_settings(false, primary);
        self.other.sanitise();
        self.other_time = self.other_time.filter(|v| v.is_finite() && *v >= 0.);
    }

    fn active(&self) -> bool {
        self.kind != MotionKind::Off && self.amount > 0.
    }
}

pub(super) struct Wobble {
    t: MotionSettings,
    phase: f64,
    wavelength: f64,
    grain_frequency: f64,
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
        let t = t.settings(false);
        let long = w.max(h) as f64;
        let wavelength = (t.scale / 100. * long).max(1.);
        let cycles = time * t.speed;
        let phase = match t.kind {
            MotionKind::Crawl | MotionKind::Shimmer => cycles.fract(),
            _ => cycles,
        };
        let (sin, cos) = if t.kind == MotionKind::Shimmer {
            (phase * TAU).sin_cos()
        } else {
            t.angle.to_radians().sin_cos()
        };
        Self {
            t,
            phase,
            wavelength,
            // Keep grain near the dot scale, even on a coarse dither grid.
            grain_frequency: 1. / (1. + wavelength / 96.),
            w: w as f64,
            h: h as f64,
            cos,
            sin,
        }
    }

    pub(super) fn at(&self, x: usize, y: usize) -> f64 {
        let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
        let l = self.wavelength;
        let m = match self.t.kind {
            MotionKind::Off => 0.,
            MotionKind::Roll => (TAU * (fy / l - self.phase)).sin(),
            MotionKind::Drift => (TAU * ((fx * self.cos + fy * self.sin) / l - self.phase)).sin(),
            MotionKind::Ripple => {
                let r = ((fx - self.w / 2.).powi(2) + (fy - self.h / 2.).powi(2)).sqrt();
                (TAU * (r / l - self.phase)).sin()
            }
            MotionKind::Crawl => self.crawl(fx, fy),
            MotionKind::Shimmer => self.shimmer(fx, fy),
            MotionKind::Pulse => (TAU * self.phase).sin(),
            MotionKind::Beam => {
                let pos = self.phase.rem_euclid(1.) * (self.h + 2. * l) - l;
                let d = (fy - pos) / (l / 2.);
                2. * (-d * d).exp() - 0.25
            }
        };
        m * self.t.amount / 100.
    }

    fn crawl(&self, x: f64, y: f64) -> f64 {
        const PERIOD: i64 = 8;
        let along = (x + y) * 0.5 * self.grain_frequency + self.phase * PERIOD as f64;
        let across = (x - y) * 0.5 * self.grain_frequency;
        // Subtract a shifted copy so every diagonal averages to zero over a cycle.
        patterns::interpolate_noise(along, across, |i, j| {
            hash(i.rem_euclid(PERIOD), j) - hash((i + 3).rem_euclid(PERIOD), j)
        })
    }

    fn shimmer(&self, x: f64, y: f64) -> f64 {
        let u = x * self.grain_frequency;
        let v = y * self.grain_frequency;
        // Rotate between independent textures at constant power. Each dot peaks at its own time.
        let a = patterns::noise(0.8 * u + 0.6 * v, 0.8 * v - 0.6 * u, 0) * 2. - 1.;
        let b = patterns::noise(0.8 * u - 0.6 * v, 0.8 * v + 0.6 * u, 1) * 2. - 1.;
        (a * self.cos + b * self.sin) * FRAC_1_SQRT_2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grain_does_not_leave_a_stationary_pattern_over_a_cycle() {
        for kind in [MotionKind::Crawl, MotionKind::Shimmer] {
            let t = Temporal {
                kind,
                ..Temporal::default()
            };
            let mut average = [0.; 64];
            for frame in 0..48 {
                let f = Wobble::field(t, f64::from(frame) / 24., 1920, 1080);
                for (x, mean) in average.iter_mut().enumerate() {
                    *mean += f.at(x, 6) / 48.;
                }
            }
            assert!(average.iter().all(|v| v.abs() < 0.001), "{kind:?}");
        }
    }

    #[test]
    fn grain_does_not_pulse_or_pause_at_the_loop_seam() {
        for kind in [MotionKind::Crawl, MotionKind::Shimmer] {
            let t = Temporal {
                kind,
                ..Temporal::default()
            };
            let mut changes = [0.; 48];
            let mut previous = Wobble::field(t, 0., 1920, 1080);
            for (frame, change) in changes.iter_mut().enumerate() {
                let next = Wobble::field(t, (frame + 1) as f64 / 24., 1920, 1080);
                for x in 0..1920 {
                    *change += (next.at(x, 71) - previous.at(x, 71)).abs();
                }
                previous = next;
            }
            let mean = changes.iter().sum::<f64>() / changes.len() as f64;
            assert!(mean > 0.);
            assert!(
                changes.iter().all(|v| (v / mean - 1.).abs() < 0.15),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn grain_varies_from_dot_to_dot_on_both_axes() {
        for kind in [MotionKind::Crawl, MotionKind::Shimmer] {
            let t = Temporal {
                kind,
                ..Temporal::default()
            };
            let f = Wobble::field(t, 0., 1920, 1080);
            for (dx, dy) in [(1, 0), (0, 1)] {
                let changes = (0..256)
                    .filter(|&i| f.at(i * dx, i * dy) != f.at((i + 1) * dx, (i + 1) * dy))
                    .count();
                assert!(changes > 240, "{kind:?} changed only {changes} times");
            }
        }
    }

    #[test]
    fn reversing_speed_retraces_the_grain_across_the_loop_seam() {
        for kind in [MotionKind::Crawl, MotionKind::Shimmer] {
            let frame = |speed, time| {
                Wobble::field(
                    Temporal {
                        kind,
                        speed,
                        ..Temporal::default()
                    },
                    time,
                    1920,
                    1080,
                )
            };
            for i in 0..=24 {
                let time = f64::from(i) / 24.;
                let forward = frame(1., 1. - time);
                let backward = frame(-1., time);
                for x in 0..64 {
                    assert!((forward.at(x, 17) - backward.at(x, 17)).abs() < 1e-10);
                }
            }
        }
    }

    #[test]
    fn crawl_carries_the_texture_diagonally() {
        let t = Temporal {
            kind: MotionKind::Crawl,
            ..Temporal::default()
        };
        // At this scale a diagonal advances by one dot in three frames at 24 fps.
        let initial = Wobble::field(t, 0., 1200, 800);
        let later = Wobble::field(t, 3. / 24., 1200, 800);
        for x in 0..64 {
            assert_eq!(later.at(x, 8), initial.at(x + 1, 9));
        }
    }

    #[test]
    fn grain_repeats_even_at_large_whole_cycle_offsets() {
        for kind in [MotionKind::Crawl, MotionKind::Shimmer] {
            assert_eq!(kind.preview(1e20), kind.preview(0.));
        }
    }

    #[test]
    fn grain_tiles_match_their_reference_previews() {
        for (kind, label, reference) in [
            (MotionKind::Crawl, "Crawl", 0x20a2df1f),
            (MotionKind::Shimmer, "Shimmer", 0x4fe4c3e1),
        ] {
            assert_eq!(kind.label(), label);
            assert!(kind.hint().len() > label.len());
            assert_eq!(crc32fast::hash(&kind.preview(0.375)), reference, "{kind:?}");
        }
    }

    #[test]
    fn thumbnail_lights_a_dot_at_its_bayer_threshold() {
        // The Bayer rank at (25, 7) is 32/64. Bring the preview ramp to exactly half tone.
        let shift = 0.5_f64 - (0.22 + 25. / 86.);
        let time = (shift / 0.4).asin() / std::f64::consts::PI;
        let dot = |time| MotionKind::Pulse.preview(time)[7 * 48 + 25];
        assert_eq!(dot(time - 0.001), 35);
        assert_eq!(dot(time), 219);
    }

    #[test]
    fn motion_thumbnail_midtones_disperse_dots_instead_of_clustering_them() {
        let tile = MotionKind::Off.preview(0.);
        for rows in tile.as_chunks::<96>().0 {
            for x in (20..28).step_by(2) {
                let lit = [x, x + 1, x + 48, x + 49]
                    .into_iter()
                    .filter(|&i| rows[i] == 219)
                    .count();
                assert!((1..=3).contains(&lit), "solid 2×2 block in a midtone");
            }
        }
    }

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
