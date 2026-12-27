use super::*;
use crate::patterns::Parameter::*;
use crate::tests::Memory;
use eframe::Storage;

fn save(d: &mut Desk) -> Memory {
    let mut storage = Memory::default();
    d.app.save(&mut storage);
    d.ctx.memory(|m| eframe::set_value(&mut storage, "egui", m));
    storage
}

fn launch(storage: &Memory, paths: Vec<PathBuf>) -> Desk {
    let ctx = egui::Context::default();
    if let Some(memory) = eframe::get_value(storage, "egui") {
        ctx.memory_mut(|m| *m = memory);
    }
    let mut cc = eframe::CreationContext::_new_kittest(ctx.clone());
    cc.storage = Some(storage);
    let mut desk = Desk {
        app: App::new(&cc, paths),
        ctx,
        frame: eframe::Frame::_new_kittest(),
        image_rect: None,
    };
    desk.settle();
    desk
}

#[test]
fn malformed_libraries_are_archived_before_autosave_and_exit() {
    let mut storage = Memory::default();
    storage.set_string("palettes_unreadable", "existing".into());
    storage.set_string("palettes", r#"{"Damaged":[ "#.into());
    storage.set_string("user_settings", r#"["wrong shape"]"#.into());
    let mut desk = launch(&storage, vec![]);
    assert!(desk.app.status.contains("library"));
    desk.app.palettes.saved.insert("New".into(), vec![]);
    desk.app
        .saved_settings
        .insert("New".into(), Params::default());
    desk.app.save(&mut storage);
    desk.app.save(&mut storage);
    for _ in 0..2 {
        let mut next = launch(&storage, vec![]);
        assert!(next.app.palettes.saved.contains_key("New"));
        assert!(next.app.saved_settings.contains_key("New"));
        assert!(!next.app.status.contains("library"));
        next.app.save(&mut storage);
    }
    assert_eq!(
        storage.get_string("palettes_unreadable").as_deref(),
        Some("existing")
    );
    assert_eq!(
        storage.get_string("palettes_unreadable_2").as_deref(),
        Some(r#"{"Damaged":[ "#)
    );
    assert_eq!(
        storage.get_string("user_settings_unreadable").as_deref(),
        Some(r#"["wrong shape"]"#)
    );
    assert!(storage.get_string("palettes_unreadable_3").is_none());
    assert!(storage.get_string("user_settings_unreadable_2").is_none());
}

#[test]
fn failed_library_backup_blocks_only_the_damaged_key_and_can_retry() {
    #[derive(Default)]
    struct RejectBackup(Memory);
    impl Storage for RejectBackup {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get_string(key)
        }
        fn set_string(&mut self, key: &str, value: String) {
            if key != "palettes_unreadable" {
                self.0.set_string(key, value);
            }
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove_string(key);
        }
        fn flush(&mut self) {}
    }

    let mut storage = RejectBackup::default();
    storage.set_string("palettes", "broken".into());
    let mut desk = launch(&storage.0, vec![]);
    desk.app.palettes.saved.insert("New".into(), vec![]);
    desk.app
        .saved_settings
        .insert("Other".into(), Params::default());
    desk.app.save(&mut storage);
    assert_eq!(storage.get_string("palettes").as_deref(), Some("broken"));
    assert!(
        storage
            .get_string("user_settings")
            .unwrap()
            .contains("Other")
    );
    desk.app.save(&mut storage.0);
    assert_eq!(
        storage.get_string("palettes_unreadable").as_deref(),
        Some("broken")
    );
    assert!(storage.get_string("palettes").unwrap().contains("New"));
}

#[test]
fn valid_and_partially_readable_libraries_need_no_backup() {
    let mut storage = Memory::default();
    storage.set_string("palettes", "{}".into());
    storage.set_string(
        "user_settings",
        r#"{"Ink":{"invert":true},"Missing":{"future":1}}"#.into(),
    );
    let mut desk = launch(&storage, vec![]);
    assert!(desk.app.saved_settings["Ink"].invert);
    assert!(desk.app.saved_settings.name_taken("Missing"));
    assert!(!desk.app.saved_settings.contains_key("Missing"));
    desk.app.save(&mut storage);
    assert!(storage.get_string("user_settings_unreadable").is_none());
    assert!(storage.get_string("palettes_unreadable").is_none());
    let saved: serde_json::Value =
        serde_json::from_str(&storage.get_string("user_settings").unwrap()).unwrap();
    assert_eq!(saved["Missing"]["future"], 1);
}

#[test]
fn recovery_keeps_valid_neighbours_and_archives_the_rejected_input_once() {
    let mut storage = Memory::default();
    let raw = serde_json::json!({
        "first.png": [
            {"crc": 1, "draft": {"params": {"invert": true}}},
            {"crc": 2, "draft": {"snapshots": []}},
            {"crc": 3, "draft": {"timeline": {"palette": {"keys": {"2": []}}}}}
        ],
        "second.png": [{"crc": 4, "draft": {}}],
        "single.png": {"crc": 5, "draft": {}},
        "bad.png": "invalid"
    })
    .to_string();
    storage.set_string("recovery", raw.clone());
    let mut d = launch(&storage, vec![]);
    assert!(d.app.status.contains("recovery"));
    d.app.save(&mut storage);
    let recovered: serde_json::Value =
        serde_json::from_str(&storage.get_string("recovery").unwrap()).unwrap();
    assert_eq!(recovered["first.png"][0]["draft"]["params"]["invert"], true);
    assert_eq!(recovered["first.png"][1]["crc"], 3);
    assert_eq!(recovered["second.png"][0]["crc"], 4);
    assert_eq!(recovered["single.png"][0]["crc"], 5);
    assert!(recovered.get("bad.png").is_none());
    assert_eq!(storage.get_string("recovery_unreadable"), Some(raw));
    let mut reopened = launch(&storage, vec![]);
    assert!(!reopened.app.status.contains("recovery"));
    reopened.app.save(&mut storage);
    assert!(storage.get_string("recovery_unreadable_2").is_none());
}

#[test]
fn unreadable_recovery_is_retained_before_autosaving_new_edits() {
    let mut storage = Memory::default();
    storage.set_string("recovery_unreadable", "prior backup".into());
    storage.set_string("recovery", "{truncated".into());
    let mut d = launch(&storage, vec![]);
    d.app.store.editing().unwrap().0.book.path = Some("new.halfgrain".into());
    d.app.store.active.params.invert = true;
    d.app.save(&mut storage);
    assert_eq!(
        storage.get_string("recovery_unreadable").as_deref(),
        Some("prior backup")
    );
    assert_eq!(
        storage.get_string("recovery_unreadable_2").as_deref(),
        Some("{truncated")
    );
    let current: serde_json::Value =
        serde_json::from_str(&storage.get_string("recovery").unwrap()).unwrap();
    assert_eq!(
        current["new.halfgrain"][0]["draft"]["params"]["invert"],
        true
    );
}

#[test]
fn image_adjustments_survive_undo_restart_and_project_reopen() {
    use halfgrain::project::{Project, Session};
    let mut desk = Desk::new();
    desk.app.set_colour_mode(Mode::Rgb);
    desk.open_controls("Colour");
    for (label, text) in [("Hue", "-73"), ("Saturation", "45"), ("Blur", "13")] {
        let before = desk.app.store.active.params.clone();
        let (_, number) = desk.row(label);
        desk.type_into(number, text);
        desk.key(Key::Enter);
        desk.app.step_history(Step::Back);
        assert_eq!(desk.app.store.active.params, before);
        desk.app.step_history(Step::Forward);
    }
    let params = desk.app.store.active.params.clone();
    assert_eq!(
        (params.hue, params.saturation, params.blur),
        (-73., 45., 13.)
    );
    let restarted = launch(&save(&mut desk), vec![]);
    assert_eq!(restarted.app.store.active.params, params);

    let project = Project {
        source: desk.app.doc().unwrap().book.source.clone(),
        session: Session {
            params: params.clone(),
            ..Default::default()
        },
    };
    let path = std::env::temp_dir().join(format!(
        "hg-image-adjustments-{}.halfgrain",
        std::process::id()
    ));
    project.save(&path, false, false).unwrap();
    let reopened = launch(&Memory::default(), vec![path.clone()]);
    std::fs::remove_file(path).unwrap();
    assert_eq!(reopened.app.store.active.params, params);
}

#[test]
fn two_colour_pair_and_original_palette_survive_restart_and_project_reopen() {
    let mut desk = Desk::new();
    desk.app.choose_palette(None);
    desk.app.toggle_lock([23, 40, 107]);
    desk.app.store.active.params.disabled_inks = vec![[21; 3]];
    desk.app.store.active.params.ink_edits = vec![([23, 40, 107], [54, 84, 100])];
    desk.app.store.active.params.spread = 65.;
    let original = desk.app.store.active.params.clone();
    desk.app.select_pattern(Algorithm::Braille);
    desk.app
        .choose_palette(Some([0, 95, 255].map(|v| Swatch::new([v; 3])).to_vec()));
    desk.app.store.active.params.ink_pair = Some([1, 0]);
    desk.app.refresh();
    let document = desk.app.doc().unwrap();
    let project = halfgrain::project::Project {
        source: document.book.source.clone(),
        session: halfgrain::project::Session {
            params: desk.app.store.active.params.clone(),
            ..Default::default()
        },
    };
    let path =
        std::env::temp_dir().join(format!("halfgrain-pair-{}.halfgrain", std::process::id()));
    project.save(&path, false, false).unwrap();
    let storage = save(&mut desk);
    for paths in [vec![], vec![path.clone()]] {
        let mut reopened = launch(&storage, paths);
        let p = &reopened.app.store.active.params;
        assert_eq!(p, &desk.app.store.active.params);
        assert!(!reopened.app.doc().unwrap().book.dirty(p));
        reopened.app.select_pattern(Algorithm::FloydSteinberg);
        assert_eq!(reopened.app.store.active.params, original);
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn split_ink_choices_survive_overprint_and_restart() {
    let mut desk = Desk::new();
    desk.app.select_pattern(Algorithm::Ascii);
    let palette = [0, 75, 170, 255].map(|c| Swatch::new([c; 3])).to_vec();
    desk.app.choose_palette(Some(palette.clone()));
    desk.app.store.active.params.ink_pair = Some([1, 2]);
    desk.open_controls("Tone");
    let p = &desk.app.store.active.params;
    assert_eq!(p.mode, Mode::Indexed);
    assert_eq!(p.palette.as_ref(), Some(&palette));
    assert_eq!(p.split_ink_pair(false), Some([1, 2]));
    desk.open_controls("Highlights");
    desk.app.select_pattern(Algorithm::Braille);
    let p = &mut desk.app.store.active.params;
    p.split.colours[0].ink_pair = None;
    p.split.colours[1].ink_pair = Some([2, 3]);
    desk.app.set_colour_mode(Mode::Tonal);
    let p = &mut desk.app.store.active.params;
    p.split.colours[0].ink = Some([35, 12, 70]);
    p.split.colours[1].ink = Some([240, 75, 10]);
    p.split.colours[1].amount = Some(77.);
    let split = p.split.clone();
    desk.load_suspended_split();
    let mut restored = launch(&save(&mut desk), vec![]);
    restored.app.set_colour_mode(Mode::Tonal);
    assert_eq!(restored.app.store.active.params.split, split);
    restored.app.set_colour_mode(Mode::Indexed);
    let p = &restored.app.store.active.params;
    assert_eq!(p.split_ink_pair(false), None);
    assert_eq!(p.split_ink_pair(true), Some([2, 3]));
    restored.open_controls("Off");
    assert_eq!(restored.app.store.active.params.ink_pair, Some([1, 2]));
    restored.open_controls("Tone");
    assert_eq!(restored.app.store.active.params.split, split);
}

#[test]
fn detail_split_reopens_with_the_same_sensitivity_and_patterns() {
    let mut desk = Desk::new();
    desk.app.select_pattern(Algorithm::Circle);
    desk.open_controls("Detail");
    desk.open_controls("Detailed");
    desk.click_left("Atkinson");
    let (_, number) = desk.row("Sensitivity");
    desk.type_into(number, "43");
    desk.key(Key::Enter);
    let mut restored = launch(&save(&mut desk), vec![]);
    assert_eq!(
        restored.app.store.active.params,
        desk.app.store.active.params
    );
    restored.open_controls("Detailed");
    assert_eq!(restored.app.active_algorithm(), Algorithm::Atkinson);
    restored.open_controls("Smooth");
    assert_eq!(restored.app.active_algorithm(), Algorithm::Circle);
    assert_eq!(restored.app.store.active.params.split.sensitivity, 43.);
}

#[test]
fn split_grid_stays_linked_after_restart() {
    let mut desk = Desk::new();
    desk.app.store.active.params.size = 4.;
    desk.app
        .store
        .editing()
        .unwrap()
        .0
        .book
        .pattern_locks
        .insert(Pixel, 4.);
    desk.open_controls("Tone");
    let mut restored = launch(&save(&mut desk), vec![]);
    let mut highlights = restored.app.store.active.params.pattern_for(0, true);
    assert_eq!(*Pixel.value(&mut highlights), 4.);
    restored.open_controls("Highlights");
    let (_, value) = restored.row("Pixel size");
    restored.type_into(value, "6");
    restored.key(Key::Enter);
    assert_eq!(restored.app.store.active.params.size, 6.);
}

#[test]
fn pattern_defaults_survive_restart_and_an_intervening_project() {
    let mut d = Desk::new();
    d.app.select_pattern(Algorithm::MatrixRain);
    d.app.store.active.params.shape.glyph_rain = 19.;
    d.app.store.active.params.size = 9.;
    d.app.select_pattern(Algorithm::Stucki);
    d.app.store.active.params.size = 4.;
    d.app.store.editing().unwrap().0.book.pattern_locks.extend([
        (Size, 9.),
        (Pixel, 4.),
        (Angle, 23.),
        (Depth, 39.),
        (Bleed, 0.),
    ]);
    d.app.refresh();
    let mut project = launch(
        &save(&mut d),
        vec!["tests/fixtures/v3-embedded.halfgrain".into()],
    );
    let book = &mut project.app.store.editing().unwrap().0.book;
    assert!(book.pattern_locks.is_empty());
    book.pattern_locks.insert(Angle, -30.);
    project.app.toggle_lock([23; 3]);
    let mut restored = launch(&save(&mut project), vec![]);
    let old = &d.app.doc().unwrap().book;
    let book = &restored.app.doc().unwrap().book;
    assert!(!book.dirty(&restored.app.store.active.params));
    assert_eq!(restored.app.store.active.params, d.app.store.active.params);
    assert_eq!(book.pattern_locks, old.pattern_locks);
    assert_eq!(book.pattern_choices, old.pattern_choices);
    assert_eq!(book.patterns, old.patterns);
    restored.app.select_pattern(Algorithm::MatrixRain);
    let p = &restored.app.store.active.params;
    assert_eq!((p.size, p.pixel, p.shape.glyph_rain), (9., 4., 19.));
    restored
        .app
        .store
        .editing()
        .unwrap()
        .0
        .book
        .pattern_locks
        .clear();
    restored.app.refresh();
    let unlocked = launch(&save(&mut restored), vec![]);
    assert!(unlocked.app.doc().unwrap().book.pattern_locks.is_empty());
}

#[test]
fn overprint_coverage_supports_undo_and_survives_restart() {
    let mut desk = Desk::new();
    desk.open_controls("Tonal");
    desk.open_controls("Overprint");
    assert_eq!(desk.app.store.active.params.overprint.coverage, 0.);
    let (_, number) = desk.row("Coverage");
    desk.type_into(number, "42");
    desk.key(Key::Enter);
    assert_eq!(desk.app.store.active.params.overprint.coverage, 42.);
    desk.app.step_history(Step::Back);
    assert_eq!(desk.app.store.active.params.overprint.coverage, 0.);
    desk.app.step_history(Step::Forward);
    let restored = launch(&save(&mut desk), vec![]);
    assert_eq!(restored.app.store.active.params.overprint.coverage, 42.);
}

#[test]
fn overprint_reopens_with_all_separations_and_without_solo() {
    let mut desk = Desk::new();
    desk.open_controls("Tonal");
    desk.open_controls("Overprint");
    desk.open_controls("+");
    desk.open_controls("+");
    desk.open_controls("Pattern");
    desk.open_controls("Advanced");
    desk.open_controls("Lock separations");
    desk.open_controls("Invert");
    desk.open_controls("Solo");
    assert_eq!(desk.app.patterns.solo, Some(3));
    desk.app.store.active.params.overprint.inks[3].colour = [207, 32, 63];
    let restored = launch(&save(&mut desk), vec![]);
    let p = &restored.app.store.active.params;
    assert_eq!(p, &desk.app.store.active.params);
    assert!(p.overprint.locked());
    assert!(p.overprint.inks[3].invert);
    assert_eq!(restored.app.patterns.solo, None);
}

#[test]
fn suspended_tone_split_survives_restart_in_overprint() {
    let mut d = Desk::new();
    d.open_controls("Tone");
    d.open_controls("Highlights");
    d.click_left("Atkinson");
    let (_, number) = d.row("Split point");
    d.type_into(number, "63");
    d.key(Key::Enter);
    let split = d.app.store.active.params.split.clone();
    d.load_suspended_split();
    d.click_left("Bayer");
    d.open_controls("Ink 2");
    d.click_left("Jarvis");
    let mut restored = launch(&save(&mut d), vec![]);
    let params = &restored.app.store.active.params;
    assert_eq!(params, &d.app.store.active.params);
    assert_eq!(params.algorithm, Algorithm::Bayer4);
    assert_eq!(params.algorithm_for(1, false), Algorithm::Jarvis);
    assert_eq!(restored.app.active_algorithm(), params.algorithm);
    assert!(!restored.draw(vec![]).iter().any(|(t, _)| t == "Split by"));
    restored.open_controls("Overprint");
    restored.open_controls("Tonal");
    assert_eq!(restored.app.active_algorithm(), Algorithm::FloydSteinberg);
    assert_eq!(restored.app.store.active.params.split, split);
    restored.open_controls("Highlights");
    assert_eq!(restored.app.active_algorithm(), Algorithm::Atkinson);
}

#[test]
fn saved_palette_repairs_broken_merges_before_adjusting_inks() {
    let mut expected = [
        [12, 35, 162],
        [50, 82, 200],
        [225, 75, 12],
        [99, 130, 23],
        [202, 180, 90],
        [244, 224, 183],
    ]
    .map(Swatch::new);
    merge(&mut expected, &[1], 0);
    expected[2].print = [210, 61, 30];
    expected[5].off = true;
    let mut stored = expected.clone();
    stored[2].merged = Some(30);
    stored[3].merged = Some(4);
    stored[4].merged = Some(3);
    let mut storage = Memory::default();
    storage.set_string("palettes", serde_json::json!({"Proof": stored}).to_string());

    let mut desk = launch(&storage, vec![]);
    desk.click_left("Palettes");
    desk.click_left("Proof");
    super::colour::open_palette_adjustments(&mut desk, "Proof");
    super::colour::rotate_palette_hue(&mut desk);
    assert!(desk.app.palettes.draft().is_some());
    assert_eq!(desk.app.palettes.saved["Proof"], expected);
    assert_eq!(desk.app.current_palette(), Some(expected.as_slice()));
}

#[test]
fn locked_disabled_and_edited_inks_survive_startup() {
    for auto in [true, false] {
        let mut d = Desk::new();
        d.app
            .choose_palette((!auto).then(|| vec![Swatch::new([12; 3]), Swatch::new([240; 3])]));
        d.app.refresh();
        d.settle();
        let p = &d.app.store.active.params;
        let inks = p.palette.as_ref().or(d.app.extracted.as_ref()).unwrap();
        let (a, b) = (inks[0].source, inks[1].source);
        d.app.toggle_lock(a);
        d.app.toggle_lock(b);
        d.app.palettes.sampling = Some(0);
        d.app.sample_ink([34, 100, 171]);
        let p = &mut d.app.store.active.params;
        if let Some(pal) = &mut p.palette {
            pal[0].off = true;
        } else {
            p.disabled_inks.push(a);
        }
        let restored = launch(&save(&mut d), vec![]);
        let p = &restored.app.store.active.params;
        assert_eq!(p.locked, [a, b]);
        let inks = p
            .palette
            .as_ref()
            .or(restored.app.extracted.as_ref())
            .unwrap();
        assert!(
            inks.iter()
                .any(|ink| ink.source == a && ink.off && ink.print == [34, 100, 171])
        );
        assert!(inks.iter().any(|ink| ink.source == b && !ink.off));
    }
}

#[test]
fn workspace_and_output_choices_survive_without_transient_state() {
    let mut prefs = Memory::default();
    prefs.set_string(
        "export_options",
        r#"{"format":"Svg","stretch":true,"render_stretch":false,"batch":true}"#.into(),
    );
    let mut d = launch(&prefs, vec![]);
    d.app.dispatch(&d.ctx, Command::View(ViewAction::Timeline));
    d.app.workspace.tab = Tab::Motion;
    d.app.workspace.hide_right = true;
    d.app.workspace.mode = Preview::Original;
    let restored = launch(&save(&mut d), vec![]);
    assert!(restored.app.timeline_visible());
    assert!(restored.app.workspace.hide_right);
    assert_eq!(restored.app.workspace.tab, Tab::Motion);
    assert!(restored.app.workspace.mode == Preview::Dithered);
    assert!(restored.app.palettes.adjustment.is_none());
    let export = serde_json::to_value(&restored.app.export_options).unwrap();
    assert_eq!(export["format"], "Svg");
    assert_eq!(export["stretch"], true);
    assert_eq!(export["render_stretch"], false);
    assert!(export.get("batch").is_none());
}

#[test]
fn effect_fold_survives_egui_memory_roundtrip() {
    let mut d = Desk::new();
    for title in ["Pattern", "Colour", "Image"] {
        d.open_controls(title);
    }
    d.app.store.active.params.effects = vec![halfgrain::engine::effects::Effect {
        id: 7,
        ..Default::default()
    }];
    d.app.refresh();
    d.settle();
    assert!(d.inspector_shows("Strength"));
    d.open_controls("Glow");
    assert!(!d.inspector_shows("Strength"));
    let mut restored = launch(&save(&mut d), vec![]);
    assert!(!restored.inspector_shows("Strength"));
    restored.open_controls("Glow");
    assert!(restored.inspector_shows("Strength"));
}

#[test]
fn picker_view_survives_without_keeping_the_selection() {
    let mut d = Desk::new();
    d.app
        .choose_palette(Some(vec![Swatch::new([255, 0, 0]), Swatch::new([0; 3])]));
    d.app.refresh();
    d.settle();
    d.click_ink(0);
    let rgb = d
        .inspector_labels()
        .into_iter()
        .rfind(|(s, _)| s == "RGB")
        .unwrap()
        .1
        .center();
    d.press(rgb, true);
    d.press(rgb, false);
    let mut restored = launch(&save(&mut d), vec![]);
    assert!(restored.app.selected.is_empty());
    restored.click_ink(0);
    let labels = restored.inspector_labels();
    for channel in ["R", "G", "B"] {
        assert!(labels.iter().any(|(s, _)| s == channel));
    }
}
