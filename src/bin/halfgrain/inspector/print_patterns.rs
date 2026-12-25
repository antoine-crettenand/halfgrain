use super::*;
use halfgrain::params::{Rgb, SplitKind, SpotInk};

const PLATES: [&str; 4] = ["Ink 1", "Ink 2", "Ink 3", "Ink 4"];

impl App {
    fn split_control(&mut self, ui: &mut Ui) {
        let split = &mut self.store.active.params.split;
        let mut choice = split.enabled.then_some(split.kind);
        field(ui, "Split by", |ui| {
            ui.spacing_mut().button_padding.x = design::BUTTON_GAP;
            segments(
                ui,
                &mut choice,
                &[
                    (None, "Off"),
                    (Some(SplitKind::Tone), "Tone"),
                    (Some(SplitKind::Detail), "Detail"),
                ],
            );
        })
        .on_hover_text("Use two patterns based on brightness (Tone) or local contrast (Detail).");
        if let Some(kind) = choice {
            split.kind = kind;
        }
        if split.enabled != choice.is_some() {
            split.enabled = choice.is_some();
            if split.enabled {
                self.sync_pattern_locks();
            }
            self.sync_pattern_colours();
            self.patterns.target.highlights = false;
        }
    }

    pub(super) fn pattern_targets(&mut self, ui: &mut Ui) {
        if self.store.active.params.mode != Mode::Overprint {
            self.split_control(ui);
        }
        let previous = self.pattern_target();
        let mut target = previous;
        let p = &mut self.store.active.params;
        if p.mode == Mode::Overprint {
            if let Some(plate) = plate_selector(ui, &p.overprint.inks, target.plate) {
                target.plate = plate;
                self.patterns.colour_plate = plate;
                if self.patterns.solo.is_some() {
                    self.patterns.solo = Some(plate);
                }
            }
        } else if p.split_enabled() {
            target.highlights = split_selector(ui, p, target.highlights);
            let (label, help, value) = match p.split.kind {
                SplitKind::Tone => (
                    "Split point",
                    "Use the shadows pattern below this brightness and highlights above it.",
                    &mut p.split.point,
                ),
                SplitKind::Detail => (
                    "Sensitivity",
                    "Raise sensitivity to include finer texture in Detailed. Lower it to keep more of the Smooth pattern.",
                    &mut p.split.sensitivity,
                ),
            };
            widgets::slider_with_help(ui, (label, "%"), Some(help), value, 0.0..=100., 1., 50.);
        }
        self.patterns.target = target;
        if previous != target {
            self.workspace.tab = workspace::Tab::Patterns;
        }
    }
}

fn chip([r, g, b]: Rgb) -> egui::Atom<'static> {
    egui::Atom::paint([12., 12.], move |ui, args| {
        ui.painter()
            .rect_filled(args.rect, design::CHIP, Color32::from_rgb(r, g, b));
        ui.painter().rect_stroke(
            args.rect,
            design::CHIP,
            ui.visuals().widgets.noninteractive.bg_stroke,
            StrokeKind::Inside,
        );
    })
}

// Recalculate from the remaining space so fractional thirds don't widen the panel.
fn ink_size(ui: &Ui, remaining: usize, reserve: f32) -> Vec2 {
    let gaps = ui.spacing().item_spacing.x * (remaining - 1) as f32;
    vec2(
        (ui.available_width() - reserve - gaps) / remaining as f32,
        24.,
    )
}

fn plate_selector(ui: &mut Ui, inks: &[SpotInk], plate: usize) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = design::SEGMENT_GAP;
        ui.spacing_mut().button_padding.x = design::BUTTON_GAP;
        for (i, ink) in inks.iter().enumerate() {
            let size = ink_size(ui, inks.len() - i, 0.);
            let label = (chip(ink.colour), PLATES[i]);
            if ui
                .add_sized(size, widgets::segment(plate == i, label))
                .clicked()
            {
                clicked = Some(i);
            }
        }
    });
    clicked
}

fn split_selector(ui: &mut Ui, p: &Params, mut second: bool) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = design::SEGMENT_GAP;
        let size = vec2((ui.available_width() - design::SEGMENT_GAP) / 2., 40.);
        for (is_second, label) in [false, true].into_iter().zip(p.split.labels()) {
            let a = p.algorithm_for(0, is_second);
            let selected = second == is_second;
            let (rect, r) = ui.allocate_exact_size(size, Sense::click());
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
            if selected {
                let (fill, edge) = design::selected_segment(ui.visuals());
                ui.painter()
                    .rect(rect, design::CONTROL, fill, edge, StrokeKind::Inside);
                design::focus(ui, &r, rect);
            } else {
                design::hover(ui, &r, rect);
            }
            let pen = ui.painter().with_clip_rect(rect.shrink(2.));
            let colour = if selected {
                ui.visuals().selection.bg_fill
            } else {
                ui.visuals().weak_text_color()
            };
            pen.text(
                rect.center() - vec2(0., 8.),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(design::SMALL),
                colour,
            );
            pen.text(
                rect.center() + vec2(0., 8.),
                egui::Align2::CENTER_CENTER,
                catalogue::tile_for(a).title,
                egui::FontId::proportional(design::BODY),
                ui.visuals().text_color(),
            );
            if r.on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(a.label())
                .clicked()
            {
                second = is_second;
            }
        }
    });
    second
}

