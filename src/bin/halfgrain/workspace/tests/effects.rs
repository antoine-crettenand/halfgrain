use super::*;

#[test]
fn drag_effect_between_stages_and_preview_the_input() {
    use halfgrain::engine::effects::{Effect, EffectKind};
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Image"] {
        desk.open_controls(title);
    }
    desk.app.params.effects = vec![
        Effect {
            id: 1,
            ..Effect::new(EffectKind::Glow)
        },
        Effect {
            id: 2,
            ..Effect::new(EffectKind::Blur)
        },
    ];
    desk.app.refresh();
    desk.settle();
    let original = desk.app.params.clone();
    let drag = |desk: &mut Desk, name: &str, target: &str, offset: f32| {
        let labels = desk.draw(vec![]);
        let label = |name: &str| {
            labels
                .iter()
                .find(|(s, r)| s == name && r.left() > 1000.)
                .unwrap()
                .1
        };
        let start = pos2(
            label("Before dithering").left() + 7.,
            label(name).center().y,
        );
        assert!(!labels.iter().any(|(s, _)| s == "Drop an effect here"));
        desk.press(start, true);
        desk.draw(vec![Event::PointerMoved(start + vec2(0., -8.))]);
        let compact = desk.draw(vec![]);
        assert!(
            !compact
                .iter()
                .any(|(s, _)| s == "Threshold" || s == "Radius")
        );
        let end = compact
            .iter()
            .find(|(s, r)| s == target && r.left() > 1000.)
            .unwrap()
            .1
            .center()
            + vec2(0., offset);
        desk.draw(vec![Event::PointerMoved(end)]);
        desk.press(end, false);
        let restored = desk.draw(vec![]);
        assert!(restored.iter().any(|(s, _)| s == "Threshold"));
    };
    desk.open_controls("Blur");
    drag(&mut desk, "Blur", "Glow", -5.);
    assert_eq!(
        desk.draw(vec![])
            .iter()
            .filter(|(s, _)| s == "Radius")
            .count(),
        1
    );
    assert_eq!(desk.app.params.effects[0].id, 2);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.params, original);
    drag(&mut desk, "Glow", "Drop an effect here", 0.);
    let moved = desk.app.params.effects.iter().find(|e| e.before).unwrap();
    assert_eq!(moved.id, 1);
    let edited = desk.app.params.clone();
    desk.stage_button("Before dithering", true);
    desk.settle();
    assert!(desk.app.workspace.mode == Preview::Adjusted);
    assert!(desk.app.requested_adjusted);
    assert_eq!(
        desk.app.preview.as_ref().unwrap().1,
        desk.app.doc().unwrap().source.size()
    );
    desk.stage_button("Before dithering", true);
    desk.settle();
    assert!(desk.app.workspace.mode == Preview::Dithered);
    assert!(!desk.app.requested_adjusted);
    assert_eq!(desk.app.params, edited);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.params, original);
}

#[test]
fn effects_display_processing_order_and_keep_controls_with_the_effect() {
    use halfgrain::engine::effects::{Effect, EffectKind};
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Image"] {
        desk.open_controls(title);
    }
    desk.draw(vec![]);
    let click = |desk: &mut Desk, label: &str| {
        let pos = desk
            .draw(vec![])
            .into_iter()
            .find(|(s, r)| s == label && r.left() > 850.)
            .unwrap_or_else(|| panic!("missing {label}"))
            .1
            .center();
        desk.press(pos, true);
        desk.press(pos, false);
        desk.draw(vec![]);
    };
    desk.stage_button("After dithering", false);
    click(&mut desk, "Glow");
    assert_eq!(desk.app.params.effects[0].kind, EffectKind::Glow);
    assert!(!desk.app.params.effects[0].before);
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
    desk.stage_button("After dithering", false);
    click(&mut desk, "Paper and ink");
    click(&mut desk, "Paper and ink");
    desk.stage_button("Before dithering", false);
    click(&mut desk, "Blur");
    assert!(desk.app.params.effects[1].before);
    desk.app.params.effects.push(Effect {
        id: 3,
        ..Effect::new(EffectKind::Sort)
    });
    let before = desk.app.params.clone();
    let labels = desk.draw(vec![]);
    let y = |name: &str| {
        labels
            .iter()
            .find(|(s, r)| s == name && r.left() > 1000.)
            .unwrap_or_else(|| panic!("missing {name}"))
            .1
            .center()
            .y
    };
    let divider = format!("DITHERING  ·  {}", desk.app.params.algorithm.label());
    assert!(y("Blur") < y(&divider) && y(&divider) < y("Paper and ink"));
    assert!(y("Paper and ink") < y("Glow"));
    assert!(y("Glow") < y("Pixel sort"));
    assert!(!labels.iter().any(|(s, _)| s == "Seed"));
    click(&mut desk, "Glow");
    assert_eq!(before, desk.app.params);
    desk.remove_effect("Pixel sort");
    assert_eq!(desk.app.params.effects, before.effects[..2]);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.params, before);
}

