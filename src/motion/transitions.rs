use super::{Ease, Output, Params, Repeat, Timeline, segment};
use crate::project::Variation;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    #[default]
    Darks,
    Lights,
    Detail,
    Scatter,
    Sweep,
    Radial,
}

impl TransitionKind {
    pub const ALL: [Self; 6] = [
        Self::Darks,
        Self::Lights,
        Self::Detail,
        Self::Scatter,
        Self::Sweep,
        Self::Radial,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Darks => "Darks first",
            Self::Lights => "Lights first",
            Self::Detail => "Detail first",
            Self::Scatter => "Scatter",
            Self::Sweep => "Sweep",
            Self::Radial => "Radial",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TransitionSettings {
    pub kind: TransitionKind,
    pub size: usize,
    pub angle: f64,
    pub centre: [f64; 2],
}

impl Default for TransitionSettings {
    fn default() -> Self {
        Self {
            kind: TransitionKind::default(),
            size: 8,
            angle: 0.,
            centre: [50.; 2],
        }
    }
}

impl TransitionSettings {
    pub(super) fn valid(self) -> bool {
        (1..=64).contains(&self.size)
            && (-180.0..=180.0).contains(&self.angle)
            && self.centre.iter().all(|v| (0.0..=100.0).contains(v))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TransitionTrack {
    pub keys: BTreeMap<usize, Variation>,
    pub ease: Ease,
    pub repeat: Repeat,
    pub settings: TransitionSettings,
}

impl TransitionTrack {
    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// One clock for an ordinary transition, several for a spatially timed print.
pub struct VariationFrame {
    pub(crate) samples: Vec<Looks>,
    pub(crate) settings: TransitionSettings,
}

#[derive(PartialEq)]
pub(crate) struct Looks {
    pub(crate) first: Params,
    pub(crate) second: Option<Params>,
    pub(crate) progress: f64,
}

impl VariationFrame {
    pub fn single_look(mut self) -> Option<Params> {
        if self.samples.len() != 1 {
            return None;
        }
        let pair = self.samples.pop()?;
        pair.second.is_none().then_some(pair.first)
    }
}

impl Timeline {
    pub fn has_variations(&self) -> bool {
        !self.transitions.keys.is_empty()
    }

    fn variation_segment(&self, frame: usize) -> Option<(&Variation, &Variation, f64)> {
        let track = &self.transitions;
        if track.keys.is_empty() {
            return None;
        }
        let (frame, period) = self.position(frame);
        let (from, to, t) = segment(
            &track.keys,
            track.ease,
            track.repeat,
            frame,
            period,
            |a, b| a.params == b.params,
        )?;
        let progress = if t > 0. && from.params != to.params {
            t
        } else {
            0.
        };
        Some((from, to, progress))
    }

    pub fn variation_frame(&self, base: &Params, frame: usize) -> Option<VariationFrame> {
        self.composite_frame(base, frame, None)
    }

    pub fn composite_frame(
        &self,
        base: &Params,
        frame: usize,
        inks: Option<&[super::Swatch]>,
    ) -> Option<VariationFrame> {
        if !self.composites_looks() {
            return None;
        }
        // Bound the cost of arbitrarily large delays. Adjacent samples are
        // interleaved on the print grid, without introducing intermediate inks.
        let steps = if !self.timing.active() {
            0
        } else if self.has_field_macros() {
            8
        } else {
            self.timing.delay.unsigned_abs().min(8)
        };
        let samples = (0..=steps)
            .map(|i| {
                let weight = f64::from(i) / f64::from(steps.max(1));
                let local = if steps > 0 {
                    self.local_frame(frame, weight)
                } else {
                    frame
                };
                let mut pair = self.looks(base, local, weight);
                if let Some(inks) = inks
                    && !self.has_variations()
                {
                    pair.first.palette = Some(inks.to_vec());
                }
                pair
            })
            .collect();
        Some(VariationFrame {
            samples,
            settings: self.transitions.settings,
        })
    }

    fn looks(&self, base: &Params, frame: usize, weight: f64) -> Looks {
        let sample = |params: &Params| {
            let mut p = self.sample_with_field(params, frame, weight);
            p.output = Self::variation_output(base.output);
            // Time affects only active motion. Keep still endpoints reusable across seeks.
            if !p.temporal.enabled(p.mode) {
                p.time = 0.;
            }
            p
        };
        let Some((from, to, progress)) = self.variation_segment(frame) else {
            return Looks {
                first: sample(base),
                second: None,
                progress: 0.,
            };
        };
        let first = sample(&from.params);
        let second = (progress > 0.)
            .then(|| sample(&to.params))
            .filter(|p| *p != first);
        Looks {
            first,
            second,
            progress,
        }
    }

    pub(super) fn variation_output(output: Output) -> Output {
        match output {
            Output::Custom { .. } => output,
            _ => Output::Source,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::effects::{Effect, EffectKind, Field};
    use crate::motion::{Macro, Property};

    fn look(kind: EffectKind, id: u32) -> Params {
        Params {
            effects: vec![Effect {
                id,
                ..Effect::new(kind)
            }],
            ..Default::default()
        }
    }

    fn keyed(timeline: &mut Timeline, frame: usize, params: Params) {
        timeline.transitions.keys.insert(
            frame,
            Variation {
                name: format!("Look {frame}"),
                params,
            },
        );
    }

    #[test]
    fn effect_ids_remain_reserved_by_keys_and_macros_after_deleting_variations() {
        let mut timeline = Timeline::default();
        keyed(&mut timeline, 0, look(EffectKind::Glow, 1));
        timeline.macros.push(Macro::parameter(Property::Effect {
            id: 2,
            kind: EffectKind::Glow,
            field: Field::Amount,
        }));
        let live = look(EffectKind::Crt, 3);
        assert_eq!(Timeline::allocate_effect_id(&live.effects, [&timeline]), 4);
    }

    #[test]
    fn effect_macros_do_not_rebind_when_a_variation_disappears() {
        let mut timeline = Timeline::default();
        let glow = look(EffectKind::Glow, 1);
        let live = look(EffectKind::Crt, 1);
        keyed(&mut timeline, 0, glow.clone());
        keyed(&mut timeline, 10, live.clone());
        let mut track = Macro::parameter(Property::effect(&live.effects[0], Field::Amount));
        track.keys.insert(0, 7.);
        timeline.macros.push(track);
        let sample = |f| {
            timeline
                .variation_frame(&live, f)
                .unwrap()
                .single_look()
                .unwrap()
        };
        assert_eq!(sample(0).effects, glow.effects);
        assert_eq!(sample(10).effects[0].amount, 7.);

        let no_effects = Params::default();
        let first = |t: &Timeline| {
            t.variation_frame(&no_effects, 0)
                .unwrap()
                .single_look()
                .unwrap()
        };
        assert_eq!(first(&timeline).effects, glow.effects);
        timeline.transitions.keys.remove(&10);
        assert_eq!(first(&timeline).effects, glow.effects);
    }

    #[test]
    fn effect_keys_follow_a_shared_effect_through_reordering_and_style_changes() {
        let mut live = look(EffectKind::Glow, 1);
        live.effects[0].amount = 13.;
        let mut track = Macro::parameter(Property::effect(&live.effects[0], Field::Amount));
        track.record(&live, 0);
        let mut reordered = look(EffectKind::Crt, 2);
        reordered.effects.push(live.effects[0]);
        reordered.effects[1].amount = 75.;
        track.record(&reordered, 10);
        let other = look(EffectKind::Crt, 1);
        track.record(&other, 10);
        assert_eq!(track.keys[&10], 75.);

        let mut timeline = Timeline::default();
        timeline.macros.push(track);
        keyed(&mut timeline, 0, live);
        keyed(&mut timeline, 5, reordered);
        let bytes = serde_json::to_vec(&timeline).unwrap();
        let restored: Timeline = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(restored.sample(&other, 5).effects, other.effects);
        let sampled = restored
            .variation_frame(&other, 5)
            .unwrap()
            .single_look()
            .unwrap();
        assert_eq!(sampled.effects[0].amount, other.effects[0].amount);
        assert_eq!(sampled.effects[1].amount, 44.);
    }

    #[test]
    fn effect_macro_survives_switching_slice_shift_to_channel_mode() {
        let slices = look(EffectKind::Slices, 1);
        let mut track = Macro::parameter(Property::effect(&slices.effects[0], Field::Amount));
        track.record(&slices, 0);
        track.record(&look(EffectKind::Split, 1), 10);
        assert_eq!(track.keys[&10], 6.);
    }
}
