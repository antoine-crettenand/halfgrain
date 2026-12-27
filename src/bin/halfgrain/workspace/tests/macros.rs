use super::*;

fn find(d: &mut Desk, text: &str) -> Rect {
    d.draw(vec![]);
    let labels = d.draw(vec![]);
    labels
        .iter()
        .rev()
        .find(|(s, _)| s == text)
        .unwrap_or_else(|| panic!("Missing {text} in {labels:?}"))
        .1
}

fn click(d: &mut Desk, text: &str) {
    let p = find(d, text).center();
    d.press(p, true);
    d.press(p, false);
}

#[test]
fn dragging_the_native_number_also_records_a_take() {
    let mut d = Desk::new();
    d.app.studio.player.open = true;
    for label in ["+", "Macro…", "+ Add target", "Black point", "Record"] {
        click(&mut d, label);
    }
    let amount = find(&mut d, "Black point").center();
    let number = d
        .draw(vec![])
        .into_iter()
        .find(|(label, r)| {
            label.parse::<f64>().is_ok()
                && (r.center().y - amount.y).abs() < 4.
                && (180.0..340.).contains(&(r.center().x - amount.x))
        })
        .expect("Black point value in native units")
        .1
        .center();
    d.press(number, true);
    for i in 1..=12 {
        d.draw(vec![Event::PointerMoved(number + vec2(8. * i as f32, 0.))]);
    }
    d.press(number + vec2(96., 0.), false);
    let keys = &d.app.doc().unwrap().book.timeline.macros[0].keys;
    assert!(keys.len() > 2, "{keys:?}");
    assert!(keys[&0] < keys[&d.app.studio.player.frame]);
    d.app.step_history(Step::Back);
    assert!(d.app.doc().unwrap().book.timeline.macros[0].keys.is_empty());
}

fn grouped_macro() -> Desk {
    let mut d = Desk::new();
    d.app.studio.player.open = true;
    click(&mut d, "+");
    click(&mut d, "Macro…");
    for label in ["Black point", "Blur"] {
        click(&mut d, "+ Add target");
        click(&mut d, label);
    }
    d
}

fn enter(d: &mut Desk, pos: Pos2, value: &str) {
    d.type_into(pos, value);
    d.key(Key::Enter);
}

#[test]
fn grouped_endpoints_accept_typed_units_and_can_run_backwards() {
    let mut d = grouped_macro();
    let y = find(&mut d, "Blur").center().y;
    let from = pos2(find(&mut d, "At 0%").center().x, y);
    let to = pos2(find(&mut d, "At 100%").center().x, y);
    enter(&mut d, from, "83,5%");
    enter(&mut d, to, "-4");
    let target = d.app.doc().unwrap().book.timeline.macros[0].targets[1];
    assert_eq!((target.from, target.to), (83.5, 0.));
    assert_eq!(d.app.frame_params().blur, 83.5);
    enter(&mut d, from, "150");
    assert_eq!(d.app.frame_params().blur, 100.);
    d.app.step_history(Step::Back);
    assert_eq!(d.app.frame_params().blur, 83.5);
}

#[test]
fn amount_limits_preserve_existing_keys_and_bound_new_edits() {
    let mut d = grouped_macro();
    click(&mut d, "Key value");
    let min = find(&mut d, "Min").right_center() + vec2(35., 0.);
    let max = find(&mut d, "Max").right_center() + vec2(35., 0.);
    enter(&mut d, min, "20%");
    enter(&mut d, max, "80");
    let timeline = &d.app.doc().unwrap().book.timeline;
    assert_eq!(timeline.macros[0].amount_range, [20., 80.]);
    assert_eq!(timeline.macros[0].keys[&0], 0.);
    assert_eq!(timeline.macro_value(0, 0), 20.);
    d.app.studio.player.seek(1);
    let amount = find(&mut d, "Amount").left_center() + vec2(285., 0.);
    enter(&mut d, amount, "90%");
    assert_eq!(d.app.doc().unwrap().book.timeline.macros[0].keys[&1], 80.);
    enter(&mut d, min, "120");
    let timeline = &d.app.doc().unwrap().book.timeline;
    assert_eq!(timeline.macros[0].amount_range, [80., 80.]);
    timeline.validate().unwrap();
    // Keep the previous field click out of egui's triple-click interval.
    while d.ctx.input(|i| i.pointer.time_since_last_click() < 0.31) {
        d.draw(vec![]);
    }
    click(&mut d, "Amount limits");
    click(&mut d, "Amount limits");
    let timeline = &d.app.doc().unwrap().book.timeline;
    assert_eq!(timeline.macros[0].amount_range, [0., 100.]);
    assert_eq!(timeline.macro_value(0, 0), 0.);
}

