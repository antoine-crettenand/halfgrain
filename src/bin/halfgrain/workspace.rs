use super::*;

const TOOLBAR_FEEDBACK_WIDTH: f32 = 1220.;

#[derive(Default, PartialEq, Clone, Copy)]
pub(super) enum Preview {
    Original,
    Adjusted,
    Split,
    #[default]
    Dithered,
}

#[derive(Default, Clone, Copy, PartialEq, Hash, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum Tab {
    #[default]
    Patterns,
    Palettes,
    Motion,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Workspace {
    pub(super) timeline_open: bool,
    #[serde(skip)]
    pub(super) feedback: history::Feedback,
    #[serde(skip)]
    pub(super) mode: Preview,
    #[serde(skip)]
    pub(super) holding_adjusted: bool,
    pub(super) tab: Tab,
    #[serde(skip)]
    pub(super) styles: Option<styles::Styles>,
    #[serde(skip)]
    pub(super) library_tab: Option<styles::Collection>,
    pub(super) hide_left: bool,
    pub(super) hide_right: bool,
    previous_panels: Option<(bool, bool)>,
    #[serde(skip)]
    pub(super) fit_insets: Vec2,
    #[serde(skip)]
    pub(super) zoom: f32,
    #[serde(skip)]
    pub(super) unit: f32,
    #[serde(skip)]
    pub(super) zoom_by: Option<f32>,
    #[serde(skip)]
    pub(super) split: Option<f32>,
}

impl Workspace {
    pub(super) fn preview_mode(&self) -> Preview {
        if self.holding_adjusted {
            Preview::Adjusted
        } else {
            self.mode
        }
    }

    pub(super) fn show_original(&self, ui: &Ui) -> bool {
        self.preview_mode() == Preview::Original
            || (ui.input(|i| i.key_down(Key::O) && !i.modifiers.command)
                && !ui.ctx().text_edit_focused())
    }
}

