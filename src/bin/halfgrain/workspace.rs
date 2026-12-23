use super::*;

#[derive(Default, PartialEq, Clone, Copy)]
pub(super) enum Preview {
    Original,
    Adjusted,
    Split,
    #[default]
    Dithered,
}

#[derive(Default, Clone, Copy, PartialEq, Hash, Debug)]
pub(super) enum Tab {
    #[default]
    Patterns,
    Palettes,
}

#[derive(Default)]
pub(super) struct Workspace {
    pub(super) feedback: history::Feedback,
    pub(super) mode: Preview,
    pub(super) tab: Tab,
    pub(super) styles_open: bool,
    pub(super) hide_left: bool,
    pub(super) hide_right: bool,
    previous_panels: Option<(bool, bool)>,
    pub(super) fit_insets: Vec2,
    pub(super) zoom: f32,
    pub(super) unit: f32,
    pub(super) zoom_by: Option<f32>,
    pub(super) split: Option<f32>,
}

impl Workspace {
    pub(super) fn show_original(&self, ui: &Ui) -> bool {
        self.mode == Preview::Original
            || (ui.input(|i| i.key_down(Key::O) && !i.modifiers.command)
                && !ui.ctx().text_edit_focused())
    }
}

impl App {
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.export_open || ctx.text_edit_focused() {
            return;
        }
        let cmd = |key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        if cmd(Key::O) {
            self.open_images();
        }
        if cmd(Key::E) && self.doc().is_some() {
            self.export_open = true;
        }
        if cmd(Key::Num0) {
            self.fit_canvas();
        }
        if cmd(Key::Num1) {
            self.actual_size(ctx);
        }
        if cmd(Key::Plus) || cmd(Key::Equals) {
            *self.workspace.zoom_by.get_or_insert(1.) *= 1.25;
        }
        if cmd(Key::Minus) {
            *self.workspace.zoom_by.get_or_insert(1.) *= 0.8;
        }
        if cmd(Key::Backslash) {
            let w = &mut self.workspace;
            if w.hide_left && w.hide_right {
                (w.hide_left, w.hide_right) = w.previous_panels.take().unwrap_or_default();
            } else {
                w.previous_panels = Some((w.hide_left, w.hide_right));
                (w.hide_left, w.hide_right) = (true, true);
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z))
            || cmd(Key::Y)
        {
            self.history = Some(Step::Forward);
        } else if cmd(Key::Z) {
            self.history = Some(Step::Back);
        }
    }

    pub(super) fn open_images(&self) {
        if let Some(paths) = image_dialog().pick_files() {
            self.worker.open(paths);
        }
    }
    pub(super) fn fit_canvas(&mut self) {
        self.view = None;
        self.workspace.fit_insets = Vec2::ZERO;
    }

    fn actual_size(&mut self, ctx: &egui::Context) {
        let unit = self.workspace.unit;
        let unit = if unit > 0. { unit } else { 1. };
        self.view = Some((1. / ctx.pixels_per_point() / unit, Vec2::INFINITY));
    }

    pub(super) fn top_bar(&mut self, ui: &mut Ui) {
        if !self.workspace.hide_left || !self.workspace.hide_right {
            self.workspace.previous_panels = None;
        }
        let width = if ui.available_width() < 900. {
            264.
        } else {
            308.
        };
        let wing = (ui.available_width() - width - 12.) / 2.;
        ui.horizontal(|ui| {
            ui.set_height(28.);
            ui.allocate_ui_with_layout(
                vec2(wing, 28.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(wing);
                    panel_button(ui, &mut self.workspace.hide_left, true);
                    self.project_menu(ui);
                    ui.separator();
                    self.history_buttons(ui);
                    if ui.ctx().content_rect().width() >= 1050. {
                        self.workspace.feedback.show(ui);
                    }
                },
            );
            ui.allocate_ui_with_layout(
                vec2(width, 26.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    segments(
                        ui,
                        &mut self.workspace.mode,
                        &[
                            (Preview::Original, "Original"),
                            (Preview::Adjusted, "Adjusted"),
                            (Preview::Split, "Split"),
                            (Preview::Dithered, "Dithered"),
                        ],
                    );
                },
            )
            .response
            .on_hover_text("Adjusted shows Image settings and effects before dithering. Hold O for the original. Drag the split line to compare.");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                ui.spacing_mut().button_padding.x = 6.;
                panel_button(ui, &mut self.workspace.hide_right, false);
                let export = egui::Button::new(
                    egui::RichText::new("Export…")
                        .color(ui.visuals().selection.stroke.color)
                        .strong(),
                )
                .fill(ui.visuals().selection.bg_fill)
                .min_size(vec2(76., 26.));
                if ui
                    .add_enabled(self.doc().is_some(), export)
                    .on_hover_text("Export  ⌘E")
                    .clicked()
                {
                    self.export_open = true;
                }
                ui.separator();
                if ui
                    .add(widgets::segment(ui, self.view.is_none(), "Fit"))
                    .on_hover_text("Fit to canvas  ⌘0")
                    .clicked()
                {
                    self.fit_canvas();
                }
                if ui
                    .add(widgets::segment(
                        ui,
                        self.view.is_some()
                            && (self.workspace.zoom * ui.ctx().pixels_per_point() - 1.).abs()
                                < 0.001,
                        "100%",
                    ))
                    .on_hover_text("Actual pixels  ⌘1")
                    .clicked()
                {
                    self.actual_size(ui.ctx());
                }
            });
        });
    }

    pub(super) fn footer(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.set_height(18.);
            if let Some(d) = self.doc() {
                ui.add_sized(
                    [ui.available_width().min(120.), 18.],
                    egui::Label::new(egui::RichText::new(&d.name).small()).truncate(),
                )
                .on_hover_text(&d.name);
                ui.separator();
                ui.small(format!("{} × {} px", d.source.size().0, d.source.size().1))
                    .on_hover_text("Source dimensions");
                ui.separator();
                ui.small(format!(
                    "{:.0}%",
                    self.workspace.zoom * ui.ctx().pixels_per_point() * 100.
                ));
            }
            if ui.ctx().content_rect().width() < 1050. {
                ui.allocate_ui(vec2(ui.available_width().min(250.), 18.), |ui| {
                    self.workspace.feedback.show(ui)
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.preview_status(ui);
                self.quality_menu(ui);
                let status = self.preview_error.as_ref().unwrap_or(&self.status);
                if !status.is_empty() {
                    ui.separator();
                    ui.add(egui::Label::new(egui::RichText::new(status).small()).truncate())
                        .on_hover_text(status);
                }
            });
        });
    }

    fn preview_status(&self, ui: &mut Ui) {
        let updating = self.rendering || self.dragging;
        let busy = updating || self.exporting;
        if busy {
            ui.add(egui::Spinner::new().size(12.));
        }
        ui.small(if self.exporting {
            "Exporting"
        } else if updating {
            "Rendering"
        } else if self.preview.is_some() {
            "Preview ready"
        } else {
            "Idle"
        });
        ui.separator();
    }

    fn quality_menu(&mut self, ui: &mut Ui) {
        let label = egui::RichText::new(format!("Preview: {}", self.quality.label()));
        let mut quality = self.quality;
        ui.spacing_mut().button_padding.y = 0.;
        ui.spacing_mut().interact_size.y = 16.;
        ui.menu_button(label.small(), |ui| {
                    for q in Quality::ALL {
                        let detail = match q.side() {
                            Some(side) => format!("{}  ·  {side} px", q.label()),
                            None => format!("{}  ·  source", q.label()),
                        };
                        ui.radio_value(&mut quality, q, detail).on_hover_text(match q {
                            Quality::Draft => "Fastest. Fine screens look soft.",
                            Quality::Standard => "Everyday editing.",
                            Quality::High => "More detail in large pictures and fine screens.",
                            Quality::Full => {
                                "Matches the export, up to 64 MP. Slow, and heavy on memory for large pictures."
                            }
                        });
                    }
                })
                .response
                .on_hover_text("Preview detail. Exports always use the full source.");
        self.set_quality(quality);
    }

    pub(super) fn styles_ui(&mut self, ui: &mut Ui) {
        if browser::heading(ui, "style presets", "Presets", 4, true, false) {
            for (name, algorithm, size) in [
                ("Fine diffusion", Algorithm::FloydSteinberg, 1.),
                ("Newsprint", Algorithm::Dots45, 5.),
                ("Etching", Algorithm::Lines45, 3.),
                ("Ordered grain", Algorithm::Bayer8, 2.),
            ] {
                if ui
                    .add_sized([ui.available_width(), 24.], egui::Button::new(name))
                    .on_hover_text("Apply to the current image with default ink and tone settings")
                    .clicked()
                {
                    let mut p = Params {
                        algorithm,
                        size,
                        ..Default::default()
                    };
                    p.output = self.params.output;
                    self.apply(p);
                }
            }
        }
        if browser::heading(
            ui,
            "saved styles",
            "Saved styles",
            self.saved_settings.len(),
            true,
            false,
        ) {
            self.user_settings(ui);
        }
    }
}

fn panel_button(ui: &mut Ui, hidden: &mut bool, left: bool) {
    let side = if left { "library" } else { "inspector" };
    let action = if *hidden { "Show" } else { "Hide" };
    let r = ui
        .add_sized([28., 26.], egui::Button::new("").frame_when_inactive(false))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("{action} {side}\nHide or restore panels  ⌘\\"));
    r.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{action} {side}"))
    });
    if r.clicked() {
        *hidden = !*hidden;
    }
    let rect = Rect::from_center_size(r.rect.center(), vec2(17., 13.));
    let color = ui.style().interact(&r).fg_stroke.color;
    ui.painter()
        .rect_stroke(rect, 2., Stroke::new(1.3, color), StrokeKind::Inside);
    let x = if left {
        rect.left() + 5.5
    } else {
        rect.right() - 5.5
    };
    ui.painter()
        .vline(x, rect.y_range(), Stroke::new(1., color));
    if !*hidden {
        ui.painter().rect_filled(
            Rect::from_center_size(
                pos2(x + if left { -2.7 } else { 2.7 }, rect.center().y),
                vec2(4., 11.),
            ),
            1.,
            color.gamma_multiply(0.55),
        );
    }
}

#[cfg(test)]
mod tests;
