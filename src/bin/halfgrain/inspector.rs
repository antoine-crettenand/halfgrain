use super::*;
mod effects;
mod pattern;

const GROUPS: [&str; 4] = ["pattern", "colour", "image", "effects"];

fn field(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) -> egui::Response {
    ui.horizontal(|ui| {
        widgets::row_label(ui, label, widgets::LABEL);
        add(ui);
    })
    .response
}

fn menu(ui: &mut Ui, label: &str, selected: &str, options: impl FnOnce(&mut Ui)) -> egui::Response {
    field(ui, label, |ui| {
        egui::ComboBox::from_id_salt(label)
            .width(ui.available_width())
            .truncate()
            .selected_text(selected)
            .show_ui(ui, options);
    })
}

pub(super) fn parameter_frame(ui: &Ui) -> egui::Frame {
    egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(9, 7))
}

fn disclosure(ui: &mut Ui, key: &str, title: &str, detail: &str, help: Option<&str>) -> bool {
    let main = GROUPS.contains(&key);
    let id = egui::Id::unique(("fold", key));
    disclosure_row(ui, id, title, detail, help, main)
}

fn disclosure_row(
    ui: &mut Ui,
    id: egui::Id,
    title: &str,
    detail: &str,
    help: Option<&str>,
    main: bool,
) -> bool {
    let mut open = ui.data_mut(|d| *d.get_persisted_mut_or(id, main));
    let (_, r) = ui.allocate_exact_size(
        vec2(ui.available_width(), if main { 30. } else { 24. }),
        Sense::click(),
    );
    if r.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_persisted(id, open));
    }
    widgets::paint_heading(ui, &r, title, detail, open, false, main);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, true, open, title));
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    if let Some(text) = help {
        r.on_hover_text(text);
    }
    open
}

impl App {
    pub(super) fn inspector(&mut self, ui: &mut Ui) {
        widgets::panel_scroll()
            .id_salt("adjustments")
            .max_height((ui.available_height() - 16.).max(60.))
            .show(ui, |ui| self.controls(ui));
        ui.separator();
    }

    fn controls(&mut self, ui: &mut Ui) {
        let d = crate::patterns::defaults(self.params.algorithm);
        self.pattern_section(ui, &d);
        ui.add_space(3.);
        ui.separator();
        if disclosure(ui, "colour", "Colour", &self.colour_summary(), None) {
            ui.push_id("colour controls", |ui| self.colour_controls(ui, &d));
        } else {
            self.palettes.sampling = None;
        }
        ui.add_space(3.);
        ui.separator();
        self.image_section(ui, &d);
        ui.separator();
        self.effects_section(ui);
        ui.add_space(12.);
    }

    fn pattern_section(&mut self, ui: &mut Ui, d: &Params) {
        let a = self.params.algorithm;
        let tile = catalogue::tile_for(a);
        let expanded =
            ui.data_mut(|d| *d.get_persisted_mut_or(egui::Id::unique(("fold", "pattern")), true));
        let summary = if !expanded {
            a.label()
        } else if tile.members.len() > 1
            && tile
                .members
                .iter()
                .any(|&v| catalogue::variant_name(v) == tile.title)
        {
            tile.section
        } else {
            tile.title
        };
        let status = self.pattern_status(ui.ctx().pixels_per_point());
        let open = ui
            .scope(|ui| {
                let (detail, help) = status
                    .as_ref()
                    .map_or((summary, None), |(text, hint)| (text.as_str(), *hint));
                if help.is_some() {
                    ui.visuals_mut().weak_text_color = Some(ui.visuals().warn_fg_color);
                }
                disclosure(ui, "pattern", "Pattern", detail, help)
            })
            .inner;
        if open {
            ui.push_id("pattern controls", |ui| self.pattern_controls(ui, d));
        }
    }

    fn colour_summary(&self) -> String {
        let p = &self.params;
        match p.mode {
            Mode::Tonal => format!(
                "Tonal · {} {}",
                p.inks,
                if p.inks == 1 { "ink" } else { "inks" }
            ),
            Mode::Indexed => format!(
                "Indexed · {} colours",
                p.palette
                    .as_ref()
                    .or(self.extracted.as_ref())
                    .map_or(p.colours, |pal| pal
                        .iter()
                        .filter(|s| !s.off && s.merged.is_none())
                        .count())
            ),
            Mode::Rgb => format!("RGB · {} steps", p.levels),
            Mode::Cmyk => "CMYK".into(),
        }
    }

