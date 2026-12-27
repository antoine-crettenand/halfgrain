use super::*;
use halfgrain::engine::effects::Field;
use halfgrain::motion::{Ease, Macro, Property};
use halfgrain::params::image_controls::{BLUR, HUE, SATURATION};
use std::ops::RangeInclusive;

#[derive(Default)]
pub(super) struct Editor {
    selected: Option<usize>,
    record: Record,
}

#[derive(Default)]
enum Record {
    #[default]
    Off,
    Armed,
    Writing {
        start: usize,
        time: f64,
        last: usize,
        edited: bool,
    },
    Ended,
}

impl Editor {
    pub(super) fn recording(&self) -> bool {
        matches!(self.record, Record::Writing { .. })
    }

    // The final sample belongs to the same undo entry as the rest of the take.
    pub(super) fn wrote_keys(&self) -> bool {
        matches!(self.record, Record::Writing { edited: true, .. })
    }
}

impl Player {
    pub(crate) fn edit_macro(&mut self, index: usize) {
        self.macros.selected = Some(index);
        self.macros.record = Record::Off;
        self.seek(self.frame);
    }
}

pub(crate) fn new_macro_name(timeline: &Timeline) -> String {
    (1..)
        .map(|i| format!("Macro {i}"))
        .find(|name| timeline.macros.iter().all(|m| &m.name != name))
        .unwrap()
}

pub(crate) fn macro_label(control: &Macro, params: &Params, timeline: &Timeline) -> String {
    match control.single_property() {
        Some(property) => tracks::property_label(property, params, timeline),
        None => match control.name.trim() {
            "" => "Macro",
            name => name,
        }
        .to_owned(),
    }
}

fn step_and_unit(property: Option<Property>) -> (f64, &'static str) {
    use Property::*;
    let Some(property) = property else {
        return (0.1, "%");
    };
    match property {
        Size | Pixel => (0.5, ""),
        Black | Mid | White | Depth => (1., ""),
        Angle => (1., "°"),
        Hue => (HUE.step, HUE.unit),
        Saturation => (SATURATION.step, SATURATION.unit),
        Blur => (BLUR.step, BLUR.unit),
        Effect { kind, field, .. } => Field::ALL
            .into_iter()
            .zip(kind.controls())
            .find_map(|(f, c)| c.filter(|_| f == field))
            .map_or((1., ""), |c| (c.step(), c.suffix)),
        Bleed | Sharpen | Noise | Spread | Gain | Drift | Motion | RemainingMotion => (1., "%"),
    }
}

pub(super) fn readout(control: &Macro, value: f64) -> String {
    let (_, unit) = step_and_unit(control.single_property());
    let number = egui::emath::format_with_decimals_in_range(value, 0..=2);
    format!("{number}{unit}")
}

fn range_field(
    ui: &mut Ui,
    value: &mut f64,
    range: RangeInclusive<f64>,
    (step, unit): (f64, &str),
    label: &str,
) {
    let (low, high) = range.into_inner();
    let before = *value;
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = vec2(2., 3.);
        ui.visuals_mut().widgets.inactive.weak_bg_fill = ui.visuals().extreme_bg_color;
        widgets::number(
            ui,
            egui::DragValue::new(value)
                .range(low..=high)
                .speed(step)
                .suffix(unit)
                .custom_formatter(|v, _| egui::emath::format_with_decimals_in_range(v, 0..=2))
                .custom_parser(|text| widgets::parse_number(text, unit)),
            Some([65., 24.]),
        )
        .on_hover_ui(|ui| {
            ui.label(format!("{label} · {low}{unit} to {high}{unit}"));
            ui.weak("Click to type · Drag to adjust");
        });
    });
    // Keyboard increments can overshoot DragValue's bounds.
    *value = if value.is_finite() {
        value.clamp(low, high)
    } else {
        before
    };
}

fn amount_limits(ui: &mut Ui, control: &Macro) -> [f64; 2] {
    let [mut min, mut max] = control.amount_range;
    ui.horizontal(|ui| {
        if widgets::row_label(ui, "Amount limits", widgets::LABEL)
            .on_hover_text(
                "Limit playback and recording without changing existing keys. Double-click to restore 0–100%.",
            )
            .double_clicked()
        {
            [min, max] = [0., 100.];
        }
        ui.weak("Min");
        range_field(ui, &mut min, 0.0..=max, step_and_unit(None), "Minimum Amount");
        ui.weak("Max");
        range_field(ui, &mut max, min..=100., step_and_unit(None), "Maximum Amount");
    });
    [min, max]
}

