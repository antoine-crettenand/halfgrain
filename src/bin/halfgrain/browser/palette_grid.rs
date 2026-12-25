use super::*;
const SAVED: &str = "My palettes";
const TILE_HEIGHT: f32 = 65.;

fn paint_inks(
    pen: &egui::Painter,
    strip: Rect,
    inks: &[Swatch],
    r: &egui::Response,
) -> (usize, Option<[u8; 3]>) {
    let visible = || inks.iter().filter(|s| !s.off && s.merged.is_none());
    let count = visible().count();
    let mut hovered = None;
    for (i, ink) in visible().enumerate() {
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
    let mut job = egui::text::LayoutJob::simple_singleline(
        name.to_owned(),
        egui::FontId::proportional(design::SMALL),
        colour,
    );
    job.wrap.max_width = width - 20. - inset;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let title = pen.layout_job(job);
    pen.galley(
        pos2(rect.left() + inset, strip.bottom() + 4.),
        title,
        colour,
    );
    pen.text(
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
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, active, name));
    r.on_hover_ui(|ui| {
        ui.strong(name);
        if let Some(ink) = hovered {
            ui.monospace(format!("#{}", hex(ink)));
        }
    })
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn save_requested(ui: &mut Ui, input: &egui::Response, ready: bool, unique: bool) -> bool {
    let save = ui
        .add_enabled(ready && unique, egui::Button::new("Save"))
        .on_disabled_hover_text(if ready {
            "Enter a new palette name"
        } else {
            "Waiting for colours"
        });
    ready
        && unique
        && (save.clicked() || (input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))))
}

#[derive(Default)]
pub(super) struct ImagePalette {
    doc: Option<u64>,
    request: Option<u64>,
    pending: Option<Receiver<Vec<Swatch>>>,
    inks: Vec<Swatch>,
}

impl App {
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
                if tile.request == Some(self.request) {
                    tile.inks = inks;
                }
                tile.pending = None;
            } else {
                return;
            }
        }
        if tile.request == Some(self.request)
            || self.rendering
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
        self.browser.image_palette.request = Some(self.request);
        rayon::spawn(move || {
            let inks =
                halfgrain::engine::RenderContext::default().drag_palette(&source, &params, &params);
            if tx.send(inks).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    fn saved_header(&mut self, ui: &mut Ui, auto: bool) -> (bool, Option<String>) {
        let indexed = self.store.active.params.mode == Mode::Indexed;
        let library = &self.palettes.saved;
        let active = indexed
            && library
                .iter()
                .any(|(_, p)| Some(p) == self.store.active.params.palette.as_ref());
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
                    heading_row(ui, SAVED, SAVED, library.len(), true, active)
                })
                .inner
            })
            .inner;
        if !open || !indexed || ui.input(|i| i.key_pressed(Key::Escape)) {
            self.palettes.name = None;
        }
        let Some(draft) = &mut self.palettes.name else {
            return (open, None);
        };
        let mut saved = None;
        ui.horizontal(|ui| {
            let input = ui.add(
                egui::TextEdit::singleline(draft)
                    .hint_text("Palette name")
                    .desired_width(ui.available_width() - 64.),
            );
            if start {
                input.request_focus();
            }
            let name = draft.trim();
            let inks = self
                .store
                .active
                .params
                .palette
                .as_ref()
                .or(self.extracted.as_ref())
                .filter(|p| !p.is_empty() && !(auto && self.rendering));
            let unique = !name.is_empty() && !self.palettes.saved.contains_key(name);
            if save_requested(ui, &input, inks.is_some(), unique)
                && let Some(inks) = inks
            {
                self.palettes.saved.insert(name.to_owned(), inks.clone());
                saved = Some(name.to_owned());
            }
        });
        if saved.is_some() {
            self.palettes.name = None;
        }
        (open, saved)
    }

    pub(super) fn palette_browser(&mut self, ui: &mut Ui) {
        let auto = self.store.active.params.mode == Mode::Indexed
            && self.store.active.params.palette.is_none();
        self.update_image_palette(ui, auto);
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let image = palette_tile(
                ui,
                "Current image",
                &self.browser.image_palette.inks,
                ui.available_width(),
                auto,
                true,
            );
            ui.separator();
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                self.palette_collections(ui, auto, &image);
            });
        });
    }

    fn palette_collections(&mut self, ui: &mut Ui, auto: bool, image: &egui::Response) {
        let reveal = self.browser.reveal_palette.take();
        let bounds = ui.available_rect_before_wrap().union(image.rect);
        let list = widgets::panel_scroll()
            .id_salt("palette grid")
            .show(ui, |ui| {
                let (open, saved) = self.saved_header(ui, auto);
                let current = self
                    .store
                    .active
                    .params
                    .palette
                    .as_deref()
                    .filter(|_| self.store.active.params.mode == Mode::Indexed);
                let mut grid = PaletteGrid {
                    current,
                    reveal,
                    ..Default::default()
                };
                if open {
                    grid.saved(ui, &self.palettes.saved, saved.as_deref());
                }
                for group in palettes::collections() {
                    grid.collection(ui, group);
                }
                grid.register(ui, image, None);
                grid.rows.push(vec![(image.id, None)]);
                let next =
                    grid_arrow(ui, bounds, grid.focused.is_some()).and_then(|key| grid.next(key));
                if let Some((id, inks)) = next {
                    grid.choice = Some(inks);
                    self.browser.reveal_palette = Some(id);
                }
                (grid.remove, grid.choice.map(|p| p.map(<[_]>::to_vec)))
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

    fn collection(&mut self, ui: &mut Ui, group: &'a palettes::Collection) {
        let active = group.palettes.iter().any(|(_, p)| self.current == Some(p));
        if !heading(
            ui,
            group.name,
            group.name,
            group.palettes.len(),
            true,
            active,
        ) {
            return;
        }
        let entries = group
            .palettes
            .iter()
            .map(|(name, inks)| (*name, inks.as_slice()));
        self.tiles(ui, entries, |_, _| false);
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
        let gap = design::GRID_GAP;
        let columns = if entries.clone().any(|(_, p)| p.len() > 10) {
            1
        } else if ui.available_width() >= 312. {
            3
        } else {
            2
        };
        let width = ((ui.available_width() + gap) / columns as f32 - gap).floor();
        ui.add_space(design::SEGMENT_GAP);
        while entries.len() > 0 {
            let mut tiles = Vec::with_capacity(columns);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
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
    }
}
