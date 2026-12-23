use super::*;
use halfgrain::project::{Project, Revision, Session, Snapshot, SourceFile};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) struct Shot {
    pub(super) key: u64,
    pub(super) thumb: Option<TextureHandle>,
    pub(super) data: Snapshot,
}
pub(super) struct Book {
    pub(super) pattern_choices: HashMap<Algorithm, Algorithm>,
    pub(super) patterns: HashMap<Algorithm, halfgrain::project::PatternSettings>,
    pub(super) history: history::Local,
    crc: u32,
    pub(super) timeline: halfgrain::motion::Timeline,
    source: SourceFile,
    origin: Option<PathBuf>,
    initial: Option<Box<Params>>,
    independent: bool,
    pub(super) path: Option<PathBuf>,
    pub(super) saved: Option<Session>,
    revision: Option<Revision>,
    pub(super) linked: bool,
    pub(super) saving: Option<PathBuf>,
    pub(super) shots: Vec<Shot>,
    next: u64,
    pub(super) compare: Option<u64>,
    pub(super) reference: Option<TextureHandle>,
    pub(super) parked: Option<history::Parked>,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum CloseDecision {
    Ready,
    Confirm,
    Busy,
}

impl CloseDecision {
    fn allowed(self, confirm: impl FnOnce() -> bool) -> bool {
        match self {
            Self::Ready => true,
            Self::Confirm => confirm(),
            Self::Busy => false,
        }
    }
}

impl Book {
    fn close_decision(&self, p: &Params) -> CloseDecision {
        if self.saving.is_some() {
            CloseDecision::Busy
        } else if self.dirty(p) {
            CloseDecision::Confirm
        } else {
            CloseDecision::Ready
        }
    }

    fn accept_snapshot(
        &mut self,
        ctx: &egui::Context,
        key: u64,
        large: bool,
        img: egui::ColorImage,
    ) {
        if large && self.compare != Some(key) {
            return;
        }
        let Some(shot) = self.shots.iter_mut().find(|s| s.key == key) else {
            return;
        };
        let texture = ctx.load_texture("snapshot", img, TextureOptions::NEAREST);
        if large {
            self.reference = Some(texture);
        } else {
            shot.thumb = Some(texture);
        }
    }

    pub(super) fn new(source: SourceFile, project: Option<(PathBuf, Session, Revision)>) -> Self {
        let (path, saved, revision) = match project {
            Some((path, session, revision)) => (Some(path), Some(session), Some(revision)),
            None => (None, None, None),
        };
        let linked = path.is_some() && source.path.is_some();
        let parked = saved.as_ref().map(|s| (s.params.clone(), vec![], vec![]));
        let shots: Vec<_> = saved
            .iter()
            .flat_map(|s| s.snapshots.iter().cloned())
            .enumerate()
            .map(|(i, data)| Shot {
                key: i as u64,
                thumb: None,
                data,
            })
            .collect();
        Self {
            pattern_choices: saved
                .as_ref()
                .map(|s| s.pattern_choices.clone())
                .unwrap_or_default(),
            patterns: saved
                .as_ref()
                .map(|s| s.patterns.clone())
                .unwrap_or_default(),
            history: Default::default(),
            crc: crc32fast::hash(&source.bytes),
            origin: source.path.clone(),
            initial: None,
            independent: path.is_some(),
            source,
            path,
            timeline: saved
                .as_ref()
                .map(|s| s.timeline.clone())
                .unwrap_or_default(),
            saved,
            revision,
            linked,
            saving: None,
            next: shots.len() as u64,
            shots,
            compare: None,
            reference: None,
            parked,
        }
    }
    pub(super) fn initialise(&mut self, batch: &Params) {
        if self.path.is_some() {
            return;
        }
        if let Some(clip) = &self.timeline.clip {
            self.origin = Some(clip.path.clone());
            self.independent = true;
            self.parked = Some((batch.clone(), vec![], vec![]));
        }
        if self.origin.is_some() {
            self.initial = Some(Box::new(batch.clone()));
        }
    }
    pub(super) fn independent(&self) -> bool {
        self.independent || self.path.is_some() || self.saving.is_some()
    }
    fn recovery_path(&self) -> Option<&PathBuf> {
        self.path.as_ref().or(self.origin.as_ref())
    }
    pub(super) fn owns(&self, path: &std::path::Path) -> bool {
        self.path.iter().chain(&self.saving).any(|p| p == path ||
            matches!((files::destination_key(p), files::destination_key(path)), (Ok(a),Ok(b)) if a == b))
    }
    pub(super) fn jobs(&self) -> Vec<(u64, Params)> {
        self.shots
            .iter()
            .map(|s| (s.key, s.data.params.clone()))
            .collect()
    }
    fn session(&self, p: &Params) -> Session {
        Session {
            pattern_choices: self.pattern_choices.clone(),
            patterns: self.patterns.clone(),
            timeline: self.timeline.clone(),
            params: p.clone(),
            snapshots: self.shots.iter().map(|s| s.data.clone()).collect(),
        }
    }
    pub(super) fn dirty(&self, p: &Params) -> bool {
        let p = self.parked.as_ref().map_or(p, |s| &s.0);
        match &self.saved {
            None => {
                !self.shots.is_empty()
                    || self.timeline != Default::default()
                    || self.initial.as_deref().is_some_and(|initial| {
                        initial != p
                            || !self.pattern_choices.is_empty()
                            || !self.patterns.is_empty()
                    })
            }
            Some(s) => {
                self.pattern_choices != s.pattern_choices
                    || self.patterns != s.patterns
                    || self.timeline != s.timeline
                    || s.params != *p
                    || !s.snapshots.iter().eq(self.shots.iter().map(|s| &s.data))
            }
        }
    }
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Recovery {
    crc: u32,
    saved: Option<Session>,
    draft: Session,
}
#[derive(Default)]
pub(super) struct Studio {
    pub(super) imports: std::collections::VecDeque<timeline::Import>,
    pub(super) poster_id: u64,
    recovery: HashMap<PathBuf, Vec<Recovery>>,

