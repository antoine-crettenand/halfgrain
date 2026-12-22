mod export;
mod import;
mod tracks;
mod transport;

use super::*;
use halfgrain::engine::temporal::MotionKind;
use halfgrain::motion::Timeline;
pub(super) use import::Import;
use std::borrow::Cow;
use std::time::Instant;
#[derive(Default)]
pub(super) struct Player {
    pub(super) open: bool,

    preview: bool,
    pub(super) playing: bool,
    next: Option<Instant>,
    pub(super) original: Option<(Arc<Source>, TextureHandle)>,
    pub(super) frame: usize,
    pub(super) inks: Option<(halfgrain::motion::PaletteKey<'static>, Vec<Swatch>)>,
    inks_pending: Option<(halfgrain::motion::PaletteKey<'static>, Arc<()>)>,
    inks_failed: Option<halfgrain::motion::PaletteKey<'static>>,
}
impl Player {
    fn accept_inks(
        &mut self,
        token: std::sync::Weak<()>,
        inks: Result<Vec<Swatch>, String>,
    ) -> Result<bool, String> {
        let Some((_, active)) = &self.inks_pending else {
            return Ok(false);
        };
        if !token.ptr_eq(&Arc::downgrade(active)) {
            return Ok(false);
        }
        let (key, _) = self.inks_pending.take().unwrap();
        match inks {
            Ok(inks) => {
                self.inks = Some((key, inks));
                Ok(true)
            }
            Err(error) => {
                self.inks_failed = Some(key);
                Err(error)
            }
        }
    }
}

impl App {
    pub(super) fn hide_timeline(&mut self) {
        let preview = self.studio.player.preview || self.studio.player.frame != 0;
        self.studio.player = Default::default();
        if preview {
            self.request_preview();
        }
    }
    pub(super) fn video_request(&self) -> Option<worker::VideoRequest> {
        let t = &self.doc()?.book.timeline;
        let c = t.clip.as_ref()?;
        let start = c.start(t.fps);
        Some(worker::VideoRequest {
            path: c.path.clone(),
            fps: t.fps,
            frame: start + self.studio.player.frame,
            end: start + t.frames,
        })
    }
    pub(super) fn steady_request(&self) -> Option<(usize, f64)> {
        let player = &self.studio.player;
        let t = &self.doc()?.book.timeline;
        (player.preview && t.smoothing > 0.).then(|| (player.frame, t.smoothing / 100.))
    }
    pub(super) fn frame_params(&self) -> Params {
        let player = &self.studio.player;
        if player.preview
            && let Some(d) = self.doc()
        {
            let timeline = &d.book.timeline;
            let mut p = timeline.sample(&self.params, player.frame);
            if let Some((k, inks)) = &player.inks
                && let Some(key) = timeline.palette_key(&self.params)
                && *k == key
            {
                p.palette = Some(inks.clone());
            }
            if let Ok(raster) = timeline.raster(&d.source, &self.params) {
                p.output = raster.output(&d.source, &p);
            }
            p
        } else {
            self.params.clone()
        }
    }
    fn request_sequence_inks(&mut self) {
        let player = &mut self.studio.player;
        let Some(d) = self.docs.get(self.current) else {
            return;
        };
        let Some(key) = player
            .preview
            .then(|| d.book.timeline.palette_key(&self.params))
            .flatten()
        else {
            player.inks_pending = None;
            player.inks_failed = None;
            return;
        };
        if player.inks_pending.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        player.inks_pending = None;
        if player.inks_failed.as_ref() == Some(&key) {
            return;
        }
        player.inks_failed = None;
        if player.inks.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let token = Arc::new(());
        self.worker.sequence_palette(
            Arc::downgrade(&token),
            d.book.timeline.clone(),
            d.source.clone(),
            self.params.clone(),
        );
        player.inks_pending = Some((key.into_owned(), token));
    }

    pub(super) fn sequence_inks(
        &mut self,
        token: std::sync::Weak<()>,
        inks: Result<Vec<Swatch>, String>,
    ) {
        match self.studio.player.accept_inks(token, inks) {
            Ok(true) => self.request_preview(),
            Ok(false) => (),
            Err(e) => self.status = format!("Timeline palette: {e}"),
        }
    }

    pub(super) fn timeline_ui(&mut self, ui: &mut Ui) {
        self.request_sequence_inks();
        let keys =
            !ui.ctx().text_edit_focused() && !self.export_open && self.studio.imports.is_empty();
        let ctx = ui.ctx().clone();
        let shortcut = |key| keys && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        let player = &mut self.studio.player;
        let doc = &mut self.docs[self.current];
        let mut timeline = Cow::Borrowed(&doc.book.timeline);
        let old_player = (player.frame, player.preview);

        let mut close = false;
        let mut export = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            transport::controls(ui, player, &shortcut);
            ui.separator();
            tracks::animate(
                ui,
                player.frame,
                &mut timeline,
                &mut self.params,
                self.extracted.as_ref(),
                &mut self.status,
            );
            tracks::keys(ui, player, &mut timeline, &self.params);
            let tools = |ui: &mut Ui| {
                close = ui
                    .add(egui::Button::new("✕").frame(false))
                    .on_hover_text("Close timeline")
                    .clicked();
                export = export::controls(
                    ui,
                    player,
                    &mut timeline,
                    self.exporting,
                    self.studio.cancel.as_deref(),
                );
                let advanced = ui.button("Advanced");
                popup(&advanced, 306., |ui| {
                    transport::settings(ui, &mut timeline);
                    ui.add_space(3.);
                    motion_controls(ui, &mut self.params.temporal);
                    import::clip_settings(ui, player, &mut timeline);
                });
                import::controls(ui, player, &timeline, &self.worker, doc.id);
                if ui.available_width() > 120. {
                    ui.weak(format!(
                        "{:.2} s  ·  {} fps",
                        timeline.frames as f64 / timeline.fps as f64,
                        timeline.fps
                    ));
                }
            };
            let remaining = ui.available_size_before_wrap().x;
            let width = if remaining < 340. {
                ui.max_rect().width()
            } else {
                remaining.floor()
            };
            ui.allocate_ui_with_layout(
                vec2(width, 24.),
                egui::Layout::right_to_left(egui::Align::Center),
                tools,
            );
        });
        player.frame = player.frame.min(timeline.frames - 1);
        inspector::parameter_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.;
            let range = transport::scrubber(ui, player, &timeline, &shortcut);
            if !timeline.tracks.is_empty() || !timeline.palette.keys.is_empty() {
                widgets::panel_scroll()
                    .id_salt("timeline tracks")
                    .max_height(106.)
                    .show(ui, |ui| {
                        tracks::rows(ui, player, range, &mut timeline, &self.params);
                    });
            }
        });
        if let Some(delay) = player.advance(&timeline, self.rendering, Instant::now()) {
            ctx.request_repaint_after(delay);
        }
        let mut refresh = old_player != (player.frame, player.preview);
        if let Cow::Owned(updated) = timeline
            && updated != doc.book.timeline
        {
            refresh = true;
            let old = std::mem::replace(&mut doc.book.timeline, updated);
            if !self.dragging {
                doc.book
                    .history
                    .record(history::Edit::Timeline(Box::new(old)));
                self.redo.clear();
            }
            self.dragging = ctx.input(|i| i.pointer.primary_down());
        }

        if let Some(path) = export {
            self.start_render(path);
        }
        if close {
            self.hide_timeline();
        } else if refresh {
            self.request_preview();
        }
    }
}

