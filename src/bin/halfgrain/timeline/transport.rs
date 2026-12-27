use super::*;
use std::time::Duration;

impl Player {
    pub(crate) fn enable_bypass(&mut self) {
        self.discard_palette_preview();
        self.playing = false;
        self.bypass = self.open;
    }

    pub(crate) fn seek(&mut self, frame: usize) {
        self.discard_palette_preview();
        self.open = true;
        self.frame = frame;
        self.bypass = false;
        self.playing = false;
    }

    pub(super) fn advance(
        &mut self,
        timeline: &Timeline,
        rendering: bool,
        now: Instant,
    ) -> Option<Duration> {
        if !self.playing {
            return None;
        }
        self.frame = self.frame.max(timeline.start_frame);
        let interval = Duration::from_secs_f64(1. / timeline.fps as f64);
        let next = self.next.get_or_insert(now + interval);
        if rendering {
            return None;
        }
        if *next <= now {
            self.frame = if self.frame + 1 >= timeline.frames {
                timeline.start_frame
            } else {
                self.frame + 1
            };
            *next = now + interval;
        }
        Some(next.saturating_duration_since(now))
    }
}

pub(super) fn controls(ui: &mut Ui, player: &mut Player) {
    let toggle = egui::Button::selectable(player.bypass, (Icon::Bypass.atom(), "Bypass animation"));
    if ui
        .add(toggle)
        .on_hover_text(if player.bypass {
            "Show the animation at this frame."
        } else {
            "Pause and show the base settings at this frame. Keys stay unchanged."
        })
        .clicked()
    {
        if player.bypass {
            player.seek(player.frame);
        } else {
            player.enable_bypass();
        }
    }
    if player.inks_failed.is_some() && ui.button("Retry palette").clicked() {
        player.inks_failed = None;
        ui.ctx().request_repaint();
    }
}

pub(crate) fn capture(ui: &mut Ui, player: &Player, timeline: &Timeline, live: &Params) -> bool {
    let button = if egui::menu::is_in_menu(ui) {
        egui::Button::new((Icon::Variations.atom(), "Capture variation")).shortcut_text("⌘K")
    } else {
        egui::Button::new((Icon::Variations.atom(), "Capture"))
    };
    if player.previewing() && timeline.mixes_field_samples() {
        ui.add_enabled(false, button).on_disabled_hover_text(
            "Turn on Bypass animation to capture the base picture without the field.",
        );
        return false;
    }
    let source = match player.variation_frame(timeline, live) {
        Some(frame) => frame.single_look().map(Cow::Owned),
        None => Some(Cow::Borrowed(live)),
    };
    let response = ui.add_enabled(source.is_some(), button);
    if let Some(params) = source.as_deref() {
        response
            .on_hover_ui(|ui| {
                ui.label("Capture variation  ⌘K");
                ui.weak(transitions::with_motion(params.algorithm.label(), params));
            })
            .clicked()
    } else {
        response.on_disabled_hover_text(
            "Turn on Bypass animation or select a variation key to capture a single look.",
        );
        false
    }
}

