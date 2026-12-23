use super::*;
use workspace::Tab;

mod patterns;

#[derive(Default)]
pub(super) struct Browser {
    pub(super) reveal_pattern: bool,
    reveal_palette: Option<egui::Id>,
}

fn navigate<T: Copy + PartialEq>(rows: &[impl AsRef<[T]>], current: T, key: Key) -> Option<T> {
    let (row, col) = rows.iter().enumerate().find_map(|(i, row)| {
        row.as_ref()
            .iter()
            .position(|&a| a == current)
            .map(|j| (i, j))
    })?;
    let prev = (row + rows.len() - 1) % rows.len();
    let next = (row + 1) % rows.len();
    match key {
        Key::ArrowLeft if col == 0 => rows[prev].as_ref().last().copied(),
        Key::ArrowRight if col + 1 == rows[row].as_ref().len() => {
            rows[next].as_ref().first().copied()
        }
        Key::ArrowLeft => Some(rows[row].as_ref()[col - 1]),
        Key::ArrowRight => Some(rows[row].as_ref()[col + 1]),
        Key::ArrowUp | Key::ArrowDown => {
            let row = rows[if key == Key::ArrowUp { prev } else { next }].as_ref();
            Some(row[col.min(row.len() - 1)])
        }
        _ => None,
    }
}

fn grid_focus(ui: &Ui, r: &egui::Response) -> bool {
    if r.clicked() {
        r.request_focus();
    }
    if !r.has_focus() {
        return false;
    }
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            r.id,
            egui::EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            },
        )
    });
    true
}

fn grid_arrow(ui: &Ui, rect: Rect, focused: bool) -> Option<Key> {
    if !(focused || ui.rect_contains_pointer(rect))
        || ui.ctx().text_edit_focused()
        || egui::Popup::is_any_open(ui.ctx())
        || !ui.is_enabled()
    {
        return None;
    }
    [
        Key::ArrowLeft,
        Key::ArrowRight,
        Key::ArrowUp,
        Key::ArrowDown,
    ]
    .into_iter()
    .find(|&key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)))
}

pub(super) fn heading(
    ui: &mut Ui,
    key: &str,
    title: &str,
    count: usize,
    default: bool,
    active: bool,
) -> bool {
    let id = egui::Id::unique(("fold", key));
    let mut open = ui.data_mut(|d| *d.get_persisted_mut_or(id, default));
    ui.separator();
    let (_, r) = ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::click());
    if r.clicked() {
        open = !open;
        if open {
            r.scroll_to_me(Some(egui::Align::Min));
        }
        ui.data_mut(|d| d.insert_persisted(id, open));
    }
    widgets::paint_heading(
        ui,
        &r,
        title,
        &count.to_string(),
        open,
        active && !open,
        false,
    );
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, true, open, title));
    r.on_hover_cursor(egui::CursorIcon::PointingHand);
    open
}

fn reveal_group(ui: &Ui, name: &str) {
    ui.data_mut(|d| d.insert_persisted(egui::Id::unique(("fold", name)), true));
}

impl App {
    pub(super) fn sidebar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            let tabs = [(Tab::Patterns, "Patterns"), (Tab::Palettes, "Palettes")];
            let w = ui.available_width() / tabs.len() as f32;
            for (tab, name) in tabs {
                let (rect, r) = ui.allocate_exact_size(vec2(w, 28.), Sense::click());
                if r.clicked() {
                    self.workspace.tab = tab;
                }
                let active = self.workspace.tab == tab;
                let v = ui.visuals();
                let colour = if active || r.hovered() || r.has_focus() {
                    v.strong_text_color()
                } else {
                    v.weak_text_color()
                };
                ui.painter().text(
                    rect.center() - vec2(0., 2.),
                    egui::Align2::CENTER_CENTER,
                    name,
                    egui::FontId::proportional(13.),
                    colour,
                );
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom(),
                    Stroke::new(
                        if active { 2. } else { 1. },
                        if active || r.has_focus() {
                            v.selection.bg_fill
                        } else {
                            v.widgets.noninteractive.bg_stroke.color
                        },
                    ),
                );
                r.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::RadioButton, true, active, name)
                });
                r.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
        });
        ui.add_space(2.);
        ui.push_id(self.workspace.tab, |ui| match self.workspace.tab {
            Tab::Patterns => self.pattern_browser(ui),
            Tab::Palettes => self.palette_browser(ui),
        });
    }
}

const SAVED: &str = "Saved palettes";
const TILE_HEIGHT: f32 = 65.;

