use super::Property;
use crate::engine;
use crate::params::{Mode, Params, Rgb, Swatch, sync_merged_swatches};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ease {
    Linear,
    In,
    Out,
    #[default]
    InOut,
    Hold,
}

impl Ease {
    pub const ALL: [Ease; 5] = [Ease::Linear, Ease::In, Ease::Out, Ease::InOut, Ease::Hold];
    pub fn label(self) -> &'static str {
        match self {
            Ease::Linear => "Linear",
            Ease::In => "Ease in",
            Ease::Out => "Ease out",
            Ease::InOut => "Ease in-out",
            Ease::Hold => "Hold",
        }
    }
    fn apply(self, t: f64) -> f64 {
        match self {
            Ease::Linear => t,
            Ease::In => t * t * t,
            Ease::Out => 1. - (1. - t).powi(3),
            Ease::InOut => t * t * (3. - 2. * t),
            Ease::Hold => 0.,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Once,
    Loop,
    PingPong,
}

impl Repeat {
    pub const ALL: [Repeat; 3] = [Repeat::Once, Repeat::Loop, Repeat::PingPong];
    pub fn label(self) -> &'static str {
        match self {
            Repeat::Once => "Once",
            Repeat::Loop => "Loop",
            Repeat::PingPong => "Ping-pong",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Track {
    pub property: Property,
    pub ease: Ease,
    pub repeat: Repeat,
    pub keys: BTreeMap<usize, f64>,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            property: Property::Size,
            ease: Ease::default(),
            repeat: Repeat::Once,
            keys: BTreeMap::new(),
        }
    }
}

impl Track {
    pub fn new(property: Property) -> Self {
        Self {
            property,
            ..Self::default()
        }
    }

    pub fn record(&mut self, params: &Params, frame: usize) {
        if let Some(value) = self.property.get(params) {
            self.keys.insert(frame, value);
        }
    }

    pub fn value(&self, frame: usize) -> Option<f64> {
        self.sample(frame, None)
    }

    pub(super) fn sample(&self, frame: usize, period: Option<(usize, usize)>) -> Option<f64> {
        let (a, b, t) = segment(
            &self.keys,
            self.ease,
            self.repeat,
            frame,
            period,
            PartialEq::eq,
        )?;
        Some(a * (1. - t) + b * t)
    }
}

impl Repeat {
    fn frame(self, frame: usize, first: usize, last: usize) -> usize {
        if frame <= last || first == last {
            return frame.clamp(first, last);
        }
        let span = last - first;
        let elapsed = frame - first;
        match self {
            Self::Once => last,
            Self::Loop => first + elapsed % span,
            Self::PingPong => {
                let phase = elapsed % (2 * span);
                first + phase.min(2 * span - phase)
            }
        }
    }
}

pub(super) fn segment<T>(
    keys: &BTreeMap<usize, T>,
    ease: Ease,
    repeat: Repeat,
    frame: usize,
    period: Option<(usize, usize)>,
    same: impl FnOnce(&T, &T) -> bool,
) -> Option<(&T, &T, f64)> {
    let frame = if let Some((start, end)) = period {
        let mut active = keys.range(start..end);
        let Some((&head, initial)) = active.next() else {
            // Repeat is inactive inside a seamless loop, even when trimmed
            // past the last key. Hold the value left by that key.
            let (_, prior) = keys.range(..start).next_back()?;
            return Some((prior, prior, 0.));
        };
        let Some((&last, closing)) = active.next_back() else {
            return Some((initial, initial, 0.));
        };
        // A matching closing key sits one tick beyond the last rendered frame.
        if head == start && last + 1 == end && same(initial, closing) {
            let (&i, a) = active.next_back().unwrap_or((&head, initial));
            if frame >= i {
                return Some((
                    a,
                    closing,
                    ease.apply((frame - i) as f64 / (end - i) as f64),
                ));
            }
        } else if !(head..=last).contains(&frame) {
            let n = end - start;
            let elapsed = (frame + n - last) % n;
            return Some((
                closing,
                initial,
                ease.apply(elapsed as f64 / (n + head - last) as f64),
            ));
        }
        frame
    } else {
        repeat.frame(frame, *keys.first_key_value()?.0, *keys.last_key_value()?.0)
    };
    let (&i, a) = keys.range(..=frame).next_back()?;
    if frame == i {
        return Some((a, a, 0.));
    }
    let (&j, b) = keys.range(frame..).next()?;
    Some((a, b, ease.apply((frame - i) as f64 / (j - i) as f64)))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PaletteTrack {
    pub ease: Ease,
    pub repeat: Repeat,
    pub keys: BTreeMap<usize, Vec<Swatch>>,
    pub recolour: bool,
}

impl PaletteTrack {
    pub fn value(&self, frame: usize) -> Option<Vec<Swatch>> {
        self.sample(frame, None)
    }

    fn reference(&self) -> Option<Vec<Rgb>> {
        if !self.recolour {
            return None;
        }
        let (_, first) = self.keys.first_key_value()?;
        Some(first.iter().take(256).map(|s| s.print).collect())
    }

    pub(super) fn apply(&self, p: &mut Params, frame: usize, period: Option<(usize, usize)>) {
        if p.mode == Mode::Indexed
            && let Some(inks) = self.sample(frame, period)
        {
            // Both split passes share the palette. Each resolves its own overlaps.
            p.recolour_reference = self.reference();
            p.palette = Some(inks);
        }
    }

    fn sample(&self, frame: usize, period: Option<(usize, usize)>) -> Option<Vec<Swatch>> {
        let (a, b, t) = segment(
            &self.keys,
            self.ease,
            self.repeat,
            frame,
            period,
            PartialEq::eq,
        )?;
        let mut inks = if self.recolour {
            let mut inks = self.keys.first_key_value()?.1.clone();
            for (i, ink) in inks.iter_mut().enumerate() {
                let colour = |key: &[Swatch]| key.get(i).map_or(ink.print, |s| s.print);
                ink.print = engine::mix_oklab(colour(a), colour(b), t);
            }
            inks
        } else {
            let near = if t < 0.5 { a } else { b };
            near.iter()
                .enumerate()
                .map(|(i, s)| match (a.get(i), b.get(i)) {
                    (Some(x), Some(y)) => Swatch {
                        source: engine::mix_oklab(x.source, y.source, t),
                        print: engine::mix_oklab(x.print, y.print, t),
                        ..s.clone()
                    },
                    _ => s.clone(),
                })
                .collect()
        };
        sync_merged_swatches(&mut inks);
        Some(inks)
    }
}
