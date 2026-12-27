use super::*;
use halfgrain::motion::{Macro, Timeline};
use widgets::{Animation, AnimationAction};

const KEYS: &str = "inspector keys";
const BUTTON: f32 = 20.;

#[derive(Clone, Copy, Default)]
struct Binding {
    key: Option<bool>,
    evaluated: Option<(f64, Animation)>,
}

type Bindings = HashMap<Property, Binding>;

fn reference_only(property: Property) -> bool {
    matches!(
        property,
        Property::Size | Property::Pixel | Property::Angle | Property::Depth | Property::Bleed
    )
}

// Keep the lookup local to this inspector pass. Sliders borrow individual live values
// while the timeline edits are applied after those borrows end.
pub(super) fn controls(app: &mut App, ui: &mut Ui) {
    let player = &app.studio.player;
    let Some(doc) = app
        .doc()
        .filter(|d| player.open && !d.book.timeline.macros.is_empty())
    else {
        app.controls(ui);
        return;
    };
    let timeline = &doc.book.timeline;
    let live = &app.store.active.params;
    let reference = app.pattern_target() == patterns::Target::default();
    // Sample once per pass. Where a field or transition mixes several looks,
    // show the macro at the playhead before local offsets.
    let sample = player.previewing().then(|| {
        if timeline.has_variations()
            && !timeline.mixes_field_samples()
            && let Some(look) = app.variation_frame().and_then(|frame| frame.single_look())
        {
            return look;
        }
        timeline.sample(live, player.frame)
    });
    let mut bindings = Bindings::new();
    let mut base_sample = None;
    for (index, control) in timeline.macros.iter().enumerate() {
        let key = control
            .single_property()
            .map(|_| control.keys.contains_key(&player.frame));
        for target in &control.targets {
            let property = target.property;
            if (!reference && reference_only(property))
                || !timeline::supports_property(live, property)
                || !timeline::uses_property(live, timeline, property)
            {
                continue;
            }
            let driver = if key.is_some() {
                let (min, max) = control.range().into_inner();
                Animation::Key { min, max }
            } else {
                Animation::Group(index)
            };
            let evaluated = sample.as_ref().and_then(|p| {
                // A variation can omit an effect used by other looks. Keep
                // its inspector control bound to the track in that case.
                let value = property.get(p).or_else(|| {
                    property
                        .get(base_sample.get_or_insert_with(|| timeline.sample(live, player.frame)))
                })?;
                Some((value, driver))
            });
            bindings.insert(property, Binding { key, evaluated });
        }
    }
    if bindings.is_empty() {
        app.controls(ui);
        return;
    }
    // The renderer can clamp the other two handles when one level moves.
    if let Some(p) = &sample
        && LEVELS
            .iter()
            .any(|property| bindings.contains_key(property))
    {
        for property in LEVELS {
            if let Some(value) = property.get(p)
                && Some(value) != property.get(live)
            {
                bindings.entry(property).or_insert(Binding {
                    key: None,
                    evaluated: Some((value, Animation::Constrained)),
                });
            }
        }
    }
    let mut info = egui::UiStackInfo::default();
    if bindings.values().any(|binding| binding.key.is_some()) {
        info = info.with_tag_value(
            widgets::SLIDER_TRAILING,
            BUTTON + ui.spacing().item_spacing.x,
        );
    }
    let info = info.with_tag_value(KEYS, bindings);
    ui.scope_builder(egui::UiBuilder::new().ui_stack_info(info), |ui| {
        app.controls(ui)
    });
}

fn binding(ui: &Ui, property: Property) -> Binding {
    ui.stack()
        .iter()
        .find_map(|s| s.tags().get_downcast::<Bindings>(KEYS))
        .and_then(|bindings| bindings.get(&property))
        .copied()
        .unwrap_or_default()
}

pub(super) fn parameter<R>(
    ui: &mut Ui,
    property: Property,
    base: &mut f64,
    draw: impl FnOnce(&mut Ui, &mut f64) -> R,
) -> R {
    let binding = binding(ui, property);
    let mut builder = egui::UiBuilder::new();
    let mut value = *base;
    if let Some((sampled, driver)) = binding.evaluated {
        value = sampled;
        builder = builder.ui_stack_info(
            egui::UiStackInfo::default().with_tag_value(widgets::ANIMATED_VALUE, driver),
        );
    }
    let row = ui.scope_builder(builder, |ui| draw(ui, &mut value));
    match binding.evaluated {
        Some((shown, Animation::Key { .. })) if value != shown => queue_key(ui, property, value),
        None => *base = value,
        _ => {}
    }
    if let Some(filled) = binding.key {
        let center = pos2(
            ui.max_rect().right() - BUTTON / 2.,
            row.response.rect.center().y,
        );
        let rect = Rect::from_center_size(center, vec2(BUTTON, 22.));
        let response = ui.interact(rect, row.response.id.with("key"), Sense::click());
        diamond(
            ui,
            response,
            property,
            filled,
            binding.evaluated.map(|v| v.0),
        );
    }
    if row.response.enabled() && row.response.container_secondary_clicked() {
        Request::Menu(property).send(ui);
    }
    row.inner
}

