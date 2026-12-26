use super::*;
use drag::Lane;
use halfgrain::engine::effects::{EffectKind, Field};
use halfgrain::engine::temporal::MotionKind;
use halfgrain::motion::{Ease, Property, Repeat, Track};
use halfgrain::params::image_controls::{BLUR, HUE, SATURATION};
use halfgrain::project::PatternParameter;
use std::collections::HashSet;

fn supports_property(params: &Params, property: Property) -> bool {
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

fn rendered_looks<'a>(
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

fn uses_property(live: &Params, timeline: &Timeline, property: Property) -> bool {
    // Variation frames are independent prints with no persistence history.
    if timeline.has_variations()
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

fn property_label(property: Property, live: &Params, timeline: &Timeline) -> String {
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

fn available_properties(params: &Params, timeline: &Timeline) -> Vec<Property> {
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
    choices.retain(|&property| {
        !timeline.tracks.iter().any(|t| t.property == property)
            && uses_property(params, timeline, property)
    });
    choices
}

fn palette_snapshot<'a>(
    params: &Params,
    timeline: &Timeline,
    inks: Option<&'a [Swatch]>,
) -> Result<Option<&'a [Swatch]>, &'static str> {
    if params.mode != Mode::Indexed
        || !rendered_looks(params, timeline).any(|p| p.mode == Mode::Indexed)
    {
        return Ok(None);
    }
    inks.filter(|inks| !inks.is_empty())
        .map(Some)
        .ok_or("Choose Edit live and wait for the preview to find the inks.")
}

pub(super) fn animate(
    ui: &mut Ui,
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    params: &Params,
    inks: Option<&[Swatch]>,
    variations: &[projects::VariationEntry],
) {
    let frame = player.frame;
    ui.menu_button((Icon::Animate.atom(), "Animate"), |ui| {
        ui.set_max_height(420.);
        egui::ScrollArea::vertical().show(ui, |ui| {
            let snapshot = palette_snapshot(params, timeline, inks).and_then(|inks| {
                inks.ok_or("Palette animation requires an Indexed live picture and an Indexed look on the timeline.")
            });
            if timeline.palette.keys.is_empty()
                && ui
                    .add_enabled(snapshot.is_ok(), egui::Button::new("Palette"))
                    .on_hover_text("Blend from one set of inks to another over time")
                    .on_disabled_hover_text(snapshot.err().unwrap_or_default())
                    .clicked()
                && let Ok(palette) = snapshot
            {
                timeline
                    .to_mut()
                    .palette
                    .keys
                    .insert(frame, palette.to_vec());
                ui.close();
            }
            transitions::animate(ui, player, timeline, variations);
            ui.separator();
            for property in available_properties(params, timeline) {
                if ui
                    .add_enabled(
                        supports_property(params, property),
                        egui::Button::new(property_label(property, params, timeline)),
                    )
                    .on_disabled_hover_text(
                        "Apply a variation with this setting to edit and record its value.",
                    )
                    .clicked()
                {
                    let mut track = Track::new(property);
                    track.record(params, frame);
                    timeline.to_mut().tracks.push(track);
                    ui.close();
                }
            }
        });
    })
    .response
    .on_hover_text("Add a setting, palette or variation at this frame");
}

struct Recording<'a> {
    properties: Vec<usize>,
    palette: Option<&'a [Swatch]>,
}

impl<'a> Recording<'a> {
    // Resolve every active lane before touching the timeline. A pending
    // extraction must not leave new numeric keys behind without their inks.
    fn prepare(
        timeline: &Timeline,
        params: &Params,
        inks: Option<&'a [Swatch]>,
    ) -> Result<Self, &'static str> {
        let palette = if timeline.palette.keys.is_empty() {
            None
        } else {
            palette_snapshot(params, timeline, inks)?
        };
        let properties: Vec<_> = timeline
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                supports_property(params, t.property) && uses_property(params, timeline, t.property)
            })
            .map(|(i, _)| i)
            .collect();
        if properties.is_empty() && palette.is_none() {
            return Err("Choose a live look that supports an active track.");
        }
        Ok(Self {
            properties,
            palette,
        })
    }

    fn record(self, timeline: &mut Timeline, frame: usize, params: &Params) {
        for i in self.properties {
            timeline.tracks[i].record(params, frame);
        }
        if let Some(inks) = self.palette {
            timeline.palette.keys.insert(frame, inks.to_vec());
        }
    }
}
fn remove(timeline: &mut Timeline, frame: usize) {
    for t in &mut timeline.tracks {
        t.keys.remove(&frame);
    }
    timeline.palette.keys.remove(&frame);
    timeline.transitions.keys.remove(&frame);
    timeline.tracks.retain(|t| !t.keys.is_empty());
}
pub(super) fn keys(
    ui: &mut Ui,
    player: &Player,
    timeline: &mut Cow<'_, Timeline>,
    params: &Params,
    inks: Option<&[Swatch]>,
) {
    let recordable = !timeline.tracks.is_empty() || !timeline.palette.keys.is_empty();
    if !recordable && !timeline.has_variations() {
        return;
    }
    let recording = if player.preview {
        Err("Choose Edit live, change the settings, then set a key")
    } else {
        Recording::prepare(timeline, params, inks)
    };
    if recordable
        && ui
            .add_enabled(
                recording.is_ok(),
                egui::Button::new((Icon::SetKey.atom(), "Set key")),
            )
            .on_hover_text("Record active settings and inks from the live picture at this frame")
            .on_disabled_hover_text(recording.as_ref().err().copied().unwrap_or_default())
            .clicked()
        && let Ok(recording) = recording
    {
        recording.record(timeline.to_mut(), player.frame, params);
    }
    let here = timeline
        .tracks
        .iter()
        .any(|t| t.keys.contains_key(&player.frame))
        || timeline.palette.keys.contains_key(&player.frame)
        || timeline.transitions.keys.contains_key(&player.frame);
    if ui
        .add_enabled(
            here,
            egui::Button::new((Icon::RemoveKey.atom(), "Remove key")),
        )
        .on_hover_text("Remove the keys at this frame")
        .clicked()
    {
        remove(timeline.to_mut(), player.frame);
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
    let mut remove = None;
    for i in 0..timeline.tracks.len() {
        if ui
            .push_id(("track", i), |ui| {
                track_row(ui, player, range, timeline, Some(i), params)
            })
            .inner
        {
            remove = Some(i);
        }
    }
    if let Some(i) = remove {
        timeline.to_mut().tracks.remove(i);
    }
    if !timeline.palette.keys.is_empty()
        && ui
            .push_id("palette track", |ui| {
                track_row(ui, player, range, timeline, None, params)
            })
            .inner
    {
        timeline.to_mut().palette.keys.clear();
    }
}
fn track_row(
    ui: &mut Ui,
    player: &mut Player,
    range: egui::emath::Rangef,
    timeline: &mut Cow<'_, Timeline>,
    index: Option<usize>,
    params: &Params,
) -> bool {
    let palette = &timeline.palette;
    let (label, mut ease, mut repeat, remove_hint, hint) = match index.map(|i| &timeline.tracks[i])
    {
        Some(t) => (
            property_label(t.property, params, timeline),
            t.ease,
            t.repeat,
            "Remove this track",
            "Click to seek · Drag a key to move it",
        ),
        None => (
            "Palette".into(),
            palette.ease,
            palette.repeat,
            "Stop animating the palette",
            "Click to seek · Drag a key to move it. Set key records the current inks.",
        ),
    };
    let mut recolour = palette.recolour;
    let previous = (ease, repeat, recolour);
    let remove = ui
        .horizontal(|ui| {
            let button = label_button(ui, &label)
                .on_hover_text(format!(
                    "{label} · {} · {}",
                    ease.label(),
                    if timeline.looping() { "Seamless loop" } else { repeat.label() }
                ));
            let remove = popup(&button, 242., |ui| {
                ui.strong(&label);
                ui.separator();
                if index.is_none() {
                    ui.weak("Palette mode");
                    segments(ui, &mut recolour, &[(false, "Recalculate"), (true, "Recolour")]);
                    if recolour {
                        ui.weak("Colours follow the first key’s ink order. Missing inks keep their original colour.");
                    }
                    ui.separator();
                }
                ui.weak("Interpolation");
                for e in Ease::ALL {
                    ui.selectable_value(&mut ease, e, e.label());
                }
                ui.add_space(3.);
                repeat_controls(ui, timeline.looping(), &mut repeat);
                ui.separator();
                if ui.button(remove_hint).clicked() {
                    ui.close();
                    return true;
                }
                false
            })
            .unwrap_or(false);
            key_strip(ui, player, range, timeline, index.map_or(Lane::Palette, Lane::Number), hint);
            remove
        })
        .inner;
    if (ease, repeat, recolour) != previous {
        let t = timeline.to_mut();
        if let Some(i) = index {
            let track = &mut t.tracks[i];
            (track.ease, track.repeat) = (ease, repeat);
        } else {
            (t.palette.ease, t.palette.repeat, t.palette.recolour) = (ease, repeat, recolour);
        }
    }
    remove
}

pub(super) fn label_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add_sized(
        [TRACK_LABEL, 24.],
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
    let (row, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::click_and_drag());
    let painter = ui.painter();
    let y = row.center().y;
    let strip = drag::Strip {
        range,
        last: timeline.frames - 1,
        y,
        lane,
    };
    let hit = match lane {
        Lane::Number(i) => strip.hit(&response, timeline.tracks[i].keys.keys().copied()),
        Lane::Palette => strip.hit(&response, timeline.palette.keys.keys().copied()),
        Lane::Variations => strip.hit(&response, timeline.transitions.keys.keys().copied()),
        Lane::Ruler => unreachable!("the ruler uses its own scrubber"),
    };
    let moving = strip.interact(ui, &response, hit, player, timeline);
    painter.line_segment(
        [pos2(range.min, y), pos2(range.max, y)],
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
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
    if let Lane::Number(i) = lane {
        for &f in timeline.tracks[i].keys.keys() {
            mark(f, None);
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

        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                center + vec2(0., -5.),
                center + vec2(5., 0.),
                center + vec2(0., 5.),
                center + vec2(-5., 0.),
            ],
            colour,
            egui::Stroke::NONE,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use halfgrain::project::Variation;

    fn variation() -> Variation {
        Variation {
            name: "Newsprint".into(),
            params: Params::default(),
        }
    }

    #[test]
    fn animate_only_offers_controls_used_by_the_rendered_looks() {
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
        t.tracks = vec![Track::new(Motion), Track::new(RemainingMotion)];
        for (frame, selected, remaining) in [(0, 20., 0.), (2, 60., 40.)] {
            p.temporal.amount = selected;
            p.temporal.other.amount = remaining;
            Recording::prepare(&t, &p, None)
                .unwrap()
                .record(&mut t, frame, &p);
        }
        let mid = t.sample(&p, 1).temporal;
        assert_eq!((mid.amount, mid.other.amount), (40., 20.));
        p.temporal.kind = MotionKind::Off;
        Recording::prepare(&t, &p, None)
            .unwrap()
            .record(&mut t, 3, &p);
        assert!(!t.tracks[0].keys.contains_key(&3));
        assert_eq!(t.tracks[1].keys[&3], 40.);
    }

    #[test]
    fn image_tracks_keep_recorded_values_when_colour_controls_are_hidden() {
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
            let mut track = Track::new(property);
            track.record(&base, 0);
            track.record(&colour, 2);
            timeline.tracks.push(track);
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
        let mut track = Track::new(Property::Spread);
        track.keys.insert(0, 38.);
        t.tracks.push(track);
        p.split.enabled = false;
        assert!(!available_properties(&p, &t).contains(&Property::Spread));
        assert_eq!(t.sample(&p, 0).spread, 38.);
    }

    #[test]
    fn animate_menu_only_hides_the_effect_control_already_tracked() {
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
        let mut track = Track::new(amount);
        track.record(&p, 0);
        t.tracks.push(track);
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
    fn variation_tracks_require_a_matching_live_control_and_keep_effect_identity() {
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
        assert_eq!(palette_snapshot(&live, &t, Some(&inks)), Ok(None));
        let mut second = first.clone();
        second.params.mode = Mode::Indexed;
        second.params.effects.reverse();
        t.transitions.keys.insert(3, second);
        assert_eq!(
            palette_snapshot(&live, &t, Some(&inks)),
            Ok(Some(inks.as_slice()))
        );
        let choices = available_properties(&live, &t);
        assert_eq!(choices.iter().filter(|&&p| p == a).count(), 1);
        assert!(choices.contains(&b));
        assert!(!choices.contains(&unrelated));
        assert!(!supports_property(&live, b));
        assert_ne!(property_label(a, &live, &t), property_label(b, &live, &t));
        t.tracks.push(Track::new(b));
        assert!(Recording::prepare(&t, &live, None).is_err());
        live.effects.insert(0, glow(2, 67.));
        live.effects.pop();
        Recording::prepare(&t, &live, None)
            .unwrap()
            .record(&mut t, 3, &live);
        assert_eq!(t.tracks[0].keys[&3], 67.);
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
    fn pending_palette_blocks_all_active_keys_and_dormant_palettes_are_untouched() {
        let mut t = Timeline::default();
        t.tracks.push(Track::new(Property::Black));
        let mut live = Params {
            mode: Mode::Indexed,
            black: 12.,
            ..Default::default()
        };
        let mut inks = [[0; 3], [64; 3], [128; 3], [255; 3]].map(Swatch::new);
        inks[1].off = true;
        inks[2].merged = Some(0);
        inks[2].print = inks[0].print;
        let first = palette_snapshot(&live, &t, Some(&inks)).unwrap().unwrap();
        t.palette.keys.insert(0, first.to_vec());
        assert!(Recording::prepare(&t, &live, None).is_err());
        assert!(t.tracks[0].keys.is_empty());
        inks[0].print = [20; 3];
        inks[2].print = inks[0].print;
        Recording::prepare(&t, &live, Some(&inks))
            .unwrap()
            .record(&mut t, 5, &live);
        assert_eq!(t.palette.keys[&5], inks);
        assert_ne!(t.palette.keys[&0], inks);
        assert!(live.palette.is_none());
        live.mode = Mode::Tonal;
        live.palette = Some(vec![Swatch::new([200; 3])]);
        live.black = 18.;
        Recording::prepare(&t, &live, live.palette.as_deref())
            .unwrap()
            .record(&mut t, 5, &live);
        assert_eq!(t.palette.keys[&5], inks);
        assert_eq!(t.tracks[0].keys[&5], 18.);
    }

    #[test]
    fn set_key_only_records_parameters_while_remove_key_clears_all_lanes_here() {
        let mut t = Timeline::default();
        t.tracks.push(Track::new(Property::Angle));
        t.palette.keys.insert(3, vec![]);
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
            Recording::prepare(&t, &params, params.palette.as_deref())
                .unwrap()
                .record(&mut t, frame, &params);
        }
        assert_eq!(t.transitions.keys.len(), 1);
        assert_eq!(t.transitions.keys[&3], look);
        remove(&mut t, 3);
        assert!(t.transitions.keys.is_empty());
        assert!(!t.tracks[0].keys.contains_key(&3));
        assert!(!t.palette.keys.contains_key(&3));
        assert_eq!(t.tracks[0].keys[&4], 12.);
        assert_eq!(t.palette.keys[&4], params.palette.unwrap());
    }

    #[test]
    fn clicking_any_key_type_seeks_without_editing() {
        let mut t = Timeline {
            frames: 11,
            ..Default::default()
        };
        let mut track = Track::new(Property::Angle);
        track.keys.insert(5, 45.);
        t.tracks.push(track);
        t.palette.keys.insert(5, vec![Swatch::new([255; 3])]);
        t.transitions.keys.insert(5, variation());
        for lane in [Lane::Number(0), Lane::Palette, Lane::Variations] {
            let ctx = egui::Context::default();
            let mut player = Player {
                playing: true,
                ..Default::default()
            };
            let mut timeline = Cow::Borrowed(&t);
            let pos = pos2(600., 10.);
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
                    if lane == Lane::Variations {
                        transitions::row(ui, &mut player, range, &mut timeline, &[]);
                    } else {
                        let index = (lane == Lane::Number(0)).then_some(0);
                        assert!(!track_row(
                            ui,
                            &mut player,
                            range,
                            &mut timeline,
                            index,
                            &Params::default()
                        ));
                    }
                });
                out.textures_delta.clear();
            }
            assert!(matches!(timeline, Cow::Borrowed(_)));
            assert_eq!(
                (player.frame, player.preview, player.playing),
                (5, true, false)
            );
        }
    }
}
