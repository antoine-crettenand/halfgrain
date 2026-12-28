use super::*;
mod animation;
mod effects;
mod motion;
mod pattern;
mod print_patterns;

use halfgrain::engine::temporal::{MotionKind, Temporal};
use halfgrain::motion::Property;
use halfgrain::params::image_controls::{BLUR, HUE, ImageControl, SATURATION};

const INSET: i8 = design::PANEL_PADDING;
const GROUPS: [&str; 5] = ["pattern", "colour", "image", "motion", "effects"];

fn split_selector(
    ui: &mut Ui,
    labels: [&str; 2],
    second: bool,
    describe: impl Fn(bool) -> (&'static str, &'static str),
) -> Option<bool> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = design::SEGMENT_GAP;
        let size = vec2((ui.available_width() - design::SEGMENT_GAP) / 2., 40.);
        for (is_second, label) in [false, true].into_iter().zip(labels) {
            let (title, hint) = describe(is_second);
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
                title,
                egui::FontId::proportional(design::BODY),
                ui.visuals().text_color(),
            );
            if r.on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(hint)
                .clicked()
            {
                clicked = Some(is_second);
            }
        }
    });
    clicked
}

fn field(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) -> egui::Response {
    ui.horizontal(|ui| {
        widgets::row_label(ui, label, widgets::LABEL);
        add(ui);
    })
    .response
}

pub(super) fn menu(
    ui: &mut Ui,
    label: &str,
    selected: &str,
    options: impl FnOnce(&mut Ui),
) -> egui::Response {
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

fn parameter_group<R>(ui: &mut Ui, controls: impl FnOnce(&mut Ui) -> R) -> R {
    parameter_frame(ui)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            controls(ui)
        })
        .inner
}

fn section_header(
    ui: &mut Ui,
    key: &str,
    title: &str,
    detail: &str,
    help: Option<&str>,
    actions: impl FnOnce(&mut Ui),
) -> egui::InnerResponse<bool> {
    ui.horizontal(|ui| {
        ui.set_height(30.);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            actions(ui);
            ui.add_space(INSET as f32);
            disclosure(ui, key, title, detail, help)
        })
        .inner
    })
}

fn preview_eye(ui: &mut Ui, workspace: &mut Workspace) {
    let active = workspace.preview_mode() == Preview::Adjusted;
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
            "Preview image adjustments and effects before dithering. Hold A for a quick look."
        })
        .clicked()
    {
        workspace.mode = if workspace.mode == Preview::Adjusted {
            Preview::Dithered
        } else {
            Preview::Adjusted
        };
    }
}

