use super::*;
use drag::Lane;
use halfgrain::engine::effects::{EffectKind, Field};
use halfgrain::engine::temporal::MotionKind;
use halfgrain::motion::{Ease, Property, Repeat};
use halfgrain::params::image_controls::{BLUR, HUE, SATURATION};
use halfgrain::project::PatternParameter;
use std::collections::HashSet;

pub(crate) fn supports_property(params: &Params, property: Property) -> bool {
    match property {
        Property::Pixel => params.algorithm.is_fine(),
        Property::Size => {
            !params.algorithm.is_fine() || PatternParameter::Size.applies(params.algorithm)
        }
        Property::Angle => PatternParameter::Angle.applies(params.algorithm),
        Property::Depth => PatternParameter::Depth.applies(params.algorithm),
        Property::Bleed => PatternParameter::Bleed.applies(params.algorithm),
        Property::Hue => HUE.applies(params.mode),
        Property::Saturation => SATURATION.applies(params.mode),
        Property::Blur => BLUR.applies(params.mode),
        Property::Spread => params.uses_spread(),
        Property::Gain => params.print.enabled,
        Property::Drift => params.print.enabled && params.mode == Mode::Cmyk && !params.knockout,
        Property::Motion => params.temporal.kind != MotionKind::Off,
        Property::RemainingMotion => {
            params.temporal.inks.filtered(params.mode)
                && params.temporal.other.kind != MotionKind::Off
        }
        Property::Effect { field, .. } => params
            .effects
            .iter()
            .any(|e| e.on && Property::effect(e, field) == property),
        Property::Black | Property::Mid | Property::White | Property::Sharpen | Property::Noise => {
            true
        }
    }
}

pub(super) fn rendered_looks<'a>(
    live: &'a Params,
    timeline: &'a Timeline,
) -> impl Iterator<Item = &'a Params> + Clone {
    timeline
        .transitions
        .keys
        .values()
        .map(|key| &key.params)
        .chain((!timeline.has_variations()).then_some(live))
}

pub(crate) fn uses_property(live: &Params, timeline: &Timeline, property: Property) -> bool {
    // Composite frames use independent prints with no persistence history.
    if timeline.composites_looks()
        && matches!(
            property,
            Property::Effect {
                kind: EffectKind::Phosphor,
                field: Field::Angle,
                ..
            }
        )
    {
        return false;
    }
    rendered_looks(live, timeline).any(|p| supports_property(p, property))
}

pub(super) fn property_label(property: Property, live: &Params, timeline: &Timeline) -> String {
    let mut looks = rendered_looks(live, timeline);
    match property {
        Property::Pixel if looks.clone().any(|p| p.algorithm.is_fine()) => {
            if looks.any(|p| !p.algorithm.is_fine()) {
                return "Pixel size (fine)".into();
            }
            return "Pixel size".into();
        }
        Property::Effect { id, kind, field } => {
            // Count each instance once, even when it occurs in several looks.
            let mut ids = HashSet::new();
            let mut label = None;
            for p in looks {
                for e in &p.effects {
                    if matches!(Property::effect(e, field), Property::Effect { kind: k, .. } if k == kind)
                        && ids.insert(e.id)
                        && id == e.id
                    {
                        label = Some((ids.len(), property.label(p)));
                    }
                }
            }
            return match label {
                Some((i, text)) if ids.len() > 1 => format!("{i} · {text}"),
                Some((_, text)) => text,
                None => format!("Removed effect #{id}"),
            };
        }
        Property::Size | Property::Motion => {
            if let Some(p) = looks.find(|p| supports_property(p, property)) {
                return property.label(p);
            }
        }
        _ => {}
    }
    property.label(live)
}

pub(super) fn available_properties(params: &Params, timeline: &Timeline) -> Vec<Property> {
    let mut choices = Property::BASIC.to_vec();
    let mut seen = HashSet::new();
    for e in rendered_looks(params, timeline).flat_map(|p| &p.effects) {
        for (field, control) in Field::ALL.into_iter().zip(e.kind.controls()) {
            let property = Property::effect(e, field);
            if control.is_some() && seen.insert(property) {
                choices.push(property);
            }
        }
    }
    let taken: HashSet<_> = timeline.animated_properties().collect();
    choices.retain(|&property| {
        !taken.contains(&property) && uses_property(params, timeline, property)
    });
    choices
}

