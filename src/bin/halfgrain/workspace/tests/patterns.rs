use super::*;
use halfgrain::params::SplitKind;

fn click_lock(desk: &mut Desk, name: &str) {
    let r = desk.inspector_label(name);
    let at = pos2(r.left() + widgets::LABEL - 11., r.center().y);
    desk.press(at, true);
    desk.press(at, false);
}

#[test]
fn pattern_hints_follow_the_preview_and_the_hovered_option() {
    let mut desk = Desk::new();
    let hover = |desk: &mut Desk, at: Pos2, expected: &str| {
        desk.draw(vec![Event::PointerMoved(at)]);
        assert!(
            (0..60).any(|_| desk.draw(vec![]).iter().any(|(s, _)| s == expected)),
            "Missing tooltip at {at:?} for {expected}"
        );
    };

    desk.app.select_pattern(Algorithm::FastFloyd);
    desk.app.select_pattern(Algorithm::Jarvis);
    desk.app.refresh();
    desk.settle();
    let atkinson = desk.left_text("Atkinson");
    hover(&mut desk, atkinson, catalogue::hint(Algorithm::Atkinson));
    let floyd = desk.left_text("Floyd–Steinberg");
    hover(&mut desk, floyd, catalogue::hint(Algorithm::FastFloyd));
    let header = desk.inspector_label("Pattern").center();
    hover(&mut desk, header, catalogue::hint(Algorithm::Jarvis));
    desk.open_controls("Jarvis");
    let stucki = desk.inspector_label("Stucki").center();
    hover(&mut desk, stucki, catalogue::hint(Algorithm::Stucki));
    assert_eq!(desk.app.active_algorithm(), Algorithm::Jarvis);

    desk.key(Key::Escape);
    desk.app.select_pattern(Algorithm::Lines45);
    desk.app.refresh();
    desk.settle();
    let flat = desk.inspector_label("0°").center();
    hover(&mut desk, flat, catalogue::hint(Algorithm::LinesFlat));
    assert_eq!(desk.app.active_algorithm(), Algorithm::Lines45);
    desk.app.store.active.params.pixel = 25.;
    let warning = desk.inspector_label("Too coarse").center();
    hover(
        &mut desk,
        warning,
        "Lower Pixel size or increase pattern spacing to reveal the pattern.",
    );
}

#[test]
fn active_split_disables_overprint_until_the_split_is_turned_off() {
    for (kind, dark, light) in [
        ("Tone", Algorithm::FloydSteinberg, Algorithm::Atkinson),
        ("Tone", Algorithm::Ascii, Algorithm::Bayer4),
        ("Tone", Algorithm::Ascii, Algorithm::Braille),
        ("Detail", Algorithm::Ascii, Algorithm::Braille),
    ] {
        let mut desk = Desk::new();
        desk.open_controls(kind);
        desk.app.select_pattern(dark);
        desk.open_controls(if kind == "Tone" {
            "Highlights"
        } else {
            "Detailed"
        });
        desk.app.select_pattern(light);
        desk.app.store.active.params.split.point = 62.;
        desk.app.refresh();
        desk.settle();
        let before = desk.app.store.active.params.clone();
        let history = desk.app.store.active.undo.len();
        desk.open_controls("Tonal");
        desk.open_controls("Overprint");
        desk.key(Key::Escape);
        desk.app.set_colour_mode(Mode::Overprint);
        assert_eq!(desk.app.store.active.params, before);
        assert_eq!(desk.app.active_algorithm(), light);
        assert_eq!(desk.app.store.active.undo.len(), history);
        desk.open_controls("Off");
        desk.open_controls("Tonal");
        desk.open_controls("Overprint");
        assert_eq!(desk.app.store.active.params.mode, Mode::Overprint);
        desk.open_controls("Overprint");
        desk.open_controls("Tonal");
        assert!(!desk.app.store.active.params.split_enabled());
        desk.open_controls(kind);
        assert_eq!(desk.app.store.active.params.split, before.split);
    }
}

#[test]
fn leaving_overprint_restores_a_suspended_split() {
    let mut desk = Desk::new();
    desk.open_controls("Tone");
    desk.open_controls("Highlights");
    desk.click_left("Atkinson");
    let (_, number) = desk.row("Split point");
    desk.type_into(number, "63");
    desk.key(Key::Enter);
    desk.open_controls("Advanced");
    let (_, number) = desk.row("Softness");
    desk.type_into(number, "23");
    desk.key(Key::Enter);
    let split = desk.app.store.active.params.split.clone();
    assert_eq!((split.point, split.softness), (63., 23.));
    desk.load_suspended_split();
    for ink in ["Ink 1", "Ink 2"] {
        desk.open_controls(ink);
        let labels = desk.draw(vec![]);
        for name in [
            "Split by",
            "Detail",
            "Sensitivity",
            "Smooth",
            "Detailed",
            "Shadows",
            "Highlights",
            "Split point",
            "Softness",
        ] {
            assert!(
                !labels.iter().any(|(t, _)| t == name),
                "{name} visible on {ink}"
            );
        }
    }
    desk.click_left("Jarvis");
    desk.open_controls("Ink 1");
    desk.click_left("Bayer");
    assert_eq!(desk.app.active_algorithm(), Algorithm::Bayer4);
    assert_eq!(desk.app.store.active.params.split, split);
    desk.open_controls("Overprint");
    desk.open_controls("RGB");
    assert_eq!(desk.app.active_algorithm(), Algorithm::FloydSteinberg);
    assert_eq!(desk.app.store.active.params.split, split);
    assert!(desk.draw(vec![]).iter().any(|(t, _)| t == "Split point"));
    desk.open_controls("Highlights");
    assert_eq!(desk.app.active_algorithm(), Algorithm::Atkinson);
}