    pub(super) player: timeline::Player,
    pub(super) cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(target_os = "macos")]
    events: Option<Receiver<muda::MenuEvent>>,
    pub(super) recent: Vec<PathBuf>,
    pub(super) show: bool,
    pub(super) switch: bool,
    closing: bool,
    batch: Option<history::Parked>,
    #[cfg(target_os = "macos")]
    menu: Option<muda::Menu>,
    #[cfg(target_os = "macos")]
    tooltip_item: Option<muda::CheckMenuItem>,
}
impl Studio {
    pub(super) fn new(recent: Option<String>, recovery: Option<String>) -> Self {
        Self {
            recovery: recovery
                .and_then(|s| {
                    serde_json::from_str(&s).ok().or_else(|| {
                        let old: HashMap<PathBuf, Recovery> = serde_json::from_str(&s).ok()?;
                        Some(
                            old.into_iter()
                                .map(|(path, draft)| (path, vec![draft]))
                                .collect(),
                        )
                    })
                })
                .unwrap_or_default(),
            recent: recent
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
            ..Default::default()
        }
    }
    fn take_draft(&mut self, book: &Book) -> Option<Recovery> {
        let path = book.recovery_path()?;
        let drafts = self.recovery.get_mut(path)?;
        let index = drafts.iter().position(|r| {
            book.crc == r.crc && book.saved == r.saved && r.draft.timeline.validate().is_ok()
        })?;
        let draft = drafts.remove(index);
        if drafts.is_empty() {
            self.recovery.remove(path);
        }
        Some(draft)
    }
    pub(super) fn remember(&mut self, path: &PathBuf) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.clone());
        self.recent.truncate(10);
    }
}
impl App {
    pub(super) fn recovery_data(&self) -> serde_json::Result<String> {
        let mut drafts: HashMap<&PathBuf, Vec<&Recovery>> = self
            .studio
            .recovery
            .iter()
            .map(|(path, entries)| (path, entries.iter().collect()))
            .collect();
        let mut changes = Vec::new();
        if !self.studio.closing {
            for d in &self.docs {
                let b = &d.book;
                let p = self.document_params(b);
                if let Some(path) = b.recovery_path()
                    && b.dirty(p)
                {
                    changes.push((
                        path,
                        Recovery {
                            crc: b.crc,
                            saved: b.saved.clone(),
                            draft: b.session(p),
                        },
                    ));
                }
            }
        }
        for (path, draft) in &changes {
            drafts.entry(path).or_default().push(draft);
        }
        serde_json::to_string(&drafts)
    }
    pub(super) fn offer_recovery(&mut self, book: &mut Book) {
        let Some(path) = book.recovery_path() else {
            return;
        };
        let Some(r) = self.studio.take_draft(book) else {
            return;
        };
        if rfd::MessageDialog::new()
            .set_title("Halfgrain")
            .set_description(format!("Recover unsaved changes to {}?", files::stem(path)))
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            != rfd::MessageDialogResult::Yes
        {
            return;
        }
        book.independent = true;
        book.pattern_choices = r.draft.pattern_choices;
        book.patterns = r.draft.patterns;
        book.timeline = r.draft.timeline;
        book.parked = Some((r.draft.params.sanitised(), vec![], vec![]));
        book.shots = r
            .draft
            .snapshots
            .into_iter()
            .enumerate()
            .map(|(key, mut data)| {
                data.params = data.params.sanitised();
                Shot {
                    key: key as u64,
                    thumb: None,
                    data,
                }
            })
            .collect();
        book.next = book.shots.len() as u64;
    }
    pub(super) fn document_params<'a>(&'a self, book: &'a Book) -> &'a Params {
        if let Some(state) = &book.parked {
            &state.0
        } else if book.independent() {
            &self.params
        } else {
            self.batch_params()
        }
    }
    pub(super) fn batch_params(&self) -> &Params {
        self.studio.batch.as_ref().map_or(&self.params, |s| &s.0)
    }
    pub(super) fn park_initial_batch(&mut self) {
        self.studio.batch = Some((self.params.clone(), vec![], vec![]));
    }
    pub(super) fn park(&mut self) {
        if let Some(d) = self.docs.get_mut(self.current) {
            let state = (
                self.params.clone(),
                std::mem::take(&mut self.undo),
                std::mem::take(&mut self.redo),
            );
            if d.book.independent() {
                d.book.parked = Some(state);
            } else {
                self.studio.batch = Some(state);
            }
        }
    }
    pub(super) fn restore_batch(&mut self) {
        if let Some((p, undo, redo)) = self.studio.batch.take() {
            self.undo = undo;
            self.redo = redo;
            self.apply(p);
        } else {
            self.undo.clear();
            self.redo.clear();
        }
    }
    fn book_mut(&mut self, id: u64) -> Option<&mut Book> {
        self.docs
            .iter_mut()
            .find(|d| d.id == id)
            .map(|d| &mut d.book)
    }
    pub(super) fn accept_snapshot(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        key: u64,
        large: bool,
        img: egui::ColorImage,
    ) {
        if let Some(book) = self.book_mut(id) {
            book.accept_snapshot(ctx, key, large, img);
        }
    }

