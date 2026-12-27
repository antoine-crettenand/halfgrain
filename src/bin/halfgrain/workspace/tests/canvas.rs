use super::*;

#[test]
fn compare_drag_and_canvas_shortcuts() {
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = App::new(&cc, vec![]);
    let mut frame = eframe::Frame::_new_kittest();
    app.workspace.mode = Preview::Split;
    app.workspace.hide_left = true;
    app.workspace.hide_right = true;
    let mut draw = |app: &mut App, events: Vec<Event>| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(760., 480.))),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| app.ui(ui, &mut frame))
            .textures_delta
            .clear();
    };
    app.wait_for(&ctx, "rendering the split preview", |a| {
        a.preview.frame().is_some()
    });
    draw(&mut app, vec![]);
    let p = pos2(380., 240.);
    let q = pos2(475., 240.);
    let press = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    draw(&mut app, vec![Event::PointerMoved(p)]);
    draw(&mut app, vec![press(p, true)]);
    draw(&mut app, vec![Event::PointerMoved(q)]);
    draw(&mut app, vec![press(q, false)]);
    assert!((app.workspace.split.unwrap() - 0.625).abs() < 0.01);
    assert!(app.view.is_none(), "Dragging the divider should not pan");
    let command = |key| {
        vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }]
    };
    draw(&mut app, command(Key::Num1));
    assert_eq!(app.workspace.zoom * ctx.pixels_per_point(), 1.);
    draw(&mut app, command(Key::Num0));
    assert!(app.view.is_none());
    draw(&mut app, command(Key::Backslash));
    assert!(!app.workspace.hide_left && !app.workspace.hide_right);
    for layout in [(true, false), (false, true), (false, false)] {
        (app.workspace.hide_left, app.workspace.hide_right) = layout;
        draw(&mut app, command(Key::Backslash));
        assert!(app.workspace.hide_left && app.workspace.hide_right);
        draw(&mut app, command(Key::Backslash));
        assert_eq!((app.workspace.hide_left, app.workspace.hide_right), layout);
    }
}

#[test]
fn a_failed_preview_explains_itself_only_while_it_fails() {
    let mut desk = Desk::new();
    desk.app.store.active.params.algorithm = Algorithm::Dots45;
    let fine = desk.app.store.active.params.output;
    desk.app.store.active.params.output = Output::Custom {
        width: 20_000,
        height: 20_000,
    };
    desk.app.refresh();
    let wait = TestWait::new("showing the output size warning");
    let complains = |desk: &mut Desk| {
        let texts = desk.draw(vec![]);
        texts
            .iter()
            .any(|t| t.0.contains("200 MP") || t.0.contains("too large") || t.0.contains("exceed"))
    };
    while !complains(&mut desk) {
        wait.poll(&desk.app);
    }
    desk.app.store.active.params.output = fine;
    desk.app.refresh();
    desk.settle();
    assert!(!complains(&mut desk));
}

#[test]
fn keyboard_zoom_keeps_the_middle_of_the_canvas() {
    let mut desk = Desk::new();
    desk.app.view = Some((2., vec2(-300., -200.)));
    desk.draw(vec![]);
    let mut press = |key| {
        desk.draw(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }]);
        desk.app.view.unwrap()
    };
    let (zoom, near) = press(Key::Plus);
    assert_eq!(zoom, 2.5);
    let (zoom, back) = press(Key::Minus);
    assert!((zoom - 2.).abs() < 1e-4);
    assert!((back - vec2(-300., -200.)).length() < 0.01, "{back:?}");
    let middle = (vec2(-300., -200.) * 1.25 - near) / 0.25;
    assert!(middle.x > 300. && middle.y > 300., "{middle:?}");
}

