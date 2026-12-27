use super::*;

pub(crate) struct PendingSave {
    pub(super) path: PathBuf,
    fork: Option<Baseline>,
}

impl From<PathBuf> for PendingSave {
    fn from(path: PathBuf) -> Self {
        Self { path, fork: None }
    }
}

struct Baseline {
    params: Box<Params>,
    undo: Option<u64>,
    redo: Option<u64>,
}

impl Baseline {
    fn unchanged(&self, editor: &Editor) -> bool {
        *self.params == editor.params
            && self.undo == editor.undo.last().map(|record| record.order)
            && self.redo == editor.redo.last().map(|record| record.order)
    }
}

/// What happens to a document's own editor when its first save fails.
#[derive(Debug, PartialEq)]
enum Rejoin {
    /// Only the document changed. Its settings go back to the batch.
    Adopt,
    /// The document did not change. The batch carries on as it is.
    KeepBatch,
    /// Both changed. Neither history can absorb the other.
    Separate,
}

impl Rejoin {
    fn decide(batch_unchanged: bool, document_unchanged: bool) -> Self {
        match (batch_unchanged, document_unchanged) {
            (true, _) => Self::Adopt,
            (false, true) => Self::KeepBatch,
            (false, false) => Self::Separate,
        }
    }
}

#[derive(Clone)]
pub(crate) struct Editor {
    pub(crate) params: Params,
    pub(crate) undo: history::Settings,
    pub(crate) redo: history::Settings,
}

impl Editor {
    pub(crate) fn new(params: Params) -> Box<Self> {
        Box::new(Self {
            params,
            undo: vec![],
            redo: vec![],
        })
    }
}

pub(crate) struct DocumentStore {
    pattern_defaults: PatternDefaults,
    docs: Vec<Doc>,
    current: usize,
    pub(crate) active: Box<Editor>,
    // Present only while an independent document occupies the active editor.
    batch: Option<Box<Editor>>,
    next_id: u64,
    sample: bool,
}

impl DocumentStore {
    pub(crate) fn new(params: Params, sample: bool, pattern_defaults: PatternDefaults) -> Self {
        Self {
            pattern_defaults,
            docs: vec![],
            current: 0,
            active: Editor::new(params),
            batch: None,
            next_id: 1,
            sample,
        }
    }

    pub(crate) fn docs(&self) -> &[Doc] {
        &self.docs
    }

    pub(crate) fn current_index(&self) -> usize {
        self.current
    }

    pub(crate) fn current(&self) -> Option<&Doc> {
        self.docs.get(self.current)
    }

    pub(crate) fn editing(&mut self) -> Option<(&mut Doc, &mut Editor)> {
        Some((self.docs.get_mut(self.current)?, &mut self.active))
    }

    pub(crate) fn next_effect_id(&self) -> u32 {
        // Ordinary images share the active stack, but each owns its own keys.
        let books = self
            .docs
            .iter()
            .enumerate()
            .filter(|(index, doc)| {
                *index == self.current || (self.batch.is_none() && doc.book.parked.is_none())
            })
            .map(|(_, doc)| &doc.book);
        let saved = books
            .clone()
            .flat_map(|book| &book.variations)
            .flat_map(|entry| &entry.data.params.effects);
        halfgrain::motion::Timeline::allocate_effect_id(
            self.active.params.effects.iter().chain(saved),
            books.map(|book| &book.timeline),
        )
    }

    pub(crate) fn batch_patterns(&self) -> PatternDefaults {
        match self.current() {
            Some(doc) if self.batch.is_none() => PatternDefaults::capture(&doc.book),
            _ => self.pattern_defaults.clone(),
        }
    }

    pub(crate) fn batch_params(&self) -> &Params {
        &self.batch.as_ref().unwrap_or(&self.active).params
    }

    pub(crate) fn params_for<'a>(&'a self, doc: &'a Doc) -> &'a Params {
        if self.docs[self.current].id == doc.id {
            &self.active.params
        } else {
            doc.book
                .parked
                .as_ref()
                .map_or_else(|| self.batch_params(), |editor| &editor.params)
        }
    }