pub(super) fn new_button(ui: &mut Ui, player: &mut Player, timeline: &mut Cow<'_, Timeline>) {
    if ui
        .button("Macro…")
        .on_hover_text("Animate one setting or control several together with a single slider.")
        .clicked()
    {
        let index = timeline.macros.len();
        let name = new_macro_name(timeline);
        timeline.to_mut().macros.push(Macro::new(name));
        player.edit_macro(index);
        ui.close();
    }
}

pub(super) fn row(
    ui: &mut Ui,
    player: &mut Player,
    range: egui::emath::Rangef,
    timeline: &mut Cow<'_, Timeline>,
    index: usize,
    params: &Params,
) {
    ui.horizontal(|ui| {
        let control = &timeline.macros[index];
        let name = macro_label(control, params, timeline);
        let amount = readout(control, timeline.macro_value(index, player.frame));
        if ui
            .add_sized(
                [TRACK_LABEL, TRACK_HEIGHT],
                egui::Button::new((Icon::Styles.atom(), name.as_str()))
                    .right_text(egui::RichText::new(&amount).weak())
                    .frame_when_inactive(false)
                    .truncate(),
            )
            .on_hover_text(format!(
                "{name} · {amount} · Edit targets or record a gesture"
            ))
            .clicked()
        {
            player.edit_macro(index);
        }
        tracks::key_strip(
            ui,
            player,
            range,
            timeline,
            drag::Lane::Macro(index),
            "Click to seek · Drag a key to move it",
        );
    });
}

pub(super) fn window(
    ctx: &egui::Context,
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    params: &Params,
) {
    let Some(index) = player.macros.selected else {
        return;
    };
    if index >= timeline.macros.len() || player.render_open {
        player.macros = Editor::default();
        return;
    }
    let mut open = true;
    let mut remove = false;
    egui::Window::new("Macro")
        .open(&mut open)
        .default_pos(pos2(24., 100.))
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.set_width(336.);
            ui.spacing_mut().item_spacing = Vec2::splat(design::GAP);
            ui.push_id(index, |ui| {
                if timeline.macros[index].single_property().is_none() {
                    let mut name = timeline.macros[index].name.clone();
                    let changed = ui
                        .add(
                            egui::TextEdit::singleline(&mut name)
                                .char_limit(40)
                                .desired_width(ui.available_width())
                                .hint_text("Macro name"),
                        )
                        .changed();
                    if changed {
                        timeline.to_mut().macros[index].name = name;
                    }
                }
                if !timeline.macros[index].targets.is_empty() {
                    inspector::parameter_frame(ui).show(ui, |ui| {
                        perform(ui, player, timeline, index, params);
                    });
                }
                targets(ui, player, timeline, index, params);
                ui.separator();
                ui.horizontal(|ui| {
                    options(ui, player, timeline, index);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        remove = ui
                            .button("Remove macro")
                            .on_hover_text(
                                "Remove this macro and its keys. The original settings remain.",
                            )
                            .clicked();
                    });
                });
            });
        });
    if remove {
        timeline.to_mut().macros.remove(index);
    }
    if !open || remove || (!ctx.text_edit_focused() && ctx.input(|i| i.key_pressed(Key::Escape))) {
        player.macros = Editor::default();
    }
}

