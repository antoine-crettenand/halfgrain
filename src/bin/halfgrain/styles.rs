use super::*;
use halfgrain::engine::{RenderedFrame, effects::ink_choices};
use halfgrain::params::Rgb;
use std::sync::{OnceLock, Weak};

mod presets;
use presets::PRESETS;

const COLUMNS: usize = 3;
const TILE_WIDTH: f32 = 184.;
const GRID_WIDTH: f32 =
    TILE_WIDTH * COLUMNS as f32 + design::GRID_GAP * (COLUMNS - 1) as f32 + design::EMPHASIS * 2.;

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

fn preview_source(source: &Source) -> Arc<Source> {
    let (w, h) = source.raster_size();
    let side = w.min(h);
    let square = image::RgbaImage::from_fn(side as u32, side as u32, |x, y| {
        image::Rgba(source.rgba8((w - side) / 2 + x as usize, (h - side) / 2 + y as usize))
    });
    let n = side.min((TILE_WIDTH * 2.) as usize);
    let crop = image::imageops::resize(
        &square,
        n as u32,
        n as u32,
        image::imageops::FilterType::Triangle,
    );
    Arc::new(Source::new(n, n, n, n, crop.as_raw()))
}

const MAX_CHIPS: usize = 8;
const CHIP_SIZE: f32 = 9.;
const CHIP_STEP: f32 = CHIP_SIZE + design::SEGMENT_GAP;

fn style_colours(p: &Params, frame: Option<&RenderedFrame>) -> Vec<Rgb> {
    match p.mode {
        Mode::Tonal => {
            let mut inks = ink_choices(p, None);
            if !p.knockout {
                inks.push(p.background);
            }
            inks
        }
        Mode::Overprint => p
            .overprint
            .inks
            .iter()
            .filter(|ink| ink.opacity > 0.)
            .map(|ink| ink.colour)
            .collect(),
        Mode::Indexed if p.two_colour() => {
            let palette = frame
                .and_then(|f| f.palette.as_deref())
                .or(p.palette.as_deref())
                .unwrap_or_default();
            let mut colours = Vec::new();
            let mut append = |pair| {
                if let Some(slots) = halfgrain::engine::indexed_pair(palette, pair) {
                    for slot in slots {
                        let colour = palette[slot].print;
                        if !colours.contains(&colour) {
                            colours.push(colour);
                        }
                    }
                }
            };
            if p.split_enabled() {
                append(p.split_ink_pair(false));
                append(p.split_ink_pair(true));
            } else {
                append(p.ink_pair);
            }
            colours
        }
        Mode::Indexed => frame
            .and_then(|f| f.palette.as_deref())
            .or(p.palette.as_deref())
            .unwrap_or_default()
            .iter()
            .filter(|s| !s.off && s.merged.is_none())
            .map(|s| s.print)
            .collect(),
        Mode::Cmyk | Mode::Rgb => {
            let mut inks = frame.map(|f| f.coverage.clone()).unwrap_or_default();
            if p.mode == Mode::Rgb && inks.len() > MAX_CHIPS {
                inks.sort_by(|a, b| b.share.total_cmp(&a.share));
                inks.truncate(MAX_CHIPS);
            }
            inks.into_iter().map(|c| c.ink).collect()
        }
    }
}

#[cfg(test)]
#[test]
fn split_style_chips_include_both_inks_and_shared_paper_once() {
    let mut p = Params {
        algorithm: Algorithm::Ascii,
        mode: Mode::Indexed,
        palette: Some(
            [8, 35, 120, 240]
                .map(|value| Swatch::new([value; 3]))
                .to_vec(),
        ),
        ..Params::default()
    };
    p.split.enabled = true;
    p.set_pattern_for(0, true, &patterns::defaults(Algorithm::Braille));
    p.split.colours[0].ink_pair = Some([0, 3]);
    p.split.colours[1].ink_pair = Some([2, 3]);
    assert_eq!(style_colours(&p, None), [[8; 3], [240; 3], [120; 3]]);
    p.set_colour_mode(Mode::Tonal);
    p.split.colours[0].ink = Some([10; 3]);
    p.split.colours[1].ink = Some([111; 3]);
    assert_eq!(style_colours(&p, None), [[10; 3], [111; 3], [255; 3]]);
    p.knockout = true;
    assert_eq!(style_colours(&p, None), [[10; 3], [111; 3]]);
}

fn ink_strip(ui: &Ui, rect: Rect, colours: &[Rgb]) {
    let count = colours.len().min(MAX_CHIPS);
    let stroke = Stroke::new(
        design::BORDER,
        ui.visuals().text_color().gamma_multiply(0.2),
    );
    for i in 0..count {
        let index = i * (colours.len() - 1) / (count - 1).max(1);
        let [r, g, b] = colours[index];
        let pos = rect.right_bottom() - vec2(CHIP_SIZE + CHIP_STEP * (count - 1 - i) as f32, 12.);
        let chip = Rect::from_min_size(pos, Vec2::splat(CHIP_SIZE));
        ui.painter().rect(
            chip,
            1.,
            Color32::from_rgb(r, g, b),
            stroke,
            StrokeKind::Inside,
        );
    }
}

