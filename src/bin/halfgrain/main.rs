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
mod library;
mod palettes;
mod patterns;
mod picker;
mod preview;
use crate::preview::PreviewState;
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
use widgets::{int_slider, ramp, segments, slider, tile};
use worker::{Event, PreviewContent, PreviewJob, Worker};

const SAMPLE: &[u8] = include_bytes!("../../../assets/sample.jpg");
const VIDEO_TYPES: &[&str] = &["mov", "mp4", "m4v", "webm", "mkv", "avi"];
const IMAGE_TYPES: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff", "ppm", "pgm", "pbm", "pam", "pnm",
];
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
    studio: projects::Studio,
    worker: Worker,
    events: Receiver<Event>,
    store: projects::DocumentStore,
    palettes: palettes::Palettes,
    saved_settings: Library<Params>,
    timeline_defaults: halfgrain::motion::Timeline,
    revision: u64,

    extracted: Option<Vec<Swatch>>,
    preview: PreviewState,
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
}

fn preference<T: serde::de::DeserializeOwned + Default>(saved: Option<String>) -> T {
    saved
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

fn read_palettes(json: &str) -> Library<Vec<Swatch>> {
    let mut palettes = Library::read(json);
    for inks in palettes.values_mut() {
        halfgrain::params::sanitise_swatches(inks);
    }
    palettes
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
        let palettes = saved("palettes")
            .as_deref()
            .map_or_else(Library::default, read_palettes);
        let (worker, events) = Worker::new(cc.egui_ctx.clone());
        let sample = paths.is_empty();
        if sample {
            worker.open_bytes("sample".into(), SAMPLE.into());
        } else {
            worker.open(paths);
        }
        let studio = projects::Studio::new(saved("recent_projects"), saved("recovery"));
        let mut status = studio.recovery_warning().to_owned();
        if palettes.damaged() || saved_settings.damaged() {
            if !status.is_empty() {
                status.push(' ');
            }
            status.push_str("Unreadable library data will be kept in preferences.");
        }
        Self {
            status,
            studio,
            worker,
            events,
            browser: browser::Browser::default(),
            store: projects::DocumentStore::new(
                params,
                sample,
                preference(saved("pattern_defaults")),
            ),
            palettes: palettes::Palettes {
                saved: palettes,
                ..Default::default()
            },
            saved_settings,
            timeline_defaults: saved("timeline_defaults")
                .and_then(|s| serde_json::from_str::<halfgrain::motion::Timeline>(&s).ok())
                .filter(|t| t.validate().is_ok() && t.clip.is_none())
                .map(|t| timeline::preferences(&t))
                .unwrap_or_default(),
            revision: 0,
            extracted: None,
            preview: PreviewState::new(preference(saved("preview_quality"))),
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

    fn preview_plate(&self) -> Option<usize> {
        let p = &self.store.active.params;
        self.patterns.solo.filter(|&i| {
            p.mode == Mode::Overprint && i < p.overprint.inks.len() && !self.previewing_variations()
        })
    }

    fn request_preview(&mut self) {
        let keyed = self.animating_palette();
        if !keyed {
            self.studio.player.discard_palette_preview();
        }
        let Some(d) = self.store.current() else {
            return;
        };
        let adjusted = self.workspace.preview_mode() == Preview::Adjusted;
        let solo = self.preview_plate();
        self.patterns.solo = solo;
        self.preview
            .set_palette_preview(self.studio.player.palette_preview.is_some());
        let request = self.preview.begin(adjusted, solo, self.dragging);
        let draft = self.palettes.draft();
        let extracting = matches!(
            self.studio.player.palette_preview,
            Some(timeline::PalettePreview::CurrentImage)
        );
        let content = if !adjusted
            && !extracting
            && (draft.is_none() || keyed)
            && let Some(frame) = self.variation_frame()
        {
            if keyed && draft.is_none() {
                self.extracted = self.frame_params().palette;
            }
            PreviewContent::Variations(Box::new(frame))
        } else {
            let (params, reference, steady) = if extracting {
                // Extract from the evaluated source at the playhead. A palette
                // key stores these inks, never a link to the automatic palette.
                let mut params = self.frame_params();
                params.palette = None;
                params.recolour_reference = None;
                params.disabled_inks.clear();
                params.ink_edits.clear();
                (params, None, None)
            } else if let Some(adjustment) = draft.filter(|_| !keyed) {
                // A palette draft previews the base picture locally, without changing playback.
                let mut params = self.store.active.params.clone();
                adjustment.set_inks(&mut params);
                (params, None, None)
            } else {
                let (params, reference) = self.preview_frames();
                (params, reference, self.steady_request())
            };
            if keyed && draft.is_none() {
                self.extracted.clone_from(&params.palette);
            }
            PreviewContent::Live {
                params: Box::new(params),
                reference,
                adjusted: adjusted || extracting,
                solo,
                image_drag: self.image_drag.clone(),
                steady,
            }
        };
        self.worker.preview(
            PreviewJob {
                video: self.video_request(),
                id: request.id,
                source: d.source.clone(),
                proxy: d.proxy.clone(),
                content,
                quality: request.quality,
            },
            // Temporary previews must leave playback history intact.
            self.dragging
                || draft.is_some()
                || self.workspace.holding_adjusted
                || self.studio.player.palette_preview.is_some(),
        );
    }

    fn set_quality(&mut self, quality: Quality) {
        if self.preview.set_quality(quality) {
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
        self.discard_palette_adjustment();
        self.patterns.target = Default::default();
        self.patterns.colour_plate = 0;
        self.patterns.solo = None;
        if previous != self.store.active.params.algorithm {
            self.browser.reveal_pattern = true;
        }
        self.dragging = false;
        self.history = None;
        self.image_drag = None;
        self.studio.player = Default::default();
        self.studio.switch = true;
        self.original_tiles.clear();
        if let Some(start) = self.doc().and_then(|d| {
            let t = &d.book.timeline;
            (self.workspace.timeline_open
                || t.clip.is_some()
                || t.has_variations()
                || !t.macros.is_empty()
                || !t.palette.keys.is_empty()
                || t.timing.active())
            .then_some(t.start_frame)
        }) {
            self.studio.player.seek(start);
        }
        self.extracted = None;
        self.fit_canvas();
        self.selected.clear();
        self.preview.reset_document();
        self.refresh();
    }

    fn apply(&mut self, mut p: Params) -> bool {
        p.sync_pattern_colours();
        let target = self.patterns.target.active(&p);
        if self.active_algorithm() != target.algorithm(&p) {
            self.browser.reveal_pattern = true;
        }
        if self.store.active.params.overprint.inks.len() != p.overprint.inks.len() {
            self.patterns.colour_plate = target.plate;
            self.patterns.solo = None;
        }
        self.patterns.target = target;
        self.selected.clear();
        let changed = self.store.active.params != p;
        self.store.active.params = p;
        changed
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
        if !book.variations.is_empty() {
            self.worker
                .variations(id, proxy.clone(), book.jobs(), false);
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

    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(e) = self.events.try_recv() {
            self.handle_event(ctx, e);
        }
    }

    fn handle_event(&mut self, ctx: &egui::Context, event: Event) {
        match event {
            Event::SaveFailed(id, error) => self.finish_save(id, Err(error)),
            Event::Saved(id, path, session, linked, revision) => {
                self.finish_save(id, Ok((path, *session, linked, revision)))
            }
            Event::Variation(id, key, reference, img) => {
                if let Some(source) = &reference
                    && let Some((frame, _)) = &self.studio.player.original
                    && !source.ptr_eq(&Arc::downgrade(frame))
                {
                    return;
                }
                self.accept_variation(ctx, id, key, reference.is_some(), img);
            }
            Event::MovieRelinked(id, token, result) => self.accept_movie_relink(id, token, result),
            Event::VideoImport(mut import) => {
                if let Err(message) = import.restore_range(self.store.docs()) {
                    self.status = message.into();
                    return;
                }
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
                    return;
                }
                if let Some(request) = self.palettes.import_preview.take() {
                    if self.animating_palette() && request == self.preview.latest().id {
                        self.selected.clear();
                        self.preview_palette(Some(p));
                    }
                } else {
                    self.selected.clear();
                    self.replace_palette(Some(p));
                }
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
        self.adjust_palette_ui(ctx);
        if self.export_open {
            self.export_ui(ctx);
        } else {
            self.import_ui(ctx);
        }
    }

    fn record_edit(&mut self, ctx: &egui::Context, before: history::SettingsEdit, typed: bool) {
        let base = &self.store.active.params;
        if self.studio.player.previewing()
            && self.doc().is_some_and(|d| {
                let t = &d.book.timeline;
                (t.has_variations() && base.output == before.params.output)
                    || (base.mode == Mode::Indexed
                        && !t.palette.keys.is_empty()
                        && base.palette != before.params.palette)
            })
        {
            self.workspace
                .feedback
                .notify("Bypass animation to see base edits".into());
        } else {
            self.workspace.feedback.clear();
        }
        if !self.dragging || typed {
            history::push(&mut self.store.active.undo, before);
        }
        self.dragging = !typed && ctx.input(|i| i.pointer.primary_down());
        self.store.active.redo.clear();
        if let Some((d, _)) = self.store.editing() {
            d.book.history.clear_redo();
        }
        self.refresh();
    }

    fn finish_edits(
        &mut self,
        ctx: &egui::Context,
        before: Params,
        locks: Option<history::HeldLocks>,
        finish_image: bool,
    ) {
        validate_output(&mut self.store.active.params);
        let typed = widgets::take_typed(ctx);
        if let Some(step) = self.history.take() {
            self.step_history(step);
        } else if !self.studio.switch && self.store.active.params != before {
            let mut edit = history::SettingsEdit::new(before);
            if let (Some(locks), Some(doc)) = (locks, self.doc()) {
                edit = edit.with_lock_changes(doc, locks);
            }
            self.record_edit(ctx, edit, typed);
        } else if finish_image
            || self.preview.needs_refresh(
                self.workspace.preview_mode() == Preview::Adjusted,
                self.patterns.solo,
                self.dragging,
            )
        {
            self.request_preview();
        }
    }
}

fn validate_output(params: &mut Params) {
    if matches!(params.output, Output::Native(_)) && !native_available(params) {
        params.output = Output::Auto;
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut finish_image = false;
        let (down, pressed) = ui.input(|i| (i.pointer.primary_down(), i.pointer.any_pressed()));
        if !down || pressed {
            finish_image = self.image_drag.take().is_some();
        }
        if pressed {
            self.dragging = false;
        }
        self.studio.switch = false;
        let mut before = self.store.active.params.clone();
        self.receive(&ctx);
        if self.studio.switch {
            before = self.store.active.params.clone();
            self.studio.switch = false;
        }
        let locks = self.doc().map(history::HeldLocks::capture);
        self.workspace_input(&ctx);
        self.panels(ui);
        self.workspace_windows(&ctx);
        // Sliders can deliver a final move with mouse-up. Keep the previous
        // gesture through that update so it shares the same undo entry.
        self.dragging &= down;
        self.finish_edits(&ctx, before, locks, finish_image);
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
        self.palettes.saved.save(storage, "palettes");
        self.saved_settings.save(storage, "user_settings");
        if self.studio.preserve_recovery(storage)
            && let Ok(data) = self.recovery_data()
        {
            storage.set_string("recovery", data);
        }
        storage.set_string("show_tooltips", self.show_tooltips.to_string());
        for (key, value) in [
            (
                "recent_projects",
                serde_json::to_string(&self.studio.recent),
            ),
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
            (
                "export_options",
                serde_json::to_string(&self.export_options),
            ),
            (
                "preview_quality",
                serde_json::to_string(&self.preview.quality()),
            ),
        ] {
            if let Ok(v) = value {
                storage.set_string(key, v);
            }
        }
    }
}

fn image_only_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("Images", IMAGE_TYPES)
}

fn open_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter(
        "Images, videos and projects",
        &[IMAGE_TYPES, VIDEO_TYPES, &["halfgrain"]].concat(),
    )
}

fn toggle(pal: &mut [Swatch], i: usize) -> bool {
    let others = pal.iter().enumerate().any(|(j, s)| j != i && s.active());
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
    pal[into].off = false;
    for (i, s) in pal.iter_mut().enumerate() {
        if i != into && (from.contains(&i) || s.merged.is_some_and(|m| from.contains(&m))) {
            s.merged = Some(into);
        }
    }
    halfgrain::params::sync_merged_swatches(pal);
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

fn app_icon() -> egui::IconData {
    // Let the Dock keep the bundle's size-specific icon after launch.
    #[cfg(target_os = "macos")]
    if std::env::current_exe().is_ok_and(|exe| exe.ends_with("Contents/MacOS/Halfgrain")) {
        return egui::IconData::default();
    }
    eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/Halfgrain.png"))
        .expect("bundled Halfgrain icon")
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
            .with_icon(app_icon())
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
    use std::time::{Duration, Instant};

    pub(crate) struct TestWait {
        operation: &'static str,
        deadline: Instant,
    }

    impl TestWait {
        pub(crate) fn new(operation: &'static str) -> Self {
            Self {
                operation,
                deadline: Instant::now() + Duration::from_secs(30),
            }
        }

        fn fail(&self, app: &App, reason: &str) -> ! {
            let docs = app.store.docs();
            let saves: Vec<_> = docs
                .iter()
                .filter(|d| d.book.saving.is_some())
                .map(|d| &d.name)
                .collect();
            panic!(
                "{reason} waiting for {}. Documents={}, saving={saves:?}, pending save={}, imports={}, preview={}/{}, rendering={}, frame={}, extracting inks={}, exporting={}, status={:?}, preview error={:?}",
                self.operation,
                docs.len(),
                app.studio.pending_save.is_some(),
                app.studio.imports.len(),
                app.preview.settled_id(),
                app.preview.latest().id,
                app.preview.pending(),
                app.studio.player.frame,
                app.studio.player.extracting_inks(),
                app.exporting,
                app.status,
                app.preview.error(),
            )
        }

        fn remaining(&self, app: &App) -> Duration {
            self.deadline
                .checked_duration_since(Instant::now())
                .unwrap_or_else(|| self.fail(app, "Timed out"))
        }

        pub(crate) fn poll(&self, app: &App) {
            std::thread::sleep(self.remaining(app).min(Duration::from_millis(5)));
        }

        pub(crate) fn next_event(&self, app: &App) -> Event {
            match app.events.recv_timeout(self.remaining(app)) {
                Ok(Event::Failed { id, error }) if id == app.preview.latest().id => {
                    self.fail(app, &error)
                }
                Ok(Event::Message(error)) => self.fail(app, &error),
                Ok(event) => event,
                Err(error) => self.fail(app, &error.to_string()),
            }
        }
    }

    impl App {
        pub(crate) fn wait_for(
            &mut self,
            ctx: &egui::Context,
            operation: &'static str,
            ready: impl Fn(&App) -> bool,
        ) {
            let wait = TestWait::new(operation);
            while !ready(self) {
                let event = wait.next_event(self);
                self.handle_event(ctx, event);
            }
        }
    }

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
        app.preview.begin(false, None, false);
        app.preview.invalidate();
        app.preview.begin(false, None, false);
        let result = |id| worker::PreviewResult {
            id,
            quality: app.preview.quality(),
            elapsed: std::time::Duration::from_millis(100),
            video: None,
            image: egui::ColorImage::filled([1, 1], egui::Color32::BLACK),
            cover: (1, 1),
            palette: None,
            coverage: vec![],
        };
        let current = result(2);
        app.accept_preview(&ctx, result(1));
        assert!(!app.preview.slow());
        app.accept_preview(&ctx, current);
        assert!(app.preview.slow());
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
        let edit = history::SettingsEdit::new(before.clone());
        app.store.active.undo.push(history::Record::new(edit));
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
        app.wait_for(&ctx, "opening the sample image", |a| a.doc().is_some());
        draw(&mut app, &mut frame);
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
