use super::*;
use halfgrain::motion::{Clip, Timeline};
const MAX_FRAMES: usize = 36_000;

#[derive(Clone, Copy)]
enum Drag {
    Start,
    End,
    Preview,
}

pub(crate) struct Import {
    drag: Option<(Drag, f32)>,
    target: Option<u64>,
    clip: Clip,
    total: usize,
    texture: Option<TextureHandle>,
    error: Option<String>,
    loading: Option<u64>,
    desired: usize,
    requested: Option<usize>,
}
fn timecode(frame: usize, fps: usize) -> String {
    let ms = (frame * 1000 + fps / 2) / fps;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        ms / 3600000,
        ms / 60000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}
fn parse_time(text: &str, fps: usize) -> Option<f64> {
    let parts: Vec<_> = text.trim().split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut seconds = 0.;
    for (i, part) in parts.iter().enumerate() {
        let n = part.parse::<f64>().ok()?;
        if !n.is_finite()
            || n < 0.
            || (i > 0 && n >= 60.)
            || (i + 1 < parts.len() && n.fract() != 0.)
        {
            return None;
        }
        seconds = seconds * 60. + n;
    }
    Some((seconds * fps as f64).round())
}
fn time_input(
    ui: &mut Ui,
    label: &str,
    value: &mut usize,
    min: usize,
    max: usize,
    fps: usize,
) -> bool {
    ui.weak(label);
    ui.add(
        egui::DragValue::new(value)
            .update_while_editing(false)
            .range(min..=max)
            .speed(1.)
            .custom_formatter(move |v, _| timecode(v as usize, fps))
            .custom_parser(move |s| parse_time(s, fps)),
    )
    .on_hover_text("Drag by frame or enter seconds or hh:mm:ss.sss.")
    .changed()
}

