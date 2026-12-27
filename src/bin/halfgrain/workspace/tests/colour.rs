use super::*;

fn split_pair_button(desk: &mut Desk, side: &str, role: &str) -> Pos2 {
    let labels = desk.inspector_labels();
    let y = labels
        .iter()
        .rfind(|(t, _)| t == side)
        .unwrap()
        .1
        .center()
        .y;
    labels
        .iter()
        .find(|(t, r)| t == role && (r.center().y - y).abs() < 3.)
        .unwrap_or_else(|| panic!("missing {side} {role}"))
        .1
        .center()
}

fn assign_pair(desk: &mut Desk, tone: &str, role: &str, choice: &str) {
    let at = split_pair_button(desk, tone, role);
    desk.press(at, true);
    desk.press(at, false);
    desk.draw(vec![]);
    desk.open_controls(choice);
}

#[test]
fn split_pairs_follow_the_patterns_and_both_rows_stay_editable() {
    let mut desk = Desk::new();
    let inks = [0, 90, 160, 255].map(|v| Swatch::new([v; 3])).to_vec();
    desk.app.choose_palette(Some(inks.clone()));
    desk.open_controls("Tone");
    let row_count = |desk: &mut Desk, label: &str| {
        desk.inspector_labels()
            .iter()
            .filter(|(t, _)| t == label)
            .count()
    };
    assert_eq!(row_count(&mut desk, "Ink"), 0);
    desk.app.select_pattern(Algorithm::Ascii);
    assert_eq!(row_count(&mut desk, "Ink"), 1);
    assert_eq!(row_count(&mut desk, "Spread"), 1);
    assign_pair(&mut desk, "Shadows", "Ink", "#5A5A5A");
    assert_eq!(
        desk.app.store.active.params.split.colours[0].ink_pair,
        Some([1, 3])
    );
    desk.open_controls("Highlights");
    desk.app.select_pattern(Algorithm::Braille);
    assert_eq!(row_count(&mut desk, "Paper"), 2);
    assert_eq!(row_count(&mut desk, "Spread"), 0);
    assign_pair(&mut desk, "Highlights", "Paper", "#A0A0A0");
    let pairs = |d: &Desk| d.app.store.active.params.split.colours.map(|s| s.ink_pair);
    assert_eq!(pairs(&desk), [Some([1, 3]), Some([0, 2])]);
    assign_pair(&mut desk, "Shadows", "Ink", "Auto");
    assert_eq!(pairs(&desk), [None, Some([0, 2])]);
    desk.app.step_history(Step::Back);
    assert_eq!(pairs(&desk), [Some([1, 3]), Some([0, 2])]);
    desk.open_controls("Shadows");
    desk.app.select_pattern(Algorithm::Bayer4);
    assert_eq!(row_count(&mut desk, "Paper"), 1);
    assert_eq!(row_count(&mut desk, "Spread"), 1);
    assign_pair(&mut desk, "Highlights", "Ink", "#5A5A5A");
    assert_eq!(pairs(&desk), [Some([1, 3]), Some([1, 2])]);
    assert_eq!(desk.app.store.active.params.palette.as_ref(), Some(&inks));
    desk.app.select_pattern(Algorithm::Ascii);
    assert_eq!(row_count(&mut desk, "Ink"), 2);
    assert_eq!(pairs(&desk), [Some([1, 3]), Some([1, 2])]);
    desk.open_controls("Detail");
    assert_eq!(row_count(&mut desk, "Smooth"), 2);
    assert_eq!(row_count(&mut desk, "Detailed"), 2);
    assert_eq!(pairs(&desk), [Some([1, 3]), Some([1, 2])]);
    assign_pair(&mut desk, "Detailed", "Ink", "#000000");
    desk.open_controls("Tone");
    assert_eq!(pairs(&desk), [Some([1, 3]), Some([0, 2])]);
}

#[test]
fn tonal_split_has_independent_pickers_and_a_single_paper() {
    let mut desk = Desk::new();
    desk.open_controls("Tone");
    desk.app.select_pattern(Algorithm::Ascii);
    desk.open_controls("Highlights");
    desk.app.select_pattern(Algorithm::MosaicRound);
    let labels = desk.inspector_labels();
    assert_eq!(labels.iter().filter(|(s, _)| s == "Paper").count(), 1);
    assert!(!labels.iter().any(|(s, _)| s == "Inks"));
    let at = labels
        .iter()
        .rfind(|(s, _)| s == "Shadows")
        .unwrap()
        .1
        .left_center()
        - vec2(18., 0.);
    desk.press(at, true);
    desk.press(at, false);
    desk.draw(vec![]);
    let at = picker_control(&mut desk, "Tones");
    desk.press(at, true);
    desk.press(at, false);
    desk.draw(vec![]);
    let point = at + vec2(0., 34.);
    desk.press(point, true);
    desk.press(point, false);
    let p = &desk.app.store.active.params;
    assert_ne!(p.split_tonal_ink(false).0, [0; 3]);
    assert_eq!(p.split_tonal_ink(true).0, [0; 3]);
    assert_eq!(p.background, [255; 3]);
    let colours = p.split.colours;
    desk.open_controls("Detail");
    let labels = desk.draw(vec![]);
    for name in ["Smooth", "Detailed"] {
        assert_eq!(labels.iter().filter(|(s, _)| s == name).count(), 2);
    }
    assert_eq!(desk.app.store.active.params.split.colours, colours);
}

#[test]
fn two_colour_patterns_offer_three_modes_and_restore_the_original_settings() {
    use crate::patterns::Parameter;
    use Algorithm::*;
    let mut desk = Desk::new();
    for mode in [Mode::Rgb, Mode::Cmyk, Mode::Tonal, Mode::Indexed] {
        let start = Params {
            mode,
            inks: 3,
            colours: 9,
            levels: 5,
            spread: 43.,
            knockout: true,
            size: 4.,
            highlights: [251, 190, 110],
            highlights_amount: 76.,
            shadows: [34, 13, 80],
            background: [240; 3],
            palette: Some([12, 90, 235].map(|c| Swatch::new([c; 3])).to_vec()),
            locked: vec![[12; 3]],
            disabled_inks: vec![[90; 3]],
            ink_edits: vec![([235; 3], [255; 3])],
            ..Params::default()
        };
        desk.app.apply(start.clone());
        let locks = HashMap::from([(Parameter::Pixel, 4.), (Parameter::Angle, 33.)]);
        desk.app.store.editing().unwrap().0.book.pattern_locks = locks.clone();
        desk.app.select_pattern(Ascii);
        desk.app.refresh();
        desk.settle();
        let p = &desk.app.store.active.params;
        assert_eq!(p.inks, 1);
        if mode == Mode::Tonal {
            assert_eq!(p.highlights, start.shadows);
        }
        let indexed = mode == Mode::Indexed;
        assert_eq!(p.mode, if indexed { Mode::Indexed } else { Mode::Tonal });
        let has = |labels: &[(String, Rect)], name: &str| labels.iter().any(|(t, _)| t == name);
        let labels = desk.inspector_labels();
        assert!(has(&labels, "Ink") && has(&labels, "Paper"));
        for name in ["Inks", "Midtones", "Spread", "Steps per channel"] {
            assert!(!has(&labels, name), "{name}");
        }
        desk.open_controls(if indexed { "Indexed" } else { "Tonal" });
        let menu = desk.inspector_labels();
        for (value, name) in Mode::ALL {
            assert_eq!(has(&menu, name), !matches!(value, Mode::Cmyk | Mode::Rgb));
        }
        desk.open_controls(if indexed { "Tonal" } else { "Indexed" });
        desk.app.choose_palette(None);
        desk.app.toggle_lock([5, 6, 7]);
        desk.app.store.active.params.highlights = [22; 3];
        desk.app.store.active.params.background = [4; 3];
        desk.app.store.active.params.colours = 5;
        desk.app.select_pattern(Braille);
        desk.app.select_pattern(MosaicSquare);
        assert_eq!(desk.app.store.active.params.mode, Mode::Indexed);
        desk.app.select_pattern(FloydSteinberg);
        assert_eq!(desk.app.store.active.params, start);
        assert_eq!(desk.app.doc().unwrap().book.pattern_locks, locks);
    }
}

