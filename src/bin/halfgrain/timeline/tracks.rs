use super::*;
use halfgrain::engine::effects::Field;
use halfgrain::motion::{Ease, Property, Repeat, Track};

pub(super) fn animate(
    ui: &mut Ui,
    frame: usize,
    timeline: &mut Cow<'_, Timeline>,
    params: &mut Params,
    extracted: Option<&Vec<Swatch>>,
    status: &mut String,
) {
    ui.menu_button((Icon::Animate.atom(), "Animate"), |ui| {
        ui.set_max_height(420.);
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut choices: Vec<Property> = Property::BASIC.to_vec();
            for e in &params.effects {
                for (field, c) in Field::ALL.into_iter().zip(e.kind.controls()) {
                    if c.is_some() {
                        choices.push(Property::Effect { id: e.id, field });
                    }
                }
            }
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
            ui.separator();
            for property in choices {
                if (property == Property::Pixel && !params.algorithm.is_fine())
                    || (property == Property::Size && params.algorithm == Algorithm::BeamModulation)
                {
                    continue;
                }
                if timeline.tracks.iter().any(|t| t.property == property) {
                    continue;
                }
                if ui.button(property.label(params)).clicked() {
                    let mut track = Track::new(property);
                    if let Some(v) = property.get(params) {
                        track.keys.insert(frame, v);
                    }
                    timeline.to_mut().tracks.push(track);
                    ui.close();
                }
            }
        });
    })
    .response
    .on_hover_text("Add a track for one setting, keyed at this frame");
}

fn record(timeline: &mut Timeline, frame: usize, params: &Params) {
    for t in &mut timeline.tracks {
        if let Some(v) = t.property.get(params) {
            t.keys.insert(frame, v);
        }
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
    timeline.tracks.retain(|t| !t.keys.is_empty());
}
pub(super) fn keys(
    ui: &mut Ui,
    player: &Player,
    timeline: &mut Cow<'_, Timeline>,
    params: &Params,
) {
    if timeline.tracks.is_empty() && timeline.palette.keys.is_empty() {
        return;
    }
    if ui
        .add_enabled(
            !player.preview,
            egui::Button::new((Icon::SetKey.atom(), "Set key")),
        )
        .on_hover_text("Record every animated setting at this frame")
        .on_disabled_hover_text("Choose Edit live, change the settings, then set a key")
        .clicked()
    {
        record(timeline.to_mut(), player.frame, params);
    }
    let here = timeline
        .tracks
        .iter()
        .any(|t| t.keys.contains_key(&player.frame))
        || timeline.palette.keys.contains_key(&player.frame);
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
) {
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
            t.property.label(params),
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
            let button = ui
                .add_sized(
                    [TRACK_LABEL, 24.],
                    egui::Button::new(&label)
                        .right_text(egui::RichText::new("…").weak())
                        .truncate()
                        .frame_when_inactive(false),
                )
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
                if timeline.looping() {
                    ui.weak("Seamless loop controls repeat.");
                } else {
                    ui.weak("Repeat");
                    segments(
                        ui,
                        &mut repeat,
                        &[
                            (Repeat::Once, "Once"),
                            (Repeat::Loop, "Loop"),
                            (Repeat::PingPong, "Ping-pong"),
                        ],
                    );
                }
                ui.separator();
                if ui.button(remove_hint).clicked() {
                    ui.close();
                    return true;
                }
                false
            })
            .unwrap_or(false);
            key_strip(ui, player, range, timeline, index, hint);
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

fn key_strip(
    ui: &mut Ui,
    player: &mut Player,
    range: egui::emath::Rangef,
    timeline: &mut Cow<'_, Timeline>,
    index: Option<usize>,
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
        lane: index.map_or(drag::Lane::Palette, drag::Lane::Number),
    };
    let hit = match index {
        Some(i) => strip.hit(&response, timeline.tracks[i].keys.keys().copied()),
        None => strip.hit(&response, timeline.palette.keys.keys().copied()),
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
    if let Some(i) = index {
        for &f in timeline.tracks[i].keys.keys() {
            mark(f, None);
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
    #[test]
    fn clicking_either_key_type_seeks_without_editing() {
        let mut t = Timeline {
            frames: 11,
            ..Default::default()
        };
        let mut track = Track::new(Property::Angle);
        track.keys.insert(5, 45.);
        t.tracks.push(track);
        t.palette.keys.insert(5, vec![Swatch::new([255; 3])]);
        for index in [Some(0), None] {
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
                    assert!(!track_row(
                        ui,
                        &mut player,
                        egui::emath::Rangef::new(400., 800.),
                        &mut timeline,
                        index,
                        &Params::default()
                    ));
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