    pub(crate) fn next_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub(crate) fn insert(&mut self, doc: Doc) -> bool {
        if self.sample && !self.docs.is_empty() {
            if let [sample] = self.docs.as_slice()
                && self.batch.is_none()
                && sample.book.origin.is_none()
                && sample.book.path.is_none()
                && sample.book.close_decision(&self.active.params) == CloseDecision::Ready
            {
                self.docs.clear();
            }
            self.sample = false;
        }
        let index = self.docs.len();
        let activate = index == 0 || doc.book.parked.is_some();
        self.docs.push(doc);
        if activate {
            self.activate(index);
        }
        activate
    }

    fn activate(&mut self, index: usize) {
        if self.current != index && self.batch.is_none() && self.docs[index].book.parked.is_some() {
            self.pattern_defaults = self.batch_patterns();
        }
        if let Some(batch) = self.batch.take() {
            self.docs[self.current].book.parked = Some(std::mem::replace(&mut self.active, batch));
        }
        if let Some(editor) = self.docs[index].book.parked.take() {
            self.batch = Some(std::mem::replace(&mut self.active, editor));
        }
        self.current = index;
    }

    pub(crate) fn select(&mut self, index: usize) -> bool {
        if index == self.current || index >= self.docs.len() {
            return false;
        }
        self.activate(index);
        true
    }

    pub(crate) fn close(&mut self, index: usize) -> bool {
        if self.docs.len() <= 1 || index >= self.docs.len() {
            return false;
        }
        let changed = index == self.current;
        if changed {
            let next = if index + 1 < self.docs.len() {
                index + 1
            } else {
                index - 1
            };
            self.activate(next);
        }
        self.docs.remove(index);
        if index < self.current {
            self.current -= 1;
        }
        changed
    }