impl Import {
    pub(crate) fn new(path: PathBuf, target: Option<u64>, fps: usize, total: usize) -> Self {
        Self {
            drag: None,
            target,
            clip: Clip {
                path,
                fps,
                first: 0,
                end: total.min(MAX_FRAMES),
            },
            total,
            texture: None,
            error: None,
            loading: None,
            desired: 0,
            requested: None,
        }
    }
    pub(crate) fn restore_range(&mut self, docs: &[Doc]) {
        if let Some(d) = docs.iter().find(|d| Some(d.id) == self.target)
            && let Some(c) = &d.book.timeline.clip
            && c.path == self.clip.path
            && c.fps == self.clip.fps
            && c.end <= self.total
        {
            self.clip = c.clone();
            self.desired = c.first;
        }
    }
    pub(crate) fn poster(
        &mut self,
        id: u64,
        result: files::Result<egui::ColorImage>,
        ctx: &egui::Context,
    ) {
        if self.loading != Some(id) {
            return;
        }
        self.loading = None;
        if self.requested != Some(self.desired) {
            return;
        }
        match result {
            Ok(image) => {
                self.texture =
                    Some(ctx.load_texture("Import frame", image, TextureOptions::LINEAR));
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn header(&self, ui: &mut Ui, trimming: bool) {
        ui.horizontal(|ui| {
            ui.heading(if trimming {
                "Trim video"
            } else {
                "Import video"
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let details = ui.button("Details");
                popup(&details, 286., |ui| {
                    ui.strong("Linked video");
                    ui.add(egui::Label::new(self.clip.path.display().to_string()).wrap());
                    ui.weak(format!(
                        "{}  ·  {} fps  ·  {} frames",
                        timecode(self.total, self.clip.fps),
                        self.clip.fps,
                        self.total
                    ));
                    ui.separator();
                    ui.label("Keep the source file in place after import.");
                    ui.label(
                        "Enter seconds or hh:mm:ss.sss. The end time is the first frame left out.",
                    );
                });
                ui.add(
                    egui::Label::new(egui::RichText::new(files::stem(&self.clip.path)).weak())
                        .truncate(),
                );
            });
        });
    }

    fn preview(&self, ui: &mut Ui, height: f32) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let pen = ui.painter();
        pen.rect_filled(rect, design::CONTROL, Color32::BLACK);
        if let Some(tex) = &self.texture {
            let size = tex.resolution_vec2();
            let scale = (rect.width() / size.x).min(rect.height() / size.y);
            pen.image(
                tex.id(),
                Rect::from_center_size(rect.center(), size * scale),
                FULL_UV,
                Color32::WHITE,
            );
        }
        let badge = Rect::from_min_size(rect.left_bottom() + vec2(8., -29.), vec2(104., 21.));
        pen.rect_filled(badge, design::CHIP, Color32::from_black_alpha(180));
        pen.text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            format!("Frame {}", self.desired + 1),
            egui::FontId::monospace(design::SMALL),
            Color32::WHITE,
        );
        if self.loading.is_some() || self.requested != Some(self.desired) {
            egui::Spinner::new().paint_at(
                ui,
                Rect::from_center_size(rect.right_bottom() - vec2(19., 19.), Vec2::splat(16.)),
            );
        }
    }

    fn seek(&mut self, drag: Drag, frame: usize) {
        let c = &mut self.clip;
        self.desired = match drag {
            Drag::Start => {
                c.first = frame.min(self.total - 2);
                c.end = c.end.clamp(c.first + 2, c.first + MAX_FRAMES);
                c.first
            }
            Drag::End => {
                c.end = frame.clamp(2, self.total);
                c.first = c.first.clamp(c.end.saturating_sub(MAX_FRAMES), c.end - 2);
                c.end - 1
            }
            Drag::Preview => frame.clamp(c.first, c.end - 1),
        };
    }

    fn trim_bar(&mut self, ui: &mut Ui) {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click_and_drag());
        let range = rect.x_range().shrink(12.);
        let total = self.total as f32;
        let x = |frame: usize| egui::lerp(range, frame as f32 / total);
        let hit = |pos: Pos2| {
            let start = x(self.clip.first);
            let end = x(self.clip.end);
            if pos.x <= start {
                Drag::Start
            } else if pos.x >= end {
                Drag::End
            } else {
                Drag::Preview
            }
        };
        let hover = response.hover_pos().map(hit);
        if (response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down())
            || response.clicked()
            || response.drag_stopped_by(egui::PointerButton::Primary))
            && let Some(pos) = response.interact_pointer_pos()
        {
            let (drag, offset) = *self.drag.get_or_insert_with(|| {
                let drag = hit(pos);
                let offset = match drag {
                    Drag::Start => x(self.clip.first) - pos.x,
                    Drag::End => x(self.clip.end) - pos.x,
                    Drag::Preview => 0.,
                };
                (drag, if offset.abs() <= 12. { offset } else { 0. })
            });
            let frame = egui::remap_clamp(pos.x + offset, range, 0.0..=total);
            let frame = match drag {
                Drag::Preview => frame.floor() as usize,
                Drag::Start => (frame.round() as usize).min(self.clip.end - 2),
                Drag::End => (frame.round() as usize).max(self.clip.first + 2),
            };
            self.seek(drag, frame);
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.drag = None;
        }
        let cursor = match self.drag.map(|(drag, _)| drag).or(hover) {
            Some(Drag::Preview) => egui::CursorIcon::Crosshair,
            _ => egui::CursorIcon::ResizeHorizontal,
        };
        response
            .on_hover_cursor(cursor)
            .on_hover_text("Drag the handles to trim. Scrub inside the selection to preview.");
        let pen = ui.painter();
        let accent = ui.visuals().selection.bg_fill;
        let start = x(self.clip.first);
        let end = x(self.clip.end);
        let band = rect.shrink2(vec2(0., 4.));
        pen.rect_filled(band, design::CHIP, ui.visuals().extreme_bg_color);
        let selection = Rect::from_x_y_ranges(start..=end, band.y_range());
        pen.rect_filled(selection, 0., accent.gamma_multiply(0.22));
        for i in 1..40 {
            let tick = egui::lerp(range, i as f32 / 40.);
            let height = if i % 5 == 0 { 9. } else { 4. };
            pen.vline(
                tick,
                band.bottom() - height..=band.bottom(),
                ui.visuals().widgets.noninteractive.fg_stroke,
            );
        }
        pen.rect_stroke(selection, 0., Stroke::new(1., accent), StrokeKind::Inside);
        for at in [start - 6., end + 6.] {
            let handle = Rect::from_center_size(pos2(at, rect.center().y), vec2(12., 30.));
            pen.rect_filled(handle, design::CHIP, accent);
            pen.vline(
                at,
                handle.top() + 9.0..=handle.bottom() - 9.,
                ui.visuals().selection.stroke,
            );
        }
        let playhead = egui::lerp(range, (self.desired as f32 + 0.5) / total);
        pen.vline(
            playhead,
            rect.y_range(),
            Stroke::new(1.5, ui.visuals().strong_text_color()),
        );
    }

    fn trim_controls(&mut self, ui: &mut Ui) {
        self.trim_bar(ui);
        ui.horizontal(|ui| {
            let fps = self.clip.fps;
            let mut start = self.clip.first;
            let mut end = self.clip.end;
            if time_input(ui, "Start", &mut start, 0, self.total - 2, fps) {
                self.seek(Drag::Start, start);
            }
            ui.add_space(8.);
            if time_input(ui, "End", &mut end, 2, self.total, fps) {
                self.seek(Drag::End, end);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.total <= MAX_FRAMES {
                    let trimmed = self.clip.first != 0 || self.clip.end != self.total;
                    if ui
                        .add_enabled(trimmed, egui::Button::new("Full clip"))
                        .clicked()
                    {
                        self.clip.first = 0;
                        self.clip.end = self.total;
                        self.desired = 0;
                    }
                } else {
                    ui.small("36,000 frames max");
                }
            });
        });
    }
}
impl App {
    pub(crate) fn import_ui(&mut self, ctx: &egui::Context) {
        let Some(state) = self.studio.imports.front_mut() else {
            return;
        };
        let mut accept = false;
        let mut cancel = false;
        let target = state
            .target
            .and_then(|id| self.store.docs().iter().find(|d| d.id == id));
        let trimming = target
            .and_then(|d| d.book.timeline.clip.as_ref())
            .is_some_and(|c| c.path == state.clip.path);
        let last_key = target.and_then(|d| d.book.timeline.last_key());
        let frame = egui::Frame::window(&ctx.global_style())
            .inner_margin(design::DIALOG_PADDING)
            .corner_radius(design::DIALOG)
            .fill(ctx.global_style().visuals.panel_fill);
        let modal = egui::Modal::new(egui::Id::unique("video trim"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(520.);
                ui.spacing_mut().item_spacing.y = design::DIALOG_GAP;
                state.header(ui, trimming);
                state.preview(ui, (ctx.content_rect().height() - 250.).clamp(106., 292.5));
                inspector::parameter_frame(ui).show(ui, |ui| state.trim_controls(ui));
                let n = state.clip.end - state.clip.first;
                let conflict = last_key.is_some_and(|key| key >= n);
                if conflict {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        "Select a longer range to include the existing keys.",
                    );
                }
                if let Some(message) = &state.error {
                    ui.colored_label(ui.visuals().error_fg_color, message);
                }
                design::action_row(ui, |ui| {
                    let fps = state.clip.fps;
                    ui.strong(format!("{:.3} s", n as f64 / fps as f64));
                    ui.weak(format!("·  {n} frames  ·  {fps} fps"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let action = if trimming { "Apply trim" } else { "Import" };
                        let accent = ui.visuals().selection;
                        let button = egui::Button::new(
                            egui::RichText::new(action)
                                .color(accent.stroke.color)
                                .strong(),
                        )
                        .fill(accent.bg_fill)
                        .min_size(vec2(96., design::ACTION_HEIGHT));
                        accept = ui.add_enabled(!conflict, button).clicked();
                        cancel = ui
                            .add_sized(
                                [72., design::ACTION_HEIGHT],
                                egui::Button::new("Cancel").frame_when_inactive(false),
                            )
                            .clicked();
                    });
                });
            });
        if accept {
            let import = self.studio.imports.pop_front().unwrap();
            let clip = import.clip;
            let frames = clip.end - clip.first;
            let fps = clip.fps;
            if let Some(id) = import.target {
                let Some(i) = self.store.docs().iter().position(|d| d.id == id) else {
                    return;
                };
                self.select(i);
                let Some((doc, editor)) = self.store.editing() else {
                    return;
                };
                let book = &mut doc.book;
                let t = &mut book.timeline;
                book.history
                    .record(history::Edit::Timeline(Box::new(t.clone())));
                editor.redo.clear();
                t.clip = Some(clip);
                t.frames = frames;
                t.start_frame = 0;
                t.fps = fps;
                self.studio.player = Player {
                    open: true,
                    preview: true,
                    ..Default::default()
                };
                self.request_preview();
            } else {
                self.worker.open_movie(Timeline {
                    clip: Some(clip),
                    frames,
                    fps,
                    ..Default::default()
                });
            }
        } else if cancel || modal.should_close() {
            self.studio.imports.pop_front();
        } else if state.loading.is_none() && state.requested != Some(state.desired) {
            self.studio.poster_id += 1;
            let id = self.studio.poster_id;
            state.loading = Some(id);
            state.requested = Some(state.desired);
            let mut frame = state.clip.clone();
            frame.first = state.desired;
            self.worker.poster(frame, id);
        }
    }
}

