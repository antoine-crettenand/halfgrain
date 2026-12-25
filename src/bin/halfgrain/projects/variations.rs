use super::*;
use crate::timeline::transitions;
use halfgrain::engine::temporal::MotionKind;
use halfgrain::motion::{TransitionKind, TransitionTrack};
use std::time::{SystemTime, UNIX_EPOCH};

impl Book {
    pub(crate) fn end_comparison(&mut self, mode: &mut Preview) {
        self.compare = None;
        self.reference = None;
        *mode = Preview::Dithered;
    }
    pub(crate) fn remove_variation(&mut self, index: usize, mode: &mut Preview) -> VariationEntry {
        let shot = self.variations.remove(index);
        if self.compare == Some(shot.key) {
            self.end_comparison(mode);
        }
        shot
    }
}
impl App {
    pub(crate) fn capture_current(&mut self) -> Option<u64> {
        let params = match self.variation_frame() {
            Some(frame) => frame.single_look()?,
            None => self.frame_params(),
        };
        self.capture(params)
    }

    pub(crate) fn capture(&mut self, params: Params) -> Option<u64> {
        let motion = params.temporal.kind;
        let name = format!("{} {}", params.algorithm.label(), self.doc()?.book.next + 1);
        let key = self.add_variation(&name, params)?;
        self.workspace
            .feedback
            .notify(if motion == MotionKind::Off {
                "Variation captured".to_owned()
            } else {
                format!("Captured · {}", motion.label())
            });
        Some(key)
    }

    pub(crate) fn add_variation(&mut self, name: &str, params: Params) -> Option<u64> {
        let (d, editor) = self.store.editing()?;
        let b = &mut d.book;
        let name = library::unique_name(name, |n| b.variations.iter().any(|s| s.data.name == n));
        let key = b.next;
        b.next += 1;
        self.worker
            .variations(d.id, d.proxy.clone(), vec![(key, params.clone())], false);
        b.variations.push(VariationEntry {
            key,
            thumb: None,
            data: Variation {
                name,
                params,
                created: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            },
        });
        b.history.record(history::Edit::Remove(key));
        editor.redo.clear();
        Some(key)
    }

    pub(crate) fn rename_variation(&mut self, key: u64, name: String) {
        if let Some((doc, editor)) = self.store.editing()
            && let Some(s) = doc.book.variations.iter_mut().find(|s| s.key == key)
            && name != s.data.name
        {
            let previous = std::mem::replace(&mut s.data.name, name);
            doc.book
                .history
                .record(history::Edit::Rename(key, previous));
            editor.redo.clear();
        }
    }

    pub(crate) fn delete_variation(&mut self, key: u64) {
        let Some((doc, editor)) = self.store.editing() else {
            return;
        };
        let Some(index) = doc.book.variations.iter().position(|s| s.key == key) else {
            return;
        };
        let shot = doc.book.remove_variation(index, &mut self.workspace.mode);
        doc.book
            .history
            .record(history::Edit::Restore(index, Box::new(shot)));
        editor.redo.clear();
    }

    pub(crate) fn export_variation(&mut self, key: u64) {
        let Some(doc) = self.doc() else { return };
        let Some(shot) = doc.book.variations.iter().find(|s| s.key == key) else {
            return;
        };
        if !self.exporting
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("PNG", &["png"])
                .set_file_name("variation.png")
                .save_file()
        {
            let job = (
                doc.source.clone(),
                files::ExportKind::Image(path),
                shot.data.params.clone(),
            );
            self.exporting = true;
            self.worker.export(vec![job]);
        }
    }

    pub(crate) fn compare_variation(&mut self, key: u64) {
        let Some((doc, _)) = self.store.editing() else {
            return;
        };
        let Some(shot) = doc.book.variations.iter().find(|s| s.key == key) else {
            return;
        };
        let video = self.studio.player.original.as_ref();
        let source = video.map_or(&doc.proxy, |(frame, _)| frame);
        doc.book.compare = Some(key);
        doc.book.reference = if video.is_none() {
            shot.thumb.clone()
        } else {
            None
        };
        self.worker.variations(
            doc.id,
            source.clone(),
            vec![(key, shot.data.params.clone())],
            true,
        );
        self.workspace.mode = Preview::Split;
    }

    pub(crate) fn variation_frame_index(&self) -> usize {
        if self.studio.player.open {
            self.studio.player.frame
        } else {
            self.doc().map_or(0, |d| d.book.timeline.start_frame)
        }
    }

    pub(crate) fn add_to_timeline(&mut self, key: u64) {
        let Some(doc) = self.doc() else { return };
        let Some(shot) = doc.book.variations.iter().find(|s| s.key == key) else {
            return;
        };
        let frame = self.variation_frame_index();
        let mut track = doc.book.timeline.transitions.clone();
        track.keys.insert(frame, shot.data.clone());
        self.open_transition(frame, Some(track));
    }

    pub(crate) fn transition_button(&mut self, ui: &mut Ui) -> bool {
        let Some(doc) = self.doc() else { return false };
        let book = &doc.book;
        let timeline = &book.timeline;
        let track = if timeline.has_variations() {
            if !ui
                .button("Edit transition")
                .on_hover_text("Open the Variations track in the timeline")
                .clicked()
            {
                return false;
            }
            None
        } else {
            let Some(track) = ui
                .push_id(("transition", doc.id), |ui| TransitionDraft::show(ui, book))
                .inner
            else {
                return false;
            };
            Some(track)
        };
        let mut frames = track
            .as_ref()
            .unwrap_or(&timeline.transitions)
            .keys
            .range(timeline.start_frame..)
            .map(|(&frame, _)| frame);
        let first = frames.next().unwrap_or(timeline.start_frame);
        let frame = usize::midpoint(first, frames.next().unwrap_or(first));
        self.open_transition(frame, track);
        true
    }