    pub(super) fn prepare_save(
        &mut self,
        path: &std::path::Path,
    ) -> Result<(u64, Project, Option<Revision>), String> {
        let doc = self.current().ok_or("No active document")?;
        let book = &doc.book;
        if book.saving.is_some() {
            return Err("Already saving this project".into());
        }
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("halfgrain"))
        {
            return Err("Use the .halfgrain extension".into());
        }
        if self
            .docs
            .iter()
            .any(|other| other.id != doc.id && other.book.owns(path))
        {
            return Err("That project is open in another document".into());
        }
        let expected = if book.owns(path) {
            book.revision
        } else {
            Revision::read(path).map_err(|e| format!("Cannot check destination: {e}"))?
        };
        let id = doc.id;
        let project = Project {
            source: book.source.clone(),
            session: book.session(&self.active.params),
        };
        let mut save = PendingSave::from(path.to_owned());
        if self.batch.is_none() {
            self.pattern_defaults = self.batch_patterns();
            save.fork = Some(Baseline {
                params: Box::new(self.active.params.clone()),
                undo: self.active.undo.last().map(|record| record.order),
                redo: self.active.redo.last().map(|record| record.order),
            });
            self.batch = Some(self.active.clone());
        }
        self.docs[self.current].book.saving = Some(save);
        Ok((id, project, expected))
    }

    pub(super) fn book_mut(&mut self, id: u64) -> Option<&mut Book> {
        self.docs
            .iter_mut()
            .find(|d| d.id == id)
            .map(|d| &mut d.book)
    }

    pub(crate) fn settings_book_mut(&mut self, id: u64) -> Option<&mut Book> {
        // The shared history can outlive a member that saved its own project.
        let current = self.current()?.id == id;
        let shared = self.batch.is_none();
        self.book_mut(id)
            .filter(|book| current || (shared && book.parked.is_none()))
    }

    pub(super) fn finish_save(
        &mut self,
        id: u64,
        result: Result<(PathBuf, Session, bool, Revision), String>,
    ) -> Option<Result<PathBuf, String>> {
        let book = self.book_mut(id)?;
        let destination = &book.saving.as_ref()?.path;
        if let Ok((path, ..)) = &result
            && path != destination
        {
            return None;
        }
        let pending = book.saving.take()?;
        let (path, session, linked, revision) = match result {
            Ok(saved) => saved,
            Err(mut message) => {
                if let Some(fork) = pending.fork
                    && !self.rejoin_batch(id, fork)
                {
                    message.push_str(
                        ". Both versions were edited. This image now has separate settings.",
                    );
                }
                return Some(Err(message));
            }
        };
        book.saved = Some(session);
        book.relinked = false;
        book.revision = Some(revision);
        book.path = Some(path.clone());
        book.linked = linked;
        Some(Ok(path))
    }

    fn rejoin_batch(&mut self, id: u64, fork: Baseline) -> bool {
        let (shared, detached) = if self.docs[self.current].id == id {
            (&mut self.active, &mut self.batch)
        } else {
            let Some(doc) = self.docs.iter_mut().find(|doc| doc.id == id) else {
                return false;
            };
            (
                self.batch.as_mut().unwrap_or(&mut self.active),
                &mut doc.book.parked,
            )
        };
        let Some(editor) = detached.take() else {
            return false;
        };
        match Rejoin::decide(fork.unchanged(shared), fork.unchanged(&editor)) {
            Rejoin::Adopt => *shared = editor,
            Rejoin::KeepBatch => {}
            Rejoin::Separate => {
                *detached = Some(editor);
                return false;
            }
        }
        true
    }

    pub(super) fn close_decision(&self, doc: &Doc) -> CloseDecision {
        doc.book.close_decision(self.params_for(doc))
    }

    pub(super) fn recovery_data(&self, studio: &Studio) -> serde_json::Result<String> {
        let mut drafts: HashMap<&PathBuf, Vec<&Recovery>> = studio
            .recovery
            .iter()
            .map(|(path, entries)| (path, entries.iter().collect()))
            .collect();
        let mut changes = Vec::new();
        if !studio.closing {
            for d in &self.docs {
                let b = &d.book;
                let p = self.params_for(d);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    struct WorkspaceTest {
        ctx: egui::Context,
        app: App,
    }

    impl WorkspaceTest {
        fn new() -> Self {
            let ctx = egui::Context::default();
            let app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![]);
            let mut test = Self { ctx, app };
            test.wait("opening the sample image", |store| store.docs.len() == 1);
            test
        }

        fn wait(&mut self, operation: &'static str, ready: impl Fn(&DocumentStore) -> bool) {
            self.app
                .wait_for(&self.ctx, operation, |app| ready(&app.store));
        }
    }

    #[test]
    fn closing_batch_image_into_project_preserves_other_images_and_history() {
        let mut test = WorkspaceTest::new();
        let image = std::env::current_dir().unwrap().join("assets/sample.jpg");
        test.app.worker.open(vec![
            image.clone(),
            image,
            "tests/fixtures/v3-embedded.halfgrain".into(),
        ]);
        test.wait("opening the image pair and project", |store| {
            store.docs.len() == 3
        });
        let app = &mut test.app;
        let project = app.store.active.params.clone();
        app.select(1);
        let before = app.store.active.params.clone();
        app.store.active.params.invert = !before.invert;
        app.record_edit(&test.ctx, history::SettingsEdit::new(before.clone()), true);
        let edited = app.store.active.params.clone();
        app.close(1);
        assert_eq!(app.store.active.params, project);
        assert_eq!(app.store.params_for(&app.store.docs[0]), &edited);
        assert!(app.store.active.undo.is_empty());
        let drafts: serde_json::Value =
            serde_json::from_str(&app.recovery_data().unwrap()).unwrap();
        assert_eq!(
            drafts[app.store.docs[0]
                .book
                .origin
                .as_ref()
                .unwrap()
                .to_str()
                .unwrap()][0]["draft"]["params"]["invert"],
            edited.invert
        );
        app.select(0);
        app.step_history(Step::Back);
        assert_eq!(app.store.active.params, before);
        app.select(1);
        app.close(1);
        app.step_history(Step::Forward);
        assert_eq!(app.store.active.params, edited);
    }

    #[test]
    fn relink_stays_dirty_until_a_successful_save_and_reopens() {
        let mut test = WorkspaceTest::new();
        let dir = std::env::temp_dir().join(format!("hg-relink-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.halfgrain");
        let original = dir.join("before.jpg");
        let moved = dir.join("after.jpg");
        std::fs::write(&original, SAMPLE).unwrap();
        Project {
            source: SourceFile {
                name: "sample".into(),
                path: Some(original.clone()),
                bytes: SAMPLE.into(),
            },
            session: Session::default(),
        }
        .save(&path, true, false)
        .unwrap();
        assert!(
            !Project::open_document(&path, Some(&original))
                .unwrap()
                .relinked
        );
        std::fs::rename(original, &moved).unwrap();
        test.app
            .worker
            .load(vec![path.clone()], Some(moved.clone()));
        test.wait("opening the relinked project", |store| {
            store.docs[store.current].book.path.is_some()
        });
        let store = &mut test.app.store;
        assert_eq!(store.close_decision(&store.docs[0]), CloseDecision::Confirm);
        let (id, _, _) = store.prepare_save(&path).unwrap();
        assert_eq!(store.close_decision(&store.docs[0]), CloseDecision::Busy);
        assert!(
            store
                .finish_save(id, Err("write failed".into()))
                .unwrap()
                .is_err()
        );
        assert_eq!(store.close_decision(&store.docs[0]), CloseDecision::Confirm);
        test.app.save_project(SaveMode::Current);
        test.wait("saving the relinked project", |store| {
            store.docs[0].book.saving.is_none()
        });
        let store = &test.app.store;
        assert_eq!(store.close_decision(&store.docs[0]), CloseDecision::Ready);
        assert_eq!(
            Project::open(&path, None).unwrap().source.path,
            Some(moved.canonicalize().unwrap())
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn opening_an_image_keeps_an_edited_sample() {
        let mut test = WorkspaceTest::new();
        test.app.store.active.params.invert = !test.app.store.active.params.invert;
        test.app.worker.open(vec!["assets/sample.jpg".into()]);
        test.wait("adding an image to the edited sample", |store| {
            store.docs.len() == 2
        });
        let store = &test.app.store;
        assert_eq!(store.close_decision(&store.docs[0]), CloseDecision::Confirm);
        assert_eq!(store.close_decision(&store.docs[1]), CloseDecision::Ready);
    }

    fn batch_pair() -> WorkspaceTest {
        let mut test = WorkspaceTest::new();
        let image = std::env::current_dir().unwrap().join("assets/sample.jpg");
        test.app.worker.open(vec![image.clone(), image]);
        test.wait("opening the batch pair", |s| s.docs.len() == 2);
        test
    }

    #[test]
    fn undoing_a_shared_pattern_link_only_changes_its_owning_batch_document() {
        use patterns::Parameter::Pixel;
        let mut test = batch_pair();
        let app = &mut test.app;
        app.store.active.params.split.enabled = true;
        app.store.active.params.size = 6.;
        let previous = history::HeldLocks::capture(app.doc().unwrap());
        let edit = history::SettingsEdit::new(app.store.active.params.clone());
        app.store
            .editing()
            .unwrap()
            .0
            .book
            .pattern_locks
            .insert(Pixel, 6.);
        app.sync_pattern_locks();
        app.record_edit(
            &test.ctx,
            edit.with_lock_changes(app.doc().unwrap(), previous),
            true,
        );

        app.select(1);
        app.step_history(Step::Back);
        assert!(app.store.docs[0].book.pattern_locks.is_empty());
        app.step_history(Step::Forward);
        assert_eq!(app.store.docs[0].book.pattern_locks[&Pixel], 6.);
        assert!(app.store.docs[1].book.pattern_locks.is_empty());

        app.select(0);
        app.store
            .prepare_save(std::path::Path::new("new.halfgrain"))
            .unwrap();
        app.select(1);
        app.step_history(Step::Back);
        assert_eq!(app.store.docs[0].book.pattern_locks[&Pixel], 6.);
        assert!(app.store.docs[1].book.pattern_locks.is_empty());
    }

    #[test]
    fn failed_first_save_restores_shared_edits_and_history_after_switch() {
        let mut test = batch_pair();
        let app = &mut test.app;
        let dest =
            std::env::temp_dir().join(format!("hg-missing-{}/x.halfgrain", std::process::id()));
        let (id, project, expected) = app.store.prepare_save(&dest).unwrap();
        let before = app.store.active.params.clone();
        app.store.active.params.invert = !before.invert;
        app.record_edit(&test.ctx, history::SettingsEdit::new(before.clone()), true);
        app.select(1);
        assert_eq!(app.store.active.params, before);
        let err = project.save_checked(&dest, false, expected).unwrap_err();
        app.finish_save(id, Err(err.to_string()));
        assert_eq!(app.status, err.to_string());
        assert_ne!(app.store.active.params.invert, before.invert);
        app.step_history(Step::Back);
        assert_eq!(app.store.active.params, before);
        app.select(0);
        app.step_history(Step::Forward);
        assert_ne!(app.store.active.params.invert, before.invert);
        assert_eq!(
            app.store.params_for(&app.store.docs[1]),
            &app.store.active.params
        );
    }

    #[test]
    fn failed_save_keeps_both_divergent_edits() {
        let mut test = batch_pair();
        let app = &mut test.app;
        let (id, _, _) = app
            .store
            .prepare_save(std::path::Path::new("new.halfgrain"))
            .unwrap();
        app.store.active.params.invert = !app.store.active.params.invert;
        let edited = app.store.active.params.clone();
        app.select(1);
        app.store.active.params.angle += 5.;
        let other = app.store.active.params.clone();
        app.finish_save(id, Err("write failed".into()));
        assert!(app.status.contains("separate settings"));
        assert_eq!(app.store.active.params, other);
        app.select(0);
        assert_eq!(app.store.active.params, edited);
    }

    #[test]
    fn rejoining_loses_neither_side_when_both_were_edited() {
        assert_eq!(Rejoin::decide(true, true), Rejoin::Adopt);
        assert_eq!(Rejoin::decide(true, false), Rejoin::Adopt);
        assert_eq!(Rejoin::decide(false, true), Rejoin::KeepBatch);
        assert_eq!(Rejoin::decide(false, false), Rejoin::Separate);
    }

    #[test]
    fn failed_background_save_keeps_the_active_images_redo_and_the_saved_images_edit() {
        let mut test = batch_pair();
        let app = &mut test.app;
        let edit = |app: &mut App, change: fn(&mut Params)| {
            let before = app.store.active.params.clone();
            change(&mut app.store.active.params);
            app.record_edit(&test.ctx, history::SettingsEdit::new(before), true);
        };
        let start = app.store.active.params.clone();
        let (id, _, _) = app
            .store
            .prepare_save(std::path::Path::new("new.halfgrain"))
            .unwrap();
        edit(app, |p| p.angle += 5.);
        let first = app.store.active.params.clone();
        app.select(1);
        edit(app, |p| p.invert = !p.invert);
        let second = app.store.active.params.clone();
        app.step_history(Step::Back);
        // Undo leaves the settings equal to the baseline. Only the redo record differs.
        assert_eq!(app.store.active.params, start);
        app.finish_save(id, Err("write failed".into()));

        app.step_history(Step::Forward);
        assert_eq!(app.store.active.params, second);
        app.select(0);
        assert_eq!(app.store.active.params, first);

        // The two images stay independent from here on.
        edit(app, |p| p.angle += 5.);
        app.select(1);
        assert_eq!(app.store.active.params, second);
        app.step_history(Step::Back);
        assert_eq!(app.store.active.params, start);
        app.select(0);
        app.step_history(Step::Back);
        assert_eq!(app.store.active.params, first);
        app.step_history(Step::Back);
        assert_eq!(app.store.active.params, start);
    }

    #[test]
    fn failed_active_save_rejoins_edited_batch_without_losing_redo() {
        let mut test = batch_pair();
        let app = &mut test.app;
        let (id, _, _) = app
            .store
            .prepare_save(std::path::Path::new("new.halfgrain"))
            .unwrap();
        app.select(1);
        let before = app.store.active.params.clone();
        app.store.active.params.invert = !before.invert;
        app.record_edit(&test.ctx, history::SettingsEdit::new(before.clone()), true);
        app.step_history(Step::Back);
        app.select(0);
        app.finish_save(id, Err("write failed".into()));
        app.step_history(Step::Forward);
        assert_ne!(app.store.active.params.invert, before.invert);
        app.select(1);
        assert_ne!(app.store.active.params.invert, before.invert);
    }
}
