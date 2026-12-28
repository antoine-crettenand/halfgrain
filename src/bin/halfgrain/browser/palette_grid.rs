use super::*;
use halfgrain::{inks, params::Rgb};

const SAVED: &str = "My palettes";
const TILE_HEIGHT: f32 = 65.;

fn palette_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter(
        "Palette",
        &["ase", "gpl", "pal", "hex", "txt", "json", "png"],
    )
}

fn active_inks(inks: &[Swatch]) -> impl Iterator<Item = &Swatch> {
    inks.iter().filter(|s| s.active())
}

fn paint_inks(
    pen: &egui::Painter,
    strip: Rect,
    inks: &[Swatch],
    r: &egui::Response,
) -> (usize, Option<[u8; 3]>) {
    let count = active_inks(inks).count();
    let mut hovered = None;
    for (i, ink) in active_inks(inks).enumerate() {
        let x = |j: usize| strip.left() + strip.width() * j as f32 / count as f32;
        let spot = Rect::from_min_max(pos2(x(i), strip.top()), pos2(x(i + 1), strip.bottom()));
        let [red, green, blue] = ink.print;
        pen.rect_filled(spot, 0., Color32::from_rgb(red, green, blue));
        if r.hover_pos().is_some_and(|p| spot.contains(p)) {
            hovered = Some(ink.print);
        }
    }
    (count, hovered)
}

fn palette_tile(
    ui: &mut Ui,
    name: &str,
    inks: &[Swatch],
    width: f32,
    active: bool,
    image: bool,
) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(width, TILE_HEIGHT), Sense::click());
    let strip = Rect::from_min_size(rect.min, vec2(width, 44.));
    let pen = ui.painter();
    let v = ui.visuals();
    let (count, hovered) = paint_inks(pen, strip, inks, &r);
    let accent = v.selection.bg_fill;
    design::thumbnail(ui, &r, strip, active);
    let colour = if active { accent } else { v.text_color() };
    let inset = if image {
        widgets::section_icon(
            pen,
            pos2(rect.left() + 7., strip.bottom() + 11.),
            "Image",
            colour,
        );
        19.
    } else {
        0.
    };
    let count_rect = pen.text(
        pos2(rect.right(), strip.bottom() + 4.),
        egui::Align2::RIGHT_TOP,
        if count == 0 {
            "…".into()
        } else {
            count.to_string()
        },
        egui::FontId::monospace(design::SMALL),
        v.weak_text_color(),
    );
    let mut job = egui::text::LayoutJob::simple_singleline(
        name.to_owned(),
        egui::FontId::proportional(design::SMALL),
        colour,
    );
    job.wrap.max_width = width - inset - count_rect.width() - design::BUTTON_GAP;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let title = pen.layout_job(job);
    pen.galley(
        pos2(rect.left() + inset, strip.bottom() + 4.),
        title,
        colour,
    );
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, active, name));
    r.on_hover_ui(|ui| {
        ui.strong(name);
        if let Some(ink) = hovered {
            ui.monospace(format!("#{}", hex(ink)));
        }
    })
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[derive(Default)]
pub(super) struct ImagePalette {
    doc: Option<u64>,
    request: Option<u64>,
    pending: Option<Receiver<Vec<Swatch>>>,
    inks: Vec<Swatch>,
}

impl App {
    // A composite can combine several prints, so it has no single extracted
    // palette. Use the Current image tile for its first automatic key.
    pub(crate) fn image_palette_for_key(&mut self, ui: &Ui) -> Option<&[Swatch]> {
        self.update_image_palette(ui, false);
        let tile = &self.browser.image_palette;
        (tile.request == Some(self.preview.latest().id) && tile.pending.is_none())
            .then_some(tile.inks.as_slice())
    }