#[test]
fn indexed_pair_can_choose_swap_and_reset_without_editing_swatches() {
    let mut desk = Desk::new();
    let inks = crate::palettes::collections()
        .iter()
        .flat_map(|c| &c.palettes)
        .find(|(name, _)| *name == "Signal red")
        .unwrap()
        .1
        .clone();
    desk.app.choose_palette(Some(inks.clone()));
    desk.app.select_pattern(Algorithm::Ascii);
    desk.app.refresh();
    desk.settle();
    desk.open_controls("Ink");
    desk.open_controls("#E53528");
    assert_eq!(desk.app.store.active.params.ink_pair, Some([1, 2]));
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params.ink_pair, None);
    desk.app.step_history(Step::Forward);
    let labels = desk.inspector_labels();
    let centre = |name: &str| labels.iter().find(|(s, _)| s == name).unwrap().1.center();
    let swap = centre("Ink").lerp(centre("Paper"), 0.5) - vec2(9., 0.);
    desk.press(swap, true);
    desk.press(swap, false);
    assert_eq!(desk.app.store.active.params.ink_pair, Some([2, 1]));
    desk.open_controls("Paper");
    desk.open_controls("Auto");
    assert_eq!(desk.app.store.active.params.ink_pair, None);
    assert_eq!(desk.app.store.active.params.palette.as_ref(), Some(&inks));
}

#[test]
fn two_colour_split_and_overprint_keep_independent_patterns() {
    let mut desk = Desk::new();
    desk.app.set_colour_mode(Mode::Rgb);
    desk.open_controls("Tone");
    desk.app.select_pattern(Algorithm::Ascii);
    assert_eq!(desk.app.store.active.params.mode, Mode::Rgb);
    desk.open_controls("Highlights");
    desk.app.select_pattern(Algorithm::MosaicBrick);
    assert_eq!(desk.app.store.active.params.mode, Mode::Tonal);
    desk.load_suspended_split();
    desk.open_controls("Ink 2");
    desk.app.select_pattern(Algorithm::Braille);
    assert_eq!(desk.app.store.active.params.mode, Mode::Overprint);
    desk.app.set_colour_mode(Mode::Indexed);
    assert_eq!(desk.app.active_algorithm(), Algorithm::Ascii);
    desk.open_controls("Highlights");
    assert_eq!(desk.app.active_algorithm(), Algorithm::MosaicBrick);
    desk.app.select_pattern(Algorithm::Text);
    assert_eq!(desk.app.store.active.params.mode, Mode::Rgb);
    assert!(desk.app.store.active.params.split_enabled());
}

#[test]
fn two_colour_mode_restores_registration_and_respects_a_new_split() {
    let mut desk = Desk::new();
    desk.app.set_colour_mode(Mode::Overprint);
    desk.app.store.active.params.overprint.inks[1].x = 2.;
    desk.app.store.active.params.overprint.coverage = 30.;
    let original = desk.app.store.active.params.clone();
    desk.app.select_pattern(Algorithm::Ascii);
    desk.app.store.active.params.overprint.inks[1].x = -12.;
    desk.app.store.active.params.overprint.coverage = 0.;
    desk.app.set_colour_mode(Mode::Tonal);
    desk.app.select_pattern(Algorithm::FloydSteinberg);
    assert_eq!(desk.app.store.active.params, original);
    desk.app.select_pattern(Algorithm::Ascii);
    desk.app.set_colour_mode(Mode::Tonal);
    desk.open_controls("Tone");
    assert!(desk.app.store.active.params.split_enabled());
    assert_eq!(desk.app.store.active.params.mode, Mode::Tonal);
}

#[test]
fn opening_an_ink_targets_its_registration_and_palette_browsing_stays_open() {
    let mut desk = Desk::new();
    desk.open_controls("Tonal");
    desk.open_controls("Overprint");
    desk.open_controls("Ink 2");
    let labels = desk.draw(vec![]);
    let row = labels.iter().find(|(label, _)| label == "Inks").unwrap().1;
    let at = pos2(desk.ctx.content_rect().right() - 53., row.center().y);
    desk.press(at, true);
    desk.press(at, false);
    desk.draw(vec![]);
    assert!(
        desk.draw(vec![])
            .iter()
            .any(|(name, _)| name == "Ink colour")
    );
    let at = desk.ctx.content_rect().center();
    desk.press(at, true);
    desk.press(at, false);
    desk.open_controls("Pattern");
    desk.open_controls("Advanced");
    let (_, value) = desk.row("Opacity");
    desk.type_into(value, "45");
    desk.key(Key::Enter);
    assert_eq!(desk.app.store.active.params.overprint.inks[1].opacity, 45.);
    desk.open_controls("Pattern");
    desk.click_left("Palettes");
    desk.click_left("Lava lamp");
    assert_eq!(desk.app.workspace.tab, Tab::Palettes);
    assert_eq!(desk.app.store.active.params.mode, Mode::Indexed);
}

#[test]
fn overprint_registration_is_one_click_away_and_independent_per_ink() {
    let mut desk = Desk::new();
    desk.open_controls("Tonal");
    desk.open_controls("Overprint");
    let controls = desk.draw(vec![]);
    for label in ["Spread", "Opacity", "X offset", "Rotation"] {
        assert!(!controls.iter().any(|(s, _)| s == label));
    }
    desk.open_controls("Pattern");
    desk.open_controls("Advanced");
    let active = desk.draw(vec![]);
    assert_eq!(active.iter().filter(|(s, _)| s == "Opacity").count(), 1);
    desk.open_controls("Ink 2");
    let (_, value) = desk.row("X offset");
    desk.type_into(value, "13");
    desk.key(Key::Enter);
    let inks = &desk.app.store.active.params.overprint.inks;
    assert_eq!((inks[0].x, inks[1].x), (0., 13.));
}

#[test]
fn overprint_colour_changes_keep_the_picker_inspector_and_canvas_in_place() {
    let mut desk = Desk::new();
    desk.open_controls("Tonal");
    desk.open_controls("Overprint");
    desk.settle();
    let row = desk.inspector_label("Inks");
    let canvas = desk.image_rect.unwrap();
    let width = desk.app.workspace.fit_insets.y;
    let click = |d: &mut Desk, pos| {
        d.press(pos, true);
        d.draw(vec![Event::PointerButton {
            pos,
            pressed: false,
            button: egui::PointerButton::Primary,
            modifiers: Modifiers::NONE,
        }])
    };
    let mut picker = None;
    for (i, offset) in [(0, 35.), (1, 102.)] {
        let before = desk.app.store.active.params.overprint.inks.clone();
        let release = click(
            &mut desk,
            row.left_center() + vec2(widgets::LABEL + offset, 0.),
        );
        if let Some(position) = picker {
            assert!(
                release
                    .iter()
                    .any(|(t, rect)| t == "Ink colour" && rect.center() == position)
            );
        }
        assert_eq!(desk.inspector_label("Inks"), row);
        assert_eq!(desk.app.pattern_target().plate, 0);
        let labels = desk.draw(vec![]);
        let at = |name| labels.iter().rfind(|(t, _)| t == name).unwrap().1.center();
        let popup = at("Ink colour");
        assert_eq!(popup, *picker.get_or_insert(popup));
        click(&mut desk, at("Tones") + vec2(0., 60.));
        let inks = &desk.app.store.active.params.overprint.inks;
        assert_ne!(inks[i].colour, before[i].colour);
        assert_eq!(inks[1 - i], before[1 - i]);
        assert_eq!(desk.image_rect, Some(canvas));
        assert_eq!(desk.app.workspace.fit_insets.y, width);
    }
    desk.key(Key::Escape);
    let advanced = desk
        .inspector_labels()
        .into_iter()
        .find(|(text, r)| text == "Advanced" && r.top() > row.bottom())
        .unwrap()
        .1;
    click(&mut desk, advanced.center());
    let first = picker_control(&mut desk, "Ink 1");
    let second = picker_control(&mut desk, "Ink 2");
    for tab in [first, second] {
        click(&mut desk, tab);
        assert_eq!(picker_control(&mut desk, "Ink 1"), first);
        assert_eq!(picker_control(&mut desk, "Ink 2"), second);
        assert_eq!(desk.inspector_label("Inks"), row);
        assert_eq!(desk.app.pattern_target().plate, 0);
    }
    desk.open_controls("Invert");
    let inks = &desk.app.store.active.params.overprint.inks;
    assert!(!inks[0].invert && inks[1].invert);
}

