use super::*;

fn split_pair_button(desk: &mut Desk, side: &str, role: &str) -> Pos2 {
    let labels = desk.draw(vec![]);
    let y = labels
        .iter()
        .rfind(|(t, r)| t == side && r.left() > 1000.)
        .unwrap()
        .1
        .center()
        .y;
    labels
        .iter()
        .find(|(t, r)| t == role && r.left() > 1000. && (r.center().y - y).abs() < 3.)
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
    desk.open_controls("Split by tone");
    let row_count = |desk: &mut Desk, label: &str| {
        desk.draw(vec![])
            .iter()
            .filter(|(t, r)| t == label && r.left() > 1000.)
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
}

#[test]
fn tonal_split_has_independent_pickers_and_a_single_paper() {
    let mut desk = Desk::new();
    desk.open_controls("Split by tone");
    desk.app.select_pattern(Algorithm::Ascii);
    desk.open_controls("Highlights");
    desk.app.select_pattern(Algorithm::MosaicRound);
    let labels = desk.draw(vec![]);
    assert_eq!(labels.iter().filter(|(s, _)| s == "Paper").count(), 1);
    assert!(!labels.iter().any(|(s, _)| s == "Inks"));
    let at = labels
        .iter()
        .rfind(|(s, r)| s == "Shadows" && r.left() > 1000.)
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
        let has = |labels: &[(String, Rect)], name: &str| {
            labels.iter().any(|(t, r)| t == name && r.left() > 1000.)
        };
        let labels = desk.draw(vec![]);
        assert!(has(&labels, "Ink") && has(&labels, "Paper"));
        for name in ["Inks", "Midtones", "Spread", "Steps per channel"] {
            assert!(!has(&labels, name), "{name}");
        }
        desk.open_controls(if indexed { "Indexed" } else { "Tonal" });
        let menu = desk.draw(vec![]);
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
    let labels = desk.draw(vec![]);
    let centre = |name: &str| {
        labels
            .iter()
            .find(|(s, r)| s == name && r.left() > 1000.)
            .unwrap()
            .1
            .center()
    };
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
    desk.open_controls("Split by tone");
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
    desk.open_controls("Split by tone");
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
fn colour_mode_menu_places_indexed_spread_before_the_palette() {
    let mut desk = Desk::new();
    desk.open_controls("Tonal");
    desk.open_controls("Indexed");
    assert_eq!(desk.app.store.active.params.mode, Mode::Indexed);
    let labels = desk.draw(vec![]);
    let row = |name: &str| {
        labels
            .iter()
            .find(|(s, r)| s == name && r.left() > 1000.)
            .unwrap()
            .1
    };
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
fn rgb_and_cmyk_show_only_their_own_colour_controls() {
    let mut desk = Desk::new();
    desk.open_controls("Tonal");
    desk.open_controls("RGB");
    let labels = desk.draw(vec![]);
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
            .find(|(s, r)| {
                s == &level.to_string() && r.left() > 1000. && (r.center().y - y).abs() < 4.
            })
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
        let labels = desk.draw(vec![]);
        let has = |name: &str| labels.iter().any(|(s, r)| s == name && r.left() > 1000.);
        assert!(!has("Colour laboratory…"));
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
        let labels = desk.draw(vec![]);
        let y = labels
            .iter()
            .find(|(s, r)| s == "Inks" && r.left() > 1000.)
            .unwrap()
            .1
            .center()
            .y;
        let at = labels
            .iter()
            .find(|(s, r)| s == &n.to_string() && r.left() > 1000. && (r.center().y - y).abs() < 4.)
            .unwrap()
            .1
            .center();
        desk.press(at, true);
        desk.press(at, false);
        let labels = desk.draw(vec![]);
        let has = |name: &str| labels.iter().any(|(s, r)| s == name && r.left() > 1000.);
        assert!(!has("Colour laboratory…"));
        assert_eq!(has("Midtones"), n == 3);
        assert_eq!(has("Shadows"), n > 1);
        assert!(has(if n == 1 { "Ink" } else { "Highlights" }));
        let bounds = |name: &str| {
            labels
                .iter()
                .find(|(s, r)| s == name && r.left() > 1000.)
                .unwrap()
                .1
        };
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
        let labels = desk.draw(vec![]);
        assert!(
            labels
                .iter()
                .any(|(s, r)| s == "Palette" && r.left() > 1000.)
        );
        assert!(!labels.iter().any(|(s, r)| r.left() > 1000.
            && matches!(s.as_str(), "Palette name" | "Save" | "Match" | "From file…")));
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
    assert_eq!(desk.app.store.active.undo[0].value, before);
    desk.click_left("Current image");
    assert!(desk.app.store.active.params.palette.is_none());
}

fn picker_control(desk: &mut Desk, name: &str) -> Pos2 {
    desk.draw(vec![])
        .into_iter()
        .rfind(|(s, r)| s == name && r.left() > 1000.)
        .unwrap()
        .1
        .center()
}

#[test]
fn picker_popup_edits_tonal_ink_and_dismisses_outside() {
    let mut desk = Desk::new();
    let labels = desk.draw(vec![]);
    let at = labels
        .iter()
        .find(|(name, r)| name == "Background" && r.left() > 1000.)
        .unwrap()
        .1
        .left_center()
        - vec2(18., 0.);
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
    let image_y = |desk: &mut Desk| {
        desk.draw(vec![])
            .into_iter()
            .find(|(label, r)| label == "Image" && r.left() > 1000.)
            .unwrap()
            .1
            .top()
    };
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
    let at = desk
        .draw(vec![])
        .into_iter()
        .find(|(s, r)| s == "Palette" && r.left() > 1000.)
        .unwrap()
        .1
        .left_center()
        + vec2(14., 63.);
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

#[test]
fn swatch_shortcuts_remove_merge_and_undo() {
    let mut desk = Desk::new();
    let inks = vec![Swatch::new([0; 3]), Swatch::new([255; 3])];
    desk.app.choose_palette(Some(inks.clone()));
    desk.app.refresh();
    desk.settle();
    let pos = desk
        .draw(vec![])
        .into_iter()
        .find(|(s, r)| s == "Palette" && r.left() > 1000.)
        .unwrap()
        .1
        .left_center()
        + vec2(14., 30.);
    use egui::PointerButton::{Primary, Secondary};
    let click = |desk: &mut Desk, pos, button, modifiers| {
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
    };
    click(&mut desk, pos, Primary, Modifiers::NONE);
    assert_eq!(desk.app.selected, [0]);
    assert!(desk.app.store.active.params.locked.is_empty());
    let labels = desk.draw(vec![]);
    assert!(labels.iter().any(|(s, _)| s == "Ink colour"));
    assert!(
        !labels
            .iter()
            .any(|(s, _)| matches!(s.as_str(), "Match" | "Print" | "Remove"))
    );
    click(&mut desk, pos, Primary, Modifiers::ALT);
    assert_eq!(desk.app.store.active.params.locked, [[0; 3]]);
    click(&mut desk, pos, Secondary, Modifiers::NONE);
    assert!(desk.app.store.active.params.palette.as_ref().unwrap()[0].off);
    click(&mut desk, pos + vec2(33., 0.), Secondary, Modifiers::NONE);
    assert!(!desk.app.store.active.params.palette.as_ref().unwrap()[1].off);
    click(&mut desk, pos, Secondary, Modifiers::NONE);
    assert_eq!(desk.app.store.active.params.palette.as_ref(), Some(&inks));
    click(&mut desk, pos, Primary, Modifiers::ALT);
    assert!(desk.app.store.active.params.locked.is_empty());
    click(&mut desk, pos, Secondary, Modifiers::ALT);
    assert!(desk.app.selected.is_empty());
    assert_eq!(
        desk.app.store.active.params.palette.as_deref(),
        Some(&inks[1..])
    );
    click(&mut desk, pos, Secondary, Modifiers::ALT);
    assert_eq!(
        desk.app.store.active.params.palette.as_deref(),
        Some(&inks[1..])
    );
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params.palette.as_ref(), Some(&inks));
    desk.settle();
    click(&mut desk, pos, Primary, Modifiers::SHIFT);
    assert!(!egui::Popup::is_any_open(&desk.ctx));
    click(&mut desk, pos + vec2(33., 0.), Primary, Modifiers::COMMAND);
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
    let sum: f64 = desk.app.coverage.iter().map(|c| c.share).sum();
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
