use super::*;

#[test]
fn typed_numbers_wait_and_make_one_undo_step() {
    let mut desk = Desk::new();
    let (slider, number) = desk.row("Pixel size");
    let before = desk.app.store.active.params.clone();
    let revision = desk.app.revision;
    desk.type_into(number, "12");
    assert_eq!(
        desk.app.store.active.params, before,
        "typing must not change settings"
    );
    assert_eq!(desk.app.revision, revision);
    desk.key(Key::Enter);
    assert_eq!(desk.app.store.active.params.size, 12.);
    assert_eq!(desk.app.revision, revision + 1);
    assert_eq!(desk.app.store.active.undo.len(), 1);
    assert_eq!(desk.app.store.active.undo[0].value, before);

    desk.type_into(number, "20");
    desk.key(Key::Escape);
    assert_eq!(desk.app.store.active.params.size, 12., "Escape cancels");
    assert_eq!(desk.app.store.active.undo.len(), 1);

    let (angle, _) = desk.row("Ink bleed");
    desk.type_into(number, "5");
    desk.press(angle, true);
    desk.draw(vec![]);
    desk.press(angle, false);
    desk.draw(vec![]);
    assert_eq!(desk.app.store.active.params.size, 5.);
    assert!(desk.app.store.active.params.bleed > 0.);
    assert_eq!(desk.app.store.active.undo.len(), 3);
    desk.app.step_history(Step::Back);
    assert!(
        (desk.app.store.active.params.size == 12.) != (desk.app.store.active.params.bleed == 0.)
    );

    desk.app.store.active.undo.clear();
    desk.press(slider, true);
    let first = desk.app.store.active.params.size;
    for x in [10., 20., 30.] {
        desk.draw(vec![Event::PointerMoved(slider + vec2(x, 0.))]);
        desk.draw(vec![]);
    }
    assert!(desk.app.store.active.params.size > first);
    desk.press(slider + vec2(30., 0.), false);
    assert_eq!(desk.app.store.active.undo.len(), 1);
}

#[test]
fn sections_fold_without_touching_settings() {
    let mut desk = Desk::new();
    let before = desk.app.store.active.params.clone();
    for (title, inside) in [
        ("Pattern", "Ink bleed"),
        ("Colour", "Background"),
        ("Image", "Sharpen"),
    ] {
        for open in [false, true] {
            let texts = desk.draw(vec![]);
            let at = texts
                .iter()
                .filter(|t| t.0 == title)
                .map(|t| t.1)
                .max_by(|a, b| a.left().total_cmp(&b.left()))
                .unwrap();
            let x = if open {
                desk.ctx.content_rect().right() - 6.
            } else {
                at.left() - 34.
            };
            let header = pos2(x, at.center().y);
            desk.press(header, true);
            desk.press(header, false);
            let texts = desk.draw(vec![]);
            assert_eq!(texts.iter().any(|t| t.0 == inside), open, "{title}");
            assert!(!texts.iter().any(|t| t.0 == "Solo" || t.0 == "Adjustments"));
        }
    }
    assert_eq!(desk.app.store.active.params, before);
    assert!(desk.app.store.active.undo.is_empty());
}

#[test]
fn styles_are_available_outside_the_sidebar() {
    let mut desk = Desk::new();
    assert!(desk.left_text("File").x < desk.left_text("Styles").x);
    assert!(desk.left_text("Patterns").x < desk.left_text("Palettes").x);
    desk.click_left("Styles");
    assert!(desk.draw(vec![]).iter().any(|(s, _)| s == "Saved styles"));
    assert_eq!(desk.app.workspace.tab, Tab::Patterns);
}

#[test]
fn side_panels_scroll_without_visible_bars() {
    let mut desk = Desk::new();
    desk.app.store.active.params.mode = Mode::Rgb;
    desk.app.store.active.params.sharpen = 20.;
    desk.app.store.active.params.print.enabled = true;
    let scroll = |desk: &mut Desk, pos| {
        desk.draw(vec![Event::PointerMoved(pos)]);
        desk.draw(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -28.),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        }]);
    };
    for (tab, label) in [(Tab::Patterns, "Jarvis"), (Tab::Palettes, "Lava lamp")] {
        desk.app.workspace.tab = tab;
        desk.draw(vec![]);
        let at = desk.left_text(label);
        let footer = (tab == Tab::Palettes).then(|| desk.left_text("Current image"));
        if let Some(image) = footer {
            assert!(desk.left_text("My palettes").y < at.y);
            assert!(image.y > 750.);
        }
        scroll(&mut desk, at);
        assert!(desk.left_text(label).y < at.y);
        if let Some(image) = footer {
            assert_eq!(desk.left_text("Current image"), image);
        }
    }
    let image = |desk: &mut Desk| {
        desk.draw(vec![])
            .into_iter()
            .find(|(s, r)| s == "Image" && r.left() > 1000.)
            .unwrap()
            .1
            .center()
    };
    let at = image(&mut desk);
    scroll(&mut desk, at);
    assert!(image(&mut desk).y < at.y);
}

