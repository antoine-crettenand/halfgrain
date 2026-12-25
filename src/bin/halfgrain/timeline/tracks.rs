use super::*;
use drag::Lane;
use halfgrain::engine::effects::Field;
use halfgrain::engine::temporal::MotionKind;
use halfgrain::motion::{Ease, Property, Repeat, Track};
use halfgrain::params::image_controls::{BLUR, HUE, SATURATION};
use halfgrain::project::PatternParameter;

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
        Property::Effect { field, .. } => params
            .effects
            .iter()
            .any(|e| e.on && Property::effect(e, field) == property),
        Property::Black | Property::Mid | Property::White | Property::Sharpen | Property::Noise => {
            true
        }
    }
}

fn property_label(property: Property, live: &Params, timeline: &Timeline) -> String {
    let mut looks = timeline.transitions.keys.values().map(|key| &key.params);
    match property {
        Property::Pixel if looks.clone().any(|p| p.algorithm.is_fine()) => {
            if looks.any(|p| !p.algorithm.is_fine()) {
                return "Pixel size (fine)".into();
            }
            return "Pixel size".into();
        }
        Property::Size | Property::Effect { .. } => {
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
    for e in &params.effects {
        for (field, control) in Field::ALL.into_iter().zip(e.kind.controls()) {
            if control.is_some() {
                choices.push(Property::effect(e, field));
            }
        }
    }
    choices.retain(|&property| {
        if timeline.tracks.iter().any(|t| t.property == property) {
            return false;
        }
        if timeline.has_variations() {
            timeline
                .transitions
                .keys
                .values()
                .any(|look| supports_property(&look.params, property))
        } else {
            supports_property(params, property)
        }
    });
    choices
}

pub(super) fn animate(
    ui: &mut Ui,
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    params: &mut Params,
    extracted: Option<&Vec<Swatch>>,
    status: &mut String,
    variations: &[projects::VariationEntry],
) {
    let frame = player.frame;
    ui.menu_button((Icon::Animate.atom(), "Animate"), |ui| {
        ui.set_max_height(420.);
        egui::ScrollArea::vertical().show(ui, |ui| {
            let inks = params.mode == Mode::Indexed;
            if timeline.palette.keys.is_empty()
                && ui
                    .add_enabled(inks, egui::Button::new("Palette"))
                    .on_hover_text("Blend from one set of inks to another over time")
                    .on_disabled_hover_text("Palettes animate in Indexed mode")
                    .clicked()
            {
                let current = params.palette.as_ref().or(extracted).cloned();
                if let Some(p) = current {
                    params.palette = Some(p.clone());
                    timeline.to_mut().palette.keys.insert(frame, p);
                } else {
                    *status = "Wait for the preview to find the inks, then try again".into();
                }
                ui.close();
            }
            transitions::animate(ui, player, timeline, variations);
            ui.separator();
            for property in available_properties(params, timeline) {
                if ui
                    .button(property_label(property, params, timeline))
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

fn record(timeline: &mut Timeline, frame: usize, params: &Params) {
    for t in &mut timeline.tracks {
        t.record(params, frame);
    }
    if !timeline.palette.keys.is_empty()
        && let Some(p) = &params.palette
    {
        timeline.palette.keys.insert(frame, p.clone());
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
) {
    let recordable = !timeline.tracks.is_empty() || !timeline.palette.keys.is_empty();
    if !recordable && !timeline.has_variations() {
        return;
    }
    if recordable
        && ui
            .add_enabled(
                !player.preview,
                egui::Button::new((Icon::SetKey.atom(), "Set key")),
            )
            .on_hover_text("Record animated settings and inks at this frame")
            .on_disabled_hover_text("Choose Edit live, change the settings, then set a key")
            .clicked()
    {
        record(timeline.to_mut(), player.frame, params);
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
            created: 0,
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
    fn set_key_only_records_parameters_while_remove_key_clears_all_lanes_here() {
        let mut t = Timeline::default();
        t.tracks.push(Track::new(Property::Angle));
        t.transitions.keys.insert(3, variation());
        t.palette.keys.insert(3, vec![]);
        let params = Params {
            angle: 12.,
            palette: Some(vec![Swatch::new([127; 3])]),
            ..Default::default()
        };
        record(&mut t, 3, &params);
        record(&mut t, 4, &params);
        assert_eq!(t.transitions.keys.len(), 1);
        assert_eq!(t.transitions.keys[&3], variation());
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