#[test]
fn detail_and_tone_keep_their_thresholds_and_share_the_selected_pattern_and_locks() {
    let mut desk = Desk::new();
    desk.app.store.active.params.size = 4.;
    click_lock(&mut desk, "Pixel size");
    desk.open_controls("Detail");
    let labels = desk.draw(vec![]);
    for name in ["Smooth", "Detailed", "Sensitivity"] {
        assert!(labels.iter().any(|(t, _)| t == name));
    }
    for name in ["Shadows", "Highlights", "Split point", "Softness"] {
        assert!(!labels.iter().any(|(t, _)| t == name));
    }
    desk.open_controls("Detailed");
    desk.click_left("Atkinson");
    let (_, number) = desk.row("Sensitivity");
    desk.type_into(number, "73");
    desk.key(Key::Enter);
    let before = desk.app.store.active.params.clone();
    assert_eq!(before.split.kind, SplitKind::Detail);
    assert_eq!(before.split.sensitivity, 73.);
    assert_eq!(before.pattern_for(0, true).size, 4.);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params.split.sensitivity, 50.);
    desk.app.step_history(Step::Forward);
    desk.open_controls("Detailed");
    desk.open_controls("Tone");
    assert_eq!(desk.app.active_algorithm(), Algorithm::Atkinson);
    assert_eq!(desk.app.store.active.params.split.point, 50.);
    let (_, number) = desk.row("Split point");
    desk.type_into(number, "28");
    desk.key(Key::Enter);
    desk.open_controls("Detail");
    assert_eq!(desk.app.active_algorithm(), Algorithm::Atkinson);
    let mut expected = before;
    expected.split.point = 28.;
    assert_eq!(desk.app.store.active.params, expected);
    let (_, number) = desk.row("Pixel size");
    desk.type_into(number, "6");
    desk.key(Key::Enter);
    assert_eq!(desk.app.store.active.params.size, 6.);
    desk.open_controls("Smooth");
    assert_eq!(desk.app.active_algorithm(), Algorithm::FloydSteinberg);
    desk.open_controls("Advanced");
    assert!(desk.draw(vec![]).iter().any(|(t, _)| t == "Softness"));
}

#[test]
fn choosing_a_palette_restores_the_split_and_its_locked_values() {
    let mut desk = Desk::new();
    desk.app.store.active.params.size = 4.;
    click_lock(&mut desk, "Pixel size");
    desk.open_controls("Tone");
    let split = desk.app.store.active.params.split.clone();
    desk.load_suspended_split();
    desk.open_controls("Ink 2");
    let (_, value) = desk.row("Pixel size");
    desk.type_into(value, "7");
    desk.key(Key::Enter);
    assert_eq!(desk.app.store.active.params.size, 7.);
    assert_eq!(desk.app.store.active.params.split, split);
    desk.click_left("Palettes");
    desk.click_left("Lava lamp");
    let p = &desk.app.store.active.params;
    assert_eq!(p.mode, Mode::Indexed);
    assert_eq!(p.size, 4.);
    assert_eq!(p.split, split);
    desk.open_controls("Highlights");
    desk.click_left("Atkinson");
    let p = &desk.app.store.active.params;
    assert_eq!(p.pattern_for(0, true).size, 4.);
    assert_eq!(p.size, 4.);
    desk.click_left("Palettes");
    desk.click_left("Neon kana");
    assert_eq!(desk.app.active_algorithm(), Algorithm::Atkinson);
}

#[test]
fn overprint_ink_locks_link_only_the_active_patterns_until_unlocked() {
    let mut desk = Desk::new();
    desk.open_controls("Tone");
    desk.open_controls("Highlights");
    desk.click_left("Atkinson");
    desk.open_controls("Off");
    let split = desk.app.store.active.params.split.clone();
    desk.open_controls("Tonal");
    desk.open_controls("Overprint");
    desk.open_controls("Ink 2");
    let (_, value) = desk.row("Pixel size");
    desk.type_into(value, "5");
    desk.key(Key::Enter);
    click_lock(&mut desk, "Pixel size");
    let p = &desk.app.store.active.params;
    assert_eq!(p.pattern_for(1, false).pixel, 5.);
    assert_eq!(p.size, 5.);
    assert_eq!(p.split, split);
    click_lock(&mut desk, "Pixel size");
    let (_, value) = desk.row("Pixel size");
    desk.type_into(value, "7");
    desk.key(Key::Enter);
    let p = &desk.app.store.active.params;
    assert_eq!(p.pattern_for(1, false).pixel, 7.);
    assert_eq!(p.size, 5.);
    assert_eq!(p.split, split);
}

