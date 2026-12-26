use super::*;
use halfgrain::engine::effects::{Control, Effect, EffectKind, Field};
use halfgrain::engine::print::{Print, STOCKS};
use halfgrain::params::{MAX_EFFECTS, Rgb};

enum Action {
    Move(usize, bool, usize),
    Remove(usize),
}

struct DragEffect(Option<u64>, u32);

fn grip(ui: &mut Ui, doc: Option<u64>, effect: &Effect) {
    let (rect, r) = ui.allocate_exact_size(vec2(14., 24.), Sense::click_and_drag());
    r.dnd_set_drag_payload(DragEffect(doc, effect.id));
    let colour = if r.dragged() || r.hovered() {
        ui.visuals().selection.bg_fill
    } else {
        ui.visuals().weak_text_color()
    };
    for x in [-2., 2.] {
        for y in [-4., 0., 4.] {
            ui.painter()
                .circle_filled(rect.center() + vec2(x, y), 1.1, colour);
        }
    }
    r.on_hover_cursor(egui::CursorIcon::Grab)
        .on_hover_text("Drag to reorder or move across dithering");
}

fn move_effect(effects: &mut Vec<Effect>, from: usize, before: bool, slot: usize) {
    let old_slot = effects[..from]
        .iter()
        .filter(|e| e.before == before)
        .count();
    if effects[from].before == before && slot == old_slot {
        return;
    }
    let mut e = effects.remove(from);
    e.before = before;
    let to = effects
        .iter()
        .enumerate()
        .filter(|(_, e)| e.before == before)
        .nth(slot)
        .map_or(effects.len(), |(i, _)| i);
    effects.insert(to, e);
}

fn remove_button(ui: &mut Ui, title: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.spacing().interact_size.x, 24.), Sense::click());
    let label = format!("Remove {title}");
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
    let centre = rect.center();
    design::hover(ui, &r, rect);
    let colour = if r.hovered() || r.has_focus() || r.is_pointer_button_down_on() {
        ui.style().interact(&r).fg_stroke.color
    } else {
        ui.visuals().weak_text_color()
    };
    for x in [-3.5, 3.5] {
        let d = vec2(x, 3.5);
        ui.painter()
            .line_segment([centre - d, centre + d], egui::Stroke::new(1.4, colour));
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
        .clicked()
}

fn header(ui: &mut Ui, id: egui::Id, title: &str, hint: &str, on: &mut bool) -> bool {
    let mut open = ui.data_mut(|d| *d.get_persisted_mut_or(id, true));
    let changed = ui
        .checkbox(on, "")
        .on_hover_text(format!("Enable or bypass {title}"))
        .changed();
    if changed && *on {
        open = true;
    }
    let width = ui.available_width() - ui.spacing().interact_size.x - ui.spacing().item_spacing.x;
    let (_, r) = ui.allocate_exact_size(vec2(width, 24.), Sense::click());
    if r.clicked() {
        if *on {
            open = !open;
        } else {
            *on = true;
            open = true;
        }
    }
    if r.clicked() || changed {
        ui.data_mut(|d| d.insert_persisted(id, open));
    }
    let show = *on && open;
    widgets::paint_heading(ui, &r, title, "", show, widgets::Heading::Subsection);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, true, show, title));
    r.on_hover_text(hint)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    show
}

fn advanced(ui: &mut Ui, modified: bool) -> bool {
    let detail = if modified { "Modified" } else { "" };
    disclosure_row(
        ui,
        ui.scope_id().with("advanced"),
        "Advanced",
        detail,
        None,
        false,
    )
}

fn ink_label(inks: &[Option<Rgb>], slot: usize) -> String {
    let Some(i) = slot.checked_sub(1) else {
        return "Auto".into();
    };
    let Some(&Some(c)) = inks.get(i) else {
        return format!("{slot}  Unavailable");
    };
    let shared = inks.iter().filter(|&&other| other == Some(c)).count() > 1;
    let suffix = if shared { " (shared)" } else { "" };
    format!("{slot}  {}{suffix}", halfgrain::params::hex(c))
}