    pub(super) fn finish_save(
        &mut self,
        id: u64,
        result: Result<(PathBuf, Session, bool, Revision), String>,
    ) {
        let Some(book) = self.book_mut(id) else {
            return;
        };
        if book.saving.is_none() {
            return;
        }
        match result {
            Ok((path, session, linked, revision)) => {
                if book.saving.as_ref() != Some(&path) {
                    return;
                }
                book.saving = None;
                book.saved = Some(session);
                book.revision = Some(revision);
                book.path = Some(path.clone());
                book.linked = linked;
                self.studio.remember(&path);
                self.status = format!("Saved {}", path.display());
            }
            Err(error) => {
                book.saving = None;
                self.status = error;
            }
        }
    }

    pub(super) fn can_close(&self, i: usize) -> bool {
        let b = &self.docs[i].book;
        b.close_decision(self.document_params(b)).allowed(discard)
    }
    fn save_project(&mut self, as_new: bool, linked: bool) {
        let Some(doc) = self.doc() else { return };
        let b = &doc.book;
        if b.saving.is_some() {
            return;
        }
        let existing = b.path.clone().filter(|_| !as_new);
        let current_path = existing.is_some();
        let linked = if current_path { b.linked } else { linked };
        let Some(path) = existing.or_else(|| {
            rfd::FileDialog::new()
                .add_filter("Halfgrain", &["halfgrain"])
                .set_file_name(format!("{}.halfgrain", doc.name))
                .save_file()
        }) else {
            return;
        };
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("halfgrain"))
        {
            self.status = "Use the .halfgrain extension".into();
            return;
        }
        if self
            .docs
            .iter()
            .any(|d| d.id != doc.id && d.book.owns(&path))
        {
            self.status = "That project is open in another document".into();
            return;
        }
        let expected = if b.owns(&path) {
            b.revision
        } else {
            match Revision::read(&path) {
                Ok(revision) => revision,
                Err(e) => {
                    self.status = format!("Cannot check destination: {e}");
                    return;
                }
            }
        };
        let id = doc.id;
        let project = Project {
            source: b.source.clone(),
            session: b.session(&self.params),
        };
        if !self.docs[self.current].book.independent() {
            self.park_initial_batch();
            self.docs[self.current].book.independent = true;
        }
        self.docs[self.current].book.saving = Some(path.clone());
        self.status = "Saving project…".into();
        self.worker.spawn(move |send| {
            send(match project.save_checked(&path, linked, expected) {
                Ok(revision) => Event::Saved(id, path, Box::new(project.session), linked, revision),
                Err(e) => Event::SaveFailed(id, format!("Cannot save project: {e}")),
            })
        });
    }
    fn capture(&mut self, params: Params) {
        let Some(d) = self.docs.get_mut(self.current) else {
            return;
        };
        let b = &mut d.book;
        let key = b.next;
        b.next += 1;
        self.worker
            .snapshots(d.id, d.proxy.clone(), vec![(key, params.clone())], false);
        b.shots.push(Shot {
            key,
            thumb: None,
            data: Snapshot {
                name: format!("{} {}", params.algorithm.label(), key + 1),
                params,
                created: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            },
        });
        b.history.record(history::Edit::Remove(key));
        self.redo.clear();
        self.studio.show = true;
        self.hide_timeline();
    }

    fn snapshot_action(&mut self, key: u64, action: ShotAction) {
        let d = &mut self.docs[self.current];
        let Some(index) = d.book.shots.iter().position(|s| s.key == key) else {
            return;
        };
        let s = &d.book.shots[index];
        match action {
            ShotAction::Restore | ShotAction::Duplicate => {
                let params = s.data.params.clone();
                if matches!(action, ShotAction::Restore) {
                    self.apply(params);
                } else {
                    self.capture(params);
                }
            }
            ShotAction::Export => {
                if !self.exporting
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("PNG", &["png"])
                        .set_file_name("snapshot.png")
                        .save_file()
                {
                    self.exporting = true;
                    self.worker.export(vec![(
                        d.source.clone(),
                        files::ExportKind::Image(path),
                        s.data.params.clone(),
                    )]);
                }
            }
            ShotAction::Delete => {
                let shot = d.book.shots.remove(index);
                d.book
                    .history
                    .record(history::Edit::Restore(index, Box::new(shot)));
                self.redo.clear();
                if d.book.compare == Some(key) {
                    d.book.compare = None;
                    d.book.reference = None;
                    self.workspace.mode = Preview::Dithered;
                }
            }

            ShotAction::Compare => {
                d.book.compare = Some(key);
                d.book.reference = s.thumb.clone();
                self.worker.snapshots(
                    d.id,
                    d.proxy.clone(),
                    vec![(key, s.data.params.clone())],
                    true,
                );
                self.workspace.mode = Preview::Split;
            }
        }
    }
    pub(super) fn snapshots_ui(&mut self, ui: &mut Ui) {
        let mut capture = None;

        let mut action = None;
        ui.horizontal(|ui| {
            ui.strong("Snapshots").on_hover_text(
                "Snapshots store settings. Thumbnails and PNG exports use the base image.",
            );
            if ui
                .button("+ Capture")
                .on_hover_text("Capture current settings  ⌘K")
                .clicked()
            {
                capture = Some(self.params.clone());
            }
            if self.docs[self.current].book.compare.is_some()
                && ui.button("End comparison").clicked()
            {
                let b = &mut self.docs[self.current].book;
                b.compare = None;
                b.reference = None;
                self.workspace.mode = Preview::Dithered;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Hide").clicked() {
                    self.studio.show = false;
                }
            });
        });
        let d = &mut self.docs[self.current];
        egui::ScrollArea::horizontal()
            .id_salt(("shots", d.id))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if d.book.shots.is_empty() {
                        ui.weak("Capture a treatment to compare or restore it later.");
                    }
                    for s in &mut d.book.shots {
                        ui.push_id(s.key, |ui| {
                            ui.vertical(|ui| {
                                let r = s.thumbnail(ui, d.book.compare == Some(s.key));

                                if r.clicked() {
                                    let command = if ui.input(|i| i.modifiers.shift) {
                                        ShotAction::Compare
                                    } else {
                                        ShotAction::Restore
                                    };
                                    action = Some((s.key, command));
                                }
                                r.context_menu(|ui| {
                                    for (label, command) in ShotAction::MENU {
                                        if ui.button(label).clicked() {
                                            action = Some((s.key, command));
                                            ui.close();
                                        }
                                    }
                                });
                                let name = egui::TextEdit::singleline(&mut s.data.name);
                                ui.add(name.desired_width(108.).char_limit(60));
                            });
                        });
                    }
                });
            });

        if let Some((key, command)) = action {
            self.snapshot_action(key, command);
        }
        if let Some(p) = capture {
            self.capture(p);
        }
    }

    fn open_menu(&mut self, ui: &mut Ui) {
        if ui.button("Open…    ⌘O").clicked() {
            ui.close();
            self.open_images();
        }
        if !self.studio.recent.is_empty() {
            ui.menu_button("Recent projects", |ui| {
                for path in &self.studio.recent {
                    if ui
                        .button(files::stem(path))
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        self.worker.open(vec![path.clone()]);
                        ui.close();
                    }
                }
            });
        }
        if ui.button("Relink project…").clicked() {
            ui.close();
            if let Some(p) = rfd::FileDialog::new()
                .add_filter("Project", &["halfgrain"])
                .pick_file()
                && let Some(src) = image_dialog().pick_file()
            {
                self.worker.load(vec![p], Some(src));
            }
        }
    }
    fn save_menu(&mut self, ui: &mut Ui) {
        if ui.button("Save project    ⌘S").clicked() {
            ui.close();
            self.save_project(false, false);
        }
        if ui.button("Save embedded copy…").clicked() {
            ui.close();
            self.save_project(true, false);
        }
        if self.doc().is_some_and(|d| d.book.source.path.is_some())
            && ui.button("Save linked copy…").clicked()
        {
            ui.close();
            self.save_project(true, true);
        }
    }
    pub(super) fn project_menu(&mut self, ui: &mut Ui) {
        let dirty = self
            .doc()
            .is_some_and(|d| d.book.dirty(self.document_params(&d.book)));
        ui.menu_button(if dirty { "File •" } else { "File" }, |ui| {
            self.open_menu(ui);
            ui.separator();
            self.save_menu(ui);
            ui.separator();
            if ui.button("Styles…").clicked() {
                self.workspace.styles_open = true;
                ui.close();
            }
            if ui.button("Capture snapshot    ⌘K").clicked() {
                ui.close();
                self.capture(self.frame_params());
            }
            if ui.checkbox(&mut self.studio.show, "Snapshots").changed() {
                self.hide_timeline();
            }
            if ui
                .checkbox(&mut self.studio.player.open, "Timeline")
                .changed()
                && !self.studio.player.open
            {
                self.hide_timeline();
            }
            if ui
                .checkbox(&mut self.show_tooltips, "Show tooltips")
                .changed()
            {
                design::tooltips(ui.ctx(), self.show_tooltips);
                #[cfg(target_os = "macos")]
                if let Some(item) = &self.studio.tooltip_item {
                    item.set_checked(self.show_tooltips);
                }
            }
            ui.separator();
            if ui.button("Export…    ⌘E").clicked() {
                ui.close();
                self.export_open = self.doc().is_some();
            }
        });
    }

    #[cfg(target_os = "macos")]
    fn menu_command(&mut self, ctx: &egui::Context, id: &str) {
        match id {
            "tooltips" => {
                if let Some(item) = &self.studio.tooltip_item {
                    self.show_tooltips = item.is_checked();
                    design::tooltips(ctx, self.show_tooltips);
                }
            }
            "open" => self.open_images(),
            "save" => self.save_project(false, false),
            "saveas" => self.save_project(true, false),
            "capture" => self.capture(self.frame_params()),
            "shots" => {
                self.hide_timeline();
                self.studio.show = !self.studio.show
            }
            "timeline" => {
                if self.studio.player.open {
                    self.hide_timeline()
                } else {
                    self.studio.player.open = true
                }
            }
            "export" => self.export_open = self.doc().is_some(),
            "fit" => self.fit_canvas(),
            "undo" => self.history = Some(Step::Back),
            "redo" => self.history = Some(Step::Forward),
            "invert" => self.params.invert = !self.params.invert,
            "quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            _ => {}
        }
    }
    fn request_close(&mut self, ctx: &egui::Context) {
        let decision = if self.exporting {
            CloseDecision::Busy
        } else {
            self.docs
                .iter()
                .map(|d| d.book.close_decision(self.document_params(&d.book)))
                .max()
                .unwrap_or(CloseDecision::Ready)
        };
        if !decision.allowed(discard) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        } else {
            self.studio.closing = true;
        }
    }
    pub(super) fn project_events(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.studio.closing {
            self.request_close(ctx);
        }
        #[cfg(target_os = "macos")]
        while let Some(event) = self
            .studio
            .events
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
        {
            if !self.export_open && self.studio.imports.is_empty() {
                self.menu_command(ctx, &event.id.0);
            }
        }
        if self.export_open || !self.studio.imports.is_empty() {
            return;
        }
        if !ctx.text_edit_focused() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S)) {
                self.save_project(true, false);
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
                self.save_project(false, false);
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
                self.capture(self.frame_params());
            }
        }
    }
    pub(super) fn install_menu(&mut self, _ctx: &egui::Context) {
        #[cfg(target_os = "macos")]
        {
            use muda::{Menu, MenuItem, PredefinedMenuItem as Native, Submenu};
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = _ctx.clone();
            muda::MenuEvent::set_event_handler(Some(move |event| {
                let _ = tx.send(event);
                ctx.request_repaint();
            }));
            self.studio.events = Some(rx);
            let menu = Menu::new();
            let app = Submenu::new("Halfgrain", true);
            let _ = app.append(&Native::about(
                Some("About Halfgrain"),
                Some(muda::AboutMetadata {
                    name: Some("Halfgrain".into()),
                    version: Some(env!("CARGO_PKG_VERSION").into()),
                    copyright: Some("Copyright © 2026 Antoine Crettenand · MIT License".into()),
                    ..Default::default()
                }),
            ));
            let _ = app.append(&Native::hide(None));
            let _ = app.append(&MenuItem::with_id("quit", "Quit Halfgrain", true, None));
            let _ = menu.append(&app);
            for (title, items) in [
                (
                    "File",
                    &[
                        ("open", "Open…"),
                        ("save", "Save Project"),
                        ("saveas", "Save As…"),
                        ("export", "Export…"),
                    ][..],
                ),
                ("Edit", &[("undo", "Undo"), ("redo", "Redo")]),
                (
                    "Image",
                    &[("invert", "Invert"), ("capture", "Capture Snapshot")],
                ),
                (
                    "View",
                    &[
                        ("fit", "Fit Canvas"),
                        ("shots", "Toggle Snapshots"),
                        ("timeline", "Toggle Timeline"),
                    ],
                ),
            ] {
                let sub = Submenu::new(title, true);
                for &(id, label) in items {
                    let _ = sub.append(&MenuItem::with_id(id, label, true, None));
                }
                if title == "File" {
                    let item = muda::CheckMenuItem::with_id(
                        "tooltips",
                        "Show tooltips",
                        true,
                        self.show_tooltips,
                        None,
                    );
                    let _ = sub.append(&Native::separator());
                    let _ = sub.append(&item);
                    self.studio.tooltip_item = Some(item);
                }
                let _ = menu.append(&sub);
            }
            menu.init_for_nsapp();
            self.studio.menu = Some(menu);
        }
    }
}
fn discard() -> bool {
    rfd::MessageDialog::new()
        .set_title("Halfgrain")
        .set_description("Discard unsaved settings, timeline changes and snapshots?")
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}