#[test]
fn overprint_solo_preview_uses_only_the_selected_ink_and_paper() {
    let mut desk = Desk::new();
    desk.open_controls("Tonal");
    desk.open_controls("Overprint");
    desk.open_controls("Pattern");
    desk.open_controls("Advanced");
    desk.settle();
    for (control, plate) in [("Solo", 0), ("Ink 2", 1), ("Ink 1", 0)] {
        let at = desk.inspector_label(control).center();
        let previous = desk.app.preview.latest().id;
        desk.press(at, true);
        desk.press(at, false);
        assert!(desk.app.preview.latest().id > previous);
        let [r, g, b] = desk.app.store.active.params.overprint.inks[plate].colour;
        let ink = Color32::from_rgb(r, g, b);
        let image = desk.requested_image();
        let pixels = image.pixels();
        assert!(
            pixels.contains(&ink),
            "Missing ink after clicking {control}"
        );
        assert!(pixels.contains(&Color32::WHITE));
        assert!(pixels.iter().all(|&p| p == ink || p == Color32::WHITE));
    }
}

#[test]
fn overprint_solo_follows_plate_selection_without_adding_undo_entries() {
    let mut desk = Desk::new();
    desk.open_controls("Tonal");
    desk.open_controls("Overprint");
    let width = desk.app.workspace.fit_insets.y;
    for label in ["Solo", "Lock separations", "Remove ink"] {
        assert!(!desk.inspector_shows(label));
    }
    desk.open_controls("+");
    assert_eq!(desk.app.pattern_target().plate, 2);
    desk.open_controls("+");
    assert_eq!(desk.app.pattern_target().plate, 3);
    assert!(desk.inspector_shows("Overprint · 4 inks"));
    desk.open_controls("Ink 3");
    desk.open_controls("Pattern");
    desk.open_controls("Advanced");
    desk.open_controls("Lock separations");
    desk.open_controls("Invert");
    let (_, white) = desk.row("Levels");
    desk.type_into(white, "196");
    desk.key(Key::Enter);
    let before = desk.app.store.active.params.clone();
    assert!(before.overprint.locked());
    for (i, ink) in before.overprint.inks.iter().enumerate() {
        assert_eq!(ink.invert, i == 2);
        assert_eq!(ink.white, if i == 2 { 196. } else { 255. });
    }
    assert_eq!(desk.app.workspace.fit_insets.y, width);

    desk.app.workspace.mode = Preview::Original;
    let edits = desk.app.store.active.undo.len();
    let request = desk.app.preview.latest().id;
    desk.open_controls("Solo");
    assert!(desk.app.workspace.mode == Preview::Dithered);
    assert_eq!(desk.app.patterns.solo, Some(2));
    assert!(desk.app.preview.latest().id > request);
    desk.open_controls("Ink 4");
    assert_eq!(desk.app.patterns.solo, Some(3));
    assert_eq!(desk.app.pattern_target().plate, 2);
    desk.open_controls("Pattern");
    desk.open_controls("Ink 2");
    assert_eq!(desk.app.patterns.solo, Some(1));
    assert!(desk.inspector_shows("Overprint · Solo ink 2"));
    assert_eq!(desk.app.store.active.params, before);
    assert_eq!(desk.app.store.active.undo.len(), edits);
    desk.open_controls("Pattern");
    desk.open_controls("Remove ink");
    let inks = &desk.app.store.active.params.overprint.inks;
    assert_eq!(inks.len(), 3);
    assert_eq!(inks[1], before.overprint.inks[2]);
    assert_eq!(desk.app.patterns.solo, None);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params, before);
}

#[test]
fn colour_mode_menu_places_indexed_spread_before_the_palette() {
    let mut desk = Desk::new();
    desk.open_controls("Tonal");
    desk.open_controls("Indexed");
    assert_eq!(desk.app.store.active.params.mode, Mode::Indexed);
    let labels = desk.inspector_labels();
    let row = |name: &str| labels.iter().find(|(s, _)| s == name).unwrap().1;
    assert!(row("Mode").bottom() < row("Spread").top());
    assert!(row("Spread").bottom() < row("Palette").top());
    assert!(row("Palette").bottom() < row("Colours").top());
    assert!(row("Spread").left() > row("Mode").left());
    desk.open_controls("Indexed");
    desk.open_controls("Tonal");
    assert_eq!(desk.app.store.active.params.mode, Mode::Tonal);
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Spread"));
}

#[test]
fn colour_pass_controls_follow_both_split_patterns_without_resetting_values() {
    let mut desk = Desk::new();
    desk.open_controls("Pattern");
    let inspect = |desk: &mut Desk, mode, first, second: Option<Algorithm>| {
        let p = &mut desk.app.store.active.params;
        p.mode = mode;
        p.algorithm = first;
        p.split.enabled = second.is_some();
        if let Some(algorithm) = second {
            p.set_pattern_for(
                0,
                true,
                &Params {
                    algorithm,
                    ..Default::default()
                },
            );
        }
        let labels = desk.inspector_labels();
        let has = |name| labels.iter().any(|(s, _)| s == name);
        if mode == Mode::Rgb && second.is_some() && has("Steps per channel") {
            assert!(has("RGB · Mixed"));
        }
        (
            has("Steps per channel"),
            has("Spread"),
            has("RGB · Continuous"),
        )
    };
    use Algorithm::*;
    desk.app.store.active.params.levels = 5;
    desk.app.store.active.params.spread = 37.;
    for a in [LineWarp, BeamModulation] {
        assert_eq!(inspect(&mut desk, Mode::Rgb, a, None), (false, false, true));
        for b in [LineWarp, BeamModulation, Ascii, MosaicRound] {
            assert_eq!(
                inspect(&mut desk, Mode::Rgb, a, Some(b)),
                (false, false, true)
            );
        }
        for (first, second) in [(a, Bayer4), (Bayer4, a)] {
            assert_eq!(
                inspect(&mut desk, Mode::Rgb, first, Some(second)),
                (true, true, false)
            );
        }
        assert_eq!(
            inspect(&mut desk, Mode::Cmyk, a, None),
            (false, false, false)
        );
        assert_eq!(
            inspect(&mut desk, Mode::Indexed, a, None),
            (false, false, false)
        );
    }
    for a in [RoundDot, Text, XeroxGrain] {
        assert_eq!(inspect(&mut desk, Mode::Rgb, a, None), (true, false, false));
        assert_eq!(
            inspect(&mut desk, Mode::Cmyk, a, None),
            (false, false, false)
        );
        assert_eq!(
            inspect(&mut desk, Mode::Indexed, a, None),
            (false, true, false)
        );
    }
    assert_eq!(
        inspect(&mut desk, Mode::Rgb, Beam, None),
        (true, true, false)
    );
    let p = &desk.app.store.active.params;
    assert_eq!((p.levels, p.spread), (5, 37.));
}

#[test]
fn rgb_and_cmyk_show_only_their_own_colour_controls() {
    let mut desk = Desk::new();
    desk.open_controls("Tonal");
    desk.open_controls("RGB");
    let labels = desk.inspector_labels();
    let y = labels
        .iter()
        .find(|(s, _)| s == "Steps per channel")
        .unwrap()
        .1
        .center()
        .y;
    for level in 2..=6 {
        let at = labels
            .iter()
            .find(|(s, r)| s == &level.to_string() && (r.center().y - y).abs() < 4.)
            .unwrap()
            .1
            .center();
        assert!(at.x < 1380.);
        desk.press(at, true);
        desk.press(at, false);
        assert_eq!(desk.app.store.active.params.levels, level);
    }
    for mode in [Mode::Rgb, Mode::Cmyk] {
        if mode == Mode::Cmyk {
            desk.open_controls("RGB");
            desk.open_controls("CMYK");
        }
        let labels = desk.inspector_labels();
        let has = |name: &str| labels.iter().any(|(s, _)| s == name);
        assert!(!has("Palette"));
        assert!(has("Spread") && has("Hue") && has("Saturation"));
        assert_eq!(has("Steps per channel"), mode == Mode::Rgb);
        assert_eq!(has("Transparent"), mode == Mode::Cmyk);
    }
    desk.open_controls("Transparent");
    assert!(desk.app.store.active.params.knockout);
    assert_eq!(desk.app.store.active.params.levels, 6);
}