fn ink_picker(ui: &mut Ui, e: &mut Effect, inks: &[Option<Rgb>]) {
    let selected = ink_label(inks, e.ink);
    menu(ui, "Ink", &selected, |ui| {
        ui.selectable_value(&mut e.ink, 0, "Auto");
        for (i, &c) in inks.iter().enumerate() {
            ui.add_enabled_ui(c.is_some(), |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(12., 12.), Sense::hover());
                    if let Some([r8, g8, b8]) = c {
                        ui.painter().rect_filled(r, design::CHIP, Color32::from_rgb(r8, g8, b8));
                    }
                    ui.selectable_value(&mut e.ink, i + 1, ink_label(inks, i + 1))
                        .on_disabled_hover_text("This slot is disabled, merged or outside the active ink pairs.");
                });
            });
        }
    }).on_hover_text("Ink separation moves all marks of the same printed colour. Unavailable slots keep their number until they can print again.");
}

fn effect_slider(ui: &mut Ui, value: &mut f64, c: &Control) {
    widgets::slider_with_help(
        ui,
        (c.label, c.suffix),
        Some(c.hint),
        value,
        c.min..=c.max,
        c.step(),
        c.default,
    );
}

fn controls(ui: &mut Ui, e: &mut Effect, inks: &[Option<Rgb>]) {
    let kind = e.kind;
    if kind == EffectKind::Separation && !inks.is_empty() {
        ink_picker(ui, e, inks);
    }
    let fields = e.kind.controls();
    let draw = |ui: &mut Ui, e: &mut Effect, detail: bool| {
        for (field, control) in Field::ALL.into_iter().zip(&fields) {
            if let Some(c) = control
                && kind.is_advanced(field) == detail
            {
                effect_slider(ui, e.get_mut(field), c);
            }
        }
    };
    draw(ui, e, false);
    if let Some(modified) = e.advanced_state(&fields)
        && advanced(ui, modified)
    {
        draw(ui, e, true);
        extra_controls(ui, e);
    }
}

fn extra_controls(ui: &mut Ui, e: &mut Effect) {
    use EffectKind::*;
    if e.kind.has_direction() {
        field(ui, "Direction", |ui| {
            segments(ui, &mut e.vertical, &[(false, "Rows"), (true, "Columns")])
        });
    }
    if matches!(e.kind, Slices | Split) {
        field(ui, "Shift", |ui| {
            segments(ui, &mut e.kind, &[(Slices, "All inks"), (Split, "Channel")])
        });
    }
    if e.kind.has_seed() {
        let mut seed = e.seed as usize;
        int_slider(ui, "Seed", &mut seed, 0..=9999, 1);
        e.seed = seed as u32;
    }
}

fn preview_eye(ui: &mut Ui, mode: &mut Preview) {
    let active = *mode == Preview::Adjusted;
    let (rect, r) = ui.allocate_exact_size(vec2(24., 24.), Sense::click());
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, active, "Preview before dithering")
    });
    design::hover(ui, &r, rect);
    let colour = if active {
        ui.visuals().selection.bg_fill
    } else if r.hovered() || r.has_focus() {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().weak_text_color()
    };
    let centre = rect.center();
    for dy in [-5., 5.] {
        let points = (-6..=6)
            .map(|i| {
                let x = i as f32 / 6.;
                centre + vec2(8. * x, dy * (1. - x * x))
            })
            .collect();
        ui.painter()
            .add(egui::Shape::line(points, egui::Stroke::new(1.3, colour)));
    }
    ui.painter().circle_filled(centre, 2.4, colour);
    if r.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if active {
            "Show the dithered result"
        } else {
            "Preview the image before dithering"
        })
        .clicked()
    {
        *mode = if active {
            Preview::Dithered
        } else {
            Preview::Adjusted
        };
    }
}