    fn image_section(&mut self, ui: &mut Ui, d: &Params) {
        let detail = image_summary(&self.params, d);
        if disclosure(ui, "image", "Image", &detail, None) {
            let start = (self.image_drag.is_none()
                && self.params.mode == Mode::Indexed
                && self.params.palette.is_none()
                && !self.studio.player.playing
                && ui.input(|i| i.pointer.primary_down()))
            .then(|| self.params.clone());
            ui.push_id("image controls", |ui| self.image_controls(ui, d));
            if let Some(start) = start
                && self.params != start
            {
                self.image_drag = Some(Arc::new(start));
            }
        }
    }

    fn effects_section(&mut self, ui: &mut Ui) {
        let on = self.params.effects.iter().filter(|e| e.active()).count()
            + usize::from(self.params.print.enabled);
        let detail = match on {
            0 if !self.params.effects.is_empty() || self.params.print.bypassed => "Off".into(),
            0 => "None".into(),
            1 => "1 effect".into(),
            n => format!("{n} effects"),
        };
        if disclosure(
            ui,
            "effects",
            "Effects",
            &detail,
            Some(
                "Glows, screens and glitches, in order, and paper and ink. Each effect works on the picture before dithering or on the inks after it. SVG and ink layers stay clean.",
            ),
        ) {
            ui.push_id("effect controls", |ui| self.effect_controls(ui));
        }
    }

    fn pattern_status(&self, pixels_per_point: f32) -> Option<(String, Option<&'static str>)> {
        let src = &self.doc()?.source;
        let p = &self.params;
        if pixels_hide_pattern(src, p) {
            return Some((
                "Too coarse".into(),
                Some("Lower Pixel size or increase pattern spacing to reveal the pattern."),
            ));
        }
        let spacing = dot_spacing(src, p)?;
        let (texture, cover) = self.preview.as_ref()?;
        let drawn = spacing * f64::from(texture.resolution_vec2().x) / cover.0 as f64;
        let seen = spacing * f64::from(self.workspace.zoom * pixels_per_point);
        if drawn < 1.99 {
            return Some((
                "Raise preview".into(),
                Some(
                    "The dots are too fine for this preview. Raise the preview quality to avoid false patterns.",
                ),
            ));
        }
        if seen < 1.99 {
            return Some((
                "Zoom in".into(),
                Some(
                    "The dots are too fine to judge at this zoom. Zoom in to avoid false patterns.",
                ),
            ));
        }
        if cover.0.max(cover.1) as f64 / spacing < 8. {
            return Some((
                "Dots too large".into(),
                Some("Fewer than eight dots fit across the picture. Lower Pattern size."),
            ));
        }
        Some((format!("{spacing:.1} px/dot"), None))
    }

