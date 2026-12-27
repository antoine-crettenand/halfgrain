use super::*;

fn header_eye(desk: &mut Desk, section: &str) -> Option<(Pos2, bool)> {
    let label = desk.inspector_label(section);
    let amber = desk.ctx.global_style().visuals.selection.bg_fill;
    desk.frame_at(vec![], vec2(1380., 880.))
        .shapes
        .iter()
        .find_map(|s| {
            let egui::Shape::Circle(pupil) = &s.shape else {
                return None;
            };
            (pupil.center.x > label.right() && (pupil.center.y - label.center().y).abs() < 4.)
                .then_some((pupil.center, pupil.fill == amber))
        })
}

pub(super) fn a_key(pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key {
        key: Key::A,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}

#[test]
fn holding_a_previews_adjustments_and_restores_each_canvas_view() {
    use halfgrain::engine::effects::{Effect, EffectKind};
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Image"] {
        desk.open_controls(title);
    }
    desk.app.store.active.params.effects = vec![Effect {
        id: 1,
        before: true,
        ..Effect::new(EffectKind::Sort)
    }];
    desk.app.workspace.split = Some(0.6);
    desk.app.refresh();
    desk.settle();
    let before = desk.app.store.active.params.clone();
    let revision = desk.app.revision;
    for mode in [
        Preview::Original,
        Preview::Split,
        Preview::Dithered,
        Preview::Adjusted,
    ] {
        desk.app.workspace.mode = mode;
        desk.settle();
        let texture = desk.app.preview.frame().unwrap().texture.id();
        desk.draw(vec![a_key(true, Modifiers::NONE)]);
        desk.settle();
        let request = desk.app.preview.latest();
        assert!(request.adjusted);
        assert!(desk.app.workspace.mode == mode);
        assert!(desk.image_rect.is_some());
        for section in ["Image", "Effects"] {
            assert!(header_eye(&mut desk, section).unwrap().1);
        }
        assert_eq!(desk.app.preview.latest().id, request.id);
        desk.draw(vec![a_key(false, Modifiers::NONE)]);
        assert!(!desk.app.preview.pending());
        assert_eq!(desk.app.preview.frame().unwrap().texture.id(), texture);
        desk.settle();
        assert!(desk.app.workspace.preview_mode() == mode);
        assert_eq!(desk.image_rect.is_none(), mode == Preview::Original);
        assert_eq!(desk.app.workspace.split, Some(0.6));
        assert_eq!(
            desk.app.preview.latest().adjusted,
            mode == Preview::Adjusted
        );
        for section in ["Image", "Effects"] {
            assert_eq!(
                header_eye(&mut desk, section).unwrap().1,
                mode == Preview::Adjusted
            );
        }
    }
    assert_eq!(desk.app.store.active.params, before);
    assert_eq!(desk.app.revision, revision);
}

#[test]
fn editing_during_an_adjusted_preview_discards_the_old_frame() {
    let mut desk = Desk::new();
    let before = desk.app.preview.frame().unwrap().texture.id();
    desk.draw(vec![a_key(true, Modifiers::NONE)]);
    desk.settle();
    let (slider, _) = desk.row("Pixel size");
    let original = desk.app.store.active.params.size;
    desk.press(slider, true);
    desk.press(slider, false);
    desk.settle();
    assert_ne!(desk.app.store.active.params.size, original);
    let edited = desk.app.preview.latest();
    assert!(edited.adjusted);
    desk.draw(vec![a_key(false, Modifiers::NONE)]);
    desk.settle();
    assert!(!desk.app.preview.latest().adjusted);
    assert_eq!(desk.app.preview.latest().id, edited.id + 1);
    assert_ne!(desk.app.preview.frame().unwrap().texture.id(), before);
}

#[test]
fn select_all_and_text_entry_do_not_trigger_adjusted_preview() {
    let mut desk = Desk::new();
    let request = desk.app.preview.latest().id;
    desk.draw(vec![a_key(true, Modifiers::COMMAND)]);
    desk.draw(vec![]);
    assert_eq!(desk.app.preview.latest().id, request);
    desk.draw(vec![a_key(false, Modifiers::NONE)]);
    let (_, number) = desk.row("Pixel size");
    desk.type_into(number, "");
    assert!(desk.ctx.text_edit_focused());
    desk.draw(vec![a_key(true, Modifiers::NONE), Event::Text("a".into())]);
    desk.key(Key::Escape);
    assert_eq!(desk.app.preview.latest().id, request);
    desk.draw(vec![a_key(false, Modifiers::NONE)]);
    assert!(!desk.app.preview.latest().adjusted);
}