const LEVELS: [Property; 3] = [Property::Black, Property::Mid, Property::White];

pub(super) fn levels(ui: &mut Ui, values: [f64; 3], defaults: [f64; 3]) -> [f64; 3] {
    let bindings = LEVELS.map(|property| binding(ui, property));
    let (levels, context) = widgets::ramp_with_buttons(
        ui,
        "Levels",
        ["Black point", "Midtone", "White point"],
        values,
        defaults,
        |ui, i| {
            if let Some(filled) = bindings[i].key {
                let (_, response) = ui.allocate_exact_size(vec2(BUTTON, 22.), Sense::click());
                diamond(
                    ui,
                    response,
                    LEVELS[i],
                    filled,
                    bindings[i].evaluated.map(|v| v.0),
                );
            }
            bindings[i].evaluated
        },
    );
    for (property, key) in LEVELS.into_iter().zip(levels.keys) {
        if let Some(value) = key {
            queue_key(ui, property, value);
        }
    }
    if let Some(i) = context {
        Request::Menu(LEVELS[i]).send(ui);
    }
    levels.base
}

fn diamond(ui: &Ui, r: egui::Response, property: Property, filled: bool, evaluated: Option<f64>) {
    let rect = r.rect;
    let accent = ui.visuals().selection.bg_fill;
    let fill = if filled { accent } else { Color32::TRANSPARENT };
    design::hover(ui, &r, rect);
    widgets::diamond(ui, rect.center(), fill, Stroke::new(1.3, accent));
    let hint = if filled {
        "Remove this parameter’s key at the playhead"
    } else {
        "Key the displayed value at the playhead"
    };
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, r.enabled(), filled, hint));
    if r.secondary_clicked() {
        Request::Menu(property).send(ui);
    }
    if r.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(hint)
        .clicked()
    {
        Request::Toggle(property, evaluated).send(ui);
    }
}

#[derive(Clone, Copy)]
enum Request {
    Menu(Property),
    Toggle(Property, Option<f64>),
}

impl Request {
    fn send(self, ui: &Ui) {
        ui.data_mut(|d| d.insert_temp(egui::Id::unique("inspector animation"), Some(self)));
    }
}

enum Action {
    Animate,
    Add(usize),
    Edit(usize),
}

// Slider callbacks borrow the base settings. Apply their keys together after
// the inspector releases them, so even a Levels reset has a single undo step.
type KeyEdits = Vec<(Property, f64)>;

fn queue_key(ui: &Ui, property: Property, value: f64) {
    ui.data_mut(|d| {
        d.get_temp_mut_or_default::<KeyEdits>(egui::Id::unique("inspector key edits"))
            .push((property, value));
    });
}

impl App {
    fn apply_inspector_keys(&mut self, ui: &Ui, edits: KeyEdits) {
        let player = &mut self.studio.player;
        let Some((doc, editor)) = self.store.editing() else {
            return;
        };
        let timeline = &mut doc.book.timeline;
        let mut changed = false;
        player.playing = false;
        for (property, value) in edits {
            let Some(index) = timeline
                .macros
                .iter()
                .position(|m| m.single_property() == Some(property))
            else {
                continue;
            };
            let control = &timeline.macros[index];
            let (min, max) = control.range().into_inner();
            let value = value.clamp(min, max);
            if control.keys.get(&player.frame) == Some(&value) {
                continue;
            }
            if !changed && !self.dragging {
                doc.book
                    .history
                    .record(history::Edit::Timeline(Box::new(timeline.clone())), editor);
            }
            timeline.macros[index].keys.insert(player.frame, value);
            changed = true;
        }
        if changed {
            self.dragging = ui.input(|i| i.pointer.primary_down());
            self.request_preview();
        }
    }

    fn toggle_parameter_key(&mut self, property: Property, evaluated: Option<f64>) {
        let player = &mut self.studio.player;
        let Some((doc, editor)) = self.store.editing() else {
            return;
        };
        let timeline = &mut doc.book.timeline;
        let Some(index) = timeline
            .macros
            .iter()
            .position(|m| m.single_property() == Some(property))
        else {
            return;
        };
        doc.book
            .history
            .record(history::Edit::Timeline(Box::new(timeline.clone())), editor);
        let control = &mut timeline.macros[index];
        if control.keys.contains_key(&player.frame) {
            control.remove_key(player.frame);
        } else if let Some(value) = evaluated {
            let (min, max) = control.range().into_inner();
            control.keys.insert(player.frame, value.clamp(min, max));
        } else {
            control.record(&editor.params, player.frame);
        }
        player.seek(player.frame);
        self.request_preview();
    }