#[test]
fn slow_drags_use_a_draft_until_release() {
    let mut desk = Desk::new();
    desk.app.preview.note_duration(
        desk.app.preview.quality(),
        std::time::Duration::from_millis(100),
    );
    let (slider, _) = desk.row("Pixel size");
    desk.press(slider, true);
    desk.draw(vec![Event::PointerMoved(slider + vec2(20., 0.))]);
    assert!(desk.app.preview.latest().quality == Quality::Draft && desk.app.dragging);
    assert!(
        desk.app.preview.frame().is_some(),
        "the last picture stays up"
    );
    let revision = desk.app.revision;
    desk.press(slider + vec2(20., 0.), false);
    assert_eq!(desk.app.preview.latest().quality, Quality::Standard);
    assert_eq!(desk.app.revision, revision, "nothing but detail changed");
    desk.settle();
    assert_eq!(desk.app.preview.settled_id(), desk.app.preview.latest().id);
}

#[test]
fn quality_keeps_the_canvas_and_automatic_inks() {
    let mut desk = Desk::new();
    desk.app.store.active.params.mode = Mode::Indexed;
    desk.app.store.active.params.algorithm = Algorithm::Dots45;
    desk.app.refresh();
    desk.settle();
    let inks = desk.app.extracted.clone();
    let cover = desk.app.preview.frame().unwrap().cover;
    assert!(inks.is_some());
    for q in Quality::ALL {
        desk.app.set_quality(q);
        desk.settle();
        assert_eq!(desk.app.extracted, inks, "{q:?}");
        assert_eq!(desk.app.preview.frame().unwrap().cover, cover);
    }
    assert!(desk.app.store.active.undo.is_empty());
}

#[test]
fn original_tiles_follow_the_visible_region_at_image_edges() {
    let ctx = egui::Context::default();
    let src = Source::new(513, 2, 513, 2, &[10, 20, 30, 255].repeat(1026));
    let mut tiles = HashMap::new();
    let area = Rect::from_min_size(Pos2::ZERO, vec2(513., 2.));
    ctx.run_ui(Default::default(), |ui| {
        draw_original(
            &ui.painter().with_clip_rect(area),
            &src,
            &mut tiles,
            area,
            Vec2::splat(1.),
        );
        assert_eq!(tiles.len(), 2);
        let edge = Rect::from_min_max(pos2(512., 0.), area.max);
        draw_original(
            &ui.painter().with_clip_rect(edge),
            &src,
            &mut tiles,
            area,
            Vec2::splat(1.),
        );
        assert_eq!(tiles.len(), 1);
        assert_eq!(tiles[&(1, 0)].resolution(), [1, 2]);
    })
    .textures_delta
    .clear();
}

fn drag(desk: &mut Desk, from: Pos2, to: Pos2) {
    desk.press(from, true);
    desk.draw(vec![Event::PointerMoved(from.lerp(to, 0.5))]);
    desk.draw(vec![Event::PointerMoved(to)]);
    desk.press(to, false);
}