#[test]
fn image_and_effects_share_the_adjusted_preview_even_when_folded() {
    use halfgrain::engine::effects::{Effect, EffectKind};
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour"] {
        desk.open_controls(title);
    }
    let (eye, active) = header_eye(&mut desk, "Image").unwrap();
    assert!(!active);
    assert!(header_eye(&mut desk, "Effects").is_none());
    desk.press(eye, true);
    desk.press(eye, false);
    desk.settle();
    assert!(desk.app.preview.latest().adjusted);
    assert!(desk.inspector_shows("Sharpen"));

    desk.open_controls("Image");
    desk.app.store.active.params.effects = vec![Effect {
        id: 1,
        ..Effect::new(EffectKind::Sort)
    }];
    assert!(header_eye(&mut desk, "Effects").is_none());
    desk.app.store.active.params.effects[0].before = true;
    desk.app.refresh();
    desk.settle();
    desk.open_controls("Effects");
    let before = desk.app.store.active.params.clone();
    let edits = desk.app.store.active.undo.len();
    for (section, active) in [("Effects", true), ("Image", false)] {
        for title in ["Image", "Effects"] {
            assert_eq!(header_eye(&mut desk, title).unwrap().1, active, "{title}");
        }
        let (at, _) = header_eye(&mut desk, section).unwrap();
        desk.press(at, true);
        desk.press(at, false);
        desk.settle();
        assert_eq!(desk.app.preview.latest().adjusted, !active);
        assert!(!desk.inspector_shows("Sharpen"));
        assert!(!desk.inspector_shows("Pixel sort"));
    }
    assert_eq!(desk.app.store.active.params, before);
    assert_eq!(desk.app.store.active.undo.len(), edits);
    desk.app.store.active.params.effects[0].before = false;
    assert!(header_eye(&mut desk, "Effects").is_none());
    assert!(header_eye(&mut desk, "Image").unwrap().1);
}

#[test]
fn effect_ids_remain_reserved_while_a_variation_exists_before_keying() {
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Image", "Effects"] {
        desk.open_controls(title);
    }
    let add_glow = |desk: &mut Desk| {
        desk.effect_toolbar(false);
        desk.open_controls("Glow");
        desk.app.store.active.params.effects[0].id
    };
    let original = add_glow(&mut desk);
    desk.app.capture_current().unwrap();
    desk.remove_effect("Glow");
    let replacement = add_glow(&mut desk);
    assert_ne!(replacement, original);
}

#[test]
fn drag_effect_between_stages_and_preview_the_input() {
    use halfgrain::engine::effects::{Effect, EffectKind};
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Image"] {
        desk.open_controls(title);
    }
    desk.app.store.active.params.effects = vec![
        Effect {
            id: 1,
            ..Effect::new(EffectKind::Glow)
        },
        Effect {
            id: 2,
            ..Effect::new(EffectKind::Crt)
        },
    ];
    desk.app.refresh();
    desk.settle();
    let original = desk.app.store.active.params.clone();
    let drag = |desk: &mut Desk, name: &str, target: &str, offset: f32| {
        let labels = desk.inspector_labels();
        let label = |name: &str| labels.iter().find(|(s, _)| s == name).unwrap().1;
        let start = pos2(label("Effects").left() - 31., label(name).center().y);
        assert!(!labels.iter().any(|(s, _)| s == "Drop an effect here"));
        desk.press(start, true);
        desk.draw(vec![Event::PointerMoved(start + vec2(0., -8.))]);
        let dragging = desk.draw(vec![]);
        assert!(!dragging.iter().any(|(s, _)| s == "Drop an effect here"));
        for item in ["Effects", "Glow", "Scanlines", "Radius"] {
            let rect = label(item);
            assert!(
                dragging.iter().any(|(s, r)| s == item && *r == rect),
                "{item} moved or disappeared during drag"
            );
        }
        let end = label(target).center() + vec2(0., offset);
        desk.draw(vec![Event::PointerMoved(end)]);
        desk.press(end, false);
        let restored = desk.draw(vec![]);
        assert!(restored.iter().any(|(s, _)| s == "Radius"));
    };
    assert!(desk.inspector_shows("Spacing"));
    desk.open_controls("Scanlines");
    assert!(!desk.inspector_shows("Spacing"));
    drag(&mut desk, "Scanlines", "Glow", -5.);
    assert!(!desk.inspector_shows("Spacing"));
    assert_eq!(desk.app.store.active.params.effects[0].id, 2);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params, original);
    drag(&mut desk, "Glow", "Effects", 0.);
    let moved = desk
        .app
        .store
        .active
        .params
        .effects
        .iter()
        .find(|e| e.before)
        .unwrap();
    assert_eq!(moved.id, 1);
    let edited = desk.app.store.active.params.clone();
    desk.effect_toolbar(true);
    desk.settle();
    assert!(desk.app.workspace.mode == Preview::Adjusted);
    assert!(desk.app.preview.latest().adjusted);
    assert_eq!(
        desk.app.preview.frame().unwrap().cover,
        desk.app.doc().unwrap().source.size()
    );
    desk.effect_toolbar(true);
    desk.settle();
    assert!(desk.app.workspace.mode == Preview::Dithered);
    assert!(!desk.app.preview.latest().adjusted);
    assert_eq!(desk.app.store.active.params, edited);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params, original);
}

