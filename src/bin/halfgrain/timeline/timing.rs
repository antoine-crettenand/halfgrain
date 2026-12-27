mod mask;
mod outline;
mod placement;

use super::*;
use halfgrain::motion::TimingMap;
use placement::{Draft, FieldImport};

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Paint,
    Erase,
    Ramp,
    Move,
}

struct Gesture {
    origin: Pos2,
    previous: Pos2,
    initial: TimingMap,
    recorded: bool,
}

pub(crate) struct Tools {
    open: bool,
    editing: bool,
    overlay: bool,
    tool: Tool,
    radius: f64,
    softness: f64,
    gesture: Option<Gesture>,
    texture: Overlay,
    draft: Option<Draft>,
    loading: Option<FieldImport>,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            open: false,
            editing: false,
            overlay: true,
            tool: Tool::Paint,
            radius: 8.,
            softness: 50.,
            gesture: None,
            texture: Overlay::default(),
            draft: None,
            loading: None,
        }
    }
}

impl App {
    pub(crate) fn field_controls(&mut self, ui: &mut Ui) {
        if !self.commands_blocked()
            && self.history.is_none()
            && !ui.input(|i| i.pointer.primary_down())
        {
            self.prepare_mask();
        }
        let Some(doc) = self.store.current() else {
            return;
        };
        let mut field = doc.book.timeline.timing.clone();
        let frames = doc.book.timeline.frames;
        let tools = &mut self.studio.player.timing;
        let editing = tools.editing;
        let placing = tools.draft.is_some();
        let height = if tools.open {
            let rows = if placing {
                11.
            } else if editing {
                6.
            } else {
                3.
            };
            rows * (ui.spacing().interact_size.y + ui.spacing().item_spacing.y) + design::GAP
        } else {
            0.
        };
        egui::Panel::bottom("field")
            .exact_size(
                (height + design::CONTROL_HEIGHT).min((ui.available_height() * 0.7).max(30.)),
            )
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                tools.heading(ui, &mut field);
                if !tools.open {
                    return;
                }
                if let Some(draft) = &mut tools.draft {
                    if draft.ui(ui, &mut field, &mut self.workspace.mode) {
                        tools.draft = None;
                        ui.ctx().request_repaint();
                    }
                } else {
                    ui.add_enabled_ui(tools.loading.is_none(), |ui| {
                        tools.actions(ui, &mut field);
                        widgets::panel_scroll()
                            .id_salt("field controls")
                            .min_scrolled_height(0.)
                            .show(ui, |ui| tools.controls(ui, &mut field, frames));
                    });
                }
            });
        if !editing && tools.editing {
            self.workspace.mode = Preview::Dithered;
        }
        if field != doc.book.timeline.timing {
            self.update_field(ui, field, placing || !self.dragging);
        }
    }

    fn update_field(&mut self, ui: &Ui, field: TimingMap, record: bool) {
        let Some((doc, editor)) = self.store.editing() else {
            return;
        };
        if record {
            doc.book.history.record(
                history::Edit::Timeline(Box::new(doc.book.timeline.clone())),
                editor,
            );
        }
        doc.book.timeline.timing = field;
        let player = &mut self.studio.player;
        if !player.previewing() {
            player.seek(player.frame);
        }
        self.dragging = ui.input(|i| i.pointer.primary_down());
        self.request_preview();
    }

    pub(crate) fn editing_field(&mut self, ui: &Ui, sampling: bool) -> bool {
        let blocked = self.commands_blocked() || self.history.is_some();
        let visible = self.workspace.tab == workspace::Tab::Motion
            && !self.workspace.hide_left
            && self.timeline_visible();
        let tools = &mut self.studio.player.timing;
        if visible
            && tools.open
            && !blocked
            && !ui.ctx().text_edit_focused()
            && ui.input(|i| i.key_pressed(Key::Escape))
        {
            tools.editing = false;
            tools.loading = None;
            if let Some(draft) = tools.draft.take() {
                draft.cancel(&mut self.workspace.mode);
            }
            ui.ctx().request_repaint();
        }
        let on_canvas =
            visible && tools.open && !sampling && self.workspace.mode == Preview::Dithered;
        if !on_canvas {
            tools.editing = false;
        }
        let active = on_canvas
            && (tools.editing || tools.draft.is_some())
            && !blocked
            && self.workspace.preview_mode() == Preview::Dithered
            && !self.workspace.show_original(ui);
        if !active {
            tools.gesture = None;
        }
        active
    }

    pub(crate) fn field_canvas(&mut self, ui: &Ui, r: &egui::Response, area: Rect) {
        let Some(doc) = self.store.current() else {
            return;
        };
        let map = &doc.book.timeline.timing;
        let tools = &mut self.studio.player.timing;
        if let Some(draft) = &mut tools.draft {
            draft.canvas(ui, r, area, &mut tools.texture);
            return;
        }
        let mut field = map.clone();
        let record = tools.draw(ui, r, area, &mut field);
        tools.display(ui, r, area, &field);
        if &field != map {
            if let Some(stroke) = &mut tools.gesture {
                stroke.recorded = true;
            }
            self.update_field(ui, field, record);
        }
    }
}