fn perform(
    ui: &mut Ui,
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    index: usize,
    params: &Params,
) {
    let control = &timeline.macros[index];
    let single = control.single_property();
    let (step, unit) = step_and_unit(single);
    let (low, high) = control.range().into_inner();
    // An ungrouped target can have a fractional span smaller than one inspector step.
    let step = if low < high {
        step.min((high - low) / 10.)
    } else {
        step
    };
    let current = timeline.macro_value(index, player.frame);
    let mut value = current;
    let response = ui
        .horizontal(|ui| {
            let label = single.map_or_else(
                || "Amount".to_owned(),
                |p| tracks::property_label(p, params, timeline),
            );
            ui.allocate_ui(vec2(widgets::LABEL, 20.), |ui| {
                ui.set_min_width(widgets::LABEL);
                ui.add(egui::Label::new(label).truncate());
            });
            ui.add_enabled_ui(low < high, |ui| {
                widgets::slider_body(ui, &mut value, low..=high, step, 0., unit)
            })
            .inner
        })
        .inner;
    // egui rounds to the nearest step after clamping to the slider bounds.
    let value = value.clamp(low, high);
    if single.is_some_and(|p| !uses_property(params, timeline, p)) {
        ui.weak("This setting is inactive in the current looks.");
    }
    // A remaining target keeps its limits when a group becomes a native track.
    if single.is_none() || control.amount_range != [0., 100.] {
        let limits = amount_limits(ui, control);
        if limits != control.amount_range {
            timeline.to_mut().macros[index].amount_range = limits;
            player.seek(player.frame);
        }
    }
    let mut field = timeline.macros[index].field;
    widgets::slider_with_help(
        ui,
        ("Field depth", "%"),
        Some("Paint a field in Motion to offset this macro across the picture."),
        &mut field,
        -100.0..=100.,
        1.,
        0.,
    );
    field = field.clamp(-100., 100.);
    if field != timeline.macros[index].field {
        timeline.to_mut().macros[index].field = field;
        player.seek(player.frame);
    }
    let down = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
    let now = ui.input(|i| i.time);
    if down && matches!(player.macros.record, Record::Armed) {
        let start = player.frame.max(timeline.start_frame);
        player.macros.record = Record::Writing {
            start,
            time: now,
            last: start,
            edited: false,
        };
    }
    if player.macros.recording() {
        write_gesture(player, timeline, index, now, value);
        ui.request_repaint();
    } else if !matches!(player.macros.record, Record::Ended) && value != current {
        let control = &mut timeline.to_mut().macros[index];
        if control.keys.is_empty() {
            control.value = value;
        } else {
            control.keys.insert(player.frame, value);
        }
        player.seek(player.frame);
    }
    if !down && matches!(player.macros.record, Record::Writing { .. } | Record::Ended) {
        player.macros.record = Record::Off;
    }
    ui.horizontal(|ui| {
        let armed = matches!(player.macros.record, Record::Armed | Record::Writing { .. });
        if ui
            .add_enabled(armed || low < high, egui::Button::selectable(armed, "Record"))
            .on_disabled_hover_text("Set different limits to record a gesture.")
            .on_hover_text(
                "Arm, then drag the slider. Release to stop. Only keys under the gesture are replaced.",
            )
            .clicked()
        {
            player.macros.record = if armed { Record::Off } else { Record::Armed };
            player.seek(player.frame);
        }
        if armed {
            ui.weak(if player.macros.recording() {
                "Release to stop"
            } else {
                "Drag to start"
            });
        } else if ui
            .button((Icon::SetKey.atom(), "Key value"))
            .on_hover_text("Set a key here. Once keyed, moving the slider writes at the current frame.")
            .clicked()
        {
            timeline.to_mut().macros[index]
                .keys
                .insert(player.frame, value);
            player.seek(player.frame);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.weak(format!("Frame {}", player.frame + 1));
        });
    });
}

// Record against elapsed time, even if the preview can't render every frame.
// Replace skipped keys only inside the gesture. All writes share the pointer drag's undo.
fn write_gesture(
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    index: usize,
    now: f64,
    value: f64,
) {
    let Record::Writing {
        start,
        time,
        last,
        mut edited,
    } = player.macros.record
    else {
        return;
    };
    let end = timeline.frames - 1;
    let frame = (start + ((now - time) * timeline.fps as f64) as usize).min(end);
    if frame != last || timeline.macros[index].keys.get(&frame) != Some(&value) {
        let keys = &mut timeline.to_mut().macros[index].keys;
        for gap in last + 1..frame {
            edited |= keys.remove(&gap).is_some();
        }
        edited |= keys.insert(frame, value) != Some(value);
    }
    player.seek(frame);
    player.macros.record = if frame == end {
        Record::Ended
    } else {
        Record::Writing {
            start,
            time,
            last: frame,
            edited,
        }
    };
}

fn options(ui: &mut Ui, player: &mut Player, timeline: &mut Cow<'_, Timeline>, index: usize) {
    let control = &timeline.macros[index];
    let (mut ease, mut repeat) = (control.ease, control.repeat);
    let mut clear = false;
    ui.menu_button("Automation", |ui| {
        ui.weak("Interpolation");
        for e in Ease::ALL {
            ui.selectable_value(&mut ease, e, e.label());
        }
        tracks::repeat_controls(ui, timeline.looping(), &mut repeat);
        ui.separator();
        clear = ui
            .add_enabled(!control.keys.is_empty(), egui::Button::new("Clear keys"))
            .on_hover_text("Keep the current value as a constant.")
            .clicked();
        if clear {
            ui.close();
        }
    });
    if clear || (ease, repeat) != (control.ease, control.repeat) {
        let current = timeline.macro_value(index, player.frame);
        let control = &mut timeline.to_mut().macros[index];
        (control.ease, control.repeat) = (ease, repeat);
        if clear {
            control.value = current;
            control.keys.clear();
        }
        player.seek(player.frame);
    }
}