fn palette_snapshot<'a>(
    params: &Params,
    timeline: &Timeline,
    inks: Option<&'a [Swatch]>,
) -> Result<&'a [Swatch], &'static str> {
    if params.mode != Mode::Indexed {
        return Err("Choose Indexed colour to animate a palette.");
    }
    if !rendered_looks(params, timeline).any(|p| p.mode == Mode::Indexed) {
        return Err("Palette animation needs an Indexed look on the timeline.");
    }
    inks.filter(|inks| !inks.is_empty())
        .ok_or("Choose a palette or wait for the current inks to finish extracting.")
}

/// Return a capture request so the app can save the look before playback advances.
pub(super) fn add_menu(
    ui: &mut Ui,
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    params: &Params,
    inks: Option<&[Swatch]>,
    variations: &[projects::VariationEntry],
) -> bool {
    let frame = player.frame;
    let menu = ui.menu_button((Icon::Animate.atom(), "+"), |ui| {
        macros::new_button(ui, player, timeline);
        let snapshot = palette_snapshot(params, timeline, inks);
        let hint = if timeline.palette.keys.contains_key(&frame) {
            "Replace the palette key at this frame with the current inks."
        } else {
            "Add a palette key at this frame using the current inks."
        };
        if ui
            .add_enabled(snapshot.is_ok(), egui::Button::new("Palette"))
            .on_hover_text(hint)
            .on_disabled_hover_text(snapshot.err().unwrap_or_default())
            .clicked()
            && let Ok(palette) = snapshot
        {
            timeline
                .to_mut()
                .palette
                .keys
                .insert(frame, palette.to_vec());
            player.discard_palette_preview();
            ui.close();
        }

        ui.separator();
        let capture = transport::capture(ui, player, timeline, params);
        if capture {
            ui.close();
        }
        transitions::animate(ui, player, timeline, variations);

        ui.separator();
        key_commands(ui, player, timeline, params);
        capture
    });
    menu.response
        .on_hover_text("Add animation, capture a variation or manage keys at this frame");
    menu.inner.unwrap_or(false)
}

struct BaseKeys {
    singles: Vec<usize>,
}

impl BaseKeys {
    fn prepare(timeline: &Timeline, params: &Params) -> Result<Self, &'static str> {
        let singles: Vec<_> = timeline
            .macros
            .iter()
            .enumerate()
            .filter(|(_, control)| {
                control.single_property().is_some_and(|p| {
                    supports_property(params, p) && uses_property(params, timeline, p)
                })
            })
            .map(|(i, _)| i)
            .collect();
        if singles.is_empty() {
            return Err("Choose base settings that support an individually animated parameter.");
        }
        Ok(Self { singles })
    }

    fn record(self, timeline: &mut Timeline, frame: usize, params: &Params) {
        for i in self.singles {
            timeline.macros[i].record(params, frame);
        }
    }
}

fn remove(timeline: &mut Timeline, frame: usize) {
    for control in &mut timeline.macros {
        control.remove_key(frame);
    }
    timeline.palette.keys.remove(&frame);
    timeline.transitions.keys.remove(&frame);
}

fn key_commands(
    ui: &mut Ui,
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    params: &Params,
) {
    let recording = if !timeline
        .macros
        .iter()
        .any(|m| m.single_property().is_some())
    {
        Err("Animate an individual parameter first.")
    } else if player.previewing() {
        Err("Turn on Bypass animation to set keys from the base settings.")
    } else {
        BaseKeys::prepare(timeline, params)
    };
    if ui
        .add_enabled(
            recording.is_ok(),
            egui::Button::new((Icon::SetKey.atom(), "Set keys from base")),
        )
        .on_hover_text("Record individually animated parameters from the base picture.")
        .on_disabled_hover_text(recording.as_ref().err().copied().unwrap_or_default())
        .clicked()
        && let Ok(recording) = recording
    {
        recording.record(timeline.to_mut(), player.frame, params);
        ui.close();
    }
    let here = timeline
        .macros
        .iter()
        .any(|m| m.keys.contains_key(&player.frame))
        || timeline.palette.keys.contains_key(&player.frame)
        || timeline.transitions.keys.contains_key(&player.frame);
    if ui
        .add_enabled(
            here,
            egui::Button::new((Icon::RemoveKey.atom(), "Remove keys at frame")),
        )
        .on_hover_text("Remove every key at this frame across all tracks.")
        .on_disabled_hover_text("There are no keys at this frame.")
        .clicked()
    {
        if timeline.palette.keys.contains_key(&player.frame) {
            player.discard_palette_preview();
        }
        remove(timeline.to_mut(), player.frame);
        ui.close();
    }
}

