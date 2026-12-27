use super::*;
use halfgrain::engine::{RenderedFrame, effects::ink_choices};
use halfgrain::params::Rgb;
use std::sync::{OnceLock, Weak};

mod actions;
mod grid;
mod presets;
use actions::{Action, Prompt};
use presets::PRESETS;

const COLUMNS: usize = 3;
const TILE_WIDTH: f32 = 184.;
const GRID_WIDTH: f32 =
    TILE_WIDTH * COLUMNS as f32 + design::GRID_GAP * (COLUMNS - 1) as f32 + design::EMPHASIS * 2.;

impl App {
    pub(crate) fn apply_look(&mut self, params: Params) {
        self.patterns.solo = None;
        self.studio.player.playing = false;
        if let Some((doc, _)) = self.store.editing() {
            doc.book.end_comparison(&mut self.workspace.mode);
        }
        let changed = self.apply(params);
        self.rebase_pattern_locks();
        if !changed
            && self.studio.player.previewing()
            && self.doc().is_some_and(|d| d.book.timeline.has_variations())
        {
            self.workspace
                .feedback
                .notify("Bypass animation to see the base look".into());
        }
    }

    fn style_files(&mut self, ui: &mut Ui, open: &mut bool) {
        ui.menu_button("JSON…", |ui| {
            if ui.button("Load JSON…").clicked()
                && let Some(f) = rfd::FileDialog::new()
                    .add_filter("Settings", &["json"])
                    .pick_file()
            {
                match files::load_params(&f) {
                    Ok(p) => {
                        self.apply_look(p);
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
            .filter(|s| s.active())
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
    fn tile(
        &self,
        ui: &mut Ui,
        name: &str,
        selected: bool,
        height: f32,
        params: &Params,
    ) -> egui::Response {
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
        if let Some(label) = crate::timeline::transitions::motion_label(params) {
            let pen = ui.painter();
            let text = pen.layout_no_wrap(
                label,
                egui::FontId::proportional(design::CAPTION),
                Color32::WHITE,
            );
            let pos = response.rect.left_bottom()
                - vec2(-7., widgets::TILE_LABEL_HEIGHT + text.size().y + 5.);
            let chip = Rect::from_min_size(pos, text.size()).expand2(vec2(4., 2.));
            pen.rect_filled(chip, design::CHIP, Color32::from_black_alpha(192));
            pen.galley(pos, text, Color32::WHITE);
        }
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

#[derive(Clone, Copy, Debug, PartialEq, Hash, Default)]
pub(super) enum Collection {
    #[default]
    Presets,
    Saved,
    Variations,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(super) enum Item {
    Preset(usize),
    Saved(String),
    Variation(u64),
}

impl Item {
    fn collection(&self) -> Collection {
        match self {
            Self::Preset(_) => Collection::Presets,
            Self::Saved(_) => Collection::Saved,
            Self::Variation(_) => Collection::Variations,
        }
    }
}

#[derive(Default)]
pub(super) struct Styles {
    collection: Collection,
    selected: Option<Item>,
    name: String,
    prompt: Option<Prompt>,
    focus_name: bool,
    reveal: bool,
    token: Arc<()>,
    source: Arc<OnceLock<Arc<Source>>>,
    previews: HashMap<Item, StylePreview>,
    document: Option<u64>,
}

impl Styles {
    pub(super) fn new(app: &App) -> Self {
        Self {
            collection: app
                .workspace
                .library_tab
                .unwrap_or(if app.saved_settings.is_empty() {
                    Collection::Presets
                } else {
                    Collection::Saved
                }),
            document: app.doc().map(|d| d.id),
            ..Default::default()
        }
    }

    pub(super) fn is_variations(&self) -> bool {
        self.collection == Collection::Variations
    }

    fn select(&mut self, item: Item, reveal: bool) {
        self.collection = item.collection();
        self.selected = Some(item);
        self.prompt = None;
        self.reveal = reveal;
    }

    pub(super) fn receive(
        &mut self,
        ctx: &egui::Context,
        token: Weak<()>,
        item: Item,
        image: egui::ColorImage,
        colours: Vec<Rgb>,
    ) {
        if token.ptr_eq(&Arc::downgrade(&self.token)) {
            self.previews.insert(
                item,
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

    fn variation_row(&mut self, app: &mut App, ui: &mut Ui, open: &mut bool) {
        ui.horizontal(|ui| {
            ui.set_height(design::CONTROL_HEIGHT);
            if let Some(doc) = app.doc()
                && timeline::capture(
                    ui,
                    &app.studio.player,
                    &doc.book.timeline,
                    &app.store.active.params,
                )
                && let Some(key) = app.capture_current()
            {
                self.select(Item::Variation(key), true);
            }
            if app.transition_button(ui) {
                *open = false;
            }
            if let Some((doc, _)) = app.store.editing()
                && doc.book.compare.is_some()
                && ui.button("End comparison").clicked()
            {
                doc.book.end_comparison(&mut app.workspace.mode);
            }
        });
    }

    fn footer(&mut self, app: &mut App, ui: &mut Ui, open: &mut bool) {
        if self.prompt.is_some() {
            self.prompt_row(app, ui, open);
            return;
        }
        if self.is_variations() {
            self.variation_row(app, ui, open);
        } else {
            self.save_row(app, ui);
        }
        ui.separator();
        design::action_row(ui, |ui| {
            if !self.is_variations() {
                app.style_files(ui, open);
            }
            if let Some(item) = &self.selected {
                let mut action = None;
                ui.menu_button("Actions", |ui| action = item.menu(ui));
                if let Some(action) = action {
                    self.run(app, action, open);
                }
            }
            if export::actions(
                ui,
                widgets::primary_button(ui, "Apply"),
                self.selected.is_some(),
                open,
            ) {
                self.run(app, Action::Apply, open);
            }
        });
    }

    pub(super) fn show(&mut self, app: &mut App, ctx: &egui::Context) -> bool {
        if self.document != app.doc().map(|d| d.id) {
            return false;
        }
        let mut open = true;
        let modal = export::dialog(ctx, "style library").show(ctx, |ui| {
            export::header_with_width(ui, "Library", app.doc().map_or("", |d| &d.name), GRID_WIDTH);
            if self.prompt.is_some()
                && !egui::Popup::is_any_open(ctx)
                && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
            {
                self.prompt = None;
            }
            let previous = self.collection;
            segments(
                ui,
                &mut self.collection,
                &[
                    (Collection::Presets, "Style presets"),
                    (Collection::Saved, "My styles"),
                    (Collection::Variations, "Project variations"),
                ],
            );
            if previous != self.collection {
                self.selected = None;
                self.prompt = None;
                self.reveal = false;
            }
            if let Some(action) = self.grid(app, ui) {
                self.run(app, action, &mut open);
            }
            self.footer(app, ui, &mut open);
        });
        app.workspace.library_tab = Some(self.collection);
        open && !modal.should_close()
    }
}