#[test]
fn effects_display_processing_order_and_keep_controls_with_the_effect() {
    use halfgrain::engine::effects::{Effect, EffectKind};
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Image"] {
        desk.open_controls(title);
    }
    let labels = desk.draw(vec![]);
    assert!(!labels.iter().any(|(s, _)| matches!(
        s.as_str(),
        "Before dithering" | "After dithering"
    ) || s.starts_with("DITHERING  ·")));
    let click = |desk: &mut Desk, label: &str| {
        let pos = desk
            .draw(vec![])
            .into_iter()
            .rfind(|(s, _)| s == label)
            .unwrap_or_else(|| panic!("missing {label}"))
            .1
            .center();
        desk.press(pos, true);
        desk.press(pos, false);
        desk.draw(vec![]);
    };
    desk.open_controls("Effects");
    desk.effect_toolbar(false);
    click(&mut desk, "Glow");
    assert_eq!(
        desk.app.store.active.params.effects[0].kind,
        EffectKind::Glow
    );
    assert!(!desk.app.store.active.params.effects[0].before);
    let labels = desk.draw(vec![]);
    assert!(!labels.iter().any(|(s, _)| s == "Threshold"));
    click(&mut desk, "Advanced");
    let labels = desk.draw(vec![]);
    for (name, value) in [("Strength", "50"), ("Threshold", "55")] {
        let row = labels.iter().find(|(s, _)| s == name).unwrap().1;
        let at = |text: &str| {
            labels
                .iter()
                .find(|(s, r)| {
                    s == text
                        && r.left() > row.right()
                        && (r.center().y - row.center().y).abs() < 4.
                })
                .unwrap()
                .1
        };
        assert!((at("%").left() - at(value).right()).abs() < 3.);
    }
    desk.effect_toolbar(false);
    click(&mut desk, "Paper and ink");
    click(&mut desk, "Paper and ink");
    desk.effect_toolbar(false);
    click(&mut desk, "Before dithering");
    click(&mut desk, "Slice shift");
    assert!(desk.app.store.active.params.effects[1].before);
    desk.app.store.active.params.effects.push(Effect {
        id: 3,
        ..Effect::new(EffectKind::Sort)
    });
    let before = desk.app.store.active.params.clone();
    let labels = desk.inspector_labels();
    let y = |name: &str| {
        labels
            .iter()
            .find(|(s, _)| s == name)
            .unwrap_or_else(|| panic!("missing {name}"))
            .1
            .center()
            .y
    };
    let divider = format!(
        "DITHERING  ·  {}",
        desk.app.store.active.params.algorithm.label()
    );
    assert!(y("Slice shift") < y(&divider) && y(&divider) < y("Paper and ink"));
    assert!(y("Paper and ink") < y("Glow"));
    assert!(y("Glow") < y("Pixel sort"));
    assert!(!labels.iter().any(|(s, _)| s == "Seed"));
    click(&mut desk, "Glow");
    assert_eq!(before, desk.app.store.active.params);
    desk.remove_effect("Pixel sort");
    assert_eq!(desk.app.store.active.params.effects, before.effects[..2]);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params, before);
}

