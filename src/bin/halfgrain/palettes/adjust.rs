use super::*;
use transform::{Harmony, Settings};

mod transform;

const HARMONIES: [(Harmony, &str); 6] = [
    (Harmony::Original, "Original"),
    (Harmony::Analogous, "Analogous"),
    (Harmony::Complementary, "Complementary"),
    (Harmony::SplitComplementary, "Split complementary"),
    (Harmony::Triadic, "Triadic"),
    (Harmony::Monochromatic, "Monochromatic"),
];

pub(crate) struct Adjustment {
    original: Vec<Swatch>,
    adjusted: Vec<Swatch>,
    protected: Vec<bool>,
    settings: Settings,
    automatic: bool,
    before: Option<BeforeAdjustment>,
}

struct BeforeAdjustment {
    view: Preview,
    frame: Option<crate::preview::Frame>,
}

#[derive(PartialEq)]
enum Action {
    Preview,
    Cancel,
    Apply,
}

impl Palettes {
    pub(crate) fn draft(&self) -> Option<&Adjustment> {
        self.adjustment.as_ref().filter(|edit| edit.modified())
    }
}

impl Adjustment {
    fn new(inks: &[Swatch], params: &Params) -> Option<Self> {
        let protected = ink_group_locks(inks, &params.locked);
        if !inks
            .iter()
            .enumerate()
            .any(|(i, ink)| ink.active() && !protected[i])
        {
            return None;
        }
        Some(Self {
            original: inks.to_vec(),
            adjusted: inks.to_vec(),
            protected,
            settings: Settings::default(),
            before: None,
            automatic: params.palette.is_none(),
        })
    }

    fn update(&mut self) {
        let colours: Vec<_> = self
            .original
            .iter()
            .zip(&self.protected)
            .filter(|(ink, _)| ink.active())
            .map(|(ink, &locked)| (ink.print, locked))
            .collect();
        self.adjusted.clone_from(&self.original);
        for (ink, colour) in self
            .adjusted
            .iter_mut()
            .filter(|ink| ink.active())
            .zip(self.settings.apply(&colours))
        {
            ink.print = colour;
        }
        for (i, ink) in self.original.iter().enumerate() {
            if !ink.off
                && let Some(target) = ink.merged
                && self.original[target].print != self.adjusted[target].print
            {
                self.adjusted[i].print = self.adjusted[target].print;
            }
        }
    }

    fn modified(&self) -> bool {
        self.adjusted != self.original
    }

    pub(crate) fn inks(&self) -> &[Swatch] {
        &self.adjusted
    }

    pub(crate) fn set_inks(&self, params: &mut Params) {
        params.palette = Some(self.adjusted.clone());
        if self.automatic {
            params.ink_edits.clear();
            params.disabled_inks.clear();
        }
    }

