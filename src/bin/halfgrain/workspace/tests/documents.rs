use super::*;
use panels::{click_style, open_variations, style_control};

#[test]
fn netpbm_drop_palette_extraction_and_project_reopening() {
    use halfgrain::project::Project;
    use std::fs;

    #[derive(Debug)]
    struct DropImage(PathBuf);
    impl egui::DroppedFile for DropImage {
        fn path(&self) -> &std::path::Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            fs::read(&self.0).map_err(|e| e.to_string())
        }
    }

    for ext in ["pbm", "pgm", "ppm", "pam", "pnm"] {
        assert!(IMAGE_TYPES.contains(&ext));
    }
    let dir = std::env::temp_dir().join(format!("hg-netpbm-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("inks.PPM");
    let bytes = b"P6\n2 1\n255\n\xff\0\0\0\0\xff";
    fs::write(&path, bytes).unwrap();
    let mut desk = Desk::new();
    let input = egui::RawInput {
        dropped_files: vec![Arc::new(DropImage(path.clone()))],
        ..Default::default()
    };
    desk.ctx
        .run_ui(input, |ui| desk.app.ui(ui, &mut desk.frame))
        .textures_delta
        .clear();
    desk.wait_for("dropping a PPM image", |app| {
        app.doc()
            .is_some_and(|d| d.book.source.path.as_ref() == Some(&path))
    });
    desk.settle();
    let doc = desk.app.doc().unwrap();
    assert_eq!(doc.source.rgba8(1, 0), [0, 0, 255, 255]);
    let project = Project {
        source: doc.book.source.clone(),
        session: Default::default(),
    };
    desk.app.choose_palette(None);
    desk.app.worker.palette_from(path, 2, desk.app.revision);
    desk.app.wait_for(&desk.ctx, "extracting PPM inks", |app| {
        app.store.active.params.palette.is_some()
    });
    let inks = desk.app.store.active.params.palette.as_ref().unwrap();
    assert_eq!(inks.len(), 2);
    assert!(inks.iter().any(|ink| ink.print == [255, 0, 0]));
    for linked in [false, true] {
        let dest = dir.join(format!("linked-{linked}.halfgrain"));
        project.save(&dest, linked, false).unwrap();
        let count = desk.app.store.docs().len();
        desk.app.worker.open(vec![dest]);
        desk.wait_for("opening a Netpbm project", |app| {
            app.store.docs().len() > count
        });
        let opened = desk.app.doc().unwrap();
        assert_eq!(opened.book.linked, linked);
        assert_eq!(&*opened.book.source.bytes, bytes);
        assert_eq!(opened.source.rgba8(0, 0), [255, 0, 0, 255]);
    }
    fs::remove_dir_all(dir).unwrap();
}

fn modal(desk: &mut Desk) -> Vec<(String, Rect)> {
    desk.draw(vec![]);
    desk.draw(vec![])
        .into_iter()
        .filter(|(_, r)| (480.0..900.0).contains(&r.center().x))
        .collect()
}

fn click(desk: &mut Desk, label: &str) {
    let rows = modal(desk);
    let at = rows
        .iter()
        .find(|(s, _)| s == label)
        .unwrap_or_else(|| panic!("{label} missing {rows:?}"))
        .1
        .center();
    desk.press(at, true);
    desk.press(at, false);
}

#[test]
fn export_explains_the_source_while_previewing_a_still_animation() {
    use halfgrain::motion::{Macro, Property};
    let mut desk = Desk::new();
    let mut track = Macro::parameter(Property::Sharpen);
    track.keys.insert(3, 70.);
    desk.app
        .store
        .editing()
        .unwrap()
        .0
        .book
        .timeline
        .macros
        .push(track);
    desk.app.studio.player.open = true;
    desk.app.studio.player.seek(3);
    desk.app.export_open = true;
    let notice = |d: &mut Desk| {
        modal(d)
            .iter()
            .any(|(s, _)| s.contains("Exports the base picture"))
    };
    assert!(notice(&mut desk));
    assert_eq!(desk.app.frame_params().sharpen, 70.);
    assert_ne!(desk.app.store.active.params.sharpen, 70.);
    desk.app.studio.player.enable_bypass();
    assert!(!notice(&mut desk));
}

#[test]
fn export_format_and_custom_size_controls() {
    let mut desk = Desk::new();
    desk.app.export_open = true;
    desk.app.store.active.params.output = Output::Auto;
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
fn export_print_keeps_paper_size_when_changing_dpi_and_preserves_pixel_export() {
    let mut desk = Desk::new();
    desk.app.set_colour_mode(Mode::Overprint);
    let p = &mut desk.app.store.active.params;
    assert!(p.add_ink() && p.add_ink());
    let initial = Output::Custom {
        width: 1200,
        height: 900,
    };
    p.output = initial;
    desk.app.export_open = true;
    click(&mut desk, "Ink layers");
    click(&mut desk, "Print");
    let rows = modal(&mut desk);
    assert!(!rows.iter().any(|(s, _)| s == "Ink 4"));
    assert!(rows.iter().any(|(s, _)| s == "1200 × 900 px · 4 PNGs"));
    let dpi = rows.iter().find(|(s, _)| s == "300").unwrap().1.center();
    desk.type_into(dpi, "600");
    desk.key(Key::Enter);
    click(&mut desk, "Unscreened");
    click(&mut desk, "Advanced");
    click(&mut desk, "Include colour proof");
    let rows = modal(&mut desk);
    assert!(rows.iter().any(|(s, _)| s == "Ink 4"));
    assert!(
        rows.iter().any(|(s, _)| s == "2400 × 1800 px · 5 PNGs"),
        "{rows:?}"
    );
    let width = rows
        .iter()
        .find(|(s, _)| s.starts_with("101.6"))
        .unwrap_or_else(|| panic!("{rows:?}"))
        .1
        .center();
    desk.type_into(width, "127");
    desk.key(Key::Enter);
    let rows = modal(&mut desk);
    assert!(rows.iter().any(|(s, _)| s == "3000 × 2250 px · 5 PNGs"));
    let name = hex(desk.app.store.active.params.overprint.inks[0].colour);
    let hint = rows.iter().find(|(s, _)| *s == name).unwrap().1.center();
    desk.type_into(hint, "Blue");
    desk.key(Key::Enter);
    click(&mut desk, "Advanced");
    click(&mut desk, "Advanced");
    assert!(modal(&mut desk).iter().any(|(s, _)| s == "Blue"));
    click(&mut desk, "Transparent");
    assert!(
        modal(&mut desk)
            .iter()
            .any(|(s, _)| s.contains("transparent PNG"))
    );
    assert_eq!(desk.app.store.active.params.output, initial);
}

#[test]
fn recovery_preserves_each_document_for_the_same_source() {
    let mut d = Desk::new();
    let path = std::env::current_dir().unwrap().join("assets/sample.jpg");
    d.app.worker.open(vec![path.clone(), path.clone()]);
    d.app
        .wait_for(&d.ctx, "opening both copies of the image", |a| {
            a.store.docs().len() == 2
        });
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
    desk.app.store.active.params.invert = !desk.app.store.active.params.invert;
    for n in [2, 3] {
        desk.app.worker.open_bytes(format!("{n}"), SAMPLE.into());
        desk.wait_for("opening another picture", |app| app.store.docs().len() == n);
    }
    let loaded = |app: &App| {
        app.tiles
            .contains_key(&(app.doc().unwrap().id, Algorithm::FloydSteinberg))
    };
    desk.wait_for("loading the pattern thumbnail", loaded);
    assert!(desk.app.tiles.len() < Group::Diffusion.members().len());
    desk.app.select(1);
    desk.settle();
    desk.wait_for("loading the pattern thumbnail", loaded);
    let patterns = desk.app.tiles.len();
    let view = Some((2., vec2(-300., -200.)));
    desk.app.view = view;
    let (revision, id) = (desk.app.revision, desk.app.store.docs()[1].id);
    for i in [2, 0] {
        desk.app.close(i);
        assert_eq!(desk.app.doc().unwrap().id, id);
        assert_eq!((desk.app.view, desk.app.revision), (view, revision));
        assert!(desk.app.preview.frame().is_some());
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
        rect.top() >= 40.
            && (matches!(s.as_str(), "Variations" | "Project variations" | "Library")
                || s.starts_with("Capture variation"))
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
fn variations_window_preserves_the_timeline_and_playhead() {
    let mut desk = Desk::new();
    open_variations(&mut desk);
    assert!(desk.app.workspace.styles.as_ref().unwrap().is_variations());
    assert!(!desk.app.timeline_visible());
    click_style(&mut desk, "Close");
    assert!(!desk.app.commands_blocked());
    assert!(!desk.app.timeline_visible());

    desk.app.studio.player.open = true;
    desk.app.studio.player.seek(17);
    desk.app.studio.player.playing = true;
    desk.app.store.editing().unwrap().0.book.timeline.fps = 1;
    open_variations(&mut desk);
    assert!(desk.app.workspace.styles.as_ref().unwrap().is_variations());
    assert!(desk.app.timeline_visible());
    assert!(!desk.app.studio.player.playing);
    assert_eq!(desk.app.studio.player.frame, 17);
    desk.key(Key::Escape);
    assert!(!desk.app.commands_blocked());
    assert!(desk.app.timeline_visible());
    assert_eq!(desk.app.studio.player.frame, 17);
    assert!(desk.app.doc().unwrap().book.variations.is_empty());
}

#[test]
fn variations_window_captures_compares_and_restores() {
    let mut desk = Desk::new();
    let original = desk.app.store.active.params.clone();
    open_variations(&mut desk);
    click_style(&mut desk, "Capture");
    let shot = &desk.app.doc().unwrap().book.variations[0];
    let key = shot.key;
    let name = shot.data.name.clone();
    click_style(&mut desk, "Close");
    desk.app.store.active.params.invert = !original.invert;
    open_variations(&mut desk);
    let thumb = style_control(&mut desk, &name) - vec2(0., 35.);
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
    assert!(!desk.app.commands_blocked());
    open_variations(&mut desk);
    click_style(&mut desk, "End comparison");
    assert!(desk.app.doc().unwrap().book.compare.is_none());
    assert!(desk.app.doc().unwrap().book.reference.is_none());
    assert!(desk.app.workspace.mode == Preview::Dithered);
    if desk.app.workspace.styles.is_none() {
        open_variations(&mut desk);
    }
    click_style(&mut desk, &name);
    assert_ne!(desk.app.store.active.params.invert, original.invert);
    click_style(&mut desk, "Apply");
    assert_eq!(desk.app.store.active.params, original);
    assert!(!desk.app.commands_blocked());
}

#[test]
fn variation_transition_opens_in_preview_and_undo_keeps_the_captures() {
    let mut desk = Desk::new();
    open_variations(&mut desk);
    click_style(&mut desk, "Capture");
    click_style(&mut desk, "Close");
    desk.app.store.active.params.invert = !desk.app.store.active.params.invert;
    open_variations(&mut desk);
    click_style(&mut desk, "Capture");
    let edit = desk.app.store.active.params.clone();
    let original = &mut desk.app.store.editing().unwrap().0.book.timeline;
    original.start_frame = 6;
    original.frames = 30;
    original.seamless = true;
    let before = original.clone();
    click_style(&mut desk, "Transition…");
    click_style(&mut desk, "Darks first");
    click_style(&mut desk, "Detail first");
    click_style(&mut desk, "Add to timeline");
    desk.settle();
    assert!(desk.app.workspace.styles.is_none());
    let book = &desk.app.doc().unwrap().book;
    let timeline = book.timeline.clone();
    let keys = &timeline.transitions.keys;
    assert_eq!(
        desk.app.timeline_defaults.transitions.settings,
        timeline.transitions.settings
    );
    assert!(!desk.app.timeline_defaults.has_variations());
    assert_eq!(
        timeline.transitions.settings.kind,
        halfgrain::motion::TransitionKind::Detail
    );
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[&6], book.variations[0].data);
    assert_eq!(keys[&18], book.variations[1].data);
    assert!(desk.app.timeline_visible() && desk.app.previewing_variations());
    assert!(desk.app.variation_frame().unwrap().single_look().is_none());
    assert_eq!(desk.app.store.active.params, edit);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.doc().unwrap().book.timeline, before);
    assert_eq!(desk.app.doc().unwrap().book.variations.len(), 2);
    desk.app.step_history(Step::Forward);
    assert_eq!(desk.app.doc().unwrap().book.timeline, timeline);
    assert!(!desk.app.timeline_defaults.has_variations());
    open_variations(&mut desk);
    click_style(&mut desk, "Edit transition");
    desk.settle();
    assert!(desk.app.workspace.styles.is_none());
    assert!(desk.app.previewing_variations());
    assert_eq!(desk.app.doc().unwrap().book.timeline, timeline);

    desk.app.step_history(Step::Back);
    open_variations(&mut desk);
    desk.app.store.active.params.size = 7.;
    click_style(&mut desk, "Capture");
    desk.app.store.editing().unwrap().0.book.timeline.seamless = false;
    click_style(&mut desk, "Transition…");
    click_style(&mut desk, "All variations");
    click_style(&mut desk, "Add to timeline");
    desk.settle();
    assert!(desk.app.workspace.styles.is_none());
    let book = &desk.app.doc().unwrap().book;
    assert_eq!(book.timeline.key_frames(), [6, 18, 29].into());
    assert!(
        book.timeline
            .transitions
            .keys
            .values()
            .eq(book.variations.iter().map(|s| &s.data))
    );
}