    fn update_image_palette(&mut self, ui: &Ui, auto: bool) {
        let doc = self.doc().map(|d| d.id);
        let tile = &mut self.browser.image_palette;
        if tile.doc != doc {
            *tile = ImagePalette {
                doc,
                ..Default::default()
            };
            self.palettes.name = None;
        }
        if auto {
            tile.pending = None;
            tile.request = None;
            if let Some(inks) = &self.extracted {
                tile.inks.clone_from(inks);
            }
            return;
        }
        if let Some(rx) = &tile.pending {
            if let Ok(inks) = rx.try_recv() {
                if tile.request == Some(self.preview.latest().id) {
                    tile.inks = inks;
                }
                tile.pending = None;
            } else {
                return;
            }
        }
        if tile.request == Some(self.preview.latest().id)
            || self.preview.pending()
            || self.dragging
            || self.studio.player.playing
        {
            return;
        }
        let Some(doc) = self.doc() else { return };
        let source = self
            .studio
            .player
            .original
            .as_ref()
            .map_or(&doc.proxy, |(frame, _)| frame)
            .clone();
        let mut params = self.frame_params();
        params.mode = Mode::Indexed;
        params.palette = None;
        params.disabled_inks.clear();
        params.ink_edits.clear();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ui.ctx().clone();
        self.browser.image_palette.pending = Some(rx);
        self.browser.image_palette.request = Some(self.preview.latest().id);
        rayon::spawn(move || {
            let inks =
                halfgrain::engine::RenderContext::default().drag_palette(&source, &params, &params);
            if tx.send(inks).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    fn palette_export_colours(&self) -> Result<Vec<Rgb>, &'static str> {
        if self.store.active.params.mode != Mode::Indexed {
            return Err("Select Indexed mode in Colour to export a palette.");
        }
        let inks = self
            .current_palette()
            .ok_or(if self.previewing_variations() {
                "Turn on Bypass animation to export the current palette."
            } else {
                "Waiting for the current palette."
            })?;
        let colours: Vec<_> = active_inks(inks).map(|s| s.print).collect();
        if colours.is_empty() {
            return Err("Enable an ink to export the palette.");
        }
        Ok(colours)
    }

    fn import_palette_file(&mut self, path: &std::path::Path) {
        match inks::load(path) {
            Ok(colours) => {
                self.choose_palette(Some(colours.into_iter().map(Swatch::new).collect()))
            }
            Err(e) => self.status = format!("Could not import palette: {e}"),
        }
    }

    fn palette_files(&mut self, ui: &mut Ui) {
        let files = egui::Button::new(Icon::File.atom())
            .min_size(vec2(24., 24.))
            .frame_when_inactive(false);
        egui::containers::menu::MenuButton::from_button(files)
            .ui(ui, |ui| {
                if ui
                    .button("Import palette…")
                    .on_hover_text("Apply a palette file in Indexed mode")
                    .clicked()
                {
                    ui.close();
                    if let Some(path) = palette_dialog().pick_file() {
                        self.import_palette_file(&path);
                    }
                }
                let colours = self.palette_export_colours();
                let export = ui
                    .add_enabled(colours.is_ok(), egui::Button::new("Export palette…"))
                    .on_hover_text("Save the active print colours to a file");
                let colours = match colours {
                    Ok(colours) => colours,
                    Err(reason) => {
                        export.on_disabled_hover_text(reason);
                        return;
                    }
                };
                if export.clicked() {
                    ui.close();
                    if let Some(path) = palette_dialog().set_file_name("inks.ase").save_file() {
                        self.status = inks::save(&path, &colours).map_or_else(
                            |e| format!("Could not export palette: {e}"),
                            |()| format!("Saved {}", path.display()),
                        );
                    }
                }
            })
            .0
            .on_hover_text("Import or export a palette");
    }

    fn saved_header(&mut self, ui: &mut Ui) -> (bool, Option<String>) {
        let indexed = self.store.active.params.mode == Mode::Indexed;
        let mut start = false;
        let open = ui
            .horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let plus = egui::Button::new(egui::RichText::new("+").heading())
                        .min_size(vec2(24., 24.))
                        .frame_when_inactive(false);
                    if ui
                        .add_enabled(indexed, plus)
                        .on_hover_text("Save current palette")
                        .on_disabled_hover_text(
                            "Select Indexed mode in Colour to enable palette saving.",
                        )
                        .clicked()
                    {
                        start = self.palettes.name.is_none();
                        self.palettes.name = start.then(String::new);
                        reveal_group(ui, SAVED);
                    }
                    self.palette_files(ui);
                    let library = &self.palettes.saved;
                    let current = self.selected_palette_tile();
                    let active = library.values().any(|p| Some(p.as_slice()) == current);
                    heading_row(ui, SAVED, library.len(), active)
                })
                .inner
            })
            .inner;
        if !open || !indexed || ui.input(|i| i.key_pressed(Key::Escape)) {
            self.palettes.name = None;
        }
        let Some(mut draft) = self.palettes.name.take() else {
            return (open, None);
        };
        let mut saved = None;
        ui.horizontal(|ui| {
            let input = ui.add(
                egui::TextEdit::singleline(&mut draft)
                    .hint_text("Palette name")
                    .desired_width(ui.available_width() - 64.),
            );
            if start {
                input.request_focus();
            }
            let name = draft.trim();
            let inks = self.current_palette();
            let disabled = if inks.is_none() {
                Some("Waiting for colours")
            } else if name.is_empty() {
                Some("Enter a palette name")
            } else if self.palettes.saved.name_taken(name) {
                Some("This palette name is already in use")
            } else {
                None
            };
            let save = ui.add_enabled(disabled.is_none(), egui::Button::new("Save"));
            if let Some(reason) = disabled {
                save.on_disabled_hover_text(reason);
            } else if let Some(inks) = inks
                && (save.clicked()
                    || (input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))))
            {
                let inks = inks.to_vec();
                self.palettes.saved.insert(name.to_owned(), inks);
                saved = Some(name.to_owned());
            }
        });
        if saved.is_none() {
            self.palettes.name = Some(draft);
        }
        (open, saved)
    }

    fn selected_palette_tile(&self) -> Option<&[Swatch]> {
        if self.animating_palette() {
            self.current_palette()
        } else {
            let p = &self.store.active.params;
            p.palette.as_deref().filter(|_| p.mode == Mode::Indexed)
        }
    }

    pub(super) fn palette_browser(&mut self, ui: &mut Ui) {
        let auto = self.store.active.params.mode == Mode::Indexed
            && self.store.active.params.palette.is_none()
            && !self.animating_palette();
        self.update_image_palette(ui, auto && !self.previewing_variations());
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let image = tile_grid(ui, 1, |ui, width| {
                palette_tile(
                    ui,
                    "Current image",
                    &self.browser.image_palette.inks,
                    width,
                    auto,
                    true,
                )
            });
            ui.add_space(design::BUTTON_GAP);
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                self.palette_collections(ui, &image);
            });
        });
    }

    fn palette_collections(&mut self, ui: &mut Ui, image: &egui::Response) {
        let reveal = self.browser.reveal_palette.take();
        let bounds = ui.available_rect_before_wrap().union(image.rect);
        let list = widgets::panel_scroll()
            .id_salt("palette grid")
            .show(ui, |ui| {
                let (open, saved) = self.saved_header(ui);
                let current = self.selected_palette_tile();
                let mut grid = PaletteGrid {
                    current,
                    reveal,
                    ..Default::default()
                };
                if open {
                    grid.saved(ui, &self.palettes.saved, saved.as_deref());
                }
                let mut after_grid = !grid.rows.is_empty();
                for group in palettes::collections() {
                    section_gap(ui, after_grid);
                    after_grid = grid.collection(ui, group);
                }
                grid.register(ui, image, None);
                grid.rows.push(vec![(image.id, None)]);
                let next =
                    grid_arrow(ui, bounds, grid.focused.is_some()).and_then(|key| grid.next(key));
                let choice = next.map(|(_, inks)| inks).or(grid.choice);
                let result = (grid.remove, choice.map(|p| p.map(<[_]>::to_vec)));
                self.browser.reveal_palette = next.map(|(id, _)| id);
                result
            });
        let (remove, choice) = list.inner;
        if let Some(name) = remove {
            self.palettes.saved.remove(&name);
        } else if let Some(inks) = choice {
            self.choose_palette(inks);
        }
    }
}