pub(super) fn rows(
    ui: &mut Ui,
    player: &mut Player,
    range: egui::emath::Rangef,
    timeline: &mut Cow<'_, Timeline>,
    params: &Params,
    variations: &[projects::VariationEntry],
) {
    if timeline.has_variations() {
        ui.push_id("variation track", |ui| {
            transitions::row(ui, player, range, timeline, variations);
        });
    }
    for i in 0..timeline.macros.len() {
        ui.push_id(("macro", i), |ui| {
            macros::row(ui, player, range, timeline, i, params);
        });
    }
    if !timeline.palette.keys.is_empty() {
        ui.push_id("palette track", |ui| {
            palette_row(ui, player, range, timeline);
        });
    }
}

fn palette_row(
    ui: &mut Ui,
    player: &mut Player,
    range: egui::emath::Rangef,
    timeline: &mut Cow<'_, Timeline>,
) {
    let palette = &timeline.palette;
    let (mut ease, mut repeat) = (palette.ease, palette.repeat);
    let mut recolour = palette.recolour;
    let previous = (ease, repeat, recolour);
    let remove = ui
        .horizontal(|ui| {
            let button = label_button(ui, "Palette")
                .on_hover_text(format!(
                    "Palette · {} · {}",
                    ease.label(),
                    if timeline.looping() { "Seamless loop" } else { repeat.label() }
                ));
            let remove = popup(&button, 242., |ui| {
                ui.strong("Palette");
                ui.separator();
                ui.weak("Palette mode");
                segments(ui, &mut recolour, &[(false, "Recalculate"), (true, "Recolour")]);
                if recolour {
                    ui.weak("Colours follow the first key’s ink order. Missing inks keep their original colour.");
                }
                ui.separator();
                ui.weak("Interpolation");
                for e in Ease::ALL {
                    ui.selectable_value(&mut ease, e, e.label());
                }
                ui.add_space(3.);
                repeat_controls(ui, timeline.looping(), &mut repeat);
                ui.separator();
                if ui.button("Stop animating the palette").clicked() {
                    ui.close();
                    return true;
                }
                false
            })
            .unwrap_or(false);
            key_strip(ui, player, range, timeline, Lane::Palette, "Click to seek · Drag a key to move it. Use + → Palette to add or replace a key with the current inks.");
            remove
        })
        .inner;
    if (ease, repeat, recolour) != previous {
        let palette = &mut timeline.to_mut().palette;
        (palette.ease, palette.repeat, palette.recolour) = (ease, repeat, recolour);
    }
    if remove {
        timeline.to_mut().palette.keys.clear();
    }
}

pub(super) fn label_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add_sized(
        [TRACK_LABEL, TRACK_HEIGHT],
        egui::Button::new(label)
            .right_text(egui::RichText::new("…").weak())
            .truncate()
            .frame_when_inactive(false),
    )
}

pub(super) fn repeat_controls(ui: &mut Ui, looping: bool, repeat: &mut Repeat) {
    if looping {
        ui.weak("Seamless loop controls repeat.");
    } else {
        ui.weak("Repeat");
        segments(ui, repeat, &Repeat::ALL.map(|r| (r, r.label())));
    }
}

