#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod browser;
mod catalogue;
mod design;
#[cfg(target_os = "macos")]
mod documents;
mod export;
mod history;
mod inspector;
mod lab;
mod library;
mod palettes;
mod patterns;
mod picker;
mod projects;
mod timeline;
mod workspace;
use workspace::{Preview, Workspace};
mod widgets;
mod worker;

use eframe::egui::{
    self, Color32, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, Vec2, pos2, vec2,
};
use halfgrain::engine::{
    Coverage, Quality, Source, dot_spacing, layout, native_available, pixels_hide_pattern,
};
use halfgrain::files;
use halfgrain::params::{Algorithm, AlphaMode, Group, Mode, Output, Params, Swatch, hex};
use library::Library;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use widgets::{ink, int_slider, ramp, segments, slider, tile};
use worker::{Event, PreviewJob, Worker};

const SAMPLE: &[u8] = include_bytes!("../../../assets/sample.jpg");
const VIDEO_TYPES: &[&str] = &["mov", "mp4", "m4v", "webm", "mkv", "avi"];
const IMAGE_TYPES: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff"];
const FULL_UV: Rect = Rect {
    min: Pos2::ZERO,
    max: pos2(1.0, 1.0),
};

struct Doc {
    book: projects::Book,
    id: u64,
    name: String,
    source: Arc<Source>,
    proxy: Arc<Source>,
    thumb: Arc<Source>,
    icon: TextureHandle,
    original: TextureHandle,
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Back,
    Forward,
}

struct App {
    lab: lab::Lab,
    studio: projects::Studio,
    worker: Worker,
    events: Receiver<Event>,
    params: Params,
    palettes: palettes::Palettes,
    saved_settings: Library<Params>,
    settings_name: String,
    revision: u64,

    docs: Vec<Doc>,
    current: usize,
    next_id: u64,
    sample: bool,

    preview: Option<(TextureHandle, (usize, usize))>,
    extracted: Option<Vec<Swatch>>,
    coverage: Vec<Coverage>,
    rendering: bool,
    quality: Quality,
    request: u64,
    requested: Quality,
    requested_adjusted: bool,
    shown: u64,
    slow: bool,
    browser: browser::Browser,
    tiles: HashMap<(u64, Algorithm), TextureHandle>,
    patterns: patterns::Editing,

    undo: history::Settings,
    redo: history::Settings,
    history: Option<Step>,
    dragging: bool,
    image_drag: Option<Arc<Params>>,
    selected: Vec<usize>,

