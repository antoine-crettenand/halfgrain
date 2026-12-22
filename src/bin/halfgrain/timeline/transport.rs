use super::*;
use std::time::Duration;

impl Player {
    pub(super) fn seek(&mut self, frame: usize) {
        self.frame = frame;
        self.preview = true;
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
        let interval = Duration::from_secs_f64(1. / timeline.fps as f64);
        let next = self.next.get_or_insert(now + interval);
        if rendering {
            return None;
        }
        if *next <= now {
            self.frame = (self.frame + 1) % timeline.frames;
            *next = now + interval;
        }
        Some(next.saturating_duration_since(now))
    }
}

pub(super) fn controls(ui: &mut Ui, player: &mut Player, shortcut: &impl Fn(Key) -> bool) {
    ui.strong("Timeline");
    if player.inks_failed.is_some() && ui.button("Retry palette").clicked() {
        player.inks_failed = None;
        ui.ctx().request_repaint();
    }
    if ui
        .add_sized(
            [56., 24.],
            widgets::segment(
                ui,
                player.playing,
                if player.playing { "Pause" } else { "Play" },
            )
            .frame(true),
        )
        .on_hover_text("Play or pause · Space")
        .clicked()
        || shortcut(Key::Space)
    {
        player.playing = !player.playing;
        player.preview = true;
        player.next = None;
    }
    if ui
        .add(widgets::segment(ui, !player.preview, "Edit live"))
        .on_hover_text("Use the inspector values to edit and record keys.")
        .clicked()
    {
        player.playing = false;
        player.preview = false;
    }
    if ui
        .add(widgets::segment(ui, player.preview, "Preview"))
        .on_hover_text("Show the animation at the current frame.")
        .clicked()
    {
        player.seek(player.frame);
    }
}

pub(super) fn settings(ui: &mut Ui, timeline: &mut Cow<'_, Timeline>) {
    ui.strong("Timing");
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
    let (mut frames, mut fps, mut animate_seed, mut smoothing) = previous;
    ui.horizontal(|ui| {
        ui.add(
            egui::DragValue::new(&mut frames)
                .range(min..=max)
                .suffix(" frames"),
        )
        .on_hover_text("The sequence must include the last key.");
        ui.add_enabled(
            timeline.clip.is_none(),
            egui::DragValue::new(&mut fps).range(1..=120).suffix(" fps"),
        )
        .on_disabled_hover_text("Rate follows the imported video");
        ui.weak(format!("{:.2} s", frames as f64 / fps as f64));
    });
    widgets::slider_with_help(
        ui,
        ("Smoothing", "%"),
        Some("Reduce shimmer in still areas. Higher values can leave trails behind movement."),
        &mut smoothing,
        0.0..=100.,
        1.,
        0.,
    );
    ui.checkbox(&mut animate_seed, "Vary seed")
        .on_hover_text("Change the random pattern on every frame.");
    ui.separator();
    let current = (frames, fps, animate_seed, smoothing);
    if current != previous {
        let t = timeline.to_mut();
        (t.frames, t.fps, t.animate_seed, t.smoothing) = current;
    }
}

pub(super) fn scrubber(
    ui: &mut Ui,
    player: &mut Player,
    timeline: &Timeline,
    shortcut: &impl Fn(Key) -> bool,
) -> egui::emath::Rangef {
    ui.horizontal(|ui| {
        ui.allocate_ui(vec2(TRACK_LABEL, 24.), |ui| {
            ui.set_min_width(TRACK_LABEL);
            let back = ui
                .small_button("◀")
                .on_hover_text("Previous frame · ←")
                .clicked()
                || shortcut(Key::ArrowLeft);
            let forward = ui
                .small_button("▶")
                .on_hover_text("Next frame · →")
                .clicked()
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
            ui.weak(format!("/ {}", timeline.frames));
        });
        let (rect, r) =
            ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::click_and_drag());
        let range = rect.x_range().shrink(7.);
        let last = timeline.frames - 1;
        if (r.clicked() || r.dragged() || r.is_pointer_button_down_on())
            && let Some(pos) = r.interact_pointer_pos()
        {
            player.seek(egui::remap_clamp(pos.x, range, 0.0..=last as f32).round() as usize);
        }
        r.on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
            .on_hover_text("Drag to preview a frame · ← and → step one frame");
        let pen = ui.painter();
        let y = rect.bottom() - 4.;
        let at = |frame: usize| egui::lerp(range, frame as f32 / last as f32);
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
                    egui::FontId::monospace(10.),
                    muted,
                );
            }
        }
        for key in timeline.key_frames() {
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
