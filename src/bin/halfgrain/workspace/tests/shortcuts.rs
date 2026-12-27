use super::*;
use halfgrain::motion::{Macro, Property};

fn right_click(d: &mut Desk, pos: Pos2) {
    let before = d.app.store.active.params.clone();
    for pressed in [true, false] {
        d.draw(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Secondary,
                modifiers: Modifiers::NONE,
            },
        ]);
        assert_eq!(d.app.store.active.params, before);
    }
    d.draw(vec![]);
}

fn choose(d: &mut Desk, name: &str) {
    let labels = d.draw(vec![]);
    let (_, rect) = labels
        .iter()
        .rev()
        .find(|(label, r)| label == name && r.left() > 500.)
        .unwrap_or_else(|| panic!("Missing {name} in context menu: {labels:?}"));
    d.press(rect.center(), true);
    d.press(rect.center(), false);
    d.draw(vec![]);
}

fn diamond(d: &mut Desk, row: &str) -> Option<(Pos2, bool)> {
    let (_, number) = d.row(row);
    d.frame_at(vec![], vec2(1380., 880.))
        .shapes
        .iter()
        .find_map(|s| {
            let egui::Shape::Path(path) = &s.shape else {
                return None;
            };
            if !path.closed || path.points.len() != 4 {
                return None;
            }
            let rect = Rect::from_points(&path.points);
            if rect.left() <= number.x || (rect.center().y - number.y).abs() > 4. {
                return None;
            }
            assert!(s.clip_rect.contains_rect(rect), "Clipped diamond on {row}");
            Some((rect.center(), path.fill != Color32::TRANSPARENT))
        })
}

fn click_diamond(d: &mut Desk, row: &str, filled: bool) {
    let (pos, state) = diamond(d, row).unwrap_or_else(|| panic!("Missing diamond on {row}"));
    assert_eq!(state, filled);
    d.press(pos, true);
    d.press(pos, false);
}

#[test]
fn editing_an_animated_value_pauses_and_inserts_or_updates_only_its_key() {
    let mut d = Desk::new();
    d.app.select_pattern(Algorithm::RoundDot);
    d.app.store.active.params.size = 7.5;
    let (rail, _) = d.row("Pattern size");
    right_click(&mut d, rail);
    choose(&mut d, "Animate");
    d.key(Key::Escape);
    let mut other = Macro::parameter(Property::Sharpen);
    other.keys.insert(8, 40.);
    let (doc, editor) = d.app.store.editing().unwrap();
    let base = editor.params.clone();
    doc.book
        .pattern_locks
        .insert(crate::patterns::Parameter::Size, base.size);
    let locks = doc.book.pattern_locks.clone();
    doc.book.timeline.fps = 1;
    doc.book.timeline.macros.push(other);
    let before = doc.book.timeline.clone();
    d.app.studio.player.seek(8);
    let mut keyed = before.clone();
    for value in [12.5, 15.] {
        let (_, at) = d.row("Pattern size");
        d.app.studio.player.playing = true;
        d.type_into(at, &value.to_string());
        assert!(!d.app.studio.player.playing);
        assert_eq!(d.app.doc().unwrap().book.timeline, keyed);
        d.key(Key::Enter);
        keyed.macros[0].keys.insert(8, value);
        assert!(d.app.studio.player.previewing());
        assert_eq!(d.app.studio.player.frame, 8);
        assert_eq!(d.app.frame_params().size, value);
        assert_eq!(d.app.doc().unwrap().book.timeline, keyed);
        assert_eq!(d.app.doc().unwrap().book.pattern_locks, locks);
        assert_eq!(d.app.store.active.params, base);
    }
    click_diamond(&mut d, "Pattern size", true);
    assert_eq!(&d.app.doc().unwrap().book.timeline, &before);
    d.app.step_history(Step::Back);
    assert_eq!(&d.app.doc().unwrap().book.timeline, &keyed);
    d.app.step_history(Step::Forward);
    assert_eq!(&d.app.doc().unwrap().book.timeline, &before);

    d.app.studio.player.seek(0);
    click_diamond(&mut d, "Pattern size", true);
    let control = &d.app.doc().unwrap().book.timeline.macros[0];
    assert!(control.keys.is_empty());
    assert_eq!(control.value, 7.5);
    assert_eq!(d.app.frame_params().size, 7.5);
    assert!(diamond(&mut d, "Pattern size").is_some());
    d.app.studio.player.open = false;
    assert!(diamond(&mut d, "Pattern size").is_none());
}

