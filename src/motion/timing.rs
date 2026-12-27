use super::Timeline;
use crate::files::Result;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::Arc;

/// A single image-space mask, shared by the timeline, its undo entries and render jobs.
/// Empty storage represents an unpainted field.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TimingMap {
    pub enabled: bool,
    pub delay: i32,
    pub phase: f64,
    #[serde(serialize_with = "write_pixels", deserialize_with = "read_pixels")]
    pixels: Arc<[u8]>,
    #[serde(skip)]
    clock: Option<Clock>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Clock {
    Once {
        before: usize,
        after: usize,
        fps: usize,
    },
    Loop {
        frames: usize,
        fps: usize,
    },
}

fn write_pixels<S: Serializer>(pixels: &[u8], s: S) -> std::result::Result<S::Ok, S::Error> {
    pixels.serialize(s)
}

fn read_pixels<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Arc<[u8]>, D::Error> {
    let mut map = TimingMap::default();
    let pixels = Vec::<u8>::deserialize(d)?;
    if !pixels.is_empty() && pixels.len() != TimingMap::SIZE {
        return Err(serde::de::Error::custom("Invalid field dimensions"));
    }
    map.set_pixels(pixels);
    Ok(map.pixels)
}

impl Default for TimingMap {
    fn default() -> Self {
        Self {
            enabled: true,
            delay: 0,
            phase: 90.,
            pixels: Arc::default(),
            clock: None,
        }
    }
}

