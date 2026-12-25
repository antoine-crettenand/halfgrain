use super::*;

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
    let tabs = desk.draw(vec![]);
    let at = tabs
        .iter()
        .find(|(name, _)| name == "Swatches")
        .unwrap()
        .1
        .center();
    desk.press(at, true);
    desk.press(at, false);
    desk.draw(vec![]);
    let before = desk.app.store.active.params.background;
    let chip = at + vec2(0., 34.);
    desk.press(chip, true);
    desk.press(chip, false);
    assert_ne!(desk.app.store.active.params.background, before);
    let outside = desk.ctx.content_rect().center();
    desk.press(outside, true);
    desk.press(outside, false);
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Swatches"));
}

#[test]
fn picker_samples_the_original_and_cancels_without_an_edit() {
    let mut desk = Desk::new();
    let inks = vec![Swatch::new([0; 3]), Swatch::new([255; 3])];
    desk.app.choose_palette(Some(inks.clone()));
    desk.app.selected = vec![0];
    desk.app.refresh();
    desk.settle();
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
    desk.app.selected = vec![0];
    desk.app.refresh();
    desk.settle();
    let tab = |desk: &mut Desk, name: &str| {
        desk.draw(vec![])
            .into_iter()
            .rfind(|(s, r)| s == name && r.left() > 1000.)
            .unwrap()
            .1
            .center()
    };
    let click = |desk: &mut Desk, at| {
        desk.press(at, true);
        desk.press(at, false);
        desk.draw(vec![]);
    };
    let current = |desk: &Desk| desk.app.store.active.params.palette.as_ref().unwrap()[0].print;
    let rgb = tab(&mut desk, "RGB");
    click(&mut desk, rgb + vec2(0., 60.));
    let [red, green, blue] = current(&desk);
    assert!(red > green && red < 255 && green > 0 && blue == green);
    click(&mut desk, rgb);
    let at = tab(&mut desk, "B");
    click(&mut desk, at + vec2(45., 0.));
    let changed = current(&desk);
    assert_eq!(&changed[..2], &[red, green]);
    assert_ne!(changed[2], blue);
    let swatches = tab(&mut desk, "Swatches");
    click(&mut desk, swatches);
    click(&mut desk, swatches + vec2(0., 28.));
    assert_ne!(current(&desk), changed);
    assert_eq!(
        desk.app.store.active.params.palette.as_ref().unwrap()[1],
        Swatch::new([0; 3])
    );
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
    desk.app.selected = vec![2];
    desk.open_controls("Swatches");
    let at = desk
        .draw(vec![])
        .into_iter()
        .find(|(s, _)| s == "Swatches")
        .unwrap()
        .1
        .center()
        + vec2(0., 30.);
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