fn targets(
    ui: &mut Ui,
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    index: usize,
    params: &Params,
) {
    ui.horizontal(|ui| {
        ui.menu_button("+ Add target", |ui| {
            let choices = tracks::available_properties(params, timeline);
            if choices.is_empty() {
                ui.weak("All active settings already belong to a macro.");
            }
            egui::ScrollArea::vertical()
                .max_height(258.)
                .show(ui, |ui| {
                    for property in choices {
                        if ui
                            .button(tracks::property_label(property, params, timeline))
                            .clicked()
                        {
                            let Some(value) = tracks::rendered_looks(params, timeline)
                                .find(|p| supports_property(p, property))
                                .and_then(|p| property.get(p))
                            else {
                                continue;
                            };
                            let current = timeline.macro_value(index, player.frame);
                            timeline.to_mut().macros[index].add_target(property, value, current);
                            player.seek(player.frame);
                            ui.close();
                        }
                    }
                });
        })
        .response
        .on_hover_text("Choose a setting that isn’t already in a macro.");
        if timeline.macros[index].targets.len() > 1 {
            ui.add_space((ui.available_width() - 182.).max(0.));
            for label in ["At 0%", "At 100%"] {
                ui.add_sized(
                    [65., 24.],
                    egui::Label::new(egui::RichText::new(label).weak()),
                );
            }
        }
    });
    match timeline.macros[index].targets.len() {
        0 => {
            ui.weak("Add one setting to animate it, or several to control them together.");
            return;
        }
        1 => return,
        _ => {}
    }
    widgets::panel_scroll()
        .id_salt("macro targets")
        .max_height(144.)
        .show(ui, |ui| {
            for j in 0..timeline.macros[index].targets.len() {
                let mapping = &timeline.macros[index].targets[j];
                let p = mapping.property;
                let Some(range) = p.range() else { continue };
                let (mut from, mut to) = (mapping.from, mapping.to);
                let remove = ui
                    .horizontal(|ui| {
                        let active = uses_property(params, timeline, p);
                        let text = tracks::property_label(p, params, timeline);
                        ui.add_enabled_ui(active, |ui| {
                            ui.set_width(148.);
                            ui.add(egui::Label::new(text).truncate());
                        })
                        .response
                        .on_disabled_hover_text("This setting is inactive in the current looks.");
                        let format = step_and_unit(Some(p));
                        range_field(ui, &mut from, range.clone(), format, "Value at 0%");
                        range_field(ui, &mut to, range, format, "Value at 100%");
                        ui.add_sized(
                            [24., 24.],
                            egui::Button::new("−").frame_when_inactive(false),
                        )
                        .on_hover_text("Remove this target")
                        .clicked()
                    })
                    .inner;
                if remove {
                    timeline.to_mut().macros[index].remove_target(j);
                    player.seek(player.frame);
                    break;
                }
                if (from, to) != (mapping.from, mapping.to) {
                    let target = &mut timeline.to_mut().macros[index].targets[j];
                    (target.from, target.to) = (from, to);
                    player.seek(player.frame);
                }
            }
        });
    if timeline.macros[index]
        .targets
        .iter()
        .any(|t| t.from == t.to)
    {
        ui.weak("Set different endpoints to move a fixed target.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use halfgrain::engine::effects::{Effect, EffectKind};

    #[test]
    fn readout_matches_the_inspector_for_singles_and_percent_for_a_group() {
        let effect = Effect {
            id: 2,
            ..Effect::new(EffectKind::Chromatic)
        };
        for (property, value, expected) in [
            (Property::Size, 7.5, "7.5"),
            (Property::Black, 212., "212"),
            (Property::Hue, -135., "-135°"),
            (Property::Saturation, -55., "-55%"),
            (Property::effect(&effect, Field::Size), 8., "8 px"),
            (Property::effect(&effect, Field::Angle), 270., "270°"),
        ] {
            let mut m = Macro::parameter(property);
            assert_eq!(readout(&m, value), expected);
            m.add_target(Property::Noise, 0., value);
            assert_eq!(readout(&m, 65.), "65%");
        }
    }
}
