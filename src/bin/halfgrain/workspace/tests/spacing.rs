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
fn toolbar_and_inspector_rows_are_centred() {
    let mut desk = Desk::new();
    for size in [vec2(760., 480.), vec2(960., 640.), vec2(1380., 880.)] {
        let frame = layout(&mut desk, size);
        let export = button(&frame, "Export…");
        for name in [
            "File",
            "Styles",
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
