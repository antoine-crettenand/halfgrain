use super::*;
use std::sync::Weak;

impl App {
    fn style_files(&mut self, ui: &mut Ui, open: &mut bool) {
        ui.menu_button("JSON…", |ui| {
            if ui.button("Load JSON…").clicked()
                && let Some(f) = rfd::FileDialog::new()
                    .add_filter("Settings", &["json"])
                    .pick_file()
            {
                match files::load_params(&f) {
                    Ok(p) => {
                        self.apply(p);
                        *open = false;
                    }
                    Err(e) => self.status = format!("Could not read those settings: {e}"),
                }
            }
            if ui.button("Save current JSON…").clicked()
                && let Some(f) = rfd::FileDialog::new()
                    .add_filter("Settings", &["json"])
                    .set_file_name("halfgrain.json")
                    .save_file()
            {
                self.status = files::save_params(&f, &self.store.active.params).map_or_else(
                    |e| format!("Could not save: {e}"),
                    |()| format!("Saved {}", f.display()),
                );
            }
        });
    }
}

const PRESETS: [(&str, Algorithm, f64); 4] = [
    ("Fine diffusion", Algorithm::FloydSteinberg, 1.),
    ("Newsprint", Algorithm::Dots45, 5.),
    ("Etching", Algorithm::Lines45, 3.),
    ("Ordered grain", Algorithm::Bayer8, 2.),
];

#[derive(Default)]
pub(super) struct Styles {
    saved: bool,
    selected: Option<String>,
    name: String,
    removing: bool,
    reveal: bool,
    token: Arc<()>,
    previews: HashMap<String, Option<TextureHandle>>,
    document: Option<u64>,
}

impl Styles {
    pub(super) fn new(app: &App) -> Self {
        Self {
            saved: !app.saved_settings.is_empty(),
            document: app.doc().map(|d| d.id),
            ..Default::default()
        }
    }

    pub(super) fn receive(
        &mut self,
        ctx: &egui::Context,
        token: Weak<()>,
        name: String,
        image: egui::ColorImage,
    ) {
        if token.ptr_eq(&Arc::downgrade(&self.token)) {
            self.previews.insert(
                name,
                Some(ctx.load_texture("style", image, TextureOptions::NEAREST)),
            );
        }
    }

    fn params(&self, app: &App, name: &str) -> Option<Params> {
        if self.saved {
            return app.saved_settings.get(name).cloned().map(Params::sanitised);
        }
        let &(_, algorithm, size) = PRESETS.iter().find(|p| p.0 == name)?;
        Some(Params {
            algorithm,
            size,
            output: app.store.active.params.output,
            ..Default::default()
        })
    }

    fn reset_grid(&mut self) {
        self.selected = None;
        self.reveal = false;
        self.removing = false;
        self.token = Arc::new(());
        self.previews.clear();
    }

