use super::*;
use crate::patterns::Parameter;

impl App {
    fn select_variant(&mut self, ui: &mut Ui) {
        let a = self.active_algorithm();
        let mut next = a;
        let tile = catalogue::tile_for(a);
        if tile.key() == Algorithm::Lines45 {
            field(ui, tile.selector, |ui| {
                widgets::segments_with_help(
                    ui,
                    &mut next,
                    &[(Algorithm::Lines45, "45°"), (Algorithm::LinesFlat, "0°")],
                    Some(catalogue::hint),
                );
            });
        } else if tile.members.len() > 1 {
            let response = menu(ui, tile.selector, catalogue::variant_name(a), |ui| {
                for &variant in tile.members {
                    if let Some(title) = catalogue::menu_heading(variant) {
                        ui.weak(title);
                    }
                    ui.selectable_value(&mut next, variant, catalogue::variant_name(variant))
                        .on_hover_text(catalogue::hint(variant));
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
    pub(super) fn pattern_controls(&mut self, ui: &mut Ui) {
        self.select_variant(ui);
        let target = self.pattern_target();
        let Some((doc, editor)) = self.store.editing() else {
            return;
        };
        ui.add_space(design::BUTTON_GAP);
        let mut softness = editor
            .params
            .split_enabled()
            .then_some(editor.params.split.softness);
        let changed = target.edit(&mut editor.params, |p| {
            let d = crate::patterns::defaults(p.algorithm);
            parameter_group(ui, |ui| {
                let changed =
                    pattern_fields(ui, p, &d, &mut doc.book.pattern_locks, &mut self.status);
                shape_groups(ui, p, &d, softness.as_mut());
                changed
            })
        });
        if let Some(value) = softness {
            editor.params.split.softness = value;
        }
        if changed {
            self.sync_pattern_locks();
        }
    }
}

fn pattern_fields(
    ui: &mut Ui,
    p: &mut Params,
    d: &Params,
    locks: &mut HashMap<Parameter, f64>,
    status: &mut String,
) -> bool {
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

    let changed = pattern_sliders(ui, p, d, locks, status);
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
    changed
}

fn pattern_sliders(
    ui: &mut Ui,
    p: &mut Params,
    d: &Params,
    locks: &mut HashMap<Parameter, f64>,
    status: &mut String,
) -> bool {
    use crate::patterns::Parameter::*;
    let mut changed = false;
    for key in [Pixel, Size, Angle, Depth, Bleed] {
        changed |= pattern_parameter(ui, p, d, locks, key);
        if key == Size && p.algorithm == Algorithm::ThresholdMap {
            screen_map(ui, p, status);
        }
    }
    changed
}

fn pattern_parameter(
    ui: &mut Ui,
    p: &mut Params,
    d: &Params,
    locks: &mut HashMap<Parameter, f64>,
    key: Parameter,
) -> bool {
    if !key.applies(p.algorithm) {
        return false;
    }
    let (label, range, step, default) = slider_spec(key, d);
    let property = match key {
        Parameter::Pixel if p.algorithm.is_fine() => Property::Pixel,
        Parameter::Pixel | Parameter::Size => Property::Size,
        Parameter::Angle => Property::Angle,
        Parameter::Depth => Property::Depth,
        Parameter::Bleed => Property::Bleed,
    };
    let value = key.value(p);
    let locked = locks.contains_key(&key);
    let before = *value;
    let response = animation::parameter(ui, property, value, |ui, value| {
        widgets::pattern_slider(ui, label, value, range, step, default, locked)
    });
    if response.clicked() && ui.input(|i| i.modifiers.alt) {
        locks.clear();
    } else if response.clicked() && locked {
        locks.remove(&key);
    } else if response.clicked() || (locked && *value != before) {
        locks.insert(key, *value);
        return true;
    }
    false
}

fn slider_spec(
    key: Parameter,
    defaults: &Params,
) -> (&'static str, std::ops::RangeInclusive<f64>, f64, f64) {
    use crate::patterns::Parameter::*;
    match key {
        Size => ("Pattern size", 1.0..=25.0, 0.5, defaults.size),
        Pixel => ("Pixel size", 1.0..=25.0, 0.5, defaults.pixel),
        Angle => ("Angle", -90.0..=90.0, 1.0, defaults.angle),
        Depth => {
            let least = if defaults.algorithm == Algorithm::Contour {
                0.
            } else {
                -100.
            };
            ("Depth", least..=100., 1., defaults.depth)
        }
        Bleed => ("Ink bleed", 0.0..=100.0, 1.0, defaults.bleed),
    }
}

fn screen_map(ui: &mut Ui, p: &mut Params, status: &mut String) {
    ui.horizontal(|ui| {
        if ui
            .button("Load screen…")
            .on_hover_text("Grayscale image up to 256 × 256")
            .clicked()
            && let Some(path) = image_only_dialog().pick_file()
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

fn uses_control(p: &Params, id: &str) -> bool {
    match id {
        "beam_blur" => p.mode != Mode::Rgb,
        "calibrate" if p.algorithm == Algorithm::Stochastic => {
            !matches!(p.mode, Mode::Rgb | Mode::Indexed)
        }
        "row_shift" => p.shape.hex < 0.5,
        _ => true,
    }
}

fn shape_groups(ui: &mut Ui, p: &mut Params, d: &Params, mut softness: Option<&mut f64>) {
    let a = p.algorithm;
    let controls: Vec<_> = a
        .controls(p.mode == Mode::Cmyk)
        .filter(|c| uses_control(p, c.id))
        .collect();
    for (key, title) in [
        ("main", ""),
        ("appearance", "Appearance"),
        ("behaviour", "Behaviour"),
        ("shape", "Shape"),
        ("advanced", "Advanced"),
        ("plates", "Plate angles"),
    ] {
        let group = || {
            controls
                .iter()
                .copied()
                .filter(|c| category(a, c.id) == key)
        };
        let changed = group().filter(|c| c.get(&p.shape) != c.default).count();
        let has_controls = group().next().is_some();
        let show = match key {
            "main" => true,
            "advanced" => advanced(ui, p, d, softness.take(), has_controls, changed),
            _ => has_controls && show_group(ui, key, title, changed),
        };
        if !show {
            continue;
        }
        for c in group() {
            ui.push_id(c.id, |ui| control(ui, p, c));
        }
    }
}

fn show_group(ui: &mut Ui, key: &str, title: &str, count: usize) -> bool {
    let detail = if count > 0 {
        format!("{count} modified")
    } else {
        String::new()
    };
    disclosure(ui, key, title, &detail, None)
}

fn advanced(
    ui: &mut Ui,
    p: &mut Params,
    d: &Params,
    softness: Option<&mut f64>,
    has_controls: bool,
    changed: usize,
) -> bool {
    let sampling = p.mode == Mode::Indexed && p.algorithm.supports_cell_sampling();
    if !sampling && softness.is_none() && !has_controls {
        return false;
    }
    let count = changed
        + usize::from(sampling && p.cell_sampling != d.cell_sampling)
        + usize::from(softness.as_deref().is_some_and(|s| *s != d.split.softness));
    if !show_group(ui, "advanced", "Advanced", count) {
        return false;
    }
    if let Some(value) = softness {
        widgets::slider_with_help(
            ui,
            ("Softness", "%"),
            Some("Widen the transition between the two patterns while retaining individual marks."),
            value,
            0.0..=100.,
            1.,
            d.split.softness,
        );
    }
    if sampling {
        field(ui, "Sampling", |ui| {
            segments(ui, &mut p.cell_sampling, &[(false, "Pixel"), (true, "Cell")]);
        }).on_hover_text("Pixel keeps fine detail. Cell averages colour within each screen cell and uses one pair of inks throughout it.");
    }
    true
}

fn category(algorithm: Algorithm, id: &str) -> &'static str {
    match id {
        "cluster" if algorithm == Algorithm::GrainTouch => "advanced",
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
        | "row_shift" | "density_limit" => "advanced",
        _ => "shape",
    }
}

fn control(ui: &mut Ui, p: &mut Params, c: &halfgrain::params::Control) {
    let value = c.value(&mut p.shape);
    if matches!(
        c.id,
        "calibrate" | "hex" | "rotate_tile" | "glyph_negative" | "glyph_typed" | "density_limit"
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inactive_shape_controls_return_with_their_values() {
        let ctx = egui::Context::default();
        ctx.data_mut(|d| d.insert_persisted(egui::Id::unique(("fold", "advanced")), true));
        let shown = |p: &mut Params, label: &str| {
            let defaults = crate::patterns::defaults(p.algorithm);
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(300.);
                shape_groups(ui, p, &defaults, None);
            });
            out.textures_delta.clear();
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == label))
        };
        let mut p = crate::patterns::defaults(Algorithm::Stochastic);
        p.shape.calibrate = 0.;
        for mode in [Mode::Tonal, Mode::Rgb, Mode::Indexed, Mode::Cmyk] {
            p.mode = mode;
            assert_eq!(
                shown(&mut p, "Calibrate tones"),
                matches!(mode, Mode::Tonal | Mode::Cmyk)
            );
            assert_eq!(p.shape.calibrate, 0.);
        }
        p.mode = Mode::Indexed;
        p.algorithm = Algorithm::RoundDot;
        assert!(shown(&mut p, "Calibrate tones"));
        p.algorithm = Algorithm::Circle;
        p.shape.row_shift = 23.;
        for hex in [0., 1., 0.] {
            p.shape.hex = hex;
            assert_eq!(shown(&mut p, "Row offset %"), hex == 0.);
            assert_eq!(p.shape.row_shift, 23.);
        }
    }

    #[test]
    fn beam_blur_is_hidden_in_rgb_without_losing_its_value() {
        let ctx = egui::Context::default();
        ctx.data_mut(|d| d.insert_persisted(egui::Id::unique(("fold", "advanced")), true));
        let defaults = crate::patterns::defaults(Algorithm::BeamModulation);
        let mut p = defaults.clone();
        p.shape.beam_blur = 27.;
        for mode in [Mode::Tonal, Mode::Rgb, Mode::Indexed] {
            p.mode = mode;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(300.);
                shape_groups(ui, &mut p, &defaults, None);
            });
            out.textures_delta.clear();
            let shown = out.shapes.iter().any(
                |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "Blur radius"),
            );
            assert_eq!(shown, mode != Mode::Rgb, "{mode:?}");
            assert_eq!(p.shape.beam_blur, 27.);
        }
    }
}
