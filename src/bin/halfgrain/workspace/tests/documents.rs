use super::*;

#[test]
fn export_format_and_custom_size_controls() {
    let mut desk = Desk::new();
    desk.app.export_open = true;
    desk.app.store.active.params.output = Output::Auto;
    let modal = |desk: &mut Desk| {
        desk.draw(vec![]);
        desk.draw(vec![])
            .into_iter()
            .filter(|(_, r)| (480.0..900.0).contains(&r.center().x))
            .collect::<Vec<_>>()
    };
    let click = |desk: &mut Desk, label: &str| {
        let rows = modal(desk);
        let at = rows
            .iter()
            .find(|(s, _)| s == label)
            .unwrap_or_else(|| panic!("{label} missing {rows:?}"))
            .1
            .center();
        desk.press(at, true);
        desk.press(at, false);
    };
    assert!(!modal(&mut desk).iter().any(|(s, _)| s == "Black only"));
    click(&mut desk, "SVG");
    click(&mut desk, "Black only");
    click(&mut desk, "Ink layers");
    let rows = modal(&mut desk);
    assert!(rows.iter().any(|(s, _)| s.contains("transparent PNG")));
    assert!(!rows.iter().any(|(s, _)| s == "Black only"));
    click(&mut desk, "PNG");
    click(&mut desk, "Source");
    click(&mut desk, "Custom");
    let (w, h) = desk.app.doc().unwrap().source.size();
    let rows = modal(&mut desk);
    let pos = rows
        .iter()
        .find(|(s, _)| s == &w.to_string())
        .unwrap_or_else(|| panic!("{rows:?}"))
        .1
        .center();
    desk.type_into(pos, &(w * 2).to_string());
    desk.key(Key::Enter);
    assert_eq!(
        desk.app.store.active.params.output,
        Output::Custom {
            width: w * 2,
            height: h * 2
        }
    );
    click(&mut desk, "Keep ratio");
    desk.app.store.active.params.output = Output::Custom {
        width: 20000,
        height: 20000,
    };
    let bad = modal(&mut desk);
    assert!(
        bad.iter().any(|(s, _)| s.contains("200 MP")),
        "{bad:?} {:?}",
        desk.app.store.active.params.output
    );
    click(&mut desk, "Auto");
    assert_eq!(desk.app.store.active.params.output, Output::Auto);
    click(&mut desk, "Close");
    assert!(!desk.app.export_open);
}