#[derive(Clone, Copy)]
enum ShotAction {
    Restore,
    Compare,
    Duplicate,
    Export,
    Delete,
}
impl ShotAction {
    const MENU: [(&'static str, Self); 5] = [
        ("Restore", Self::Restore),
        ("Compare", Self::Compare),
        ("Duplicate", Self::Duplicate),
        ("Export PNG…", Self::Export),
        ("Delete", Self::Delete),
    ];
}

impl Shot {
    fn thumbnail(&self, ui: &mut Ui, selected: bool) -> egui::Response {
        let (rect, r) = ui.allocate_exact_size(vec2(116., 62.), Sense::click());
        ui.painter()
            .rect_filled(rect, 2., ui.visuals().extreme_bg_color);
        if let Some(t) = &self.thumb {
            let size = t.resolution_vec2();
            let fit = (rect.width() / size.x).min(rect.height() / size.y);
            let image = Rect::from_center_size(rect.center(), size * fit);
            ui.painter().image(t.id(), image, FULL_UV, Color32::WHITE);
        }
        if selected || r.hovered() {
            let line = Stroke::new(1., ui.visuals().selection.bg_fill);
            ui.painter().rect_stroke(rect, 2., line, StrokeKind::Inside);
        }
        r.on_hover_text("Click to restore · Shift-click to compare · Right-click for options")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_revision() -> Revision {
        Revision::read(std::path::Path::new("tests/fixtures/v1-embedded.halfgrain"))
            .unwrap()
            .unwrap()
    }
    use Algorithm::*;

    #[test]
    fn close_prompts_only_for_unsaved_changes_and_a_save_blocks_quit() {
        assert!(CloseDecision::Ready.allowed(|| panic!()));
        assert!(!CloseDecision::Busy.allowed(|| panic!()));
        assert!(!CloseDecision::Confirm.allowed(|| false));
        assert!(CloseDecision::Confirm.allowed(|| true));
        assert_eq!(
            CloseDecision::Confirm.max(CloseDecision::Busy),
            CloseDecision::Busy
        );
    }

    #[test]
    fn recovery_matches_source_and_saved_revision_before_consuming_one_draft() {
        let source = SourceFile {
            name: "image".into(),
            path: None,
            bytes: Arc::from(SAMPLE),
        };
        let path = PathBuf::from("test.halfgrain");
        let book = Book::new(
            source,
            Some((path.clone(), Session::default(), fixture_revision())),
        );
        let draft = |crc, saved, frames| Recovery {
            crc,
            saved,
            draft: Session {
                timeline: halfgrain::motion::Timeline {
                    frames,
                    ..Default::default()
                },
                ..Default::default()
            },
        };
        let entries = vec![
            draft(!book.crc, book.saved.clone(), 10),
            draft(book.crc, None, 20),
            draft(book.crc, book.saved.clone(), 1),
            draft(book.crc, book.saved.clone(), 30),
            draft(book.crc, book.saved.clone(), 40),
        ];
        let data = serde_json::to_string(&HashMap::from([(path.clone(), entries)])).unwrap();
        let mut studio = Studio::new(None, Some(data));
        for frames in [30, 40] {
            assert_eq!(
                studio.take_draft(&book).unwrap().draft.timeline.frames,
                frames
            );
        }
        assert!(studio.take_draft(&book).is_none());
        assert_eq!(studio.recovery[&path].len(), 3);
    }

    #[test]
    fn imported_image_keeps_unsaved_pattern_edits_when_active_params_return_to_initial() {
        let mut book = Book::new(
            SourceFile {
                name: "test.jpg".into(),
                path: Some("test.jpg".into()),
                bytes: Arc::from(SAMPLE),
            },
            None,
        );
        let initial = Params::default();
        book.initialise(&initial);
        assert!(!book.dirty(&initial));
        book.pattern_choices.insert(Jarvis, Stucki);
        assert_eq!(book.close_decision(&initial), CloseDecision::Confirm);
        book.pattern_choices.clear();
        book.patterns.insert(
            Atkinson,
            halfgrain::project::PatternSettings::capture(&Params {
                algorithm: Atkinson,
                size: 6.,
                ..Default::default()
            }),
        );
        assert!(book.dirty(&initial));
        book.patterns.clear();
        assert!(!book.dirty(&initial));
    }

    #[test]
    fn tile_choices_survive_reopening_and_stay_local_to_the_document() {
        let source = SourceFile {
            name: "test.jpg".into(),
            path: None,
            bytes: Arc::from(SAMPLE),
        };
        let mut book = Book::new(source.clone(), None);
        book.pattern_choices.insert(Jarvis, Stucki);
        let params = Params {
            algorithm: Atkinson,
            ..Default::default()
        };
        let session = book.session(&params);
        let json = serde_json::to_vec(&session).unwrap();
        let restored = Book::new(
            source.clone(),
            Some((
                "test.hg".into(),
                serde_json::from_slice(&json).unwrap(),
                fixture_revision(),
            )),
        );
        assert_eq!(restored.pattern_choices[&Jarvis], Stucki);
        assert!(!restored.dirty(&params));
        assert!(Book::new(source, None).pattern_choices.is_empty());
    }

    #[test]
    fn late_snapshots_and_in_flight_work_respect_document_lifecycle() {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![]);
        let wait = |app: &mut App, ready: fn(&App) -> bool| {
            let start = std::time::Instant::now();
            while !ready(app) {
                app.receive(&ctx);
                assert!(start.elapsed().as_secs() < 20, "{}", app.status);
                std::thread::sleep(std::time::Duration::from_millis(3));
            }
        };
        wait(&mut app, |a| !a.docs.is_empty());
        assert!(!app.docs[0].book.dirty(&app.params));
        assert!(app.can_close(0));
        app.docs[0].book.saving = Some("pending.halfgrain".into());
        assert!(!app.can_close(0));
        app.request_close(&ctx);
        assert!(!app.studio.closing);
        let stale = app.docs[0].book.session(&app.params);
        app.finish_save(
            app.docs[0].id,
            Ok(("other.halfgrain".into(), stale, false, fixture_revision())),
        );
        assert!(app.docs[0].book.saving.is_some());
        assert!(app.docs[0].book.path.is_none());
        app.docs[0].book.saving = None;
        app.request_close(&ctx);
        assert!(app.studio.closing);
        app.studio.closing = false;
        let id = app.docs[0].id;
        app.capture(app.params.clone());
        assert_eq!(
            app.docs[0].book.close_decision(&app.params),
            CloseDecision::Confirm
        );
        let key = app.docs[0].book.shots[0].key;
        let image = || egui::ColorImage::filled([2, 2], Color32::BLACK);
        app.accept_snapshot(&ctx, id, key, true, image());
        assert!(app.docs[0].book.reference.is_none());
        app.docs[0].book.compare = Some(key);
        app.accept_snapshot(&ctx, id, key, true, image());
        assert!(app.docs[0].book.reference.is_some());
        app.worker.open_bytes("other".into(), SAMPLE.into());
        wait(&mut app, |a| a.docs.len() == 2);
        app.select(1);
        app.docs[0].book.shots[0].thumb = None;
        app.accept_snapshot(&ctx, id, key, false, image());
        assert!(app.docs[0].book.shots[0].thumb.is_some());
        app.capture(app.params.clone());
        app.accept_snapshot(&ctx, id, key, false, image());
        assert!(app.docs[1].book.shots[0].thumb.is_none());
        app.select(0);
        app.snapshot_action(key, ShotAction::Delete);
        app.accept_snapshot(&ctx, id, key, true, image());
        assert!(app.docs[0].book.reference.is_none());
        app.docs.remove(0);
        app.accept_snapshot(&ctx, id, key, false, image());
        assert!(app.docs[0].book.shots[0].thumb.is_none());
    }