#[test]
fn a_slider_drag_writes_one_undoable_key_even_on_a_constant_macro() {
    let mut d = Desk::new();
    d.app.select_pattern(Algorithm::RoundDot);
    let (doc, editor) = d.app.store.editing().unwrap();
    let base = editor.params.clone();
    let mut size = Macro::parameter(Property::Size);
    size.value = 6.;
    doc.book.timeline.fps = 1;
    doc.book.timeline.macros.push(size);
    let before = doc.book.timeline.clone();
    d.app.studio.player.seek(4);
    let (rail, _) = d.row("Pattern size");
    d.app.studio.player.playing = true;
    d.press(rail, true);
    for dx in [-12., 4., 18.] {
        d.draw(vec![Event::PointerMoved(rail + vec2(dx, 0.))]);
        assert!(!d.app.studio.player.playing);
        assert_eq!(d.app.studio.player.frame, 4);
    }
    // A last move and the button release may arrive together.
    d.press(rail + vec2(25., 0.), false);
    let keyed = d.app.doc().unwrap().book.timeline.clone();
    let size = d.app.frame_params().size;
    assert_ne!(size, 6.);
    assert_eq!(keyed.macros[0].keys, [(4, size)].into());
    assert!(d.app.studio.player.previewing());
    assert_eq!(d.app.store.active.params, base);
    d.app.step_history(Step::Back);
    assert_eq!(d.app.doc().unwrap().book.timeline, before);
    d.app.step_history(Step::Forward);
    assert_eq!(d.app.doc().unwrap().book.timeline, keyed);
}

#[test]
fn animated_angle_uses_the_track_range_and_respects_amount_limits() {
    let mut d = Desk::new();
    d.app.select_pattern(Algorithm::RoundDot);
    let (doc, editor) = d.app.store.editing().unwrap();
    let base = editor.params.angle;
    let mut angle = Macro::parameter(Property::Angle);
    angle.amount_range = [25., 75.];
    angle.keys.insert(0, 180.);
    doc.book.timeline.macros.push(angle);
    d.app.studio.player.seek(4);
    for (input, expected) in [("175", 175.), ("230", 180.)] {
        let (_, at) = d.row("Angle");
        d.type_into(at, input);
        d.key(Key::Enter);
        let control = &d.app.doc().unwrap().book.timeline.macros[0];
        assert_eq!(control.keys, [(0, 180.), (4, expected)].into());
        assert_eq!(d.app.store.active.params.angle, base);
    }
}

#[test]
fn bypass_edits_the_base_until_a_key_is_explicitly_set() {
    let mut d = Desk::new();
    d.app.select_pattern(Algorithm::RoundDot);
    let mut size = Macro::parameter(Property::Size);
    size.keys.insert(0, 7.5);
    let (doc, _) = d.app.store.editing().unwrap();
    doc.book.timeline.macros.push(size);
    let original = doc.book.timeline.clone();
    d.app.studio.player.seek(8);
    d.app.studio.player.enable_bypass();
    let (_, at) = d.row("Pattern size");
    d.type_into(at, "12.5");
    d.key(Key::Enter);
    assert!(!d.app.studio.player.previewing());
    assert_eq!(d.app.store.active.params.size, 12.5);
    assert_eq!(d.app.doc().unwrap().book.timeline, original);
    click_diamond(&mut d, "Pattern size", false);
    assert!(d.app.studio.player.previewing());
    assert_eq!(
        d.app.doc().unwrap().book.timeline.macros[0].keys,
        [(0, 7.5), (8, 12.5)].into()
    );
}

fn readout(d: &mut Desk, row: &str, expected: f64, animated: bool) {
    let label = d.inspector_label(row);
    let frame = d.frame_at(vec![], vec2(1380., 880.));
    let (value, at) = frame
        .shapes
        .iter()
        .filter_map(|shape| {
            let egui::Shape::Text(t) = &shape.shape else {
                return None;
            };
            let at = t.visual_bounding_rect().center();
            if at.x <= label.right() || (at.y - label.center().y).abs() > 4. {
                return None;
            }
            Some((widgets::parse_number(t.galley.text(), "%")?, at))
        })
        .max_by(|a, b| a.1.x.total_cmp(&b.1.x))
        .expect("Missing inspector number");
    assert_eq!(value, expected, "{row}");
    let accent = d.ctx.global_style().visuals.selection.bg_fill;
    let underline = frame.shapes.iter().any(|s| {
        matches!(&s.shape,
            egui::Shape::LineSegment { points: [a, b], stroke }
                if a.x < at.x && b.x > at.x && a.y == b.y
                    && (6.0..=14.).contains(&(a.y - at.y)) && stroke.color == accent
        )
    });
    assert_eq!(underline, animated, "{row}");
}