pub(super) fn disclosure(
    ui: &mut Ui,
    key: &str,
    title: &str,
    detail: &str,
    help: Option<&str>,
) -> bool {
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
    // Keep the panel's resize edge clear even where a section header meets it.
    let inset = if main { INSET as f32 / 2. } else { 0. };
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
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(INSET, 0))
                    .show(ui, |ui| animation::controls(self, ui));
            });
        self.animation_menu(ui);
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = design::GAP;
        let d = Params::default();
        self.pattern_section(ui);
        let colour_open = disclosure(ui, "colour", "Colour", &self.colour_summary(), None);
        if colour_open {
            ui.push_id("colour controls", |ui| self.colour_controls(ui, &d));
        } else {
            self.palettes.sampling = None;
        }
        widgets::section_gap(ui, colour_open);
        self.image_section(ui, &d);
        let p = &self.store.active.params;
        let split = p.temporal.inks.filtered(p.mode);
        if self.timeline_visible()
            && (p.temporal.kind != MotionKind::Off || p.temporal.inks.has_slots(p.mode))
        {
            let summary = if split {
                "Split by ink"
            } else {
                p.temporal.kind.label()
            };
            let open = disclosure(
                ui,
                "motion",
                "Motion",
                summary,
                Some("Animate the pattern over time. Strength can be keyframed."),
            );
            if open {
                ui.push_id("motion controls", |ui| self.motion_controls(ui));
            }
            widgets::section_gap(ui, open);
        }
        self.effects_section(ui);
        if !self.store.active.params.effects.is_empty() {
            ui.add_space(f32::from(INSET));
        }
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
            .scope(|ui| {
                let (detail, help) = status
                    .as_ref()
                    .map_or((summary, None), |(text, hint)| (text.as_str(), *hint));
                if help.is_some() {
                    ui.visuals_mut().weak_text_color = Some(ui.visuals().warn_fg_color);
                }
                let hint = help.unwrap_or_else(|| catalogue::hint(a));
                disclosure(ui, "pattern", "Pattern", detail, Some(hint))
            })
            .inner;
        if open {
            self.pattern_targets(ui);
            ui.push_id(("pattern controls", self.pattern_target()), |ui| {
                self.pattern_controls(ui)
            });
        }
        widgets::section_gap(ui, open);
    }

    fn colour_summary(&self) -> String {
        let p = &self.store.active.params;
        match p.mode {
            Mode::Tonal if p.split_enabled() && p.two_colour() => "Tonal · Split inks".into(),
            Mode::Indexed if p.split_enabled() && p.two_colour() => "Indexed · Split pairs".into(),
            Mode::Tonal if tonal_controls(p) == TonalControls::Endpoints => {
                "Tonal · Ink and paper".into()
            }
            Mode::Indexed if p.two_colour() => "Indexed · Ink and paper".into(),
            Mode::Tonal => format!(
                "Tonal · {} {}",
                p.inks,
                if p.inks == 1 { "ink" } else { "inks" }
            ),
            Mode::Indexed => format!(
                "Indexed · {} colours",
                self.current_palette()
                    .or(self.extracted.as_deref())
                    .map_or(p.colours, |pal| pal.iter().filter(|s| s.active()).count())
            ),
            Mode::Rgb if p.has_continuous_rgb() => if p.uses_rgb_steps() {
                "RGB · Mixed"
            } else {
                "RGB · Continuous"
            }
            .into(),
            Mode::Rgb => format!("RGB · {} steps", p.levels),
            Mode::Cmyk => "CMYK".into(),
            Mode::Overprint => match self.patterns.solo {
                Some(i) => format!("Overprint · Solo ink {}", i + 1),
                None => format!("Overprint · {} inks", p.overprint.inks.len()),
            },
        }
    }

    fn image_section(&mut self, ui: &mut Ui, d: &Params) {
        let detail = image_summary(&self.store.active.params, d);
        let header = section_header(ui, "image", "Image", &detail, None, |ui| {
            preview_eye(ui, &mut self.workspace);
        });
        if header.inner {
            let start = (self.image_drag.is_none()
                && self.store.active.params.mode == Mode::Indexed
                && self.store.active.params.palette.is_none()
                && !self.studio.player.playing
                && ui.input(|i| i.pointer.primary_down()))
            .then(|| self.store.active.params.clone());
            ui.push_id("image controls", |ui| {
                parameter_group(ui, |ui| self.image_controls(ui, d));
            });
            if let Some(start) = start
                && self.store.active.params != start
            {
                self.image_drag = Some(Arc::new(start));
            }
        }
        widgets::section_gap(ui, header.inner);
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
        let frame = self.preview.frame()?;
        let cover = frame.cover;
        let drawn = spacing * f64::from(frame.texture.resolution_vec2().x) / cover.0 as f64;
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
        self.patterns.colour_plate = 0;
        self.patterns.solo = None;
        if mode == Mode::Overprint {
            self.sync_pattern_locks();
        } else if previous == Mode::Overprint && self.store.active.params.split_enabled() {
            self.restore_pattern_lock_values();
        }
    }

    fn colour_mode_menu(&mut self, ui: &mut Ui) {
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
                                    "Turn off the pattern split to use Overprint.",
                                );
                        }
                    }
                });
        });
        self.set_colour_mode(mode);
    }

    fn colour_controls(&mut self, ui: &mut Ui, d: &Params) {
        self.colour_mode_menu(ui);
        let p = &self.store.active.params;
        if p.mode == Mode::Rgb && !p.uses_rgb_steps() {
            ui.weak("Use Indexed to limit the colours.");
            return;
        }
        ui.add_space(design::BUTTON_GAP);
        parameter_group(ui, |ui| self.colour_parameters(ui, d));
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
                ink_control(
                    ui,
                    "Ink",
                    &mut p.highlights,
                    (p.algorithm.group() == Group::Glyph).then_some(&mut p.highlights_amount),
                );
            }
        } else if p.mode == Mode::Overprint {
            self.ink_controls(ui);
        } else if p.mode == Mode::Rgb {
            ui.horizontal(|ui| {
                let label = widgets::row_label(ui, "Steps per channel", widgets::LABEL)
                    .on_hover_text(if p.has_continuous_rgb() {
                        "Only the stepped pattern uses these levels. Use Indexed to limit colours across both patterns."
                    } else {
                        "Levels for each of red, green and blue. Two steps give eight colours. Double-click to restore the default."
                    });
                if label.double_clicked() {
                    p.levels = d.levels;
                }
                segments(ui, &mut p.levels, &[(2, "2"), (3, "3"), (4, "4"), (5, "5"), (6, "6")]);
            });
        }
        let p = &mut self.store.active.params;
        if matches!(p.mode, Mode::Tonal | Mode::Cmyk | Mode::Overprint) {
            ui.horizontal(|ui| {
                if p.mode == Mode::Tonal {
                    let paper = if split_inks || tonal_controls(p) == TonalControls::Endpoints {
                        "Paper"
                    } else {
                        "Background"
                    };
                    widgets::tonal_swatch(ui, paper, &mut p.background)
                        .on_hover_text("The background sets the light or dark end of the tonal range, even when transparent.");
                } else {
                    widgets::row_label(ui, "Background", widgets::LABEL);
                }
                ui.checkbox(&mut p.knockout, "Transparent")
                    .on_hover_text("Leave the paper out of the preview and export.");
            });
        }
        if p.uses_spread() {
            animation::parameter(ui, Property::Spread, &mut p.spread, |ui, value| {
                slider(ui, "Spread", value, 0.0..=100.0, 1.0, d.spread);
            });
        }
        if p.mode == Mode::Indexed {
            self.palette_ui(ui);
        }
    }

    fn image_controls(&mut self, ui: &mut Ui, d: &Params) {
        let p = &mut self.store.active.params;
        [p.black, p.mid, p.white] =
            animation::levels(ui, [p.black, p.mid, p.white], [d.black, d.mid, d.white]);
        field(ui, "Tones", |ui| {
            segments(ui, &mut p.invert, &[(false, "Normal"), (true, "Inverted")]);
        })
        .on_hover_text("Inverted reverses the tones after applying the output range.");
        ui.add_space(3.);
        if image_sliders(
            ui,
            p,
            &[(HUE, Property::Hue), (SATURATION, Property::Saturation)],
        ) {
            ui.add_space(3.);
        }
        animation::parameter(ui, Property::Sharpen, &mut p.sharpen, |ui, value| {
            slider(ui, "Sharpen", value, 0.0..=100.0, 1.0, d.sharpen);
        });
        animation::parameter(ui, Property::Noise, &mut p.noise, |ui, value| {
            slider(ui, "Denoise / noise", value, -100.0..=100.0, 1.0, d.noise);
        });
        image_sliders(ui, p, &[(BLUR, Property::Blur)]);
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
            )
            .0;
        }
        source_alpha(ui, p);
    }
}