impl App {
    pub(super) fn ink_controls(&mut self, ui: &mut Ui) {
        let mut solo = self.patterns.solo.is_some();
        let p = &mut self.store.active.params;
        let mut plate = self.patterns.colour_plate.min(p.overprint.inks.len() - 1);
        let add = ink_swatches(ui, &mut p.overprint.inks, &mut plate);
        widgets::slider_with_help(
            ui,
            ("Coverage", "%"),
            Some(
                "Fill unprinted areas with ink. 0% leaves the print unchanged. 100% covers all exposed paper.",
            ),
            &mut p.overprint.coverage,
            0.0..=100.,
            1.,
            0.,
        );
        let mut locked = p.overprint.locked();
        let mut remove = false;
        if disclosure(
            ui,
            "overprint advanced",
            "Advanced",
            if locked { "Locked" } else { "" },
            Some("Ink separations, levels, opacity and registration"),
        ) {
            if ui
                .checkbox(&mut locked, "Lock separations")
                .on_hover_text("Change ink colours without moving the marks on any plate.")
                .changed()
            {
                p.overprint.set_locked(locked);
            }
            let inks = &mut p.overprint.inks;
            plate = plate_selector(ui, inks, plate).unwrap_or(plate);
            remove = ui
                .push_id(plate, |ui| plate_controls(ui, inks, plate, &mut solo))
                .inner;
        }
        if add && p.add_ink() {
            plate = p.overprint.inks.len() - 1;
            self.patterns.target.plate = plate;
            self.sync_pattern_locks();
        } else if remove && p.remove_ink(plate) {
            let last = p.overprint.inks.len() - 1;
            let target = &mut self.patterns.target.plate;
            if *target > plate || *target > last {
                *target -= 1;
            }
            plate = plate.min(last);
            solo = false;
            self.sync_pattern_colours();
        }
        if solo && self.patterns.solo.is_none() {
            if matches!(self.workspace.mode, Preview::Original | Preview::Adjusted) {
                self.workspace.mode = Preview::Dithered;
            }
            if self.previewing_variations() {
                self.studio.player.edit_live();
            }
        }
        self.patterns.colour_plate = plate;
        self.patterns.solo = solo.then_some(plate);
    }
}

fn ink_swatches(ui: &mut Ui, inks: &mut [SpotInk], plate: &mut usize) -> bool {
    let mut add = false;
    let mut open = None;
    let row = field(ui, "Inks", |ui| {
        let count = inks.len();
        let more = count < PLATES.len();
        let reserve = if more { 24. + design::BUTTON_GAP } else { 0. };
        ui.spacing_mut().item_spacing.x = design::BUTTON_GAP;
        for (i, ink) in inks.iter().enumerate() {
            ui.spacing_mut().interact_size = ink_size(ui, count - i, reserve);
            if picker::swatch(ui, ink.colour)
                .on_hover_text(format!("{} · #{}", PLATES[i], hex(ink.colour)))
                .clicked()
            {
                open = Some(if *plate == i {
                    egui::SetOpenCommand::Toggle
                } else {
                    egui::SetOpenCommand::Bool(true)
                });
                *plate = i;
            }
        }
        if more {
            ui.spacing_mut().interact_size = vec2(24., 24.);
            add = ui
                .add_sized([24., 24.], egui::Button::new("+"))
                .on_hover_text("Add ink")
                .clicked();
        }
    });
    // Reuse the popup across inks so egui doesn't hide it for a sizing pass.
    let popup = egui::Popup::from_response(&row)
        .anchor(row.rect)
        .align(egui::emath::RectAlign::BOTTOM_END)
        .open_memory(open);
    picker::popup(popup, *plate, &mut inks[*plate].colour, None);
    add
}

fn plate_controls(ui: &mut Ui, inks: &mut [SpotInk], plate: usize, solo: &mut bool) -> bool {
    let can_remove = inks.len() > 2;
    let ink = &mut inks[plate];
    let mut remove = false;
    ui.horizontal(|ui| {
        ui.checkbox(solo, "Solo")
            .on_hover_text("Preview just this ink in its own colour. Exports keep every ink.");
        ui.checkbox(&mut ink.invert, "Invert")
            .on_hover_text("Reverse light and dark on this plate after applying levels.");
        if can_remove {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                remove = ui
                    .add(egui::Button::new("Remove ink").frame_when_inactive(false))
                    .on_hover_text(format!("Remove {} and its pattern", PLATES[plate]))
                    .clicked();
            });
        }
    });
    [ink.black, ink.mid, ink.white] = ramp(
        ui,
        "Levels",
        ["Black point", "Midtone", "White point"],
        [ink.black, ink.mid, ink.white],
        [0., 128., 255.],
    );
    for (name, unit, value, range, default) in [
        ("Opacity", "%", &mut ink.opacity, 0.0..=100., 100.),
        ("X offset", "px", &mut ink.x, -60.0..=60., 0.),
        ("Y offset", "px", &mut ink.y, -60.0..=60., 0.),
        ("Rotation", "°", &mut ink.angle, -60.0..=60., 0.),
    ] {
        widgets::slider_with_help(ui, (name, unit), None, value, range, 0.1, default);
    }
    remove
}
