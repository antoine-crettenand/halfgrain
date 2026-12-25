use super::*;
use eframe::App as _;
use egui::Event;

mod canvas;
mod colour;
mod documents;
mod effects;
mod panels;
mod patterns;
mod preferences;
mod spacing;
mod timeline;

struct Desk {
    ctx: egui::Context,
    app: App,
    frame: eframe::Frame,
    image_rect: Option<Rect>,
}

impl Desk {
    fn new() -> Self {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let app = App::new(&cc, vec![]);
        let frame = eframe::Frame::_new_kittest();
        let mut desk = Self {
            ctx,
            app,
            frame,
            image_rect: None,
        };
        desk.settle();
        desk
    }
    fn draw(&mut self, events: Vec<Event>) -> Vec<(String, Rect)> {
        self.draw_at(events, vec2(1380., 880.))
    }
    fn frame_at(&mut self, events: Vec<Event>, size: Vec2) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let mut out = self
            .ctx
            .run_ui(input, |ui| self.app.ui(ui, &mut self.frame));
        out.textures_delta.clear();
        self.image_rect = self.app.preview.as_ref().and_then(|(texture, _)| {
            out.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == texture.id() => {
                    Some(mesh.calc_bounds())
                }
                _ => None,
            })
        });
        out
    }
    fn draw_at(&mut self, events: Vec<Event>, size: Vec2) -> Vec<(String, Rect)> {
        self.frame_at(events, size)
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => {
                    Some((t.galley.text().to_owned(), t.visual_bounding_rect()))
                }
                _ => None,
            })
            .collect()
    }
    fn settle(&mut self) {
        let start = std::time::Instant::now();
        loop {
            self.draw(vec![]);
            if self.app.preview.is_some() && !self.app.rendering {
                break;
            }
            assert!(start.elapsed().as_secs() < 20, "{}", self.app.status);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    fn effect_toolbar(&mut self, eye: bool) {
        let labels = self.draw(vec![]);
        let header = labels
            .iter()
            .find(|(s, r)| s == "Effects" && r.left() > 1000.)
            .unwrap()
            .1;
        let plus = labels
            .iter()
            .find(|(s, r)| {
                s == "+"
                    && (r.center().y - header.center().y).abs() < 4.
                    && r.left() > header.right()
            })
            .unwrap()
            .1;
        let at = if eye {
            plus.center() - vec2(30., 0.)
        } else {
            plus.center()
        };
        self.press(at, true);
        self.press(at, false);
        self.draw(vec![]);
    }

    fn remove_effect(&mut self, name: &str) {
        let row = self
            .draw(vec![])
            .into_iter()
            .find(|(s, r)| s == name && r.left() > 1000.)
            .unwrap()
            .1;
        let at = pos2(self.ctx.content_rect().right() - 30., row.center().y);
        self.press(at, true);
        self.press(at, false);
        self.draw(vec![]);
    }

    fn click_ink(&mut self, index: usize) {
        let label = if self.app.store.active.params.palette.is_some() {
            "Palette"
        } else {
            "Colours"
        };
        let at = self
            .draw(vec![])
            .into_iter()
            .find(|(s, r)| s == label && r.left() > 1000.)
            .unwrap()
            .1
            .left_center()
            + vec2(14. + 33. * index as f32, 30.);
        self.press(at, true);
        self.press(at, false);
        self.draw(vec![]);
    }
    // Older projects could suspend a live split by switching straight to Overprint.
    fn load_suspended_split(&mut self) {
        let mut params = self.app.store.active.params.clone();
        assert!(params.split_enabled());
        params.set_colour_mode(Mode::Overprint);
        self.app.apply(params);
        self.app.sync_pattern_locks();
        self.app.refresh();
        self.settle();
    }

    fn open_controls(&mut self, label: &str) {
        let pos = self
            .draw(vec![])
            .into_iter()
            .find(|(t, r)| t == label && r.left() > 1000.)
            .unwrap()
            .1
            .center();
        self.press(pos, true);
        self.press(pos, false);
        self.draw(vec![]);
    }
    fn row(&mut self, label: &str) -> (Pos2, Pos2) {
        let texts = self.draw(vec![]);
        let at = texts.iter().find(|t| t.0 == label).unwrap().1;
        let value = texts
            .iter()
            .filter(|t| t.1.left() > at.right() && (t.1.center().y - at.center().y).abs() < 4.)
            .max_by(|a, b| a.1.left().total_cmp(&b.1.left()))
            .unwrap()
            .1;
        (pos2(value.left() - 70., at.center().y), value.center())
    }
    fn press(&mut self, pos: Pos2, pressed: bool) {
        self.draw(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    fn type_into(&mut self, pos: Pos2, text: &str) {
        self.press(pos, true);
        self.press(pos, false);
        self.draw(vec![]);
        for c in text.chars() {
            self.draw(vec![Event::Text(c.to_string())]);
        }
    }
    fn key(&mut self, key: Key) {
        self.draw(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        self.draw(vec![]);
    }

    fn left_text(&mut self, label: &str) -> Pos2 {
        self.draw(vec![])
            .into_iter()
            .find(|(name, r)| name == label && r.left() < 245.)
            .unwrap_or_else(|| panic!("Missing {label} in browser"))
            .1
            .center()
    }
    fn click_left(&mut self, label: &str) {
        let at = self.left_text(label);
        self.press(at, true);
        self.press(at, false);
        self.draw(vec![]);
    }
    fn type_in_library(&mut self, hint: &str, query: &str) {
        self.click_left(hint);
        self.draw(vec![Event::Text(query.into())]);
        self.draw(vec![]);
    }
}