impl Tools {
    fn heading(&mut self, ui: &mut Ui, field: &mut TimingMap) {
        let size = vec2(ui.available_width(), design::CONTROL_HEIGHT);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            let detail = if self.loading.is_some() {
                "Loading…"
            } else if let Some(draft) = &self.draft {
                if self.open {
                    draft.hint()
                } else {
                    "Place mask…"
                }
            } else if !self.open && field.is_empty() {
                "Empty"
            } else {
                ui.checkbox(&mut field.enabled, "Enabled")
                    .on_hover_text("Bypass the field without removing it.");
                ""
            };
            let (_, r) = ui.allocate_exact_size(
                vec2(ui.available_width(), design::CONTROL_HEIGHT),
                Sense::click(),
            );
            if r.clicked() {
                self.open = !self.open;
                self.editing &= self.open;
                ui.ctx().request_repaint();
            }
            widgets::paint_heading(
                ui,
                &r,
                "Field",
                detail,
                self.open,
                widgets::Heading::Browser(field.active() && !self.open),
            );
            r.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, true, self.open, "Field")
            });
            r.on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(
                    "Draw or import a field to vary timing, motion or macros across the picture.",
                );
        });
    }

    fn actions(&mut self, ui: &mut Ui, field: &mut TimingMap) {
        ui.horizontal(|ui| {
            let side = design::CONTROL_HEIGHT;
            let gap = design::BUTTON_GAP;
            ui.spacing_mut().button_padding.x = gap;
            ui.spacing_mut().item_spacing.x = gap;
            ui.spacing_mut().interact_size.x = side;

            let editing = self.editing;
            let compact = ui.available_width() < 214.;
            let pair = ui.available_width() - side - 2. * gap;
            let width = if editing {
                (pair - side - gap) / 2.
            } else {
                (pair - 36.) / 2.
            };
            let (icon, label, hint) = if editing {
                (Icon::Done, "Done", "Finish drawing (Esc)")
            } else {
                (
                    Icon::Edit,
                    "Draw",
                    "Draw on the picture. Right-drag to pan.",
                )
            };
            if ui
                .add_sized(
                    [width, side],
                    egui::Button::new((icon.atom(), label)).selected(editing),
                )
                .on_hover_text(hint)
                .clicked()
            {
                self.editing = !editing;
                ui.ctx().request_repaint();
            }

            let import = if editing {
                ui.add_sized(
                    [width, side],
                    egui::Checkbox::new(&mut self.overlay, "Overlay"),
                )
                .on_hover_text("Show the field in amber while drawing.");
                ui.add_sized([side, side], egui::Button::new(Icon::Import.atom()))
            } else {
                ui.add_sized(
                    [pair - width, side],
                    egui::Button::new(Icon::Import.toolbar_label("Import mask…", compact)),
                )
            };
            import.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, import.enabled(), "Import mask")
            });
            if import
                .on_hover_text(
                    "Import an image as a mask. Place it on the picture or trace its outline.",
                )
                .clicked()
                && let Some(path) = image_only_dialog().set_title("Import mask").pick_file()
            {
                self.import(ui.ctx(), field, path);
            }

            let clear = ui.add_enabled(
                !field.is_empty(),
                egui::Button::new(Icon::Trash.atom()).min_size(Vec2::splat(side)),
            );
            clear.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, clear.enabled(), "Clear field")
            });
            if clear
                .on_hover_text("Clear the field and keep its timing settings.")
                .on_disabled_hover_text("The field is empty.")
                .clicked()
            {
                field.clear();
            }
        });
    }

    fn controls(&mut self, ui: &mut Ui, field: &mut TimingMap, frames: usize) {
        ui.spacing_mut().button_padding.x = design::BUTTON_GAP;
        if self.editing {
            widgets::segments_with_help(
                ui,
                &mut self.tool,
                &[
                    (Tool::Paint, "Paint"),
                    (Tool::Erase, "Erase"),
                    (Tool::Ramp, "Ramp"),
                    (Tool::Move, "Move"),
                ],
                Some(|tool| match tool {
                    Tool::Paint => "Paint the field on the picture.",
                    Tool::Erase => "Remove part of the field.",
                    Tool::Ramp => {
                        "Drag from zero to full strength to replace the field with a gradient."
                    }
                    Tool::Move => "Drag the whole field. Areas outside the picture are cropped.",
                }),
            );
            ui.add_enabled_ui(matches!(self.tool, Tool::Paint | Tool::Erase), |ui| {
                control(
                    ui,
                    "Radius",
                    &mut self.radius,
                    1.0..=50.,
                    8.,
                    "%",
                    "Brush radius as a share of the shorter side.",
                );
                control(
                    ui,
                    "Softness",
                    &mut self.softness,
                    0.0..=100.,
                    50.,
                    "%",
                    "Feather the edge of the brush.",
                );
            });
        }
        let span = frames.saturating_sub(1).min(360) as f64;
        let mut delay = f64::from(field.delay);
        control(
            ui,
            "Delay",
            &mut delay,
            -span..=span,
            0.,
            " f",
            "Delay keyed animation and motion in painted areas. Negative values run ahead.",
        );
        field.delay = delay.round() as i32;
        control(
            ui,
            "Phase",
            &mut field.phase,
            -360.0..=360.,
            90.,
            "°",
            "Shift the motion cycle in painted areas. 180° is half a cycle.",
        );
    }

    fn draw(&mut self, ui: &Ui, r: &egui::Response, area: Rect, field: &mut TimingMap) -> bool {
        let (down, origin, pos) = ui.input(|i| {
            (
                i.pointer.primary_down(),
                i.pointer.press_origin(),
                i.pointer.interact_pos(),
            )
        });
        let normalized = |p: Pos2| {
            ((p - area.min) / area.size())
                .clamp(Vec2::ZERO, Vec2::splat(1.))
                .to_pos2()
        };
        if self.gesture.is_none()
            && ((down && r.is_pointer_button_down_on()) || r.clicked())
            && let Some(p) = origin
                .or(pos)
                .filter(|p| r.rect.intersect(area).contains(*p))
        {
            let origin = normalized(p);
            self.gesture = Some(Gesture {
                origin,
                previous: origin,
                initial: field.clone(),
                recorded: false,
            });
        }
        let Some(stroke) = &mut self.gesture else {
            return false;
        };
        let record = !stroke.recorded;
        if let Some(at) = pos.map(normalized)
            && (record || at != stroke.previous)
        {
            let aspect = area.aspect_ratio();
            match self.tool {
                Tool::Paint | Tool::Erase => field.paint(
                    stroke.previous.into(),
                    at.into(),
                    aspect,
                    self.radius as f32 / 100.,
                    self.softness as f32 / 100.,
                    self.tool == Tool::Erase,
                ),
                Tool::Ramp => {
                    if at == stroke.origin {
                        *field = stroke.initial.clone();
                    } else {
                        field.gradient(stroke.origin.into(), at.into(), aspect);
                    }
                }
                Tool::Move => {
                    *field = stroke.initial.clone();
                    field.translate((at - stroke.origin).into());
                }
            }
            stroke.previous = at;
        }
        if !down {
            self.gesture = None;
        }
        record
    }

    fn display(&mut self, ui: &Ui, r: &egui::Response, area: Rect, field: &TimingMap) {
        let painter = ui.painter().with_clip_rect(r.rect.intersect(area));
        if self.overlay {
            self.texture.show(ui, &painter, area, field, false);
        }
        if let Some(at) = r.hover_pos().filter(|p| area.contains(*p)) {
            ui.ctx().set_cursor_icon(if self.tool == Tool::Move {
                egui::CursorIcon::Move
            } else {
                egui::CursorIcon::Crosshair
            });
            if matches!(self.tool, Tool::Paint | Tool::Erase) {
                let radius = area.size().min_elem() * self.radius as f32 / 100.;
                painter.circle_stroke(at, radius, Stroke::new(3., Color32::from_black_alpha(175)));
                painter.circle_stroke(at, radius, Stroke::new(1., Color32::WHITE));
            }
        }
        if self.tool == Tool::Ramp
            && let Some(stroke) = &self.gesture
        {
            let line =
                [stroke.origin, stroke.previous].map(|p| area.min + area.size() * p.to_vec2());
            painter.line_segment(line, Stroke::new(3., Color32::from_black_alpha(175)));
            painter.line_segment(line, Stroke::new(1., Color32::WHITE));
            painter.circle(line[0], 4., Color32::BLACK, Stroke::new(1., Color32::WHITE));
            painter.circle(line[1], 4., Color32::WHITE, Stroke::new(1., Color32::BLACK));
        }
    }
}