    fn strip(&self, ui: &mut Ui, label: &str, inks: &[Swatch]) {
        ui.horizontal(|ui| {
            widgets::row_label(ui, label, 66.);
            let count = inks.iter().filter(|ink| ink.merged.is_none()).count();
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::hover());
            let edge = |n: usize| rect.left() + rect.width() * n as f32 / count as f32;
            for (slot, (i, ink)) in inks
                .iter()
                .enumerate()
                .filter(|(_, s)| s.merged.is_none())
                .enumerate()
            {
                let area = Rect::from_x_y_ranges(edge(slot)..=edge(slot + 1), rect.y_range());
                let [r, g, b] = ink.print;
                let pen = ui.painter();
                pen.rect_filled(area, design::ARTWORK, Color32::from_rgb(r, g, b));
                let state = if ink.off {
                    pen.rect_filled(
                        area,
                        design::ARTWORK,
                        ui.visuals().window_fill.gamma_multiply(0.65),
                    );
                    pen.line_segment(
                        [area.left_bottom(), area.right_top()],
                        Stroke::new(1., ui.visuals().weak_text_color()),
                    );
                    " · Disabled"
                } else if self.protected[i] {
                    if area.width() >= 14. {
                        padlock(pen, area, ink.print);
                    } else {
                        pen.circle_filled(
                            area.center_bottom() - vec2(0., 4.),
                            1.5,
                            design::ink_on(ink.print),
                        );
                    }
                    " · Locked"
                } else {
                    ""
                };
                if response.hover_pos().is_some_and(|p| area.contains(p)) {
                    response
                        .clone()
                        .on_hover_text(format!("#{}{state}", hex(ink.print)));
                }
            }
        });
    }

    fn controls(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        inspector::parameter_frame(ui).show(ui, |ui| {
            let name = HARMONIES.iter().find(|(h, _)| *h == s.harmony).unwrap().1;
            inspector::menu(ui, "Harmony", name, |ui| {
                for (value, label) in HARMONIES {
                    let choice = ui.selectable_value(&mut s.harmony, value, label);
                    if value == Harmony::Original
                        && choice
                            .on_hover_text(
                                "Restore the starting colours and reset all adjustments.",
                            )
                            .clicked()
                    {
                        *s = Settings::default();
                    }
                }
            })
            .on_hover_text(
                "Build a harmony around locked colours, or the strongest group of hues if none are locked.",
            );
            ui.add_enabled_ui(s.harmony != Harmony::Original, |ui| {
                widgets::slider_with_help(
                    ui,
                    ("Amount", "%"),
                    Some("Blend the harmony with the original hues."),
                    &mut s.amount,
                    0.0..=100.,
                    1.,
                    100.,
                );
            })
            .response
            .on_disabled_hover_text("Choose a harmony to adjust its strength.");
        });
        inspector::parameter_frame(ui).show(ui, |ui| {
            widgets::slider_with_help(
                ui,
                ("Hue rotation", "°"),
                Some("Rotate the ink hues together."),
                &mut s.hue,
                -180.0..=180.,
                1.,
                0.,
            );
            for (name, value, help) in [
                (
                    "Saturation",
                    &mut s.saturation,
                    "Change ink intensity. At −100 the inks turn grey.",
                ),
                (
                    "Temperature",
                    &mut s.temperature,
                    "Shift coloured inks towards cool blues or warm amber.",
                ),
                (
                    "Contrast",
                    &mut s.contrast,
                    "Change the lightness difference between dark and light inks.",
                ),
            ] {
                widgets::slider_with_help(
                    ui,
                    (name, "%"),
                    Some(help),
                    value,
                    -100.0..=100.,
                    1.,
                    0.,
                );
            }
        });
    }

    fn show(&mut self, ctx: &egui::Context, inspector_width: f32) -> Action {
        // Leave the canvas at its true brightness, with the controls over the inspector.
        let inset = design::GAP;
        let width = (inspector_width
            - 2. * (inset + f32::from(design::DIALOG_PADDING) + design::BORDER))
            .clamp(258., 302.);
        let mut dialog = export::dialog(ctx, "adjust palette").backdrop_color(Color32::TRANSPARENT);
        dialog.area = dialog
            .area
            .anchor(egui::Align2::RIGHT_CENTER, vec2(-inset, 0.));
        let mut action = Action::Preview;
        let modal = dialog.show(ctx, |ui| {
            let count = self.original.iter().filter(|s| s.active()).count();
            let detail = if count == 1 {
                "1 ink".to_owned()
            } else {
                format!("{count} inks")
            };
            export::header_with_width(ui, "Adjust palette", &detail, width);
            ui.spacing_mut().item_spacing.y = design::GAP;
            self.strip(ui, "Original", &self.original);
            self.strip(ui, "Adjusted", &self.adjusted);
            ui.add_space(design::SEGMENT_GAP);
            self.controls(ui);
            if self.automatic {
                ui.weak("Apply keeps these inks as a custom palette.");
            }
            ui.separator();
            design::action_row(ui, |ui| {
                if ui
                    .add_enabled(
                        self.settings != Settings::default(),
                        egui::Button::new("Reset").frame_when_inactive(false),
                    )
                    .clicked()
                {
                    self.settings = Settings::default();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let apply = widgets::primary_button(ui, "Apply")
                        .min_size(vec2(84., design::ACTION_HEIGHT));
                    if ui.add_enabled(self.modified(), apply).clicked() {
                        action = Action::Apply;
                    }
                    if ui
                        .add_sized(
                            [72., design::ACTION_HEIGHT],
                            egui::Button::new("Cancel").frame_when_inactive(false),
                        )
                        .clicked()
                    {
                        action = Action::Cancel;
                    }
                });
            });
        });
        if modal.should_close() {
            Action::Cancel
        } else {
            action
        }
    }
}

impl App {
    pub(super) fn adjust_palette_entry(&mut self, ui: &mut Ui) {
        let inks = self.current_palette();
        let adjustment =
            inks.and_then(|palette| Adjustment::new(palette, &self.store.active.params));
        let response = ui
            .add_enabled(
                adjustment.is_some(),
                egui::Button::selectable(false, "Adjust palette…"),
            )
            .on_hover_text("Adjust the current palette while keeping locked and disabled inks.")
            .on_disabled_hover_text(if self.previewing_variations() {
                "Turn on Bypass animation to adjust the current palette."
            } else if inks.is_none() {
                "Wait for the current palette to finish extracting."
            } else {
                "Unlock or enable an ink to adjust the palette."
            });
        if response.clicked()
            && let Some(adjustment) = adjustment
        {
            // Discard any older pending extraction requested through From file.
            self.revision += 1;
            self.studio.player.playing = false;
            self.palettes.sampling = None;
            self.palettes.adjustment = Some(adjustment);
            ui.close();
        }
    }

