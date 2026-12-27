use eframe::egui::{self, Color32 as C, FontId, Stroke, TextStyle, vec2};

pub(super) const CAPTION: f32 = 10.;
pub(super) const SMALL: f32 = 11.5;
pub(super) const BODY: f32 = 13.;
pub(super) const HEADING: f32 = 15.;

pub(super) const SEGMENT_GAP: f32 = 2.;
pub(super) const BUTTON_GAP: f32 = 4.;
pub(super) const GAP: f32 = 6.;
pub(super) const BOX_PADDING: i8 = 8;
pub(super) const PANEL_PADDING: i8 = 12;
pub(super) const DIALOG_PADDING: i8 = 16;
pub(super) const GRID_GAP: f32 = PANEL_PADDING as f32;
pub(super) const DIALOG_GAP: f32 = 10.;
pub(super) const CONTROL_HEIGHT: f32 = 26.;
pub(super) const ACTION_HEIGHT: f32 = 28.;
pub(super) const PANEL_BUTTON_WIDTH: f32 = 28.;

pub(super) const ARTWORK: u8 = 0;
pub(super) const CHIP: u8 = 3;
pub(super) const CONTROL: u8 = 4;
pub(super) const POPUP: u8 = 6;
pub(super) const DIALOG: u8 = 8;
pub(super) const BORDER: f32 = 1.;
pub(super) const EMPHASIS: f32 = 2.;

pub(super) fn rail(v: &egui::Visuals) -> C {
    C::from_gray(if v.dark_mode { 119 } else { 130 })
}

pub(super) fn selected_segment(v: &egui::Visuals) -> (C, Stroke) {
    let (fill, edge) = if v.dark_mode { (68, 148) } else { (255, 130) };
    (C::from_gray(fill), Stroke::new(BORDER, C::from_gray(edge)))
}

pub(super) fn accent(v: &egui::Visuals) -> Stroke {
    Stroke::new(EMPHASIS, v.selection.bg_fill)
}

fn thumbnail_border(v: &egui::Visuals, selected: bool, hovered: bool, focused: bool) -> Stroke {
    if selected || focused {
        accent(v)
    } else if hovered {
        Stroke::new(BORDER, v.weak_text_color())
    } else {
        Stroke::NONE
    }
}

pub(super) fn thumbnail(ui: &egui::Ui, r: &egui::Response, rect: egui::Rect, selected: bool) {
    let stroke = thumbnail_border(ui.visuals(), selected, r.hovered(), r.has_focus());
    if stroke != Stroke::NONE {
        ui.painter()
            .rect_stroke(rect, ARTWORK, stroke, egui::StrokeKind::Outside);
    }
}

pub(super) fn focus(ui: &egui::Ui, r: &egui::Response, rect: egui::Rect) {
    if r.has_focus() {
        ui.painter().rect_stroke(
            rect,
            CONTROL,
            accent(ui.visuals()),
            egui::StrokeKind::Inside,
        );
    }
}

pub(super) fn hover(ui: &egui::Ui, r: &egui::Response, rect: egui::Rect) {
    if r.hovered() || r.has_focus() {
        ui.painter()
            .rect_filled(rect, CONTROL, ui.visuals().faint_bg_color);
    }
    focus(ui, r, rect);
}

fn luminance(rgb: [u8; 3]) -> f32 {
    let [r, g, b] = rgb.map(egui::ecolor::linear_f32_from_gamma_u8);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub(super) fn ink_on(rgb: [u8; 3]) -> C {
    let l = luminance(rgb) + 0.05;
    if l / 0.05 >= 1.05 / l {
        C::BLACK
    } else {
        C::WHITE
    }
}

pub(super) fn action_row(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), ACTION_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().interact_size.y = ACTION_HEIGHT;
            contents(ui);
        },
    );
}

