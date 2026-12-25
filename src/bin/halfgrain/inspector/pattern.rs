use super::*;

impl App {
    fn select_variant(&mut self, ui: &mut Ui) {
        let a = self.store.active.params.algorithm;
        let mut next = a;
        let tile = catalogue::tile_for(a);
        if tile.key() == Algorithm::Lines45 {
            field(ui, tile.selector, |ui| {
                segments(
                    ui,
                    &mut next,
                    &[(Algorithm::Lines45, "45°"), (Algorithm::LinesFlat, "0°")],
                );
            });
        } else if tile.members.len() > 1 {
            let response = menu(ui, tile.selector, catalogue::variant_name(a), |ui| {
                for &variant in tile.members {
                    if let Some(title) = catalogue::menu_heading(variant) {
                        ui.weak(title);
                    }
                    ui.selectable_value(&mut next, variant, catalogue::variant_name(variant));
                }
            });
            if a.is_dot_shape() {
                response.on_hover_text(
                    "Round stays circular until dots touch. Euclidean, the classic print dot, \
                     squares off and meets in a checkerboard at 50%. Ellipse joins into chains \
                     first, and Gooey dots melt into each other.",
                );
            }
        }
        if next != a {
            self.select_pattern(next);
        }
    }
    pub(super) fn pattern_controls(&mut self, ui: &mut Ui, d: &Params) {
        self.select_variant(ui);
        let Some((doc, editor)) = self.store.editing() else {
            return;
        };
        let p = &mut editor.params;
        let a = p.algorithm;

        if matches!(a, Algorithm::CustomAscii | Algorithm::TypeHalftone) {
            let (label, value, limit) = if a == Algorithm::CustomAscii {
                ("Characters", &mut p.glyph_chars, 64)
            } else {
                ("Text", &mut p.glyph_text, 256)
            };
            field(ui, label, |ui| {
                ui.add(
                    egui::TextEdit::singleline(value)
                        .char_limit(limit)
                        .desired_width(ui.available_width()),
                );
            });
        }

        pattern_sliders(ui, p, d, &mut doc.book.pattern_locks, &mut self.status);
        if p.draws_cells() {
            field(ui, "Cell shape", |ui| {
                segments(ui, &mut p.round_dots, &[(false, "Square"), (true, "Round")]);
            })
            .on_hover_text("Round dots need at least 3 output pixels per cell.");
        }
        if a.group() == Group::Diffusion && !a.fixed_scan() {
            field(ui, "Row direction", |ui| {
                segments(
                    ui,
                    &mut p.serpentine,
                    &[(false, "One way"), (true, "Zigzag")],
                );
            })
            .on_hover_text("Zigzag reverses every other row to break up diagonal streaks.");
        }

        shape_groups(ui, p, d);
    }
}
fn pattern_sliders(
    ui: &mut Ui,
    p: &mut Params,
    d: &Params,
    locks: &mut HashMap<crate::patterns::Parameter, f64>,
    status: &mut String,
) {
    use crate::patterns::Parameter::*;
    for key in [Pixel, Size, Angle, Depth, Bleed] {
        pattern_parameter(ui, p, d, locks, key);
        if key == Size && p.algorithm == Algorithm::ThresholdMap {
            screen_map(ui, p, status);
        }
    }
}

fn pattern_parameter(
    ui: &mut Ui,
    p: &mut Params,
    d: &Params,
    locks: &mut HashMap<crate::patterns::Parameter, f64>,
    key: crate::patterns::Parameter,
) {
    use crate::patterns::Parameter::*;
    if !key.applies(p.algorithm) {
        return;
    }
    let (label, range, step, default) = match key {
        Size => ("Pattern size", 1.0..=25.0, 0.5, d.size),
        Pixel => ("Pixel size", 1.0..=25.0, 0.5, d.pixel),
        Angle => ("Angle", -90.0..=90.0, 1.0, d.angle),
        Depth => {
            let least = if p.algorithm == Algorithm::Contour {
                0.
            } else {
                -100.
            };
            ("Depth", least..=100., 1., d.depth)
        }
        Bleed => ("Ink bleed", 0.0..=100.0, 1.0, d.bleed),
    };
    let value = key.value(p);
    let locked = locks.contains_key(&key);
    let response = ui
        .push_id(key, |ui| {
            widgets::pattern_slider(ui, label, value, range, step, default, locked)
        })
        .inner;
    if response.clicked() {
        if ui.input(|i| i.modifiers.alt) {
            locks.clear();
        } else if locked {
            locks.remove(&key);
        } else {
            locks.insert(key, *value);
        }
    }
}