#[test]
fn registration_and_wear_follow_the_active_print_settings() {
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Image"] {
        desk.open_controls(title);
    }
    desk.app.store.active.params.mode = Mode::Cmyk;
    desk.app.store.active.params.knockout = false;
    desk.effect_toolbar(false);
    desk.open_controls("Paper and ink");
    assert!(!desk.inspector_shows("X offset"));
    desk.open_controls("Registration");
    assert!(desk.inspector_shows("X offset"));
    assert!(!desk.inspector_shows("Seed"));
    desk.app.store.active.params.print.drift = 10.;
    assert!(desk.inspector_shows("Seed"));
    desk.app.store.active.params.knockout = true;
    assert!(!desk.inspector_shows("X offset"));
    assert!(!desk.inspector_shows("Seed"));
    desk.app.store.active.params.mode = Mode::Tonal;
    assert!(!desk.inspector_shows("Registration"));
    desk.open_controls("Wear");
    for label in ["Pressure", "Dropout", "Streaks"] {
        assert!(desk.inspector_shows(label), "{label}");
    }
    desk.app.store.active.params.print.dropout = 5.;
    assert!(desk.inspector_shows("Seed"));
}

#[test]
fn print_controls_follow_grain_and_stock() {
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Image"] {
        desk.open_controls(title);
    }
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Paper and ink"));
    desk.effect_toolbar(false);
    desk.open_controls("Paper and ink");
    let labels = desk.draw(vec![]);
    assert!(labels.iter().any(|(s, _)| s == "Smooth white"));
    assert!(
        !labels
            .iter()
            .any(|(s, _)| s == "Fibre scale" || s == "Seed")
    );
    let row = labels.iter().find(|(s, _)| s == "Paper and ink").unwrap().1;
    let checkbox = pos2(row.left() - 34., row.center().y);
    desk.press(checkbox, true);
    desk.press(checkbox, false);
    assert!(
        desk.app.store.active.params.print.bypassed && !desk.app.store.active.params.print.enabled
    );
    assert!(desk.draw(vec![]).iter().any(|(s, _)| s == "Paper and ink"));
    desk.press(checkbox, true);
    desk.press(checkbox, false);
    assert!(
        desk.app.store.active.params.print.enabled && !desk.app.store.active.params.print.bypassed
    );
    desk.app.store.active.params.print.grain = 22.;
    let labels = desk.draw(vec![]);
    for name in ["Custom", "Fibre scale", "Seed"] {
        assert!(labels.iter().any(|(s, _)| s == name), "{name}");
    }
    desk.open_controls("Paper and ink");
    assert!(desk.app.store.active.params.print.enabled);
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Paper grain"));
    desk.remove_effect("Paper and ink");
    assert!(!desk.app.store.active.params.print.present());
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Paper and ink"));
    desk.app.step_history(Step::Back);
    assert!(desk.app.store.active.params.print.enabled);
    assert_eq!(desk.app.store.active.params.print.grain, 22.);
}

#[test]
fn new_effects_keep_detail_controls_folded() {
    use halfgrain::engine::effects::{Effect, EffectKind};
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Image"] {
        desk.open_controls(title);
    }
    for (kind, primary, label) in [
        (EffectKind::Glow, "Strength", "Threshold"),
        (EffectKind::Phosphor, "Strength", "Persistence"),
        (EffectKind::Chromatic, "Strength", "Angle"),
        (EffectKind::Separation, "Distance", "Angle"),
        (EffectKind::Erosion, "Wear", "Seed"),
        (EffectKind::Sort, "Run length", "Range"),
        (EffectKind::Slices, "Offset", "Shift"),
    ] {
        desk.app.store.active.params.effects = vec![Effect::new(kind)];
        assert!(desk.inspector_shows(primary));
        assert!(!desk.inspector_shows(label));
        desk.open_controls("Advanced");
        assert!(desk.inspector_shows(label));
    }
}

#[test]
fn effect_menu_offers_pixel_tools_and_image_owns_the_filters() {
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Image"] {
        desk.open_controls(title);
    }
    desk.effect_toolbar(false);
    let entries = desk.draw(vec![]);
    for label in [
        "Light",
        "Ink",
        "Distortion",
        "Phosphor",
        "Scanlines",
        "Ink separation",
        "Pixel erosion",
    ] {
        assert!(entries.iter().any(|(s, _)| s == label), "missing {label}");
    }
    for label in [
        "Blur",
        "Sharpen",
        "Median",
        "Gaussian noise",
        "Channel shift",
    ] {
        assert!(
            !entries.iter().any(|(s, _)| s == label),
            "duplicate {label}"
        );
    }
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Effects"] {
        desk.open_controls(title);
    }
    assert!(desk.inspector_shows("Blur"));
    assert!(!desk.inspector_shows("Median"));
    desk.open_controls("Advanced");
    assert!(desk.inspector_shows("Median"));
    assert!(desk.inspector_shows("Gaussian noise"));
}