#[test]
fn recovery_preserves_each_document_for_the_same_source() {
    let mut d = Desk::new();
    let path = std::env::current_dir().unwrap().join("assets/sample.jpg");
    d.app.worker.open(vec![path.clone(), path.clone()]);
    let start = std::time::Instant::now();
    while d.app.store.docs().len() != 2 {
        d.app.receive(&d.ctx);
        assert!(start.elapsed().as_secs() < 10);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    for i in 0..2 {
        d.app.select(i);
        let (doc, _) = d.app.store.editing().unwrap();
        assert!(doc.book.pattern_locks.is_empty());
        doc.book
            .pattern_locks
            .insert(crate::patterns::Parameter::Angle, 20. + i as f64);
        doc.book.timeline.frames = 100 + i;
    }
    let data: serde_json::Value = serde_json::from_str(&d.app.recovery_data().unwrap()).unwrap();
    let drafts = data[path.to_str().unwrap()].as_array().unwrap();
    assert_eq!(drafts.len(), 2);
    assert_eq!(drafts[0]["draft"]["pattern_locks"]["Angle"], 20.);
    assert_eq!(drafts[1]["draft"]["pattern_locks"]["Angle"], 21.);
    assert_eq!(drafts[0]["draft"]["timeline"]["frames"], 100);
    assert_eq!(drafts[1]["draft"]["timeline"]["frames"], 101);
}

#[test]
fn unsaved_source_keeps_its_batch_draft_and_save_reservation() {
    let mut desk = Desk::new();
    let app = &mut desk.app;
    let path = std::env::temp_dir().join("halfgrain-draft.png");
    let target = path.with_extension("halfgrain");
    let mut book = projects::Book::new(
        halfgrain::project::SourceFile {
            name: "draft".into(),
            path: Some(path.clone()),
            bytes: Arc::from([1, 2, 3]),
        },
        None,
    );
    book.initialise(&app.store.active.params);
    assert!(!book.dirty(&app.store.active.params));
    app.store.editing().unwrap().0.book = book;
    app.store.active.params.invert = !app.store.active.params.invert;
    assert!(app.store.docs()[0].book.dirty(&app.store.active.params));
    let draft: serde_json::Value = serde_json::from_str(&app.recovery_data().unwrap()).unwrap();
    assert_eq!(
        draft[path.to_str().unwrap()][0]["draft"]["params"]["invert"],
        app.store.active.params.invert
    );
    app.store.editing().unwrap().0.book.saving = Some(target.clone().into());
    assert!(app.store.docs()[0].book.owns(&target));
    app.store.editing().unwrap().0.book.saving = None;
    assert!(!app.store.docs()[0].book.owns(&target));
}

#[test]
fn closing_another_picture_leaves_the_current_one_alone() {
    let mut desk = Desk::new();
    let wait = |desk: &mut Desk, done: &dyn Fn(&App) -> bool| {
        let start = std::time::Instant::now();
        while !done(&desk.app) {
            desk.draw(vec![]);
            assert!(start.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    desk.app.store.active.params.invert = !desk.app.store.active.params.invert;
    for n in [2, 3] {
        desk.app.worker.open_bytes(format!("{n}"), SAMPLE.into());
        wait(&mut desk, &|app| app.store.docs().len() == n);
    }
    let loaded = |app: &App| {
        app.tiles
            .contains_key(&(app.doc().unwrap().id, Algorithm::FloydSteinberg))
    };
    wait(&mut desk, &loaded);
    assert!(desk.app.tiles.len() < Group::Diffusion.members().len());
    desk.app.select(1);
    desk.settle();
    wait(&mut desk, &loaded);
    let patterns = desk.app.tiles.len();
    let view = Some((2., vec2(-300., -200.)));
    desk.app.view = view;
    let (revision, id) = (desk.app.revision, desk.app.store.docs()[1].id);
    for i in [2, 0] {
        desk.app.close(i);
        assert_eq!(desk.app.doc().unwrap().id, id);
        assert_eq!((desk.app.view, desk.app.revision), (view, revision));
        assert!(desk.app.preview.is_some());
    }
    assert!(desk.app.tiles.keys().all(|k| k.0 == id), "tiles are freed");
    assert_eq!(desk.app.tiles.len(), patterns);
}

#[test]
fn file_menu_toggles_tooltips_without_editing_the_document() {
    let mut desk = Desk::new();
    let delay = desk.ctx.global_style().interaction.tooltip_delay;
    assert!(desk.app.show_tooltips);
    desk.click_left("File");
    desk.click_left("Show tooltips");
    assert!(!desk.app.show_tooltips);
    assert_eq!(desk.ctx.global_style().interaction.tooltip_delay, f32::MAX);
    if !desk.draw(vec![]).iter().any(|(s, _)| s == "Show tooltips") {
        desk.click_left("File");
    }
    desk.click_left("Show tooltips");
    assert!(desk.app.show_tooltips);
    assert_eq!(desk.ctx.global_style().interaction.tooltip_delay, delay);
    assert!(desk.app.store.active.undo.is_empty());
}

#[test]
fn file_menu_exposes_document_actions() {
    let mut d = Desk::new();
    d.click_left("File");
    let labels = d.draw(vec![]);
    for title in ["Save project ⌘S", "Open…  ⌘O"] {
        assert!(
            labels
                .iter()
                .any(|(s, _)| s.replace(' ', "") == title.replace(' ', "")),
            "{title}"
        );
    }
    assert!(!labels.iter().any(|(s, rect)| {
        rect.top() >= 40. && (s == "Snapshots" || s.starts_with("Capture snapshot"))
    }));
}

#[test]
fn worker_messages_respect_revisions_and_finish_pending_operations() {
    let mut desk = Desk::new();
    let app = &mut desk.app;
    let (tx, rx) = std::sync::mpsc::channel();
    app.events = rx;
    let id = app.store.docs()[0].id;
    app.store.editing().unwrap().0.book.saving = Some(PathBuf::from("photo.halfgrain").into());
    tx.send(worker::Event::SaveFailed(id, "write failed".into()))
        .unwrap();
    app.receive(&desk.ctx);
    assert!(app.store.docs()[0].book.saving.is_none());
    assert_eq!(app.status, "write failed");
    app.selected = vec![0];
    app.store.active.params.palette = None;
    let palette = vec![Swatch::new([12, 14, 32])];
    tx.send(worker::Event::Palette(app.revision + 1, palette.clone()))
        .unwrap();
    app.receive(&desk.ctx);
    assert_eq!(app.selected, [0]);
    assert!(app.store.active.params.palette.is_none());
    tx.send(worker::Event::Palette(app.revision, palette.clone()))
        .unwrap();
    app.receive(&desk.ctx);
    assert!(app.selected.is_empty());
    assert_eq!(app.store.active.params.palette, Some(palette));
    app.exporting = true;
    app.studio.cancel = Some(Arc::new(std::sync::atomic::AtomicBool::new(false)));
    tx.send(worker::Event::Message("Rendering".into())).unwrap();
    tx.send(worker::Event::ExportDone("Complete".into()))
        .unwrap();
    app.receive(&desk.ctx);
    assert_eq!(app.status, "Complete");
    assert!(!app.exporting);
    assert!(app.studio.cancel.is_none());
}

#[test]
fn snapshots_toggle_tracks_the_visible_strip_when_switching_from_timeline() {
    let mut desk = Desk::new();
    for (label, snapshots, timeline) in [
        ("Snapshots", true, false),
        ("Timeline", false, true),
        ("Snapshots", true, false),
        ("Snapshots", false, false),
    ] {
        desk.click_left(label);
        assert_eq!(desk.app.snapshots_visible(), snapshots);
        assert_eq!(desk.app.timeline_visible(), timeline);
        assert_eq!(
            desk.draw(vec![]).iter().any(|(s, _)| s == "+ Capture"),
            snapshots
        );
    }
    assert!(desk.app.doc().unwrap().book.shots.is_empty());
}

#[test]
fn snapshot_strip_captures_compares_and_restores() {
    let mut desk = Desk::new();
    desk.click_left("Snapshots");
    let click = |desk: &mut Desk, text: &str| {
        let pos = desk
            .draw(vec![])
            .into_iter()
            .find(|(s, _)| s == text)
            .unwrap()
            .1
            .center();
        desk.press(pos, true);
        desk.press(pos, false);
        desk.draw(vec![]);
    };
    desk.draw(vec![]);
    let original = desk.app.store.active.params.clone();
    click(&mut desk, "+ Capture");
    let shot = &desk.app.doc().unwrap().book.shots[0];
    let key = shot.key;
    let name = shot.data.name.clone();
    desk.app.store.active.params.invert = !original.invert;
    let thumb = desk
        .draw(vec![])
        .into_iter()
        .find(|(s, _)| s == &name)
        .unwrap()
        .1
        .left_center()
        + vec2(20., -35.);
    for pressed in [true, false] {
        desk.draw(vec![
            Event::ModifiersChanged(Modifiers::SHIFT),
            Event::PointerMoved(thumb),
            Event::PointerButton {
                pos: thumb,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::SHIFT,
            },
        ]);
    }
    desk.draw(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    assert_eq!(desk.app.doc().unwrap().book.compare, Some(key));
    assert!(desk.app.workspace.mode == Preview::Split);
    assert_ne!(desk.app.store.active.params.invert, original.invert);
    click(&mut desk, "End comparison");
    assert!(desk.app.doc().unwrap().book.compare.is_none());
    assert!(desk.app.doc().unwrap().book.reference.is_none());
    assert!(desk.app.workspace.mode == Preview::Dithered);
    desk.press(thumb, true);
    desk.press(thumb, false);
    assert_eq!(desk.app.store.active.params, original);
    click(&mut desk, "Hide");
    assert!(!desk.app.studio.show);
}