#[test]
fn field_painting_and_moving_are_one_undo_each_and_do_not_pan() {
    let mut desk = Desk::new();
    desk.app.studio.player.open = true;
    desk.click_left("Motion");
    desk.click_left("Field");
    desk.click_left("Draw");
    assert!(desk.app.workspace.mode == Preview::Dithered);
    let rect = desk.image_rect.unwrap();
    let start = rect.center() - vec2(rect.width() * 0.25, 0.);
    let end = rect.center() + vec2(rect.width() * 0.25, 0.);
    let field = |desk: &Desk| desk.app.doc().unwrap().book.timeline.timing.clone();
    assert!(field(&desk).is_empty());
    drag(&mut desk, start, end);
    let painted = field(&desk);
    assert!(desk.app.studio.player.previewing());
    assert!(desk.app.view.is_none());
    for x in [0.25, 0.5, 0.75] {
        assert!(painted.sample(x, 0.5) > 0.99);
    }
    assert_eq!(painted.sample(0.5, 0.25), 0.);
    desk.app.step_history(Step::Back);
    assert!(field(&desk).is_empty());
    desk.app.step_history(Step::Forward);
    assert_eq!(field(&desk), painted);
    desk.click_left("Move");
    drag(
        &mut desk,
        rect.center(),
        rect.center() + vec2(0., rect.height() * 0.25),
    );
    assert!(field(&desk).sample(0.5, 0.75) > 0.99);
    assert_eq!(field(&desk).sample(0.5, 0.5), 0.);
    desk.app.step_history(Step::Back);
    assert_eq!(field(&desk), painted);
    desk.click_left("Erase");
    desk.press(rect.center(), true);
    desk.press(rect.center(), false);
    assert_eq!(field(&desk).sample(0.5, 0.5), 0.);
    assert!(field(&desk).sample(0.25, 0.5) > 0.99);
    desk.click_left("Ramp");
    drag(&mut desk, start, end);
    assert_eq!(field(&desk).sample(0.1, 0.4), 0.);
    assert_eq!(field(&desk).sample(0.9, 0.4), 1.);
    assert!((field(&desk).sample(0.5, 0.4) - 0.5).abs() < 0.01);
    desk.click_left("Enabled");
    assert!(!field(&desk).enabled);
    desk.key(Key::Escape);
    let old = field(&desk);
    drag(&mut desk, start, end);
    assert!(desk.app.view.is_some());
    assert_eq!(field(&desk), old);
    let clear = pos2(
        desk.app.workspace.fit_insets.x
            - f32::from(design::PANEL_PADDING)
            - design::CONTROL_HEIGHT / 2.,
        desk.left_text("Draw").y,
    );
    desk.press(clear, true);
    desk.press(clear, false);
    assert!(field(&desk).is_empty());
    desk.app.step_history(Step::Back);
    assert_eq!(field(&desk), old);
}