type Tile<'a> = (egui::Id, Option<&'a [Swatch]>);

#[derive(Default)]
struct PaletteGrid<'a> {
    current: Option<&'a [Swatch]>,
    reveal: Option<egui::Id>,
    focused: Option<egui::Id>,
    rows: Vec<Vec<Tile<'a>>>,
    choice: Option<Option<&'a [Swatch]>>,
    remove: Option<String>,
}
impl<'a> PaletteGrid<'a> {
    fn tile(&mut self, ui: &mut Ui, name: &str, inks: &'a [Swatch], width: f32) -> egui::Response {
        let r = palette_tile(ui, name, inks, width, self.current == Some(inks), false);
        self.register(ui, &r, Some(inks));
        r
    }
    fn register(&mut self, ui: &Ui, r: &egui::Response, inks: Option<&'a [Swatch]>) {
        if self.reveal == Some(r.id) {
            if inks.is_some() {
                r.scroll_to_me(None);
            }
            r.request_focus();
        }
        if grid_focus(ui, r) {
            self.focused = Some(r.id);
        }
        if r.clicked() {
            self.choice = Some(inks);
        }
    }
    fn next(&self, key: Key) -> Option<Tile<'a>> {
        let mut tiles = self.rows.iter().flatten().copied();
        let start = tiles
            .clone()
            .find(|(id, _)| Some(*id) == self.focused)
            .or_else(|| tiles.find(|(_, inks)| self.current == *inks));
        start
            .and_then(|tile| navigate(&self.rows, tile, key))
            .or_else(|| self.rows.first()?.first().copied())
    }
    fn saved(&mut self, ui: &mut Ui, library: &'a Library<Vec<Swatch>>, saved: Option<&str>) {
        let entries = library
            .iter()
            .map(|(name, inks)| (name.as_str(), inks.as_slice()));
        self.tiles(ui, entries, |r, name| {
            if saved == Some(name) {
                r.scroll_to_me(Some(egui::Align::Center));
            }
            let mut remove = false;
            r.context_menu(|ui| {
                if ui.button("Remove palette").clicked() {
                    ui.close();
                    remove = true;
                }
            });
            remove
        });
    }

    fn collection(&mut self, ui: &mut Ui, group: &'a palettes::Collection) -> bool {
        let active = group.palettes.iter().any(|(_, p)| self.current == Some(p));
        if !heading_row(ui, group.name, group.palettes.len(), active) {
            return false;
        }
        let entries = group
            .palettes
            .iter()
            .map(|(name, inks)| (*name, inks.as_slice()));
        self.tiles(ui, entries, |_, _| false);
        true
    }

    fn tiles(
        &mut self,
        ui: &mut Ui,
        mut entries: impl ExactSizeIterator<Item = (&'a str, &'a [Swatch])> + Clone,
        mut remove_requested: impl FnMut(&egui::Response, &str) -> bool,
    ) {
        if entries.len() == 0 {
            return;
        }
        let columns = if entries.clone().any(|(_, p)| p.len() > 10) {
            1
        } else {
            grid_columns(ui)
        };
        tile_grid(ui, columns, |ui, width| {
            while entries.len() > 0 {
                let mut tiles = Vec::with_capacity(columns);
                ui.horizontal(|ui| {
                    for (name, inks) in entries.by_ref().take(columns) {
                        let r = self.tile(ui, name, inks, width);
                        tiles.push((r.id, Some(inks)));
                        if remove_requested(&r, name) {
                            self.remove = Some(name.to_owned());
                        }
                    }
                });
                self.rows.push(tiles);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_export_requires_ready_indexed_inks_and_keeps_print_order() {
        let cc = eframe::CreationContext::_new_kittest(egui::Context::default());
        let mut app = App::new(&cc, vec![]);
        let mut palette = [14, 72, 124, 230, 251].map(|v| Swatch::new([v; 3]));
        palette[0].print = [20, 32, 90];
        palette[1].off = true;
        palette[2].merged = Some(3);
        palette[4].print = palette[0].print;
        let expected = [[20, 32, 90], [230; 3], [20, 32, 90]];
        app.store.active.params.mode = Mode::Tonal;
        app.store.active.params.palette = Some(palette.to_vec());
        assert!(app.palette_export_colours().is_err());
        app.store.active.params.mode = Mode::Indexed;
        app.preview.begin(false, None, false);
        assert_eq!(app.palette_export_colours().unwrap(), expected);

        app.extracted = app.store.active.params.palette.take();
        assert!(app.palette_export_colours().is_err());
        app.preview.invalidate();
        assert_eq!(app.palette_export_colours().unwrap(), expected);
        for ink in app.extracted.as_mut().unwrap() {
            ink.off = true;
        }
        assert!(app.palette_export_colours().is_err());
    }

    #[test]
    fn import_applies_a_custom_palette_and_leaves_it_intact_on_failure() {
        let cc = eframe::CreationContext::_new_kittest(egui::Context::default());
        let mut app = App::new(&cc, vec![]);
        app.store.active.params.mode = Mode::Tonal;
        let path = std::env::temp_dir().join(format!("hg-browser-{}.ase", std::process::id()));
        let colours = [[4, 8, 24], [245, 128, 80], [250; 3]];
        inks::save(&path, &colours).unwrap();
        app.import_palette_file(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(app.store.active.params.mode, Mode::Indexed);
        assert_eq!(app.palette_export_colours().unwrap(), colours);

        let before = app.store.active.params.clone();
        app.import_palette_file(&path);
        assert!(app.status.contains("Could not import palette"));
        assert_eq!(app.store.active.params, before);
    }
}