    #[test]
    fn save_and_menu_actions_use_the_current_document() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(&cc, vec![]);
        let start = std::time::Instant::now();
        let wait = |app: &mut App| {
            while app.docs.is_empty() || app.docs[0].book.saving.is_some() {
                app.receive(&ctx);
                assert!(start.elapsed().as_secs() < 20);
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
        };
        wait(&mut app);
        let path =
            std::env::temp_dir().join(format!("hg-ui-save-{}.halfgrain", std::process::id()));
        app.docs[0].book.path = Some(path.clone());
        app.params.invert = true;
        app.capture(app.params.clone());
        app.save_project(false, false);
        app.params.invert = false;
        wait(&mut app);
        assert!(app.docs[0].book.dirty(&app.params));
        let saved = Project::open(&path, None).unwrap();
        assert!(saved.session.params.invert);
        assert!(saved.session.snapshots[0].params.invert);
        app.save_project(false, false);
        wait(&mut app);
        assert!(!app.docs[0].book.dirty(&app.params));
        std::fs::write(&path, b"newer external edits").unwrap();
        app.params.invert = true;
        app.save_project(false, false);
        wait(&mut app);
        assert!(app.status.contains("Save As"), "{}", app.status);
        assert!(app.docs[0].book.dirty(&app.params));
        assert_eq!(std::fs::read(&path).unwrap(), b"newer external edits");
        std::fs::remove_file(path).unwrap();
        app.exporting = true;
        app.request_close(&ctx);
        assert!(!app.studio.closing);
        app.exporting = false;
        let key = app.docs[0].book.shots[0].key;
        app.snapshot_action(key, ShotAction::Restore);
        assert!(app.params.invert);
        app.snapshot_action(key, ShotAction::Duplicate);
        assert_eq!(app.docs[0].book.shots.len(), 2);
        app.snapshot_action(key, ShotAction::Compare);
        assert_eq!(app.docs[0].book.compare, Some(key));
        app.snapshot_action(key, ShotAction::Delete);
        assert_eq!(app.docs[0].book.shots.len(), 1);
        assert!(app.docs[0].book.compare.is_none());
        #[cfg(target_os = "macos")]
        {
            app.menu_command(&ctx, "timeline");
            assert!(app.studio.player.open);
            app.menu_command(&ctx, "timeline");
            assert!(!app.studio.player.open);
            app.menu_command(&ctx, "undo");
            assert!(app.history == Some(Step::Back));
            app.menu_command(&ctx, "redo");
            assert!(app.history == Some(Step::Forward));
            app.menu_command(&ctx, "fit");
            assert!(app.view.is_none());
            app.menu_command(&ctx, "invert");
            assert!(!app.params.invert);
            app.menu_command(&ctx, "capture");
            assert_eq!(app.docs[0].book.shots.len(), 2);
            app.menu_command(&ctx, "shots");
            assert!(!app.studio.show);
            app.menu_command(&ctx, "export");
            assert!(app.export_open);
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn native_menu_edits_do_not_replay_after_export() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(&cc, vec![]);
        let (tx, rx) = std::sync::mpsc::channel();
        app.studio.events = Some(rx);
        let initial = app.params.invert;
        app.export_open = true;
        tx.send(muda::MenuEvent {
            id: "invert".into(),
        })
        .unwrap();
        app.project_events(&ctx);
        assert_eq!(app.params.invert, initial);
        app.export_open = false;
        app.project_events(&ctx);
        assert_eq!(app.params.invert, initial);
        tx.send(muda::MenuEvent {
            id: "invert".into(),
        })
        .unwrap();
        app.project_events(&ctx);
        assert_ne!(app.params.invert, initial);
    }
}