#[test]
fn applying_a_complete_look_rebases_or_releases_links_as_one_edit() {
    use crate::patterns::Parameter::{Angle, Depth, Pixel, Size};
    for (mode, split) in [
        (Mode::Tonal, Some(SplitKind::Tone)),
        (Mode::Tonal, Some(SplitKind::Detail)),
        (Mode::Overprint, None),
    ] {
        let mut desk = Desk::new();
        let app = &mut desk.app;
        app.store.active.params.size = 6.;
        let old = app.store.active.params.clone();
        let original = HashMap::from([(Pixel, 6.), (Size, 3.), (Angle, 18.), (Depth, -23.)]);
        app.store.editing().unwrap().0.book.pattern_locks = original.clone();
        let locks = crate::history::HeldLocks::capture(app.doc().unwrap());
        let mut look = Params {
            mode,
            algorithm: Algorithm::Circle,
            pixel: 2.,
            size: 5.,
            angle: 12.,
            ..Default::default()
        };
        if let Some(kind) = split {
            look.split.enabled = true;
            look.split.kind = kind;
        }
        let second = Params {
            size: 4.,
            angle: 33.,
            ..look.clone()
        };
        look.set_pattern_for(usize::from(split.is_none()), split.is_some(), &second);
        app.apply_look(look.clone());
        app.finish_edits(&desk.ctx, old.clone(), Some(locks), false);
        let expected = HashMap::from([(Pixel, 2.), (Depth, -23.)]);
        assert_eq!(app.doc().unwrap().book.pattern_locks, expected);
        assert_eq!(app.store.active.params, look);
        app.step_history(Step::Back);
        assert_eq!(app.store.active.params, old);
        assert_eq!(app.doc().unwrap().book.pattern_locks, original);
        app.step_history(Step::Forward);
        assert_eq!(app.store.active.params, look);
        assert_eq!(app.doc().unwrap().book.pattern_locks, expected);
        if mode == Mode::Overprint {
            assert!(app.store.active.params.add_ink());
            app.sync_pattern_locks();
            assert_eq!(app.store.active.params.pattern_for(2, false).pixel, 2.);
            assert!(app.store.active.params.remove_ink(2));
        }
        app.select_pattern(Algorithm::Ellipse);
        let p = &app.store.active.params;
        assert_eq!(p.pixel, 2.);
        let other = p.pattern_for(usize::from(split.is_none()), split.is_some());
        assert_eq!((other.size, other.angle, other.pixel), (4., 33., 2.));
    }
}

#[test]
fn undoing_a_link_restores_independent_grids_and_redo_relinks_them() {
    use crate::patterns::Parameter::{Bleed, Pixel};
    for (mode, side) in [
        ("Detail", "Detailed"),
        ("Tone", "Highlights"),
        ("Overprint", "Ink 2"),
    ] {
        let mut desk = Desk::new();
        if mode == "Overprint" {
            desk.open_controls("Tonal");
        }
        desk.open_controls(mode);
        desk.open_controls(side);
        desk.click_left("Atkinson");
        let (_, number) = desk.row("Pixel size");
        desk.type_into(number, "6");
        desk.key(Key::Enter);
        let independent = desk.app.store.active.params.clone();
        assert_eq!(independent.size, 1.);
        let edits = desk.app.store.active.undo.len();
        click_lock(&mut desk, "Pixel size");
        let linked = desk.app.store.active.params.clone();
        assert_eq!(linked.size, 6.);
        click_lock(&mut desk, "Ink bleed");
        assert_eq!(desk.app.store.active.undo.len(), edits + 1);

        desk.app.step_history(Step::Back);
        assert_eq!(desk.app.store.active.params, independent);
        let locks = &desk.app.doc().unwrap().book.pattern_locks;
        assert!(!locks.contains_key(&Pixel), "{mode}");
        assert!(locks.contains_key(&Bleed));
        desk.app.step_history(Step::Forward);
        assert_eq!(desk.app.store.active.params, linked);
        assert_eq!(desk.app.doc().unwrap().book.pattern_locks[&Pixel], 6.);

        desk.app.step_history(Step::Back);
        desk.click_left("Jarvis");
        assert_eq!(desk.app.store.active.params.size, 1., "{mode}");
    }
}

#[test]
fn overprint_locks_follow_edits_from_either_ink_and_undo() {
    let mut desk = Desk::new();
    desk.app.store.active.params.size = 4.;
    click_lock(&mut desk, "Pixel size");
    desk.open_controls("Tonal");
    desk.open_controls("Overprint");
    assert_eq!(desk.app.store.active.params.pattern_for(1, false).pixel, 4.);
    for (ink, size) in [("Ink 1", 3.), ("Ink 2", 6.)] {
        desk.open_controls(ink);
        let (_, value) = desk.row("Pixel size");
        desk.type_into(value, &size.to_string());
        desk.key(Key::Enter);
        assert_eq!(desk.app.store.active.params.size, size);
        assert_eq!(
            desk.app.store.active.params.pattern_for(1, false).pixel,
            size
        );
    }
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params.size, 3.);
    desk.click_left("Atkinson");
    assert_eq!(desk.app.store.active.params.size, 3.);
    assert_eq!(desk.app.store.active.params.pattern_for(1, false).size, 3.);
}

#[test]
fn added_plates_inherit_locks_and_never_target_an_undone_ink() {
    let mut desk = Desk::new();
    let edge = pos2(desk.inspector_left() + 4., 300.);
    desk.press(edge, true);
    let narrow = edge + vec2(24., 0.);
    desk.draw(vec![Event::PointerMoved(narrow)]);
    desk.press(narrow, false);
    desk.draw(vec![]);
    let width = desk.app.workspace.fit_insets.y;
    assert_eq!(width, 300.);
    desk.app.store.active.params.size = 4.;
    click_lock(&mut desk, "Pixel size");
    desk.open_controls("Tonal");
    desk.open_controls("Overprint");
    desk.open_controls("+");
    desk.click_left("Atkinson");
    assert_eq!(desk.app.store.active.params.pattern_for(2, false).size, 4.);
    desk.open_controls("+");
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.pattern_target().plate, 2);
    assert_eq!(desk.app.active_algorithm(), Algorithm::Atkinson);
    desk.open_controls("+");
    desk.click_left("Jarvis");
    let (_, value) = desk.row("Pixel size");
    desk.type_into(value, "6");
    desk.key(Key::Enter);
    for i in 0..4 {
        let mut p = desk.app.store.active.params.pattern_for(i, false);
        assert_eq!(*crate::patterns::Parameter::Pixel.value(&mut p), 6.);
    }
    desk.open_controls("Pattern");
    desk.open_controls("Advanced");
    desk.open_controls("Ink 1");
    assert_eq!(desk.app.workspace.fit_insets.y, width);
    desk.open_controls("Remove ink");
    assert_eq!(desk.app.workspace.fit_insets.y, width);
    assert_eq!(desk.app.store.active.params.algorithm, Algorithm::Circle);
    assert_eq!(desk.app.pattern_target().plate, 2);
    assert_eq!(desk.app.active_algorithm(), Algorithm::Jarvis);
    desk.open_controls("Remove ink");
    assert_eq!(desk.app.store.active.params.algorithm, Algorithm::Atkinson);
    assert_eq!(desk.app.pattern_target().plate, 1);
    assert_eq!(desk.app.active_algorithm(), Algorithm::Jarvis);
    assert!(!desk.inspector_shows("Remove ink"));
}