pub(super) fn settings(ui: &mut Ui, timeline: &mut Cow<'_, Timeline>, mode: Mode) {
    let min = timeline.last_key().map_or(2, |n| (n + 1).max(2));
    let max = timeline
        .clip
        .as_ref()
        .map_or(36000, |c| c.length(timeline.fps).min(36000));
    let previous = (
        timeline.frames,
        timeline.fps,
        timeline.animate_seed,
        timeline.smoothing,
    );
    let (mut frames, mut fps, mut animate_seed, _) = previous;
    let still = timeline.clip.is_none();
    ui.horizontal(|ui| {
        ui.strong("Timing");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.weak(format!(
                "{:.2} s",
                timeline.output_frames() as f64 / fps as f64
            ));
        });
    });
    ui.columns_const(|[length, rate]| {
        widgets::number(
            length,
            egui::DragValue::new(&mut frames).range(min..=max).suffix(" frames"),
            Some([length.available_width(), 24.]),
        )
        .on_hover_text("The sequence must include the last key.");
        rate.add_enabled_ui(still, |ui| {
            widgets::number(
                ui,
                egui::DragValue::new(&mut fps).range(1..=120).suffix(" fps"),
                Some([ui.available_width(), 24.]),
            )
            .on_disabled_hover_text("Frame rate follows the imported video.");
        });
        if still {
            let mut seamless = timeline.seamless;
            if length.checkbox(&mut seamless, "Seamless loop")
                .on_hover_text("Wrap tracks and fit motion to whole cycles. The seed stays fixed. A matching last key starts the next cycle.")
                .changed() {
                timeline.to_mut().seamless = seamless;
            }
        }
        let seed = if still { rate } else { length };
        let mut vary = !timeline.looping() && animate_seed;
        if seed.add_enabled(!timeline.looping(), egui::Checkbox::new(&mut vary, "Vary seed"))
            .on_hover_text("Vary random patterns, grain and effects on each frame.")
            .on_disabled_hover_text("Seamless loop keeps the seed fixed.")
            .changed() {
            animate_seed = vary;
        }
    });
    let mut start = (timeline.start_frame + 1).min(frames);
    ui.horizontal(|ui| {
        widgets::row_label(ui, "Starting frame", widgets::LABEL);
        widgets::number(
            ui,
            egui::DragValue::new(&mut start).range(1..=frames),
            Some([ui.available_width(), 24.]),
        )
        .on_hover_text("Playback and rendering start here. Earlier keys remain editable.");
    });
    if start - 1 != timeline.start_frame {
        timeline.to_mut().start_frame = start - 1;
    }
    let smoothing = smoothing_slider(ui, timeline, mode);
    let current = (frames, fps, animate_seed, smoothing);
    if current != previous {
        let t = timeline.to_mut();
        (t.frames, t.fps, t.animate_seed, t.smoothing) = current;
    }
}

fn smoothing_slider(ui: &mut Ui, timeline: &Timeline, mode: Mode) -> f64 {
    let enabled = timeline.allows_smoothing(mode);
    let hint = if timeline.looping() {
        "Reduce flicker by anchoring diffusion dots to the starting frame with Motion off."
    } else {
        "Reduce shimmer in still areas. Higher values can leave trails behind movement."
    };
    let mut displayed = if enabled { timeline.smoothing } else { 0. };
    ui.add_enabled_ui(enabled, |ui| {
        widgets::slider_with_help(
            ui,
            ("Smoothing", "%"),
            Some(hint),
            &mut displayed,
            0.0..=100.,
            1.,
            0.,
        );
    })
    .response
    .on_disabled_hover_text(if timeline.has_variations() {
        "Transitions between variations keep smoothing off so each print stays distinct."
    } else if timeline.composites_looks() {
        "Local timing and field-driven macros use independent prints. Smoothing is paused."
    } else {
        "Recolour keeps smoothing off."
    });
    if enabled {
        displayed
    } else {
        timeline.smoothing
    }
}