#[test]
fn inspector_follows_the_playhead_and_keys_the_displayed_value() {
    let mut d = Desk::new();
    d.app.select_pattern(Algorithm::RoundDot);
    let (doc, editor) = d.app.store.editing().unwrap();
    editor.params.size = 3.;
    doc.book
        .pattern_locks
        .insert(crate::patterns::Parameter::Size, 3.);
    let mut size = Macro::parameter(Property::Size);
    size.keys.extend([(0, 6.), (8, 14.)]);
    doc.book.timeline.macros.push(size);
    let original = doc.book.timeline.clone();
    let base = editor.params.clone();
    let undo = editor.undo.len();
    d.app.studio.player.seek(4);
    readout(&mut d, "Pattern size", 10., true);
    d.key(Key::ArrowRight);
    readout(&mut d, "Pattern size", 11., true);
    d.app.studio.player.enable_bypass();
    readout(&mut d, "Pattern size", 3., false);
    d.app.studio.player.seek(4);
    assert_eq!(d.app.doc().unwrap().book.timeline, original);
    assert_eq!(d.app.store.active.undo.len(), undo);
    click_diamond(&mut d, "Pattern size", false);
    let book = &d.app.doc().unwrap().book;
    assert_eq!(book.timeline.macros[0].keys[&4], 10.);
    assert_eq!(book.pattern_locks[&crate::patterns::Parameter::Size], 3.);
    assert_eq!(d.app.store.active.params, base);
    d.app.step_history(Step::Back);
    assert_eq!(d.app.doc().unwrap().book.timeline, original);
}

#[test]
fn focusing_a_rounded_readout_pauses_without_committing_an_edit() {
    let mut d = Desk::new();
    d.app.select_pattern(Algorithm::RoundDot);
    let (doc, editor) = d.app.store.editing().unwrap();
    let base = editor.params.clone();
    let mut size = Macro::parameter(Property::Size);
    size.keys.extend([(0, 7.), (3, 8.)]);
    doc.book.timeline.macros.push(size);
    doc.book.timeline.fps = 1;
    let original = doc.book.timeline.clone();
    d.app.studio.player.seek(1);
    readout(&mut d, "Pattern size", 7.33, true);
    d.app.studio.player.playing = true;
    d.open_controls("Colour");
    assert!(d.app.studio.player.playing);
    let (_, at) = d.row("Pattern size");
    d.type_into(at, "");
    assert!(!d.app.studio.player.playing);
    d.key(Key::Enter);
    assert!(d.app.studio.player.previewing());
    assert_eq!(d.app.store.active.params, base);
    assert_eq!(d.app.doc().unwrap().book.timeline, original);
}

#[test]
fn grouped_targets_follow_reversed_ranges_and_amount_limits_without_individual_keys() {
    use halfgrain::motion::MacroTarget;
    let mut d = Desk::new();
    d.app.select_pattern(Algorithm::RoundDot);
    d.open_controls("Colour");
    let (doc, editor) = d.app.store.editing().unwrap();
    let base = editor.params.clone();
    let mut group = Macro::new("Detail".into());
    group.targets = vec![
        MacroTarget {
            property: Property::Size,
            from: 3.,
            to: 13.,
        },
        MacroTarget {
            property: Property::Sharpen,
            from: 100.,
            to: 0.,
        },
    ];
    group.keys.extend([(0, 0.), (10, 100.)]);
    group.amount_range = [25., 75.];
    doc.book.timeline.macros.push(group);
    let original = doc.book.timeline.clone();
    d.app.studio.player.seek(0);
    readout(&mut d, "Pattern size", 5.5, true);
    readout(&mut d, "Sharpen", 75., true);
    d.app.studio.player.seek(10);
    readout(&mut d, "Pattern size", 10.5, true);
    readout(&mut d, "Sharpen", 25., true);
    assert!(diamond(&mut d, "Sharpen").is_none());
    assert_eq!(d.app.doc().unwrap().book.timeline, original);
    assert_eq!(d.app.store.active.params, base);
}

