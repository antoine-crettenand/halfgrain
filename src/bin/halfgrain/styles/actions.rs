use super::*;
use crate::library::unique_name;

#[derive(Clone, Copy)]
pub(super) enum Action {
    Apply,
    Rename,
    Duplicate,
    AddVariation,
    SaveStyle,
    Compare,
    Timeline,
    Export,
    Delete,
}

pub(super) enum Prompt {
    Rename(String),
    SaveStyle(String),
    Delete,
    Replace(usize),
}

impl Item {
    pub(super) fn menu(&self, ui: &mut Ui) -> Option<Action> {
        let mut action = None;
        let mut entry = |ui: &mut Ui, label: &str, choice| {
            if ui.button(label).clicked() {
                action = Some(choice);
                ui.close();
            }
        };
        entry(ui, "Apply", Action::Apply);
        if !matches!(self, Self::Preset(_)) {
            entry(ui, "Rename…", Action::Rename);
            entry(ui, "Duplicate", Action::Duplicate);
        }
        ui.separator();
        if matches!(self, Self::Variation(_)) {
            entry(ui, "Save as style…", Action::SaveStyle);
            entry(ui, "Compare", Action::Compare);
            entry(ui, "Add to timeline", Action::Timeline);
            entry(ui, "Export PNG…", Action::Export);
        } else {
            entry(ui, "Add to variations", Action::AddVariation);
        }
        if !matches!(self, Self::Preset(_)) {
            ui.separator();
            entry(ui, "Delete…", Action::Delete);
        }
        action
    }

    fn settings(&self, app: &App) -> Option<(String, Params)> {
        Some(match self {
            Self::Preset(index) => {
                let preset = PRESETS.get(*index)?;
                let mut p = preset.params.clone();
                p.output = app.store.active.params.output;
                p.sync_pattern_colours();
                validate_output(&mut p);
                (preset.name.to_owned(), p)
            }
            Self::Saved(name) => (
                name.clone(),
                app.saved_settings.get(name)?.clone().sanitised(),
            ),
            Self::Variation(key) => {
                let shot = app.doc()?.book.variations.iter().find(|s| s.key == *key)?;
                (shot.data.name.clone(), shot.data.params.clone())
            }
        })
    }
}

impl Styles {
    fn insert_style(&mut self, app: &mut App, name: String, params: Params) {
        app.saved_settings.insert(name.clone(), params);
        self.select(Item::Saved(name), true);
    }

    pub(super) fn run(&mut self, app: &mut App, action: Action, open: &mut bool) {
        let Some(item) = self.selected.clone() else {
            return;
        };
        match (action, item) {
            (Action::Apply, item) => {
                if let Some((_, params)) = item.settings(app) {
                    app.apply_look(params);
                    *open = false;
                }
            }
            (Action::Rename, item) => {
                if let Some((name, _)) = item.settings(app) {
                    self.focus_name = true;
                    self.prompt = Some(Prompt::Rename(name));
                }
            }
            (Action::SaveStyle, item) => {
                if let Some((name, _)) = item.settings(app) {
                    let name = unique_name(&name, |n| app.saved_settings.name_taken(n));
                    self.focus_name = true;
                    self.prompt = Some(Prompt::SaveStyle(name));
                }
            }
            (Action::Duplicate, Item::Saved(name)) => {
                let params = app.saved_settings[&name].clone();
                let copy = unique_name(&name, |n| app.saved_settings.name_taken(n));
                self.insert_style(app, copy, params);
            }
            (Action::AddVariation | Action::Duplicate, item) => {
                if let Some((name, params)) = item.settings(app)
                    && let Some(key) = app.add_variation(&name, params)
                {
                    self.select(Item::Variation(key), true);
                }
            }
            (Action::Compare, Item::Variation(key)) => {
                app.compare_variation(key);
                *open = false;
            }
            (Action::Timeline, Item::Variation(key)) => {
                let frame = app.variation_frame_index();
                if app
                    .doc()
                    .is_some_and(|doc| doc.book.timeline.transitions.keys.contains_key(&frame))
                {
                    self.prompt = Some(Prompt::Replace(frame));
                } else {
                    app.add_to_timeline(key);
                    *open = false;
                }
            }
            (Action::Export, Item::Variation(key)) => {
                app.export_variation(key);
            }
            (Action::Delete, _) => self.prompt = Some(Prompt::Delete),
            _ => {}
        }
    }

    // Saved styles use names as keys. Invalidate pending jobs before a name can be reused.
    fn remove_style(&mut self, app: &mut App, name: &str) -> Option<Params> {
        self.token = Arc::new(());
        self.previews.retain(|item, preview| {
            preview.texture.is_some() && !matches!(item, Item::Saved(n) if n == name)
        });
        app.saved_settings.remove(name)
    }