    pub(super) fn animation_menu(&mut self, ui: &mut Ui) {
        if let Some(edits) =
            ui.data_mut(|d| d.remove_temp::<KeyEdits>(egui::Id::unique("inspector key edits")))
        {
            self.apply_inspector_keys(ui, edits);
        }
        match AnimationAction::take(ui) {
            Some(AnimationAction::Pause) => self.studio.player.playing = false,
            Some(AnimationAction::OpenMacro(index)) => {
                self.studio.player.edit_macro(index);
                ui.ctx().request_repaint();
            }
            None => {}
        }
        let request = ui.data_mut(|d| {
            d.remove_temp::<Option<Request>>(egui::Id::unique("inspector animation"))
                .flatten()
        });
        if let Some(Request::Toggle(property, evaluated)) = request {
            self.toggle_parameter_key(property, evaluated);
            return;
        }
        let Some(doc) = self.doc() else { return };
        let id = egui::Id::unique(("animation menu", doc.id));
        if let Some(Request::Menu(property)) = request {
            ui.data_mut(|d| d.insert_temp(id, property));
            self.studio.player.playing = false;
        } else if !egui::Popup::is_id_open(ui.ctx(), id) {
            return;
        }
        let Some(property) = ui.data(|d| d.get_temp::<Property>(id)) else {
            return;
        };
        let action = egui::Popup::menu(&ui.response())
            .id(id)
            .at_pointer_fixed()
            .open_memory(request.map(|_| egui::SetOpenCommand::Bool(true)))
            .show(|ui| {
                menu(
                    ui,
                    &self.store.active.params,
                    &self.doc()?.book.timeline,
                    self.pattern_target(),
                    property,
                )
            })
            .and_then(|r| r.inner);
        if let Some(action) = action {
            self.animate_setting(property, action);
        }
    }

    fn animate_setting(&mut self, property: Property, action: Action) {
        let Some((doc, editor)) = self.store.editing() else {
            return;
        };
        let timeline = &mut doc.book.timeline;
        let player = &mut self.studio.player;
        if !player.open {
            player.frame = timeline.start_frame;
        }
        let index = if let Action::Edit(index) = action {
            index
        } else {
            let Some(value) = property.get(&editor.params) else {
                return;
            };
            doc.book
                .history
                .record(history::Edit::Timeline(Box::new(timeline.clone())), editor);
            if let Action::Add(index) = action {
                let current = timeline.macro_value(index, player.frame);
                timeline.macros[index].add_target(property, value, current);
                index
            } else {
                let mut control = Macro::parameter(property);
                control.name = timeline::new_macro_name(timeline);
                control.record(&editor.params, player.frame);
                timeline.macros.push(control);
                timeline.macros.len() - 1
            }
        };
        player.edit_macro(index);
        self.request_preview();
    }
}

fn menu(
    ui: &mut Ui,
    live: &Params,
    timeline: &Timeline,
    pattern: patterns::Target,
    property: Property,
) -> Option<Action> {
    // Pattern properties address the reference pattern, never the other split or ink.
    if pattern != patterns::Target::default() && reference_only(property) {
        let reference = if pattern.highlights {
            live.split.labels()[0]
        } else {
            "Ink 1"
        };
        ui.weak(format!("Switch to {reference} to animate the pattern."));
        return None;
    }
    if let Some(index) = timeline
        .macros
        .iter()
        .position(|m| m.targets.iter().any(|t| t.property == property))
    {
        return ui
            .button("Edit macro…")
            .clicked()
            .then_some(Action::Edit(index));
    }
    if !timeline::supports_property(live, property)
        || !timeline::uses_property(live, timeline, property)
    {
        ui.weak("This setting is inactive.");
        return None;
    }
    if ui
        .button("Animate")
        .on_hover_text("Set the first key at the current value.")
        .clicked()
    {
        return Some(Action::Animate);
    }
    let mut action = None;
    ui.add_enabled_ui(!timeline.macros.is_empty(), |ui| {
        ui.menu_button("Add to macro…", |ui| {
            egui::ScrollArea::vertical()
                .max_height(260.)
                .show(ui, |ui| {
                    for (index, control) in timeline.macros.iter().enumerate() {
                        let name = timeline::macro_label(control, live, timeline);
                        if ui.button(name).clicked() {
                            action = Some(Action::Add(index));
                            ui.close();
                        }
                    }
                });
        });
    })
    .response
    .on_disabled_hover_text("Create a macro with Animate first.");
    action
}