#[test]
fn animated_levels_display_clamped_handles_without_changing_the_base_ramp() {
    let mut d = Desk::new();
    d.open_controls("Pattern");
    d.open_controls("Colour");
    let (doc, editor) = d.app.store.editing().unwrap();
    editor.params.white = 160.;
    let base = editor.params.clone();
    let mut black = Macro::parameter(Property::Black);
    black.keys.extend([(0, 60.), (8, 200.)]);
    doc.book.timeline.macros.push(black);
    d.app.studio.player.seek(8);
    let sampled = d.app.frame_params();
    assert_eq!(
        (sampled.black, sampled.mid, sampled.white),
        (200., 200., 208.)
    );
    readout(&mut d, "Levels", 208., true);
    d.app.studio.player.seek(0);
    readout(&mut d, "Levels", 160., false);
    assert_eq!(d.app.store.active.params, base);
}

fn level_handle(d: &mut Desk, value: f32) -> Pos2 {
    let row = d.inspector_label("Levels");
    let frame = d.frame_at(vec![], vec2(1380., 880.));
    let ramp = frame
        .shapes
        .iter()
        .find_map(|s| {
            let egui::Shape::Mesh(mesh) = &s.shape else {
                return None;
            };
            let rect = mesh.calc_bounds();
            (rect.width() > 200.
                && rect.height() == 8.
                && rect.left() > d.inspector_left()
                && rect.top() > row.bottom())
            .then_some(rect)
        })
        .expect("Levels ramp");
    pos2(egui::lerp(ramp.x_range(), value / 255.), ramp.center().y)
}

#[test]
fn dragging_an_animated_level_keys_only_that_handle() {
    let mut d = Desk::new();
    d.open_controls("Pattern");
    d.open_controls("Colour");
    let (doc, editor) = d.app.store.editing().unwrap();
    [editor.params.black, editor.params.mid, editor.params.white] = [0., 120., 240.];
    let base = editor.params.clone();
    for (property, value) in [(Property::Black, 60.), (Property::Mid, 150.)] {
        let mut control = Macro::parameter(property);
        control.keys.insert(4, value);
        doc.book.timeline.macros.push(control);
    }
    let original = doc.book.timeline.clone();
    d.app.studio.player.seek(4);
    let [start, middle, end] = [60., 90., 110.].map(|v| level_handle(&mut d, v));
    d.press(start, true);
    for (at, value) in [(middle, 90.), (end, 110.)] {
        d.draw(vec![Event::PointerMoved(at)]);
        let mut expected = original.clone();
        expected.macros[0].keys.insert(4, value);
        assert_eq!(d.app.doc().unwrap().book.timeline, expected);
        assert_eq!(d.app.store.active.params, base);
        assert!(d.app.studio.player.previewing());
    }
    d.press(end, false);
    d.app.step_history(Step::Back);
    assert_eq!(d.app.store.active.params, base);
    assert_eq!(d.app.doc().unwrap().book.timeline, original);
}

#[test]
fn grouped_rows_and_level_handles_open_their_macro_without_editing_it() {
    use halfgrain::motion::MacroTarget;
    let mut d = Desk::new();
    d.open_controls("Pattern");
    d.open_controls("Colour");
    let (doc, editor) = d.app.store.editing().unwrap();
    let base = editor.params.clone();
    let mut group = Macro::new("Highlights".into());
    group.targets = vec![
        MacroTarget {
            property: Property::Sharpen,
            from: 0.,
            to: 80.,
        },
        MacroTarget {
            property: Property::White,
            from: 180.,
            to: 240.,
        },
    ];
    group.keys.extend([(0, 0.), (8, 100.)]);
    doc.book.timeline.macros = vec![Macro::parameter(Property::Noise), group];
    let original = doc.book.timeline.clone();
    d.app.studio.player.seek(4);
    let label = d.inspector_label("Sharpen").center();
    let (rail, number) = d.row("Sharpen");
    let (_, white) = d.row("Levels");
    let handle = level_handle(&mut d, 210.);
    for at in [label, rail, number, white, handle] {
        d.press(at, true);
        d.press(at, false);
        d.draw(vec![]);
        let labels = d.draw(vec![]);
        for text in ["Remove macro", "White point", "At 100%"] {
            assert!(
                labels.iter().any(|(s, _)| s == text),
                "Missing {text} after click at {at:?}"
            );
        }
        assert_eq!(d.app.doc().unwrap().book.timeline, original);
        assert_eq!(d.app.store.active.params, base);
        assert_eq!(d.app.studio.player.frame, 4);
        assert!(d.app.studio.player.previewing());
        d.key(Key::Escape);
        assert!(!d.draw(vec![]).iter().any(|(s, _)| s == "Remove macro"));
    }
    d.app.studio.player.enable_bypass();
    let (_, number) = d.row("Sharpen");
    d.type_into(number, "36");
    d.key(Key::Enter);
    assert_eq!(d.app.store.active.params.sharpen, 36.);
    assert_eq!(d.app.doc().unwrap().book.timeline, original);
    assert!(!d.app.studio.player.previewing());
}