fn import_field_mask(desk: &mut Desk) {
    let path = std::env::temp_dir().join(format!(
        "hg-field-mask-{}-{:?}.png",
        std::process::id(),
        std::thread::current().id()
    ));
    image::GrayImage::from_fn(8, 4, |x, _| image::Luma([if x < 4 { 64 } else { 191 }]))
        .save(&path)
        .unwrap();
    let before = desk.app.doc().unwrap().book.timeline.timing.clone();
    desk.app
        .studio
        .player
        .timing
        .import(&desk.ctx, &before, path.clone());
    let wait = TestWait::new("opening the field mask");
    while !desk.draw(vec![]).iter().any(|(s, _)| s == "Apply mask") {
        wait.poll(&desk.app);
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn field_mask_placement_only_changes_the_field_on_apply() {
    let mut desk = Desk::new();
    desk.app.studio.player.open = true;
    desk.click_left("Motion");
    desk.click_left("Field");
    desk.click_left("Draw");
    let rect = desk.image_rect.unwrap();
    desk.press(rect.center(), true);
    desk.press(rect.center(), false);
    desk.click_left("Done");
    let field = |desk: &Desk| desk.app.doc().unwrap().book.timeline.timing.clone();
    let painted = field(&desk);
    assert!(!painted.is_empty());

    desk.app.workspace.mode = Preview::Split;
    import_field_mask(&mut desk);
    assert!(desk.app.workspace.mode == Preview::Dithered);
    desk.click_left("Mask only");
    desk.key(Key::Escape);
    assert!(desk.app.workspace.mode == Preview::Split);
    desk.left_text("Draw");
    assert_eq!(field(&desk), painted);
    import_field_mask(&mut desk);
    desk.click_left("Cancel");
    desk.left_text("Draw");
    assert_eq!(field(&desk), painted);

    import_field_mask(&mut desk);
    desk.click_left("Stretch");
    desk.click_left("Invert");
    let offset = rect.size() * 0.25;
    drag(&mut desk, rect.center(), rect.center() + offset);
    assert!(desk.app.view.is_none());
    assert_eq!(field(&desk), painted);
    desk.click_left("Apply mask");
    let placed = field(&desk);
    assert_eq!(placed.sample(0.15, 0.5), 0.);
    assert_eq!(placed.sample(0.5, 0.15), 0.);
    assert!((placed.sample(0.35, 0.35) - 191. / 255.).abs() < 0.01);
    desk.app.step_history(Step::Back);
    assert_eq!(field(&desk), painted);
    desk.app.step_history(Step::Back);
    assert!(field(&desk).is_empty());
}

#[test]
fn field_mask_outline_can_be_edited_with_the_brush() {
    let mut desk = Desk::new();
    desk.app.studio.player.open = true;
    desk.click_left("Motion");
    desk.click_left("Field");
    import_field_mask(&mut desk);
    desk.click_left("Stretch");
    desk.click_left("Outline");
    desk.left_text("Threshold");
    desk.left_text("Width");
    desk.left_text("Softness");
    assert!(desk.app.doc().unwrap().book.timeline.timing.is_empty());
    desk.click_left("Apply mask");
    let outline = desk.app.doc().unwrap().book.timeline.timing.clone();
    assert_eq!(outline.sample(0.25, 0.5), 0.);
    assert_eq!(outline.sample(0.75, 0.5), 0.);
    assert!(outline.sample(0.5, 0.5) > 0.99);

    desk.click_left("Draw");
    desk.click_left("Erase");
    let centre = desk.image_rect.unwrap().center();
    desk.press(centre, true);
    desk.press(centre, false);
    let edited = &desk.app.doc().unwrap().book.timeline.timing;
    assert_eq!(edited.sample(0.5, 0.5), 0.);
    assert!(edited.sample(0.5, 0.25) > 0.99);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.doc().unwrap().book.timeline.timing, outline);
}

#[test]
fn field_controls_fit_the_narrow_motion_browser() {
    let mut desk = Desk::new();
    desk.app.studio.player.open = true;
    desk.click_left("Motion");
    desk.click_left("Field");
    check_field_controls(&mut desk, false);
    desk.click_left("Draw");
    check_field_controls(&mut desk, true);
    desk.click_left("Overlay");
    desk.click_left("Done");
    assert!(desk.app.store.active.undo.is_empty());
    check_field_controls(&mut desk, false);
}

fn check_field_controls(desk: &mut Desk, editing: bool) {
    for width in [194., 220., 336.] {
        let mut frame = desk.ctx.run_ui(Default::default(), |ui| {
            ui.set_width(width);
            ui.set_height(580.);
            desk.app.sidebar(ui);
        });
        frame.textures_delta.clear();
        let controls: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|shape| {
                let egui::Shape::Text(text) = &shape.shape else {
                    return None;
                };
                Some((
                    text.galley.text(),
                    text.visual_bounding_rect(),
                    shape.clip_rect,
                ))
            })
            .collect();
        let find = |label: &str| controls.iter().find(|(text, _, _)| *text == label);
        let visible = |label: &str| {
            let (_, rect, clip) =
                find(label).unwrap_or_else(|| panic!("Missing {label} at {width}pt"));
            assert!(
                clip.expand(1.).contains_rect(*rect),
                "{label} clipped at {width}pt: {rect:?} in {clip:?}"
            );
            *rect
        };
        let title = visible("Field");
        let toggle = visible("Enabled");
        assert!(title.right() < toggle.left() && toggle.y_range().contains(title.center().y));
        assert_eq!(find("Overlay").is_some(), editing);
        assert_eq!(find("Import mask…").is_some(), !editing);
        let (first, second) = if editing {
            for label in ["Paint", "Erase", "Ramp", "Move", "Radius", "Softness"] {
                visible(label);
            }
            (visible("Done"), visible("Overlay"))
        } else {
            (visible("Draw"), visible("Import mask…"))
        };
        assert!(first.right() < second.left() && second.y_range().contains(first.center().y));
        visible("Delay");
        visible("Phase");
    }
}