pub(super) fn clip_settings(ui: &mut Ui, player: &mut Player, timeline: &mut Cow<'_, Timeline>) {
    if let Some(clip) = &timeline.clip {
        ui.separator();
        ui.strong("Video source");
        ui.add(
            egui::Label::new(clip.path.file_name().unwrap_or_default().to_string_lossy())
                .truncate(),
        )
        .on_hover_text(clip.path.display().to_string());
        if ui.button("Unlink video").clicked() {
            timeline.to_mut().clip = None;
            player.original = None;
            player.playing = false;
            player.preview = false;
            player.frame = 0;
            ui.close();
        }
    }
}

pub(super) fn controls(
    ui: &mut Ui,
    player: &mut Player,
    timeline: &Timeline,
    worker: &Worker,
    id: u64,
) {
    if let Some(clip) = &timeline.clip {
        if ui
            .button((Icon::Trim.atom(), "Trim…"))
            .on_hover_text(clip.path.display().to_string())
            .clicked()
        {
            player.playing = false;
            worker.probe(clip.path.clone(), id);
        }
        if ui.available_width() > 140. {
            ui.monospace(timecode(clip.first + player.frame, clip.fps));
        }
    } else if ui
        .button((Icon::Video.atom(), "Video input…"))
        .on_hover_text("Fit a video range to the current canvas")
        .clicked()
        && let Some(path) = rfd::FileDialog::new()
            .add_filter("Video", VIDEO_TYPES)
            .pick_file()
    {
        player.playing = false;
        worker.probe(path, id);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trim_handles_keep_the_grab_offset_and_scrubbing_preserves_the_range() {
        let ctx = egui::Context::default();
        let mut import = Import::new("clip.mov".into(), None, 25, 100);
        let draw = |state: &mut Import, events| {
            let mut origin = Pos2::ZERO;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.set_width(424.);
                    origin = ui.next_widget_position() + vec2(12., 16.);
                    state.trim_bar(ui);
                },
            );
            output.textures_delta.clear();
            origin
        };
        let origin = draw(&mut import, vec![]);
        let press = |x, pressed| egui::Event::PointerButton {
            pos: origin + vec2(x, 0.),
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        for (from, to, first, end) in [
            (-6., 74., 20, 100),
            (406., 326., 20, 80),
            (72., 72., 20, 80),
            (200., 240., 20, 80),
        ] {
            draw(
                &mut import,
                vec![
                    egui::Event::PointerMoved(origin + vec2(from, 0.)),
                    press(from, true),
                ],
            );
            draw(
                &mut import,
                vec![egui::Event::PointerMoved(origin + vec2(to, 0.))],
            );
            draw(&mut import, vec![press(to, false)]);
            assert_eq!((import.clip.first, import.clip.end), (first, end));
        }
        assert_eq!(import.desired, 60);
    }

    #[test]
    fn long_imports_preserve_the_frame_limit_and_exclusive_end() {
        let mut state = Import::new("long.mov".into(), None, 30, 90000);
        state.seek(Drag::End, 90000);
        assert_eq!(state.clip.first, 54000);
        assert_eq!(state.desired, 89999);
        state.seek(Drag::Start, 89999);
        assert_eq!((state.clip.first, state.clip.end), (89998, 90000));
        state.seek(Drag::Start, 0);
        assert_eq!(state.clip.end, MAX_FRAMES);
    }

    #[test]
    fn timecodes_roundtrip_at_timeline_rates() {
        for fps in [1, 10, 24, 25, 30, 60, 120] {
            for tick in [0, 1, 19, 600, 36000, 500003] {
                assert_eq!(parse_time(&timecode(tick, fps), fps), Some(tick as f64));
            }
        }
        assert_eq!(parse_time("1:03.500", 24), Some(1524.));
        for invalid in ["", "-1", "0:60", "2:3:4:5", "nan"] {
            assert!(parse_time(invalid, 24).is_none());
        }
    }

    #[test]
    fn only_the_current_poster_can_replace_the_preview() {
        let ctx = egui::Context::default();
        let mut import = Import::new("clip.mov".into(), None, 24, 120);
        import.loading = Some(2);
        import.requested = Some(0);
        import.poster(1, Err("stale".into()), &ctx);
        assert_eq!(import.loading, Some(2));
        import.poster(2, Err("decode failed".into()), &ctx);
        assert_eq!(import.error.as_deref(), Some("decode failed"));
        import.loading = Some(3);
        import.poster(
            3,
            Ok(egui::ColorImage::filled([3, 2], Color32::BLACK)),
            &ctx,
        );
        assert!(import.error.is_none());
        assert_eq!(import.texture.unwrap().resolution(), [3, 2]);
    }
}
