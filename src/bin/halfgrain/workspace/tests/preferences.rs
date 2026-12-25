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
    d.app.selected = vec![0];
    d.app.refresh();
    d.settle();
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
    restored.app.selected = vec![0];
    let labels = restored.draw(vec![]);
    for channel in ["R", "G", "B"] {
        assert!(labels.iter().any(|(s, r)| s == channel && r.left() > 1000.));
    }
}
