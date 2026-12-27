mod commands;
pub(crate) use commands::{Command, EditAction, SaveMode, ViewAction};
mod store;
use super::*;
use halfgrain::project::{Project, Revision, Session, SourceFile, Variation};
mod variations;
pub(super) use store::DocumentStore;
pub(super) use store::Editor;

pub(super) struct VariationEntry {
    pub(super) key: u64,
    pub(super) thumb: Option<TextureHandle>,
    pub(super) data: Variation,
}
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct PatternDefaults {
    locks: HashMap<patterns::Parameter, f64>,
    choices: HashMap<Algorithm, Algorithm>,
    settings: HashMap<Algorithm, halfgrain::project::PatternSettings>,
}

impl PatternDefaults {
    fn capture(book: &Book) -> Self {
        Self {
            locks: book.pattern_locks.clone(),
            choices: book.pattern_choices.clone(),
            settings: book.patterns.clone(),
        }
    }
}

pub(super) struct Book {
    initial_patterns: PatternDefaults,
    pub(super) pattern_locks: HashMap<patterns::Parameter, f64>,
    pub(super) pattern_choices: HashMap<Algorithm, Algorithm>,
    pub(super) patterns: HashMap<Algorithm, halfgrain::project::PatternSettings>,
    pub(super) history: history::Local,
    crc: u32,
    pub(super) timeline: halfgrain::motion::Timeline,
    pub(super) source: SourceFile,
    origin: Option<PathBuf>,
    initial: Option<Box<Params>>,
    initial_timeline: halfgrain::motion::Timeline,
    pub(super) relinked: bool,
    pub(super) path: Option<PathBuf>,
    pub(super) saved: Option<Session>,
    revision: Option<Revision>,
    pub(super) linked: bool,
    pub(super) saving: Option<store::PendingSave>,
    pub(super) variations: Vec<VariationEntry>,
    next: u64,
    pub(super) compare: Option<u64>,
    pub(super) reference: Option<TextureHandle>,
    parked: Option<Box<Editor>>,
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

fn prepare_session(session: &mut Session) {
    for p in session.looks_mut() {
        p.sync_pattern_colours();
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

    fn accept_variation(
        &mut self,
        ctx: &egui::Context,
        key: u64,
        large: bool,
        img: egui::ColorImage,
    ) {
        if large && self.compare != Some(key) {
            return;
        }
        let Some(shot) = self.variations.iter_mut().find(|s| s.key == key) else {
            return;
        };
        let texture = ctx.load_texture("variation", img, TextureOptions::NEAREST);
        if large {
            self.reference = Some(texture);
        } else {
            shot.thumb = Some(texture);
        }
    }

    pub(super) fn new(source: SourceFile, project: Option<(PathBuf, Session, Revision)>) -> Self {
        let (path, saved, revision) = match project {
            Some((path, mut session, revision)) => {
                prepare_session(&mut session);
                (Some(path), Some(session), Some(revision))
            }
            None => (None, None, None),
        };
        let linked = path.is_some() && source.path.is_some();
        let parked = saved.as_ref().map(|s| Editor::new(s.params.clone()));
        let variations: Vec<_> = saved
            .iter()
            .flat_map(|s| s.variations.iter().cloned())
            .enumerate()
            .map(|(i, data)| VariationEntry {
                key: i as u64,
                thumb: None,
                data,
            })
            .collect();
        Self {
            initial_patterns: Default::default(),
            pattern_locks: saved
                .as_ref()
                .map(|s| s.pattern_locks.clone())
                .unwrap_or_default(),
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
            initial_timeline: Default::default(),
            relinked: false,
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
            next: variations.len() as u64,
            variations,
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
            self.parked = Some(Editor::new(batch.clone()));
        }
        self.initial = Some(Box::new(batch.clone()));
    }
    pub(super) fn apply_defaults(
        &mut self,
        defaults: &halfgrain::motion::Timeline,
        patterns: PatternDefaults,
    ) {
        if self.path.is_none() && self.timeline.clip.is_none() {
            self.pattern_locks.clone_from(&patterns.locks);
            self.pattern_choices.clone_from(&patterns.choices);
            self.patterns.clone_from(&patterns.settings);
            self.initial_patterns = patterns;
            self.timeline = defaults.clone();
            self.initial_timeline = defaults.clone();
        }
    }
    fn recovery_path(&self) -> Option<&PathBuf> {
        // Unsaved movie documents follow a moved source, including on undo.
        if self.path.is_none()
            && self.source.path.is_none()
            && self.origin.is_some()
            && let Some(clip) = &self.timeline.clip
        {
            return Some(&clip.path);
        }
        self.path.as_ref().or(self.origin.as_ref())
    }
    pub(super) fn owns(&self, path: &std::path::Path) -> bool {
        self.path.iter().chain(self.saving.iter().map(|save| &save.path)).any(|p| p == path ||
            matches!((files::destination_key(p), files::destination_key(path)), (Ok(a),Ok(b)) if a == b))
    }
    pub(super) fn jobs(&self) -> Vec<(u64, Params)> {
        self.variations
            .iter()
            .map(|s| (s.key, s.data.params.clone()))
            .collect()
    }
    fn session(&self, p: &Params) -> Session {
        Session {
            pattern_locks: self.pattern_locks.clone(),
            pattern_choices: self.pattern_choices.clone(),
            patterns: self.patterns.clone(),
            timeline: self.timeline.clone(),
            params: p.clone(),
            variations: self.variations.iter().map(|s| s.data.clone()).collect(),
        }
    }
    pub(super) fn dirty(&self, p: &Params) -> bool {
        if self.relinked {
            return true;
        }
        match &self.saved {
            None => {
                self.pattern_locks != self.initial_patterns.locks
                    || !self.variations.is_empty()
                    || self.timeline != self.initial_timeline
                    || self.initial.as_deref().is_some_and(|initial| {
                        initial != p
                            || self.pattern_choices != self.initial_patterns.choices
                            || self.patterns != self.initial_patterns.settings
                    })
            }
            Some(s) => {
                self.pattern_locks != s.pattern_locks
                    || self.pattern_choices != s.pattern_choices
                    || self.patterns != s.patterns
                    || self.timeline != s.timeline
                    || s.params != *p
                    || !s
                        .variations
                        .iter()
                        .eq(self.variations.iter().map(|s| &s.data))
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
type Drafts = HashMap<PathBuf, Vec<Recovery>>;

fn read_recovery(raw: Option<String>) -> (Drafts, Option<String>) {
    let Some(raw) = raw else {
        return (Drafts::new(), None);
    };
    if let Ok(drafts) = serde_json::from_str(&raw) {
        return (drafts, None);
    }

    // Isolate failures even when several drafts share the same source.
    let Ok(entries) = serde_json::from_str::<HashMap<PathBuf, serde_json::Value>>(&raw) else {
        return (Drafts::new(), Some(raw));
    };
    let mut drafts = Drafts::new();
    let mut rejected = false;
    for (path, entry) in entries {
        let items = match entry {
            serde_json::Value::Array(items) => items,
            single => vec![single],
        };
        let count = items.len();
        let valid: Vec<_> = items
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect();
        rejected |= valid.len() != count;
        if !valid.is_empty() {
            drafts.insert(path, valid);
        }
    }
    (drafts, rejected.then_some(raw))
}

#[derive(Default)]
pub(super) struct Studio {
    pub(super) pending_save: Option<(u64, SaveMode)>,
    pub(super) imports: std::collections::VecDeque<timeline::Import>,
    pub(super) poster_id: u64,
    recovery: Drafts,
    unreadable_recovery: Option<String>,

    pub(super) player: timeline::Player,
    pub(super) movie_encoders: timeline::Encoders,
    pub(super) cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(target_os = "macos")]
    events: Option<Receiver<muda::MenuEvent>>,
    pub(super) recent: Vec<PathBuf>,
    pub(super) switch: bool,
    closing: bool,
    #[cfg(target_os = "macos")]
    menu: Option<muda::Menu>,
    #[cfg(target_os = "macos")]
    tooltip_item: Option<muda::CheckMenuItem>,
}
impl Studio {
    pub(super) fn new(recent: Option<String>, recovery: Option<String>) -> Self {
        let (recovery, unreadable_recovery) = read_recovery(recovery);
        Self {
            recovery,
            unreadable_recovery,
            recent: recent
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
            ..Default::default()
        }
    }
    pub(super) fn recovery_warning(&self) -> &'static str {
        if self.unreadable_recovery.is_some() {
            "Some recovery data could not be read. The original will be kept in preferences."
        } else {
            ""
        }
    }

    pub(super) fn preserve_recovery(&mut self, storage: &mut dyn eframe::Storage) -> bool {
        library::preserve(storage, "recovery", &mut self.unreadable_recovery)
    }
    fn take_draft(&mut self, book: &Book) -> Option<Recovery> {
        let path = book.recovery_path()?;
        let drafts = self.recovery.get_mut(path)?;
        let index = drafts.iter_mut().position(|r| {
            if book.crc != r.crc {
                return false;
            }
            if let Some(saved) = &mut r.saved {
                prepare_session(saved);
            }
            book.saved == r.saved && r.draft.timeline.validate().is_ok()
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
        self.store.recovery_data(&self.studio)
    }
    pub(super) fn offer_recovery(&mut self, book: &mut Book) {
        let Some(path) = book.recovery_path() else {
            return;
        };
        let Some(mut r) = self.studio.take_draft(book) else {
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
        prepare_session(&mut r.draft);
        book.pattern_locks = r.draft.pattern_locks;
        book.pattern_choices = r.draft.pattern_choices;
        book.patterns = r.draft.patterns;
        book.timeline = r.draft.timeline;
        book.parked = Some(Editor::new(r.draft.params.sanitised()));
        book.variations = r
            .draft
            .variations
            .into_iter()
            .enumerate()
            .map(|(key, mut data)| {
                data.params = data.params.sanitised();
                VariationEntry {
                    key: key as u64,
                    thumb: None,
                    data,
                }
            })
            .collect();
        book.next = book.variations.len() as u64;
    }
    pub(super) fn accept_variation(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        key: u64,
        large: bool,
        img: egui::ColorImage,
    ) {
        if let Some(book) = self.store.book_mut(id) {
            book.accept_variation(ctx, key, large, img);
        }
    }

    pub(super) fn finish_save(
        &mut self,
        id: u64,
        result: Result<(PathBuf, Session, bool, Revision), String>,
    ) {
        let previous = self.store.active.params.clone();
        let movie = result
            .as_ref()
            .is_ok_and(|(_, session, _, _)| session.timeline.clip.is_some());
        match self.store.finish_save(id, result) {
            Some(Ok(path)) => {
                self.studio.remember(&path);
                self.status = if movie {
                    format!("Movie stays linked · Saved {}", path.display())
                } else {
                    format!("Saved {}", path.display())
                };
            }
            Some(Err(error)) => self.status = error,
            None => {}
        }
        if self.store.active.params != previous {
            self.studio.switch = true;
            self.selected.clear();
            self.image_drag = None;
            self.dragging = false;
            self.browser.reveal_pattern |= previous.algorithm != self.store.active.params.algorithm;
            self.refresh();
        }
    }

    pub(super) fn can_close(&self, i: usize) -> bool {
        self.store
            .close_decision(&self.store.docs()[i])
            .allowed(discard)
    }
    pub(super) fn save_project(&mut self, mode: SaveMode) {
        let Some(doc) = self.doc() else { return };
        let b = &doc.book;
        if b.saving.is_some() {
            return;
        }
        let existing = b.path.clone().filter(|_| mode == SaveMode::Current);
        let current_path = existing.is_some();
        let linked = if current_path {
            b.linked
        } else {
            mode == SaveMode::Linked
        };
        let Some(path) = existing.or_else(|| {
            rfd::FileDialog::new()
                .add_filter("Halfgrain", &["halfgrain"])
                .set_file_name(format!("{}.halfgrain", doc.name))
                .save_file()
        }) else {
            return;
        };
        let (id, project, expected) = match self.store.prepare_save(&path) {
            Ok(save) => save,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        self.status = "Saving project…".into();
        self.worker.spawn(move |send| {
            send(match project.save_checked(&path, linked, expected) {
                Ok(revision) => Event::Saved(id, path, Box::new(project.session), linked, revision),
                Err(e) => Event::SaveFailed(id, format!("Cannot save project: {e}")),
            })
        });
    }
    fn open_menu(&mut self, ui: &mut Ui) {
        if ui.button("Open…    ⌘O").clicked() {
            ui.close();
            self.dispatch(ui.ctx(), Command::Open);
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
                && let Some(src) = open_dialog().pick_file()
            {
                self.worker.load(vec![p], Some(src));
            }
        }
    }
    fn save_menu(&mut self, ui: &mut Ui) {
        if ui.button("Save project    ⌘S").clicked() {
            ui.close();
            self.dispatch(ui.ctx(), Command::Save(SaveMode::Current));
        }
        let movie = self.doc().is_some_and(|d| d.book.timeline.clip.is_some());
        if movie {
            ui.weak("Movie stays linked");
        }
        if ui
            .button(if movie {
                "Save copy with image…"
            } else {
                "Save embedded copy…"
            })
            .clicked()
        {
            ui.close();
            self.dispatch(ui.ctx(), Command::Save(SaveMode::Embedded));
        }
        if self.doc().is_some_and(|d| d.book.source.path.is_some())
            && ui.button("Save linked copy…").clicked()
        {
            ui.close();
            self.dispatch(ui.ctx(), Command::Save(SaveMode::Linked));
        }
    }
    pub(super) fn project_menu(&mut self, ui: &mut Ui, compact: bool) {
        let dirty = self
            .doc()
            .is_some_and(|d| d.book.dirty(self.store.params_for(d)));
        ui.menu_button(
            Icon::File.toolbar_label(if dirty { "File •" } else { "File" }, compact),
            |ui| {
                self.open_menu(ui);
                ui.separator();
                self.save_menu(ui);
                ui.separator();
                let mut tooltips = self.show_tooltips;
                if ui.checkbox(&mut tooltips, "Show tooltips").changed() {
                    self.dispatch(ui.ctx(), Command::View(ViewAction::Tooltips));
                }
                ui.separator();
                if ui.button("Export…    ⌘E").clicked() {
                    ui.close();
                    self.dispatch(ui.ctx(), Command::Export);
                }
            },
        );
    }

    fn request_close(&mut self, ctx: &egui::Context) {
        let decision = if self.exporting {
            CloseDecision::Busy
        } else {
            self.store
                .docs()
                .iter()
                .map(|d| self.store.close_decision(d))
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
            self.menu_command(ctx, &event.id.0);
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
            for &(title, items) in commands::MENUS {
                let sub = Submenu::new(title, true);
                for &(id, label, _) in items {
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
        .set_description("Discard unsaved settings, timeline changes and variations?")
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_revision() -> Revision {
        Revision::read(std::path::Path::new("tests/fixtures/v3-embedded.halfgrain"))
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
    fn recovery_warns_only_when_it_cannot_read_a_draft() {
        let valid = r#"{"photo.png":{"crc":7,"draft":{}}}"#;
        let studio = Studio::new(None, Some(valid.into()));
        assert_eq!(studio.recovery[std::path::Path::new("photo.png")][0].crc, 7);
        assert!(studio.recovery_warning().is_empty());

        let invalid = r#"{"photo.png":[{"crc":7,"draft":{"snapshots":[]}}]}"#;
        let studio = Studio::new(None, Some(invalid.into()));
        assert!(studio.recovery.is_empty());
        assert_eq!(studio.unreadable_recovery.as_deref(), Some(invalid));
        assert!(!studio.recovery_warning().is_empty());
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
        book.pattern_locks.insert(patterns::Parameter::Angle, 23.);
        assert_eq!(book.close_decision(&initial), CloseDecision::Confirm);
        book.pattern_locks.clear();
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
    fn late_variations_and_in_flight_work_respect_document_lifecycle() {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![]);
        app.wait_for(&ctx, "opening the sample image", |a| a.doc().is_some());
        assert!(!app.store.docs()[0].book.dirty(&app.store.active.params));
        assert!(app.can_close(0));
        app.store.editing().unwrap().0.book.saving =
            Some(PathBuf::from("pending.halfgrain").into());
        assert!(!app.can_close(0));
        app.request_close(&ctx);
        assert!(!app.studio.closing);
        let stale = app.store.docs()[0].book.session(&app.store.active.params);
        app.finish_save(
            app.store.docs()[0].id,
            Ok(("other.halfgrain".into(), stale, false, fixture_revision())),
        );
        assert!(app.store.docs()[0].book.saving.is_some());
        assert!(app.store.docs()[0].book.path.is_none());
        app.store.editing().unwrap().0.book.saving = None;
        app.request_close(&ctx);
        assert!(app.studio.closing);
        app.studio.closing = false;
        let id = app.store.docs()[0].id;
        app.capture(app.store.active.params.clone());
        assert_eq!(
            app.store.docs()[0]
                .book
                .close_decision(&app.store.active.params),
            CloseDecision::Confirm
        );
        let key = app.store.docs()[0].book.variations[0].key;
        let image = || egui::ColorImage::filled([2, 2], Color32::BLACK);
        app.accept_variation(&ctx, id, key, true, image());
        assert!(app.store.docs()[0].book.reference.is_none());
        app.store.editing().unwrap().0.book.compare = Some(key);
        app.accept_variation(&ctx, id, key, true, image());
        assert!(app.store.docs()[0].book.reference.is_some());
        app.worker.open_bytes("other".into(), SAMPLE.into());
        app.wait_for(&ctx, "opening the second image", |a| {
            a.store.docs().len() == 2
        });
        app.select(1);
        app.store.book_mut(id).unwrap().variations[0].thumb = None;
        app.accept_variation(&ctx, id, key, false, image());
        assert!(app.store.docs()[0].book.variations[0].thumb.is_some());
        app.capture(app.store.active.params.clone());
        app.accept_variation(&ctx, id, key, false, image());
        assert!(app.store.docs()[1].book.variations[0].thumb.is_none());
        app.select(0);
        app.delete_variation(key);
        app.accept_variation(&ctx, id, key, true, image());
        assert!(app.store.docs()[0].book.reference.is_none());
        app.close(0);
        app.accept_variation(&ctx, id, key, false, image());
        assert!(app.store.docs()[0].book.variations[0].thumb.is_none());
    }

    #[test]
    fn edited_and_disabled_ink_locks_survive_reopening() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let preview_ready =
            |a: &App| a.doc().is_some() && !a.preview.pending() && a.preview.frame().is_some();
        for automatic in [true, false] {
            let mut app = App::new(&cc, vec![]);
            app.wait_for(&ctx, "rendering the original preview", preview_ready);
            app.choose_palette(
                (!automatic).then(|| vec![Swatch::new([12; 3]), Swatch::new([240; 3])]),
            );
            app.refresh();
            app.wait_for(&ctx, "rendering the indexed preview", preview_ready);
            let p = &app.store.active.params;
            let inks = p.palette.as_ref().or(app.extracted.as_ref()).unwrap();
            let (first, second) = (inks[0].source, inks[1].source);
            app.toggle_lock(first);
            app.toggle_lock(second);
            app.palettes.sampling = Some(0);
            let print = [34, 100, 171];
            app.sample_ink(print);
            let p = &mut app.store.active.params;
            if let Some(palette) = &mut p.palette {
                palette[0].off = true;
            } else {
                p.disabled_inks.push(first);
            }
            app.capture(app.store.active.params.clone());
            let path = std::env::temp_dir().join(format!(
                "hg-ink-locks-{}-{automatic}.halfgrain",
                std::process::id()
            ));
            let (_, project, _) = app.store.prepare_save(&path).unwrap();
            project.save(&path, false, false).unwrap();
            let mut reopened = App::new(&cc, vec![path.clone()]);
            reopened.wait_for(&ctx, "rendering the reopened project", preview_ready);
            std::fs::remove_file(path).unwrap();
            let book = &reopened.doc().unwrap().book;
            let p = &reopened.store.active.params;
            assert!(!book.dirty(p));
            assert_eq!(book.variations[0].data.params.locked, [first, second]);
            assert_eq!(p.locked, [first, second]);
            assert_eq!(p.palette.is_none(), automatic);
            let inks = p.palette.as_ref().or(reopened.extracted.as_ref()).unwrap();
            let edited = inks.iter().find(|ink| ink.source == first).unwrap();
            assert_eq!(edited.print, print);
            assert!(edited.off);
            assert!(inks.iter().any(|ink| ink.source == second && !ink.off));
            reopened.toggle_lock(first);
            assert_eq!(reopened.store.active.params.locked, [second]);
            assert!(
                reopened
                    .doc()
                    .unwrap()
                    .book
                    .dirty(&reopened.store.active.params)
            );
        }
    }

    #[test]
    fn hidden_pattern_locks_survive_a_project_round_trip() {
        use patterns::Parameter;
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(&cc, vec![]);
        app.wait_for(&ctx, "opening the sample image", |a| a.doc().is_some());
        app.select_pattern(Wave);
        let (doc, editor) = app.store.editing().unwrap();
        doc.book.pattern_locks.insert(Parameter::Angle, 23.);
        editor.params.angle = 37.;
        editor.params.temporal.kind = halfgrain::engine::temporal::MotionKind::Ripple;
        app.select_pattern(Jarvis);
        let doc = app.doc().unwrap();
        let project = Project {
            source: doc.book.source.clone(),
            session: doc.book.session(&app.store.active.params),
        };
        let path = std::env::temp_dir().join(format!("hg-locks-{}.halfgrain", std::process::id()));
        project.save(&path, false, false).unwrap();
        let mut reopened = App::new(&cc, vec![path.clone()]);
        reopened.wait_for(&ctx, "opening the project with hidden locks", |a| {
            a.doc().is_some()
        });
        std::fs::remove_file(path).unwrap();
        let book = &reopened.doc().unwrap().book;
        assert!(!book.dirty(&reopened.store.active.params));
        assert_eq!(book.pattern_locks[&Parameter::Angle], 37.);
        assert_eq!(
            reopened.store.active.params.temporal.kind,
            halfgrain::engine::temporal::MotionKind::Ripple
        );
        reopened.select_pattern(Ripple);
        assert_eq!(reopened.store.active.params.angle, 37.);
    }

    #[test]
    fn save_and_menu_actions_use_the_current_document() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(&cc, vec![]);
        app.wait_for(&ctx, "opening the sample image", |a| a.doc().is_some());
        let save_finished = |a: &App| a.doc().unwrap().book.saving.is_none();
        let path =
            std::env::temp_dir().join(format!("hg-ui-save-{}.halfgrain", std::process::id()));
        app.store.editing().unwrap().0.book.path = Some(path.clone());
        app.store.active.params.invert = true;
        app.capture(app.store.active.params.clone());
        app.save_project(SaveMode::Current);
        app.store.active.params.invert = false;
        app.wait_for(&ctx, "completing the project save", save_finished);
        assert!(app.store.docs()[0].book.dirty(&app.store.active.params));
        let saved = Project::open(&path, None).unwrap();
        assert!(saved.session.params.invert);
        assert!(saved.session.variations[0].params.invert);
        app.save_project(SaveMode::Current);
        app.wait_for(&ctx, "completing the project save", save_finished);
        assert!(!app.store.docs()[0].book.dirty(&app.store.active.params));
        std::fs::write(&path, b"newer external edits").unwrap();
        app.store.active.params.invert = true;
        app.save_project(SaveMode::Current);
        app.wait_for(&ctx, "completing the project save", save_finished);
        assert!(app.status.contains("Save As"), "{}", app.status);
        assert!(app.store.docs()[0].book.dirty(&app.store.active.params));
        assert_eq!(std::fs::read(&path).unwrap(), b"newer external edits");
        std::fs::remove_file(path).unwrap();
        app.exporting = true;
        app.request_close(&ctx);
        assert!(!app.studio.closing);
        app.exporting = false;
        let key = app.store.docs()[0].book.variations[0].key;
        let copy = app.store.docs()[0].book.variations[0].data.clone();
        app.apply_look(copy.params.clone());
        assert!(app.store.active.params.invert);
        app.add_variation(&copy.name, copy.params);
        assert_eq!(app.store.docs()[0].book.variations.len(), 2);
        app.compare_variation(key);
        assert_eq!(app.store.docs()[0].book.compare, Some(key));
        app.delete_variation(key);
        assert_eq!(app.store.docs()[0].book.variations.len(), 1);
        assert!(app.store.docs()[0].book.compare.is_none());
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
            assert!(!app.store.active.params.invert);
            app.menu_command(&ctx, "capture");
            assert_eq!(app.store.docs()[0].book.variations.len(), 2);
            app.menu_command(&ctx, "library");
            assert!(app.workspace.styles.take().is_some());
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
        let initial = app.store.active.params.invert;
        app.export_open = true;
        tx.send(muda::MenuEvent {
            id: "invert".into(),
        })
        .unwrap();
        app.project_events(&ctx);
        assert_eq!(app.store.active.params.invert, initial);
        app.export_open = false;
        app.project_events(&ctx);
        assert_eq!(app.store.active.params.invert, initial);
        tx.send(muda::MenuEvent {
            id: "invert".into(),
        })
        .unwrap();
        app.project_events(&ctx);
        assert_ne!(app.store.active.params.invert, initial);
    }

    #[test]
    fn commands_are_inert_during_import_and_export() {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![]);
        let initial = app.store.active.params.invert;
        app.studio
            .imports
            .push_back(timeline::Import::new("test.mov".into(), None, 24, 48));
        app.dispatch(&ctx, Command::Edit(EditAction::Invert));
        app.dispatch(&ctx, Command::Edit(EditAction::History(Step::Back)));
        assert_eq!(app.store.active.params.invert, initial);
        assert!(app.history.is_none());
        app.studio.imports.clear();
        app.export_open = true;
        app.dispatch(&ctx, Command::View(ViewAction::Timeline));
        assert!(!app.studio.player.open);
        app.export_open = false;
        app.dispatch(&ctx, Command::Edit(EditAction::Invert));
        assert_ne!(app.store.active.params.invert, initial);
    }
}