#[test]
fn inspector_sections_fold_independently() {
    let mut desk = Desk::new();
    desk.open_controls("Image");
    desk.open_controls("Colour");
    let labels = desk.draw(vec![]);
    assert!(labels.iter().any(|t| t.0 == "Ink bleed"));
    assert!(
        !labels
            .iter()
            .any(|t| t.0 == "Sharpen" || t.0 == "Background")
    );
    desk.open_controls("Colour");
    let labels = desk.draw(vec![]);
    assert!(labels.iter().any(|t| t.0 == "Background"));
    assert!(!labels.iter().any(|t| t.0 == "Sharpen"));
    assert!(desk.app.store.active.undo.is_empty());
}

#[test]
fn image_drag_keeps_automatic_inks_until_release() {
    let mut desk = Desk::new();
    desk.app.store.active.params.mode = Mode::Indexed;
    desk.app.refresh();
    desk.settle();
    let (at, _) = desk.row("Blur");
    let original = desk.app.extracted.clone().unwrap();
    desk.press(at, true);
    for dx in [0., 2., 5.] {
        desk.draw(vec![Event::PointerMoved(at + vec2(dx, 0.))]);
        desk.settle();
        assert!(desk.app.store.active.params.blur > 0.);
        assert_eq!(desk.app.extracted.as_ref(), Some(&original));
    }
    desk.press(at + vec2(5., 0.), false);
    desk.settle();
    assert!(desk.app.store.active.params.palette.is_none());
    let expected = halfgrain::engine::RenderRequest::preview(
        &desk.app.doc().unwrap().source,
        &desk.app.store.active.params,
        desk.app.quality,
        4096,
    )
    .render()
    .unwrap();
    assert_eq!(desk.app.extracted, expected.palette);
    desk.app.step_history(Step::Back);
    desk.settle();
    assert_eq!(desk.app.extracted.as_ref(), Some(&original));
    let locked = original[0].source;
    desk.app.toggle_lock(locked);
    desk.app.refresh();
    desk.settle();
    let (at, _) = desk.row("Hue");
    desk.press(at, true);
    desk.draw(vec![Event::PointerMoved(at + vec2(10., 0.))]);
    desk.settle();
    let inks = desk.app.extracted.as_ref().unwrap();
    assert!(inks.contains(&Swatch::new(locked)));
    assert_ne!(inks, &original);
    desk.press(at + vec2(10., 0.), false);
    desk.settle();
    assert!(desk.app.store.active.params.palette.is_none());
}

#[test]
fn levels_drag_preserves_midpoint_and_typed_values_undo() {
    let mut desk = Desk::new();
    let labels = desk.draw(vec![]);
    let label = labels.iter().find(|(s, _)| s == "Levels").unwrap().1;
    let field = |name: &str| {
        labels
            .iter()
            .find(|(s, r)| {
                s == name
                    && r.left() > label.right()
                    && (r.center().y - label.center().y).abs() < 4.
            })
            .unwrap()
            .1
            .center()
    };
    let original = desk.app.store.active.params.clone();
    let at = pos2(label.left() + 7., label.center().y + 27.);
    desk.press(at, true);
    for dx in 1..=90 {
        desk.draw(vec![Event::PointerMoved(at + vec2(dx as f32, 0.))]);
    }
    let p = &desk.app.store.active.params;
    assert!(p.black > 60. && p.black < 110., "black {}", p.black);
    assert_eq!(p.mid, (p.black + (255. - p.black) * 128. / 255.).round());
    desk.draw(vec![Event::PointerMoved(at)]);
    desk.press(at, false);
    assert_eq!(desk.app.store.active.params, original);
    desk.type_into(field("255"), "192");
    assert_eq!(desk.app.store.active.params, original);
    desk.key(Key::Enter);
    assert_eq!(desk.app.store.active.params.white, 192.);
    assert_eq!(desk.app.store.active.params.mid, 96.);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params, original);
}

#[test]
fn sliding_panels_leave_the_image_in_place() {
    let mut desk = Desk::new();
    desk.app.preview.as_mut().unwrap().1 = (1600, 900);
    for view in [None, Some((1.25, vec2(-125., -90.)))] {
        desk.app.view = view;
        desk.draw(vec![]);
        let initial = desk.image_rect.unwrap();
        for (left, right) in [(true, false), (true, true), (false, true), (false, false)] {
            desk.app.workspace.hide_left = left;
            desk.app.workspace.hide_right = right;
            for _ in 0..20 {
                desk.draw(vec![]);
                assert_eq!(desk.image_rect, Some(initial));
            }
        }
    }
    desk.app.fit_canvas();
    desk.draw(vec![]);
    let fitted = desk.image_rect.unwrap();
    desk.app.workspace.hide_left = true;
    for _ in 0..20 {
        desk.draw(vec![]);
    }
    assert_eq!(desk.image_rect, Some(fitted));
    desk.app.fit_canvas();
    desk.draw(vec![]);
    assert!(desk.image_rect.unwrap().width() > fitted.width());
}