#[test]
fn armed_slider_drag_writes_one_undoable_macro_take() {
    let mut d = grouped_macro();
    let min = find(&mut d, "Min").right_center() + vec2(35., 0.);
    let max = find(&mut d, "Max").right_center() + vec2(35., 0.);
    enter(&mut d, min, "20");
    enter(&mut d, max, "80");
    let previous = d.app.doc().unwrap().book.timeline.clone();
    assert_eq!(previous.macros[0].targets.len(), 2);
    click(&mut d, "Record");
    let amount = find(&mut d, "Amount");
    let p = amount.left_center() + vec2(120., 0.);
    d.press(p, true);
    for i in 1..=5 {
        d.draw(vec![Event::PointerMoved(p + vec2(8. * i as f32, 0.))]);
    }
    // The final movement and release can arrive in the same update.
    d.press(p + vec2(96., 0.), false);
    d.draw(vec![]);
    let recorded = d.app.doc().unwrap().book.timeline.clone();
    let keys = &recorded.macros[0].keys;
    assert!(keys.len() > 2, "{keys:?}");
    assert!(keys.values().all(|v| (20.0..=80.).contains(v)));
    assert!(keys[&0] < keys[&d.app.studio.player.frame]);
    assert!(!d.app.studio.player.playing);
    let sample = d.app.frame_params();
    assert!(sample.blur > 60. && sample.black > 145., "{keys:?}");
    d.app.step_history(Step::Back);
    assert_eq!(&d.app.doc().unwrap().book.timeline, &previous);
    d.app.step_history(Step::Forward);
    assert_eq!(&d.app.doc().unwrap().book.timeline, &recorded);
    click(&mut d, "Automation");
    click(&mut d, "Clear keys");
    assert!(d.app.doc().unwrap().book.timeline.macros[0].keys.is_empty());
    assert_eq!(d.app.frame_params(), sample);
    click(&mut d, "Remove macro");
    assert!(d.app.doc().unwrap().book.timeline.macros.is_empty());
}

#[test]
fn a_keyed_single_uses_native_values_before_and_after_grouping() {
    let mut d = Desk::new();
    d.app.studio.player.open = true;
    d.app.workspace.hide_right = true;
    d.app.store.active.params.algorithm = Algorithm::Dots45;
    d.app.store.active.params.size = 7.;
    d.app.store.active.params.blur = 0.;
    for label in ["+", "Macro…", "+ Add target", "Pattern size", "Key value"] {
        click(&mut d, label);
    }
    let t = &d.app.doc().unwrap().book.timeline;
    assert_eq!(t.macros[0].keys[&0], 7.);
    assert_eq!(d.app.frame_params().size, 7.);
    click(&mut d, "+ Add target");
    click(&mut d, "Blur");
    let t = &d.app.doc().unwrap().book.timeline;
    assert_eq!(t.macros[0].keys[&0], 25.);
    assert_eq!(d.app.frame_params().size, 7.);
    assert_eq!(d.app.frame_params().blur, 0.);
    find(&mut d, "Set different endpoints to move a fixed target.");
    click(&mut d, "−");
    let t = &d.app.doc().unwrap().book.timeline;
    assert_eq!(t.macros[0].keys[&0], 7.);
    assert_eq!(d.app.frame_params().size, 7.);
}