#[test]
fn a_locked_grid_survives_editing_the_other_tone() {
    let mut desk = Desk::new();
    desk.app.store.active.params.size = 4.;
    click_lock(&mut desk, "Pixel size");
    desk.open_controls("Tone");
    let mut highlights = desk.app.store.active.params.pattern_for(0, true);
    assert_eq!(
        *crate::patterns::Parameter::Pixel.value(&mut highlights),
        4.
    );
    desk.open_controls("Highlights");
    desk.click_left("Atkinson");
    let params = &desk.app.store.active.params;
    assert_eq!(params.pattern_for(0, true).size, 4.);
    assert_eq!(params.size, 4.);
    let (_, value) = desk.row("Pixel size");
    desk.type_into(value, "6");
    desk.key(Key::Enter);
    assert_eq!(desk.app.store.active.params.size, 6.);
    desk.open_controls("Shadows");
    let (_, value) = desk.row("Pixel size");
    desk.type_into(value, "3");
    desk.key(Key::Enter);
    assert_eq!(desk.app.store.active.params.pattern_for(0, true).size, 3.);
}

#[test]
fn split_by_tone_targets_the_browser_without_recording_selection_changes() {
    let mut desk = Desk::new();
    desk.open_controls("Tone");
    let labels = desk.draw(vec![]);
    assert!(labels.iter().any(|(t, _)| t == "Split point"));
    assert!(!labels.iter().any(|(t, _)| t == "Softness"));
    let before = desk.app.store.active.params.clone();
    let edits = desk.app.store.active.undo.len();
    desk.open_controls("Highlights");
    assert_eq!(desk.app.store.active.params, before);
    assert_eq!(desk.app.store.active.undo.len(), edits);
    desk.click_left("Atkinson");
    assert_eq!(
        desk.app.store.active.params.algorithm,
        Algorithm::FloydSteinberg
    );
    assert_ne!(desk.app.store.active.params, before);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params, before);
    desk.open_controls("Advanced");
    assert!(desk.draw(vec![]).iter().any(|(t, _)| t == "Softness"));
    desk.open_controls("Off");
    assert!(!desk.draw(vec![]).iter().any(|(t, _)| t == "Split point"));
}

#[test]
fn overprint_inks_have_independent_patterns() {
    let mut desk = Desk::new();
    desk.open_controls("Tonal");
    desk.open_controls("Overprint");
    let before = desk.app.store.active.params.clone();
    desk.open_controls("Ink 2");
    assert_eq!(desk.app.store.active.params, before);
    desk.click_left("Jarvis");
    assert!(desk.draw(vec![]).iter().any(|(t, _)| t == "Zigzag"));
    let after = desk.app.store.active.params.clone();
    desk.open_controls("Ink 1");
    assert!(!desk.draw(vec![]).iter().any(|(t, _)| t == "Split point"));
    desk.open_controls("Ink 2");
    assert!(desk.draw(vec![]).iter().any(|(t, _)| t == "Zigzag"));
    assert_eq!(desk.app.store.active.params, after);
    let (_, value) = desk.row("Pixel size");
    desk.type_into(value, "4");
    desk.key(Key::Enter);
    let p = &desk.app.store.active.params;
    assert_eq!(p.pattern_for(1, false).size, 4.);
    assert_eq!(p.pattern_for(0, false), before.pattern_for(0, false));
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params, after);
    assert_eq!(desk.app.active_algorithm(), Algorithm::Jarvis);
}

#[test]
fn pattern_grid_is_direct_and_keyboard_accessible() {
    let mut desk = Desk::new();
    let labels = desk.draw(vec![]);
    for label in [
        "Find a pattern",
        "Gallery",
        "View",
        "‹",
        "›",
        "Reset all",
        "Reset",
    ] {
        assert!(!labels.iter().any(|(s, _)| s == label));
    }
    let divider = pos2(244., 340.);
    desk.draw(vec![Event::PointerMoved(divider)]);
    desk.press(divider, true);
    let narrow = pos2(218., 340.);
    desk.draw(vec![Event::PointerMoved(narrow)]);
    desk.press(narrow, false);
    let atkinson = desk.left_text("Atkinson");
    let floyd = desk.left_text("Floyd–Steinberg");
    assert!(
        atkinson.x > floyd.x && (atkinson.y - floyd.y).abs() < 2.,
        "{atkinson:?} {floyd:?}"
    );
    assert!(desk.app.store.active.undo.is_empty());
    desk.click_left("Jarvis");
    assert_eq!(desk.app.store.active.params.algorithm, Algorithm::Jarvis);
    desk.key(Key::ArrowRight);
    assert_eq!(
        desk.app.store.active.params.algorithm,
        Algorithm::Horizontal
    );
}