fn palette_tile(
    ui: &mut Ui,
    name: &str,
    inks: &[Swatch],
    width: f32,
    active: bool,
) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(width, TILE_HEIGHT), Sense::click());
    let strip = Rect::from_min_size(rect.min, vec2(width, 44.));
    let pen = ui.painter();
    let v = ui.visuals();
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
    let accent = v.selection.bg_fill;
    if active || r.hovered() || r.has_focus() {
        pen.rect_stroke(
            strip,
            0.,
            Stroke::new(
                if active { 2. } else { 1. },
                if active || r.has_focus() {
                    accent
                } else {
                    v.weak_text_color()
                },
            ),
            StrokeKind::Outside,
        );
    }
    let colour = if active { accent } else { v.text_color() };
    let mut job = egui::text::LayoutJob::simple_singleline(
        name.to_owned(),
        egui::FontId::proportional(11.5),
        colour,
    );
    job.wrap.max_width = width - 20.;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let title = pen.layout_job(job);
    pen.galley(pos2(rect.left(), strip.bottom() + 4.), title, colour);
    pen.text(
        pos2(rect.right(), strip.bottom() + 5.),
        egui::Align2::RIGHT_TOP,
        count.to_string(),
        egui::FontId::monospace(10.5),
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

impl App {
    fn save_palette_controls(&mut self, ui: &mut Ui, auto: bool) -> Option<String> {
        let mut saved = None;
        if self.params.mode == Mode::Indexed {
            ui.horizontal(|ui| {
                let input = ui.add(
                    egui::TextEdit::singleline(&mut self.palettes.name)
                        .hint_text("Palette name")
                        .desired_width(ui.available_width() - 64.),
                );
                let name = self.palettes.name.trim();
                let inks = self.params.palette.as_ref().or(self.extracted.as_ref());
                let ready = inks.is_some_and(|p| !p.is_empty()) && !(auto && self.rendering);
                let unique = !name.is_empty() && !self.palettes.saved.contains_key(name);
                let save = ui
                    .add_enabled(ready && unique, egui::Button::new("Save"))
                    .on_disabled_hover_text(if ready {
                        "Enter a new palette name"
                    } else {
                        "Waiting for colours"
                    });
                if ready
                    && unique
                    && (save.clicked()
                        || (input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))))
                    && let Some(inks) = inks
                {
                    self.palettes.saved.insert(name.to_owned(), inks.clone());
                    saved = Some(name.to_owned());
                    self.palettes.name.clear();
                }
            });
        }

        saved
    }
    fn palette_browser(&mut self, ui: &mut Ui) {
        let auto = self.params.mode == Mode::Indexed && self.params.palette.is_none();
        if ui
            .add_sized(
                [ui.available_width(), 24.],
                widgets::segment(ui, auto, "Extract from current image"),
            )
            .clicked()
        {
            self.choose_palette(None);
        }

        let saved = self.save_palette_controls(ui, auto);
        let library = &self.palettes.saved;
        let current = self
            .params
            .palette
            .as_deref()
            .filter(|_| self.params.mode == Mode::Indexed);
        let mut choice = None;
        let mut remove = None;
        let reveal = self.browser.reveal_palette.take();
        let mut rows = Vec::new();
        let mut focused = None;
        let list = widgets::panel_scroll()
            .id_salt("palette grid")
            .show(ui, |ui| {
                if saved.is_some() {
                    reveal_group(ui, SAVED);
                }
                let mut register = |ui: &Ui, r: &egui::Response| {
                    if reveal == Some(r.id) {
                        r.scroll_to_me(None);
                        r.request_focus();
                    }
                    if grid_focus(ui, r) {
                        focused = Some(r.id);
                    }
                };
                let selected = |inks: &[Swatch]| current == Some(inks);
                if !library.is_empty()
                    && heading(
                        ui,
                        SAVED,
                        SAVED,
                        library.len(),
                        true,
                        library.iter().any(|(_, p)| selected(p)),
                    )
                {
                    for (name, inks) in library.iter() {
                        ui.horizontal(|ui| {
                            let r = palette_tile(
                                ui,
                                name,
                                inks,
                                ui.available_width() - 30.,
                                selected(inks),
                            );
                            register(ui, &r);
                            rows.push(vec![(r.id, inks)]);
                            if saved.as_ref() == Some(name) {
                                r.scroll_to_me(Some(egui::Align::Center));
                            }
                            if r.clicked() {
                                choice = Some(inks.clone());
                            }
                            if ui
                                .add_sized([24., 22.], egui::Button::new("×").frame(false))
                                .on_hover_text("Remove saved palette")
                                .clicked()
                            {
                                remove = Some(name.clone());
                            }
                        });
                    }
                }
                let gap = 12.;
                for group in palettes::collections() {
                    let active = group.palettes.iter().any(|(_, p)| selected(p));
                    if !heading(
                        ui,
                        group.name,
                        group.name,
                        group.palettes.len(),
                        true,
                        active,
                    ) {
                        continue;
                    }
                    let columns = if group.palettes.iter().any(|(_, p)| p.len() > 10) {
                        1
                    } else if ui.available_width() >= 312. {
                        3
                    } else {
                        2
                    };
                    let width = ((ui.available_width() + gap) / columns as f32 - gap).floor();
                    ui.add_space(2.);
                    for row in group.palettes.chunks(columns) {
                        let mut tiles = Vec::with_capacity(row.len());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (name, inks) in row {
                                let r = palette_tile(ui, name, inks, width, selected(inks));
                                register(ui, &r);
                                tiles.push((r.id, inks));
                                if r.clicked() {
                                    choice = Some(inks.clone());
                                }
                            }
                        });
                        rows.push(tiles);
                    }
                }
            });
        if let Some(key) = grid_arrow(ui, list.inner_rect, focused.is_some()) {
            let mut tiles = rows.iter().flatten().copied();
            let start = tiles
                .clone()
                .find(|(id, _)| Some(*id) == focused)
                .or_else(|| tiles.find(|(_, inks)| current == Some(inks.as_slice())));
            if let Some((id, inks)) = start
                .and_then(|tile| navigate(&rows, tile, key))
                .or_else(|| rows.first()?.first().copied())
            {
                self.browser.reveal_palette = Some(id);
                choice = Some(inks.clone());
            }
        }
        if let Some(name) = remove {
            self.palettes.saved.remove(&name);
        } else if let Some(inks) = choice {
            self.choose_palette(Some(inks));
        }
    }
}