#[derive(Default)]
struct StylePreview {
    texture: Option<TextureHandle>,
    colours: Vec<Rgb>,
}

impl StylePreview {
    fn tile(&self, ui: &mut Ui, name: &str, selected: bool, height: f32) -> egui::Response {
        let chip_width = self.colours.len().min(MAX_CHIPS) as f32 * CHIP_STEP;
        let response = widgets::image_tile(
            ui,
            self.texture.as_ref().map(TextureHandle::id),
            name,
            selected,
            vec2(TILE_WIDTH, height),
            chip_width + design::GAP,
        );
        ink_strip(ui, response.rect, &self.colours);
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    fn saved_hint(&self, ui: &mut Ui, name: &str, params: &Params) {
        ui.strong(name);
        let mode = Mode::ALL.iter().find(|(m, _)| *m == params.mode).unwrap().1;
        let pattern = params.algorithm.label();
        if self.colours.len() > MAX_CHIPS {
            ui.weak(format!(
                "{pattern} · {mode} · {} colours",
                self.colours.len()
            ));
        } else {
            ui.weak(format!("{pattern} · {mode}"));
        }
    }
}

#[derive(Default)]
pub(super) struct Styles {
    saved: bool,
    selected: Option<String>,
    name: String,
    removing: bool,
    reveal: bool,
    token: Arc<()>,
    source: Arc<OnceLock<Arc<Source>>>,
    previews: HashMap<String, StylePreview>,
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
        colours: Vec<Rgb>,
    ) {
        if token.ptr_eq(&Arc::downgrade(&self.token)) {
            self.previews.insert(
                name,
                StylePreview {
                    colours,
                    texture: Some(ctx.load_texture(
                        "style",
                        image,
                        TextureOptions {
                            magnification: egui::TextureFilter::Nearest,
                            ..TextureOptions::LINEAR
                        },
                    )),
                },
            );
        }
    }

    fn params(&self, app: &App, name: &str) -> Option<Params> {
        if self.saved {
            return app.saved_settings.get(name).cloned().map(Params::sanitised);
        }
        let mut params = PRESETS.iter().find(|p| p.name == name)?.params.clone();
        params.output = app.store.active.params.output;
        Some(params)
    }

    fn reset_grid(&mut self) {
        self.selected = None;
        self.reveal = false;
        self.removing = false;
        self.token = Arc::new(());
        self.previews.clear();
    }

    fn grid(&mut self, app: &App, ui: &mut Ui) {
        let entries: Vec<_> = if self.saved {
            app.saved_settings
                .iter()
                .map(|(name, params)| (name.as_str(), params, None))
                .collect()
        } else {
            PRESETS
                .iter()
                .map(|p| (p.name, &p.params, Some(p.hint)))
                .collect()
        };
        let placeholder = StylePreview::default();
        let mut jobs = Vec::new();
        let chrome =
            2. * (widgets::TILE_LABEL_HEIGHT + design::EMPHASIS) + design::BOX_PADDING as f32;
        let tile_height = ((ui.ctx().content_rect().height() - 216. - chrome) * 0.5)
            .floor()
            .clamp(64., TILE_WIDTH);
        let height = tile_height * 2. + chrome;
        widgets::panel_scroll()
            .id_salt(("styles", self.saved))
            .max_height(height)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(design::GRID_GAP, design::BOX_PADDING as f32);
                if entries.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(height * 0.4);
                        ui.strong("No saved styles");
                        ui.weak("Name the current settings below to reuse them.");
                    });
                }
                ui.add_space(design::EMPHASIS);
                for row in entries.chunks(COLUMNS) {
                    ui.horizontal(|ui| {
                        ui.add_space(design::EMPHASIS);
                        for &(name, params, hint) in row {
                            let selected = self.selected.as_deref() == Some(name);
                            let preview = self.previews.get(name).unwrap_or(&placeholder);
                            let response = preview.tile(ui, name, selected, tile_height);
                            let response = if let Some(hint) = hint {
                                response.on_hover_text(hint)
                            } else {
                                response.on_hover_ui(|ui| preview.saved_hint(ui, name, params))
                            };
                            if self.reveal && selected {
                                response.scroll_to_me(Some(egui::Align::Center));
                                self.reveal = false;
                            }
                            if response.clicked() {
                                self.selected = Some(name.to_owned());
                                self.removing = false;
                            }
                            if ui.is_rect_visible(response.rect)
                                && !self.previews.contains_key(name)
                            {
                                let mut p = params.clone().sanitised();
                                p.sync_pattern_colours();
                                p.output = Output::Source;
                                self.previews.insert(
                                    name.to_owned(),
                                    StylePreview {
                                        texture: None,
                                        colours: style_colours(&p, None),
                                    },
                                );
                                jobs.push((name.to_owned(), p));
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
                |token, name, image, p, frame| {
                    Event::StyleTile(token, name, image, style_colours(p, Some(frame)))
                },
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
            export::header_with_width(ui, "Styles", app.doc().map_or("", |d| &d.name), GRID_WIDTH);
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