pub(super) fn key_strip(
    ui: &mut Ui,
    player: &mut Player,
    range: egui::emath::Rangef,
    timeline: &mut Cow<'_, Timeline>,
    lane: Lane,
    hint: &str,
) {
    let (row, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), TRACK_HEIGHT),
        Sense::click_and_drag(),
    );
    let painter = ui.painter();
    let y = row.center().y;
    let strip = drag::Strip {
        range,
        last: timeline.frames - 1,
        y,
        lane,
    };
    let hit = match lane {
        Lane::Macro(i) => strip.hit(&response, timeline.macros[i].keys.keys().copied()),
        Lane::Palette => strip.hit(&response, timeline.palette.keys.keys().copied()),
        Lane::Variations => strip.hit(&response, timeline.transitions.keys.keys().copied()),
        Lane::Ruler => unreachable!("the ruler uses its own scrubber"),
    };
    let moving = strip.interact(ui, &response, hit, player, timeline);
    if !ui.is_rect_visible(row) {
        return;
    }
    let animated = matches!(lane, Lane::Macro(i) if timeline.macros[i].keys.len() > 1);
    if !animated {
        painter.hline(range, y, ui.visuals().widgets.noninteractive.bg_stroke);
    }
    painter.vline(
        strip.x(player.frame),
        row.y_range(),
        Stroke::new(1., ui.visuals().selection.bg_fill),
    );
    let mark = |f: usize, inks: Option<&[Swatch]>| {
        let target = moving
            .filter(|&(from, _)| from == f)
            .map_or(f, |(_, to)| to);
        paint_key(ui, pos2(strip.x(target), y), inks, f == player.frame);
    };
    if let Lane::Macro(i) = lane {
        let control = &timeline.macros[i];
        if animated {
            curve::paint(ui, &strip, timeline, control, player.frame, hit, moving);
        } else if let Some(&f) = control.keys.keys().next() {
            mark(f, None);
        }
        if let Some(value) = hit.and_then(|f| control.keys.get(&f)) {
            let text = macros::readout(control, *value);
            response.on_hover_text(format!("{text} · {hint}"));
            return;
        }
    } else if lane == Lane::Variations {
        for &f in timeline.transitions.keys.keys() {
            mark(f, None);
        }
        if let Some(key) = hit.and_then(|f| timeline.transitions.keys.get(&f)) {
            response.on_hover_ui(|ui| {
                ui.strong(transitions::name(key));
                ui.weak(hint);
            });
            return;
        }
    } else {
        for (&f, inks) in &timeline.palette.keys {
            mark(f, Some(inks));
        }
    }
    response.on_hover_text(hint);
}