    fn confirm(&mut self, app: &mut App, prompt: Prompt, open: &mut bool) {
        let Some(item) = self.selected.clone() else {
            return;
        };
        match (prompt, item) {
            (Prompt::Rename(name), Item::Saved(old)) => {
                if let Some(params) = self.remove_style(app, &old) {
                    self.insert_style(app, name.trim().to_owned(), params);
                }
            }
            (Prompt::Rename(name), Item::Variation(key)) => {
                app.rename_variation(key, name.trim().to_owned());
            }
            (Prompt::SaveStyle(name), item) => {
                if let Some((_, params)) = item.settings(app) {
                    self.insert_style(app, name.trim().to_owned(), params);
                }
            }
            (Prompt::Delete, Item::Saved(name)) => {
                self.remove_style(app, &name);
                self.selected = None;
            }
            (Prompt::Delete, Item::Variation(key)) => {
                app.delete_variation(key);
                self.previews.remove(&Item::Variation(key));
                self.selected = None;
            }
            (Prompt::Replace(_), Item::Variation(key)) => {
                app.add_to_timeline(key);
                *open = false;
            }
            _ => {}
        }
    }

    pub(super) fn save_row(&mut self, app: &mut App, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (valid, enter) = name_field(ui, &mut self.name, 106., "Style name", false, |s| {
                app.saved_settings.name_taken(s)
            });
            let save = ui
                .add_enabled(
                    valid,
                    egui::Button::new("Save current").min_size(vec2(106., design::CONTROL_HEIGHT)),
                )
                .on_hover_text("Save the current editor settings for use in any project");
            if valid && (enter || save.clicked()) {
                self.insert_style(
                    app,
                    self.name.trim().to_owned(),
                    app.store.active.params.clone(),
                );
                self.name.clear();
            }
        });
    }

    pub(super) fn prompt_row(&mut self, app: &mut App, ui: &mut Ui, open: &mut bool) {
        let mut prompt = self.prompt.take().unwrap();
        let variations = self.is_variations();
        let focus = std::mem::take(&mut self.focus_name);
        let (label, valid, enter) = ui
            .horizontal(|ui| {
                ui.set_height(design::CONTROL_HEIGHT);
                match &mut prompt {
                    Prompt::Rename(name) => {
                        let hint = if variations {
                            "Variation name"
                        } else {
                            "Style name"
                        };
                        let (valid, enter) = name_field(ui, name, 0., hint, focus, |s| {
                            if variations {
                                app.doc().is_some_and(|doc| {
                                    doc.book.variations.iter().any(|shot| shot.data.name == s)
                                })
                            } else {
                                app.saved_settings.name_taken(s)
                            }
                        });
                        ("Rename", valid, enter)
                    }
                    Prompt::SaveStyle(name) => {
                        let (valid, enter) = name_field(ui, name, 0., "Style name", focus, |s| {
                            app.saved_settings.name_taken(s)
                        });
                        ("Save as style", valid, enter)
                    }
                    Prompt::Delete if variations => {
                        ui.strong("Delete selected variation?");
                        ui.weak("Timeline keys will stay in place.");
                        ("Delete", true, false)
                    }
                    Prompt::Delete => {
                        ui.strong("Delete selected style?");
                        ("Delete", true, false)
                    }
                    Prompt::Replace(frame) => {
                        ui.strong(format!(
                            "Replace the variation key at frame {}?",
                            *frame + 1
                        ));
                        ("Replace", true, false)
                    }
                }
            })
            .inner;
        ui.separator();
        design::action_row(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button =
                    widgets::primary_button(ui, label).min_size(vec2(96., design::ACTION_HEIGHT));
                let save = ui.add_enabled(valid, button).clicked();
                if ui.button("Cancel").clicked() {
                    return;
                }
                if valid && (save || enter) {
                    self.confirm(app, prompt, open);
                } else {
                    self.prompt = Some(prompt);
                }
            });
        });
    }
}

fn name_field(
    ui: &mut Ui,
    text: &mut String,
    reserve: f32,
    hint: &str,
    focus: bool,
    taken: impl Fn(&str) -> bool,
) -> (bool, bool) {
    ui.set_height(design::CONTROL_HEIGHT);
    let width = ui.available_width()
        - reserve
        - if reserve > 0. {
            ui.spacing().item_spacing.x
        } else {
            0.
        };
    let field = ui.add_sized(
        [width, design::CONTROL_HEIGHT],
        egui::TextEdit::singleline(text)
            .hint_text(hint)
            .id_salt(("library name", reserve > 0.))
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(width),
    );
    if focus {
        field.request_focus();
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), field.id) {
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::select_all_str(text)));
            egui::TextEdit::store_state(ui.ctx(), field.id, state);
        }
    }
    let name = text.trim();
    let valid = !name.is_empty() && !taken(name);
    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if !valid && !name.is_empty() {
        field.on_hover_text("Choose an unused name.");
    }
    (valid, enter)
}
