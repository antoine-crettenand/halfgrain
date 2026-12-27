mod curve;
mod drag;
mod export;
pub(super) use export::Encoders;
mod import;
mod macros;
pub(crate) use macros::{macro_label, new_macro_name};
pub(super) mod timing;
mod tracks;
pub(crate) use tracks::{supports_property, uses_property};
pub(crate) mod transitions;
mod transport;
pub(super) use transport::capture;

use super::*;
use halfgrain::motion::Timeline;
pub(super) use import::Import;
use std::borrow::Cow;
use std::time::Instant;

pub(super) enum PalettePreview {
    CurrentImage,
    Inks(Vec<Swatch>),
}

#[derive(Default)]
pub(super) struct Player {
    macros: macros::Editor,
    pub(super) timing: timing::Tools,
    pub(super) open: bool,
    pub(super) render_open: bool,
    relinking: Option<import::PendingRelink>,

    bypass: bool,
    pub(super) playing: bool,
    next: Option<Instant>,
    pub(super) original: Option<(Arc<Source>, TextureHandle)>,
    pub(super) frame: usize,
    pub(super) palette_preview: Option<PalettePreview>,
    pub(super) inks: Option<(halfgrain::motion::PaletteKey<'static>, Vec<Swatch>)>,
    inks_pending: Option<(halfgrain::motion::PaletteKey<'static>, Arc<()>)>,
    inks_failed: Option<halfgrain::motion::PaletteKey<'static>>,
}
impl Player {
    pub(super) fn discard_palette_preview(&mut self) {
        self.palette_preview = None;
    }

    pub(super) fn previewing(&self) -> bool {
        self.open && !self.bypass
    }

    pub(super) fn extracting_inks(&self) -> bool {
        self.inks_pending.is_some()
    }

    fn variation_frame(
        &self,
        timeline: &Timeline,
        live: &Params,
    ) -> Option<halfgrain::motion::VariationFrame> {
        if !self.previewing() {
            return None;
        }
        timeline.composite_frame(live, self.frame, self.sequence_inks(timeline, live))
    }

    /// The extracted palette, as long as nothing it depends on has changed.
    fn sequence_inks(&self, timeline: &Timeline, live: &Params) -> Option<&[Swatch]> {
        let (key, inks) = self.inks.as_ref()?;
        (timeline.palette_key(live)? == *key).then_some(inks)
    }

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

pub(super) fn preferences(t: &Timeline) -> Timeline {
    Timeline {
        frames: t.frames,
        fps: t.fps,
        start_frame: t.start_frame,
        seamless: t.seamless,
        animate_seed: t.animate_seed,
        smoothing: t.smoothing,
        format: t.format,
        mp4_quality: t.mp4_quality,
        transitions: halfgrain::motion::TransitionTrack {
            settings: t.transitions.settings,
            ease: t.transitions.ease,
            repeat: t.transitions.repeat,
            ..Default::default()
        },
        palette: halfgrain::motion::PaletteTrack {
            ease: t.palette.ease,
            repeat: t.palette.repeat,
            recolour: t.palette.recolour,
            ..Default::default()
        },
        ..Default::default()
    }
}

impl App {
    pub(super) fn animating_palette(&self) -> bool {
        self.studio.player.previewing()
            && self.store.active.params.mode == Mode::Indexed
            && self
                .doc()
                .is_some_and(|d| !d.book.timeline.palette.keys.is_empty())
    }

    pub(super) fn preview_palette(&mut self, inks: Option<Vec<Swatch>>) {
        let player = &mut self.studio.player;
        player.playing = false;
        player.palette_preview =
            Some(inks.map_or(PalettePreview::CurrentImage, PalettePreview::Inks));
        self.request_preview();
    }

    // Evaluate a tentative key through the real track, including Recolour,
    // seamless interpolation and the two sides of a variation transition.
    fn preview_timeline<'a>(&self, timeline: &'a Timeline) -> Cow<'a, Timeline> {
        let mut result = Cow::Borrowed(timeline);
        if self.animating_palette() {
            let player = &self.studio.player;
            let choice = match &player.palette_preview {
                Some(PalettePreview::Inks(inks)) => Some(inks.as_slice()),
                _ => None,
            };
            if let Some(inks) = self.palettes.draft().map(|edit| edit.inks()).or(choice) {
                result
                    .to_mut()
                    .palette
                    .keys
                    .insert(player.frame, inks.to_vec());
            }
        }
        result
    }

    pub(super) fn hide_timeline(&mut self) {
        self.studio.player = Default::default();
        self.request_preview();
    }
    pub(super) fn video_request(&self) -> Option<worker::VideoRequest> {
        let doc = self.doc()?;
        let t = &doc.book.timeline;
        let c = t.clip.as_ref()?;
        let start = c.start(t.fps);
        Some(worker::VideoRequest {
            document: doc.id,
            identity: t.movie_identity,
            path: c.path.clone(),
            fps: t.fps,
            frame: start + self.studio.player.frame,
            end: start + t.frames,
        })
    }
    pub(super) fn steady_request(&self) -> Option<worker::PlaybackFrame> {
        let player = &self.studio.player;
        let doc = self.doc()?;
        let timeline = &doc.book.timeline;
        (player.previewing() && !timeline.composites_looks()).then_some(worker::PlaybackFrame {
            document: doc.id,
            start: timeline.start_frame,
            frame: player.frame,
            smoothing: timeline.smoothing_amount(self.store.active.params.mode),
        })
    }
    pub(super) fn previewing_variations(&self) -> bool {
        self.studio.player.previewing()
            && self
                .doc()
                .is_some_and(|d| d.book.timeline.composites_looks())
    }

    pub(super) fn variation_frame(&self) -> Option<halfgrain::motion::VariationFrame> {
        let timeline = &self.doc()?.book.timeline;
        if !timeline.composites_looks() {
            return None;
        }
        self.studio
            .player
            .variation_frame(&self.preview_timeline(timeline), &self.store.active.params)
    }

    pub(super) fn frame_params(&self) -> Params {
        self.preview_frames().0
    }

    pub(super) fn preview_frames(&self) -> (Params, Option<Box<Params>>) {
        let player = &self.studio.player;
        let live = &self.store.active.params;
        if player.previewing()
            && let Some(d) = self.doc()
        {
            let preview = self.preview_timeline(&d.book.timeline);
            let timeline = preview.as_ref();
            let inks = player.sequence_inks(timeline, live);
            let raster = timeline.raster(&d.source, live).ok();
            let frame = timeline.live_frame(&d.source, live, inks, raster.as_ref(), player.frame);
            let reference = timeline.smoothing_reference(&d.source, live, inks, raster.as_ref());
            (frame, reference.map(Box::new))
        } else {
            (live.clone(), None)
        }
    }
    fn request_sequence_inks(&mut self) {
        let player = &mut self.studio.player;
        if player.macros.recording() {
            return;
        }
        let Some(d) = self.store.current() else {
            return;
        };
        let Some(key) = player
            .previewing()
            .then(|| d.book.timeline.palette_key(&self.store.active.params))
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
            self.store.active.params.clone(),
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
        let keys = !ui.ctx().text_edit_focused() && !self.commands_blocked();
        let ctx = ui.ctx().clone();
        let browsing_motion = self.motion_grid_focused(ui);
        let shortcut = |key| {
            keys && !(browsing_motion && matches!(key, Key::ArrowLeft | Key::ArrowRight))
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key))
        };
        let base = &self.store.active.params;
        let inks = if self.previewing_variations()
            && !self.animating_palette()
            && base.mode == Mode::Indexed
            && base.palette.is_none()
        {
            self.image_palette_for_key(ui)
        } else {
            self.current_palette()
        }
        .map(<[_]>::to_vec);
        let player = &mut self.studio.player;
        let Some((doc, editor)) = self.store.editing() else {
            return;
        };
        let mut timeline = Cow::Borrowed(&doc.book.timeline);
        let old_player = (
            player.frame,
            player.bypass,
            player.palette_preview.is_some(),
        );
        let mut capture = false;

        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), design::CONTROL_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
            |ui| {
                ui.spacing_mut().interact_size.y = design::CONTROL_HEIGHT;
                ui.spacing_mut().item_spacing.x = design::GAP;
                capture = tracks::add_menu(
                    ui,
                    player,
                    &mut timeline,
                    &editor.params,
                    inks.as_deref(),
                    &doc.book.variations,
                );
                let remaining = ui.available_size_before_wrap().x;
                // Wrap the right-hand controls together and keep Render aligned with Export.
                let tools_width = if player.inks_failed.is_some() {
                    640.
                } else {
                    530.
                };
                let width = if remaining < tools_width {
                    ui.max_rect().width()
                } else {
                    remaining
                };
                let tools = |ui: &mut Ui| {
                    ui.add_space(design::PANEL_BUTTON_WIDTH + design::BUTTON_GAP);
                    export::controls(ui, player, self.exporting, self.studio.cancel.as_deref());
                    ui.spacing_mut().item_spacing.x = design::GAP;
                    let advanced = ui.button((Icon::Styles.atom(), "Advanced"));
                    popup(&advanced, 344., |ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(design::GAP);
                        inspector::parameter_frame(ui).show(ui, |ui| {
                            transport::settings(ui, &mut timeline, editor.params.mode);
                        });
                        import::clip_settings(ui, player, &mut timeline, &self.worker, doc.id);
                    });
                    import::controls(ui, player, &timeline, &self.worker, doc.id);
                    transport::controls(ui, player);
                    if let Some(clip) = &timeline.clip
                        && ui.available_width() > 140.
                    {
                        ui.monospace(import::timecode(clip.first + player.frame, clip.fps));
                    }
                    if ui.available_width() > 120. {
                        ui.weak(format!(
                            "{:.2} s  ·  {} fps",
                            timeline.output_frames() as f64 / timeline.fps as f64,
                            timeline.fps
                        ));
                    }
                };
                ui.allocate_ui_with_layout(
                    vec2(width, design::CONTROL_HEIGHT),
                    egui::Layout::right_to_left(egui::Align::Center),
                    tools,
                );
            },
        );
        if timeline.start_frame != doc.book.timeline.start_frame {
            player.seek(timeline.start_frame);
        }
        player.frame = player.frame.min(timeline.frames - 1);
        inspector::parameter_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = design::SEGMENT_GAP;
            let range = transport::scrubber(ui, player, &mut timeline, &shortcut);
            if timeline.has_variations()
                || !timeline.macros.is_empty()
                || !timeline.palette.keys.is_empty()
            {
                let height = 3. * TRACK_HEIGHT + 2. * design::SEGMENT_GAP;
                widgets::panel_scroll()
                    .id_salt("timeline tracks")
                    .auto_shrink([false, true])
                    .min_scrolled_height(height)
                    .max_height(height)
                    .show(ui, |ui| {
                        tracks::rows(
                            ui,
                            player,
                            range,
                            &mut timeline,
                            &editor.params,
                            &doc.book.variations,
                        );
                    });
            }
        });
        let continuing_take = player.macros.wrote_keys();
        macros::window(&ctx, player, &mut timeline, &editor.params);
        let export = if player.render_open {
            export::window(
                &ctx,
                player,
                &mut timeline,
                &mut self.export_options.render_stretch,
                doc,
                &mut editor.params,
                self.studio.movie_encoders.get(&self.worker, &ctx),
            )
        } else {
            None
        };
        if !capture
            && let Some(delay) = player.advance(&timeline, self.preview.pending(), Instant::now())
        {
            ctx.request_repaint_after(delay);
        }
        if old_player.0 != player.frame || timeline.palette.keys.is_empty() {
            player.discard_palette_preview();
        }
        let mut refresh = old_player
            != (
                player.frame,
                player.bypass,
                player.palette_preview.is_some(),
            );
        if let Cow::Owned(updated) = timeline
            && updated != doc.book.timeline
        {
            refresh = true;
            if doc.book.path.is_none() && updated.clip.is_none() {
                self.timeline_defaults = preferences(&updated);
            }
            let old = std::mem::replace(&mut doc.book.timeline, updated);
            if !self.dragging && !continuing_take {
                doc.book
                    .history
                    .record(history::Edit::Timeline(Box::new(old)), editor);
            }
            self.dragging = ctx.input(|i| i.pointer.primary_down());
        }

        if capture {
            self.dispatch(&ctx, Command::Edit(EditAction::Capture));
            ctx.request_repaint();
        }
        if let Some(path) = export {
            self.start_render(path);
        }
        if refresh {
            self.request_preview();
        }
    }
}