#[test]
fn animate_from_a_slider_starts_at_the_trim_and_reopens_the_same_macro() {
    let mut d = Desk::new();
    d.app.select_pattern(Algorithm::RoundDot);
    d.app.store.active.params.size = 7.5;
    d.app.store.editing().unwrap().0.book.timeline.start_frame = 5;
    assert!(!d.app.timeline_visible());
    let (rail, _) = d.row("Pattern size");
    right_click(&mut d, rail);
    choose(&mut d, "Animate");
    assert!(d.app.timeline_visible());
    assert!(d.app.studio.player.previewing());
    assert_eq!(d.app.studio.player.frame, 5);
    assert_eq!(d.app.frame_params().size, 7.5);
    let timeline = d.app.doc().unwrap().book.timeline.clone();
    assert_eq!(timeline.macros.len(), 1);
    let control = &timeline.macros[0];
    assert_eq!(control.single_property(), Some(Property::Size));
    assert_eq!(control.keys, [(5, 7.5)].into());

    d.key(Key::Escape);
    let (_, number) = d.row("Pattern size");
    right_click(&mut d, number);
    choose(&mut d, "Edit macro…");
    assert!(d.draw(vec![]).iter().any(|(s, _)| s == "Remove macro"));
    assert_eq!(&d.app.doc().unwrap().book.timeline, &timeline);
    d.app.step_history(Step::Back);
    assert!(d.app.doc().unwrap().book.timeline.macros.is_empty());
    d.app.step_history(Step::Forward);
    assert_eq!(&d.app.doc().unwrap().book.timeline, &timeline);
}

#[test]
fn add_to_macro_promotes_a_single_without_moving_the_picture() {
    let mut d = Desk::new();
    d.open_controls("Colour");
    d.app.store.active.params.size = 7.;
    d.app.store.active.params.sharpen = 42.;
    d.app.studio.player.open = true;
    d.app.studio.player.frame = 8;
    let label = d.inspector_label("Pixel size");
    right_click(&mut d, label.center());
    choose(&mut d, "Animate");
    let before = d.app.doc().unwrap().book.timeline.clone();
    assert_eq!(before.macros[0].single_property(), Some(Property::Size));
    assert_eq!(before.macros[0].keys[&8], 7.);
    let (_, number) = d.row("Sharpen");
    right_click(&mut d, number);
    choose(&mut d, "Add to macro…");
    choose(&mut d, "Pixel size");
    let after = d.app.doc().unwrap().book.timeline.clone();
    assert_eq!(after.macros.len(), 1);
    assert_eq!(
        after.animated_properties().collect::<Vec<_>>(),
        [Property::Size, Property::Sharpen]
    );
    assert_eq!(after.macros[0].keys[&8], 25.);
    let sample = d.app.frame_params();
    assert_eq!((sample.size, sample.sharpen), (7., 42.));
    d.key(Key::Escape);
    assert!(diamond(&mut d, "Pixel size").is_none());
    assert!(diamond(&mut d, "Sharpen").is_none());
    d.app.step_history(Step::Back);
    assert_eq!(&d.app.doc().unwrap().book.timeline, &before);
    assert!(diamond(&mut d, "Pixel size").is_some());
    d.app.step_history(Step::Forward);
    assert_eq!(&d.app.doc().unwrap().book.timeline, &after);
}