const TRACK_LABEL: f32 = 168.;

fn popup<R>(button: &egui::Response, width: f32, content: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    egui::Popup::from_toggle_button_response(button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .layout(egui::Layout::top_down(egui::Align::Min))
        .width(width)
        .show(|ui| {
            ui.set_width(width);
            content(ui)
        })
        .map(|response| response.inner)
}

fn motion_controls(ui: &mut Ui, t: &mut halfgrain::engine::temporal::Temporal) {
    ui.strong("Dot motion")
        .on_hover_text("Move the pattern as the sequence plays. Strength can be animated.");
    for group in MotionKind::ALL.chunks(4) {
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 3. * ui.spacing().item_spacing.x) / 4.;
            for &kind in group {
                if ui
                    .add_sized([w, 24.], widgets::segment(ui, t.kind == kind, kind.label()))
                    .on_hover_text(kind.hint())
                    .clicked()
                {
                    t.kind = kind;
                }
            }
        });
    }
    if t.kind == MotionKind::Off {
        return;
    }
    let d = halfgrain::engine::temporal::Temporal::default();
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
        ("Scale", "%"),
        Some("Size of the pattern relative to the picture."),
        &mut t.scale,
        0.5..=100.,
        0.1,
        d.scale,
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

#[cfg(test)]
mod lifecycle_tests {
    use super::*;

    #[test]
    fn rejected_export_releases_cancellation_state() {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![]);
        let start = Instant::now();
        let wait = |app: &mut App, ready: fn(&App) -> bool| {
            while !ready(app) {
                app.receive(&ctx);
                assert!(start.elapsed().as_secs() < 20, "{}", app.status);
                std::thread::sleep(std::time::Duration::from_millis(3));
            }
        };
        wait(&mut app, |a| !a.docs.is_empty());
        app.start_render(std::env::temp_dir());
        assert!(app.exporting && app.studio.cancel.is_some());
        wait(&mut app, |a| !a.exporting);
        assert!(app.studio.cancel.is_none());
        assert!(app.status.contains("Choose a new file"));
    }

    #[test]
    fn sequence_results_belong_to_the_active_request_only() {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx), vec![]);
        let params = Params {
            mode: Mode::Indexed,
            palette: None,
            ..Default::default()
        };
        let key = Timeline::default()
            .palette_key(&params)
            .unwrap()
            .into_owned();
        let old = Arc::new(());
        let current = Arc::new(());
        let inks = vec![Swatch::new([13; 3])];
        app.studio.player.inks_pending = Some((key.clone(), current.clone()));
        app.sequence_inks(Arc::downgrade(&old), Ok(inks.clone()));
        assert!(app.studio.player.inks.is_none());
        app.sequence_inks(Arc::downgrade(&current), Err("failed".into()));
        assert!(app.studio.player.inks_failed.as_ref() == Some(&key));
        assert!(app.studio.player.inks_pending.is_none());
        app.hide_timeline();
        app.studio.player.inks_pending = Some((key.clone(), current.clone()));
        app.sequence_inks(Arc::downgrade(&current), Ok(inks.clone()));
        assert!(app.studio.player.inks == Some((key, inks)));
        app.hide_timeline();
        app.sequence_inks(Arc::downgrade(&current), Err("late".into()));
        assert!(app.studio.player.inks_failed.is_none());
    }
}
