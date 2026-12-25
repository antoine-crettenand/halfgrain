use super::*;

fn layout(desk: &mut Desk, size: Vec2) -> egui::FullOutput {
    for _ in 0..3 {
        desk.draw_at(vec![], size);
    }
    desk.frame_at(vec![], size)
}

fn label(frame: &egui::FullOutput, name: &str) -> Rect {
    frame
        .shapes
        .iter()
        .rev()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {name}"))
}

fn button(frame: &egui::FullOutput, name: &str) -> Rect {
    let text = label(frame, name);
    frame
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(r) if r.rect.contains(text.center()) => Some(r.rect),
            _ => None,
        })
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap_or_else(|| panic!("Missing button {name}"))
}

fn aligned(a: f32, b: f32) {
    assert!((a - b).abs() <= 0.5, "{a} vs {b}");
}

#[test]
fn slider_fill_uses_the_range_instead_of_the_reset_value() {
    for (range, reset, mut value, from, to, tick) in [
        (0.0..=100., 50., 50., 0., 0.5, false),
        (0.0..=100., 50., 25., 0., 0.25, false),
        (1.0..=25., 3., 7., 0., 0.25, false),
        (-100.0..=100., 0., -50., 0.25, 0.5, true),
        (-20.0..=60., 20., 40., 0.25, 0.75, true),
    ] {
        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            widgets::slider(ui, "Strength", &mut value, range.clone(), 1., reset);
        });
        output.textures_delta.clear();
        let mut lines = output.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { points, .. } => Some(*points),
            _ => None,
        });
        let [left, right] = lines.next().unwrap();
        let [start, end] = lines.next().expect("Missing slider fill");
        aligned(start.x, egui::lerp(left.x..=right.x, from));
        aligned(end.x, egui::lerp(left.x..=right.x, to));
        assert_eq!(lines.any(|[a, b]| a.x == b.x), tick);
    }
}

#[test]
fn pattern_dividers_only_appear_between_sections() {
    let mut desk = Desk::new();
    desk.click_left("Diffusion");
    let tabs = desk.left_text("Patterns");
    let right = desk.left_text("Palettes").x;
    let first = desk.left_text("Diffusion").y;
    let second = desk.left_text("Ordered").y;
    let frame = desk.frame_at(vec![], vec2(1380., 880.));
    let lines = frame.shapes.iter().filter_map(|s| match &s.shape {
        egui::Shape::LineSegment { points: [a, b], .. }
            if a.y == b.y && a.x < tabs.x && b.x > right =>
        {
            Some(a.y)
        }
        _ => None,
    });
    assert_eq!(
        lines
            .clone()
            .filter(|y| (tabs.y..first).contains(y))
            .count(),
        0
    );
    assert_eq!(lines.filter(|y| (first..second).contains(y)).count(), 1);
}