#[test]
fn wide_browser_navigates_across_sections_and_skips_closed_groups() {
    use Algorithm::*;
    let mut desk = Desk::new();
    desk.ctx
        .data_mut(|data| data.insert_persisted(egui::Id::unique(("fold", "Ordered")), false));
    desk.app.select_pattern(Atkinson);
    let mut draw = |down: bool| {
        let mut events = vec![Event::PointerMoved(pos2(50., 100.))];
        if down {
            events.push(Event::Key {
                key: Key::ArrowDown,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        let out = desk.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(336., 800.))),
                events,
                ..Default::default()
            },
            |ui| desk.app.sidebar(ui),
        );
        (desk.app.store.active.params.algorithm, out)
    };
    draw(false);
    let (_, out) = draw(false);
    let locate = |label: &str| {
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap()
    };
    let (left, jarvis) = (locate("Floyd–Steinberg"), locate("Jarvis"));
    assert!(jarvis.x > left.x && (jarvis.y - left.y).abs() < 2.);
    assert_eq!(draw(true).0, Circuit);
    draw(true);
    assert_eq!(desk.app.store.active.params.algorithm, GrainyDots);
}

#[test]
fn pattern_choices_follow_the_kernel_and_support_undo() {
    let mut desk = Desk::new();
    desk.click_left("Jarvis");
    desk.open_controls("Round");
    desk.open_controls("Zigzag");
    assert!(desk.app.store.active.params.round_dots && desk.app.store.active.params.serpentine);
    desk.app.step_history(Step::Back);
    assert!(desk.app.store.active.params.round_dots && !desk.app.store.active.params.serpentine);
    desk.app.select_pattern(Algorithm::Horizontal);
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Row direction"));
}

#[test]
fn kernel_selection_is_one_edit_and_returns_with_the_tile() {
    use Algorithm::*;
    let mut desk = Desk::new();
    desk.click_left("Jarvis");
    let before = desk.app.store.active.undo.len();
    for label in ["Jarvis", "Stucki"] {
        let at = desk
            .inspector_labels()
            .into_iter()
            .rfind(|(s, _)| s == label)
            .unwrap()
            .1
            .center();
        desk.press(at, true);
        desk.press(at, false);
        desk.draw(vec![]);
    }
    assert_eq!(desk.app.store.active.params.algorithm, Stucki);
    assert_eq!(desk.app.store.active.undo.len(), before + 1);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params.algorithm, Jarvis);
    desk.app.step_history(Step::Forward);
    assert_eq!(desk.app.store.active.params.algorithm, Stucki);
    desk.click_left("Atkinson");
    desk.click_left("Jarvis");
    assert_eq!(desk.app.store.active.params.algorithm, Stucki);
    desk.key(Key::ArrowRight);
    assert_eq!(desk.app.store.active.params.algorithm, Horizontal);
}

#[test]
fn switching_methods_preserves_independent_grids_and_shared_shapes() {
    use Algorithm::*;
    let mut desk = Desk::new();
    let app = &mut desk.app;
    for (fine, coarse) in [
        (Hatch, VariableHatch),
        (Stochastic, BlueNoise),
        (Xerox, XeroxGrain),
    ] {
        app.select_pattern(fine);
        app.store.active.params.size = 9.;
        app.store.active.params.pixel = 3.;
        app.select_pattern(coarse);
        app.store.active.params.size = 6.;
        app.select_pattern(fine);
        assert_eq!(
            (app.store.active.params.size, app.store.active.params.pixel),
            (9., 3.)
        );
        app.select_pattern(coarse);
        assert_eq!(app.store.active.params.size, 6.);
    }
    app.select_pattern(MosaicRound);
    app.store.active.params.size = 7.;
    app.select_pattern(MosaicBrick);
    assert_eq!(app.store.active.params.size, 7.);
    app.select_pattern(BeamModulation);
    app.store.active.params.depth = 77.;
    app.select_pattern(Beam);
    assert_eq!(app.store.active.params.depth, Params::default().depth);
    app.select_pattern(BeamModulation);
    assert_eq!(app.store.active.params.depth, 77.);
    app.select_pattern(Lines45);
    app.store.active.params.angle = 11.;
    app.store.active.params.size = 8.;
    app.store
        .editing()
        .unwrap()
        .0
        .book
        .pattern_locks
        .insert(crate::patterns::Parameter::Angle, 11.);
    app.select_pattern(LinesFlat);
    assert_eq!(
        (app.store.active.params.angle, app.store.active.params.size),
        (11., 8.)
    );
}

#[test]
fn advanced_controls_stay_out_of_the_way_until_needed() {
    let mut desk = Desk::new();
    desk.app.store.active.params.mode = Mode::Tonal;
    let before = desk.draw(vec![]);
    for name in [
        "Sharpen radius",
        "Hue",
        "Saturation",
        "Threshold",
        "Filter space",
        "Limits",
    ] {
        assert!(!before.iter().any(|t| t.0 == name));
    }
    desk.app.store.active.params.mode = Mode::Rgb;
    desk.open_controls("Colour");
    let image = desk.draw(vec![]);
    assert!(image.iter().any(|t| t.0 == "Hue"));
    assert!(image.iter().any(|t| t.0 == "Saturation"));
    desk.open_controls("Image");
    assert!(
        !desk
            .draw(vec![])
            .iter()
            .any(|t| t.0 == "Hue" || t.0 == "Saturation")
    );
    desk.open_controls("Image");
    desk.app.store.active.params.sharpen = 10.;
    assert!(!desk.draw(vec![]).iter().any(|t| t.0 == "Sharpen radius"));
    desk.open_controls("Pattern");
    desk.open_controls("Advanced");
    let after = desk.draw(vec![]);
    assert!(after.iter().any(|t| t.0 == "Hue"));
    assert!(after.iter().any(|t| t.0 == "Sharpen radius"));
    assert!(after.iter().any(|t| t.0 == "Filter space"));
    desk.open_controls("sRGB");
    assert!(!desk.app.store.active.params.linear_filters);
    desk.open_controls("Inverted");
    assert!(desk.app.store.active.params.invert);
    desk.open_controls("Output range");
    assert!(desk.draw(vec![]).iter().any(|t| t.0 == "Limits"));
}

