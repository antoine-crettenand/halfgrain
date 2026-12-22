use eframe::egui::{self, Color32 as C, FontId, Stroke, TextStyle, vec2};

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
            s.spacing.item_spacing = vec2(6., 5.);
            s.spacing.button_padding = vec2(8., 4.);
            s.spacing.interact_size = vec2(32., 22.);
            s.spacing.icon_width = 14.;
            for (style, size) in [
                (TextStyle::Heading, 15.),
                (TextStyle::Body, 13.),
                (TextStyle::Button, 13.),
                (TextStyle::Small, 11.5),
            ] {
                s.text_styles.insert(style, FontId::proportional(size));
            }
            s.text_styles
                .insert(TextStyle::Monospace, FontId::monospace(11.5));
            s.drag_value_text_style = TextStyle::Monospace;
            let v = &mut s.visuals;
            v.panel_fill = gray(36, 242);
            v.window_fill = gray(42, 249);
            v.extreme_bg_color = gray(24, 223);
            v.faint_bg_color = gray(45, 235);
            v.weak_text_color = Some(gray(170, 95));
            v.selection.bg_fill = accent;
            v.selection.stroke = Stroke::new(1.5, gray(27, 255));
            v.slider_trailing_fill = true;
            v.window_stroke = Stroke::new(1., gray(72, 196));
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
                state.bg_stroke = Stroke::new(1., edge);
                state.fg_stroke = Stroke::new(1.4, text);
                state.corner_radius = 4.into();
                state.expansion = 0.;
            }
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