#[test]
fn preview_buttons_are_centred_under_the_window_title() {
    let mut desk = Desk::new();
    desk.app.store.active.params.invert = true;
    for scale in [1., 2.] {
        desk.ctx.set_pixels_per_point(scale);
        for width in [
            760., 761., 900., 923., 924., 960., 1049., 1050., 1380., 1381., 1382., 1920.,
        ] {
            desk.app
                .workspace
                .feedback
                .applied(Step::Back, "Long history detail ".repeat(8));
            let mut frame = layout(&mut desk, vec2(width, 640.));
            let snapshots = button(&frame, "Snapshots");
            let original = button(&frame, "Original");
            let history = frame
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Rect(r)
                        if r.rect.left() > snapshots.right()
                            && r.rect.left() < original.left()
                            && r.rect.center().y == snapshots.center().y =>
                    {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(history.len(), 2);
            assert!(history[1].right() < original.left(), "{width} at {scale}x");
            let centre = button(&frame, "Split").center();
            frame.shapes.retain(|s| s.clip_rect.contains(centre));
            let [left, middle, right] =
                ["Original", "Split", "Dithered"].map(|name| button(&frame, name));
            assert_eq!(middle.center().x, width / 2., "{width} at {scale}x");
            assert_eq!(left.left(), width - right.right());
            assert_eq!(middle.left() - left.right(), design::SEGMENT_GAP);
            assert_eq!(right.left() - middle.right(), design::SEGMENT_GAP);
        }
    }
}

#[test]
fn toolbar_and_inspector_rows_are_centred() {
    let mut desk = Desk::new();
    for size in [vec2(760., 480.), vec2(960., 640.), vec2(1380., 880.)] {
        let frame = layout(&mut desk, size);
        let export = button(&frame, "Export…");
        for name in [
            "File",
            "Styles",
            "Snapshots",
            "Split",
            "Dithered",
            "100%",
            "Fit",
            "Export…",
        ] {
            let rect = button(&frame, name);
            aligned(rect.height(), design::CONTROL_HEIGHT);
            aligned(rect.center().y, export.center().y);
        }
        let pixel = label(&frame, "Pixel size");
        let value = label(&frame, "1.0");
        aligned(pixel.center().y, value.center().y);
        aligned(
            button(&frame, "1.0").right(),
            size.x - design::PANEL_PADDING as f32,
        );
    }
}

#[test]
fn dialog_actions_share_a_row_and_stay_inside_the_window() {
    for (action, secondary, summary) in [
        ("Apply", "Close", "JSON…"),
        ("Export…", "Close", "1000 × 1200 px · Native"),
        ("Render…", "Close", "2000 × 2400 px · Auto 2×"),
        ("Import", "Cancel", "10.000 s"),
    ] {
        let mut d = Desk::new();
        match action {
            "Apply" => d.app.workspace.styles = Some(crate::styles::Styles::new(&d.app)),
            "Export…" => d.app.export_open = true,
            "Render…" => {
                d.app.studio.player.open = true;
                d.app.studio.player.render_open = true;
            }
            _ => d.app.studio.imports.push_back(crate::timeline::Import::new(
                "test.mp4".into(),
                None,
                24,
                240,
            )),
        }
        for size in [vec2(760., 480.), vec2(1380., 880.)] {
            let frame = layout(&mut d, size);
            let primary = button(&frame, action);
            let close = button(&frame, secondary);
            aligned(primary.height(), design::ACTION_HEIGHT);
            aligned(close.height(), primary.height());
            aligned(close.center().y, primary.center().y);
            aligned(label(&frame, summary).center().y, primary.center().y);
            aligned(primary.left() - close.right(), design::GAP);
            assert!(primary.bottom() + design::DIALOG_PADDING as f32 <= size.y);
            if action == "Apply" {
                let save = button(&frame, "Save current");
                aligned(save.right(), primary.right());
                aligned(save.height(), button(&frame, "Style name").height());
            }
        }
    }
}

#[test]
fn style_presets_fit_above_the_save_row_without_scrolling() {
    let mut desk = Desk::new();
    desk.click_left("Styles");
    for size in [vec2(760., 480.), vec2(1380., 880.)] {
        let frame = layout(&mut desk, size);
        let tabs = label(&frame, "Presets");
        let save = button(&frame, "Save current");
        let first = ["Cyanotype", "Newsprint", "Poolside"].map(|name| label(&frame, name));
        let second = ["Etching", "Night bus", "Terminal"].map(|name| label(&frame, name));
        for (top, bottom) in first.into_iter().zip(second) {
            aligned(top.left(), bottom.left());
            aligned(top.top(), first[0].top());
            aligned(bottom.top(), second[0].top());
            assert!(tabs.bottom() < top.top() && top.bottom() < bottom.top());
            assert!(bottom.bottom() < save.top());
        }
    }
}

#[test]
fn saved_style_chips_follow_automatic_ink_edits_and_leave_room_for_the_name() {
    let mut desk = Desk::new();
    let name = "A long style name with a custom ink on an automatic palette";
    let inks = [[15; 3], [127; 3], [249; 3]];
    desk.app.saved_settings.insert(
        name.into(),
        Params {
            mode: Mode::Indexed,
            colours: 3,
            locked: inks.to_vec(),
            ink_edits: vec![(inks[0], [23, 87, 96])],
            disabled_inks: vec![inks[1]],
            ..Params::default()
        },
    );
    desk.click_left("Styles");
    let start = std::time::Instant::now();
    loop {
        let frame = layout(&mut desk, vec2(760., 480.));
        let title = label(&frame, name);
        let chips: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(r)
                    if r.rect.size() == Vec2::splat(9.)
                        && (r.rect.center().y - title.center().y).abs() < 3. =>
                {
                    Some(r)
                }
                _ => None,
            })
            .collect();
        if !chips.is_empty() {
            assert_eq!(chips.len(), 2);
            assert_eq!(chips[0].fill, Color32::from_rgb(23, 87, 96));
            assert_eq!(chips[1].fill, Color32::from_gray(249));
            assert!(title.right() + design::GAP <= chips[0].rect.left());
            break;
        }
        assert!(
            start.elapsed().as_secs() < 5,
            "Waiting for saved style colours"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn browser_content_starts_at_the_same_height_across_tabs() {
    let mut desk = Desk::new();
    desk.app.studio.player.open = true;
    for scale in [1., 2.] {
        desk.ctx.set_pixels_per_point(scale);
        for width in [194., 220., 336.] {
            let mut top = |tab| {
                desk.app.workspace.tab = tab;
                let mut frame = desk.ctx.run_ui(egui::RawInput::default(), |ui| {
                    ui.set_width(width);
                    desk.app.sidebar(ui);
                });
                frame.textures_delta.clear();
                frame
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t)
                            if matches!(t.galley.text(), "Diffusion" | "My palettes") =>
                        {
                            Some(t.visual_bounding_rect().top())
                        }
                        egui::Shape::Mesh(m) if tab == Tab::Motion => Some(m.calc_bounds().top()),
                        _ => None,
                    })
                    .unwrap()
            };
            let patterns = top(Tab::Patterns);
            aligned(patterns, top(Tab::Palettes));
            let motion = top(Tab::Motion);
            assert!((patterns - motion).abs() <= 1., "{patterns} vs {motion}");
        }
    }
}