#[test]
fn levels_and_effects_bind_the_clicked_handle_or_instance() {
    use halfgrain::engine::effects::{Effect, EffectKind, Field};
    let mut d = Desk::new();
    for section in ["Pattern", "Colour"] {
        d.open_controls(section);
    }
    let (_, white) = d.row("Levels");
    right_click(&mut d, white);
    choose(&mut d, "Animate");
    assert_eq!(
        d.app.doc().unwrap().book.timeline.macros[0].single_property(),
        Some(Property::White)
    );
    d.key(Key::Escape);
    d.app.studio.player.seek(6);
    d.app.store.active.params.white = 200.;
    d.app.studio.player.enable_bypass();
    click_diamond(&mut d, "Levels", false);
    assert_eq!(d.app.doc().unwrap().book.timeline.macros[0].keys[&6], 200.);
    d.open_controls("Image");
    d.app.store.active.params.effects = [8, 13]
        .map(|id| Effect {
            id,
            ..Effect::new(EffectKind::Glow)
        })
        .into();
    let radius = d
        .inspector_labels()
        .into_iter()
        .filter(|(s, _)| s == "Radius")
        .nth(1)
        .unwrap()
        .1;
    right_click(&mut d, radius.center());
    choose(&mut d, "Animate");
    let expected = Property::effect(&d.app.store.active.params.effects[1], Field::Size);
    assert_eq!(
        d.app.doc().unwrap().book.timeline.macros[1].single_property(),
        Some(expected)
    );
    d.key(Key::Escape);
    assert!(diamond(&mut d, "Radius").is_none());
    d.app.store.active.params.effects[0].on = false;
    assert!(diamond(&mut d, "Radius").is_some());
    let (doc, _) = d.app.store.editing().unwrap();
    doc.book.timeline.transitions.keys.insert(
        0,
        halfgrain::project::Variation {
            name: "No effects".into(),
            params: Params::default(),
        },
    );
    assert!(diamond(&mut d, "Radius").is_none());

    // The first look has no glow, but the same track is active in the next look.
    let (doc, editor) = d.app.store.editing().unwrap();
    let base = editor.params.clone();
    doc.book.timeline.transitions.keys.insert(
        12,
        halfgrain::project::Variation {
            name: "With glow".into(),
            params: base.clone(),
        },
    );
    d.app.studio.player.seek(0);
    let (_, at) = d.row("Radius");
    d.type_into(at, "11");
    d.key(Key::Enter);
    assert_eq!(d.app.store.active.params, base);
    let control = &d.app.doc().unwrap().book.timeline.macros[1];
    assert_eq!(control.keys[&0], 11.);
}

#[test]
fn split_motion_uses_the_selected_side_and_never_aliases_the_other_strength() {
    use halfgrain::engine::temporal::MotionKind;
    let mut d = Desk::new();
    for section in ["Pattern", "Colour", "Image"] {
        d.open_controls(section);
    }
    let p = &mut d.app.store.active.params;
    p.temporal.kind = MotionKind::Roll;
    p.temporal.amount = 30.;
    p.temporal.other.kind = MotionKind::Ripple;
    p.temporal.other.amount = 60.;
    p.temporal.inks.set_enabled(p.mode, true, 0);
    d.app.studio.player.open = true;
    for (side, property, strength) in [
        ("Remaining", Property::RemainingMotion, 60.),
        ("Selected", Property::Motion, 30.),
    ] {
        d.open_controls(side);
        let at = d.inspector_label("Strength").center();
        right_click(&mut d, at);
        choose(&mut d, "Animate");
        let controls = &d.app.doc().unwrap().book.timeline.macros;
        let control = controls.last().unwrap();
        assert_eq!(control.single_property(), Some(property));
        assert_eq!(control.keys[&0], strength);
    }
    assert_eq!(d.app.doc().unwrap().book.timeline.macros.len(), 2);
    d.key(Key::Escape);
    d.app.studio.player.seek(5);
    let base = d.app.store.active.params.clone();
    let mut expected = d.app.doc().unwrap().book.timeline.clone();
    let (_, at) = d.row("Strength");
    d.type_into(at, "45");
    d.key(Key::Enter);
    expected.macros[1].keys.insert(5, 45.);
    assert_eq!(d.app.doc().unwrap().book.timeline, expected);
    assert_eq!(d.app.store.active.params, base);
    let sampled = d.app.frame_params().temporal;
    assert_eq!((sampled.amount, sampled.other.amount), (45., 60.));

    let (_, speed) = d.row("Speed");
    d.app.studio.player.playing = true;
    d.type_into(speed, "2.5");
    d.key(Key::Enter);
    assert!(d.app.studio.player.playing);
    assert_eq!(d.app.store.active.params.temporal.speed, 2.5);
    assert_eq!(d.app.doc().unwrap().book.timeline, expected);
    assert!(d.app.studio.player.previewing());
}