fn divider(ui: &mut Ui, algorithm: Algorithm) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::hover());
    let accent = ui.visuals().selection.bg_fill;
    let label = ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        format!("DITHERING  ·  {}", algorithm.label()),
        egui::FontId::proportional(design::SMALL),
        accent,
    );
    let line = egui::Stroke::new(1., accent.gamma_multiply(0.45));
    if label.width() + 24. < rect.width() {
        ui.painter()
            .hline(rect.left()..=label.left() - 9., rect.center().y, line);
        ui.painter()
            .hline(label.right() + 9.0..=rect.right(), rect.center().y, line);
    }
}

impl App {
    fn add_menu(&mut self, ui: &mut Ui, folds: egui::Id) {
        let finish_add = |ui: &mut Ui| {
            ui.data_mut(|d| d.insert_persisted(egui::Id::unique(("fold", "effects")), true));
            ui.close();
        };
        if !self.store.active.params.print.present() {
            if ui
                .button("Paper and ink")
                .on_hover_text("Simulate a printed surface after dithering")
                .clicked()
            {
                self.store.active.params.print.enabled = true;
                ui.data_mut(|d| d.insert_persisted(folds.with("paper"), true));
                finish_add(ui);
            }
            ui.separator();
        }
        ui.add_enabled_ui(self.store.active.params.effects.len() < MAX_EFFECTS, |ui| {
            use EffectKind::*;
            let distortion = &[Sort, Slices, Blocks];
            let groups: &[(&str, &[EffectKind])] = &[
                ("Light", &[Glow, Phosphor, Crt, Chromatic]),
                ("Ink", &[Erosion, Separation]),
                ("Distortion", distortion),
            ];
            let mut choices = |ui: &mut Ui, kinds: &[EffectKind], before: bool| {
                for &kind in kinds {
                    if ui.button(kind.label()).on_hover_text(kind.hint()).clicked() {
                        let mut e = Effect::new(kind);
                        e.id = self.store.next_effect_id();
                        e.before = before;
                        ui.data_mut(|d| d.insert_persisted(folds.with((e.id, e.kind)), true));
                        self.store.active.params.effects.push(e);
                        finish_add(ui);
                    }
                }
            };
            for &(title, kinds) in groups {
                ui.weak(title);
                choices(ui, kinds, false);
            }
            ui.separator();
            ui.menu_button("Before dithering", |ui| choices(ui, distortion, true));
        })
        .response
        .on_disabled_hover_text(format!("Maximum of {MAX_EFFECTS} effects"));
        let params = &mut self.store.active.params;
        if !params.effects.is_empty() || params.print.present() {
            ui.separator();
            if ui.button("Clear all effects").clicked() {
                params.effects.clear();
                params.print = Default::default();
                ui.close();
            }
        }
    }