#[test]
fn tonal_ink_count_keeps_colours_and_background_aligned() {
    let mut desk = Desk::new();
    desk.app.store.active.params.midtones = [70, 90, 120];
    let initial = desk.app.store.active.params.clone();
    for n in [3, 2, 1] {
        let labels = desk.inspector_labels();
        let y = labels
            .iter()
            .find(|(s, _)| s == "Inks")
            .unwrap()
            .1
            .center()
            .y;
        let at = labels
            .iter()
            .find(|(s, r)| s == &n.to_string() && (r.center().y - y).abs() < 4.)
            .unwrap()
            .1
            .center();
        desk.press(at, true);
        desk.press(at, false);
        let labels = desk.inspector_labels();
        let has = |name: &str| labels.iter().any(|(s, _)| s == name);
        assert!(!has("Palette"));
        assert_eq!(has("Midtones"), n == 3);
        assert_eq!(has("Shadows"), n > 1);
        assert!(has(if n == 1 { "Ink" } else { "Highlights" }));
        let bounds = |name: &str| labels.iter().find(|(s, _)| s == name).unwrap().1;
        let background = bounds("Background");
        let transparent = bounds("Transparent");
        assert!(
            (background.left() - bounds(if n == 1 { "Ink" } else { "Highlights" }).left()).abs()
                < 2.
        );
        assert!(background.right() < transparent.left() && transparent.right() < 1380.);
        assert_eq!(desk.app.store.active.params.inks, n);
        assert_eq!(desk.app.store.active.params.midtones, initial.midtones);
    }
    desk.open_controls("Transparent");
    assert_ne!(desk.app.store.active.params.knockout, initial.knockout);
}

pub(super) fn open_palette_adjustments(desk: &mut Desk, source: &str) {
    desk.open_controls(source);
    desk.open_controls("Adjust palette…");
    let labels = desk.draw(vec![]);
    for name in [
        "Adjust palette",
        "Hue rotation",
        "Saturation",
        "Temperature",
        "Contrast",
    ] {
        assert!(labels.iter().any(|(s, _)| s == name), "Missing {name}");
    }
    assert!(desk.app.palettes.adjustment.is_some());
}

pub(super) fn rotate_palette_hue(desk: &mut Desk) {
    let row = desk
        .draw(vec![])
        .into_iter()
        .rfind(|(s, _)| s == "Hue rotation")
        .unwrap()
        .1;
    let at = row.left_center() + vec2(widgets::LABEL + 24., 0.);
    desk.press(at, true);
    desk.settle();
    desk.press(at, false);
    desk.settle();
}

fn choose_harmony(desk: &mut Desk, from: &str, to: &str) {
    let labels = desk.draw(vec![]);
    let row = labels.iter().find(|(s, _)| s == "Harmony").unwrap().1;
    let combo = labels
        .iter()
        .find(|(name, r)| name == from && (row.center().y - r.center().y).abs() < 3.)
        .unwrap()
        .1
        .center();
    desk.press(combo, true);
    desk.press(combo, false);
    desk.draw(vec![]);
    let item = desk
        .inspector_labels()
        .into_iter()
        .rfind(|(name, _)| name == to)
        .unwrap()
        .1
        .center();
    desk.press(item, true);
    desk.press(item, false);
    desk.settle();
}

#[test]
fn adjust_palette_keeps_the_exact_current_image_preview_until_an_ink_changes() {
    let mut d = Desk::new();
    d.app.choose_palette(None);
    d.app.refresh();
    d.settle();
    let request = d.app.preview.latest().id;
    let texture = d.app.preview.frame().unwrap().texture.id();
    let coverage = d.app.preview.coverage().to_vec();
    let inks = d.app.extracted.clone().unwrap();
    let pending_import = d.app.revision;
    open_palette_adjustments(&mut d, "Current image");
    assert_ne!(d.app.revision, pending_import);
    assert!(!d.app.studio.player.playing);
    assert_eq!(d.app.preview.latest().id, request);
    assert_eq!(d.app.preview.frame().unwrap().texture.id(), texture);
    assert!(d.image_rect.is_some());
    assert!(d.app.palettes.draft().is_none());
    d.open_controls("Cancel");
    assert_eq!(d.app.preview.latest().id, request);

    open_palette_adjustments(&mut d, "Current image");
    choose_harmony(&mut d, "Original", "Analogous");
    rotate_palette_hue(&mut d);
    assert_ne!(d.app.preview.frame().unwrap().texture.id(), texture);
    choose_harmony(&mut d, "Analogous", "Original");
    assert_eq!(d.app.preview.frame().unwrap().texture.id(), texture);
    assert_eq!(d.app.preview.coverage(), coverage);
    assert_eq!(d.app.extracted, Some(inks));
    assert!(d.app.store.active.params.palette.is_none());
    d.open_controls("Apply");
    assert!(d.app.palettes.adjustment.is_some());
}

#[test]
fn adjust_palette_cancel_during_a_pending_render_requests_a_fresh_full_preview() {
    let mut d = Desk::new();
    d.app.choose_palette(Some(
        [[32, 63, 132], [234, 117, 42]].map(Swatch::new).to_vec(),
    ));
    d.app.refresh();
    d.settle();
    let stale = d.app.preview.frame().unwrap().texture.id();
    open_palette_adjustments(&mut d, "Custom");
    // Simulate an unfinished frame. Its predecessor must never be restored.
    d.app.preview.begin(false, None, false);
    rotate_palette_hue(&mut d);
    let draft = d.app.preview.latest().id;
    d.app.preview.note_duration(
        d.app.preview.quality(),
        std::time::Duration::from_millis(100),
    );
    d.open_controls("Cancel");
    d.settle();
    assert_ne!(d.app.preview.frame().unwrap().texture.id(), stale);
    assert_eq!(d.app.preview.latest().id, draft + 1);
    assert_eq!(d.app.preview.latest().quality, d.app.preview.quality());
}

#[test]
fn temporary_previews_keep_the_next_phosphor_frame_intact() {
    use halfgrain::engine::effects::{Effect, EffectKind};
    let next_frame = |preview: fn(&mut Desk)| {
        let mut d = Desk::new();
        d.app.choose_palette(Some(
            [[251, 230, 200], [249, 250, 253]].map(Swatch::new).to_vec(),
        ));
        d.app.store.active.params.effects = vec![Effect {
            angle: 50.,
            ..Effect::new(EffectKind::Phosphor)
        }];
        d.app.studio.player.seek(0);
        d.app.refresh();
        d.settle();
        preview(&mut d);
        // Only the afterglow of the previous frame can light these dark inks.
        d.app.store.active.params.palette = Some([[0; 3], [1; 3]].map(Swatch::new).to_vec());
        d.app.studio.player.seek(1);
        d.app.request_preview();
        d.requested_image()
    };
    let uninterrupted = next_frame(|_| {});
    assert!(uninterrupted.pixels().iter().any(|pixel| pixel.r() > 50));
    let after_draft = next_frame(|d| {
        open_palette_adjustments(d, "Custom");
        choose_harmony(d, "Original", "Complementary");
        assert!(d.app.palettes.draft().is_some());
        d.open_controls("Cancel");
        d.settle();
    });
    assert!(after_draft.pixels() == uninterrupted.pixels());
    let after_hold = next_frame(|d| {
        for pressed in [true, false] {
            d.draw(vec![effects::a_key(pressed, Modifiers::NONE)]);
            d.settle();
            assert_eq!(d.app.preview.latest().adjusted, pressed);
        }
    });
    assert!(after_hold.pixels() == uninterrupted.pixels());
}

