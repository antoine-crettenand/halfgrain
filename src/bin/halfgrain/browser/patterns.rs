use super::*;
use crate::catalogue::{TILES, hint, tile_for};

impl App {
    pub(super) fn pattern_browser(&mut self, ui: &mut Ui) {
        let Some(doc) = self.doc() else {
            ui.weak("Open an image to preview patterns.");
            return;
        };
        let (id, thumb) = (doc.id, doc.thumb.clone());
        let current = self.active_algorithm();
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
                let gap = design::GRID_GAP;
                let columns = if ui.available_width() >= 312. { 3 } else { 2 };
                let mut remaining = items.as_slice();
                let sections = TILES.chunk_by(|a, b| a.section == b.section);
                for (index, section) in sections.enumerate() {
                    let (items, tail) = remaining.split_at(section.len());
                    remaining = tail;
                    let name = section[0].section;
                    let selected = items.contains(&current);
                    if selected && reveal {
                        reveal_group(ui, name);
                    }
                    if index != 0 {
                        ui.separator();
                    }
                    if !heading_row(ui, name, items.len(), selected) {
                        continue;
                    }
                    ui.add_space(design::SEGMENT_GAP);
                    let side = ((ui.available_width() + gap) / columns as f32 - gap).floor();
                    for row in items.chunks(columns) {
                        rows.push(row);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for &a in row {
                                let image = self.tiles.get(&(id, a)).map(|t| t.id());
                                let entry = tile_for(a);
                                let r = tile(ui, image, entry.title, current == a, side);
                                let r = r.on_hover_ui(|ui| {
                                    ui.set_max_width(260.);
                                    ui.strong(a.label());
                                    ui.label(hint(a));
                                    if entry.members.len() > 1 {
                                        ui.weak(format!(
                                            "{} · {} options in the inspector",
                                            entry.selector,
                                            entry.members.len()
                                        ));
                                    }
                                });
                                if ui.is_rect_visible(r.rect) {
                                    visible.push(a);
                                }
                                if current == a && reveal {
                                    r.scroll_to_me(Some(egui::Align::Center));
                                }
                                if r.clicked() {
                                    choice = Some(a);
                                }
                                focused |= grid_focus(ui, &r);
                                r.on_hover_cursor(egui::CursorIcon::PointingHand);
                            }
                        });
                    }
                }
            });
        self.request_tiles(id, thumb, visible);
        if let Some(key) = grid_arrow(ui, list.inner_rect, focused) {
            self.browser.reveal_pattern = true;
            choice = navigate(&rows, current, key).or_else(|| rows.first()?.first().copied());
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