#[test]
fn registration_and_wear_follow_the_active_print_settings() {
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Image"] {
        desk.open_controls(title);
    }
    desk.app.params.mode = Mode::Cmyk;
    desk.app.params.knockout = false;
    desk.stage_button("After dithering", false);
    desk.open_controls("Paper and ink");
    let visible = |desk: &mut Desk, name: &str| {
        desk.draw(vec![])
            .iter()
            .any(|(s, r)| s == name && r.left() > 1000.)
    };
    assert!(!visible(&mut desk, "X offset"));
    desk.open_controls("Registration");
    assert!(visible(&mut desk, "X offset"));
    assert!(!visible(&mut desk, "Seed"));
    desk.app.params.print.drift = 10.;
    assert!(visible(&mut desk, "Seed"));
    desk.app.params.knockout = true;
    assert!(!visible(&mut desk, "X offset"));
    assert!(!visible(&mut desk, "Seed"));
    desk.app.params.mode = Mode::Tonal;
    assert!(!visible(&mut desk, "Registration"));
    desk.open_controls("Wear");
    for label in ["Pressure", "Dropout", "Streaks"] {
        assert!(visible(&mut desk, label), "{label}");
    }
    desk.app.params.print.dropout = 5.;
    assert!(visible(&mut desk, "Seed"));
}

#[test]
fn print_controls_follow_grain_and_stock() {
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Image"] {
        desk.open_controls(title);
    }
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Paper and ink"));
    desk.stage_button("After dithering", false);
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
    assert!(desk.app.params.print.bypassed && !desk.app.params.print.enabled);
    assert!(desk.draw(vec![]).iter().any(|(s, _)| s == "Paper and ink"));
    desk.press(checkbox, true);
    desk.press(checkbox, false);
    assert!(desk.app.params.print.enabled && !desk.app.params.print.bypassed);
    desk.app.params.print.grain = 22.;
    let labels = desk.draw(vec![]);
    for name in ["Custom", "Fibre scale", "Seed"] {
        assert!(labels.iter().any(|(s, _)| s == name), "{name}");
    }
    desk.open_controls("Paper and ink");
    assert!(desk.app.params.print.enabled);
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Paper grain"));
    desk.remove_effect("Paper and ink");
    assert!(!desk.app.params.print.present());
    assert!(!desk.draw(vec![]).iter().any(|(s, _)| s == "Paper and ink"));
    desk.app.step_history(Step::Back);
    assert!(desk.app.params.print.enabled);
    assert_eq!(desk.app.params.print.grain, 22.);
}

#[test]
fn new_effects_keep_detail_controls_folded() {
    use halfgrain::engine::effects::{Effect, EffectKind};
    let mut desk = Desk::new();
    for title in ["Pattern", "Colour", "Image"] {
        desk.open_controls(title);
    }
    for (kind, label) in [
        (EffectKind::Sharpen, "Threshold"),
        (EffectKind::Noise, "Seed"),
    ] {
        desk.app.params.effects = vec![Effect::new(kind)];
        let visible = |desk: &mut Desk, name: &str| {
            desk.draw(vec![])
                .iter()
                .any(|(t, r)| t == name && r.left() > 1000.)
        };
        assert!(visible(&mut desk, "Strength"));
        assert!(!visible(&mut desk, label));
        assert!(!visible(&mut desk, "Radius"));
        desk.open_controls("Advanced");
        assert!(visible(&mut desk, label));
        assert_eq!(visible(&mut desk, "Radius"), kind == EffectKind::Sharpen);
    }
}