#[derive(Default)]
struct Overlay(Option<(TimingMap, TextureHandle)>);

impl Overlay {
    fn show(
        &mut self,
        ui: &Ui,
        painter: &egui::Painter,
        area: Rect,
        field: &TimingMap,
        mask_only: bool,
    ) {
        if mask_only {
            painter.rect_filled(area, 0., Color32::BLACK);
        }
        if field.is_empty() {
            return;
        }
        if self
            .0
            .as_ref()
            .is_none_or(|(cached, _)| cached.pixels() != field.pixels())
        {
            let pixels = field
                .pixels()
                .iter()
                .map(|&v| Color32::from_white_alpha(v))
                .collect();
            let image = egui::ColorImage::new([TimingMap::SIDE; 2], pixels);
            if let Some((cached, texture)) = &mut self.0 {
                texture.set(image, TextureOptions::LINEAR);
                *cached = field.clone();
            } else {
                let texture = ui
                    .ctx()
                    .load_texture("Field", image, TextureOptions::LINEAR);
                self.0 = Some((field.clone(), texture));
            }
        }
        if let Some((_, texture)) = &self.0 {
            let tint = if mask_only {
                Color32::WHITE
            } else {
                ui.visuals().selection.bg_fill.gamma_multiply(0.5)
            };
            painter.image(texture.id(), area, FULL_UV, tint);
        }
    }
}

fn control(
    ui: &mut Ui,
    label: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    default: f64,
    unit: &str,
    hint: &str,
) {
    ui.horizontal(|ui| {
        if widgets::row_label(ui, label, 64.)
            .on_hover_text(hint)
            .double_clicked()
        {
            *value = default;
        }
        widgets::slider_body(ui, value, range, 1., default, unit);
    });
}