#[test]
fn adjust_palette_preserves_canvas_views_on_open_and_reset() {
    let mut d = Desk::new();
    d.app.choose_palette(Some(
        [[32, 63, 132], [234, 117, 42]].map(Swatch::new).to_vec(),
    ));
    for view in [Preview::Original, Preview::Split, Preview::Adjusted] {
        d.app.workspace.mode = view;
        d.app.refresh();
        d.settle();
        let texture = d.app.preview.frame().unwrap().texture.id();
        open_palette_adjustments(&mut d, "Custom");
        assert!(d.app.workspace.mode == view);
        assert_eq!(d.image_rect.is_none(), view == Preview::Original);
        rotate_palette_hue(&mut d);
        let draft_view = if view == Preview::Split {
            Preview::Split
        } else {
            Preview::Dithered
        };
        assert!(d.app.workspace.mode == draft_view);
        let draft = d.app.preview.latest().id;
        d.open_controls("Reset");
        d.settle();
        assert_eq!(d.app.preview.latest().id, draft);
        d.app.reject_preview(draft, "Late draft failure".into());
        assert!(d.app.workspace.mode == view);
        assert_eq!(d.app.preview.frame().unwrap().texture.id(), texture);
        assert_eq!(d.image_rect.is_none(), view == Preview::Original);
        d.open_controls("Cancel");
    }
}

#[test]
fn adjust_palette_previews_then_commits_a_single_edit_and_preserves_ink_assignments() {
    let mut desk = Desk::new();
    let mut inks = [
        [34, 53, 119],
        [24, 180, 160],
        [122, 80, 40],
        [227, 97, 30],
        [232, 222, 113],
    ]
    .map(Swatch::new);
    inks[0].print = [20, 41, 96];
    inks[2].off = true;
    merge(&mut inks, &[4], 3);
    desk.app.choose_palette(Some(inks.to_vec()));
    desk.app.toggle_lock(inks[0].source);
    desk.app.refresh();
    desk.settle();
    let original = desk.app.store.active.params.clone();
    let undo = desk.app.store.active.undo.len();
    open_palette_adjustments(&mut desk, "Custom");
    let request = desk.app.preview.latest().id;
    choose_harmony(&mut desk, "Original", "Analogous");
    assert!(desk.app.preview.settled_id() > request);
    rotate_palette_hue(&mut desk);
    assert_eq!(desk.app.store.active.params, original);
    assert_eq!(desk.app.store.active.undo.len(), undo);
    desk.open_controls("Apply");
    assert!(desk.app.palettes.adjustment.is_none());
    let edited = desk.app.store.active.params.clone();
    let result = edited.palette.as_ref().unwrap();
    assert_ne!(result[1].print, inks[1].print);
    assert_ne!(result[3].print, inks[3].print);
    inks[1].print = result[1].print;
    inks[3].print = result[3].print;
    inks[4].print = result[3].print;
    assert_eq!(result, &inks);
    assert_eq!(edited.locked, original.locked);
    assert_eq!(desk.app.store.active.undo.len(), undo + 1);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params, original);
    desk.app.step_history(Step::Forward);
    assert_eq!(desk.app.store.active.params, edited);
}

#[test]
fn adjust_palette_freezes_current_image_only_on_apply() {
    let mut desk = Desk::new();
    desk.app.choose_palette(None);
    desk.app.refresh();
    desk.settle();
    let inks = desk.app.extracted.clone().unwrap();
    let original = desk.app.store.active.params.clone();
    let undo = desk.app.store.active.undo.len();
    for exit in ["Cancel", "Escape"] {
        open_palette_adjustments(&mut desk, "Current image");
        rotate_palette_hue(&mut desk);
        assert_eq!(desk.app.store.active.params, original);
        if exit == "Escape" {
            desk.key(Key::Escape);
        } else {
            desk.open_controls(exit);
        }
        desk.settle();
        assert!(desk.app.palettes.adjustment.is_none());
        assert_eq!(desk.app.store.active.params, original);
        assert_eq!(desk.app.extracted.as_ref(), Some(&inks));
        assert_eq!(desk.app.store.active.undo.len(), undo);
    }
    open_palette_adjustments(&mut desk, "Current image");
    rotate_palette_hue(&mut desk);
    desk.open_controls("Apply");
    desk.settle();
    let frozen = desk.app.store.active.params.palette.as_ref().unwrap();
    assert_ne!(frozen, &inks);
    assert!(
        frozen
            .iter()
            .map(|s| s.source)
            .eq(inks.iter().map(|s| s.source))
    );
    assert_eq!(desk.app.store.active.undo.len(), undo + 1);
    desk.app.step_history(Step::Back);
    desk.settle();
    assert_eq!(desk.app.store.active.params, original);
    assert_eq!(desk.app.extracted.as_ref(), Some(&inks));
}

#[test]
fn palette_saving_lives_in_the_library_and_keeps_the_source() {
    let mut desk = Desk::new();
    desk.click_left("Palettes");
    desk.click_left("Lava lamp");
    assert!(desk.app.selected.is_empty());
    for name in ["Charcoal", "Sampled"] {
        desk.settle();
        let before = desk.app.store.active.params.clone();
        let inks = before
            .palette
            .as_ref()
            .or(desk.app.extracted.as_ref())
            .unwrap()
            .clone();
        let labels = desk.inspector_labels();
        assert!(labels.iter().any(|(s, _)| s == "Palette"));
        assert!(
            !labels.iter().any(|(s, _)| matches!(
                s.as_str(),
                "Palette name" | "Save" | "Match" | "From file…"
            ))
        );
        desk.click_left("+");
        desk.type_in_library("Palette name", name);
        desk.click_left("Save");
        assert_eq!(desk.app.palettes.saved[name], inks);
        assert_eq!(desk.app.store.active.params, before);
        desk.click_left("Current image");
    }
}

#[test]
fn palette_grid_preserves_adjustments() {
    let mut desk = Desk::new();
    desk.app.store.active.params.size = 6.;
    let before = desk.app.store.active.params.clone();
    desk.click_left("Palettes");
    let divider = pos2(244., 340.);
    desk.draw(vec![Event::PointerMoved(divider)]);
    desk.press(divider, true);
    let narrow = pos2(218., 340.);
    desk.draw(vec![Event::PointerMoved(narrow)]);
    desk.press(narrow, false);
    let rows = desk.draw(vec![]);
    assert!(rows.iter().any(|t| t.0 == "Lava lamp"));
    assert!(!rows.iter().any(|(s, _)| matches!(
        s.as_str(),
        "Find a palette or ink count" | "‹" | "›" | "Choose a palette"
    )));
    let left = desk.left_text("Lava lamp");
    let right = desk.left_text("Neon kana");
    assert!(left.x < right.x && (left.y - right.y).abs() < 2.);
    assert_eq!(desk.app.store.active.params, before);
    desk.click_left("Lava lamp");
    assert_eq!(desk.app.store.active.params.mode, Mode::Indexed);
    assert_eq!(
        desk.app.store.active.params.palette.as_ref().unwrap().len(),
        4
    );
    assert_eq!(desk.app.store.active.params.size, 6.);
    assert_eq!(desk.app.store.active.undo.len(), 1);
    assert_eq!(desk.app.store.active.undo[0].value.params, before);
    desk.click_left("Current image");
    assert!(desk.app.store.active.params.palette.is_none());
}

fn picker_control(desk: &mut Desk, name: &str) -> Pos2 {
    desk.inspector_labels()
        .into_iter()
        .rfind(|(s, _)| s == name)
        .unwrap()
        .1
        .center()
}

#[test]
fn picker_popup_edits_tonal_ink_and_dismisses_outside() {
    let mut desk = Desk::new();
    let at = desk.inspector_label("Background").left_center() - vec2(18., 0.);
    desk.press(at, true);
    desk.press(at, false);
    desk.draw(vec![]);
    let before = desk.app.store.active.params.background;
    let at = picker_control(&mut desk, "Tones");
    desk.press(at, true);
    desk.press(at, false);
    desk.draw(vec![]);
    assert_eq!(desk.app.store.active.params.background, before);
    let point = at + vec2(0., 34.);
    desk.press(point, true);
    desk.press(point, false);
    assert_ne!(desk.app.store.active.params.background, before);
    let outside = desk.ctx.content_rect().center();
    desk.press(outside, true);
    desk.press(outside, false);
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Ink colour"));
}

