#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod browser;
mod canvas;
#[cfg(test)]
use canvas::{checker, draw_original};
mod catalogue;
mod design;
#[cfg(target_os = "macos")]
mod documents;
mod export;
mod history;
mod icons;
use icons::Icon;
mod inspector;
mod lab;
mod library;
mod palettes;
mod patterns;
mod picker;
mod projects;
use projects::{Command, EditAction, SaveMode, ViewAction};
mod styles;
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
    store: projects::DocumentStore,
    palettes: palettes::Palettes,
    saved_settings: Library<Params>,
    timeline_defaults: halfgrain::motion::Timeline,
    revision: u64,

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

fn preference<T: serde::de::DeserializeOwned + Default>(saved: Option<String>) -> T {
    saved
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, paths: Vec<PathBuf>) -> Self {
        design::install(&cc.egui_ctx);
        let saved = |key| cc.storage.and_then(|s| s.get_string(key));
        let show_tooltips = saved("show_tooltips").as_deref() != Some("false");
        design::tooltips(&cc.egui_ctx, show_tooltips);
        let mut params = preference::<Params>(saved("params")).sanitised();
        params.sync_pattern_colours();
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
            lab: preference::<lab::Lab>(saved("lab")).restore(),
            studio: projects::Studio::new(saved("recent_projects"), saved("recovery")),
            worker,
            events,
            browser: browser::Browser::default(),
            store: projects::DocumentStore::new(
                params,
                sample,
                preference(saved("pattern_defaults")),
            ),
            palettes: palettes::Palettes {
                saved: saved("palettes").map_or_else(Library::default, |s| Library::read(&s)),
                ..Default::default()
            },
            saved_settings,
            timeline_defaults: saved("timeline_defaults")
                .and_then(|s| serde_json::from_str::<halfgrain::motion::Timeline>(&s).ok())
                .filter(|t| t.validate().is_ok() && t.clip.is_none())
                .map(|t| timeline::preferences(&t))
                .unwrap_or_default(),
            revision: 0,
            preview: None,
            extracted: None,
            coverage: vec![],
            rendering: false,
            quality: preference(saved("preview_quality")),
            request: 0,
            requested: Quality::default(),
            requested_adjusted: false,
            shown: 0,
            slow: false,
            tiles: HashMap::new(),
            patterns: Default::default(),
            history: None,
            dragging: false,
            image_drag: None,
            selected: vec![],
            view: None,
            workspace: preference(saved("workspace")),
            show_tooltips,
            original_tiles: HashMap::new(),
            export_open: false,
            export_options: preference(saved("export_options")),
            exporting: false,
            status: String::new(),
            preview_error: None,
        }
    }

    fn doc(&self) -> Option<&Doc> {
        self.store.current()
    }

    fn refresh(&mut self) {
        if !self.studio.switch {
            self.remember_pattern();
        }
        self.revision += 1;
        if self.store.active.params.mode != Mode::Indexed
            || self.store.active.params.palette.is_some()
        {
            self.extracted = None;
        }
        self.request_preview();
    }

    fn request_preview(&mut self) {
        let Some(d) = self.store.current() else {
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
        let previous = self.store.active.params.algorithm;
        if self.store.select(i) {
            self.document_changed(previous);
        }
    }

    fn document_changed(&mut self, previous: Algorithm) {
        self.patterns.target = Default::default();
        if previous != self.store.active.params.algorithm {
            self.browser.reveal_pattern = true;
        }
        self.dragging = false;
        self.history = None;
        self.image_drag = None;
        self.studio.player = Default::default();
        self.studio.switch = true;
        self.original_tiles.clear();
        self.studio.player.open = self.workspace.timeline_open
            || self.doc().is_some_and(|d| d.book.timeline.clip.is_some());
        self.preview = None;
        self.extracted = None;
        self.coverage.clear();
        self.fit_canvas();
        self.selected.clear();
        self.shown = self.request;
        self.slow = false;
        self.refresh();
    }

    fn apply(&mut self, mut p: Params) {
        p.sync_pattern_colours();
        let target = self.patterns.target.active(&p);
        if self.active_algorithm() != target.algorithm(&p) {
            self.browser.reveal_pattern = true;
        }
        self.patterns.target = target;
        self.selected.clear();
        self.store.active.params = p;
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
        let id = self.store.next_id();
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
            && let Some(index) = self.store.docs().iter().position(|d| d.book.owns(path))
        {
            self.select(index);
            self.status = "Already open".into();
            return;
        }
        book.initialise(self.store.batch_params());
        book.apply_defaults(&self.timeline_defaults, self.store.batch_patterns());
        self.offer_recovery(&mut book);
        if let Some(p) = &book.path {
            self.studio.remember(p);
        }
        if !book.shots.is_empty() {
            self.worker.snapshots(id, proxy.clone(), book.jobs(), false);
        }
        let previous = self.store.active.params.algorithm;
        let changed = self.store.insert(Doc {
            book: *book,
            id,
            name,
            source,
            proxy,
            thumb,
            icon,
            original,
        });
        if changed {
            self.forget_tiles();
            self.document_changed(previous);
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
                self.extracted = palette.filter(|_| {
                    self.store.active.params.mode == Mode::Indexed
                        && self.store.active.params.palette.is_none()
                });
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
                    import.restore_range(self.store.docs());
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
                Event::StyleTile(token, name, image, colours) => {
                    if let Some(styles) = &mut self.workspace.styles {
                        styles.receive(ctx, token, name, image, colours);
                    }
                }
                Event::Tile {
                    token,
                    id,
                    algorithm,
                    image,
                } => {
                    if token.strong_count() > 0 && self.store.docs().iter().any(|d| d.id == id) {
                        let t = ctx.load_texture(algorithm.id(), image, TextureOptions::LINEAR);
                        self.tiles.insert((id, algorithm), t);
                    }
                }
                Event::Palette(id, p) => {
                    if id != self.revision {
                        continue;
                    }
                    self.selected.clear();
                    self.store.active.params.palette = Some(p);
                    self.clear_ink_pairs();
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
                    for (i, d) in self.store.docs().iter().enumerate() {
                        let r = ui
                            .add(
                                egui::Image::new(&d.icon)
                                    .fit_to_exact_size(vec2(48.0, 48.0))
                                    .sense(Sense::click()),
                            )
                            .on_hover_text(format!("{}\nRight-click to close", d.name));
                        design::thumbnail(ui, &r, r.rect, i == self.store.current_index());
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
        let previous = self.store.active.params.algorithm;
        if self.store.close(i) {
            self.document_changed(previous);
        }
        self.forget_tiles();
    }

    fn forget_tiles(&mut self) {
        let open = |id: u64| self.store.docs().iter().any(|d| d.id == id);
        self.tiles.retain(|(id, _), _| open(*id));
    }

    fn timeline_visible(&self) -> bool {
        self.studio.player.open && self.doc().is_some()
    }

    fn snapshots_visible(&self) -> bool {
        self.studio.show && !self.studio.player.open && self.doc().is_some()
    }

    fn panels(&mut self, ui: &mut Ui) {
        let frame = egui::Frame::side_top_panel(ui.style());
        egui::Panel::top("bar")
            .frame(frame.inner_margin(egui::Margin::symmetric(design::PANEL_PADDING, 7)))
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status")
            .frame(frame.inner_margin(egui::Margin::symmetric(design::PANEL_PADDING, 3)))
            .show(ui, |ui| self.footer(ui));
        if self.timeline_visible() {
            egui::Panel::bottom("timeline")
                .frame(frame.inner_margin(egui::Margin::symmetric(design::PANEL_PADDING, 7)))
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
            .frame(frame.inner_margin(design::PANEL_PADDING))
            .show_collapsible(ui, &mut library_open, |ui| self.sidebar(ui));
        let mut inspector_open = !self.workspace.hide_right;
        let inspector = egui::Panel::right("inspector")
            .resizable(true)
            .drag_to_open(false)
            .default_size(316.)
            .size_range(300.0..=(ui.available_width() - 180.).clamp(300., 480.))
            .frame(frame.inner_margin(egui::Margin::symmetric(0, design::PANEL_PADDING)))
            .show_collapsible(ui, &mut inspector_open, |ui| self.inspector(ui));
        if self.store.docs().len() > 1 {
            egui::Panel::bottom("pictures").show(ui, |ui| self.strip(ui));
        }
        if self.snapshots_visible() {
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
        self.shortcuts(ctx);
    }

    fn workspace_windows(&mut self, ctx: &egui::Context) {
        if let Some(mut styles) = self.workspace.styles.take()
            && styles.show(self, ctx)
        {
            self.workspace.styles = Some(styles);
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
            self.store.active.undo.push(history::Record::new(before));
            if self.store.active.undo.len() > 100 {
                self.store.active.undo.remove(0);
            }
        }
        self.dragging = !typed && ctx.input(|i| i.pointer.primary_down());
        self.store.active.redo.clear();
        if let Some((d, _)) = self.store.editing() {
            d.book.history.clear_redo();
        }
        self.refresh();
    }

    fn finish_edits(&mut self, ctx: &egui::Context, before: Params, finish_image: bool) {
        if matches!(self.store.active.params.output, Output::Native(_))
            && !native_available(&self.store.active.params)
        {
            self.store.active.params.output = Output::Auto;
        }
        let typed = widgets::take_typed(ctx);
        if let Some(step) = self.history.take() {
            self.step_history(step);
        } else if !self.studio.switch && self.store.active.params != before {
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
        let mut before = self.store.active.params.clone();
        self.receive(&ctx);
        if self.studio.switch {
            before = self.store.active.params.clone();
            self.studio.switch = false;
        }
        self.workspace_input(&ctx);
        self.panels(ui);
        self.workspace_windows(&ctx);
        self.finish_edits(&ctx, before, finish_image);
        if let Some((id, mode)) = self.studio.pending_save.take()
            && self.doc().is_some_and(|doc| doc.id == id)
        {
            self.save_project(mode);
        }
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
            ("params", serde_json::to_string(self.store.batch_params())),
            (
                "pattern_defaults",
                serde_json::to_string(&self.store.batch_patterns()),
            ),
            (
                "timeline_defaults",
                serde_json::to_string(&self.timeline_defaults),
            ),
            ("workspace", serde_json::to_string(&self.workspace)),
            ("lab", serde_json::to_string(&self.lab)),
            (
                "export_options",
                serde_json::to_string(&self.export_options),
            ),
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
            documents::configure_window(cc);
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
    pub(crate) struct Memory(BTreeMap<String, String>);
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
        app.store.active.params.size = 6.;
        let before = app.store.active.params.clone();
        app.store
            .active
            .undo
            .push(history::Record::new(before.clone()));
        app.store.active.params.mode = Mode::Indexed;
        app.store.active.params.palette = Some(inks.clone());
        app.palettes.saved.insert("Indigo".into(), inks.clone());
        app.step_history(Step::Back);
        assert_eq!(app.store.active.params, before);
        app.step_history(Step::Forward);
        assert_eq!(app.store.active.params.palette, Some(inks.clone()));
        app.save(&mut store);
        cc.storage = Some(&store);
        let restored = App::new(&cc, vec![]);
        assert_eq!(restored.palettes.saved["Indigo"], inks);
        assert_eq!(restored.store.active.params, app.store.active.params);
    }

    #[test]
    fn saved_motion_takes_precedence_over_the_first_tile() {
        use halfgrain::engine::temporal::MotionKind;
        let mut cc = eframe::CreationContext::_new_kittest(egui::Context::default());
        let mut app = App::new(&cc, vec![]);
        assert_eq!(app.store.active.params.temporal.kind, MotionKind::ALL[0]);
        app.store.active.params.temporal.kind = MotionKind::Drift;
        let mut storage = Memory::default();
        app.save(&mut storage);
        cc.storage = Some(&storage);
        let restored = App::new(&cc, vec![]);
        assert_eq!(
            restored.store.active.params.temporal.kind,
            MotionKind::Drift
        );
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
        while app.store.docs().is_empty() {
            draw(&mut app, &mut frame);
            assert!(start.elapsed().as_secs() < 10, "{}", app.status);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.store.active.params.size = 4.;
        app.store.active.params.output = Output::Native(2);
        app.refresh();
        let f = halfgrain::engine::RenderRequest::production(
            &app.store.docs()[0].source,
            &app.store.active.params,
            app.store.active.params.output,
        )
        .render()
        .unwrap();
        let (gw, gh) =
            halfgrain::engine::dither_grid(&app.store.docs()[0].source, &app.store.active.params)
                .unwrap();
        assert_eq!((f.width, f.height), (gw * 2, gh * 2));
        app.store.active.params.output = Output::Custom {
            width: 320,
            height: 202,
        };
        app.refresh();
        draw(&mut app, &mut frame);
        assert_eq!(
            app.store.active.params.output,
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