#[test]
fn the_centre_marker_moves_the_rings() {
    let mut desk = Desk::new();
    desk.app.store.active.params.algorithm = Algorithm::Ripple;
    desk.app.refresh();
    desk.settle();
    let texts = desk.draw(vec![]);
    let shape = texts.iter().find(|t| t.0 == "Shape").unwrap().1.center();
    assert!(!texts.iter().any(|t| t.0 == "Centre X %"));
    desk.press(shape, true);
    desk.press(shape, false);
    let texts = desk.draw(vec![]);
    assert!(texts.iter().any(|t| t.0 == "Centre X %"));
    assert!(!texts.iter().any(|t| t.0 == "Arms"), "Spiral only");
    let left = texts.iter().find(|t| t.0 == "Palettes").unwrap().1.right();
    let right = texts.iter().find(|t| t.0 == "Ink bleed").unwrap().1.left();
    let top = 43.;
    let bottom = 849.;
    let middle = pos2((left + 28. + right - 14.) / 2., (top + bottom) / 2.);
    desk.press(middle, true);
    for k in 1..=4 {
        desk.draw(vec![Event::PointerMoved(
            middle + vec2(20., -10.) * k as f32,
        )]);
    }
    desk.press(middle + vec2(80., -40.), false);
    let shape = &desk.app.store.active.params.shape;
    assert!(shape.centre_x > 5. && shape.centre_y < -2., "{shape:?}");
    assert_eq!(desk.app.store.active.undo.len(), 1);
    assert!(desk.app.view.is_none(), "the canvas should not pan");
    desk.settle();
}

#[test]
fn dot_size_notes_point_out_problems() {
    let mut desk = Desk::new();
    desk.app.store.active.params.algorithm = Algorithm::Circle;
    let note = |desk: &mut Desk, size: f64, zoom: f32| {
        desk.app.store.active.params.size = size;
        desk.app.workspace.zoom = zoom;
        desk.app.refresh();
        desk.settle();
        desk.draw(vec![]);
        desk.draw(vec![])
            .into_iter()
            .map(|t| t.0)
            .find(|t| t.contains("px/dot"))
            .unwrap_or_default()
    };
    assert!(note(&mut desk, 6., 1.).ends_with("px/dot"));
}

#[test]
fn contour_density_limit_is_saved_per_ink() {
    let mut desk = Desk::new();
    desk.app.set_colour_mode(Mode::Overprint);
    desk.app.select_pattern(Algorithm::Contour);
    desk.open_controls("+");
    desk.app.select_pattern(Algorithm::Contour);
    assert!(!desk.inspector_shows("Density limit"));
    desk.open_controls("Advanced");
    desk.open_controls("Density limit");

    let mut saved = serde_json::to_value(&desk.app.store.active.params).unwrap();
    saved["shape"]
        .as_object_mut()
        .unwrap()
        .remove("density_limit");
    let restored: Params = serde_json::from_value(saved).unwrap();
    assert_eq!(restored.shape.density_limit, 0.);
    assert_eq!(restored.pattern_for(2, false).shape.density_limit, 1.);
    desk.open_controls("Ink 2");
    assert!(!desk.inspector_shows("Density limit"));
}

#[test]
fn indexed_halftone_sampling_is_remembered_and_undoable() {
    let mut desk = Desk::new();
    desk.app.store.active.params.mode = Mode::Indexed;
    desk.app.select_pattern(Algorithm::Circle);
    desk.app.refresh();
    desk.settle();
    assert!(!desk.app.store.active.params.cell_sampling);
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Sampling"));
    desk.open_controls("Advanced");
    desk.open_controls("Cell");
    assert!(desk.app.store.active.params.cell_sampling);
    desk.app.step_history(Step::Back);
    assert!(!desk.app.store.active.params.cell_sampling);
    desk.app.step_history(Step::Forward);
    assert!(desk.app.store.active.params.cell_sampling);
    desk.app.select_pattern(Algorithm::RoundDot);
    assert!(desk.draw(vec![]).iter().any(|(s, _)| s == "Sampling"));
    desk.app.select_pattern(Algorithm::Stochastic);
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Sampling"));
    desk.app.select_pattern(Algorithm::Diamond);
    assert!(desk.app.store.active.params.cell_sampling);
    desk.app.store.active.params.mode = Mode::Tonal;
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Sampling"));
}

#[test]
fn clearing_a_custom_screen_is_one_undoable_edit() {
    let mut desk = Desk::new();
    desk.app.store.active.params.algorithm = Algorithm::ThresholdMap;
    let map: halfgrain::params::ScreenMap =
        serde_json::from_str(r#"{"width":2,"height":2,"samples":[0,192,128,64]}"#).unwrap();
    desk.app.store.active.params.screen = Some(map.clone());
    desk.app.refresh();
    desk.settle();
    let before = desk.app.store.active.undo.len();
    let labels = desk.inspector_labels();
    assert!(labels.iter().any(|(s, _)| s == "2 × 2"));
    let clear = labels
        .iter()
        .find(|(s, _)| s == "Clear")
        .unwrap()
        .1
        .center();
    desk.press(clear, true);
    desk.press(clear, false);
    assert!(desk.app.store.active.params.screen.is_none());
    assert_eq!(desk.app.store.active.undo.len(), before + 1);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params.screen, Some(map));
}

