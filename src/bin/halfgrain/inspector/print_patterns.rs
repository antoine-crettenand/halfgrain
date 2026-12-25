use super::*;
use halfgrain::params::{Rgb, SpotInk};

const PLATES: [&str; 2] = ["Ink 1", "Ink 2"];

impl App {
    pub(super) fn split_button(&mut self, ui: &mut Ui) {
        let split = &mut self.store.active.params.split;
        let text = egui::RichText::new("Split by tone").small();
        if ui
            .add(widgets::segment(split.enabled, text))
            .on_hover_text("Choose separate patterns for shadows and highlights.")
            .clicked()
        {
            split.enabled = !split.enabled;
            if split.enabled {
                self.sync_pattern_locks();
            }
            self.sync_pattern_colours();
            self.patterns.target.highlights = false;
        }
    }

    pub(super) fn pattern_targets(&mut self, ui: &mut Ui) {
        let previous = self.pattern_target();
        let mut target = previous;
        let p = &mut self.store.active.params;
        if p.mode == Mode::Overprint {
            target.plate = plate_selector(ui, &p.overprint.inks, target.plate);
        } else if p.split_enabled() {
            target.highlights = tone_selector(ui, p, target.highlights);
            widgets::slider_with_help(
                ui,
                ("Split point", "%"),
                Some("Use the shadows pattern below this brightness and highlights above it."),
                &mut p.split.point,
                0.0..=100.,
                1.,
                50.,
            );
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

fn plate_selector(ui: &mut Ui, inks: &[SpotInk; 2], mut plate: usize) -> usize {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = design::SEGMENT_GAP;
        let size = vec2((ui.available_width() - design::SEGMENT_GAP) / 2., 24.);
        for (i, ink) in inks.iter().enumerate() {
            let label = (chip(ink.colour), PLATES[i]);
            if ui
                .add_sized(size, widgets::segment(plate == i, label))
                .clicked()
            {
                plate = i;
            }
        }
    });
    plate
}

fn tone_selector(ui: &mut Ui, p: &Params, mut highlights: bool) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = design::SEGMENT_GAP;
        let size = vec2((ui.available_width() - design::SEGMENT_GAP) / 2., 40.);
        for (light, label) in [(false, "Shadows"), (true, "Highlights")] {
            let a = p.algorithm_for(0, light);
            let selected = highlights == light;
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
                highlights = light;
            }
        }
    });
    highlights
}

pub(super) fn ink_controls(ui: &mut Ui, p: &mut Params) {
    let inks = &mut p.overprint.inks;
    let id = ui.scope_id().with("registration ink");
    let mut plate = ui.data_mut(|d| d.get_temp::<usize>(id).unwrap_or(0));
    field(ui, "Inks", |ui| {
        ui.spacing_mut().interact_size = vec2(
            (ui.available_width() - ui.spacing().item_spacing.x) / 2.,
            24.,
        );
        for (i, ink) in inks.iter_mut().enumerate() {
            if picker::button(ui, &mut ink.colour)
                .on_hover_text(format!("{} · #{}", PLATES[i], hex(ink.colour)))
                .clicked()
            {
                plate = i;
            }
        }
    });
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
    if disclosure(
        ui,
        "overprint advanced",
        "Advanced",
        "",
        Some("Opacity and registration for each ink"),
    ) {
        plate = plate_selector(ui, inks, plate);
        let ink = &mut inks[plate];
        ui.push_id(plate, |ui| {
            for (name, unit, value, range, default) in [
                ("Opacity", "%", &mut ink.opacity, 0.0..=100., 100.),
                ("X offset", "px", &mut ink.x, -60.0..=60., 0.),
                ("Y offset", "px", &mut ink.y, -60.0..=60., 0.),
                ("Rotation", "°", &mut ink.angle, -60.0..=60., 0.),
            ] {
                widgets::slider_with_help(ui, (name, unit), None, value, range, 0.1, default);
            }
        });
    }
    ui.data_mut(|d| d.insert_temp(id, plate));
}