fn paint_key(ui: &Ui, center: Pos2, inks: Option<&[Swatch]>, selected: bool) {
    let y = center.y;
    if let Some(inks) = inks {
        let n = inks.len().clamp(1, 6);
        for (k, s) in inks.iter().take(n).enumerate() {
            let top = y - 6. + 12. * k as f32 / n as f32;
            let [r, g, b] = s.print;
            ui.painter().rect_filled(
                egui::Rect::from_min_size(pos2(center.x - 4., top), vec2(8., 12. / n as f32)),
                0.,
                egui::Color32::from_rgb(r, g, b),
            );
        }
        if selected {
            ui.painter().rect_stroke(
                egui::Rect::from_center_size(center, vec2(10., 14.)),
                design::ARTWORK,
                design::accent(ui.visuals()),
                egui::StrokeKind::Outside,
            );
        }
    } else {
        let colour = if selected {
            ui.visuals().selection.bg_fill
        } else {
            ui.visuals().strong_text_color()
        };

        widgets::diamond(ui, center, colour, Stroke::NONE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use halfgrain::motion::Macro;
    use halfgrain::project::Variation;

    fn variation() -> Variation {
        Variation {
            name: "Newsprint".into(),
            params: Params::default(),
        }
    }

    #[test]
    fn macro_only_offers_controls_used_by_the_rendered_looks() {
        use Property::*;
        let live = Params::default();
        let mut t = Timeline::default();
        let choices = available_properties(&live, &t);
        for property in [Angle, Depth, Hue, Saturation, Gain, Drift, Motion, Pixel] {
            assert!(!choices.contains(&property), "{property:?}");
        }
        assert!(choices.contains(&Size) && choices.contains(&Bleed));

        let mut key = variation();
        key.params.algorithm = Algorithm::BeamModulation;
        key.params.mode = Mode::Cmyk;
        key.params.print.enabled = true;
        key.params.temporal.kind = MotionKind::Pulse;
        key.params.temporal.amount = 0.;
        t.transitions.keys.insert(0, key);
        let choices = available_properties(&live, &t);
        for property in [Depth, Hue, Saturation, Gain, Drift, Motion, Pixel] {
            assert!(choices.contains(&property), "{property:?}");
        }
        assert!(!choices.contains(&Size) && !choices.contains(&Bleed));
        assert_eq!(property_label(Pixel, &live, &t), "Pixel size");
        t.transitions.keys.get_mut(&0).unwrap().params.knockout = true;
        assert!(!available_properties(&live, &t).contains(&Drift));
        let mut other = variation();
        other.params.algorithm = Algorithm::Dots45;
        t.transitions.keys.insert(5, other);
        assert!(available_properties(&live, &t).contains(&Angle));
    }

    #[test]
    fn split_motion_strengths_are_independent_and_record_only_active_groups() {
        use Property::{Motion, RemainingMotion};
        let mut p = Params::default();
        let mut t = Timeline::default();
        p.temporal.kind = MotionKind::Pulse;
        p.temporal.other.kind = MotionKind::Shimmer;
        assert_eq!(property_label(Motion, &p, &t), "Motion strength");
        assert!(!available_properties(&p, &t).contains(&RemainingMotion));
        p.temporal.inks.toggle(p.mode, 0);
        p.temporal.other.kind = MotionKind::Off;
        assert!(!available_properties(&p, &t).contains(&RemainingMotion));
        p.temporal.other.kind = MotionKind::Shimmer;
        p.temporal.other.amount = 0.;
        let choices = available_properties(&p, &t);
        assert!(choices.contains(&Motion) && choices.contains(&RemainingMotion));
        assert_eq!(property_label(Motion, &p, &t), "Selected strength");
        assert_eq!(
            property_label(RemainingMotion, &p, &t),
            "Remaining strength"
        );
        t.macros = vec![Macro::parameter(Motion), Macro::parameter(RemainingMotion)];
        for (frame, selected, remaining) in [(0, 20., 0.), (2, 60., 40.)] {
            p.temporal.amount = selected;
            p.temporal.other.amount = remaining;
            BaseKeys::prepare(&t, &p).unwrap().record(&mut t, frame, &p);
        }
        let mid = t.sample(&p, 1).temporal;
        assert_eq!((mid.amount, mid.other.amount), (40., 20.));
        p.temporal.kind = MotionKind::Off;
        BaseKeys::prepare(&t, &p).unwrap().record(&mut t, 3, &p);
        assert!(!t.macros[0].keys.contains_key(&3));
        assert_eq!(t.macros[1].keys[&3], 40.);
    }

    #[test]
    fn image_macros_keep_recorded_values_when_colour_controls_are_hidden() {
        let mut timeline = Timeline::default();
        let base = Params::default();
        let colour = Params {
            mode: Mode::Rgb,
            hue: -73.,
            saturation: 45.,
            blur: 13.,
            ..Default::default()
        };
        for (property, label) in [
            (Property::Hue, "Hue"),
            (Property::Saturation, "Saturation"),
            (Property::Blur, "Blur"),
        ] {
            assert_eq!(property.label(&colour), label);
            for (mode, _) in Mode::ALL {
                let p = Params {
                    mode,
                    ..Default::default()
                };
                assert_eq!(
                    supports_property(&p, property),
                    mode != Mode::Tonal || property == Property::Blur
                );
            }
            let mut track = Macro::parameter(property);
            track.record(&base, 0);
            track.record(&colour, 2);
            timeline.macros.push(track);
        }
        let mid = timeline.sample(&base, 1);
        assert_eq!((mid.hue, mid.saturation, mid.blur), (-36.5, 22.5, 6.5));
        assert_eq!(mid.mode, Mode::Tonal);
    }

    #[test]
    fn colour_pass_spread_is_only_offered_for_a_pattern_that_uses_it() {
        let mut t = Timeline::default();
        let mut p = Params::default();
        assert!(!available_properties(&p, &t).contains(&Property::Spread));
        p.mode = Mode::Rgb;
        p.algorithm = Algorithm::LineWarp;
        assert!(!available_properties(&p, &t).contains(&Property::Spread));
        p.split.enabled = true;
        assert!(available_properties(&p, &t).contains(&Property::Spread));
        let mut track = Macro::parameter(Property::Spread);
        track.keys.insert(0, 38.);
        t.macros.push(track);
        p.split.enabled = false;
        assert!(!available_properties(&p, &t).contains(&Property::Spread));
        assert_eq!(t.sample(&p, 0).spread, 38.);
    }

    #[test]
    fn macro_only_hides_the_effect_control_already_in_use() {
        use halfgrain::engine::effects::{Effect, EffectKind};
        let mut p = Params {
            effects: vec![Effect::new(EffectKind::Glow)],
            ..Default::default()
        }
        .sanitised();
        let id = p.effects[0].id;
        let amount = Property::effect(&p.effects[0], Field::Amount);
        let mut t = Timeline::default();
        assert!(available_properties(&p, &t).contains(&amount));
        let mut track = Macro::parameter(amount);
        track.record(&p, 0);
        t.macros.push(track);
        assert!(!available_properties(&p, &t).contains(&amount));

        // A style can reuse the ID for a different effect.
        p.effects[0] = Effect {
            id,
            ..Effect::new(EffectKind::Crt)
        };
        let replacement = Property::effect(&p.effects[0], Field::Amount);
        assert_ne!(replacement, amount);
        assert!(available_properties(&p, &t).contains(&replacement));
    }

    #[test]
    fn variation_macros_require_a_matching_live_control_and_keep_effect_identity() {
        use halfgrain::engine::effects::Effect;
        let glow = |id, amount| Effect {
            id,
            amount,
            ..Effect::new(EffectKind::Glow)
        };
        let mut live = Params {
            mode: Mode::Indexed,
            effects: vec![
                glow(1, 21.),
                Effect {
                    id: 2,
                    ..Effect::new(EffectKind::Crt)
                },
            ],
            ..Default::default()
        };
        let mut t = Timeline::default();
        let mut first = variation();
        first.params.effects = vec![glow(1, 42.), glow(2, 73.)];
        let a = Property::effect(&first.params.effects[0], Field::Amount);
        let b = Property::effect(&first.params.effects[1], Field::Amount);
        let unrelated = Property::effect(&live.effects[1], Field::Amount);
        t.transitions.keys.insert(0, first.clone());
        let inks = [Swatch::new([1; 3])];
        assert!(palette_snapshot(&live, &t, Some(&inks)).is_err());
        let mut second = first.clone();
        second.params.mode = Mode::Indexed;
        second.params.effects.reverse();
        t.transitions.keys.insert(3, second);
        assert_eq!(
            palette_snapshot(&live, &t, Some(&inks)),
            Ok(inks.as_slice())
        );
        let choices = available_properties(&live, &t);
        assert_eq!(choices.iter().filter(|&&p| p == a).count(), 1);
        assert!(choices.contains(&b));
        assert!(!choices.contains(&unrelated));
        assert!(!supports_property(&live, b));
        assert_ne!(property_label(a, &live, &t), property_label(b, &live, &t));
        t.macros.push(Macro::parameter(b));
        assert!(BaseKeys::prepare(&t, &live).is_err());
        live.effects.insert(0, glow(2, 67.));
        live.effects.pop();
        BaseKeys::prepare(&t, &live)
            .unwrap()
            .record(&mut t, 3, &live);
        assert_eq!(t.macros[0].keys[&3], 67.);
        let reopened: Timeline = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        let frame = reopened
            .variation_frame(&live, 3)
            .unwrap()
            .single_look()
            .unwrap();
        assert_eq!(frame.effects[0].id, 2);
        assert_eq!(frame.effects[0].amount, 67.);
        assert_eq!(frame.effects[1].amount, 42.);
    }

    #[test]
    fn palette_keys_use_the_current_inks_independently_of_base_keys() {
        let mut t = Timeline::default();
        let mut live = Params {
            mode: Mode::Indexed,
            black: 12.,
            ..Default::default()
        };
        let mut inks = [[0; 3], [64; 3], [128; 3], [255; 3]].map(Swatch::new);
        inks[1].off = true;
        inks[2].merged = Some(0);
        inks[2].print = inks[0].print;
        let first = palette_snapshot(&live, &t, Some(&inks)).unwrap();
        t.palette.keys.insert(0, first.to_vec());
        assert!(BaseKeys::prepare(&t, &live).is_err());
        assert!(palette_snapshot(&live, &t, None).is_err());
        assert!(palette_snapshot(&live, &t, Some(&[])).is_err());
        t.macros.push(Macro::parameter(Property::Black));
        BaseKeys::prepare(&t, &live)
            .unwrap()
            .record(&mut t, 5, &live);
        assert_eq!(t.macros[0].keys[&5], 12.);
        assert!(!t.palette.keys.contains_key(&5));
        inks[0].print = [20; 3];
        inks[2].print = inks[0].print;
        assert_eq!(
            palette_snapshot(&live, &t, Some(&inks)),
            Ok(inks.as_slice())
        );
        assert_ne!(t.palette.keys[&0], inks);
        assert!(live.palette.is_none());
        live.mode = Mode::Tonal;
        assert!(palette_snapshot(&live, &t, Some(&inks)).is_err());
    }

    #[test]
    fn set_key_records_singles_only_while_remove_key_clears_every_lane_here() {
        let mut t = Timeline::default();
        t.macros.push(Macro::parameter(Property::Angle));
        let mut group = Macro::parameter(Property::Noise);
        group.add_target(Property::Sharpen, 50., 0.);
        group.keys.insert(3, 72.);
        t.macros.push(group);
        let inks = vec![Swatch::new([42; 3])];
        t.palette.keys.insert(3, inks.clone());
        let params = Params {
            mode: Mode::Indexed,
            algorithm: Algorithm::Dots45,
            angle: 12.,
            palette: Some(vec![Swatch::new([127; 3])]),
            ..Default::default()
        };
        let mut look = variation();
        look.params = params.clone();
        t.transitions.keys.insert(3, look.clone());
        for frame in [3, 4] {
            BaseKeys::prepare(&t, &params)
                .unwrap()
                .record(&mut t, frame, &params);
        }
        assert_eq!(t.transitions.keys.len(), 1);
        assert_eq!(t.transitions.keys[&3], look);
        assert_eq!(t.macros[1].keys, [(3, 72.)].into());
        assert_eq!(t.palette.keys, [(3, inks)].into());
        remove(&mut t, 3);
        assert!(t.macros[1].keys.is_empty());
        assert_eq!(t.macros[1].value, 72.);
        assert!(t.transitions.keys.is_empty());
        assert!(!t.macros[0].keys.contains_key(&3));
        assert!(t.palette.keys.is_empty());
        assert_eq!(t.macros[0].keys[&4], 12.);
    }

    #[test]
    fn clicking_any_key_type_seeks_without_editing() {
        let mut t = Timeline {
            frames: 11,
            ..Default::default()
        };
        let mut track = Macro::parameter(Property::Angle);
        track.keys.extend([(0, 0.), (5, 45.)]);
        t.macros.push(track);
        t.palette.keys.insert(5, vec![Swatch::new([255; 3])]);
        t.transitions.keys.insert(5, variation());
        for lane in [Lane::Macro(0), Lane::Palette, Lane::Variations] {
            let ctx = egui::Context::default();
            let mut player = Player {
                playing: true,
                ..Default::default()
            };
            let mut timeline = Cow::Borrowed(&t);
            let pos = pos2(600., if lane == Lane::Macro(0) { 5.5 } else { 10. });
            for pressed in [None, Some(true), Some(false)] {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(pos2(0., 0.), vec2(900., 60.))),
                    ..Default::default()
                };
                input.events.push(egui::Event::PointerMoved(pos));
                if let Some(pressed) = pressed {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    });
                }
                let mut out = ctx.run_ui(input, |ui| {
                    let range = egui::emath::Rangef::new(400., 800.);
                    match lane {
                        Lane::Variations => {
                            transitions::row(ui, &mut player, range, &mut timeline, &[])
                        }
                        Lane::Palette => palette_row(ui, &mut player, range, &mut timeline),
                        Lane::Macro(index) => macros::row(
                            ui,
                            &mut player,
                            range,
                            &mut timeline,
                            index,
                            &Params::default(),
                        ),
                        Lane::Ruler => unreachable!(),
                    }
                });
                out.textures_delta.clear();
            }
            assert!(matches!(timeline, Cow::Borrowed(_)));
            assert_eq!(
                (player.frame, player.previewing(), player.playing),
                (5, true, false)
            );
        }
    }
}
