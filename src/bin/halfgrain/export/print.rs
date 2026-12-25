use super::*;
use files::PrintOptions;

pub(super) fn controls(
    ui: &mut Ui,
    document: u64,
    source: &Source,
    p: &Params,
    options: &mut PrintOptions,
) -> Option<(Output, String)> {
    let size = layout(source, p, p.output).map_or(source.size(), |plan| plan.size);
    let output = paper_size(ui, document, size, &mut options.dpi);
    row(ui, "Plates", |ui| {
        segments(
            ui,
            &mut options.unscreened,
            &[(false, "Screened"), (true, "Unscreened")],
        );
    });
    ui.weak(if options.unscreened {
        "Greyscale PNGs for screening at the printer."
    } else {
        "Greyscale PNGs with Halfgrain’s patterns."
    });

    let advanced = inspector::disclosure(
        ui,
        "print export",
        "Advanced",
        if options.proof {
            "Colour proof on"
        } else {
            "Ink names and proof"
        },
        None,
    );
    for (i, name) in options.names.iter_mut().enumerate() {
        let Some(ink) = p.overprint.inks.get(i) else {
            name.clear();
            continue;
        };
        let key = egui::Id::unique(("print ink", document, i, ink.colour));
        *name = ui.data_mut(|d| d.get_temp(key).unwrap_or_default());
        if advanced {
            row(ui, &format!("Ink {}", i + 1), |ui| {
                let [r, g, b] = ink.colour;
                let (chip, _) = ui.allocate_exact_size(vec2(16., 16.), Sense::hover());
                ui.painter().rect(
                    chip,
                    design::CHIP,
                    Color32::from_rgb(r, g, b),
                    ui.visuals().widgets.noninteractive.bg_stroke,
                    StrokeKind::Inside,
                );
                let width = ui.available_width();
                let field = egui::TextEdit::singleline(name)
                    .id_salt(key)
                    .hint_text(hex(ink.colour))
                    .char_limit(48)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(width);
                if ui
                    .add_sized([width, design::CONTROL_HEIGHT], field)
                    .on_hover_text("Name this ink in its filename. Leave blank for the hex colour.")
                    .changed()
                {
                    ui.data_mut(|d| d.insert_temp(key, name.clone()));
                }
            });
        }
    }
    if advanced {
        row(ui, "", |ui| {
            ui.checkbox(&mut options.proof, "Include colour proof")
                .on_hover_text(
                    "Combine the plates on white without paper texture or finishing effects.",
                );
        });
    }
    match options.validate().and_then(|_| layout(source, p, output)) {
        Ok(plan) => {
            let (w, h) = plan.size;
            let files = p.overprint.inks.len() + usize::from(options.proof);
            Some((output, format!("{w} × {h} px · {files} PNGs")))
        }
        Err(error) => {
            ui.colored_label(ui.visuals().error_fg_color, error.to_string());
            None
        }
    }
}

fn paper_size(ui: &mut Ui, document: u64, size: (usize, usize), dpi: &mut u16) -> Output {
    // Hold physical dimensions steady across DPI changes without touching the picture's pixel export.
    let key = egui::Id::unique(("print size", document, size));
    let aspect = size.0 as f64 / size.1 as f64;
    *dpi = (*dpi).max(1);
    let mut width = ui
        .data_mut(|d| d.get_temp::<f64>(key))
        .unwrap_or_else(|| size.0 as f64 * 25.4 / f64::from(*dpi));
    row(ui, "Size", |ui| {
        let length = |ui: &mut Ui, n: &mut f64| {
            widgets::number(
                ui,
                egui::DragValue::new(n)
                    .speed(0.1)
                    .max_decimals(2)
                    .range(0.001..=f64::MAX),
                Some([72., 24.]),
            )
        };
        length(ui, &mut width).on_hover_text("Width in millimetres. Keeps the image proportions.");
        ui.weak("×");
        let mut height = width / aspect;
        if length(ui, &mut height)
            .on_hover_text("Height in millimetres. Keeps the image proportions.")
            .changed()
        {
            width = height * aspect;
        }
        ui.weak("mm");
        ui.add_space(design::GAP);
        widgets::number(
            ui,
            egui::DragValue::new(dpi).range(1..=u16::MAX),
            Some([56., 24.]),
        )
        .on_hover_text("Changing DPI keeps the physical dimensions.");
        ui.weak("dpi");
    });
    ui.data_mut(|d| d.insert_temp(key, width));
    let pixels = |mm: f64| (mm * f64::from(*dpi) / 25.4).round().max(1.) as usize;
    Output::Custom {
        width: pixels(width),
        height: pixels(width / aspect),
    }
}