    pub(super) fn effect_controls(&mut self, ui: &mut Ui, detail: &str) {
        let doc = self.doc().map(|d| d.id);
        let project = self.doc().and_then(|d| {
            d.book
                .path
                .as_deref()
                .or_else(|| d.book.timeline.clip.as_ref().map(|c| c.path.as_path()))
        });
        let folds = egui::Id::unique(("effect expansion", project));
        let header = ui.horizontal(|ui| {
            ui.set_height(30.);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let plus = egui::Button::new(egui::RichText::new("+").heading())
                    .min_size(vec2(24., 24.))
                    .frame_when_inactive(false);
                egui::containers::menu::MenuButton::from_button(plus)
                    .ui(ui, |ui| {
                        ui.spacing_mut().button_padding.y = 4.;
                        self.add_menu(ui, folds);
                    })
                    .0
                    .on_hover_text("Add effect");
                preview_eye(ui, &mut self.workspace.mode);
                ui.add_space(INSET as f32);
                disclosure(ui, "effects", "Effects", detail, Some(
                    "Effects run in order before or after dithering. SVG and ink layers stay clean.",
                ))
            }).inner
        });
        if !header.inner {
            return;
        }
        let mut action = None;
        let sampled = (self.studio.player.previewing()
            && self.doc().is_some_and(|d| {
                !d.book.timeline.palette.keys.is_empty() && !d.book.timeline.has_variations()
            }))
        .then(|| self.frame_params());
        let p = sampled.as_ref().unwrap_or(&self.store.active.params);
        let inks = halfgrain::engine::effects::separation_slots(
            p,
            p.palette.as_deref().or(self.extracted.as_deref()),
        );
        let has_before = self.store.active.params.effects.iter().any(|e| e.before);
        let stages = [true, false].map(|before| {
            if !before && has_before {
                divider(ui, self.store.active.params.algorithm);
            }
            let top = if before {
                header.response.rect.top()
            } else {
                ui.next_widget_position().y
            };
            if !before && self.store.active.params.print.present() {
                ui.push_id(("print", doc), |ui| {
                    self.print_controls(ui, folds.with("paper"))
                });
            }
            let effects = &mut self.store.active.params.effects;
            let mut rows = Vec::new();
            for (i, e) in effects
                .iter_mut()
                .enumerate()
                .filter(|(_, e)| e.before == before)
            {
                let group = if e.kind == EffectKind::Split {
                    EffectKind::Slices
                } else {
                    e.kind
                };
                let row = ui.push_id(("effect", doc, e.id, group), |ui| {
                    effect_row(ui, doc, folds.with((e.id, e.kind)), e, &inks)
                });
                if row.inner {
                    action = Some(Action::Remove(i));
                }
                rows.push((i, row.response.rect));
            }
            EffectStage {
                before,
                top,
                bottom: ui.next_widget_position().y,
                rows,
            }
        });
        let action = drop_action(ui, doc, &self.store.active.params.effects, &stages).or(action);
        let effects = &mut self.store.active.params.effects;
        match action {
            Some(Action::Move(i, before, slot)) => move_effect(effects, i, before, slot),
            Some(Action::Remove(i)) => {
                effects.remove(i);
            }
            None => {}
        }
    }

    fn print_controls(&mut self, ui: &mut Ui, id: egui::Id) {
        let p = &mut self.store.active.params.print;
        let open = ui
            .horizontal(|ui| {
                let open = header(
                    ui,
                    id,
                    "Paper and ink",
                    "Simulate paper and ink immediately after dithering, before finishing effects.",
                    &mut p.enabled,
                );
                p.bypassed = !p.enabled;
                if remove_button(ui, "Paper and ink") {
                    *p = Default::default();
                }
                open
            })
            .inner;
        if open && p.enabled {
            parameter_frame(ui).show(ui, |ui| self.print_parameters(ui));
        }
    }

    fn print_parameters(&mut self, ui: &mut Ui) {
        let p = &mut self.store.active.params.print;
        paper_controls(ui, p);
        slider(ui, "Ink density", &mut p.density, 0.0..=200., 1., 100.);
        slider(ui, "Dot gain", &mut p.gain, 0.0..=100., 1., 0.);
        slider(ui, "Softness", &mut p.softness, 0.0..=100., 1., 0.);
        let cmyk = self.store.active.params.mode == Mode::Cmyk;
        if cmyk && disclosure(ui, "registration", "Registration", "CMYK", None) {
            registration_controls(ui, p, self.store.active.params.knockout);
        }
        wear_controls(ui, p);
        if needs_seed(p, cmyk && !self.store.active.params.knockout) {
            int_slider(ui, "Seed", &mut p.seed, 0..=99999, 1);
        }
    }
}