fn image_sliders(ui: &mut Ui, p: &mut Params, controls: &[(ImageControl, Property)]) -> bool {
    let mut shown = false;
    for (control, property) in controls {
        if control.applies(p.mode) {
            animation::parameter(ui, *property, control.value(p), |ui, value| {
                widgets::slider_with_help(
                    ui,
                    (control.label, control.unit),
                    Some(control.help),
                    value,
                    control.min..=control.max,
                    control.step,
                    control.default,
                );
            });
            shown = true;
        }
    }
    shown
}

fn ink_control(ui: &mut Ui, label: &str, ink: &mut [u8; 3], amount: Option<&mut f64>) {
    if let Some(amount) = amount {
        widgets::tonal_ink(ui, label, ink, amount);
    } else {
        ui.horizontal(|ui| {
            widgets::tonal_swatch(ui, label, ink);
        });
    }
}

fn split_tonal_inks(ui: &mut Ui, p: &mut Params) {
    for (side, label) in p.split.labels().into_iter().enumerate() {
        let pattern = p.algorithm_for(0, side == 1);
        if !pattern.two_colour() {
            continue;
        }
        let (mut ink, mut amount) = p.split_tonal_ink(side == 1);
        let before = (ink, amount);
        ui.push_id(("split ink", side), |ui| {
            ink_control(
                ui,
                label,
                &mut ink,
                (pattern.group() == Group::Glyph).then_some(&mut amount),
            );
        });
        if before != (ink, amount) {
            p.split.colours[side].ink = Some(ink);
            p.split.colours[side].amount = Some(amount);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum TonalControls {
    Endpoints,
    Swatches,
    Strengths,
}

fn tonal_controls(p: &Params) -> TonalControls {
    let mut controls = TonalControls::Endpoints;
    for algorithm in p.colour_passes() {
        match algorithm {
            Algorithm::BeamModulation => controls = TonalControls::Swatches,
            Algorithm::LineWarp => {}
            _ => return TonalControls::Strengths,
        }
    }
    controls
}

fn tonal_inks(ui: &mut Ui, p: &mut Params, mixed: bool) {
    let controls = tonal_controls(p);
    if controls == TonalControls::Endpoints {
        let ink = if p.inks > 1 && halfgrain::engine::light_paper(p.background) {
            &mut p.shadows
        } else {
            &mut p.highlights
        };
        ink_control(ui, "Ink", ink, None);
        return;
    }
    let strengths = controls == TonalControls::Strengths;
    ui.horizontal(|ui| {
        widgets::row_label(ui, "Inks", widgets::LABEL);
        segments(ui, &mut p.inks, &[(1, "1"), (2, "2"), (3, "3")]);
    });
    ui.add_space(2.);
    ink_control(
        ui,
        if p.inks == 1 {
            "Ink"
        } else if mixed {
            "Light ink"
        } else {
            "Highlights"
        },
        &mut p.highlights,
        strengths.then_some(&mut p.highlights_amount),
    );
    if p.inks == 3 {
        ink_control(
            ui,
            "Midtones",
            &mut p.midtones,
            strengths.then_some(&mut p.midtones_amount),
        );
    }
    if p.inks > 1 {
        let label = if mixed { "Dark ink" } else { "Shadows" };
        ink_control(
            ui,
            label,
            &mut p.shadows,
            strengths.then_some(&mut p.shadows_amount),
        );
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
        HUE.modified(p),
        SATURATION.modified(p),
        p.sharpen != 0.,
        p.median != 0.,
        p.gaussian != 0.,
        p.noise != 0.,
        BLUR.modified(p),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tonal_controls_keep_the_inks_needed_by_either_half_of_a_split() {
        let mut p = Params {
            algorithm: Algorithm::LineWarp,
            inks: 3,
            ..Default::default()
        };
        assert_eq!(tonal_controls(&p), TonalControls::Endpoints);
        p.split.enabled = true;
        for (algorithm, expected) in [
            (Algorithm::BeamModulation, TonalControls::Swatches),
            (Algorithm::Dots45, TonalControls::Strengths),
            (Algorithm::Ascii, TonalControls::Endpoints),
        ] {
            p.set_pattern_for(0, true, &patterns::defaults(algorithm));
            assert_eq!(tonal_controls(&p), expected);
        }
        p.split.enabled = false;
        p.algorithm = Algorithm::BeamModulation;
        assert_eq!(tonal_controls(&p), TonalControls::Swatches);
        p.split.enabled = true;
        p.set_pattern_for(0, true, &Params::default());
        assert_eq!(tonal_controls(&p), TonalControls::Strengths);
    }
}
