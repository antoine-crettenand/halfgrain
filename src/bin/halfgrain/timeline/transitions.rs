use super::*;
use halfgrain::motion::{Ease, TransitionKind, TransitionSettings};
use halfgrain::project::Variation;

pub(crate) fn name(variation: &Variation) -> String {
    let name = if variation.name.trim().is_empty() {
        variation.params.algorithm.label()
    } else {
        &variation.name
    };
    with_motion(name, &variation.params)
}

pub(super) fn with_motion(name: &str, params: &Params) -> String {
    match motion_label(params) {
        Some(label) => format!("{name} · {label}"),
        None => name.to_owned(),
    }
}

pub(crate) fn motion_label(params: &Params) -> Option<String> {
    let motion = &params.temporal;
    if !motion.enabled(params.mode) {
        return None;
    }
    let selected = motion.kind.label();
    Some(if motion.inks.filtered(params.mode) {
        format!("{selected} / {}", motion.other.kind.label())
    } else {
        selected.to_owned()
    })
}

// A ComboBox would replace the enclosing popup in egui's popup memory.
pub(crate) fn choice<'a>(
    ui: &mut Ui,
    label: &str,
    selected: impl egui::IntoAtoms<'a>,
    options: impl FnOnce(&mut Ui) -> bool,
) {
    use egui::menu::{MenuConfig, MenuState, SubMenuButton};
    ui.horizontal(|ui| {
        widgets::row_label(ui, label, widgets::LABEL);
        let button = egui::Button::new(selected)
            .right_text(SubMenuButton::arrow_atom(None))
            .min_size(vec2(ui.available_width(), 24.))
            .truncate();
        // Keep the child active for the click pass. Otherwise the parent
        // treats that click as an outside click and closes as well.
        let close = ui.next_auto_id().with("close picker");
        if ui.data_mut(|d| d.remove_temp::<bool>(close)).is_some() {
            MenuState::from_ui(ui, |state, _| state.open_item = None);
        }
        let (_, menu) = SubMenuButton::from_button(button)
            .config(MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside))
            .ui(ui, |ui| {
                ui.set_width(208.);
                egui::ScrollArea::vertical()
                    .max_height(280.)
                    .show(ui, options)
                    .inner
            });
        if menu.is_some_and(|m| m.inner) {
            ui.data_mut(|d| d.insert_temp(close, true));
            ui.request_repaint();
        }
    });
}

pub(crate) fn method(ui: &mut Ui, kind: &mut TransitionKind) {
    choice(ui, "Transition", kind.label(), |ui| {
        let mut picked = false;
        for option in TransitionKind::ALL {
            picked |= ui
                .selectable_value(kind, option, option.label())
                .on_hover_text(match option {
                    TransitionKind::Darks => "Reveal the next variation in the shadows first.",
                    TransitionKind::Lights => "Start with the highlights.",
                    TransitionKind::Detail => "Start with edges and fine texture.",
                    TransitionKind::Scatter => "Reveal scattered cells across the picture.",
                    TransitionKind::Sweep => "Move across the picture at a chosen angle.",
                    TransitionKind::Radial => "Spread outwards from a chosen point.",
                })
                .clicked();
        }
        picked
    });
}

fn controls(ui: &mut Ui, settings: &mut TransitionSettings) {
    let defaults = TransitionSettings::default();
    method(ui, &mut settings.kind);
    int_slider(ui, "Cell size", &mut settings.size, 1..=64, defaults.size);
    match settings.kind {
        TransitionKind::Sweep => {
            widgets::slider_with_help(
                ui,
                ("Angle", "°"),
                Some("At 0° the next variation appears from left to right."),
                &mut settings.angle,
                -180.0..=180.,
                1.,
                defaults.angle,
            );
        }
        TransitionKind::Radial => {
            for (i, label) in ["Centre X", "Centre Y"].into_iter().enumerate() {
                widgets::slider_with_help(
                    ui,
                    (label, "%"),
                    None,
                    &mut settings.centre[i],
                    0.0..=100.,
                    1.,
                    defaults.centre[i],
                );
            }
        }
        _ => {}
    }
}

