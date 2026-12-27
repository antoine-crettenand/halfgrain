use super::{Ease, Params, Property, Repeat, Result, Timeline, segment};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::ops::RangeInclusive;

fn full_amount_range() -> [f64; 2] {
    [0., 100.]
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MacroTarget {
    pub property: Property,
    pub from: f64,
    pub to: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Macro {
    pub name: String,
    /// Value and keys use the parameter’s own units for one target and percent otherwise.
    pub value: f64,
    /// Percentage limits on the sampled Amount. Keys retain their original values.
    #[serde(default = "full_amount_range")]
    pub amount_range: [f64; 2],
    #[serde(default)]
    pub field: f64,
    pub targets: Vec<MacroTarget>,
    pub keys: BTreeMap<usize, f64>,
    pub ease: Ease,
    pub repeat: Repeat,
}

impl MacroTarget {
    fn full(property: Property) -> Self {
        let (from, to) = property.range().unwrap_or(0.0..=100.).into_inner();
        Self { property, from, to }
    }

    fn native(self, percent: f64) -> f64 {
        // Multiply before dividing in both directions. A size just below a
        // half pixel rounds down to a different dither grid.
        if percent == 100. {
            self.to
        } else {
            self.from + (self.to - self.from) * percent / 100.
        }
    }

    fn percent(self, value: f64) -> f64 {
        if self.to == self.from {
            return 0.;
        }
        (100. * (value - self.from) / (self.to - self.from)).clamp(0., 100.)
    }

    // Fit the widest linear mapping that passes through the current setting.
    fn anchored(property: Property, value: f64, percent: f64) -> Self {
        let target = Self::full(property);
        let v = value.clamp(target.from, target.to);
        let t = percent / 100.;
        let below = v - target.from;
        let above = target.to - v;
        let span = if t == 0. {
            if above >= below { above } else { -below }
        } else if t == 1. {
            if below >= above { below } else { -above }
        } else {
            let up = (below / t).min(above / (1. - t));
            let down = (above / t).min(below / (1. - t));
            if up >= down { up } else { -down }
        };
        let bound = |x: f64| x.clamp(target.from, target.to);
        let (from, to) = (bound(v - span * t), bound(v + span * (1. - t)));
        Self { property, from, to }
    }
}

impl Macro {
    pub fn new(name: String) -> Self {
        Self {
            name,
            value: 0.,
            amount_range: full_amount_range(),
            field: 0.,
            targets: Vec::new(),
            keys: BTreeMap::new(),
            ease: Ease::Linear,
            repeat: Repeat::Once,
        }
    }

    pub fn parameter(property: Property) -> Self {
        let target = MacroTarget::full(property);
        Self {
            targets: vec![target],
            value: 0_f64.clamp(target.from, target.to),
            ..Self::new(String::new())
        }
    }

    pub fn single_property(&self) -> Option<Property> {
        match self.targets.as_slice() {
            [target] => Some(target.property),
            _ => None,
        }
    }

    fn mapped_range(&self, [low, high]: [f64; 2]) -> RangeInclusive<f64> {
        match self.targets.as_slice() {
            [t] => {
                let (a, b) = (t.native(low), t.native(high));
                a.min(b)..=a.max(b)
            }
            _ => low..=high,
        }
    }

    pub fn range(&self) -> RangeInclusive<f64> {
        self.mapped_range(self.amount_range)
    }

    pub fn record(&mut self, params: &Params, frame: usize) {
        let (min, max) = self.range().into_inner();
        if let [target] = self.targets.as_mut_slice()
            && let Some(value) = target.property.get(params)
        {
            if self.amount_range != full_amount_range() {
                self.keys.insert(frame, value.clamp(min, max));
                return;
            }
            // A remaining target may still have a narrower or reversed mapping.
            let (low, high) = if target.from <= target.to {
                (&mut target.from, &mut target.to)
            } else {
                (&mut target.to, &mut target.from)
            };
            *low = low.min(value);
            *high = high.max(value);
            self.keys.insert(frame, value);
        }
    }

    /// Removing the last key holds its value until the next edit.
    pub fn remove_key(&mut self, frame: usize) {
        if let Some(value) = self.keys.remove(&frame)
            && self.keys.is_empty()
        {
            self.value = value;
        }
    }

    fn remap(&mut self, transform: impl Fn(f64) -> f64) {
        self.value = transform(self.value);
        for key in self.keys.values_mut() {
            *key = transform(*key);
        }
    }

    pub(super) fn use_native_values(&mut self) {
        let target = self.targets[0];
        self.remap(|v| target.native(v));
        if target.from == target.to {
            self.targets[0] = MacroTarget::full(target.property);
            self.amount_range = full_amount_range();
            self.field = 0.;
        }
    }

    /// Convert the take only when crossing between native and percentage units.
    /// `current` is the sampled macro value before attaching the new property.
    pub fn add_target(&mut self, property: Property, value: f64, current: f64) {
        if self.targets.iter().any(|t| t.property == property) || property.range().is_none() {
            return;
        }
        if self.targets.is_empty() {
            let target = MacroTarget::full(property);
            self.targets.push(target);
            if self.keys.is_empty() {
                self.value = value.clamp(target.from, target.to);
            } else {
                self.use_native_values();
            }
            return;
        }
        let percent = if let &[target] = self.targets.as_slice() {
            self.remap(|v| target.percent(v));
            target.percent(current)
        } else {
            current
        };
        self.targets
            .push(MacroTarget::anchored(property, value, percent));
    }

    pub fn remove_target(&mut self, index: usize) {
        let removed = self.targets.remove(index);
        match self.targets.len() {
            0 => self.remap(|v| removed.percent(v)),
            1 => self.use_native_values(),
            _ => (),
        }
    }

    pub fn sample(&self, frame: usize) -> f64 {
        self.sample_in(frame, None, 0.)
    }

    /// Sample with the timeline's trim and seamless loop, including during a key drag.
    pub fn sample_on(&self, timeline: &Timeline, frame: usize) -> f64 {
        let (frame, period) = timeline.position(frame);
        self.sample_in(frame, period, 0.)
    }

    fn sample_in(&self, frame: usize, period: Option<(usize, usize)>, weight: f64) -> f64 {
        let value = segment(
            &self.keys,
            self.ease,
            self.repeat,
            frame,
            period,
            PartialEq::eq,
        )
        .map_or(
            self.value,
            |(a, b, t)| if a == b { *a } else { a * (1. - t) + b * t },
        );
        self.bounded(value, weight)
    }

    fn bounded(&self, value: f64, weight: f64) -> f64 {
        let (low, high) = self.range().into_inner();
        let value = value.clamp(low, high);
        let offset = weight * self.field;
        if offset == 0. {
            return value;
        }
        let delta = match self.targets.as_slice() {
            [target] => (target.to - target.from) * (offset / 100.),
            _ => offset,
        };
        (value + delta).clamp(low, high)
    }

    pub(super) fn apply(
        &self,
        params: &mut Params,
        frame: usize,
        period: Option<(usize, usize)>,
        weight: f64,
    ) {
        self.apply_value(params, self.sample_in(frame, period, weight));
    }

    fn apply_value(&self, params: &mut Params, value: f64) {
        if let [target] = self.targets.as_slice() {
            target.property.set(params, value);
        } else {
            for target in &self.targets {
                target.property.set(params, target.native(value));
            }
        }
    }

    /// Easing stays between keys, so only the endpoints and enclosed keys
    /// of each uninterrupted part of the take can set the bounds.
    fn sample_bounds(&self, timeline: &Timeline) -> (f64, f64) {
        let start = timeline.start_frame;
        let end = timeline.frames;
        let mut min = self.sample_on(timeline, start);
        let mut max = min;
        let mut include = |a: usize, b: usize| {
            let ends = [self.sample_on(timeline, a), self.sample_on(timeline, b)];
            let keys = self.keys.range(a.min(b)..=a.max(b)).map(|(_, &v)| v);
            for value in ends.into_iter().chain(keys) {
                min = min.min(value);
                max = max.max(value);
            }
        };
        include(start, end - 1);
        if !timeline.looping() && self.repeat != Repeat::Once && self.keys.len() > 1 {
            let first = *self.keys.first_key_value().unwrap().0;
            let last = *self.keys.last_key_value().unwrap().0;
            let span = last - first;
            // Two passes cover a full ping-pong cycle, even after a trim.
            let mut from = start.max(last + 1);
            let stop = end.min(from + 2 * span);
            let position = |f| self.repeat.frame(f, first, last);
            while from < stop {
                let next = stop.min(from + span - (from - first) % span);
                include(position(from), position(next - 1));
                from = next;
            }
        }
        (min, max)
    }

    pub(super) fn apply_bounds(&self, timeline: &Timeline, low: &mut Params, high: &mut Params) {
        let (min, max) = self.sample_bounds(timeline);
        let weight = if timeline.timing.active() { 1. } else { 0. };
        self.apply_value(low, self.bounded(min, 0.).min(self.bounded(min, weight)));
        self.apply_value(high, self.bounded(max, 0.).max(self.bounded(max, weight)));
    }
}

impl Timeline {
    pub fn has_field_macros(&self) -> bool {
        self.macros
            .iter()
            .any(|m| m.field != 0. && !m.targets.is_empty())
    }

    pub fn macro_value(&self, index: usize, frame: usize) -> f64 {
        self.macros[index].sample_on(self, frame)
    }

    pub fn animated_properties(&self) -> impl Iterator<Item = Property> + '_ {
        self.macros
            .iter()
            .flat_map(|m| m.targets.iter().map(|target| target.property))
    }

    pub(super) fn validate_macros(&self) -> Result<()> {
        let mut taken = HashSet::new();
        for control in &self.macros {
            let [low, high] = control.amount_range;
            if !(0.0..=100.).contains(&low) || !(low..=100.).contains(&high) {
                return Err("Invalid macro amount range".into());
            }
            let range = control.mapped_range(full_amount_range());
            if control.name.chars().count() > 40
                || !range.contains(&control.value)
                || !(-100.0..=100.).contains(&control.field)
                || control.keys.values().any(|v| !range.contains(v))
            {
                return Err("Invalid macro name or value".into());
            }
            for target in &control.targets {
                if !taken.insert(target.property) {
                    return Err("A parameter cannot be driven by more than one macro".into());
                }
                if !target
                    .property
                    .range()
                    .is_some_and(|r| r.contains(&target.from) && r.contains(&target.to))
                {
                    return Err("Invalid macro target or range".into());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::effects::{Effect, EffectKind, Field};
    use crate::params::Mode;
    use crate::project::{Project, Variation};
    use std::path::Path;

    fn performance() -> Timeline {
        let mut control = Macro::new("Dissolve".into());
        control.targets = vec![
            MacroTarget {
                property: Property::Size,
                from: 2.,
                to: 14.,
            },
            MacroTarget {
                property: Property::Saturation,
                from: 100.,
                to: 20.,
            },
        ];
        control.keys.extend([(0, 0.), (12, 100.)]);
        Timeline {
            macros: vec![control],
            ..Default::default()
        }
    }

    #[test]
    fn macro_drives_inverse_ranges_and_respects_the_loop_start() {
        let mut t = performance();
        let base = Params {
            mode: Mode::Indexed,
            ..Default::default()
        };
        let key = t.palette_key(&base).unwrap().into_owned();
        let sample = t.sample(&base, 6);
        assert_eq!((sample.size, sample.saturation), (8., 60.));
        t.macros[0].keys.insert(4, 20.);
        assert_ne!(t.palette_key(&base).unwrap(), key);
        t.seamless = true;
        t.start_frame = 4;
        t.frames = 20;
        assert_eq!(t.sample(&base, 20), t.sample(&base, 4));
        assert_eq!(t.macro_value(0, 16), 60.);
        assert_eq!(t.last_key(), Some(12));
        assert_eq!(t.key_frames().into_iter().collect::<Vec<_>>(), [0, 4, 12]);
        t.macros[0].field = -75.;
        assert!(t.has_field_macros());
        let sample = t.sample_with_field(&base, 12, 1.);
        assert_eq!((sample.size, sample.saturation), (5., 80.));
        assert_eq!(t.sample_with_field(&base, 4, 1.).size, 2.);
    }

    #[test]
    fn amount_limits_clip_the_interpolated_take_before_and_after_field_depth() {
        let mut t = performance();
        let base = Params::default();
        assert_eq!(t.macros[0].amount_range, [0., 100.]);
        t.macros[0].amount_range = [25., 65.];
        t.macros[0].field = 25.;
        t.validate().unwrap();
        for (frame, amount) in [(0, 25.), (6, 50.), (12, 65.)] {
            assert_eq!(t.macros[0].sample(frame), amount);
            assert_eq!(t.macro_value(0, frame), amount);
        }
        assert_eq!(t.sample_with_field(&base, 0, 1.).saturation, 60.);
        assert_eq!(t.sample_with_field(&base, 12, 1.).saturation, 48.);
        t.macros[0].amount_range = [0., 100.];
        assert_eq!(t.macros[0].keys, [(0, 0.), (12, 100.)].into());
    }

    #[test]
    fn inverse_target_keeps_amount_limits_in_native_units_and_when_regrouped() {
        let mut t = performance();
        t.macros[0].amount_range = [25., 65.];
        t.macros[0].remove_target(0);
        t.validate().unwrap();
        assert_eq!(t.macro_value(0, 0), 80.);
        assert_eq!(t.macro_value(0, 12), 48.);
        t.macros[0].add_target(Property::Size, 8., 60.);
        t.validate().unwrap();
        assert_eq!(t.macros[0].amount_range, [25., 65.]);
        assert_eq!(t.macros[0].keys, [(0, 0.), (12, 100.)].into());
    }

    #[test]
    fn amount_limits_allow_a_fixed_value_and_reject_invalid_bounds() {
        let mut t = performance();
        t.macros[0].amount_range = [30., 30.];
        t.validate().unwrap();
        assert_eq!(t.macro_value(0, 12), 30.);
        for limits in [
            [80., 20.],
            [-1., 50.],
            [50., 101.],
            [f64::NAN, 50.],
            [0., f64::INFINITY],
        ] {
            t.macros[0].amount_range = limits;
            assert!(t.validate().is_err(), "{limits:?}");
        }
    }

    #[test]
    fn macro_targets_reserve_effect_identity_across_variations_and_projects() {
        let mut project =
            Project::open(Path::new("tests/fixtures/v3-embedded.halfgrain"), None).unwrap();
        let mut t = performance();
        t.macros[0].amount_range = [25., 65.];
        let effect = Effect {
            id: 1,
            ..Effect::new(EffectKind::Glow)
        };
        let mut second = Macro::new("Light".into());
        second.value = 40.;
        second.targets.push(MacroTarget {
            property: Property::effect(&effect, Field::Amount),
            from: 0.,
            to: 80.,
        });
        t.macros.push(second);
        let live = Params::default();
        assert_eq!(Timeline::allocate_effect_id(&live.effects, [&t]), 2);
        assert!(t.sample(&live, 0).effects.is_empty());
        t.transitions.keys.insert(
            0,
            Variation {
                name: "Glow".into(),
                params: Params {
                    effects: vec![effect],
                    ..Default::default()
                },
            },
        );
        let shot = t.variation_frame(&live, 6).unwrap().single_look().unwrap();
        assert_eq!((shot.effects[0].amount, shot.size), (40., 8.));
        project.session.timeline = t;
        let path =
            std::env::temp_dir().join(format!("halfgrain-macros-{}.halfgrain", std::process::id()));
        project.save(&path, false, false).unwrap();
        let reopened = Project::open(&path, None).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened.session.timeline, project.session.timeline);
    }

    #[test]
    fn grouping_and_ungrouping_preserves_every_half_step_on_the_grid() {
        for property in [Property::Pixel, Property::Size] {
            let mut control = Macro::parameter(property);
            let sizes = (0..=48)
                .map(|i| (i, 1. + i as f64 / 2.))
                .collect::<BTreeMap<_, _>>();
            control.keys.clone_from(&sizes);
            control.add_target(Property::Sharpen, 15., 7.);
            let mut t = Timeline {
                macros: vec![control],
                ..Default::default()
            };
            for (&frame, &size) in &sizes {
                assert_eq!(
                    property.get(&t.sample(&Params::default(), frame)),
                    Some(size)
                );
            }
            t.macros[0].remove_target(1);
            assert_eq!(t.macros[0].keys, sizes);
        }
    }

    #[test]
    fn changing_the_number_of_targets_preserves_the_take_and_field() {
        let base = Params::default();
        let mut angle = Macro::parameter(Property::Angle);
        angle.keys = [(1, -176.25), (9, 211.5)].into();
        angle.value = -10.;
        angle.ease = Ease::InOut;
        angle.repeat = Repeat::PingPong;
        angle.field = -25.;
        let mut t = Timeline {
            macros: vec![angle],
            ..Default::default()
        };
        let initial = t.clone();
        let current = t.macro_value(0, 5);
        t.macros[0].add_target(Property::Size, 7.5, current);
        t.validate().unwrap();
        assert!((t.sample(&base, 5).size - 7.5).abs() < 1e-10);
        assert!(t.macros[0].single_property().is_none());
        for count in [2, 1] {
            assert_eq!(t.macros[0].targets.len(), count);
            for frame in 0..=24 {
                for weight in [0., 0.5, 1.] {
                    let sample = |t: &Timeline| t.sample_with_field(&base, frame, weight).angle;
                    assert!((sample(&initial) - sample(&t)).abs() < 1e-10);
                }
            }
            if count == 2 {
                t.macros[0].remove_target(1);
                t.validate().unwrap();
            }
        }
        assert_eq!(t.macros[0].single_property(), Some(Property::Angle));
        assert_eq!(t.macros[0].keys.keys().copied().collect::<Vec<_>>(), [1, 9]);
    }

    #[test]
    fn inverse_and_flat_targets_remain_editable_after_ungrouping() {
        let mut t = performance();
        t.macros[0].field = 25.;
        t.macros[0].remove_target(0);
        t.validate().unwrap();
        assert_eq!(t.macro_value(0, 6), 60.);
        assert_eq!(
            t.sample_with_field(&Params::default(), 6, 1.).saturation,
            40.
        );
        let control = &mut t.macros[0];
        control.record(
            &Params {
                saturation: -65.,
                ..Default::default()
            },
            8,
        );
        assert_eq!(control.range(), -65.0..=100.);
        control.add_target(Property::Sharpen, 0., 60.);
        control.remove_target(0);
        assert_eq!(control.range(), 0.0..=100.);
        assert_eq!(control.field, 0.);
        assert_eq!(control.keys[&8], 0.);
        t.validate().unwrap();
    }

    #[test]
    fn invalid_macro_targets_and_key_frames_are_rejected() {
        let mut t = performance();
        assert!(t.validate().is_ok());
        t.macros.push(Macro::parameter(Property::Size));
        assert!(t.validate().is_err());
        t.macros.pop();
        t.macros[0].keys.insert(t.frames, 10.);
        assert!(t.validate().is_err());
        t.macros[0].keys.clear();
        t.macros[0].targets[0].to = 26.;
        assert!(t.validate().is_err());
        t.macros[0].targets.clear();
        t.macros[0].value = f64::NAN;
        assert!(t.validate().is_err());
    }
}
