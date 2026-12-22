use super::*;
use crate::catalogue::{TILES, tile_for};

fn navigate(rows: &[&[Algorithm]], current: Algorithm, key: Key) -> Option<Algorithm> {
    let (row, col) = rows
        .iter()
        .enumerate()
        .find_map(|(i, row)| row.iter().position(|&a| a == current).map(|j| (i, j)))?;
    let prev = (row + rows.len() - 1) % rows.len();
    let next = (row + 1) % rows.len();
    match key {
        Key::ArrowLeft if col == 0 => rows[prev].last().copied(),
        Key::ArrowRight if col + 1 == rows[row].len() => rows[next].first().copied(),
        Key::ArrowLeft => Some(rows[row][col - 1]),
        Key::ArrowRight => Some(rows[row][col + 1]),
        Key::ArrowUp | Key::ArrowDown => {
            let row = &rows[if key == Key::ArrowUp { prev } else { next }];
            Some(row[col.min(row.len() - 1)])
        }
        _ => None,
    }
}

impl App {
    pub(super) fn pattern_browser(&mut self, ui: &mut Ui) {
        let Some(doc) = self.doc() else {
            ui.weak("Open an image to preview patterns.");
            return;
        };
        let (id, thumb) = (doc.id, doc.thumb.clone());
        let current = self.params.algorithm;
        let items: Vec<_> = TILES
            .iter()
            .map(|tile| tile.selected(current, doc.book.pattern_choices.get(&tile.key()).copied()))
            .collect();
        let reveal = std::mem::take(&mut self.browser.reveal_pattern);
        let mut choice = None;
        let mut focused = false;
        let mut visible = vec![];
        let mut rows = vec![];
        let list = widgets::panel_scroll()
            .id_salt("pattern grid")
            .show(ui, |ui| {
                let gap = 12.;
                let columns = if ui.available_width() >= 312. { 3 } else { 2 };
                let mut remaining = items.as_slice();
                for section in TILES.chunk_by(|a, b| a.section == b.section) {
                    let (items, tail) = remaining.split_at(section.len());
                    remaining = tail;
                    let name = section[0].section;
                    let selected = items.contains(&current);
                    if selected && reveal {
                        reveal_group(ui, name);
                    }
                    if !heading(ui, name, name, items.len(), true, selected) {
                        continue;
                    }
                    ui.add_space(2.);
                    let side = ((ui.available_width() + gap) / columns as f32 - gap).floor();
                    for row in items.chunks(columns) {
                        rows.push(row);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for &a in row {
                                let image = self.tiles.get(&(id, a)).map(|t| t.id());
                                let entry = tile_for(a);
                                let r = tile(ui, image, entry.title, current == a, side);
                                let r = if entry.members.len() > 1 {
                                    r.on_hover_ui(|ui| {
                                        ui.strong(a.label());
                                        ui.weak(format!(
                                            "{} · {} options in the inspector",
                                            entry.selector,
                                            entry.members.len()
                                        ));
                                    })
                                } else {
                                    r
                                };
                                if ui.is_rect_visible(r.rect) {
                                    visible.push(a);
                                }
                                if current == a && reveal {
                                    r.scroll_to_me(Some(egui::Align::Center));
                                }
                                if r.clicked() {
                                    choice = Some(a);
                                    r.request_focus();
                                }
                                if r.has_focus() {
                                    focused = true;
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
                                }
                                r.on_hover_cursor(egui::CursorIcon::PointingHand);
                            }
                        });
                    }
                }
            });
        self.request_tiles(id, thumb, visible);
        if (focused || ui.rect_contains_pointer(list.inner_rect))
            && !ui.ctx().text_edit_focused()
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.is_enabled()
        {
            for key in [
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::ArrowUp,
                Key::ArrowDown,
            ] {
                if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                    self.browser.reveal_pattern = true;
                    choice =
                        navigate(&rows, current, key).or_else(|| rows.first()?.first().copied());
                    break;
                }
            }
        }
        if let Some(a) = choice {
            self.select_pattern(a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Algorithm::*;

    #[test]
    fn arrow_navigation_respects_short_rows() {
        let rows: &[&[_]] = &[&[Ascii, MatrixRain], &[Braille], &[Teletext, Typewriter]];
        assert_eq!(navigate(rows, MatrixRain, Key::ArrowDown), Some(Braille));
        assert_eq!(navigate(rows, Ascii, Key::ArrowLeft), Some(Typewriter));
        assert_eq!(navigate(rows, Braille, Key::ArrowRight), Some(Teletext));
        assert_eq!(navigate(rows, MatrixRain, Key::ArrowUp), Some(Typewriter));
    }
}