fn options(
    ui: &mut Ui,
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    variations: &[projects::VariationEntry],
) -> bool {
    let frame = player.frame;
    let mut picked = false;
    for shot in variations {
        let label = name(&shot.data);
        let button = egui::Button::selectable(
            timeline.transitions.keys.get(&frame) == Some(&shot.data),
            shot.transition_label(),
        )
        .truncate();
        if ui.add(button).on_hover_text(label).clicked() {
            timeline
                .to_mut()
                .transitions
                .keys
                .insert(frame, shot.data.clone());
            player.seek(frame);
            picked = true;
        }
    }
    picked
}

pub(super) fn animate(
    ui: &mut Ui,
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    variations: &[projects::VariationEntry],
) {
    const ADD: &str = "Add variation to timeline";
    if variations.is_empty() {
        let button = egui::Button::new(ADD).right_text(egui::menu::SubMenuButton::arrow_atom(None));
        ui.add_enabled(false, button)
            .on_disabled_hover_text("Capture a variation first.");
        return;
    }
    ui.menu_button(ADD, |ui| {
        ui.set_width(220.);
        let verb = if timeline.transitions.keys.contains_key(&player.frame) {
            "Replace key"
        } else {
            "Add key"
        };
        ui.weak(format!("{verb} at frame {}", player.frame + 1));
        egui::ScrollArea::vertical()
            .max_height(280.)
            .show(ui, |ui| {
                if options(ui, player, timeline, variations) {
                    ui.close();
                }
            });
    })
    .response
    .on_hover_text("Copy a variation to this frame");
}

fn settings(
    ui: &mut Ui,
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    variations: &[projects::VariationEntry],
) {
    let track = &timeline.transitions;
    let previous = (track.settings, track.ease, track.repeat);
    let (mut settings, mut ease, mut repeat) = previous;
    ui.strong("Variations");
    ui.separator();
    controls(ui, &mut settings);
    choice(ui, "Interpolation", ease.label(), |ui| {
        let mut picked = false;
        for option in Ease::ALL {
            picked |= ui
                .selectable_value(&mut ease, option, option.label())
                .clicked();
        }
        picked
    });
    tracks::repeat_controls(ui, timeline.looping(), &mut repeat);
    if (settings, ease, repeat) != previous {
        let track = &mut timeline.to_mut().transitions;
        (track.settings, track.ease, track.repeat) = (settings, ease, repeat);
        if !player.previewing() {
            player.seek(player.frame);
        }
    }

    ui.separator();
    let frame = player.frame;
    let keys = &timeline.transitions.keys;
    let here = keys.get(&frame);
    let selected = here.map_or_else(|| "Add variation…".to_owned(), name);
    let has_key = here.is_some();
    if keys.len() == 1 {
        ui.weak("Add a variation at another frame to make a transition.");
    }
    ui.add_enabled_ui(!variations.is_empty(), |ui| {
        choice(ui, &format!("Frame {}", frame + 1), selected, |ui| {
            options(ui, player, timeline, variations)
        });
    })
    .response
    .on_hover_text(
        "Copy a variation to this frame. Later changes to the original won’t affect the key.",
    )
    .on_disabled_hover_text("Capture a variation to add or replace a key.");
    ui.horizontal(|ui| {
        if ui
            .add_enabled(has_key, egui::Button::new("Remove key"))
            .on_hover_text("Remove only the variation key at this frame")
            .clicked()
        {
            timeline.to_mut().transitions.keys.remove(&frame);
            ui.close();
        }
        if ui
            .button("Remove track")
            .on_hover_text("Keep all variations and other tracks")
            .clicked()
        {
            timeline.to_mut().transitions.keys.clear();
            ui.close();
        }
    });
}

