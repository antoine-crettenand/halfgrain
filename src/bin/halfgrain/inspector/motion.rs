use super::*;
use halfgrain::engine::temporal::MotionSettings;
use halfgrain::params::Rgb;

const SIDE: f32 = 22.;
const ROWS: f32 = 3. * SIDE + 2. * design::BUTTON_GAP;

impl App {
    pub(super) fn motion_controls(&mut self, ui: &mut Ui) {
        let live = &self.store.active.params;
        let mode = live.mode;
        let mut t = live.temporal;
        if mode != Mode::Rgb {
            let timeline = self
                .doc()
                .map(|d| &d.book.timeline)
                .filter(|t| self.animating_palette() && !t.has_variations());
            let keyed = timeline.map(|_| self.frame_params());
            let morphing = timeline.is_some_and(|t| t.palette.keys.len() > 1);
            let p = keyed.as_ref().unwrap_or(live);
            let remaining = self.browser.motion_remaining && t.inks.filtered(mode);
            if let Some(side) = split(
                ui,
                &mut t,
                p,
                self.extracted.as_deref(),
                remaining,
                morphing,
            ) {
                self.browser.motion_remaining = side;
                self.browser.reveal_motion = true;
                self.workspace.tab = workspace::Tab::Motion;
                self.workspace.hide_left = false;
            } else if t.inks.filtered(mode) != live.temporal.inks.filtered(mode) {
                self.browser.motion_remaining = false;
                self.browser.reveal_motion = true;
            }
        }
        let remaining = self.browser.motion_remaining && t.inks.filtered(mode);
        let mut settings = t.settings(remaining);
        if settings.kind != MotionKind::Off {
            if mode != Mode::Rgb {
                ui.add_space(design::BUTTON_GAP);
            }
            ui.push_id(remaining, |ui| {
                parameter_group(ui, |ui| sliders(ui, &mut settings, remaining));
            });
            t.set_settings(remaining, settings);
        }
        self.store.active.params.temporal = t;
    }
}

fn split(
    ui: &mut Ui,
    t: &mut Temporal,
    p: &Params,
    extracted: Option<&[Swatch]>,
    remaining: bool,
    morphing: bool,
) -> Option<bool> {
    let mode = p.mode;
    let inks = p.motion_inks(extracted);
    let mut enabled = t.inks.filtered(mode);
    field(ui, "Split by", |ui| {
        ui.add_enabled_ui(enabled || !inks.is_empty(), |ui| {
            segments(ui, &mut enabled, &[(false, "Off"), (true, "Ink")]);
        });
    })
    .on_hover_text(if morphing {
        "Experimental with animated palettes. Dots can switch motion groups as the inks change, causing jumps or flicker."
    } else {
        "Give selected inks and the remaining inks separate motions."
    });
    if enabled != t.inks.filtered(mode) {
        t.inks
            .set_enabled(mode, enabled, inks.first().map_or(0, |&(slot, _)| slot));
    }
    if !enabled {
        return None;
    }
    let clicked = split_selector(ui, ["Selected", "Remaining"], remaining, |side| {
        let kind = t.settings(side).kind;
        (kind.label(), kind.hint())
    });
    let plates = matches!(mode, Mode::Cmyk | Mode::Overprint);
    let help = if !inks.iter().any(|&(i, _)| t.inks.selected(mode, i)) {
        "No selected ink is available. Click an ink to add it to Selected."
    } else if plates {
        "Checked plates use the Selected motion. Other plates use Remaining."
    } else {
        "Dots of the checked colours in the still print use the Selected motion. Other dots use Remaining."
    };
    ui.horizontal_top(|ui| {
        widgets::row_label(ui, "Inks", widgets::LABEL).on_hover_text(help);
        ui.spacing_mut().item_spacing = Vec2::splat(design::BUTTON_GAP);
        widgets::panel_scroll()
            .id_salt(("motion inks", mode as u8))
            .auto_shrink([false, true])
            .min_scrolled_height(ROWS)
            .max_height(ROWS)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    // Identical printed colours share a target. Plates stay independent.
                    for (i, &(slot, colour)) in inks.iter().enumerate() {
                        if !plates && inks[..i].iter().any(|&(_, c)| c == colour) {
                            continue;
                        }
                        let slots = inks[i..].iter().filter_map(|&(s, c)| {
                            (s == slot || (!plates && c == colour)).then_some(s)
                        });
                        let selected = slots.clone().any(|s| t.inks.selected(mode, s));
                        let shared = slots.clone().nth(1).is_some();
                        let last = selected
                            && !inks.iter().any(|&(s, c)| {
                                s != slot && (plates || c != colour) && t.inks.selected(mode, s)
                            });
                        let r = swatch(ui, p, slot, colour, selected, shared);
                        if last {
                            r.on_hover_text(
                                "Select another ink first to move this one to Remaining.",
                            );
                        } else if r.clicked() {
                            for s in slots {
                                if t.inks.selected(mode, s) == selected {
                                    t.inks.toggle(mode, s);
                                }
                            }
                        }
                    }
                });
            });
    });
    clicked
}