#[test]
fn indexed_picker_floats_switches_inks_and_dismisses_without_moving_controls() {
    let mut desk = Desk::new();
    desk.app
        .choose_palette(Some(vec![Swatch::new([1, 2, 3]), Swatch::new([4, 5, 6])]));
    desk.app.refresh();
    desk.settle();
    let image_y = |desk: &mut Desk| desk.inspector_label("Image").top();
    let before = image_y(&mut desk);
    let edits = desk.app.store.active.undo.len();
    for (index, hex) in [(0, "#010203"), (1, "#040506")] {
        desk.click_ink(index);
        assert_eq!(image_y(&mut desk), before);
        assert!(egui::Popup::is_any_open(&desk.ctx));
        assert!(desk.draw(vec![]).iter().any(|(s, _)| s == hex));
    }
    let outside = desk.ctx.content_rect().center();
    desk.press(outside, true);
    desk.press(outside, false);
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Ink colour"));
    desk.click_ink(1);
    assert!(egui::Popup::is_any_open(&desk.ctx));
    desk.key(Key::Escape);
    assert!(!egui::Popup::is_any_open(&desk.ctx));
    desk.click_ink(0);
    desk.click_ink(0);
    assert!(!egui::Popup::is_any_open(&desk.ctx));
    assert_eq!(desk.app.store.active.undo.len(), edits);
}

#[test]
fn indexed_picker_keeps_the_second_row_accessible() {
    let mut desk = Desk::new();
    desk.app
        .choose_palette(Some((0..12).map(|v| Swatch::new([v; 3])).collect()));
    desk.app.refresh();
    desk.settle();
    desk.click_ink(0);
    let at = desk.inspector_label("Palette").left_center() + vec2(14., 63.);
    desk.press(at, true);
    desk.press(at, false);
    desk.draw(vec![]);
    assert!(desk.app.selected.first().is_some_and(|i| *i > 0));
    assert!(egui::Popup::is_any_open(&desk.ctx));
}

#[test]
fn adding_an_indexed_ink_opens_its_picker() {
    let mut desk = Desk::new();
    desk.app
        .choose_palette(Some(vec![Swatch::new([0; 3]), Swatch::new([255; 3])]));
    desk.app.refresh();
    desk.settle();
    desk.click_ink(2);
    assert_eq!(desk.app.selected, [2]);
    let ink = &desk.app.store.active.params.palette.as_ref().unwrap()[2];
    let code = format!("#{}", hex(ink.print).to_uppercase());
    assert!(desk.draw(vec![]).iter().any(|(s, _)| *s == code));
}

#[test]
fn picker_samples_the_original_and_cancels_without_an_edit() {
    let mut desk = Desk::new();
    let inks = vec![Swatch::new([0; 3]), Swatch::new([255; 3])];
    desk.app.choose_palette(Some(inks.clone()));
    desk.app.refresh();
    desk.settle();
    desk.click_ink(0);
    let source = desk.app.doc().unwrap().source.clone();
    let (w, h) = source.raster_size();
    let expected = source.rgb_at(w / 2, h / 2).map(|v| v.round() as u8);
    let before = desk.app.store.active.undo.len();
    desk.open_controls("Sample");
    assert_eq!(desk.app.palettes.sampling, Some(0));
    desk.key(Key::Escape);
    assert!(desk.app.palettes.sampling.is_none());
    assert_eq!(desk.app.store.active.undo.len(), before);
    desk.app.view = Some((1.5, Vec2::INFINITY));
    desk.draw(vec![]);
    let at = desk.image_rect.unwrap().center();
    desk.open_controls("Sample");
    desk.press(at, true);
    desk.press(at, false);
    assert!(desk.app.palettes.sampling.is_none());
    assert_eq!(
        desk.app.store.active.params.palette.as_ref().unwrap()[0].print,
        expected
    );
    assert_eq!(desk.app.store.active.undo.len(), before + 1);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params.palette, Some(inks));
}

#[test]
fn picker_edits_the_selected_ink_in_all_three_views() {
    let mut desk = Desk::new();
    desk.app
        .choose_palette(Some(vec![Swatch::new([255, 0, 0]), Swatch::new([0; 3])]));
    desk.app.refresh();
    desk.settle();
    desk.click_ink(0);
    let click = |desk: &mut Desk, at| {
        desk.press(at, true);
        desk.press(at, false);
        desk.draw(vec![]);
    };
    let current = |desk: &Desk| desk.app.store.active.params.palette.as_ref().unwrap()[0].print;
    let spectrum = picker_control(&mut desk, "Spectrum");
    let tones = picker_control(&mut desk, "Tones");
    let rgb = picker_control(&mut desk, "RGB");
    assert!(spectrum.x < tones.x && tones.x < rgb.x);
    click(&mut desk, tones + vec2(0., 60.));
    let [red, green, blue] = current(&desk);
    assert!(red > green && red < 255 && green > 0 && blue == green);
    click(&mut desk, rgb);
    desk.key(Key::Escape);
    desk.click_ink(0);
    let at = picker_control(&mut desk, "B");
    click(&mut desk, at + vec2(45., 0.));
    let changed = current(&desk);
    assert_eq!(&changed[..2], &[red, green]);
    assert_ne!(changed[2], blue);
    click(&mut desk, tones);
    assert_eq!(current(&desk), changed);
    click(&mut desk, tones + vec2(0., 28.));
    assert_ne!(current(&desk), changed);
    assert_eq!(
        desk.app.store.active.params.palette.as_ref().unwrap()[1],
        Swatch::new([0; 3])
    );
}

#[test]
fn tones_preserves_lightness_and_colours_neutral_inks() {
    use halfgrain::engine::oklch;

    let mut desk = Desk::new();
    let original = [115; 3];
    desk.app
        .choose_palette(Some(vec![Swatch::new(original), Swatch::new([0; 3])]));
    desk.app.refresh();
    desk.settle();
    desk.click_ink(0);
    let tab = picker_control(&mut desk, "Tones");
    desk.press(tab, true);
    desk.press(tab, false);
    let centre = picker_control(&mut desk, "Tones");
    let current = |desk: &Desk| desk.app.store.active.params.palette.as_ref().unwrap()[0].print;
    assert_eq!(current(&desk), original);
    let lightness = oklch(original)[0];
    let start = centre + vec2(-70., 35.);
    let end = centre + vec2(68., 81.);
    desk.draw(vec![
        Event::ModifiersChanged(Modifiers::SHIFT),
        Event::PointerMoved(start),
        Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::SHIFT,
        },
    ]);
    let first = current(&desk);
    desk.draw(vec![Event::PointerMoved(end)]);
    desk.draw(vec![Event::PointerButton {
        pos: end,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::SHIFT,
    }]);
    let second = current(&desk);
    for colour in [first, second] {
        let [l, c, _] = oklch(colour);
        assert!((l - lightness).abs() < 0.003 && c > 0.04, "{colour:?}");
    }
    assert_ne!(first, second);
    desk.draw(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    let muted = centre + vec2(-80., 118.);
    desk.press(muted, true);
    desk.press(muted, false);
    let [l, c, _] = oklch(current(&desk));
    assert!((l - lightness).abs() < 0.003 && c < oklch(second)[1] * 0.5);
    let grey = centre + vec2(-126., 40.);
    desk.press(grey, true);
    desk.press(grey, false);
    let [r, g, b] = current(&desk);
    assert!(r == g && g == b && r > original[0]);
}

fn first_swatch(desk: &mut Desk) -> Pos2 {
    desk.inspector_label("Palette").left_center() + vec2(14., 30.)
}

fn click_swatch(desk: &mut Desk, pos: Pos2, button: egui::PointerButton, modifiers: Modifiers) {
    for pressed in [true, false] {
        desk.draw(vec![
            Event::ModifiersChanged(modifiers),
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            },
        ]);
    }
}