const TRACK_LABEL: f32 = 168.;
const TRACK_HEIGHT: f32 = 24.;

pub(crate) fn popup<R>(
    button: &egui::Response,
    width: f32,
    content: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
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

#[cfg(test)]
mod lifecycle_tests {
    use super::*;

    fn animated_hue() -> Timeline {
        use halfgrain::motion::{Macro, Property};
        let mut hue = Macro::parameter(Property::Hue);
        hue.keys.extend([(0, 0.), (7, 90.)]);
        Timeline {
            frames: 8,
            macros: vec![hue],
            ..Default::default()
        }
    }

    #[test]
    fn rejected_export_releases_cancellation_state() {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![]);
        app.wait_for(&ctx, "opening the sample image", |a| a.doc().is_some());
        app.start_render(std::env::temp_dir());
        assert!(app.exporting && app.studio.cancel.is_some());
        app.wait_for(&ctx, "rejecting the export", |a| !a.exporting);
        assert!(app.studio.cancel.is_none());
        assert!(app.status.contains("Choose a new file"));
    }

    #[test]
    fn adjust_palette_waits_for_the_sequence_inks_before_offering_current_image() {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx), vec![]);
        app.choose_palette(None);
        app.studio.player.seek(3);
        app.preview.invalidate();
        let frame = vec![Swatch::new([12, 31, 164]), Swatch::new([221, 100, 34])];
        app.extracted = Some(frame.clone());
        let key = animated_hue()
            .palette_key(&app.store.active.params)
            .unwrap()
            .into_owned();
        let token = Arc::new(());
        app.studio.player.inks_pending = Some((key, token.clone()));
        assert!(app.current_palette().is_none());
        app.sequence_inks(Arc::downgrade(&token), Err("failed".into()));
        assert_eq!(app.current_palette(), Some(frame.as_slice()));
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
        let key = animated_hue().palette_key(&params).unwrap().into_owned();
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