impl TimingMap {
    pub const SIDE: usize = 256;
    const SIZE: usize = Self::SIDE * Self::SIDE;

    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub(super) fn validate(&self) -> Result<()> {
        if !(-360.0..=360.).contains(&self.phase) || !(-360..=360).contains(&self.delay) {
            return Err("Invalid field timing".into());
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.pixels.is_empty()
    }

    pub fn active(&self) -> bool {
        self.enabled && !self.is_empty()
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn set_pixels(&mut self, pixels: Vec<u8>) {
        if pixels.len() == Self::SIZE {
            if pixels.iter().all(|&v| v == 0) {
                self.clear();
            } else {
                self.pixels = pixels.into();
            }
        }
    }

    pub fn clear(&mut self) {
        self.pixels = Arc::default();
    }

    /// Sample texel centres, including around the edges of non-square prints.
    pub fn sample(&self, u: f64, v: f64) -> f64 {
        if self.is_empty() {
            return 0.;
        }
        let axis = |uv: f64| {
            let x = (uv * Self::SIDE as f64 - 0.5).clamp(0., (Self::SIDE - 1) as f64);
            let i = x as usize;
            (i, (i + 1).min(Self::SIDE - 1), x - i as f64)
        };
        let (x0, x1, dx) = axis(u);
        let (y0, y1, dy) = axis(v);
        let row = |y| {
            let a = self.pixels[y * Self::SIDE + x0] as f64;
            let b = self.pixels[y * Self::SIDE + x1] as f64;
            a + dx * (b - a)
        };
        let a = row(y0);
        (a + dy * (row(y1) - a)) / 255.
    }

    // Time-independent prints only need to shift their local motion clocks. There
    // is no reason to render multiple complete looks to move one moving screen.
    pub(super) fn at_frame(&self, timeline: &Timeline, frame: usize) -> Self {
        let mut map = self.clone();
        if self.active() && self.delay != 0 && !timeline.composites_looks() {
            map.clock = Some(if timeline.looping() && frame >= timeline.start_frame {
                Clock::Loop {
                    frames: timeline.output_frames().max(1),
                    fps: timeline.fps.max(1),
                }
            } else {
                Clock::Once {
                    before: frame.checked_sub(timeline.start_frame).unwrap_or(frame),
                    after: timeline.frames.saturating_sub(1).saturating_sub(frame),
                    fps: timeline.fps.max(1),
                }
            });
        }
        map
    }

    pub fn phase_for(&self, weight: f64, speed: f64) -> f64 {
        let shift = match self.clock {
            Some(Clock::Once { before, after, fps }) => {
                (-(self.delay as f64) * weight).clamp(-(before as f64), after as f64) * speed
                    / fps as f64
            }
            Some(Clock::Loop { frames, fps }) if speed != 0. => {
                let cycles = (speed.abs() * frames as f64 / fps as f64).round().max(1.);
                -(self.delay as f64) * weight * speed.signum() * cycles / frames as f64
            }
            _ => 0.,
        };
        weight * self.phase / 360. + shift
    }

    fn transform(&mut self, f: impl Fn(f32, f32) -> u8) {
        let mut data = Vec::with_capacity(Self::SIZE);
        let centre = |i| (i as f32 + 0.5) / Self::SIDE as f32;
        for y in 0..Self::SIDE {
            for x in 0..Self::SIDE {
                data.push(f(centre(x), centre(y)));
            }
        }
        self.set_pixels(data);
    }

    pub fn translate(&mut self, [dx, dy]: [f32; 2]) {
        if self.is_empty() || [dx, dy] == [0., 0.] {
            return;
        }
        let original = self.clone();
        self.transform(|x, y| {
            let (u, v) = (x - dx, y - dy);
            if (0.0..=1.).contains(&u) && (0.0..=1.).contains(&v) {
                (255. * original.sample(u.into(), v.into())).round() as u8
            } else {
                0
            }
        });
    }

    pub fn gradient(&mut self, from: [f32; 2], to: [f32; 2], aspect: f32) {
        let line = Segment::new(from, to, aspect);
        if line.length_sq > 0. {
            self.transform(|x, y| (line.project(x, y).0 * 255.).round() as u8);
        }
    }

    /// Paint a capsule between pointer samples. Max/min blending makes the brush
    /// footprint independent of the pointer event rate, even along soft edges.
    pub fn paint(
        &mut self,
        from: [f32; 2],
        to: [f32; 2],
        aspect: f32,
        radius: f32,
        softness: f32,
        erase: bool,
    ) {
        if radius <= 0. || (self.is_empty() && erase) {
            return;
        }
        let line = Segment::new(from, to, aspect);
        let radius = radius.max(0.75 / Self::SIDE as f32);
        let span = |k: usize| {
            let r = radius / line.scale[k];
            let left = ((from[k].min(to[k]) - r) * Self::SIDE as f32) as usize;
            let right = ((from[k].max(to[k]) + r) * Self::SIDE as f32).ceil() as usize;
            left..right.min(Self::SIDE)
        };
        if self.is_empty() {
            self.pixels = vec![0; Self::SIZE].into();
        }
        let pixels = Arc::make_mut(&mut self.pixels);
        let fade = softness.clamp(0., 1.).max(f32::EPSILON) * radius;
        let centre = |i| (i as f32 + 0.5) / Self::SIDE as f32;
        for y in span(1) {
            for x in span(0) {
                let distance = line.project(centre(x), centre(y)).1;
                let t = ((radius - distance) / fade).clamp(0., 1.);
                let value = (255. * t * t * (3. - 2. * t)).round() as u8;
                let p = &mut pixels[y * Self::SIDE + x];
                *p = if erase {
                    (*p).min(255 - value)
                } else {
                    (*p).max(value)
                };
            }
        }
        if pixels.iter().all(|&v| v == 0) {
            self.clear();
        }
    }
}

impl Timeline {
    /// A motion-only delay uses the continuous clock above. Changes to keyed
    /// settings and spatial macros need samples of several finished prints.
    pub fn mixes_field_samples(&self) -> bool {
        self.timing.active()
            && (self.has_field_macros()
                || (self.timing.delay != 0
                    && ((self.animate_seed && !self.looping())
                        || self.has_variations()
                        || self.palette.keys.len() > 1
                        || self
                            .macros
                            .iter()
                            .any(|m| !m.targets.is_empty() && m.keys.len() > 1))))
    }

    pub fn composites_looks(&self) -> bool {
        self.has_variations() || self.mixes_field_samples()
    }

    pub(super) fn local_frame(&self, frame: usize, weight: f64) -> usize {
        let start = if frame < self.start_frame {
            0
        } else {
            self.start_frame as i64
        };
        let target = frame as i64 - (self.timing.delay as f64 * weight).round() as i64;
        if self.looping() && frame >= self.start_frame {
            (start + (target - start).rem_euclid(self.output_frames().max(1) as i64)) as usize
        } else {
            target.clamp(start, self.frames.saturating_sub(1) as i64) as usize
        }
    }
}

struct Segment {
    from: [f32; 2],
    scale: [f32; 2],
    delta: [f32; 2],
    length_sq: f32,
}

impl Segment {
    fn new(from: [f32; 2], to: [f32; 2], aspect: f32) -> Self {
        let scale = [aspect.max(1.), (1. / aspect).max(1.)];
        let delta = [(to[0] - from[0]) * scale[0], (to[1] - from[1]) * scale[1]];
        Self {
            from,
            scale,
            delta,
            length_sq: delta[0] * delta[0] + delta[1] * delta[1],
        }
    }

    fn project(&self, x: f32, y: f32) -> (f32, f32) {
        let [dx, dy] = self.delta;
        let x = (x - self.from[0]) * self.scale[0];
        let y = (y - self.from[1]) * self.scale[1];
        let t = ((x * dx + y * dy) / self.length_sq.max(f32::EPSILON)).clamp(0., 1.);
        let (u, v) = (x - t * dx, y - t * dy);
        (t, (u * u + v * v).sqrt())
    }
}