fn swatch(
    ui: &mut Ui,
    p: &Params,
    slot: usize,
    colour: Rgb,
    selected: bool,
    shared: bool,
) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(SIDE), Sense::click());
    let label = || {
        let name = match (p.mode, slot) {
            _ if shared => "Matching inks".into(),
            (Mode::Cmyk, i) => ["Cyan", "Magenta", "Yellow", "Black"][i].to_owned(),
            (Mode::Tonal, 0) if p.inks == 1 => "Ink".into(),
            (Mode::Tonal, 0..=3) => ["Highlights", "Midtones", "Shadows", "Paper"][slot].into(),
            (Mode::Tonal, 4..=5) => format!("{} ink", p.split.labels()[slot - 4]),
            _ => format!("Ink {}", slot + 1),
        };
        format!("{name} · #{}", hex(colour).to_uppercase())
    };
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, r.enabled(), selected, label())
    });
    if r.gained_focus() {
        r.scroll_to_me(None);
    }
    let border = if selected || r.has_focus() {
        design::accent(ui.visuals())
    } else if r.hovered() {
        Stroke::new(design::BORDER, ui.visuals().weak_text_color())
    } else {
        ui.visuals().window_stroke
    };
    let [red, green, blue] = colour;
    ui.painter().rect(
        rect.shrink(2.),
        design::CHIP,
        Color32::from_rgb(red, green, blue),
        border,
        StrokeKind::Outside,
    );
    if selected {
        let at = rect.center();
        ui.painter().add(egui::Shape::line(
            vec![at + vec2(-4., 0.), at + vec2(-1., 3.), at + vec2(4., -3.)],
            Stroke::new(1.6, design::ink_on(colour)),
        ));
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_ui(|ui| {
            ui.label(label());
        })
}

fn sliders(ui: &mut Ui, t: &mut MotionSettings, remaining: bool) {
    let d = MotionSettings::default();
    if t.kind == MotionKind::Current {
        ui.weak("Reverse with Motion → Field")
            .on_hover_text("Draw or import a field. Grain reverses where the field reaches 50%.");
    }
    let property = if remaining {
        Property::RemainingMotion
    } else {
        Property::Motion
    };
    animation::parameter(ui, property, &mut t.amount, |ui, value| {
        widgets::slider_with_help(ui, ("Strength", "%"), None, value, 0.0..=100., 1., d.amount);
    });
    widgets::slider_with_help(
        ui,
        ("Speed", "/s"),
        Some("Cycles per second. Negative runs backwards."),
        &mut t.speed,
        -4.0..=4.,
        0.01,
        d.speed,
    );
    if t.kind == MotionKind::Pulse || !disclosure(ui, "motion advanced", "Advanced", "", None) {
        return;
    }
    widgets::slider_with_help(
        ui,
        ("Scale", "%"),
        Some(if t.kind == MotionKind::Current {
            "Larger grains travel farther in each cycle."
        } else {
            "Size of the pattern relative to the picture."
        }),
        &mut t.scale,
        0.5..=100.,
        0.1,
        d.scale,
    );
    if t.kind.has_angle() {
        widgets::slider_with_help(
            ui,
            ("Angle", "°"),
            None,
            &mut t.angle,
            -180.0..=180.,
            1.,
            d.angle,
        );
    }
}