pub(super) fn install(ctx: &egui::Context) {
    #[cfg(target_os = "macos")]
    {
        let mut fonts = egui::FontDefinitions::default();
        for (name, family) in [
            ("SFNS", egui::FontFamily::Proportional),
            ("SFNSMono", egui::FontFamily::Monospace),
        ] {
            if let Ok(data) = std::fs::read(format!("/System/Library/Fonts/{name}.ttf")) {
                fonts
                    .font_data
                    .insert(name.into(), egui::FontData::from_owned(data).into());
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, name.into());
            }
        }
        ctx.set_fonts(fonts);
    }
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.style_mut_of(theme, |s| {
            let dark = theme == egui::Theme::Dark;
            let gray = |a, b| C::from_gray(if dark { a } else { b });
            let accent = if dark {
                C::from_rgb(239, 179, 100)
            } else {
                C::from_rgb(150, 77, 14)
            };
            s.animation_time = 0.24;
            s.interaction.selectable_labels = false;
            s.spacing.item_spacing = vec2(GAP, 5.);
            s.spacing.button_padding = vec2(BOX_PADDING as f32, BUTTON_GAP);
            s.spacing.interact_size = vec2(32., 22.);
            s.spacing.icon_width = 14.;
            for (style, size) in [
                (TextStyle::Heading, HEADING),
                (TextStyle::Body, BODY),
                (TextStyle::Button, BODY),
                (TextStyle::Small, SMALL),
            ] {
                s.text_styles.insert(style, FontId::proportional(size));
            }
            s.text_styles
                .insert(TextStyle::Monospace, FontId::monospace(SMALL));
            s.drag_value_text_style = TextStyle::Monospace;
            let v = &mut s.visuals;
            v.panel_fill = gray(36, 242);
            v.window_fill = gray(42, 249);
            v.extreme_bg_color = gray(24, 223);
            v.faint_bg_color = gray(45, 235);
            v.weak_text_color = Some(gray(170, 95));
            v.warn_fg_color = if dark {
                C::from_rgb(255, 172, 94)
            } else {
                C::from_rgb(144, 70, 9)
            };
            v.error_fg_color = if dark {
                C::from_rgb(255, 133, 123)
            } else {
                C::from_rgb(174, 45, 44)
            };
            v.menu_corner_radius = POPUP.into();
            v.window_corner_radius = POPUP.into();
            v.selection.bg_fill = accent;
            v.selection.stroke = Stroke::new(1.5, gray(27, 255));
            v.slider_trailing_fill = true;
            v.window_stroke = Stroke::new(BORDER, gray(72, 196));
            let w = &mut v.widgets;
            for (state, fill, text, edge) in [
                (
                    &mut w.noninteractive,
                    v.panel_fill,
                    gray(211, 55),
                    gray(59, 211),
                ),
                (&mut w.inactive, gray(55, 255), gray(227, 42), gray(67, 206)),
                (&mut w.hovered, gray(70, 228), gray(255, 12), gray(100, 175)),
                (&mut w.active, gray(78, 214), gray(255, 0), accent),
                (&mut w.open, gray(65, 222), gray(250, 20), gray(102, 170)),
            ] {
                state.bg_fill = fill;
                state.weak_bg_fill = fill;
                state.bg_stroke = Stroke::new(BORDER, edge);
                state.fg_stroke = Stroke::new(1.4, text);
                state.corner_radius = CONTROL.into();
                state.expansion = 0.;
            }
            w.active.bg_stroke.width = EMPHASIS;
        });
    }
}

pub(super) fn tooltips(ctx: &egui::Context, enabled: bool) {
    let defaults = egui::style::Interaction::default();
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.style_mut_of(theme, |style| {
            style.interaction.tooltip_delay = if enabled {
                defaults.tooltip_delay
            } else {
                f32::MAX
            };
            style.interaction.tooltip_grace_time = if enabled {
                defaults.tooltip_grace_time
            } else {
                0.
            };
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: C, b: C) -> f32 {
        let light = |c: C| luminance([c.r(), c.g(), c.b()]) + 0.05;
        let ratio = light(a) / light(b);
        ratio.max(1. / ratio)
    }

    #[test]
    fn theme_contrast() {
        let ctx = egui::Context::default();
        install(&ctx);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let style = ctx.style_of(theme);
            let v = &style.visuals;
            let (fill, edge) = selected_segment(v);
            for surface in [v.panel_fill, v.window_fill, v.faint_bg_color] {
                for text in [
                    v.text_color(),
                    v.weak_text_color(),
                    v.warn_fg_color,
                    v.error_fg_color,
                    v.selection.bg_fill,
                ] {
                    assert!(
                        contrast(text, surface) >= 4.5,
                        "{theme:?} {text:?} on {surface:?}"
                    );
                }
                for line in [rail(v), edge.color] {
                    assert!(
                        contrast(line, surface) >= 3.,
                        "{theme:?} {line:?} on {surface:?}"
                    );
                }
            }
            assert!(contrast(edge.color, fill) >= 3.);
            assert!(contrast(v.widgets.inactive.fg_stroke.color, fill) >= 4.5);
            assert!(contrast(v.selection.stroke.color, v.selection.bg_fill) >= 4.5);
        }
    }

    #[test]
    fn theme_states_and_outlines() {
        let ctx = egui::Context::default();
        install(&ctx);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let style = ctx.style_of(theme);
            let v = &style.visuals;
            assert_eq!(v.menu_corner_radius, egui::CornerRadius::same(POPUP));
            for state in [
                &v.widgets.inactive,
                &v.widgets.active,
                &v.widgets.hovered,
                &v.widgets.open,
            ] {
                assert_eq!(state.corner_radius, egui::CornerRadius::same(CONTROL));
                assert!(contrast(state.fg_stroke.color, state.bg_fill) >= 4.5);
            }
            let hover = thumbnail_border(v, false, true, false);
            assert_eq!(hover.width, BORDER);
            assert_ne!(hover.color, v.selection.bg_fill);
            assert_eq!(thumbnail_border(v, false, false, false), Stroke::NONE);
            assert_eq!(thumbnail_border(v, true, true, false), accent(v));
            assert_eq!(thumbnail_border(v, false, false, true), accent(v));
            assert_eq!(v.widgets.active.bg_stroke, accent(v));
        }
    }

    #[test]
    fn locks_contrast_with_ink() {
        assert_eq!(ink_on([0, 210, 0]), C::BLACK);
        assert_eq!(ink_on([0, 0, 255]), C::WHITE);
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    assert!(contrast(ink_on([r, g, b]), C::from_rgb(r, g, b)) >= 4.5);
                }
            }
        }
    }
}