    fn grid(&mut self, app: &App, ui: &mut Ui) {
        let names: Vec<_> = if self.saved {
            app.saved_settings.keys().map(String::as_str).collect()
        } else {
            PRESETS.iter().map(|p| p.0).collect()
        };
        let mut jobs = Vec::new();
        let height = (ui.ctx().content_rect().height() - 240.).clamp(100., 278.);
        widgets::panel_scroll()
            .id_salt(("styles", self.saved))
            .max_height(height)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(design::GRID_GAP, design::BOX_PADDING as f32);
                if names.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(height * 0.4);
                        ui.strong("No saved styles");
                        ui.weak("Name the current settings below to reuse them.");
                    });
                }
                for row in names.chunks(2) {
                    ui.horizontal(|ui| {
                        ui.add_space(design::SEGMENT_GAP);
                        let width =
                            (ui.available_width() - design::GRID_GAP - design::SEGMENT_GAP) / 2.;
                        for &name in row {
                            let image = self
                                .previews
                                .get(name)
                                .and_then(Option::as_ref)
                                .map(TextureHandle::id);
                            let response = tile(
                                ui,
                                image,
                                name,
                                self.selected.as_deref() == Some(name),
                                width,
                            )
                            .on_hover_text(name)
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if self.reveal && self.selected.as_deref() == Some(name) {
                                response.scroll_to_me(Some(egui::Align::Center));
                                self.reveal = false;
                            }
                            if response.clicked() {
                                self.selected = Some(name.to_owned());
                                self.removing = false;
                            }
                            if ui.is_rect_visible(response.rect)
                                && !self.previews.contains_key(name)
                                && let Some(mut p) = self.params(app, name)
                            {
                                p.output = Output::Source;
                                jobs.push((name.to_owned(), p));
                                self.previews.insert(name.to_owned(), None);
                            }
                        }
                    });
                }
            });
        if !jobs.is_empty()
            && let Some(doc) = app.doc()
        {
            app.worker.render_tiles(
                doc.thumb.clone(),
                Arc::downgrade(&self.token),
                jobs,
                Event::StyleTile,
            );
        }
    }

    fn save_row(&mut self, app: &mut App, ui: &mut Ui) {
        ui.horizontal(|ui| {
            const SAVE_WIDTH: f32 = 106.;
            ui.set_height(design::CONTROL_HEIGHT);
            let field_width = ui.available_width() - ui.spacing().item_spacing.x - SAVE_WIDTH;
            let field = ui.add_sized(
                [field_width, design::CONTROL_HEIGHT],
                egui::TextEdit::singleline(&mut self.name)
                    .hint_text("Style name")
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(field_width),
            );
            let name = self.name.trim();
            let duplicate = app.saved_settings.contains_key(name);
            let valid = !name.is_empty() && !duplicate;
            let save = ui.add_enabled(
                valid,
                egui::Button::new("Save current")
                    .min_size(vec2(SAVE_WIDTH, design::CONTROL_HEIGHT)),
            );
            if duplicate {
                save.on_disabled_hover_text("A style with this name already exists.");
            } else if valid
                && (save.clicked()
                    || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))))
            {
                let name = name.to_owned();
                if !self.saved {
                    self.saved = true;
                    self.reset_grid();
                }
                app.saved_settings
                    .insert(name.clone(), app.store.active.params.clone());
                self.reveal = true;
                self.selected = Some(name);
                self.name.clear();
                self.removing = false;
            }
        });
    }

    pub(super) fn show(&mut self, app: &mut App, ctx: &egui::Context) -> bool {
        if self.document != app.doc().map(|d| d.id) {
            *self = Self::new(app);
        }
        let mut open = true;
        let modal = export::dialog(ctx, "styles").show(ctx, |ui| {
            export::header(ui, "Styles", app.doc().map_or("", |d| &d.name));
            let saved = self.saved;
            segments(
                ui,
                &mut self.saved,
                &[(false, "Presets"), (true, "Saved styles")],
            );
            if saved != self.saved {
                self.reset_grid();
            }
            self.grid(app, ui);
            self.save_row(app, ui);
            ui.separator();
            design::action_row(ui, |ui| {
                if self.removing {
                    ui.strong("Remove selected style?");
                    if ui.button("Cancel").clicked() {
                        self.removing = false;
                    }
                    if ui.button("Remove").clicked() {
                        if let Some(name) = &self.selected {
                            app.saved_settings.remove(name);
                        }
                        self.reset_grid();
                    }
                    return;
                }
                app.style_files(ui, &mut open);
                if self.saved && self.selected.is_some() && ui.button("Remove…").clicked() {
                    self.removing = true;
                }
                if export::actions(ui, "Apply", self.selected.is_some(), &mut open)
                    && let Some(p) = self.selected.as_ref().and_then(|n| self.params(app, n))
                {
                    app.apply(p);
                    open = false;
                }
            });
        });
        open && !modal.should_close()
    }
}