#[test]
fn merged_swatch_unlocks_all_member_sources() {
    use egui::PointerButton::{Primary, Secondary};
    let mut desk = Desk::new();
    let inks = [
        [22, 38, 82],
        [128, 45, 136],
        [238, 109, 52],
        [250, 231, 141],
    ]
    .map(Swatch::new);
    desk.app.choose_palette(Some(inks.to_vec()));
    desk.app.refresh();
    desk.settle();
    let first = first_swatch(&mut desk);
    let at = |i: usize| first + vec2(i as f32 * 33., 0.);
    for i in [0, 1, 3] {
        click_swatch(&mut desk, at(i), Primary, Modifiers::ALT);
    }
    for i in [0, 1] {
        click_swatch(&mut desk, at(i), Primary, Modifiers::SHIFT);
    }
    click_swatch(&mut desk, at(2), Primary, Modifiers::COMMAND);
    desk.settle();
    let params = &desk.app.store.active.params;
    assert_eq!(params.palette.as_ref().unwrap()[0].merged, Some(2));
    assert_eq!(params.palette.as_ref().unwrap()[1].merged, Some(2));
    let locks = params.locked.clone();
    assert_eq!(locks, [inks[0].source, inks[1].source, inks[3].source]);
    // Let the post-click tooltip delay pass before hovering the merged ink.
    for _ in 0..8 {
        desk.draw(vec![]);
    }
    desk.draw(vec![Event::PointerMoved(first)]);
    assert!((0..60).any(|_| desk.draw(vec![]).iter().any(|(s, _)| s == "Unlock")));
    click_swatch(&mut desk, first, Secondary, Modifiers::NONE);
    assert_eq!(desk.app.store.active.params.locked, locks);
    click_swatch(&mut desk, first, Primary, Modifiers::ALT);
    assert_eq!(desk.app.store.active.params.locked, [inks[3].source]);
    assert!(desk.app.store.active.params.palette.as_ref().unwrap()[2].off);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params.locked, locks);
}

#[test]
fn swatch_shortcuts_remove_merge_and_undo() {
    let mut desk = Desk::new();
    let inks = vec![Swatch::new([0; 3]), Swatch::new([255; 3])];
    desk.app.choose_palette(Some(inks.clone()));
    desk.app.refresh();
    desk.settle();
    let pos = first_swatch(&mut desk);
    use egui::PointerButton::{Primary, Secondary};
    click_swatch(&mut desk, pos, Primary, Modifiers::NONE);
    assert_eq!(desk.app.selected, [0]);
    assert!(desk.app.store.active.params.locked.is_empty());
    let labels = desk.draw(vec![]);
    assert!(labels.iter().any(|(s, _)| s == "Ink colour"));
    assert!(
        !labels
            .iter()
            .any(|(s, _)| matches!(s.as_str(), "Match" | "Print" | "Remove"))
    );
    click_swatch(&mut desk, pos, Primary, Modifiers::ALT);
    assert_eq!(desk.app.store.active.params.locked, [[0; 3]]);
    click_swatch(&mut desk, pos, Secondary, Modifiers::NONE);
    assert!(desk.app.store.active.params.palette.as_ref().unwrap()[0].off);
    click_swatch(&mut desk, pos + vec2(33., 0.), Secondary, Modifiers::NONE);
    assert!(!desk.app.store.active.params.palette.as_ref().unwrap()[1].off);
    click_swatch(&mut desk, pos, Secondary, Modifiers::NONE);
    assert_eq!(desk.app.store.active.params.palette.as_ref(), Some(&inks));
    click_swatch(&mut desk, pos, Primary, Modifiers::ALT);
    assert!(desk.app.store.active.params.locked.is_empty());
    click_swatch(&mut desk, pos, Secondary, Modifiers::ALT);
    assert!(desk.app.selected.is_empty());
    assert_eq!(
        desk.app.store.active.params.palette.as_deref(),
        Some(&inks[1..])
    );
    click_swatch(&mut desk, pos, Secondary, Modifiers::ALT);
    assert_eq!(
        desk.app.store.active.params.palette.as_deref(),
        Some(&inks[1..])
    );
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params.palette.as_ref(), Some(&inks));
    desk.settle();
    click_swatch(&mut desk, pos, Primary, Modifiers::SHIFT);
    assert!(!egui::Popup::is_any_open(&desk.ctx));
    click_swatch(&mut desk, pos + vec2(33., 0.), Primary, Modifiers::COMMAND);
    assert_eq!(
        desk.app.store.active.params.palette.as_ref().unwrap()[0].merged,
        Some(1)
    );
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params.palette, Some(inks));
}

