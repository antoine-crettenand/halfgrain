use super::*;

struct Entry<'a> {
    item: Item,
    name: &'a str,
    params: &'a Params,
    hint: Option<&'a str>,
}

impl Collection {
    fn entries(self, app: &App) -> Vec<Entry<'_>> {
        match self {
            Self::Presets => PRESETS
                .iter()
                .enumerate()
                .map(|(index, preset)| Entry {
                    item: Item::Preset(index),
                    name: preset.name,
                    params: &preset.params,
                    hint: Some(preset.hint),
                })
                .collect(),
            Self::Saved => app
                .saved_settings
                .iter()
                .map(|(name, params)| Entry {
                    item: Item::Saved(name.clone()),
                    name,
                    params,
                    hint: None,
                })
                .collect(),
            Self::Variations => app
                .doc()
                .into_iter()
                .flat_map(|doc| &doc.book.variations)
                .map(|s| Entry {
                    item: Item::Variation(s.key),
                    name: &s.data.name,
                    params: &s.data.params,
                    hint: None,
                })
                .collect(),
        }
    }

    fn empty(self, ui: &mut Ui, height: f32) {
        ui.vertical_centered(|ui| {
            ui.add_space(height * 0.4);
            match self {
                Self::Variations => {
                    ui.strong("No variations yet");
                    ui.weak("Capture a look to compare or animate it in this project.");
                }
                _ => {
                    ui.strong("No saved styles");
                    ui.weak("Name the current settings below to reuse them across projects.");
                }
            }
        });
    }
}

impl Styles {
    fn tile(
        &mut self,
        ui: &mut Ui,
        entry: &Entry<'_>,
        height: f32,
        jobs: &mut Vec<(Item, Params)>,
    ) -> Option<Action> {
        let item = &entry.item;
        let selected = self.selected.as_ref() == Some(item);
        let placeholder = StylePreview::default();
        let preview = self.previews.get(item).unwrap_or(&placeholder);
        let response = preview
            .tile(ui, entry.name, selected, height, entry.params.temporal.kind)
            .on_hover_ui(|ui| {
                if let Some(hint) = entry.hint {
                    ui.label(hint);
                } else {
                    preview.saved_hint(ui, entry.name, entry.params);
                }
                if matches!(item, Item::Variation(_)) {
                    ui.weak("Shift-click to compare · Right-click for options");
                } else {
                    ui.weak("Double-click to apply · Right-click for options");
                }
            });
        if self.reveal && selected {
            response.scroll_to_me(Some(egui::Align::Center));
            self.reveal = false;
        }
        if ui.is_rect_visible(response.rect) && !self.previews.contains_key(item) {
            let mut p = entry.params.clone().sanitised();
            p.sync_pattern_colours();
            p.output = Output::Source;
            self.previews.insert(
                item.clone(),
                StylePreview {
                    texture: None,
                    colours: style_colours(&p, None),
                },
            );
            jobs.push((item.clone(), p));
        }
        let mut action = None;
        response.context_menu(|ui| action = item.menu(ui));
        if response.clicked() || response.secondary_clicked() || action.is_some() {
            self.select(item.clone(), false);
        }
        if response.clicked()
            && matches!(item, Item::Variation(_))
            && ui.input(|i| i.modifiers.shift)
        {
            return Some(Action::Compare);
        }
        if response.double_clicked() {
            return Some(Action::Apply);
        }
        action
    }

    pub(super) fn grid(&mut self, app: &App, ui: &mut Ui) -> Option<Action> {
        let entries = self.collection.entries(app);
        let mut jobs = Vec::new();
        let mut action = None;
        // Fit the whole preset grid when there is room. Keep the dialog steady across tabs.
        let space = ui.ctx().content_rect().height() - 216.;
        let rows = if space >= 432. { 3. } else { 2. };
        let chrome = rows * widgets::TILE_LABEL_HEIGHT
            + 2. * design::EMPHASIS
            + (rows - 1.) * design::BOX_PADDING as f32;
        let tile_height = ((space - chrome) / rows)
            .floor()
            .clamp(64., TILE_WIDTH * 0.8);
        let height = tile_height * rows + chrome;
        widgets::panel_scroll()
            .id_salt(("styles", self.document, self.collection))
            .max_height(height)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(design::GRID_GAP, design::BOX_PADDING as f32);
                if entries.is_empty() {
                    self.collection.empty(ui, height);
                }
                ui.add_space(design::EMPHASIS);
                for row in entries.chunks(COLUMNS) {
                    ui.horizontal(|ui| {
                        ui.add_space(design::EMPHASIS);
                        for entry in row {
                            let result = ui.push_id(&entry.item, |ui| {
                                self.tile(ui, entry, tile_height, &mut jobs)
                            });
                            if result.inner.is_some() {
                                action = result.inner;
                            }
                        }
                    });
                }
            });
        if !jobs.is_empty()
            && let Some(doc) = app.doc()
        {
            let source = doc.proxy.clone();
            let cache = self.source.clone();
            app.worker.render_tiles(
                move || cache.get_or_init(|| preview_source(&source)).clone(),
                Arc::downgrade(&self.token),
                jobs,
                |token, item, image, p, frame| {
                    Event::StyleTile(token, item, image, style_colours(p, Some(frame)))
                },
            );
        }
        action
    }
}