fn paper_controls(ui: &mut Ui, p: &mut Print) {
    let stock = STOCKS
        .iter()
        .find(|s| (s.1, s.2, s.3) == (p.paper, p.grain, p.fibre))
        .map_or("Custom", |s| s.0);
    ui.horizontal(|ui| {
        widgets::tonal_swatch(ui, "Paper", &mut p.paper)
            .on_hover_text("Choose a paper colour or stock.");
        egui::ComboBox::from_id_salt("stock")
            .selected_text(stock)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for (label, rgb, grain, fibre) in STOCKS {
                    if ui.selectable_label(label == stock, label).clicked() {
                        p.paper = rgb;
                        p.grain = grain;
                        p.fibre = fibre;
                    }
                }
            });
    });
    slider(ui, "Paper grain", &mut p.grain, 0.0..=100., 1., 0.);
    if p.grain > 0. {
        slider(ui, "Fibre scale", &mut p.fibre, 0.25..=12., 0.25, 1.);
    }
}

fn registration_controls(ui: &mut Ui, p: &mut Print, knockout: bool) {
    if knockout {
        ui.weak("Turn off Transparent background to shift the inks.");
    } else {
        let id = egui::Id::unique("registration plate");
        let mut plate = ui.data_mut(|d| d.get_temp::<usize>(id).unwrap_or(0));
        segments(ui, &mut plate, &[(0, "C"), (1, "M"), (2, "Y"), (3, "K")]);
        ui.data_mut(|d| d.insert_temp(id, plate));
        ui.push_id(plate, |ui| {
            let [x, y, angle] = &mut p.plates[plate];
            slider(ui, "X offset", x, -60.0..=60., 0.5, 0.);
            slider(ui, "Y offset", y, -60.0..=60., 0.5, 0.);
            slider(ui, "Rotation", angle, -10.0..=10., 0.1, 0.);
        });
        slider(ui, "Drift", &mut p.drift, 0.0..=100., 1., 0.);
    }
}

fn wear_controls(ui: &mut Ui, p: &mut Print) {
    if disclosure(ui, "wear", "Wear", "", None) {
        slider(ui, "Pressure", &mut p.pressure, 0.0..=100., 1., 0.);
        slider(ui, "Dropout", &mut p.dropout, 0.0..=100., 1., 0.);
        slider(ui, "Streaks", &mut p.streaks, 0.0..=100., 1., 0.);
    }
}

fn needs_seed(p: &Print, registration: bool) -> bool {
    [p.grain, p.pressure, p.dropout, p.streaks]
        .into_iter()
        .any(|v| v > 0.)
        || (registration && p.drift > 0.)
}

struct EffectStage {
    before: bool,
    top: f32,
    bottom: f32,
    rows: Vec<(usize, Rect)>,
}

impl EffectStage {
    fn insertion(&self, from: usize, y: f32) -> Option<(usize, f32)> {
        if y < self.top - 5. || (self.before && y > self.bottom + 5.) {
            return None;
        }
        let mut slot = 0;
        for &(i, rect) in &self.rows {
            if i == from {
                continue;
            }
            if y <= rect.center().y {
                return Some((slot, rect.top() - 2.));
            }
            slot += 1;
        }
        Some((slot, self.bottom))
    }
}

fn effect_row(
    ui: &mut Ui,
    doc: Option<u64>,
    fold: egui::Id,
    e: &mut Effect,
    inks: &[Option<Rgb>],
) -> bool {
    let mut remove = false;
    let open = ui
        .horizontal(|ui| {
            grip(ui, doc, e);
            let open = header(ui, fold, e.kind.label(), e.kind.hint(), &mut e.on);
            if remove_button(ui, e.kind.label()) {
                remove = true;
            }
            open
        })
        .inner;
    if open {
        parameter_frame(ui).show(ui, |ui| controls(ui, e, inks));
    }

    remove
}

