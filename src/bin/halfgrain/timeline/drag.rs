use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Lane {
    Ruler,
    Macro(usize),
    Palette,
    Variations,
}

impl Lane {
    fn includes(self, row: Self) -> bool {
        self == Self::Ruler || self == row
    }

    fn occupied(self, t: &Timeline, from: usize, to: usize) -> bool {
        let collision = |row, source, target| self.includes(row) && source && target;
        collision(
            Self::Palette,
            t.palette.keys.contains_key(&from),
            t.palette.keys.contains_key(&to),
        ) || collision(
            Self::Variations,
            t.transitions.keys.contains_key(&from),
            t.transitions.keys.contains_key(&to),
        ) || t.macros.iter().enumerate().any(|(i, control)| {
            collision(
                Self::Macro(i),
                control.keys.contains_key(&from),
                control.keys.contains_key(&to),
            )
        })
    }

    fn relocate(self, t: &mut Timeline, from: usize, to: usize) {
        if self.includes(Self::Palette)
            && let Some(inks) = t.palette.keys.remove(&from)
        {
            t.palette.keys.insert(to, inks);
        }
        if self.includes(Self::Variations)
            && let Some(variation) = t.transitions.keys.remove(&from)
        {
            t.transitions.keys.insert(to, variation);
        }
        for (i, control) in t.macros.iter_mut().enumerate() {
            if self.includes(Self::Macro(i))
                && let Some(value) = control.keys.remove(&from)
            {
                control.keys.insert(to, value);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Anchor {
    from: usize,
    offset: f32,
}

pub(super) struct Strip {
    pub range: egui::emath::Rangef,
    pub last: usize,
    pub y: f32,
    pub lane: Lane,
}

impl Strip {
    pub(super) fn x(&self, frame: usize) -> f32 {
        egui::lerp(self.range, frame as f32 / self.last as f32)
    }

    fn frame(&self, x: f32) -> usize {
        egui::remap_clamp(x, self.range, 0.0..=self.last as f32).round() as usize
    }

    pub(super) fn hit(
        &self,
        r: &egui::Response,
        keys: impl Iterator<Item = usize>,
    ) -> Option<usize> {
        let started = r.drag_started_by(egui::PointerButton::Primary);
        let pointer = if started {
            r.ctx.input(|i| i.pointer.press_origin())
        } else {
            r.hover_pos()
        };
        let ruler = self.lane == Lane::Ruler;
        pointer
            .filter(|p| !ruler || (p.y - self.y).abs() <= 6.)
            .and_then(|p| {
                let distance = |&f: &usize| (self.x(f) - p.x).abs();
                keys.min_by(|a, b| distance(a).total_cmp(&distance(b)))
                    .filter(|f| distance(f) <= if ruler { 5. } else { 8. })
            })
    }

    fn label(&self, ui: &Ui, to: usize, blocked: bool) {
        ui.ctx().set_cursor_icon(if blocked {
            egui::CursorIcon::NotAllowed
        } else {
            egui::CursorIcon::Grabbing
        });
        let x = self.x(to);
        let right = x + 80. < self.range.max;
        let align = if right {
            egui::Align2::LEFT_CENTER
        } else {
            egui::Align2::RIGHT_CENTER
        };
        let text = if blocked {
            "Occupied".to_owned()
        } else {
            (to + 1).to_string()
        };
        let pos = pos2(x + if right { 10. } else { -10. }, self.y - 5.);
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            ui.scope_id().with("key drag label"),
        ));
        let galley = painter.layout_no_wrap(
            text,
            egui::FontId::monospace(design::SMALL),
            ui.visuals().strong_text_color(),
        );
        let rect = align.anchor_size(pos, galley.size());
        painter.rect_filled(rect.expand(2.), design::CHIP, ui.visuals().extreme_bg_color);
        painter.galley(rect.min, galley, ui.visuals().strong_text_color());
    }

    fn anchor(
        &self,
        r: &egui::Response,
        hit: Option<usize>,
        player: &mut Player,
    ) -> Option<Anchor> {
        let primary = egui::PointerButton::Primary;
        let id = r.id.with("key drag");
        if r.drag_started_by(primary) {
            let origin = r.ctx.input(|i| i.pointer.press_origin());
            r.ctx.data_mut(|d| {
                d.remove::<Anchor>(id);
                if let (Some(from), Some(pos)) = (hit, origin) {
                    d.insert_temp(
                        id,
                        Anchor {
                            from,
                            offset: self.x(from) - pos.x,
                        },
                    );
                    player.seek(from);
                }
            });
        }
        let released = r.drag_stopped_by(primary);
        if !released && !r.dragged_by(primary) {
            return None;
        }
        let cancel = r.ctx.input(|i| i.key_pressed(Key::Escape));
        r.ctx.data_mut(|d| {
            let anchor = d.get_temp::<Anchor>(id);
            if released || cancel {
                d.remove::<Anchor>(id);
            }
            anchor.filter(|_| !cancel)
        })
    }

    fn scrub(&self, r: &egui::Response, hit: Option<usize>, x: f32, player: &mut Player) {
        let ruler_down = self.lane == Lane::Ruler
            && r.is_pointer_button_down_on()
            && r.ctx.input(|i| i.pointer.primary_down());
        if r.clicked() || ruler_down {
            let target = hit
                .filter(|_| !r.dragged())
                .unwrap_or_else(|| self.frame(x));
            player.seek(target);
        }
    }

    pub(super) fn interact(
        &self,
        ui: &Ui,
        r: &egui::Response,
        hit: Option<usize>,
        player: &mut Player,
        timeline: &mut Cow<'_, Timeline>,
    ) -> Option<(usize, usize)> {
        if r.hovered() {
            if hit.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            } else if self.lane == Lane::Ruler {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
        }
        let anchor = self.anchor(r, hit, player);
        let x = r.interact_pointer_pos()?.x;
        let Some(Anchor { from, offset }) = anchor else {
            self.scrub(r, hit, x, player);
            return None;
        };
        let to = self.frame(x + offset);
        let blocked = from != to && self.lane.occupied(timeline, from, to);
        if !r.drag_stopped_by(egui::PointerButton::Primary) {
            self.label(ui, to, blocked);
        } else if !blocked && from != to {
            self.lane.relocate(timeline.to_mut(), from, to);
            player.seek(to);
        }
        (!blocked).then_some((from, to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use halfgrain::project::Variation;

    #[test]
    fn variation_keys_move_independently_or_with_the_ruler_and_never_overwrite() {
        let mut t = Timeline::default();
        for (frame, name) in [(0, "Coarse"), (5, "Fine")] {
            t.transitions.keys.insert(
                frame,
                Variation {
                    name: name.into(),
                    params: Params::default(),
                },
            );
        }
        t.palette.keys.insert(0, vec![Swatch::new([0; 3])]);
        assert!(Lane::Variations.occupied(&t, 0, 5));
        assert!(Lane::Ruler.occupied(&t, 0, 5));
        assert!(!Lane::Palette.occupied(&t, 0, 5));

        Lane::Ruler.relocate(&mut t, 0, 2);
        assert_eq!(t.transitions.keys[&2].name, "Coarse");
        assert!(t.palette.keys.contains_key(&2));
        Lane::Variations.relocate(&mut t, 2, 4);
        assert!(!t.transitions.keys.contains_key(&2));
        assert_eq!(t.transitions.keys[&4].name, "Coarse");
        assert_eq!(t.transitions.keys[&5].name, "Fine");
        assert!(t.palette.keys.contains_key(&2));
    }
}