#[test]
fn grouped_patterns_show_their_specific_controls() {
    let mut desk = Desk::new();
    for (algorithm, names) in [
        (Algorithm::Horizontal, ["Direction", "Weight"]),
        (Algorithm::Bayer4, ["Matrix", "Rotate 90°"]),
        (Algorithm::SkipNeighbours, ["Distance", "Pixel size"]),
        (Algorithm::BeamModulation, ["Orientation", "Waveform"]),
        (Algorithm::RoundDot, ["Screen", "Dot gain"]),
        (Algorithm::CustomAscii, ["Characters", "Font"]),
        (Algorithm::MatrixRain, ["Rain", "Trail"]),
    ] {
        desk.app.store.active.params.algorithm = algorithm;
        desk.app.refresh();
        desk.settle();
        if algorithm == Algorithm::MatrixRain {
            desk.open_controls("Behaviour");
        }
        let labels = desk.draw(vec![]);
        for name in names {
            assert!(
                labels.iter().any(|t| t.0.starts_with(name)),
                "{algorithm:?} missing {name}"
            );
        }
    }
}

#[test]
fn inline_locks_follow_available_controls() {
    use crate::patterns::Parameter;
    let mut desk = Desk::new();
    let before = desk.app.store.active.params.clone();
    click_lock(&mut desk, "Pixel size");
    assert!(
        desk.app
            .doc()
            .unwrap()
            .book
            .pattern_locks
            .contains_key(&Parameter::Pixel)
    );
    assert_eq!(desk.app.store.active.params, before);
    assert!(desk.app.store.active.undo.is_empty());
    let labels = desk.draw(vec![]);
    assert!(labels.iter().any(|(s, _)| s == "Pixel size"));
    assert!(
        !labels
            .iter()
            .any(|(s, _)| s == "Locks" || s == "Modified only")
    );
    click_lock(&mut desk, "Pixel size");
    assert!(desk.app.doc().unwrap().book.pattern_locks.is_empty());
    desk.app.select_pattern(Algorithm::Wave);
    desk.app.store.active.params.angle = 23.;
    click_lock(&mut desk, "Angle");
    desk.app.select_pattern(Algorithm::Jarvis);
    assert_eq!(desk.app.store.active.params.angle, Params::default().angle);
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Angle"));
    desk.app.select_pattern(Algorithm::Ripple);
    assert_eq!(desk.app.store.active.params.angle, 23.);
    click_lock(&mut desk, "Pixel size");
    assert_eq!(desk.app.doc().unwrap().book.pattern_locks.len(), 2);
    let row = desk.inspector_label("Pixel size");
    let pos = pos2(row.left() + widgets::LABEL - 11., row.center().y);
    for pressed in [true, false] {
        desk.draw(vec![
            Event::ModifiersChanged(Modifiers::ALT),
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::ALT,
            },
        ]);
    }
    assert!(desk.app.doc().unwrap().book.pattern_locks.is_empty());
}

#[test]
fn pattern_memory_keeps_document_settings_and_honours_locks() {
    let mut desk = Desk::new();
    let app = &mut desk.app;
    app.select_pattern(Algorithm::MatrixRain);
    app.store.active.params.shape.glyph_rain = 19.;
    app.store.active.params.size = 9.;
    app.store.active.params.pixel = 2.;
    app.select_pattern(Algorithm::Jarvis);
    assert_eq!(app.store.active.params.size, 1.);
    app.store.active.params.size = 4.;
    app.store.active.params.sharpen = 18.;
    app.store.active.params.background = [13, 37, 29];
    app.store.active.params.output = Output::Custom {
        width: 700,
        height: 410,
    };
    app.select_pattern(Algorithm::MatrixRain);
    assert_eq!(
        (
            app.store.active.params.size,
            app.store.active.params.pixel,
            app.store.active.params.shape.glyph_rain
        ),
        (9., 2., 19.)
    );
    assert_eq!(app.store.active.params.sharpen, 18.);
    assert_eq!(app.store.active.params.background, [13, 37, 29]);
    assert_eq!(
        app.store.active.params.output,
        Output::Custom {
            width: 700,
            height: 410
        }
    );
    let (doc, editor) = app.store.editing().unwrap();
    doc.book
        .pattern_locks
        .insert(crate::patterns::Parameter::Pixel, editor.params.pixel);
    app.select_pattern(Algorithm::Jarvis);
    assert_eq!(
        (app.store.active.params.size, app.store.active.params.pixel),
        (2., 1.)
    );
    app.select_pattern(Algorithm::CustomAscii);
    app.store.active.params.glyph_chars = " .X".into();
    app.select_pattern(Algorithm::Vertical);
    app.store.active.params.shape.mod_weight = 2.;
    app.select_pattern(Algorithm::GridDiffusion);
    assert_eq!(app.store.active.params.shape.mod_weight, 2.);
    app.select_pattern(Algorithm::CustomAscii);
    assert_eq!(app.store.active.params.glyph_chars, " .X");
    assert_eq!(
        app.doc().unwrap().book.patterns[&Algorithm::Horizontal].variant,
        Algorithm::GridDiffusion
    );
}