fn transport_button(ui: &mut Ui, icon: Icon, label: &str, key: &str) -> bool {
    let response = ui.add_sized(
        [22., 24.],
        egui::Button::new(icon.atom()).frame_when_inactive(false),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    response.on_hover_text(format!("{label} · {key}")).clicked()
}

pub(super) fn scrubber(
    ui: &mut Ui,
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    shortcut: &impl Fn(Key) -> bool,
) -> egui::emath::Rangef {
    ui.horizontal(|ui| {
        ui.allocate_ui(vec2(TRACK_LABEL, 24.), |ui| {
            ui.set_min_width(TRACK_LABEL);
            ui.spacing_mut().item_spacing.x = design::SEGMENT_GAP;
            ui.spacing_mut().button_padding.x = 3.;
            let back = transport_button(ui, Icon::PreviousFrame, "Previous frame", "←")
                || shortcut(Key::ArrowLeft);
            let (icon, label) = if player.playing {
                (Icon::Pause, "Pause")
            } else {
                (Icon::Play, "Play")
            };
            if transport_button(ui, icon, label, "Space") || shortcut(Key::Space) {
                player.discard_palette_preview();
                player.playing = !player.playing;
                player.bypass = false;
                player.next = None;
            }
            let forward = transport_button(ui, Icon::NextFrame, "Next frame", "→")
                || shortcut(Key::ArrowRight);
            if back || forward {
                player.seek(if back {
                    player.frame.saturating_sub(1)
                } else {
                    (player.frame + 1).min(timeline.frames - 1)
                });
            }
            let mut frame = player.frame + 1;
            if widgets::number(
                ui,
                egui::DragValue::new(&mut frame).range(1..=timeline.frames),
                Some([48., 22.]),
            )
            .on_hover_text("Drag or enter a frame number")
            .changed()
            {
                player.seek(frame - 1);
            }
            ui.label(
                egui::RichText::new(format!("/ {}", timeline.frames))
                    .monospace()
                    .weak(),
            );
        });
        let (rect, r) =
            ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::click_and_drag());
        let range = rect.x_range().shrink(7.);
        let last = timeline.frames - 1;
        let pen = ui.painter();
        let y = rect.bottom() - 4.;
        let strip = drag::Strip {
            range,
            last,
            y,
            lane: drag::Lane::Ruler,
        };
        let keys = timeline.key_frames();
        let hit = strip.hit(&r, keys.iter().copied());
        let moving = strip.interact(ui, &r, hit, player, timeline);
        r.on_hover_text("Drag a dot to move all keys at that frame · Drag above to scrub");
        let at = |frame: usize| strip.x(frame);
        let muted = ui.visuals().weak_text_color();
        let accent = ui.visuals().selection.bg_fill;
        pen.hline(range, y, ui.visuals().widgets.noninteractive.bg_stroke);
        let spacing = last as f32 * 64. / range.span().max(1.);
        let stride = [
            1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000, 50000,
        ]
        .into_iter()
        .find(|&step| step as f32 >= spacing)
        .unwrap_or(50000);
        let minor = (stride / 5).max(1);
        for number in (minor..=timeline.frames).step_by(minor) {
            let x = at(number - 1);
            let major = number % stride == 0;
            pen.vline(
                x,
                y - if major { 6. } else { 3. }..=y,
                Stroke::new(1., muted),
            );
            if major && x + 36. < rect.right() {
                pen.text(
                    pos2(x + 3., rect.top()),
                    egui::Align2::LEFT_TOP,
                    number.to_string(),
                    egui::FontId::monospace(design::CAPTION),
                    muted,
                );
            }
        }
        if timeline.start_frame > 0 {
            let start = at(timeline.start_frame);
            pen.hline(
                range.min..=start,
                y,
                Stroke::new(3., muted.gamma_multiply(0.45)),
            );
            pen.vline(start, y - 8.0..=y, Stroke::new(2., muted));
        }
        for key in keys {
            let key = moving
                .filter(|&(from, _)| from == key)
                .map_or(key, |(_, to)| to);
            pen.circle_filled(pos2(at(key), y), 2.5, ui.visuals().strong_text_color());
        }
        let x = at(player.frame);
        pen.vline(x, rect.y_range(), Stroke::new(1.5, accent));
        pen.circle_filled(pos2(x, y), 4., accent);
        range
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_starts_and_wraps_at_the_selected_frame() {
        let t = Timeline {
            start_frame: 12,
            ..Default::default()
        };
        let mut player = Player {
            playing: true,
            ..Default::default()
        };
        let now = Instant::now();
        player.advance(&t, false, now);
        assert_eq!(player.frame, 12);
        player.frame = 71;
        player.advance(&t, false, now + Duration::from_secs(1));
        assert_eq!(player.frame, 12);
        player.seek(4);
        player.advance(&t, false, now);
        assert_eq!(player.frame, 4);
    }

    #[test]
    fn playback_waits_for_rendering_and_wraps_without_skipping_frames() {
        let t = Timeline {
            frames: 2,
            fps: 10,
            ..Default::default()
        };
        let mut player = Player {
            playing: true,
            ..Default::default()
        };
        let start = Instant::now();
        let period = Duration::from_millis(100);
        assert_eq!(player.advance(&t, false, start), Some(period));
        assert_eq!(player.advance(&t, true, start + period), None);
        assert_eq!(player.frame, 0);
        assert_eq!(player.advance(&t, false, start + period * 4), Some(period));
        assert_eq!(player.frame, 1);
        player.advance(&t, false, start + period * 5);
        assert_eq!(player.frame, 0);
        player.seek(1);
        assert_eq!(player.advance(&t, false, start + period * 6), None);
        assert_eq!(player.frame, 1);
    }
}