#[test]
fn side_panels_slide_and_return_to_their_positions() {
    let mut desk = Desk::new();
    let position = |desk: &mut Desk| {
        let labels = desk.draw(vec![]);
        let x = |name: &str| {
            labels
                .iter()
                .find(|(s, _)| s == name)
                .map(|(_, rect)| rect.left())
        };
        (x("Patterns"), x("Colour"))
    };
    let original = position(&mut desk);
    let (Some(left), Some(right)) = original else {
        panic!("missing panel")
    };
    for (hide, target) in [(true, (None, None)), (false, original)] {
        desk.app.workspace.hide_left = hide;
        desk.app.workspace.hide_right = hide;
        let frames: Vec<_> = (0..20).map(|_| position(&mut desk)).collect();
        if !hide {
            assert_ne!(frames[6], original, "slide ended too early");
        }
        assert!(
            frames
                .iter()
                .any(|&(l, r)| l.is_some_and(|x| x < left) && r.is_some_and(|x| x > right)),
            "{frames:?}"
        );
        assert_eq!(frames.last(), Some(&target));
    }
}

#[test]
fn inspector_width_tracks_only_manual_resizing() {
    use halfgrain::engine::effects::{Effect, EffectKind};
    let mut desk = Desk::new();
    let edge = |d: &mut Desk| {
        d.draw(vec![])
            .into_iter()
            .find(|(name, rect)| name == "Colour" && rect.left() > 850.)
            .unwrap()
            .1
            .left()
    };
    let initial = edge(&mut desk);
    let boundary = pos2(1068., 300.);
    desk.draw(vec![Event::PointerMoved(boundary)]);
    desk.press(boundary, true);
    let end = boundary + vec2(24., 0.);
    desk.draw(vec![Event::PointerMoved(end)]);
    desk.press(end, false);
    let resized = edge(&mut desk);
    assert!(resized > initial + 10.);
    for (i, kind) in EffectKind::ALL.into_iter().enumerate() {
        desk.app.store.active.params.effects.push(Effect {
            id: i as u32 + 1,
            ..Effect::new(kind)
        });
        assert_eq!(edge(&mut desk), resized, "{kind:?}");
    }
    desk.app.store.active.params.print.enabled = true;
    for (mode, _) in Mode::ALL {
        desk.app.store.active.params.mode = mode;
        assert_eq!(edge(&mut desk), resized, "{mode:?}");
    }
    assert_eq!(edge(&mut desk), resized);
}

#[test]
fn drawing_the_inspector_preserves_precise_project_values() {
    let mut desk = Desk::new();
    desk.app.select_pattern(Algorithm::Dots45);
    desk.app.store.active.params.size = 5.25;
    desk.app.store.active.params.angle = 123.75;
    desk.app.store.active.params.bleed = 8.25;
    let before = desk.app.store.active.params.clone();
    desk.row("Angle");
    desk.draw(vec![]);
    assert_eq!(desk.app.store.active.params.size, before.size);
    assert_eq!(desk.app.store.active.params.angle, before.angle);
    assert_eq!(desk.app.store.active.params.bleed, before.bleed);
}

#[test]
fn fractional_ink_amount_commits_once_and_survives_undo() {
    let mut desk = Desk::new();
    let (_, number) = desk.row("Ink bleed");
    desk.type_into(number, "12.25");
    desk.key(Key::Enter);
    assert_eq!(desk.app.store.active.params.bleed, 12.25);
    assert_eq!(desk.app.store.active.undo.len(), 1);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params.bleed, 0.);
    desk.app.step_history(Step::Forward);
    desk.draw(vec![]);
    assert_eq!(desk.app.store.active.params.bleed, 12.25);
}

fn style_control(d: &mut Desk, label: &str) -> Pos2 {
    d.draw(vec![]);
    d.draw(vec![])
        .into_iter()
        .rev()
        .find(|(t, _)| t == label)
        .unwrap_or_else(|| panic!("Missing style control {label}"))
        .1
        .center()
}

fn click_style(d: &mut Desk, label: &str) {
    let at = style_control(d, label);
    d.press(at, true);
    d.press(at, false);
    d.draw(vec![]);
}