    pub(crate) fn discard_palette_adjustment(&mut self) {
        if let Some(before) = self.palettes.adjustment.take().and_then(|edit| edit.before) {
            self.workspace.mode = before.view;
        }
    }

    fn begin_palette_preview(&mut self) -> BeforeAdjustment {
        // Keep the displayed frame. Rendering it again can lose temporal effects.
        let before = BeforeAdjustment {
            view: self.workspace.mode,
            frame: self.preview.capture(),
        };
        if self.workspace.mode != Preview::Split {
            self.workspace.mode = Preview::Dithered;
        }
        before
    }

    fn restore_palette_preview(&mut self, before: BeforeAdjustment) {
        self.workspace.mode = before.view;
        self.dragging = false;
        if !self
            .preview
            .restore(before.frame, before.view == Preview::Adjusted)
        {
            self.request_preview();
        }
    }

    pub(crate) fn adjust_palette_ui(&mut self, ctx: &egui::Context) {
        let Some(mut edit) = self.palettes.adjustment.take() else {
            return;
        };
        let before = edit.settings;
        let action = edit.show(ctx, self.workspace.fit_insets.y);
        let changed = before != edit.settings;
        if changed {
            edit.update();
            ctx.request_repaint();
        }
        if action == Action::Cancel || !edit.modified() {
            if let Some(before) = edit.before.take() {
                self.restore_palette_preview(before);
                ctx.request_repaint();
            }
        } else if action == Action::Apply {
            self.preview.invalidate();
            if self.animating_palette() {
                self.preview_palette(Some(edit.adjusted));
            } else {
                edit.set_inks(&mut self.store.active.params);
            }
            return;
        } else if changed {
            self.preview_palette_edit(ctx, edit);
            return;
        }
        if action == Action::Preview {
            self.palettes.adjustment = Some(edit);
        }
    }

    fn preview_palette_edit(&mut self, ctx: &egui::Context, mut edit: Adjustment) {
        edit.before
            .get_or_insert_with(|| self.begin_palette_preview());
        self.palettes.adjustment = Some(edit);
        self.dragging = ctx.input(|i| i.pointer.primary_down());
        self.request_preview();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complementary_assigns_the_opposite_hue_to_the_editable_ink() {
        use halfgrain::engine::oklch;
        let inks = [[240, 30, 18], [228, 129, 130]].map(Swatch::new);
        for locked in [0, 1] {
            let params = Params {
                locked: vec![inks[locked].source],
                ..Params::default()
            };
            let mut draft = Adjustment::new(&inks, &params).unwrap();
            draft.settings.harmony = Harmony::Complementary;
            draft.update();
            assert_eq!(draft.adjusted[locked], inks[locked]);
            let [a, b] = [0, 1].map(|i| oklch(draft.adjusted[i].print)[2]);
            assert!(
                ((a - b).abs() - 180.).abs() < 3.,
                "locked {locked}: {a} {b}"
            );
        }
    }

    #[test]
    fn locked_merged_ink_guides_the_harmony_without_counting_hidden_or_disabled_inks() {
        use halfgrain::engine::oklch;
        let mut inks =
            [[20, 200, 30], [240, 30, 18], [228, 129, 130], [0, 0, 255]].map(Swatch::new);
        merge(&mut inks, &[0], 2);
        inks[3].off = true;
        let params = Params {
            locked: vec![inks[0].source, inks[3].source],
            ..Params::default()
        };
        let mut draft = Adjustment::new(&inks, &params).unwrap();
        draft.settings.harmony = Harmony::Monochromatic;
        draft.update();
        assert_eq!(draft.adjusted[0], inks[0]);
        assert_eq!(draft.adjusted[2..], inks[2..]);
        let hue = |i: usize| oklch(draft.adjusted[i].print)[2];
        assert!((hue(1) - hue(2)).abs() < 2.);
    }

    #[test]
    fn merged_ink_locks_protect_the_whole_group_and_reset_restores_every_slot() {
        let mut inks = [[34, 96, 188], [219, 111, 58], [170, 53, 10]].map(Swatch::new);
        merge(&mut inks, &[2], 0);
        let mut params = Params {
            mode: Mode::Indexed,
            palette: Some(inks.to_vec()),
            locked: vec![inks[2].source],
            ink_pair: Some([0, 1]),
            ..Params::default()
        };
        let mut draft = Adjustment::new(&inks, &params).unwrap();
        draft.settings.hue = 83.;
        draft.update();
        assert_eq!(draft.adjusted[0], inks[0]);
        assert_eq!(draft.adjusted[2], inks[2]);
        assert_ne!(draft.adjusted[1], inks[1]);
        draft.set_inks(&mut params);
        assert_eq!(params.ink_pair, Some([0, 1]));
        draft.settings = Settings::default();
        draft.update();
        assert_eq!(draft.adjusted, inks);
        params.locked.push(inks[1].source);
        assert!(Adjustment::new(&inks, &params).is_none());
    }
}