fn screen_map(ui: &mut Ui, p: &mut Params, status: &mut String) {
    ui.horizontal(|ui| {
        if ui
            .button("Load screen…")
            .on_hover_text("Grayscale image up to 256 × 256")
            .clicked()
            && let Some(path) = image_dialog().pick_file()
        {
            match halfgrain::params::ScreenMap::read(&path) {
                Ok(m) => p.screen = Some(m),
                Err(e) => *status = e.to_string(),
            }
        }
        if let Some(m) = &p.screen {
            ui.small(format!("{} × {}", m.width, m.height));
            if ui.small_button("Clear").clicked() {
                p.screen = None;
            }
        }
    });
}

fn shape_groups(ui: &mut Ui, p: &mut Params, d: &Params) {
    let a = p.algorithm;
    let controls: Vec<_> = a.controls(p.mode == Mode::Cmyk).collect();
    for (key, title) in [
        ("main", ""),
        ("appearance", "Appearance"),
        ("behaviour", "Behaviour"),
        ("shape", "Shape"),
        ("advanced", "Advanced"),
        ("plates", "Plate angles"),
    ] {
        let group = || controls.iter().copied().filter(|c| category(c.id) == key);
        let sampling = key == "advanced" && p.mode == Mode::Indexed && a.supports_cell_sampling();
        if !sampling && group().next().is_none() {
            continue;
        }
        if key != "main" {
            let count = group().filter(|c| c.get(&p.shape) != c.default).count()
                + usize::from(sampling && p.cell_sampling != d.cell_sampling);
            let detail = if count > 0 {
                format!("{count} modified")
            } else {
                String::new()
            };
            if !disclosure(ui, key, title, &detail, None) {
                continue;
            }
        }
        if sampling {
            field(ui, "Sampling", |ui| {
                segments(ui, &mut p.cell_sampling, &[(false, "Pixel"), (true, "Cell")]);
            }).on_hover_text("Pixel keeps fine detail. Cell averages colour within each screen cell and uses one pair of inks throughout it.");
        }
        for c in group() {
            ui.push_id(c.id, |ui| control(ui, p, c));
        }
    }
}

fn category(id: &str) -> &'static str {
    match id {
        "mod_weight" | "skip_distance" | "rotate_tile" | "threshold" | "screen_gain"
        | "glyph_font" | "glyph_grid" | "glyph_typed" | "beam_axis" | "beam_wave" | "beam_gap" => {
            "main"
        }
        "glyph_weight" | "glyph_aspect" | "glyph_negative" | "glyph_gap" | "beam_width"
        | "beam_fade" => "appearance",
        "glyph_rain" | "glyph_trail" | "glyph_chaos" | "glyph_edges" | "glyph_fill"
        | "glyph_detail" | "glyph_levels" | "glyph_jitter" | "glyph_wear" => "behaviour",
        "angle_c" | "angle_m" | "angle_y" | "angle_k" => "plates",
        "calibrate" | "glyph_dither" | "glyph_seed" | "seed" | "beam_smooth" | "beam_blur"
        | "smoothing" | "sway" | "sway_length" | "grain" | "grain_size" | "shift_x" | "shift_y"
        | "row_shift" => "advanced",
        _ => "shape",
    }
}

fn control(ui: &mut Ui, p: &mut Params, c: &halfgrain::params::Control) {
    let value = c.value(&mut p.shape);
    if matches!(
        c.id,
        "calibrate" | "rotate_tile" | "glyph_negative" | "glyph_typed"
    ) {
        let mut enabled = *value >= 0.5;
        if ui
            .checkbox(&mut enabled, c.label)
            .on_hover_text(c.help)
            .changed()
        {
            *value = f64::from(enabled);
        }
        return;
    }
    let choices: &[&str] = match c.id {
        "glyph_font" => &["Unscii", "Thin", "Alt", "MCR", "Fantasy", "Tall"],
        "glyph_grid" => &["2×2", "2×3", "2×4"],
        "beam_axis" => &["Horizontal", "Vertical", "Cross"],
        "beam_wave" => &["Smooth", "Stepped", "Folded", "Sawtooth"],
        _ => &[],
    };
    if !choices.is_empty() {
        let selected = (*value).round() as usize - 1;
        menu(ui, c.label, choices[selected], |ui| {
            for (i, name) in choices.iter().enumerate() {
                ui.selectable_value(value, (i + 1) as f64, *name);
            }
        })
        .on_hover_text(c.help);
        return;
    }
    widgets::slider_with_help(
        ui,
        (c.label, ""),
        Some(c.help),
        value,
        c.min..=c.max,
        c.step,
        c.default,
    );
}
