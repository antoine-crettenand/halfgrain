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
    desk.open_controls("Split by tone");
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
    restored.open_controls("Split by tone");
    assert_eq!(restored.app.store.active.params.ink_pair, Some([1, 2]));
    restored.open_controls("Split by tone");
    assert_eq!(restored.app.store.active.params.split, split);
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
    desk.open_controls("Split by tone");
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
        vec!["tests/fixtures/v1-embedded.halfgrain".into()],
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
fn suspended_tone_split_survives_restart_in_overprint() {
    let mut d = Desk::new();
    d.open_controls("Split by tone");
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
    assert!(
        !restored
            .draw(vec![])
            .iter()
            .any(|(t, _)| t == "Split by tone")
    );
    restored.open_controls("Overprint");
    restored.open_controls("Tonal");
    assert_eq!(restored.app.active_algorithm(), Algorithm::FloydSteinberg);
    assert_eq!(restored.app.store.active.params.split, split);
    restored.open_controls("Highlights");
    assert_eq!(restored.app.active_algorithm(), Algorithm::Atkinson);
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
        "lab",
        r#"{"harmony":5,"count":9,"mixing":true,"open":true,"picking":true}"#.into(),
    );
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
    let lab = serde_json::to_value(&restored.app.lab).unwrap();
    assert_eq!(lab["harmony"], 5);
    assert_eq!(lab["count"], 9);
    assert_eq!(lab["mixing"], true);
    assert!(!restored.app.lab.open && !restored.app.lab.picking);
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
    let strength = |d: &mut Desk| {
        d.draw(vec![])
            .iter()
            .any(|(s, r)| s == "Strength" && r.left() > 1000.)
    };
    assert!(strength(&mut d));
    d.open_controls("Glow");
    assert!(!strength(&mut d));
    let mut restored = launch(&save(&mut d), vec![]);
    assert!(!strength(&mut restored));
    restored.open_controls("Glow");
    assert!(strength(&mut restored));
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
        .draw(vec![])
        .into_iter()
        .rfind(|(s, r)| s == "RGB" && r.left() > 1000.)
        .unwrap()
        .1
        .center();
    d.press(rgb, true);
    d.press(rgb, false);
    let mut restored = launch(&save(&mut d), vec![]);
    assert!(restored.app.selected.is_empty());
    restored.click_ink(0);
    let labels = restored.draw(vec![]);
    for channel in ["R", "G", "B"] {
        assert!(labels.iter().any(|(s, r)| s == channel && r.left() > 1000.));
    }
}
