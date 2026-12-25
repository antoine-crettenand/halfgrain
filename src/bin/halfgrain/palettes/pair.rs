use super::*;
use halfgrain::engine::indexed_pair;

pub(super) fn negative(p: &Params) -> bool {
    p.shape.glyph_negative >= 0.5
        && p.algorithm
            .controls(false)
            .any(|c| c.id == "glyph_negative")
}

pub(super) fn split_rows(ui: &mut Ui, p: &mut Params, extracted: Option<&[Swatch]>) {
    let palette = p.palette.as_deref().or(extracted).unwrap_or_default();
    for (side, tone) in ["Shadows", "Highlights"].into_iter().enumerate() {
        let highlights = side == 1;
        if !p.algorithm_for(0, highlights).two_colour() {
            continue;
        }
        let reverse = if highlights {
            negative(&p.pattern_for(0, true))
        } else {
            negative(p)
        };
        ui.push_id(("split ink pair", tone), |ui| {
            ui.spacing_mut().interact_size.y = design::CONTROL_HEIGHT;
            ui.horizontal(|ui| {
                // Leave room for both chips and labels at the narrowest inspector width.
                let controls = 2. * (66. + design::BUTTON_GAP) + design::CONTROL_HEIGHT;
                let label = ui.available_width() - controls - ui.spacing().item_spacing.x;
                widgets::row_label(ui, tone, label.clamp(72., widgets::LABEL));
                row(ui, palette, &mut p.split.colours[side].ink_pair, reverse);
            });
        });
    }
}

fn chip([r, g, b]: Rgb) -> egui::Atom<'static> {
    egui::Atom::paint([14., 14.], move |ui, args| {
        ui.painter().rect(
            args.rect,
            design::CHIP,
            Color32::from_rgb(r, g, b),
            ui.visuals().window_stroke,
            StrokeKind::Inside,
        );
    })
}

fn swap_button(ui: &mut Ui, enabled: bool) -> bool {
    let size = Vec2::splat(design::CONTROL_HEIGHT);
    let icon = egui::Atom::paint([14., 14.], |ui, args| {
        let stroke = Stroke::new(1.25, args.fallback_text_color);
        for sign in [-1., 1.] {
            let at = |x, y| args.rect.center() + vec2(x, y) * sign;
            ui.painter().add(egui::Shape::line(
                vec![at(-6., -2.5), at(6., -2.5), at(3., -5.5)],
                stroke,
            ));
        }
    });
    let button = egui::Button::new(icon)
        .min_size(size)
        .frame_when_inactive(false);
    let r = ui.add_enabled(enabled, button);
    let label = "Swap ink and paper";
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, r.enabled(), label));
    r.on_hover_text(label).clicked()
}

fn choices(
    ui: &mut Ui,
    palette: &[Swatch],
    pair: [usize; 2],
    role: usize,
    assigned: &mut Option<[usize; 2]>,
) {
    if ui
        .selectable_label(*assigned != Some(pair), "Auto")
        .on_hover_text("Choose both colours automatically")
        .clicked()
    {
        *assigned = None;
        ui.close();
    }
    ui.separator();
    egui::ScrollArea::vertical()
        .max_height(216.)
        .show(ui, |ui| {
            for (i, swatch) in palette.iter().enumerate() {
                if swatch.off || swatch.merged.is_some() {
                    continue;
                }
                let text = format!("#{}", hex(swatch.print).to_uppercase());
                let item = egui::Button::selectable(i == pair[role], (chip(swatch.print), text));
                if ui.add(item).clicked() {
                    let mut next = pair;
                    if i == pair[1 - role] {
                        next.swap(0, 1);
                    } else {
                        next[role] = i;
                    }
                    *assigned = (next[0] != next[1]).then_some(next);
                    ui.close();
                }
            }
        });
}

pub(super) fn row(
    ui: &mut Ui,
    palette: &[Swatch],
    assigned: &mut Option<[usize; 2]>,
    negative: bool,
) {
    let Some(pair) = indexed_pair(palette, *assigned) else {
        ui.allocate_space(vec2(ui.available_width(), design::CONTROL_HEIGHT));
        return;
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = design::BUTTON_GAP;
        ui.spacing_mut().button_padding.x = design::BUTTON_GAP;
        let width = (ui.available_width() - design::CONTROL_HEIGHT - 2. * design::BUTTON_GAP) / 2.;
        let size = vec2(width, design::CONTROL_HEIGHT);
        for (i, label) in ["Ink", "Paper"].into_iter().enumerate() {
            if i == 1 && swap_button(ui, pair[0] != pair[1]) {
                *assigned = Some([pair[1], pair[0]]);
            }
            let role = if negative { 1 - i } else { i };
            let colour = palette[pair[role]].print;
            let button = ui.add_sized(size, egui::Button::new((chip(colour), label)));
            egui::Popup::menu(&button).width(120.).show(|ui| {
                choices(ui, palette, pair, role, assigned);
            });
            button.on_hover_text(format!("{label} · #{}", hex(colour).to_uppercase()));
        }
    });
}
