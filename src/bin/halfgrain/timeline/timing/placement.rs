use super::mask::{Fit, Mask, Placement};
use super::*;
use std::sync::mpsc::{TryRecvError, channel};

pub(super) struct FieldImport {
    original: TimingMap,
    source: Receiver<files::Result<Mask>>,
}

impl Tools {
    pub(crate) fn import(&mut self, ctx: &egui::Context, field: &TimingMap, path: PathBuf) {
        let (tx, source) = channel();
        let ctx = ctx.clone();
        self.loading = Some(FieldImport {
            original: field.clone(),
            source,
        });
        self.editing = false;
        rayon::spawn(move || {
            let result = files::open(&path).map(|pic| Mask::new(&pic.view));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
}

impl App {
    pub(super) fn prepare_mask(&mut self) {
        let Some(doc) = self.store.current() else {
            return;
        };
        let field = &doc.book.timeline.timing;
        let tools = &mut self.studio.player.timing;
        if let Some(draft) = tools.draft.take_if(|d| d.original != *field) {
            draft.cancel(&mut self.workspace.mode);
            self.status = "Field changed. Kept your edit and cancelled mask placement.".into();
        }
        let Some(load) = tools.loading.take() else {
            return;
        };
        match load.source.try_recv() {
            Ok(Ok(mask)) => {
                if *field != load.original {
                    self.status = "Field changed during import. Kept your edit.".into();
                    return;
                }
                let (w, h) = doc.source.size();
                tools.draft = Some(Draft::new(
                    mask,
                    load.original,
                    w as f64 / h as f64,
                    self.workspace.mode,
                ));
                self.studio.player.playing = false;
                self.workspace.mode = Preview::Dithered;
            }
            Ok(Err(e)) => self.status = format!("Mask import failed: {e}"),
            Err(TryRecvError::Disconnected) => self.status = "Mask import interrupted".into(),
            Err(TryRecvError::Empty) => tools.loading = Some(load),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Settings {
    placement: Placement,
    outline: bool,
    threshold: f64,
    width: f64,
    softness: f64,
}

pub(super) struct Draft {
    source: Mask,
    original: TimingMap,
    aspect: f64,
    settings: Settings,
    preview: TimingMap,
    mask_only: bool,
    previous_mode: Preview,
}

impl Draft {
    fn new(source: Mask, original: TimingMap, aspect: f64, previous_mode: Preview) -> Self {
        let mut draft = Self {
            source,
            original,
            aspect,
            settings: Settings {
                placement: Placement::default(),
                outline: false,
                threshold: 50.,
                width: 3.,
                softness: 50.,
            },
            preview: TimingMap::default(),
            mask_only: false,
            previous_mode,
        };
        draft.refresh();
        draft
    }

    pub(super) fn cancel(&self, mode: &mut Preview) {
        if *mode == Preview::Dithered {
            *mode = self.previous_mode;
        }
    }

    fn refresh(&mut self) {
        let s = self.settings;
        let pixels = if s.outline {
            let placement = Placement {
                contrast: 100.,
                strength: 100.,
                ..s.placement
            };
            let tones = self.source.pixels(self.aspect, placement);
            outline::stroke(&tones, self.aspect, s.threshold, s.width, s.softness)
        } else {
            self.source.pixels(self.aspect, s.placement)
        };
        self.preview.set_pixels(pixels);
    }

    pub(super) fn hint(&self) -> &'static str {
        if self.preview.is_empty() {
            "Empty mask"
        } else {
            "Drag to move"
        }
    }

    pub(super) fn canvas(
        &mut self,
        ui: &Ui,
        r: &egui::Response,
        area: Rect,
        texture: &mut Overlay,
    ) {
        if r.hover_pos().is_some_and(|p| area.contains(p)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
        }
        if r.dragged_by(egui::PointerButton::Primary)
            && r.drag_delta() != Vec2::ZERO
            && ui.input(|i| i.pointer.press_origin().is_some_and(|p| area.contains(p)))
        {
            let delta = r.drag_delta() / area.size() * 100.;
            let p = &mut self.settings.placement;
            p.x = (p.x + f64::from(delta.x)).clamp(-100., 100.);
            p.y = (p.y + f64::from(delta.y)).clamp(-100., 100.);
            self.refresh();
            ui.ctx().request_repaint();
        }
        let painter = ui.painter().with_clip_rect(r.rect.intersect(area));
        texture.show(ui, &painter, area, &self.preview, self.mask_only);
    }

    /// Only Apply copies the preview into the document's paintable field.
    pub(super) fn ui(&mut self, ui: &mut Ui, field: &mut TimingMap, mode: &mut Preview) -> bool {
        let close = ui
            .horizontal(|ui| {
                let w = (ui.available_width() - design::BUTTON_GAP) / 2.;
                ui.spacing_mut().item_spacing.x = design::BUTTON_GAP;
                let size = vec2(w, design::CONTROL_HEIGHT);
                if ui
                    .add_sized(size, egui::Button::new("Cancel"))
                    .on_hover_text("Discard mask (Esc)")
                    .clicked()
                {
                    self.cancel(mode);
                    return true;
                }
                let button = egui::Button::new("Apply mask")
                    .selected(true)
                    .min_size(size);
                if ui
                    .add_enabled(!self.preview.is_empty(), button)
                    .on_hover_text(
                        "Replace the field with this mask. Use Draw to edit it afterwards.",
                    )
                    .on_disabled_hover_text("No visible mask. Adjust the placement or try Invert.")
                    .clicked()
                {
                    field.set_pixels(self.preview.pixels().to_vec());
                    return true;
                }
                false
            })
            .inner;
        if !close {
            let before = self.settings;
            widgets::panel_scroll()
                .id_salt("mask placement")
                .min_scrolled_height(0.)
                .show(ui, |ui| self.controls(ui));
            if self.settings != before {
                self.refresh();
            }
        }
        close
    }

    fn controls(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        let p = &mut s.placement;
        ui.spacing_mut().button_padding.x = design::BUTTON_GAP;
        widgets::segments_with_help(
            ui,
            &mut s.outline,
            &[(false, "Image"), (true, "Outline")],
            Some(|outline| {
                if outline {
                    "Trace the edges of bright shapes as editable strokes."
                } else {
                    "Use image brightness as field strength. Transparent areas stay clear."
                }
            }),
        );
        widgets::segments_with_help(
            ui,
            &mut p.fit,
            &[
                (Fit::Contain, "Fit"),
                (Fit::Cover, "Fill"),
                (Fit::Stretch, "Stretch"),
            ],
            Some(|fit| match fit {
                Fit::Contain => "Keep the entire mask in view at 100% scale.",
                Fit::Cover => "Cover the picture and crop any excess.",
                Fit::Stretch => "Match the width and height of the picture independently.",
            }),
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = design::GRID_GAP;
            ui.checkbox(&mut p.invert, "Invert")
                .on_hover_text("Use dark areas instead of light ones. Transparency stays clear.");
            ui.checkbox(&mut self.mask_only, "Mask only")
                .on_hover_text("View the field in black and white instead of an amber overlay.");
        });
        control(
            ui,
            "X offset",
            &mut p.x,
            -100.0..=100.,
            0.,
            "%",
            "Horizontal shift as a share of the picture width.",
        );
        control(
            ui,
            "Y offset",
            &mut p.y,
            -100.0..=100.,
            0.,
            "%",
            "Vertical shift as a share of the picture height.",
        );
        control(
            ui,
            "Scale",
            &mut p.zoom,
            5.0..=400.,
            100.,
            "%",
            "Scale around the mask centre.",
        );
        control(
            ui,
            "Rotate",
            &mut p.rotation,
            -180.0..=180.,
            0.,
            "°",
            "Rotate around the mask centre.",
        );
        if s.outline {
            control(
                ui,
                "Threshold",
                &mut s.threshold,
                1.0..=100.,
                50.,
                "%",
                "Trace where brightness crosses this level.",
            );
            control(
                ui,
                "Width",
                &mut s.width,
                1.0..=20.,
                3.,
                "%",
                "Stroke width relative to the shorter side.",
            );
            control(
                ui,
                "Softness",
                &mut s.softness,
                0.0..=100.,
                50.,
                "%",
                "Feather the stroke edges.",
            );
        } else {
            control(
                ui,
                "Contrast",
                &mut p.contrast,
                0.0..=300.,
                100.,
                "%",
                "Increase separation between dark and light areas.",
            );
            control(
                ui,
                "Strength",
                &mut p.strength,
                0.0..=100.,
                100.,
                "%",
                "Reduce the influence of the entire mask.",
            );
        }
    }
}
