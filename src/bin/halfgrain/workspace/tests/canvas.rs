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