#[test]
fn toggling_an_automatic_ink_keeps_the_colours_slider() {
    let mut desk = Desk::new();
    desk.app.choose_palette(None);
    desk.app.refresh();
    desk.settle();
    let label = desk
        .draw(vec![])
        .into_iter()
        .find(|(s, _)| s == "Colours")
        .unwrap()
        .1;
    let pos = label.left_center() + vec2(14., 30.);
    for off in [true, false] {
        let button = egui::PointerButton::Secondary;
        for pressed in [true, false] {
            desk.draw(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        desk.settle();
        assert!(desk.app.store.active.params.palette.is_none());
        assert_eq!(desk.app.extracted.as_ref().unwrap()[0].off, off);
        assert!(
            desk.draw(vec![])
                .iter()
                .any(|(s, r)| s == "Colours" && *r == label)
        );
    }
    let before = desk.app.store.active.params.colours;
    let (slider, _) = desk.row("Colours");
    desk.press(slider, true);
    desk.press(slider, false);
    desk.settle();
    assert_ne!(desk.app.store.active.params.colours, before);
    assert_eq!(
        desk.app.extracted.as_ref().unwrap().len(),
        desk.app.store.active.params.colours
    );
}

#[test]
fn locking_an_automatic_colour_keeps_the_palette() {
    let mut desk = Desk::new();
    desk.app.store.active.params.mode = Mode::Indexed;
    desk.app.refresh();
    desk.settle();
    let before = desk.app.extracted.clone().unwrap();
    desk.app.toggle_lock(before[4].source);
    desk.app.refresh();
    assert_eq!(desk.app.store.active.params.locked, [before[4].source]);
    assert!(
        desk.app.store.active.params.palette.is_none(),
        "still automatic"
    );
    desk.settle();
    assert_eq!(desk.app.extracted.as_ref(), Some(&before));
    for n in [2, 5, 20] {
        desk.app.store.active.params.colours = n;
        desk.app.refresh();
        desk.settle();
        let now = desk.app.extracted.clone().unwrap();
        assert_eq!(now.len(), n);
        assert!(now.contains(&before[4]));
    }
    let sum: f64 = desk.app.preview.coverage().iter().map(|c| c.share).sum();
    assert!((sum - 1.).abs() < 1e-9);
}

#[test]
fn automatic_ink_picker_keeps_slider_and_original_matches() {
    let mut desk = Desk::new();
    desk.app.choose_palette(None);
    desk.app.refresh();
    desk.settle();
    let before = desk.app.extracted.clone().unwrap();
    desk.click_ink(2);
    let tab = picker_control(&mut desk, "Tones");
    desk.press(tab, true);
    desk.press(tab, false);
    let at = picker_control(&mut desk, "Tones") + vec2(0., 30.);
    desk.press(at, true);
    desk.press(at, false);
    desk.settle();
    let mut expected = before.clone();
    expected[2].print = desk.app.extracted.as_ref().unwrap()[2].print;
    assert_ne!(expected[2].print, before[2].print);
    assert_eq!(desk.app.extracted.as_ref(), Some(&expected));
    assert!(desk.app.store.active.params.palette.is_none());
    let labels = desk.draw(vec![]);
    for name in ["Current image", "Colours"] {
        assert!(labels.iter().any(|(s, _)| s == name));
    }
    desk.app.step_history(Step::Back);
    desk.settle();
    assert_eq!(desk.app.extracted.as_ref(), Some(&before));
    desk.app.step_history(Step::Forward);
    desk.settle();
    assert_eq!(desk.app.extracted.as_ref(), Some(&expected));
    desk.app.palettes.sampling = Some(1);
    desk.app.sample_ink([28, 88, 163]);
    desk.app.refresh();
    desk.settle();
    expected[1].print = [28, 88, 163];
    assert_eq!(desk.app.extracted.as_ref(), Some(&expected));
    assert!(desk.app.store.active.params.palette.is_none());
    let original_count = desk.app.store.active.params.colours;
    desk.app.store.active.params.colours = original_count - 1;
    desk.app.refresh();
    desk.settle();
    let reduced = desk.app.extracted.as_ref().unwrap();
    assert_eq!(reduced.len(), original_count - 1);
    assert!(reduced.iter().any(|ink| ink.print != ink.source));
    desk.app.store.active.params.colours = original_count;
    desk.app.refresh();
    desk.settle();
    assert_eq!(desk.app.extracted.as_ref(), Some(&expected));
    desk.app.choose_palette(None);
    desk.app.refresh();
    desk.settle();
    assert_eq!(desk.app.extracted.as_ref(), Some(&before));
}

#[test]
fn arrows_browse_palette_rows_and_leave_text_edits_alone() {
    let mut desk = Desk::new();
    desk.click_left("Palettes");
    desk.click_left("Lava lamp");
    let group = &crate::palettes::collections()[0].palettes;
    for (key, index) in [
        (Key::ArrowRight, 1),
        (Key::ArrowDown, 3),
        (Key::ArrowLeft, 2),
        (Key::ArrowUp, 0),
    ] {
        desk.key(key);
        assert_eq!(
            desk.app.store.active.params.palette.as_ref(),
            Some(&group[index].1)
        );
    }
    desk.click_left("+");
    desk.type_in_library("Palette name", "Proof");
    desk.key(Key::ArrowRight);
    assert_eq!(
        desk.app.store.active.params.palette.as_ref(),
        Some(&group[0].1)
    );
}

#[test]
fn saved_palette_arrows_cross_into_presets_and_removal_keeps_current_inks() {
    let mut desk = Desk::new();
    let inks = vec![Swatch::new([1; 3]), Swatch::new([192; 3])];
    desk.app.palettes.saved.insert("Proof".into(), inks.clone());
    desk.click_left("Palettes");
    desk.app
        .palettes
        .saved
        .insert("Study".into(), vec![Swatch::new([90; 3])]);
    let proof = desk.left_text("Proof");
    let study = desk.left_text("Study");
    assert!(proof.x < study.x && (proof.y - study.y).abs() < 2.);
    desk.click_left("Proof");
    assert_eq!(desk.app.store.active.params.palette.as_ref(), Some(&inks));
    desk.key(Key::ArrowDown);
    assert_eq!(
        desk.app.store.active.params.palette.as_ref(),
        Some(&crate::palettes::collections()[0].palettes[0].1)
    );
    desk.key(Key::ArrowUp);
    assert_eq!(desk.app.store.active.params.palette.as_ref(), Some(&inks));
    for name in ["Study", "Proof"] {
        let pos = desk.left_text(name);
        for pressed in [true, false] {
            desk.draw(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        desk.draw(vec![]);
        let at = desk
            .draw(vec![])
            .into_iter()
            .find(|(text, _)| text == "Remove palette")
            .unwrap()
            .1
            .center();
        desk.press(at, true);
        desk.press(at, false);
        assert!(!desk.app.palettes.saved.contains_key(name));
        assert_eq!(desk.app.store.active.params.palette.as_ref(), Some(&inks));
    }
}

#[test]
fn palette_name_is_inline_and_keyboard_operable() {
    let mut desk = Desk::new();
    desk.click_left("Palettes");
    desk.click_left("Lava lamp");
    desk.key(Key::ArrowUp);
    assert!(desk.app.store.active.params.palette.is_none());
    desk.key(Key::ArrowDown);
    let inks = desk.app.store.active.params.palette.clone().unwrap();
    desk.click_left("My palettes");
    desk.click_left("+");
    desk.draw(vec![Event::Text("Draft".into())]);
    assert_eq!(desk.app.palettes.name.as_deref(), Some("Draft"));
    desk.key(Key::Escape);
    assert!(desk.app.palettes.name.is_none());
    assert!(desk.app.palettes.saved.is_empty());
    desk.click_left("+");
    desk.draw(vec![Event::Text("Proof".into())]);
    desk.key(Key::Enter);
    assert_eq!(desk.app.palettes.saved["Proof"], inks);
    assert!(desk.app.palettes.name.is_none());
}

#[test]
fn palette_browser_file_menu_fits_beside_save_in_a_narrow_panel() {
    let mut d = Desk::new();
    d.click_left("Palettes");
    let divider = pos2(244., 340.);
    d.draw(vec![Event::PointerMoved(divider)]);
    d.press(divider, true);
    d.draw(vec![Event::PointerMoved(pos2(218., 340.))]);
    d.press(pos2(218., 340.), false);
    let at = d.left_text("+") - vec2(30., 0.);
    d.press(at, true);
    d.press(at, false);
    d.draw(vec![]);
    let menu = d.draw(vec![]);
    for label in ["Import palette…", "Export palette…"] {
        assert!(
            menu.iter().any(|(s, r)| s == label && r.left() < 245.),
            "Missing {label}"
        );
    }
    assert!(d.app.palettes.name.is_none());
}

#[test]
fn palette_drafts_leave_animation_active_on_cancel_and_apply() {
    let mut d = Desk::new();
    d.app.choose_palette(Some(
        [[36, 71, 108], [232, 103, 55]].map(Swatch::new).to_vec(),
    ));
    d.app.refresh();
    let mut other = d.app.store.active.params.clone();
    other.invert = !other.invert;
    let key = d.app.add_variation("Inverted", other).unwrap();
    d.app.add_to_timeline(key);
    d.app.studio.player.seek(12);
    d.app.request_preview();
    d.settle();
    let before = d.app.doc().unwrap().book.timeline.clone();
    assert!(d.app.previewing_variations());
    let texture = d.app.preview.frame().unwrap().texture.id();
    open_palette_adjustments(&mut d, "Custom");
    assert!(d.app.previewing_variations());
    assert_eq!(d.app.preview.frame().unwrap().texture.id(), texture);
    rotate_palette_hue(&mut d);
    assert!(d.app.previewing_variations());
    assert_ne!(d.app.preview.frame().unwrap().texture.id(), texture);
    d.open_controls("Cancel");
    d.settle();
    assert!(d.app.previewing_variations());
    assert_eq!(d.app.studio.player.frame, 12);
    assert_eq!(d.app.preview.frame().unwrap().texture.id(), texture);
    assert_eq!(d.app.doc().unwrap().book.timeline, before);

    let original = d.app.store.active.params.palette.clone();
    open_palette_adjustments(&mut d, "Custom");
    rotate_palette_hue(&mut d);
    d.open_controls("Apply");
    d.settle();
    assert_ne!(d.app.store.active.params.palette, original);
    assert_eq!(
        d.app
            .variation_frame()
            .unwrap()
            .single_look()
            .unwrap()
            .palette,
        original
    );
    assert_eq!(d.app.studio.player.frame, 12);
    assert_eq!(d.app.doc().unwrap().book.timeline, before);
}

#[test]
fn palette_saving_reserves_unreadable_names_for_click_and_return() {
    for (name, enter) in [("Proof", false), ("Proof", true), ("Print", false)] {
        let mut desk = Desk::new();
        desk.app.palettes.saved = read_palettes(r#"{"Proof":{"future":1}}"#);
        desk.click_left("Palettes");
        desk.click_left("Lava lamp");
        desk.click_left("+");
        desk.type_in_library("Palette name", name);
        if enter {
            desk.key(Key::Enter);
        } else {
            desk.click_left("Save");
        }

        let saved = desk.app.palettes.saved.write().unwrap();
        let data: serde_json::Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(data["Proof"], serde_json::json!({"future":1}));
        if name == "Print" {
            assert_eq!(
                data[name],
                serde_json::json!(desk.app.store.active.params.palette)
            );
        } else {
            assert_eq!(desk.app.palettes.name.as_deref(), Some("Proof"));
        }
    }
}