pub(super) fn row(
    ui: &mut Ui,
    player: &mut Player,
    range: egui::emath::Rangef,
    timeline: &mut Cow<'_, Timeline>,
    variations: &[projects::VariationEntry],
) {
    ui.horizontal(|ui| {
        let track = &timeline.transitions;
        let button = tracks::label_button(ui, "Variations").on_hover_text(format!(
            "{} · {} · {}",
            track.settings.kind.label(),
            track.ease.label(),
            if timeline.looping() {
                "Seamless loop"
            } else {
                track.repeat.label()
            },
        ));
        if button.clicked() && player.playing {
            player.seek(player.frame);
        }
        popup(&button, 304., |ui| {
            settings(ui, player, timeline, variations)
        });
        tracks::key_strip(
            ui,
            player,
            range,
            timeline,
            drag::Lane::Variations,
            "Click to seek · Drag a key to move it · Click Variations to edit",
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use halfgrain::engine::temporal::MotionKind;

    #[test]
    fn variation_label_lists_selected_then_remaining_while_split_is_active() {
        let mut p = Params::default();
        p.temporal.other.kind = MotionKind::Shimmer;
        assert_eq!(with_motion("Copper", &p), "Copper");
        p.temporal.inks.toggle(p.mode, 0);
        assert_eq!(with_motion("Copper", &p), "Copper · Off / Shimmer");
        p.temporal.kind = MotionKind::Drift;
        assert_eq!(with_motion("Copper", &p), "Copper · Drift / Shimmer");
        p.temporal.inks.clear(p.mode);
        assert_eq!(with_motion("Copper", &p), "Copper · Drift");
    }

    #[test]
    fn popup_edits_transition_and_copies_or_removes_just_the_variation() {
        let mut variations = ["Copper", "Indigo"].map(|name| projects::VariationEntry {
            key: 0,
            thumb: None,
            data: Variation {
                name: name.into(),
                params: Params::default(),
            },
        });
        variations[1].data.params.temporal.kind = MotionKind::Drift;
        let mut original = Timeline::default();
        original
            .transitions
            .keys
            .insert(0, variations[0].data.clone());
        original.palette.keys.insert(3, vec![Swatch::new([127; 3])]);
        let mut timeline = Cow::Borrowed(&original);
        let mut player = Player {
            frame: 3,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut click = |timeline: &mut Cow<'_, Timeline>, label: &str| {
            let mut draw = |events| {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 620.))),
                    events,
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    let range = egui::emath::Rangef::new(200., 880.);
                    row(ui, &mut player, range, timeline, &variations);
                });
                out.textures_delta.clear();
                out.shapes
            };
            draw(vec![]);
            let pos = draw(vec![])
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {label}"));
            draw(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                draw(vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }]);
            }
            draw(vec![])
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        click(&mut timeline, "Variations");
        click(&mut timeline, "Darks first");
        let visible = click(&mut timeline, "Radial");
        assert!(visible.iter().any(|s| s == "Centre X"));
        assert!(!visible.iter().any(|s| s == "Darks first"));
        assert_eq!(timeline.transitions.settings.kind, TransitionKind::Radial);
        click(&mut timeline, "Add variation…");
        click(&mut timeline, "Indigo · Drift");
        assert_eq!(timeline.transitions.keys[&3], variations[1].data);
        click(&mut timeline, "Indigo · Drift");
        let visible = click(&mut timeline, "Copper");
        assert!(!visible.iter().any(|s| s == "Indigo · Drift"));
        assert_eq!(timeline.transitions.keys[&3], variations[0].data);
        click(&mut timeline, "Remove key");
        assert_eq!(timeline.transitions.keys, original.transitions.keys);
        assert_eq!(timeline.palette, original.palette);
        assert!(player.previewing());
    }
}
