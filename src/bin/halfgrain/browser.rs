use super::*;
use widgets::section_gap;
use workspace::Tab;

mod motion;
mod palette_grid;
mod patterns;
use halfgrain::engine::temporal::MotionKind;

#[derive(Default)]
pub(super) struct Browser {
    pub(super) reveal_pattern: bool,
    motion_tiles: Vec<TextureHandle>,
    motion_frame: Option<u64>,
    pub(super) reveal_motion: bool,
    pub(super) motion_remaining: bool,
    motion_focus: Option<egui::Id>,
    image_palette: palette_grid::ImagePalette,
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

fn grid_columns(ui: &Ui) -> usize {
    if ui.available_width() >= 312. { 3 } else { 2 }
}

fn tile_grid<R>(ui: &mut Ui, columns: usize, contents: impl FnOnce(&mut Ui, f32) -> R) -> R {
    inspector::parameter_frame(ui)
        .inner_margin(design::BOX_PADDING - design::BORDER as i8)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let gap = f32::from(design::BOX_PADDING);
            ui.spacing_mut().item_spacing.x = gap;
            let width = ((ui.available_width() + gap) / columns as f32 - gap).floor();
            contents(ui, width)
        })
        .inner
}

fn heading_row(ui: &mut Ui, title: &str, count: usize, active: bool) -> bool {
    let id = egui::Id::unique(("fold", title));
    let mut open = ui.data_mut(|d| *d.get_persisted_mut_or(id, true));
    let (_, r) = ui.allocate_exact_size(
        vec2(ui.available_width(), design::CONTROL_HEIGHT),
        Sense::click(),
    );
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
        widgets::Heading::Browser(active && !open),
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
            let tabs = [
                (Tab::Patterns, "Patterns"),
                (Tab::Palettes, "Palettes"),
                (Tab::Motion, "Motion"),
            ];
            let tabs = if self.timeline_visible() {
                &tabs[..]
            } else {
                if self.doc().is_some() && self.workspace.tab == Tab::Motion {
                    self.workspace.tab = Tab::Patterns;
                }
                &tabs[..2]
            };
            let w = ui.available_width() / tabs.len() as f32;
            let (size, gap) = if w < 72. {
                (design::SMALL, 4.)
            } else {
                (design::BODY, 6.)
            };
            for &(tab, name) in tabs {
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
                let pen = ui.painter();
                let label =
                    pen.layout_no_wrap(name.into(), egui::FontId::proportional(size), colour);
                let center = rect.center() - vec2(0., 2.);
                let left = center.x - (14. + gap + label.size().x) / 2.;
                widgets::section_icon(pen, pos2(left + 7., center.y), name, colour);
                pen.galley(
                    pos2(left + 14. + gap, center.y - label.size().y / 2.),
                    label,
                    colour,
                );
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom(),
                    Stroke::new(
                        if active || r.has_focus() {
                            design::EMPHASIS
                        } else {
                            design::BORDER
                        },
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
        ui.add_space(design::SEGMENT_GAP);
        ui.push_id(self.workspace.tab, |ui| match self.workspace.tab {
            Tab::Patterns => self.pattern_browser(ui),
            Tab::Palettes => self.palette_browser(ui),
            Tab::Motion => self.motion_browser(ui),
        });
    }
}