    fn colour_controls(&mut self, ui: &mut Ui, d: &Params) {
        let mode = &mut self.params.mode;
        let selected = Mode::ALL.iter().find(|(value, _)| value == mode).unwrap().1;
        field(ui, "Mode", |ui| {
            egui::ComboBox::from_id_salt("Mode")
                .width(ui.available_width())
                .truncate()
                .icon(|_, _, _, _| {})
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    for (value, name) in Mode::ALL {
                        ui.selectable_value(mode, value, name);
                    }
                });
        });
        ui.add_space(4.);
        parameter_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            self.colour_parameters(ui, d);
        });
    }

    fn colour_parameters(&mut self, ui: &mut Ui, d: &Params) {
        let p = &mut self.params;
        if p.mode == Mode::Tonal {
            ui.horizontal(|ui| {
                widgets::row_label(ui, "Inks", widgets::LABEL);
                segments(ui, &mut p.inks, &[(1, "1"), (2, "2"), (3, "3")]);
            });
            ui.add_space(2.);
            widgets::tonal_ink(
                ui,
                if p.inks == 1 { "Ink" } else { "Highlights" },
                &mut p.highlights,
                &mut p.highlights_amount,
            );
            if p.inks == 3 {
                widgets::tonal_ink(ui, "Midtones", &mut p.midtones, &mut p.midtones_amount);
            }
            if p.inks > 1 {
                widgets::tonal_ink(ui, "Shadows", &mut p.shadows, &mut p.shadows_amount);
            }
            ui.add_space(3.);
        } else if p.mode == Mode::Rgb {
            ui.horizontal(|ui| {
                let label = widgets::row_label(ui, "Steps per channel", widgets::LABEL)
                    .on_hover_text("Levels for each of red, green and blue. Two steps give eight colours. Double-click to restore the default.");
                if label.double_clicked() {
                    p.levels = d.levels;
                }
                segments(ui, &mut p.levels, &[(2, "2"), (3, "3"), (4, "4"), (5, "5"), (6, "6")]);
            });
        }
        if matches!(p.mode, Mode::Tonal | Mode::Cmyk) {
            ui.horizontal(|ui| {
                if p.mode == Mode::Tonal {
                    widgets::tonal_swatch(ui, "Background", &mut p.background)
                        .on_hover_text("The background sets the light or dark end of the tonal range, even when transparent.");
                } else {
                    widgets::row_label(ui, "Background", widgets::LABEL);
                }
                ui.checkbox(&mut p.knockout, "Transparent")
                    .on_hover_text("Leave the paper out of the preview and export.");
            });
        }
        if p.mode != Mode::Tonal {
            slider(ui, "Spread", &mut p.spread, 0.0..=100.0, 1.0, d.spread);
        }
        if p.mode == Mode::Indexed {
            self.palette_ui(ui);
        }
    }

    fn image_controls(&mut self, ui: &mut Ui, d: &Params) {
        let p = &mut self.params;
        [p.black, p.mid, p.white] = ramp(
            ui,
            "Levels",
            ["Black point", "Midtone", "White point"],
            [p.black, p.mid, p.white],
            [d.black, d.mid, d.white],
        );
        field(ui, "Tones", |ui| {
            segments(ui, &mut p.invert, &[(false, "Normal"), (true, "Inverted")]);
        })
        .on_hover_text("Inverted reverses the tones after applying the output range.");
        ui.add_space(3.);
        if p.mode != Mode::Tonal {
            slider(ui, "Hue", &mut p.hue, -180.0..=180.0, 1.0, d.hue);
            slider(
                ui,
                "Saturation",
                &mut p.saturation,
                -100.0..=100.0,
                1.0,
                d.saturation,
            );
            ui.add_space(3.);
        }
        slider(ui, "Sharpen", &mut p.sharpen, 0.0..=100.0, 1.0, d.sharpen);
        if p.sharpen > 0. {
            slider(
                ui,
                "Sharpen radius",
                &mut p.radius,
                0.0..=100.0,
                1.0,
                d.radius,
            );
        }
        slider(
            ui,
            "Denoise / noise",
            &mut p.noise,
            -100.0..=100.0,
            1.0,
            d.noise,
        );
        slider(ui, "Blur", &mut p.blur, 0.0..=100.0, 1.0, d.blur);
        if p.sharpen > 0. || p.blur > 0. || p.noise < 0. || !p.linear_filters {
            field(ui, "Filter space", |ui| {
                segments(ui, &mut p.linear_filters, &[(true, "Linear"), (false, "sRGB")]);
            }).on_hover_text("Linear preserves bright detail when blurring, sharpening or reducing noise. sRGB works on the encoded values.");
        }
        ui.add_space(3.);
        let range = format!("{:.0} – {:.0}", p.out_low, p.out_high);
        if disclosure(
            ui,
            "output range",
            "Output range",
            &range,
            Some("Set the darkest and lightest tones after Levels."),
        ) {
            [p.out_low, p.out_high] = ramp(
                ui,
                "Limits",
                ["Output black", "Output white"],
                [p.out_low, p.out_high],
                [d.out_low, d.out_high],
            );
        }
        source_alpha(ui, p);
    }
}

fn source_alpha(ui: &mut Ui, p: &mut Params) {
    let alpha = match p.alpha_mode {
        AlphaMode::Preserve => "Preserve",
        AlphaMode::Threshold => "Threshold",
        AlphaMode::Dither => "Dither",
    };
    if !disclosure(
        ui,
        "alpha",
        "Source alpha",
        alpha,
        Some("Keep source transparency, apply a cutoff or dither opacity."),
    ) {
        return;
    }
    segments(
        ui,
        &mut p.alpha_mode,
        &[
            (AlphaMode::Preserve, "Preserve"),
            (AlphaMode::Threshold, "Threshold"),
            (AlphaMode::Dither, "Dither"),
        ],
    );
    if p.alpha_mode == AlphaMode::Threshold {
        widgets::slider_with_help(
            ui,
            ("Cutoff", "%"),
            Some("Opacity at which a pixel becomes fully solid."),
            &mut p.alpha_threshold,
            0.0..=100.,
            1.,
            50.,
        );
    }
}

fn image_summary(p: &Params, d: &Params) -> String {
    let changes = [
        (p.black, p.mid, p.white) != (d.black, d.mid, d.white),
        (p.out_low, p.out_high) != (d.out_low, d.out_high),
        p.mode != Mode::Tonal && p.hue != 0.,
        p.mode != Mode::Tonal && p.saturation != 0.,
        p.sharpen != 0.,
        p.noise != 0.,
        p.blur != 0.,
        p.invert,
        !p.linear_filters,
        p.alpha_mode != d.alpha_mode,
    ]
    .into_iter()
    .filter(|v| *v)
    .count();
    match changes {
        0 => "Original".into(),
        1 => "1 adjustment".into(),
        n => format!("{n} adjustments"),
    }
}
