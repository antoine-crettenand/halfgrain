use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

impl Book {
    fn end_comparison(&mut self, mode: &mut Preview) {
        self.compare = None;
        self.reference = None;
        *mode = Preview::Dithered;
    }
    pub(crate) fn remove_shot(&mut self, index: usize, mode: &mut Preview) -> Shot {
        let shot = self.shots.remove(index);
        if self.compare == Some(shot.key) {
            self.end_comparison(mode);
        }
        shot
    }
}
impl App {
    pub(super) fn capture(&mut self, params: Params) {
        let Some((d, _)) = self.store.editing() else {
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
        self.store.active.redo.clear();
        self.studio.show = true;
        self.hide_timeline();
    }

    pub(super) fn snapshot_action(&mut self, key: u64, action: ShotAction) {
        let Some((d, editor)) = self.store.editing() else {
            return;
        };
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
                let shot = d.book.remove_shot(index, &mut self.workspace.mode);
                d.book
                    .history
                    .record(history::Edit::Restore(index, Box::new(shot)));
                editor.redo.clear();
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

    pub(crate) fn snapshots_ui(&mut self, ui: &mut Ui) {
        let capture = self.snapshot_header(ui);
        let Some((doc, _)) = self.store.editing() else {
            return;
        };
        if let Some((key, action)) = doc.snapshot_strip(ui) {
            self.snapshot_action(key, action);
        }
        if let Some(params) = capture {
            self.capture(params);
        }
    }
    fn snapshot_header(&mut self, ui: &mut Ui) -> Option<Params> {
        let mut capture = None;
        ui.horizontal(|ui| {
            ui.strong("Snapshots").on_hover_text(
                "Snapshots store settings. Thumbnails and PNG exports use the base image.",
            );
            if ui
                .button("+ Capture")
                .on_hover_text("Capture current settings  ⌘K")
                .clicked()
            {
                capture = Some(self.store.active.params.clone());
            }
            if self.doc().is_some_and(|d| d.book.compare.is_some())
                && ui.button("End comparison").clicked()
            {
                let Some((d, _)) = self.store.editing() else {
                    return;
                };
                d.book.end_comparison(&mut self.workspace.mode);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Hide").clicked() {
                    self.studio.show = false;
                }
            });
        });

        capture
    }
}
impl Doc {
    fn snapshot_strip(&mut self, ui: &mut Ui) -> Option<(u64, ShotAction)> {
        let mut action = None;
        egui::ScrollArea::horizontal()
            .id_salt(("shots", self.id))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if self.book.shots.is_empty() {
                        ui.weak("Capture a treatment to compare or restore it later.");
                    }
                    for s in &mut self.book.shots {
                        if let Some(command) = s.card(ui, self.book.compare == Some(s.key)) {
                            action = Some((s.key, command));
                        }
                    }
                });
            });
        action
    }
}
#[derive(Clone, Copy)]
pub(super) enum ShotAction {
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
            .rect_filled(rect, design::ARTWORK, ui.visuals().extreme_bg_color);
        if let Some(t) = &self.thumb {
            let size = t.resolution_vec2();
            let fit = (rect.width() / size.x).min(rect.height() / size.y);
            let image = Rect::from_center_size(rect.center(), size * fit);
            ui.painter().image(t.id(), image, FULL_UV, Color32::WHITE);
        }
        design::thumbnail(ui, &r, rect, selected);
        r.on_hover_text("Click to restore · Shift-click to compare · Right-click for options")
    }
}

impl Shot {
    fn card(&mut self, ui: &mut Ui, selected: bool) -> Option<ShotAction> {
        let mut action = None;
        ui.push_id(self.key, |ui| {
            ui.vertical(|ui| {
                let r = self.thumbnail(ui, selected);

                if r.clicked() {
                    let command = if ui.input(|i| i.modifiers.shift) {
                        ShotAction::Compare
                    } else {
                        ShotAction::Restore
                    };
                    action = Some(command);
                }
                r.context_menu(|ui| {
                    for (label, command) in ShotAction::MENU {
                        if ui.button(label).clicked() {
                            action = Some(command);
                            ui.close();
                        }
                    }
                });
                let name = egui::TextEdit::singleline(&mut self.data.name);
                ui.add(name.desired_width(108.).char_limit(60));
            });
        });

        action
    }
}