    view: Option<(f32, Vec2)>,
    workspace: Workspace,
    show_tooltips: bool,
    original_tiles: HashMap<(usize, usize), TextureHandle>,
    export_open: bool,
    export_options: export::Options,
    exporting: bool,
    status: String,
    preview_error: Option<String>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, paths: Vec<PathBuf>) -> Self {
        design::install(&cc.egui_ctx);
        let saved = |key| cc.storage.and_then(|s| s.get_string(key));
        let show_tooltips = saved("show_tooltips").as_deref() != Some("false");
        design::tooltips(&cc.egui_ctx, show_tooltips);
        let params = saved("params")
            .and_then(|s| serde_json::from_str::<Params>(&s).ok())
            .unwrap_or_default()
            .sanitised();
        let saved_settings =
            saved("user_settings").map_or_else(Library::default, |s| Library::read(&s));
        let (worker, events) = Worker::new(cc.egui_ctx.clone());
        let sample = paths.is_empty();
        if sample {
            worker.open_bytes("sample".into(), SAMPLE.into());
        } else {
            worker.open(paths);
        }
        Self {
            lab: Default::default(),
            studio: projects::Studio::new(saved("recent_projects"), saved("recovery")),
            worker,
            events,
            browser: browser::Browser::default(),
            params,
            palettes: palettes::Palettes {
                saved: saved("palettes").map_or_else(Library::default, |s| Library::read(&s)),
                ..Default::default()
            },
            saved_settings,
            settings_name: String::new(),
            revision: 0,
            docs: vec![],
            current: 0,
            next_id: 1,
            sample,
            preview: None,
            extracted: None,
            coverage: vec![],
            rendering: false,
            quality: saved("preview_quality")
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
            request: 0,
            requested: Quality::default(),
            requested_adjusted: false,
            shown: 0,
            slow: false,
            tiles: HashMap::new(),
            patterns: Default::default(),
            undo: vec![],
            redo: vec![],
            history: None,
            dragging: false,
            image_drag: None,
            selected: vec![],
            view: None,
            workspace: Workspace::default(),
            show_tooltips,
            original_tiles: HashMap::new(),
            export_open: false,
            export_options: Default::default(),
            exporting: false,
            status: String::new(),
            preview_error: None,
        }
    }

    fn doc(&self) -> Option<&Doc> {
        self.docs.get(self.current)
    }

    fn refresh(&mut self) {
        if !self.studio.switch {
            self.remember_pattern();
        }
        self.revision += 1;
        if self.params.mode != Mode::Indexed || self.params.palette.is_some() {
            self.extracted = None;
        }
        self.request_preview();
    }

    fn request_preview(&mut self) {
        let Some(d) = self.docs.get(self.current) else {
            return;
        };
        let adjusted = self.workspace.mode == Preview::Adjusted;
        if adjusted != self.requested_adjusted {
            self.shown = self.request;
            self.requested_adjusted = adjusted;
        }
        self.request += 1;
        self.requested = if self.dragging && self.slow {
            Quality::Draft
        } else {
            self.quality
        };
        self.worker.preview(
            PreviewJob {
                video: self.video_request(),
                adjusted,
                id: self.request,
                source: d.source.clone(),
                proxy: d.proxy.clone(),
                params: self.frame_params(),
                image_drag: self.image_drag.clone(),
                quality: self.requested,
                steady: self.steady_request(),
            },
            self.dragging,
        );
        self.rendering = true;
    }

    fn set_quality(&mut self, quality: Quality) {
        if self.quality != quality {
            self.quality = quality;
            self.slow = false;
            self.request_preview();
        }
    }

    fn select(&mut self, i: usize) {
        if i == self.current && self.doc().is_some() {
            return;
        }
        self.park();
        self.activate(i);
    }
    fn activate(&mut self, i: usize) {
        self.image_drag = None;
        self.studio.player = Default::default();
        if let Some(d) = self.docs.get_mut(i)
            && let Some((p, undo, redo)) = d.book.parked.take()
        {
            self.undo = undo;
            self.redo = redo;
            self.apply(p);
        } else {
            self.restore_batch();
        }
        self.studio.switch = true;
        self.original_tiles.clear();
        self.current = i;
        self.studio.player.open = self.doc().is_some_and(|d| d.book.timeline.clip.is_some());
        self.preview = None;
        self.extracted = None;
        self.coverage.clear();
        self.fit_canvas();
        self.selected.clear();
        self.shown = self.request;
        self.slow = false;
        self.refresh();
    }

    fn apply(&mut self, p: Params) {
        if self.params.algorithm != p.algorithm {
            self.browser.reveal_pattern = true;
        }
        self.selected.clear();
        self.params = p;
    }

    fn accept_document(&mut self, ctx: &egui::Context, document: worker::OpenedDocument) {
        let worker::OpenedDocument {
            book,
            name,
            source,
            proxy,
            view,
            thumb,
            icon,
        } = document;
        let id = self.next_id;
        self.next_id += 1;
        if self.sample && id > 1 {
            if self.docs.len() == 1
                && self.docs[0].book.path.is_none()
                && self.docs[0].book.saving.is_none()
                && !self.docs[0].book.dirty(&self.params)
            {
                self.docs.clear();
                self.forget_tiles();
            }
            self.sample = false;
        }
        let first = self.docs.is_empty();
        let original = ctx.load_texture(
            format!("original {id}"),
            view,
            TextureOptions {
                magnification: egui::TextureFilter::Nearest,
                ..TextureOptions::LINEAR
            },
        );
        let icon = ctx.load_texture(format!("icon {id}"), icon, TextureOptions::LINEAR);
        let mut book = book;
        if let Some(path) = &book.path
            && let Some(index) = self.docs.iter().position(|d| d.book.owns(path))
        {
            self.select(index);
            self.status = "Already open".into();
            return;
        }
        book.initialise(self.batch_params());
        self.offer_recovery(&mut book);
        let project = book.independent();
        if let Some(p) = &book.path {
            self.studio.remember(p);
        }
        if project && !first {
            self.park();
        } else if project {
            self.park_initial_batch();
        }
        if !book.shots.is_empty() {
            self.worker.snapshots(id, proxy.clone(), book.jobs(), false);
        }
        self.docs.push(Doc {
            book: *book,
            id,
            name,
            source,
            proxy,
            thumb,
            icon,
            original,
        });
        if first || project {
            self.activate(self.docs.len() - 1);
        }
    }
    fn accept_preview(&mut self, ctx: &egui::Context, result: worker::PreviewResult) {
        let worker::PreviewResult {
            video,
            id,
            image,
            cover,
            palette,
            coverage,
            quality,
            elapsed,
        } = result;
        if id > self.shown
            && (id == self.request || (video.is_none() && self.video_request().is_none()))
        {
            if quality == self.quality {
                self.slow = elapsed.as_millis() > 60;
            }
            self.shown = id;
            self.preview_error = None;
            self.coverage = coverage;
            let image = fit_texture(image, ctx.input(|i| i.max_texture_side));
            let opts = TextureOptions {
                magnification: egui::TextureFilter::Nearest,
                ..TextureOptions::LINEAR
            };
            self.studio.player.original = video.map(|v| {
                let original = fit_texture(v.image, ctx.input(|i| i.max_texture_side));
                (v.source, ctx.load_texture("movie original", original, opts))
            });
            self.preview = Some((ctx.load_texture("preview", image, opts), cover));
            if id == self.request {
                self.extracted = palette
                    .filter(|_| self.params.mode == Mode::Indexed && self.params.palette.is_none());
            }
            self.rendering = id != self.request;
        }
    }
    fn reject_preview(&mut self, id: u64, error: String) {
        if self.request != id {
            return;
        }
        self.shown = id;
        self.rendering = false;
        self.preview = None;
        self.extracted = None;
        self.coverage.clear();
        self.studio.player.playing = false;
        self.preview_error = Some(error);
    }

    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(e) = self.events.try_recv() {
            match e {
                Event::SaveFailed(id, error) => self.finish_save(id, Err(error)),
                Event::Saved(id, path, session, linked, revision) => {
                    self.finish_save(id, Ok((path, *session, linked, revision)))
                }
                Event::Snapshot(id, key, large, img) => {
                    self.accept_snapshot(ctx, id, key, large, img);
                }
                Event::VideoImport(mut import) => {
                    import.restore_range(&self.docs);
                    self.studio.player.playing = false;
                    self.studio.imports.push_back(import);
                }
                Event::Poster(id, result) => {
                    if let Some(state) = self.studio.imports.front_mut() {
                        state.poster(id, result, ctx);
                    }
                }

                Event::Opened(document) => self.accept_document(ctx, document),
                Event::Preview(result) => self.accept_preview(ctx, result),
                Event::Failed { id, error } => self.reject_preview(id, error),
                Event::Tile {
                    token,
                    id,
                    algorithm,
                    image,
                } => {
                    if token.strong_count() > 0 && self.docs.iter().any(|d| d.id == id) {
                        let t = ctx.load_texture(algorithm.id(), image, TextureOptions::LINEAR);
                        self.tiles.insert((id, algorithm), t);
                    }
                }
                Event::Palette(id, p) => {
                    if id != self.revision {
                        continue;
                    }
                    self.selected.clear();
                    self.params.palette = Some(p);
                }
                Event::SequencePalette(key, inks) => self.sequence_inks(key, inks),
                Event::Message(m) => self.status = m,
                Event::ExportDone(m) => {
                    self.studio.cancel = None;
                    self.status = m;
                    self.exporting = false;
                }
            }
        }
    }

    fn strip(&mut self, ui: &mut Ui) {
        let (mut pick, mut close) = (None, None);
        egui::ScrollArea::horizontal()
            .id_salt("strip")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, d) in self.docs.iter().enumerate() {
                        let r = ui
                            .add(
                                egui::Image::new(&d.icon)
                                    .fit_to_exact_size(vec2(48.0, 48.0))
                                    .sense(Sense::click()),
                            )
                            .on_hover_text(format!("{}\nRight-click to close", d.name));
                        if i == self.current {
                            ui.painter().rect_stroke(
                                r.rect,
                                0.0,
                                Stroke::new(3.0, ui.visuals().selection.bg_fill),
                                StrokeKind::Inside,
                            );
                        }
                        if r.clicked() {
                            pick = Some(i);
                        }
                        if r.secondary_clicked() {
                            close = Some(i);
                        }
                    }
                });
            });
        if let Some(i) = close {
            if self.can_close(i) {
                self.close(i);
            }
        } else if let Some(i) = pick {
            self.select(i);
        }
    }

    fn close(&mut self, i: usize) {
        self.docs.remove(i);
        self.forget_tiles();
        if i < self.current {
            self.current -= 1;
        } else if i == self.current {
            self.activate(i.min(self.docs.len() - 1));
        }
    }

    fn forget_tiles(&mut self) {
        let open = |id: u64| self.docs.iter().any(|d| d.id == id);
        self.tiles.retain(|(id, _), _| open(*id));
    }

    fn stage(&mut self, ui: &mut Ui, framing: Rect) {
        let (rect, r) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        ui.painter().rect_filled(
            rect,
            0.0,
            if ui.visuals().dark_mode {
                Color32::from_gray(22)
            } else {
                Color32::from_gray(206)
            },
        );
        let Some(d) = self.docs.get(self.current) else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Drop an image or video here or press ⌘O",
                egui::FontId::proportional(14.),
                ui.visuals().text_color(),
            );
            return;
        };
        let framing = Rect::from_x_y_ranges(framing.x_range(), rect.y_range());
        let video = self.studio.player.original.as_ref();
        let (source, original_tex) = video.map_or((&d.source, &d.original), |(s, t)| (s, t));
        if self.workspace.hide_right
            || self.params.mode != Mode::Indexed
            || self.lab.open
            || self.selected.last().copied() != self.palettes.sampling
            || ui.input(|i| i.key_pressed(Key::Escape) || i.pointer.secondary_clicked())
        {
            self.palettes.sampling = None;
        }
        let sampling = self.palettes.sampling.is_some();
        let original = sampling || self.workspace.show_original(ui);
        let preview = self.preview.as_ref().filter(|_| !original);
        let split = self.workspace.mode == Preview::Split && preview.is_some();
        let divider = split_divider(ui, rect, split, &mut self.workspace.split);
        r.clone().on_hover_cursor(if r.dragged() {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::Grab
        });
        let (width, height) = preview.map_or_else(|| source.size(), |(_, cover)| *cover);
        let size = vec2(width as f32, height as f32);

        let unit = source.size().0 as f32 / size.x;
        let area = canvas_area(
            ui,
            &r,
            framing,
            size,
            unit,
            &mut self.workspace,
            &mut self.view,
        );
        let ppp = ui.ctx().pixels_per_point();

        let painter = ui.painter().with_clip_rect(rect.intersect(area));
        let centre = (self.params.algorithm.has_centre()
            && !original
            && self.workspace.mode != Preview::Adjusted)
            .then(|| pattern_centre(ui, area, rect, &mut self.params.shape));
        if source.has_alpha() || self.params.knockout {
            checker(&painter, rect.intersect(area), area.min);
        }
        let (w, h) = source.raster_size();
        let source_scale = area.size() / vec2(w as f32, h as f32);
        let use_tiles = video.is_none()
            && source_scale.max_elem() * ppp >= 0.999
            && !Arc::ptr_eq(&d.source, &d.proxy);
        let mut paint_source = |target: &egui::Painter| {
            if use_tiles {
                draw_original(
                    target,
                    &d.source,
                    &mut self.original_tiles,
                    area,
                    source_scale,
                );
            } else {
                target.image(original_tex.id(), area, FULL_UV, Color32::WHITE);
            }
        };
        if let Some((texture, _)) = preview {
            let mut clip = painter.clip_rect();
            if split {
                clip.min.x = clip.min.x.max(divider);
            }
            painter
                .with_clip_rect(clip)
                .image(texture.id(), area, FULL_UV, Color32::WHITE);
        } else if original {
            paint_source(&painter);
        } else {
            painter.image(original_tex.id(), area, FULL_UV, Color32::WHITE);
        }
        if split {
            let mut clip = painter.clip_rect();
            clip.max.x = clip.max.x.min(divider);
            let left = painter.with_clip_rect(clip);
            if let Some(reference) = &d.book.reference {
                left.image(reference.id(), area, FULL_UV, Color32::WHITE);
            } else {
                paint_source(&left);
            }
            draw_divider(ui, rect, divider);
        }
        draw_canvas_handles(ui, rect, centre, r.hovered());
        if (sampling || self.lab.picking)
            && let Some(colour) = picker::sample(ui, &r, area, source)
        {
            if sampling {
                self.sample_ink(colour);
            } else {
                self.lab.sample(colour);
            }
        }
    }

    fn style_files(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Load JSON…").clicked()
                && let Some(f) = rfd::FileDialog::new()
                    .add_filter("Settings", &["json"])
                    .pick_file()
            {
                match files::load_params(&f) {
                    Ok(p) => self.apply(p),
                    Err(e) => self.status = format!("Could not read those settings: {e}"),
                }
            }
            if ui.button("Save JSON…").clicked()
                && let Some(f) = rfd::FileDialog::new()
                    .add_filter("Settings", &["json"])
                    .set_file_name("halfgrain.json")
                    .save_file()
            {
                self.status = files::save_params(&f, &self.params).map_or_else(
                    |e| format!("Could not save: {e}"),
                    |()| format!("Saved {}", f.display()),
                );
            }
        });
        ui.add_space(20.0);
    }

    fn user_settings(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.settings_name)
                    .hint_text("Style name")
                    .desired_width(ui.available_width() - 62.),
            );
            let key = self.settings_name.trim();
            if ui
                .add_enabled(
                    !key.is_empty() && !self.saved_settings.contains_key(key),
                    egui::Button::new("Save"),
                )
                .clicked()
            {
                self.saved_settings.insert(key.into(), self.params.clone());
                self.settings_name.clear();
            }
        });
        let mut chosen = None;
        let mut remove = None;
        for (name, p) in self.saved_settings.iter() {
            ui.horizontal(|ui| {
                if ui
                    .add_sized(
                        [ui.available_width() - 60., 23.],
                        egui::Button::new(name).truncate(),
                    )
                    .on_hover_text(name)
                    .clicked()
                {
                    chosen = Some(p.clone().sanitised());
                }
                if ui.small_button("Remove").clicked() {
                    remove = Some(name.clone());
                }
            });
        }
        self.style_files(ui);
        if let Some(key) = remove {
            self.saved_settings.remove(&key);
        }
        if let Some(p) = chosen {
            self.apply(p);
        }
    }

    fn panels(&mut self, ui: &mut Ui) {
        let frame = egui::Frame::side_top_panel(ui.style());
        egui::Panel::top("bar")
            .frame(frame.inner_margin(egui::Margin::symmetric(10, 7)))
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status")
            .frame(frame.inner_margin(egui::Margin::symmetric(12, 3)))
            .show(ui, |ui| self.footer(ui));
        if self.studio.player.open && self.doc().is_some() {
            egui::Panel::bottom("timeline")
                .frame(frame.inner_margin(egui::Margin::symmetric(12, 7)))
                .show(ui, |ui| self.timeline_ui(ui));
        }
        let mut framing = ui.available_rect_before_wrap();
        let width = framing.width();
        let reserve = if self.workspace.hide_right {
            180.
        } else {
            500.
        };
        let mut library_open = !self.workspace.hide_left;
        let library = egui::Panel::left("library")
            .resizable(true)
            .drag_to_open(false)
            .default_size(244.)
            .size_range(218.0..=(width - reserve).clamp(218., 360.))
            .frame(frame.inner_margin(12))
            .show_collapsible(ui, &mut library_open, |ui| self.sidebar(ui));
        let mut inspector_open = !self.workspace.hide_right;
        let inspector = egui::Panel::right("inspector")
            .resizable(true)
            .drag_to_open(false)
            .default_size(316.)
            .size_range(300.0..=(ui.available_width() - 180.).clamp(300., 480.))
            .frame(frame.inner_margin(egui::Margin::symmetric(14, 12)))
            .show_collapsible(ui, &mut inspector_open, |ui| self.inspector(ui));
        if self.docs.len() > 1 {
            egui::Panel::bottom("pictures").show(ui, |ui| self.strip(ui));
        }
        if !self.studio.player.open && self.studio.show && self.doc().is_some() {
            egui::Panel::bottom("snapshots").show(ui, |ui| self.snapshots_ui(ui));
        }
        let insets = &mut self.workspace.fit_insets;
        if let Some(panel) = library
            && !self.workspace.hide_left
        {
            insets.x = panel.response.rect.width();
        }
        if let Some(panel) = inspector
            && !self.workspace.hide_right
        {
            insets.y = panel.response.rect.width();
        }
        let room = (width - 180.).max(0.);
        if self.workspace.hide_left {
            insets.x = insets.x.min((room - insets.y).max(0.));
        }
        if self.workspace.hide_right {
            insets.y = insets.y.min((room - insets.x).max(0.));
        }
        framing.min.x += insets.x;
        framing.max.x -= insets.y;
        egui::CentralPanel::no_frame().show(ui, |ui| self.stage(ui, framing));
    }
}

