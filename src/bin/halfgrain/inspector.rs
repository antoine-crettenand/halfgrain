use super::*;
mod effects;
mod pattern;
mod print_patterns;

use halfgrain::engine::temporal::{MotionKind, Temporal};

const INSET: i8 = design::PANEL_PADDING;
const GROUPS: [&str; 5] = ["pattern", "colour", "image", "motion", "effects"];

fn motion_controls(ui: &mut Ui, t: &mut Temporal) {
    let d = Temporal::default();
    widgets::slider_with_help(
        ui,
        ("Strength", "%"),
        None,
        &mut t.amount,
        0.0..=100.,
        1.,
        d.amount,
    );
    widgets::slider_with_help(
        ui,
        ("Speed", "/s"),
        Some("Cycles per second. Negative runs backwards."),
        &mut t.speed,
        -4.0..=4.,
        0.01,
        d.speed,
    );
    if t.kind == MotionKind::Pulse || !disclosure(ui, "motion advanced", "Advanced", "", None) {
        return;
    }
    widgets::slider_with_help(
        ui,
        ("Scale", "%"),
        Some("Size of the pattern relative to the picture."),
        &mut t.scale,
        0.5..=100.,
        0.1,
        d.scale,
    );
    if t.kind.has_angle() {
        widgets::slider_with_help(
            ui,
            ("Angle", "°"),
            None,
            &mut t.angle,
            -180.0..=180.,
            1.,
            d.angle,
        );
    }
}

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
        .corner_radius(design::CONTROL)
        .inner_margin(design::BOX_PADDING)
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
    let (row_id, rect) =
        ui.allocate_space(vec2(ui.available_width(), if main { 30. } else { 24. }));
    let inset = if main { INSET as f32 } else { 0. };
    let r = ui.interact(rect.expand2(vec2(inset, 0.)), row_id, Sense::click());
    if r.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_persisted(id, open));
    }
    let heading = if main {
        widgets::Heading::Section(inset)
    } else {
        widgets::Heading::Subsection
    };
    widgets::paint_heading(ui, &r, title, detail, open, heading);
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
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(INSET, 0))
                    .show(ui, |ui| self.controls(ui));
            });
        ui.separator();
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = design::GAP;
        let divider = |ui: &mut Ui| {
            ui.add_space(design::GAP / 2.);
            ui.separator();
        };
        let d = Params::default();
        self.pattern_section(ui);
        divider(ui);
        if disclosure(ui, "colour", "Colour", &self.colour_summary(), None) {
            ui.push_id("colour controls", |ui| self.colour_controls(ui, &d));
        } else {
            self.palettes.sampling = None;
        }
        divider(ui);
        self.image_section(ui, &d);
        divider(ui);
        if self.timeline_visible() && self.store.active.params.temporal.kind != MotionKind::Off {
            let t = &mut self.store.active.params.temporal;
            if disclosure(
                ui,
                "motion",
                "Motion",
                t.kind.label(),
                Some("Animate the pattern over time. Strength can be keyframed."),
            ) {
                ui.push_id("motion controls", |ui| motion_controls(ui, t));
            }
            divider(ui);
        }
        self.effects_section(ui);
        ui.add_space(12.);
    }

    fn pattern_section(&mut self, ui: &mut Ui) {
        let a = self.active_algorithm();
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
            .horizontal(|ui| {
                ui.set_height(30.);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if expanded && self.store.active.params.mode != Mode::Overprint {
                        self.split_button(ui);
                        ui.add_space(INSET as f32);
                    }
                    let (detail, help) = status
                        .as_ref()
                        .map_or((summary, None), |(text, hint)| (text.as_str(), *hint));
                    if help.is_some() {
                        ui.visuals_mut().weak_text_color = Some(ui.visuals().warn_fg_color);
                    }
                    disclosure(ui, "pattern", "Pattern", detail, help)
                })
                .inner
            })
            .inner;
        if open {
            self.pattern_targets(ui);
            ui.push_id(("pattern controls", self.pattern_target()), |ui| {
                self.pattern_controls(ui)
            });
        }
    }

    fn colour_summary(&self) -> String {
        let p = &self.store.active.params;
        match p.mode {
            Mode::Tonal if p.split_enabled() && p.two_colour() => "Tonal · Split inks".into(),
            Mode::Indexed if p.split_enabled() && p.two_colour() => "Indexed · Split pairs".into(),
            Mode::Tonal if p.two_colour() => "Tonal · Ink and paper".into(),
            Mode::Indexed if p.two_colour() => "Indexed · Ink and paper".into(),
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
            Mode::Overprint => "Overprint · 2 inks".into(),
        }
    }

    fn image_section(&mut self, ui: &mut Ui, d: &Params) {
        let detail = image_summary(&self.store.active.params, d);
        if disclosure(ui, "image", "Image", &detail, None) {
            let start = (self.image_drag.is_none()
                && self.store.active.params.mode == Mode::Indexed
                && self.store.active.params.palette.is_none()
                && !self.studio.player.playing
                && ui.input(|i| i.pointer.primary_down()))
            .then(|| self.store.active.params.clone());
            ui.push_id("image controls", |ui| self.image_controls(ui, d));
            if let Some(start) = start
                && self.store.active.params != start
            {
                self.image_drag = Some(Arc::new(start));
            }
        }
    }

    fn effects_section(&mut self, ui: &mut Ui) {
        let on = self
            .store
            .active
            .params
            .effects
            .iter()
            .filter(|e| e.active())
            .count()
            + usize::from(self.store.active.params.print.enabled);
        let detail = match on {
            0 if !self.store.active.params.effects.is_empty()
                || self.store.active.params.print.bypassed =>
            {
                "Off".into()
            }
            0 => "None".into(),
            1 => "1 effect".into(),
            n => format!("{n} effects"),
        };
        ui.push_id("effect controls", |ui| self.effect_controls(ui, &detail));
    }

    fn pattern_status(&self, pixels_per_point: f32) -> Option<(String, Option<&'static str>)> {
        let src = &self.doc()?.source;
        let p = self.pattern_target().view(&self.store.active.params);
        if pixels_hide_pattern(src, &p) {
            return Some((
                "Too coarse".into(),
                Some("Lower Pixel size or increase pattern spacing to reveal the pattern."),
            ));
        }
        let spacing = dot_spacing(src, &p)?;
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

    fn colour_mode_enabled(&self, mode: Mode) -> bool {
        mode != Mode::Overprint || !self.store.active.params.split_enabled()
    }

    pub(super) fn set_colour_mode(&mut self, mode: Mode) {
        let previous = self.store.active.params.mode;
        if previous == mode || !self.colour_mode_enabled(mode) {
            return;
        }
        self.store.active.params.set_colour_mode(mode);
        self.sync_pattern_colours();
        self.patterns.target = Default::default();
        if mode == Mode::Overprint {
            self.sync_pattern_locks();
        } else if previous == Mode::Overprint && self.store.active.params.split_enabled() {
            self.restore_pattern_lock_values();
        }
    }

    fn colour_controls(&mut self, ui: &mut Ui, d: &Params) {
        let p = &self.store.active.params;
        let mut mode = p.mode;
        let paired = p.two_colour()
            || (mode == Mode::Overprint
                && (self.active_algorithm().two_colour() || p.standard_colours.is_some()));
        let selected = Mode::ALL
            .iter()
            .find(|(value, _)| *value == mode)
            .unwrap()
            .1;
        field(ui, "Mode", |ui| {
            egui::ComboBox::from_id_salt("Mode")
                .width(ui.available_width())
                .truncate()
                .icon(|_, _, _, _| {})
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    for (value, name) in Mode::ALL {
                        if paired && matches!(value, Mode::Rgb | Mode::Cmyk) {
                            continue;
                        }
                        if self.colour_mode_enabled(value) {
                            ui.selectable_value(&mut mode, value, name);
                        } else {
                            ui.add_enabled(false, egui::Button::selectable(false, name))
                                .on_disabled_hover_text(
                                    "Turn off Split by tone in Pattern to use Overprint.",
                                );
                        }
                    }
                });
        });
        self.set_colour_mode(mode);
        ui.add_space(4.);
        parameter_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            self.colour_parameters(ui, d);
        });
    }

    fn colour_parameters(&mut self, ui: &mut Ui, d: &Params) {
        let p = &mut self.store.active.params;
        let paired = p.two_colour();
        let split_inks = p.has_split_inks();
        if p.mode == Mode::Tonal {
            if !paired {
                tonal_inks(ui, p, split_inks);
            }
            if split_inks {
                split_tonal_inks(ui, p);
            } else if paired {
                pattern_ink(
                    ui,
                    "Ink",
                    p.algorithm,
                    &mut p.highlights,
                    &mut p.highlights_amount,
                );
            }
        } else if p.mode == Mode::Overprint {
            print_patterns::ink_controls(ui, p);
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
        if matches!(p.mode, Mode::Tonal | Mode::Cmyk | Mode::Overprint) {
            ui.horizontal(|ui| {
                if p.mode == Mode::Tonal {
                    let paper = if paired || split_inks { "Paper" } else { "Background" };
                    widgets::tonal_swatch(ui, paper, &mut p.background)
                        .on_hover_text("The background sets the light or dark end of the tonal range, even when transparent.");
                } else {
                    widgets::row_label(ui, "Background", widgets::LABEL);
                }
                ui.checkbox(&mut p.knockout, "Transparent")
                    .on_hover_text("Leave the paper out of the preview and export.");
            });
        }
        if !paired && matches!(p.mode, Mode::Indexed | Mode::Rgb | Mode::Cmyk) {
            slider(ui, "Spread", &mut p.spread, 0.0..=100.0, 1.0, d.spread);
        }
        if p.mode == Mode::Indexed {
            self.palette_ui(ui);
        }
    }

    fn image_controls(&mut self, ui: &mut Ui, d: &Params) {
        let p = &mut self.store.active.params;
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
        slider(
            ui,
            "Denoise / noise",
            &mut p.noise,
            -100.0..=100.0,
            1.0,
            d.noise,
        );
        slider(ui, "Blur", &mut p.blur, 0.0..=100.0, 1.0, d.blur);
        let modified = p.median > 0.
            || p.gaussian > 0.
            || p.sharpen_threshold > 0.
            || p.radius != d.radius
            || !p.linear_filters;
        if disclosure(
            ui,
            "image filters",
            "Advanced",
            if modified { "Modified" } else { "" },
            Some("Fine-tune image filters before dithering"),
        ) {
            if p.sharpen > 0. {
                slider(
                    ui,
                    "Sharpen radius",
                    &mut p.radius,
                    0.0..=100.0,
                    1.0,
                    d.radius,
                );
                widgets::slider_with_help(
                    ui,
                    ("Threshold", "%"),
                    Some("Skip low-contrast detail when sharpening"),
                    &mut p.sharpen_threshold,
                    0.0..=100.,
                    1.,
                    0.,
                );
            }
            widgets::slider_with_help(
                ui,
                ("Median", "%"),
                Some("Remove isolated specks using a 3 × 3 neighbourhood"),
                &mut p.median,
                0.0..=100.,
                1.,
                0.,
            );
            widgets::slider_with_help(
                ui,
                ("Gaussian noise", "%"),
                Some("Add fine monochrome grain before dithering"),
                &mut p.gaussian,
                0.0..=100.,
                1.,
                0.,
            );
            if p.gaussian > 0. {
                int_slider(ui, "Seed", &mut p.grain_seed, 0..=9999, 1);
            }
            if p.sharpen > 0. || p.blur > 0. || p.noise < 0. || !p.linear_filters {
                field(ui, "Filter space", |ui| {
                segments(ui, &mut p.linear_filters, &[(true, "Linear"), (false, "sRGB")]);
            }).on_hover_text("Linear preserves bright detail when blurring, sharpening or reducing noise. sRGB works on the encoded values.");
            }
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

fn pattern_ink(ui: &mut Ui, label: &str, pattern: Algorithm, ink: &mut [u8; 3], amount: &mut f64) {
    if pattern.group() == Group::Glyph {
        widgets::tonal_ink(ui, label, ink, amount);
    } else {
        ui.horizontal(|ui| {
            widgets::tonal_swatch(ui, label, ink);
        });
    }
}

fn split_tonal_inks(ui: &mut Ui, p: &mut Params) {
    for (side, label) in ["Shadows", "Highlights"].into_iter().enumerate() {
        let pattern = p.algorithm_for(0, side == 1);
        if !pattern.two_colour() {
            continue;
        }
        let (mut ink, mut amount) = p.split_tonal_ink(side == 1);
        let before = (ink, amount);
        ui.push_id(("split ink", side), |ui| {
            pattern_ink(ui, label, pattern, &mut ink, &mut amount);
        });
        if before != (ink, amount) {
            p.split.colours[side].ink = Some(ink);
            p.split.colours[side].amount = Some(amount);
        }
    }
}

fn tonal_inks(ui: &mut Ui, p: &mut Params, mixed: bool) {
    ui.horizontal(|ui| {
        widgets::row_label(ui, "Inks", widgets::LABEL);
        segments(ui, &mut p.inks, &[(1, "1"), (2, "2"), (3, "3")]);
    });
    ui.add_space(2.);
    widgets::tonal_ink(
        ui,
        if p.inks == 1 {
            "Ink"
        } else if mixed {
            "Light ink"
        } else {
            "Highlights"
        },
        &mut p.highlights,
        &mut p.highlights_amount,
    );
    if p.inks == 3 {
        widgets::tonal_ink(ui, "Midtones", &mut p.midtones, &mut p.midtones_amount);
    }
    if p.inks > 1 {
        let label = if mixed { "Dark ink" } else { "Shadows" };
        widgets::tonal_ink(ui, label, &mut p.shadows, &mut p.shadows_amount);
    }
    ui.add_space(3.);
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
        p.median != 0.,
        p.gaussian != 0.,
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