fn drag_label(ui: &mut Ui, pos: Pos2, label: &str) {
    let pen = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        ui.scope_id().with("moving effect"),
    ));
    let text = pen.layout_no_wrap(
        label.to_owned(),
        egui::FontId::proportional(design::BODY),
        ui.visuals().selection.stroke.color,
    );
    let at = pos + vec2(14., 12.);
    pen.rect_filled(
        Rect::from_min_size(at, text.size()).expand2(vec2(6., 3.)),
        design::CONTROL,
        ui.visuals().selection.bg_fill,
    );
    pen.galley(at, text, ui.visuals().selection.stroke.color);
    let clip = ui.clip_rect();
    if pos.y < clip.top() + 24. || pos.y > clip.bottom() - 24. {
        ui.scroll_with_delta(vec2(0., if pos.y < clip.center().y { 10. } else { -10. }));
        ui.ctx().request_repaint();
    }
}

fn drop_action(
    ui: &mut Ui,
    doc: Option<u64>,
    effects: &[Effect],
    stages: &[EffectStage],
) -> Option<Action> {
    let payload = egui::DragAndDrop::payload::<DragEffect>(ui.ctx())?;
    if payload.0 != doc {
        return None;
    }
    let from = effects.iter().position(|e| e.id == payload.1)?;
    let pos = ui.input(|i| i.pointer.interact_pos())?;
    if !ui.clip_rect().contains(pos) || !ui.max_rect().x_range().contains(pos.x) {
        return None;
    }
    let kind = effects[from].kind;
    let label = if !kind.after_only() && stages[0].rows.is_empty() {
        if pos.y <= stages[0].bottom + 5. {
            "Before dithering"
        } else {
            "↑ Drag to the top to apply before dithering"
        }
    } else {
        kind.label()
    };
    drag_label(ui, pos, label);
    for stage in stages {
        if stage.before && effects[from].kind.after_only() {
            continue;
        }
        let Some((slot, y)) = stage.insertion(from, pos.y) else {
            continue;
        };
        let accent = ui.visuals().selection.bg_fill;
        let range = ui.max_rect().x_range();
        ui.painter().hline(range, y, egui::Stroke::new(2., accent));
        ui.painter().circle_filled(pos2(range.min, y), 3., accent);
        if ui.input(|i| i.pointer.primary_released()) {
            egui::DragAndDrop::take_payload::<DragEffect>(ui.ctx());
            return Some(Action::Move(from, stage.before, slot));
        }
        break;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separation_labels_keep_slot_numbers_and_identify_shared_colours() {
        let inks = [Some([10; 3]), None, Some([10; 3]), Some([30; 3])];
        assert_eq!(ink_label(&inks, 0), "Auto");
        assert_eq!(ink_label(&inks, 2), "2  Unavailable");
        assert_eq!(ink_label(&inks, 5), "5  Unavailable");
        assert!(ink_label(&inks, 3).starts_with("3  "));
        assert!(ink_label(&inks, 3).ends_with("(shared)"));
        assert!(!ink_label(&inks, 4).ends_with("(shared)"));
    }

    #[test]
    fn insertion_ignores_the_dragged_row_and_respects_stage_edges() {
        let stage = EffectStage {
            before: true,
            top: 10.,
            bottom: 100.,
            rows: (0..3)
                .map(|i| {
                    (
                        i,
                        Rect::from_min_size(pos2(0., 20. + i as f32 * 20.), vec2(100., 20.)),
                    )
                })
                .collect(),
        };
        assert_eq!(stage.insertion(1, 4.), None);
        assert_eq!(stage.insertion(1, 30.), Some((0, 18.)));
        assert_eq!(stage.insertion(1, 50.), Some((1, 58.)));
        assert_eq!(stage.insertion(1, 70.), Some((1, 58.)));
        assert_eq!(stage.insertion(1, 71.), Some((2, 100.)));
        assert_eq!(stage.insertion(1, 106.), None);
        let empty = EffectStage {
            before: false,
            rows: vec![],
            ..stage
        };
        assert_eq!(empty.insertion(1, 106.), Some((0, 100.)));
    }
}