#[test]
fn styles_browse_without_editing_and_apply_on_confirmation() {
    let mut d = Desk::new();
    let original = d.app.store.active.params.clone();
    d.click_left("Styles");
    assert!(d.app.commands_blocked());
    click_style(&mut d, "Newsprint");
    assert_eq!(d.app.store.active.params, original);
    click_style(&mut d, "Close");
    assert!(!d.app.commands_blocked());
    assert_eq!(d.app.store.active.params, original);
    d.click_left("Styles");
    click_style(&mut d, "Etching");
    click_style(&mut d, "Apply");
    assert_eq!(d.app.store.active.params.algorithm, Algorithm::Lines45);
    assert!(d.app.store.active.params.split_enabled());
    assert_eq!(
        d.app.store.active.params.algorithm_for(0, true),
        Algorithm::Stipple
    );
    assert_eq!(d.app.store.active.params.output, original.output);
    assert!(!d.app.commands_blocked());
}

#[test]
fn styles_apply_both_poolside_plates_as_one_edit() {
    let mut d = Desk::new();
    let original = d.app.store.active.params.clone();
    d.click_left("Styles");
    click_style(&mut d, "Poolside");
    click_style(&mut d, "Apply");
    let p = &d.app.store.active.params;
    assert_eq!(p.mode, Mode::Overprint);
    assert_eq!(p.algorithm_for(0, false), Algorithm::Circle);
    assert_eq!(p.algorithm_for(1, false), Algorithm::BlueNoise);
    d.app.step_history(Step::Back);
    assert_eq!(d.app.store.active.params, original);
}

#[test]
fn styles_save_current_and_confirm_removal() {
    let mut d = Desk::new();
    let original = d.app.store.active.params.clone();
    d.click_left("Styles");
    click_style(&mut d, "Newsprint");
    let field = style_control(&mut d, "Style name");
    d.type_into(field, " Newsprint ");
    click_style(&mut d, "Save current");
    assert_eq!(d.app.saved_settings["Newsprint"], original);
    click_style(&mut d, "Remove…");
    click_style(&mut d, "Cancel");
    assert_eq!(d.app.saved_settings.len(), 1);
    click_style(&mut d, "Remove…");
    click_style(&mut d, "Remove");
    assert!(d.app.saved_settings.is_empty());
    click_style(&mut d, "Presets");
    click_style(&mut d, "Newsprint");
    click_style(&mut d, "Apply");
    assert_eq!(d.app.store.active.params.algorithm, Algorithm::Dots45);
}

#[test]
fn styles_apply_saved_motion() {
    use halfgrain::engine::temporal::MotionKind;
    let mut d = Desk::new();
    let mut style = d.app.store.active.params.clone();
    style.temporal.kind = MotionKind::Beam;
    d.app.saved_settings.insert("Scan".into(), style);
    d.click_left("Styles");
    click_style(&mut d, "Scan");
    click_style(&mut d, "Apply");
    assert_eq!(d.app.store.active.params.temporal.kind, MotionKind::Beam);
}

#[test]
fn narrow_library_tabs_fit_and_icons_select_the_tab() {
    let mut desk = Desk::new();
    desk.app.studio.player.open = true;
    let width = 218. - 24.;
    let mut out = desk.ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.set_width(width);
        desk.app.sidebar(ui);
    });
    out.textures_delta.clear();
    for (i, name, tab) in [
        (1, "Palettes", Tab::Palettes),
        (2, "Motion", Tab::Motion),
        (0, "Patterns", Tab::Patterns),
    ] {
        let label = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t.visual_bounding_rect()),
                _ => None,
            })
            .unwrap();
        let left = i as f32 * width / 3.;
        assert!(
            label.left() - 18. >= left && label.right() <= left + width / 3.,
            "{name} {label:?}"
        );
        let label = desk
            .draw(vec![])
            .into_iter()
            .find(|(s, r)| s == name && r.left() < 244.)
            .unwrap()
            .1;
        let icon = pos2(label.left() - 13., label.center().y);
        desk.press(icon, true);
        desk.press(icon, false);
        assert_eq!(desk.app.workspace.tab, tab);
    }
}

#[test]
fn toolbar_actions_fit_beside_preview_modes() {
    let mut desk = Desk::new();
    for size in [vec2(760., 480.), vec2(1380., 880.)] {
        desk.draw_at(vec![], size);
        let labels = desk.draw_at(vec![], size);
        assert!(!labels.iter().any(|(s, r)| s == "Adjusted" && r.top() < 40.));
        let mut right = 0.;
        for name in [
            "File",
            "Styles",
            "Snapshots",
            "Original",
            "Split",
            "Dithered",
            "100%",
            "Fit",
            "Export…",
        ] {
            let rect = labels
                .iter()
                .find(|(s, r)| s == name && r.top() < 40.)
                .unwrap_or_else(|| panic!("missing {name}"))
                .1;
            assert!(
                rect.left() > right && rect.right() < size.x,
                "{name} {rect:?}"
            );
            right = rect.right();
        }
    }
}