fn split_divider(ui: &mut Ui, rect: Rect, split: bool, position: &mut Option<f32>) -> f32 {
    let mut divider = rect.left() + rect.width() * position.unwrap_or(0.5);
    if split {
        let handle = ui
            .interact(
                Rect::from_center_size(pos2(divider, rect.center().y), vec2(18., rect.height())),
                ui.scope_id().with("wipe"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
            .on_hover_text("Drag to compare · Double-click to centre");
        if handle.double_clicked() {
            *position = None;
        } else if handle.dragged()
            && let Some(p) = handle.interact_pointer_pos()
        {
            *position = Some(((p.x - rect.left()) / rect.width()).clamp(0.02, 0.98));
        }
        divider = rect.left() + rect.width() * position.unwrap_or(0.5);
    }

    divider
}
fn canvas_area(
    ui: &Ui,
    r: &egui::Response,
    framing: Rect,
    size: Vec2,
    unit: f32,
    workspace: &mut Workspace,
    view: &mut Option<(f32, Vec2)>,
) -> Rect {
    let rect = r.rect;
    let fit = {
        let room = (framing.size() - Vec2::splat(36.0)).max(Vec2::splat(20.0));
        let z = (room.x / size.x).min(room.y / size.y);
        (z, framing.center().to_vec2() - size * z / 2.)
    };
    workspace.unit = unit;
    let (mut z, mut at) = view.map_or(fit, |(z, at)| (z * unit, at));
    if !at.is_finite() {
        at = rect.center().to_vec2() - size * z / 2.;
        *view = Some((z / unit, at));
    }
    if r.dragged() {
        at += r.drag_delta();
        *view = Some((z / unit, at));
    }
    let mut zoom_around = |p: Vec2, k: f32| {
        if k != 1.0 {
            let next = (z * k).clamp(0.01, 64.0);
            at = p - (p - at) * (next / z);
            z = next;
            *view = Some((z / unit, at));
        }
    };
    zoom_around(
        rect.center().to_vec2(),
        workspace.zoom_by.take().unwrap_or(1.),
    );
    if let Some(p) = r.hover_pos() {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
        zoom_around(p.to_vec2(), pinch * (scroll * 0.004).exp());
    }
    let ppp = ui.ctx().pixels_per_point();
    if workspace.zoom != z {
        workspace.zoom = z;
        ui.ctx().request_repaint();
    }
    let origin = if (z * ppp - 1.).abs() < 0.0001 {
        pos2((at.x * ppp).round() / ppp, (at.y * ppp).round() / ppp)
    } else {
        at.to_pos2()
    };
    Rect::from_min_size(origin, size * z)
}
fn pattern_centre(
    ui: &mut Ui,
    area: Rect,
    rect: Rect,
    shape: &mut halfgrain::params::Shape,
) -> (Pos2, bool) {
    let place = |s: &halfgrain::params::Shape| {
        area.min
            + area.size()
                * vec2(
                    0.5 + s.centre_x as f32 / 100.,
                    0.5 + s.centre_y as f32 / 100.,
                )
    };
    let handle = ui
        .interact(
            Rect::from_center_size(place(shape), Vec2::splat(24.)).intersect(rect),
            ui.scope_id().with("pattern centre"),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::Move)
        .on_hover_text("Drag to move the centre. Double-click to put it back.");
    if handle.double_clicked() {
        (shape.centre_x, shape.centre_y) = (0., 0.);
    } else if handle.drag_delta() != Vec2::ZERO
        && let Some(at) = handle.interact_pointer_pos()
    {
        let at = (at - area.min) / area.size() * 100. - Vec2::splat(50.);
        let snap = |v: f32| (f64::from(v) * 2.).round().clamp(-200., 200.) / 2.;
        (shape.centre_x, shape.centre_y) = (snap(at.x), snap(at.y));
    }
    (place(shape), handle.hovered() || handle.dragged())
}
fn draw_canvas_handles(ui: &Ui, rect: Rect, centre: Option<(Pos2, bool)>, hovered: bool) {
    if let Some((at, active)) = centre
        && (active || hovered)
    {
        let pen = ui.painter().with_clip_rect(rect);
        let accent = ui.visuals().selection.bg_fill;
        pen.circle(
            at,
            11.,
            Color32::from_black_alpha(if active { 220 } else { 190 }),
            Stroke::new(1.5, if active { accent } else { Color32::WHITE }),
        );
        pen.circle_filled(at, 3., if active { accent } else { Color32::WHITE });
    }
    if ui.input(|i| !i.raw.hovered_files.is_empty()) {
        ui.painter().rect_stroke(
            rect.shrink(10.0),
            8.0,
            Stroke::new(4.0, ui.visuals().selection.bg_fill),
            StrokeKind::Inside,
        );
    }
}

fn draw_divider(ui: &Ui, rect: Rect, divider: f32) {
    let pen = ui.painter();
    pen.vline(
        divider,
        rect.y_range(),
        Stroke::new(3., Color32::from_black_alpha(140)),
    );
    pen.vline(divider, rect.y_range(), Stroke::new(1., Color32::WHITE));
    let center = pos2(divider, rect.center().y);
    pen.circle(
        center,
        10.,
        Color32::from_gray(35),
        Stroke::new(1., Color32::WHITE),
    );
    for dx in [-2., 2.] {
        pen.vline(
            divider + dx,
            center.y - 4.0..=center.y + 4.,
            Stroke::new(1., Color32::WHITE),
        );
    }
}

impl App {
    fn workspace_input(&mut self, ctx: &egui::Context) {
        self.project_events(ctx);

        let paths: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        #[cfg(target_os = "macos")]
        let paths = paths
            .into_iter()
            .chain(documents::take(ctx))
            .collect::<Vec<_>>();
        if !paths.is_empty() {
            self.worker.open(paths);
        }
        if self.studio.imports.is_empty() {
            self.shortcuts(ctx);
        }
    }

    fn workspace_windows(&mut self, ctx: &egui::Context) {
        if self.workspace.styles_open {
            let mut open = true;
            egui::Window::new("Styles")
                .open(&mut open)
                .default_width(280.)
                .min_width(220.)
                .vscroll(true)
                .show(ctx, |ui| self.styles_ui(ui));
            self.workspace.styles_open = open;
        }
        if self.lab.open {
            self.lab_ui(ctx);
        }
        if self.export_open {
            self.export_ui(ctx);
        } else {
            self.import_ui(ctx);
        }
    }

    fn record_edit(&mut self, ctx: &egui::Context, before: Params, typed: bool) {
        self.workspace.feedback.clear();
        if !self.dragging || typed {
            self.undo.push(history::Record::new(before));
            if self.undo.len() > 100 {
                self.undo.remove(0);
            }
        }
        self.dragging = !typed && ctx.input(|i| i.pointer.primary_down());
        self.redo.clear();
        if let Some(d) = self.docs.get_mut(self.current) {
            d.book.history.clear_redo();
        }
        self.refresh();
    }

    fn finish_edits(&mut self, ctx: &egui::Context, before: Params, finish_image: bool) {
        if matches!(self.params.output, Output::Native(_)) && !native_available(&self.params) {
            self.params.output = Output::Auto;
        }
        let typed = widgets::take_typed(ctx);
        if let Some(step) = self.history.take() {
            self.step_history(step);
        } else if !self.studio.switch && self.params != before {
            self.record_edit(ctx, before, typed);
        } else if self.requested_adjusted != (self.workspace.mode == Preview::Adjusted)
            || finish_image
            || (!self.dragging && self.requested != self.quality)
        {
            self.request_preview();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut finish_image = false;
        if ui.input(|i| !i.pointer.primary_down() || i.pointer.any_pressed()) {
            finish_image = self.image_drag.take().is_some();
            self.dragging = false;
        }
        self.studio.switch = false;
        let mut before = self.params.clone();
        self.receive(&ctx);
        if self.studio.switch {
            before = self.params.clone();
            self.studio.switch = false;
        }
        self.workspace_input(&ctx);
        self.panels(ui);
        self.workspace_windows(&ctx);
        self.finish_edits(&ctx, before, finish_image);
    }

    fn auto_save_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(30)
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("show_tooltips", self.show_tooltips.to_string());
        for (key, value) in [
            (
                "recent_projects",
                serde_json::to_string(&self.studio.recent),
            ),
            ("recovery", self.recovery_data()),
            ("params", serde_json::to_string(self.batch_params())),
            ("preview_quality", serde_json::to_string(&self.quality)),
            ("palettes", self.palettes.saved.write()),
            ("user_settings", self.saved_settings.write()),
        ] {
            if let Ok(v) = value {
                storage.set_string(key, v);
            }
        }
    }
}

fn image_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter(
        "Images, videos and projects",
        &[IMAGE_TYPES, VIDEO_TYPES, &["halfgrain"]].concat(),
    )
}

fn toggle(pal: &mut [Swatch], i: usize) -> bool {
    let others = pal
        .iter()
        .enumerate()
        .any(|(j, s)| j != i && !s.off && s.merged.is_none());
    let allowed = pal[i].off || others;
    if allowed {
        let off = !pal[i].off;
        for (j, s) in pal.iter_mut().enumerate() {
            if i == j || s.merged == Some(i) {
                s.off = off;
            }
        }
    }
    allowed
}

fn merge(pal: &mut [Swatch], from: &[usize], into: usize) {
    let print = pal[into].print;
    for (i, s) in pal.iter_mut().enumerate() {
        if i == into || s.merged == Some(into) {
            s.off = false;
        }
    }
    for (i, s) in pal.iter_mut().enumerate() {
        if i != into && (from.contains(&i) || s.merged.is_some_and(|m| from.contains(&m))) {
            *s = Swatch {
                source: s.source,
                print,
                off: false,
                merged: Some(into),
            };
        }
    }
}

fn fit_texture(img: egui::ColorImage, max: usize) -> egui::ColorImage {
    let [w, h] = img.resolution();
    if w.max(h) <= max {
        return img;
    }
    let k = w.max(h).div_ceil(max);
    let size = [w.div_ceil(k), h.div_ceil(k)];
    let px = (0..size[0] * size[1])
        .map(|i| img.pixels()[i / size[0] * k * w + i % size[0] * k])
        .collect();
    egui::ColorImage::new(size, px)
}

fn draw_original(
    painter: &egui::Painter,
    src: &Source,
    cache: &mut HashMap<(usize, usize), TextureHandle>,
    area: Rect,
    z: Vec2,
) {
    const TILE: usize = 512;
    let visible = painter.clip_rect();
    if !visible.is_positive() {
        return;
    }
    let first = (visible.min - area.min) / z;
    let end = (visible.max - area.min) / z;
    let (width, height) = src.raster_size();
    let xs = (first.x as usize / TILE)..((end.x.ceil() as usize).min(width).div_ceil(TILE));
    let ys = (first.y as usize / TILE)..((end.y.ceil() as usize).min(height).div_ceil(TILE));
    cache.retain(|(x, y), _| xs.contains(x) && ys.contains(y));
    for ty in ys {
        for tx in xs.clone() {
            let (x, y) = (tx * TILE, ty * TILE);
            let (w, h) = ((width - x).min(TILE), (height - y).min(TILE));
            let texture = cache.entry((tx, ty)).or_insert_with(|| {
                let mut bytes = Vec::with_capacity(w * h * 4);
                for row in y..y + h {
                    for col in x..x + w {
                        bytes.extend_from_slice(&src.rgba8(col, row));
                    }
                }
                painter.ctx().load_texture(
                    "Original tile",
                    egui::ColorImage::from_rgba_unmultiplied([w, h], &bytes),
                    TextureOptions::NEAREST,
                )
            });
            painter.image(
                texture.id(),
                Rect::from_min_size(
                    area.min + vec2(x as f32, y as f32) * z,
                    vec2(w as f32, h as f32) * z,
                ),
                FULL_UV,
                Color32::WHITE,
            );
        }
    }
}

fn checker(p: &egui::Painter, area: Rect, origin: Pos2) {
    let p = p.with_clip_rect(p.clip_rect().intersect(area));
    p.rect_filled(area, 0.0, Color32::from_gray(235));
    const S: f32 = 10.0;
    let first = ((area.min - origin) / S).floor();
    let count = (area.size() / S).ceil() + Vec2::splat(1.0);
    for j in 0..count.y as i32 {
        for i in 0..count.x as i32 {
            let (cx, cy) = (first.x as i32 + i, first.y as i32 + j);
            if (cx + cy) % 2 == 0 {
                p.rect_filled(
                    Rect::from_min_size(origin + vec2(cx as f32, cy as f32) * S, Vec2::splat(S)),
                    0.0,
                    Color32::from_gray(190),
                );
            }
        }
    }
}

fn main() -> eframe::Result {
    #[cfg(target_os = "macos")]
    documents::install();
    let paths: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .filter(|a| !a.to_string_lossy().starts_with("-psn_"))
        .map(PathBuf::from)
        .collect();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Halfgrain")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/Halfgrain.png"))
                    .expect("bundled Halfgrain icon"),
            )
            .with_inner_size([1380.0, 880.0])
            .with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "halfgrain",
        options,
        Box::new(|cc| {
            #[cfg(target_os = "macos")]
            let paths = paths
                .into_iter()
                .chain(documents::take(&cc.egui_ctx))
                .collect();
            let mut app = App::new(cc, paths);
            app.install_menu(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::{App as _, Storage};
    use std::collections::BTreeMap;
    #[derive(Default)]
    struct Memory(BTreeMap<String, String>);
    impl Storage for Memory {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.into(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    #[test]
    fn discarded_preview_cannot_lower_drag_quality() {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![]);
        app.shown = 1;
        app.request = 2;
        let result = |id| worker::PreviewResult {
            id,
            quality: app.quality,
            elapsed: std::time::Duration::from_millis(100),
            video: None,
            image: egui::ColorImage::filled([1, 1], egui::Color32::BLACK),
            cover: (1, 1),
            palette: None,
            coverage: vec![],
        };
        let current = result(2);
        app.accept_preview(&ctx, result(1));
        assert!(!app.slow);
        app.accept_preview(&ctx, current);
        assert!(app.slow);
    }

    #[test]
    fn palette_persistence_and_history() {
        let ctx = egui::Context::default();
        let mut cc = eframe::CreationContext::_new_kittest(ctx);
        let mut app = App::new(&cc, vec![]);
        let mut store = Memory::default();
        let mut inks = vec![Swatch::new([10; 3]), Swatch::new([245; 3])];
        inks[0].print = [10, 24, 72];
        app.params.size = 6.;
        let before = app.params.clone();
        app.undo.push(history::Record::new(before.clone()));
        app.params.mode = Mode::Indexed;
        app.params.palette = Some(inks.clone());
        app.palettes.saved.insert("Indigo".into(), inks.clone());
        app.step_history(Step::Back);
        assert_eq!(app.params, before);
        app.step_history(Step::Forward);
        assert_eq!(app.params.palette, Some(inks.clone()));
        app.save(&mut store);
        cc.storage = Some(&store);
        let restored = App::new(&cc, vec![]);
        assert_eq!(restored.palettes.saved["Indigo"], inks);
        assert_eq!(restored.params, app.params);
    }

    #[test]
    fn user_settings_roundtrip_and_native_exports_double() {
        let ctx = egui::Context::default();
        let mut store = Memory::default();
        store.set_string("user_settings", r#"{"My ink":{"size":6.0}}"#.into());
        let mut cc = eframe::CreationContext::_new_kittest(ctx.clone());
        cc.storage = Some(&store);
        let mut app = App::new(&cc, vec![]);
        assert_eq!(app.saved_settings.len(), 1);
        assert_eq!(app.saved_settings["My ink"].size, 6.);
        let mut storage = Memory::default();
        app.save(&mut storage);
        assert!(
            storage
                .get_string("user_settings")
                .unwrap()
                .contains("My ink")
        );
        let mut frame = eframe::Frame::_new_kittest();
        let draw = |app: &mut App, frame: &mut eframe::Frame| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(760., 480.))),
                ..Default::default()
            };
            ctx.run_ui(input, |ui| app.ui(ui, frame))
                .textures_delta
                .clear();
        };
        let start = std::time::Instant::now();
        while app.docs.is_empty() {
            draw(&mut app, &mut frame);
            assert!(start.elapsed().as_secs() < 10, "{}", app.status);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.params.size = 4.;
        app.params.output = Output::Native(2);
        app.refresh();
        let f = halfgrain::engine::RenderRequest::production(
            &app.docs[0].source,
            &app.params,
            app.params.output,
        )
        .render()
        .unwrap();
        let (gw, gh) = halfgrain::engine::dither_grid(&app.docs[0].source, &app.params).unwrap();
        assert_eq!((f.width, f.height), (gw * 2, gh * 2));
        app.params.output = Output::Custom {
            width: 320,
            height: 202,
        };
        app.refresh();
        draw(&mut app, &mut frame);
        assert_eq!(
            app.params.output,
            Output::Custom {
                width: 320,
                height: 202
            }
        );
    }

    #[test]
    fn one_unreadable_style_does_not_cost_the_others() {
        let ctx = egui::Context::default();
        let mut store = Memory::default();
        let styles = r#"{"Kept":{"size":6.0},"Newer":{"size":"from the future"}}"#;
        store.set_string("user_settings", styles.into());
        let mut cc = eframe::CreationContext::_new_kittest(ctx);
        cc.storage = Some(&store);
        let mut app = App::new(&cc, vec![]);
        assert_eq!(app.saved_settings["Kept"].size, 6.);
        assert!(!app.saved_settings.contains_key("Newer"));
        let mut saved = Memory::default();
        app.save(&mut saved);
        let saved = saved.get_string("user_settings").unwrap();
        assert!(saved.contains("Kept") && saved.contains("from the future"));
    }

    #[test]
    fn the_checkerboard_stays_inside_its_area() {
        let ctx = egui::Context::default();
        let area = Rect::from_min_size(pos2(20., 20.), vec2(325., 240.));
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            checker(ui.painter(), area, area.min)
        });
        out.textures_delta.clear();
        let painted = out
            .shapes
            .iter()
            .map(|s| s.shape.visual_bounding_rect().intersect(s.clip_rect))
            .filter(|r| r.is_positive())
            .fold(Rect::NOTHING, Rect::union);
        assert_eq!(painted, area);
    }
}