#[test]
fn pattern_warnings_do_not_move_the_inspector() {
    let mut desk = Desk::new();
    desk.app.select_pattern(Algorithm::Circle);
    desk.app.store.active.params.pixel = 2.;
    desk.app.store.active.params.size = 10.;
    desk.app.refresh();
    desk.settle();
    let positions = |labels: &[(String, Rect)]| {
        ["Pixel size", "Pattern size", "Angle", "Colour", "Image"]
            .map(|name| labels.iter().find(|(s, _)| s == name).unwrap().1)
    };
    let normal = desk.inspector_labels();
    assert!(!normal.iter().any(|(s, _)| s == "Modified only"));
    let original = positions(&normal);
    desk.app.store.active.params.pixel = 25.;
    let coarse = desk.inspector_labels();
    assert!(coarse.iter().any(|(s, _)| s == "Too coarse"));
    assert_eq!(positions(&coarse), original);
    desk.app.store.active.params.pixel = 2.;
    desk.app.workspace.zoom = 0.01;
    let zoom = desk.inspector_labels();
    assert!(zoom.iter().any(|(s, _)| s == "Zoom in"));
    assert_eq!(positions(&zoom), original);
}

#[test]
fn glyph_edits_support_undo() {
    let mut desk = Desk::new();
    desk.app.store.active.params.algorithm = Algorithm::Ascii;
    desk.app.refresh();
    desk.settle();
    desk.open_controls("Appearance");
    let (_, number) = desk.row("Aspect %");
    desk.type_into(number, "80");
    desk.key(Key::Enter);
    assert_eq!(desk.app.store.active.params.shape.glyph_aspect, 80.);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params.shape.glyph_aspect, 100.);
}

#[test]
fn pixel_lock_follows_the_rendered_grid_between_patterns() {
    use crate::patterns::Parameter;
    let mut desk = Desk::new();
    desk.app.select_pattern(Algorithm::Wave);
    desk.app.store.active.params.size = 12.;
    desk.app.store.active.params.pixel = 4.;
    desk.app.refresh();
    desk.settle();
    click_lock(&mut desk, "Pixel size");
    click_lock(&mut desk, "Pattern size");
    assert_eq!(desk.app.doc().unwrap().book.pattern_locks.len(), 2);
    for &a in Algorithm::ALL {
        desk.app.select_pattern(a);
        let p = &desk.app.store.active.params;
        let src = &desk.app.doc().unwrap().source;
        assert_eq!(
            halfgrain::engine::dither_grid(src, p),
            Some((250, 300)),
            "{a:?}"
        );
        if Parameter::Size.applies(a) {
            assert_eq!(p.size, 12., "{a:?}");
        }
    }
    desk.app.select_pattern(Algorithm::Jarvis);
    desk.app.store.active.params.size = 6.;
    desk.app.select_pattern(Algorithm::Wave);
    assert_eq!(
        (
            desk.app.store.active.params.pixel,
            desk.app.store.active.params.size
        ),
        (6., 12.)
    );
    desk.app.select_pattern(Algorithm::Jarvis);
    click_lock(&mut desk, "Pixel size");
    assert!(
        !desk
            .app
            .doc()
            .unwrap()
            .book
            .pattern_locks
            .contains_key(&Parameter::Pixel)
    );
    desk.app.store.active.params.size = 3.;
    desk.app.select_pattern(Algorithm::Wave);
    assert_eq!(
        (
            desk.app.store.active.params.pixel,
            desk.app.store.active.params.size
        ),
        (6., 12.)
    );
}

#[test]
fn pixel_size_is_offered_for_fine_patterns() {
    let mut desk = Desk::new();
    let shows = |desk: &mut Desk, text: &str| {
        let texts = desk.draw(vec![]);
        texts.iter().any(|t| t.0.starts_with(text))
    };
    assert!(shows(&mut desk, "Pixel size"));
    assert!(!shows(&mut desk, "Pattern size"));
    desk.app.store.active.params.algorithm = Algorithm::Wave;
    desk.app.store.active.params.size = 9.;
    desk.app.refresh();
    desk.settle();
    assert_eq!(desk.app.preview.frame().unwrap().cover, (1000, 1200));
    assert!(!shows(&mut desk, "Cell shape"));
    let (_, number) = desk.row("Pixel size");
    desk.type_into(number, "4");
    desk.key(Key::Enter);
    desk.settle();
    assert_eq!(desk.app.preview.frame().unwrap().cover, (250, 300));
    assert!(shows(&mut desk, "Cell shape") && !shows(&mut desk, "Too coarse"));
    desk.app.store.active.params.pixel = 20.;
    desk.app.refresh();
    desk.settle();
    assert!(shows(&mut desk, "Too coarse"));
}

#[test]
fn changing_size_keeps_the_picture_in_place() {
    let mut desk = Desk::new();
    desk.app.view = Some((2., vec2(-300., -200.)));
    desk.draw(vec![]);
    assert_eq!(desk.app.workspace.zoom, 2.);
    desk.app.store.active.params.size = 4.;
    desk.app.refresh();
    desk.settle();
    desk.draw(vec![]);
    let cover = desk.app.preview.frame().unwrap().cover;
    assert_eq!(cover, (250, 300));
    assert_eq!(desk.app.workspace.zoom * cover.0 as f32, 2000.);
    assert_eq!(desk.app.view, Some((2., vec2(-300., -200.))));
    let ctx = desk.ctx.clone();
    desk.app.actual_size(&ctx);
    desk.draw(vec![]);
    assert_eq!(desk.app.workspace.zoom * ctx.pixels_per_point(), 1.);
}

#[test]
fn first_halftone_selection_has_visible_dots_and_remembers_fine_spacing() {
    let mut desk = Desk::new();
    desk.app.select_pattern(Algorithm::Circle);
    assert_eq!(
        (
            desk.app.store.active.params.size,
            desk.app.store.active.params.pixel
        ),
        (3., 1.)
    );
    desk.app.store.active.params.size = 1.;
    desk.app.select_pattern(Algorithm::Jarvis);
    assert_eq!(desk.app.store.active.params.size, 1.);
    desk.app.select_pattern(Algorithm::Circle);
    assert_eq!(desk.app.store.active.params.size, 1.);
}