    fn open_transition(&mut self, frame: usize, track: Option<TransitionTrack>) {
        let Some((doc, editor)) = self.store.editing() else {
            return;
        };
        let book = &mut doc.book;
        if let Some(track) = track
            && track != book.timeline.transitions
        {
            book.history
                .record(history::Edit::Timeline(Box::new(book.timeline.clone())));
            editor.redo.clear();
            book.timeline.transitions = track;
            if book.path.is_none() && book.timeline.clip.is_none() {
                self.timeline_defaults = timeline::preferences(&book.timeline);
            }
        }
        book.end_comparison(&mut self.workspace.mode);
        self.workspace.timeline_open = true;
        self.studio.player.open = true;
        self.studio.player.seek(frame);
        self.request_preview();
    }
}

#[derive(Clone, Copy)]
struct TransitionDraft {
    keys: [u64; 2],
    all: bool,
    kind: TransitionKind,
}

impl TransitionDraft {
    fn show(ui: &mut Ui, book: &Book) -> Option<TransitionTrack> {
        let variations = &book.variations;
        let count = book.timeline.output_frames();
        let button = ui
            .add_enabled(
                variations.len() >= 2 && count >= 2,
                egui::Button::new("Transition…"),
            )
            .on_disabled_hover_text(if variations.len() < 2 {
                "Capture two variations to create a transition."
            } else {
                "Choose at least two frames in the timeline."
            })
            .on_hover_text("Animate between variations in the timeline");
        if !button.enabled() {
            return None;
        }
        let id = button.id;
        if button.clicked() {
            let draft = Self {
                keys: [
                    variations[variations.len() - 2].key,
                    variations[variations.len() - 1].key,
                ],
                all: false,
                kind: book.timeline.transitions.settings.kind,
            };
            ui.data_mut(|d| d.insert_temp(id, draft));
        }
        timeline::popup(&button, 284., |ui| {
            let mut draft = ui.data(|d| d.get_temp::<Self>(id))?;
            ui.spacing_mut().item_spacing = Vec2::splat(design::GAP);
            draft.all &= (3..=count).contains(&variations.len());
            ui.add_enabled_ui(!draft.all, |ui| {
                draft.endpoint(ui, variations, 0, "From");
                draft.endpoint(ui, variations, 1, "To");
            });
            transitions::method(ui, &mut draft.kind);
            ui.separator();
            let mut add = false;
            design::action_row(ui, |ui| {
                if variations.len() > 2 {
                    ui.add_enabled(
                        variations.len() <= count,
                        egui::Checkbox::new(&mut draft.all, "All variations"),
                    )
                    .on_disabled_hover_text("Increase the timeline length to fit all variations.")
                    .on_hover_text("Space all variations evenly in capture order");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let accent = ui.visuals().selection;
                    let button = egui::Button::new(
                        egui::RichText::new("Add to timeline")
                            .color(accent.stroke.color)
                            .strong(),
                    )
                    .fill(accent.bg_fill);
                    add = ui
                        .add(button)
                        .on_hover_text("Copy settings into keys. The originals stay in Variations.")
                        .clicked();
                });
            });
            ui.data_mut(|d| d.insert_temp(id, draft));
            if add {
                ui.close();
            }
            add.then_some(draft)
        })
        .flatten()?
        .track(book)
    }

    fn endpoint(&mut self, ui: &mut Ui, variations: &[VariationEntry], i: usize, label: &str) {
        let endpoint = if self.all {
            &variations[i * (variations.len() - 1)]
        } else if let Some(selected) = variations.iter().find(|s| s.key == self.keys[i]) {
            selected
        } else {
            ui.close();
            return;
        };
        transitions::choice(ui, label, endpoint.transition_label(), |ui| {
            for shot in variations {
                let choice =
                    egui::Button::selectable(shot.key == endpoint.key, shot.transition_label())
                        .truncate();
                if ui
                    .add(choice)
                    .on_hover_text(transitions::name(&shot.data))
                    .clicked()
                {
                    if shot.key == self.keys[1 - i] {
                        self.keys.swap(0, 1);
                    } else {
                        self.keys[i] = shot.key;
                    }
                    return true;
                }
            }
            false
        });
    }

    fn track(self, book: &Book) -> Option<TransitionTrack> {
        let t = &book.timeline;
        let variations = &book.variations;
        let selected = if self.all {
            variations.iter().collect()
        } else {
            self.keys
                .into_iter()
                .map(|key| variations.iter().find(|s| s.key == key))
                .collect::<Option<Vec<_>>>()?
        };
        // A seamless loop reserves the final interval for the return to the first print.
        let (intervals, span) = if t.looping() {
            (selected.len(), t.output_frames())
        } else {
            (selected.len() - 1, t.output_frames() - 1)
        };
        let mut track = t.transitions.clone();
        track.settings.kind = self.kind;
        for (i, shot) in selected.into_iter().enumerate() {
            let frame = t.start_frame + (i * span + intervals / 2) / intervals;
            track.keys.insert(frame, shot.data.clone());
        }
        Some(track)
    }
}
impl VariationEntry {
    pub(crate) fn transition_label(&self) -> egui::Atoms<'_> {
        use egui::IntoAtoms;
        let label = transitions::name(&self.data);
        if let Some(texture) = &self.thumb {
            (egui::Image::new(texture).max_size(vec2(32., 20.)), label).into_atoms()
        } else {
            label.into_atoms()
        }
    }
}
