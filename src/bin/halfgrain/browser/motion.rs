use super::*;

impl Browser {
    fn update_motion_tiles(&mut self, ctx: &egui::Context) {
        let frame = (ctx.input(|i| i.time) * 12.) as u64;
        ctx.request_repaint_after(std::time::Duration::from_millis(83));
        if self.motion_frame == Some(frame) {
            return;
        }
        self.motion_frame = Some(frame);
        for (index, kind) in MotionKind::ALL.into_iter().enumerate() {
            let pixels = kind.preview(frame as f64 / 12.);
            let image = egui::ColorImage::from_gray([48, 48], &pixels);
            if let Some(texture) = self.motion_tiles.get_mut(index) {
                texture.set(image, TextureOptions::NEAREST);
            } else {
                self.motion_tiles.push(ctx.load_texture(
                    kind.label(),
                    image,
                    TextureOptions::NEAREST,
                ));
            }
        }
    }
}

impl App {
    pub(crate) fn motion_grid_focused(&self, ui: &Ui) -> bool {
        self.workspace.tab == Tab::Motion
            && !self.workspace.hide_left
            && self
                .browser
                .motion_focus
                .is_some_and(|id| ui.memory(|m| m.has_focus(id)))
    }

    pub(super) fn motion_browser(&mut self, ui: &mut Ui) {
        self.field_controls(ui);
        self.browser.update_motion_tiles(ui.ctx());
        let p = &self.store.active.params;
        let mut motion = p.temporal;
        let remaining = self.browser.motion_remaining && motion.inks.filtered(p.mode);
        let mut settings = motion.settings(remaining);
        let current = settings.kind;
        let mut choice = None;
        let mut focused = None;
        let rows: Vec<_> = MotionKind::ALL.chunks(2).collect();
        let reveal = std::mem::take(&mut self.browser.reveal_motion);
        let grid = widgets::panel_scroll()
            .id_salt("motion grid")
            .show(ui, |ui| {
                let gap = design::GRID_GAP;
                let side = ((ui.available_width() - gap) / 2.).floor();
                ui.add_space(design::GAP + design::EMPHASIS);
                let mut textures = self.browser.motion_tiles.iter();
                for row in &rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for &kind in *row {
                            let selected = current == kind;
                            let image = textures.next().map(TextureHandle::id);
                            let r = tile(ui, image, kind.label(), selected, side);
                            if selected && reveal {
                                r.scroll_to_me(Some(egui::Align::Center));
                            }
                            if r.clicked() {
                                choice = Some(kind);
                            }
                            if grid_focus(ui, &r) {
                                focused = Some(r.id);
                            }
                            r.on_hover_text(kind.hint())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                    });
                }
            });
        self.browser.motion_focus = focused;
        if let Some(key) = grid_arrow(ui, grid.inner_rect, focused.is_some()) {
            choice = navigate(&rows, current, key);
            self.browser.reveal_motion = true;
        }
        if let Some(kind) = choice {
            settings.kind = kind;
            motion.set_settings(remaining, settings);
            self.store.active.params.temporal = motion;
            reveal_group(ui, "motion");
        }
    }
}