impl App {
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        let blocked = self.commands_blocked() || ctx.text_edit_focused();
        // Only start a temporary preview on an unmodified press. Releasing
        // Command after Select All must not switch the canvas.
        let holding_adjusted = !blocked
            && ctx.input_mut(|i| {
                i.focused
                    && i.modifiers.is_none()
                    && i.key_down(Key::A)
                    && (self.workspace.holding_adjusted || i.consume_key(Modifiers::NONE, Key::A))
            });
        if holding_adjusted != self.workspace.holding_adjusted {
            self.set_adjusted_hold(holding_adjusted);
        }
        if blocked {
            return;
        }
        let shift = Modifiers::COMMAND | Modifiers::SHIFT;
        for (modifiers, key, command) in [
            (shift, Key::S, Command::Save(SaveMode::Embedded)),
            (
                shift,
                Key::Z,
                Command::Edit(EditAction::History(Step::Forward)),
            ),
            (Modifiers::COMMAND, Key::S, Command::Save(SaveMode::Current)),
            (
                Modifiers::COMMAND,
                Key::K,
                Command::Edit(EditAction::Capture),
            ),
            (Modifiers::COMMAND, Key::O, Command::Open),
            (Modifiers::COMMAND, Key::E, Command::Export),
            (
                Modifiers::COMMAND,
                Key::Num0,
                Command::View(ViewAction::Fit),
            ),
            (
                Modifiers::COMMAND,
                Key::Num1,
                Command::View(ViewAction::ActualSize),
            ),
            (
                Modifiers::COMMAND,
                Key::Y,
                Command::Edit(EditAction::History(Step::Forward)),
            ),
            (
                Modifiers::COMMAND,
                Key::Z,
                Command::Edit(EditAction::History(Step::Back)),
            ),
        ] {
            if ctx.input_mut(|i| i.consume_key(modifiers, key)) {
                self.dispatch(ctx, command);
                return;
            }
        }
        self.canvas_shortcuts(ctx);
    }

    fn canvas_shortcuts(&mut self, ctx: &egui::Context) {
        let cmd = |key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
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
    }

    pub(super) fn open_images(&self) {
        if let Some(paths) = open_dialog().pick_files() {
            self.worker.open(paths);
        }
    }
    pub(super) fn fit_canvas(&mut self) {
        self.view = None;
        self.workspace.fit_insets = Vec2::ZERO;
    }

    pub(super) fn actual_size(&mut self, ctx: &egui::Context) {
        let unit = self.workspace.unit;
        let unit = if unit > 0. { unit } else { 1. };
        self.view = Some((1. / ctx.pixels_per_point() / unit, Vec2::INFINITY));
    }

    pub(super) fn top_bar(&mut self, ui: &mut Ui) {
        if !self.workspace.hide_left || !self.workspace.hide_right {
            self.workspace.previous_panels = None;
        }
        let button_width = if ui.available_width() < 900. {
            64.
        } else {
            76.
        };
        let width = 3. * button_width + 2. * design::SEGMENT_GAP;
        let wing = (ui.available_width() - width) / 2. - ui.spacing().item_spacing.x;
        ui.spacing_mut().interact_size.y = design::CONTROL_HEIGHT;
        ui.spacing_mut().button_padding.x = design::GAP;
        ui.horizontal(|ui| {
            ui.set_height(28.);
            let (_, left) = ui.allocate_space(vec2(wing, 28.));
            self.toolbar_actions(&mut ui.new_child(egui::UiBuilder::new().max_rect(left)));
            ui.allocate_ui_with_layout(
                vec2(width, design::CONTROL_HEIGHT),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    segments(
                        ui,
                        &mut self.workspace.mode,
                        &[
                            (Preview::Original, "Original"),
                            (Preview::Split, "Split"),
                            (Preview::Dithered, "Dithered"),
                        ],
                    );
                },
            )
            .response
            .on_hover_text("Hold O for the original or A for the image before dithering. Drag the split line to compare.");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = design::BUTTON_GAP;
                panel_button(ui, &mut self.workspace.hide_right, false);
                let export = widgets::export_button(ui, "Export…");
                if ui
                    .add_enabled(self.doc().is_some(), export)
                    .on_hover_text("Export  ⌘E")
                    .clicked()
                {
                    self.dispatch(ui.ctx(), Command::Export);
                }
                ui.separator();
                if ui
                    .add(widgets::segment(
                        self.view.is_none(),
                        (Icon::Fit.atom(), "Fit"),
                    ))
                    .on_hover_text("Fit to canvas  ⌘0")
                    .clicked()
                {
                    self.dispatch(ui.ctx(), Command::View(ViewAction::Fit));
                }
                if ui
                    .add(widgets::segment(
                        self.view.is_some()
                            && (self.workspace.zoom * ui.ctx().pixels_per_point() - 1.).abs()
                                < 0.001,
                        "100%",
                    ))
                    .on_hover_text("Actual pixels  ⌘1")
                    .clicked()
                {
                    self.dispatch(ui.ctx(), Command::View(ViewAction::ActualSize));
                }
            });
        });
    }

    fn toolbar_actions(&mut self, ui: &mut Ui) {
        let compact = ui.available_width() < 420.;
        ui.spacing_mut().item_spacing.x = design::BUTTON_GAP;
        if compact {
            ui.spacing_mut().item_spacing.x = design::SEGMENT_GAP;
            ui.spacing_mut().button_padding.x = design::BUTTON_GAP;
            if ui.available_width() < 320. {
                ui.spacing_mut().button_padding.x = design::SEGMENT_GAP;
                ui.style_mut().override_text_style = Some(egui::TextStyle::Small);
            }
        }
        panel_button(ui, &mut self.workspace.hide_left, true);
        self.project_menu(ui, compact);
        let library = egui::Button::new(Icon::Library.toolbar_label("Library", compact))
            .frame_when_inactive(false);
        if ui
            .add_enabled(self.doc().is_some(), library)
            .on_hover_text("Browse style presets, my styles and project variations")
            .clicked()
        {
            self.dispatch(ui.ctx(), Command::View(ViewAction::Library));
        }
        let open = self.timeline_visible();
        let timeline = Icon::Timeline.toolbar_label("Timeline", compact);
        if ui
            .add_enabled(self.doc().is_some(), widgets::segment(open, timeline))
            .on_hover_text(if open {
                "Hide timeline"
            } else {
                "Show timeline"
            })
            .clicked()
        {
            self.dispatch(ui.ctx(), Command::View(ViewAction::Timeline));
        }
        ui.separator();
        self.history_buttons(ui);
        if ui.ctx().content_rect().width() >= TOOLBAR_FEEDBACK_WIDTH {
            self.workspace.feedback.show(ui);
        }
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
                let (rect, _) = ui.allocate_exact_size(vec2(14., 14.), Sense::hover());
                Icon::Zoom.paint(ui.painter(), rect.center(), ui.visuals().weak_text_color());
                ui.small(format!(
                    "{:.0}%",
                    self.workspace.zoom * ui.ctx().pixels_per_point() * 100.
                ));
            }
            if ui.ctx().content_rect().width() < TOOLBAR_FEEDBACK_WIDTH {
                let width = (ui.available_width() - 275.).clamp(0., 250.);
                ui.allocate_ui(vec2(width, 18.), |ui| self.workspace.feedback.show(ui));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.preview_status(ui);
                self.quality_menu(ui);
                let status = self.preview.error().unwrap_or(&self.status);
                if !status.is_empty() {
                    ui.separator();
                    ui.add(egui::Label::new(egui::RichText::new(status).small()).truncate())
                        .on_hover_text(status);
                }
            });
        });
    }

    fn preview_status(&self, ui: &mut Ui) {
        let updating = self.preview.pending() || self.dragging;
        let busy = updating || self.exporting;
        if busy {
            ui.add(egui::Spinner::new().size(12.));
        }
        ui.small(if self.exporting {
            "Exporting"
        } else if updating {
            "Rendering"
        } else if self.preview.frame().is_some() {
            "Preview ready"
        } else {
            "Idle"
        });
        ui.separator();
    }

    fn quality_menu(&mut self, ui: &mut Ui) {
        let label = egui::RichText::new(format!("Preview: {}", self.preview.quality().label()));
        let mut quality = self.preview.quality();
        ui.spacing_mut().button_padding.y = 0.;
        ui.spacing_mut().interact_size.y = 16.;
        ui.menu_button((Icon::Preview.atom(), label.small()), |ui| {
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
}

fn panel_button(ui: &mut Ui, hidden: &mut bool, left: bool) {
    let side = if left { "library" } else { "inspector" };
    let action = if *hidden { "Show" } else { "Hide" };
    let r = ui
        .add_sized(
            [design::PANEL_BUTTON_WIDTH, design::CONTROL_HEIGHT],
            egui::Button::new("").frame_when_inactive(false),
        )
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
