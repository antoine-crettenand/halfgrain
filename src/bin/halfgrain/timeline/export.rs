use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::export as shared;
use halfgrain::motion::{Format, Mp4Quality, lossless_mp4_available, movie_export_available};

pub(super) fn controls(
    ui: &mut Ui,
    player: &mut Player,
    exporting: bool,
    cancel: Option<&AtomicBool>,
) {
    if let Some(stop) = cancel {
        if ui.button("Cancel export").clicked() {
            stop.store(true, Ordering::Relaxed);
        }
    } else if ui
        .add_enabled(!exporting, widgets::export_button(ui, "Render…"))
        .on_hover_text("Render the full timeline")
        .clicked()
    {
        player.playing = false;
        player.render_open = true;
    }
}

#[derive(Default)]
pub(crate) struct Encoders(Option<Arc<std::sync::OnceLock<(bool, bool)>>>);

impl Encoders {
    #[cfg(test)]
    pub(crate) fn resolved(&self) -> Option<(bool, bool)> {
        self.0.as_ref()?.get().copied()
    }

    pub(crate) fn get(&mut self, worker: &Worker, ctx: &egui::Context) -> Option<(bool, bool)> {
        self.probe(worker, ctx, || {
            (movie_export_available(), lossless_mp4_available())
        })
    }

    fn probe(
        &mut self,
        worker: &Worker,
        ctx: &egui::Context,
        check: impl FnOnce() -> (bool, bool) + Send + 'static,
    ) -> Option<(bool, bool)> {
        self.0
            .get_or_insert_with(|| {
                let result = Arc::new(std::sync::OnceLock::new());
                let ready = result.clone();
                let ctx = ctx.clone();
                worker.spawn(move |_| {
                    let _ = ready.set(check());
                    ctx.request_repaint();
                });
                result
            })
            .get()
            .copied()
    }
}

fn format_controls(
    ui: &mut Ui,
    timeline: &mut Cow<'_, Timeline>,
    encoders: Option<(bool, bool)>,
) -> bool {
    let (movies, available) = encoders.unwrap_or_default();
    let mut format = timeline.format;
    shared::row(ui, "Format", |ui| {
        ui.spacing_mut().item_spacing.x = design::SEGMENT_GAP;
        let width = (ui.available_width() - 4. * design::SEGMENT_GAP) / 5.;
        for (kind, label) in [
            (Format::Mp4, "MP4"),
            (Format::ProRes, "ProRes"),
            (Format::Gif, "GIF"),
            (Format::Webp, "WebP"),
            (Format::Frames, "PNG"),
        ] {
            let button = widgets::sized_segment(format == kind, label, vec2(width, 24.));
            if ui
                .add_enabled(movies || !kind.needs_movie_encoder(), button)
                .on_hover_text(kind.hint())
                .on_disabled_hover_text(if encoders.is_none() {
                    "Checking movie support…"
                } else {
                    "Requires macOS video support or FFmpeg"
                })
                .clicked()
            {
                format = kind;
            }
        }
    });
    if format != timeline.format {
        timeline.to_mut().format = format;
    }
    if format == Format::Mp4 {
        shared::row(ui, "Quality", |ui| {
            ui.spacing_mut().item_spacing.x = design::SEGMENT_GAP;
            let width = (ui.available_width() - design::SEGMENT_GAP) / 2.;
            for (quality, label) in [
                (Mp4Quality::Compatible, "Compatible"),
                (Mp4Quality::Lossless, "Lossless"),
            ] {
                let button = widgets::sized_segment(
                    timeline.mp4_quality == quality,
                    label,
                    vec2(width, 24.),
                );
                if ui
                    .add_enabled(quality == Mp4Quality::Compatible || available, button)
                    .on_disabled_hover_text(if encoders.is_none() {
                        "Checking movie support…"
                    } else {
                        "Requires FFmpeg with libx264rgb. Restart after installation."
                    })
                    .clicked()
                    && quality != timeline.mp4_quality
                {
                    timeline.to_mut().mp4_quality = quality;
                }
            }
        });
    }
    let warning = if encoders.is_none() && format.needs_movie_encoder() {
        Some("Checking movie support…")
    } else if timeline.lossless_mp4() && !available {
        Some("Lossless requires FFmpeg with libx264rgb. Choose Compatible or PNG.")
    } else if !movies && format.needs_movie_encoder() {
        Some("Movie encoder unavailable. Choose GIF, WebP or PNG.")
    } else if format == Format::Gif && timeline.fps > 100 {
        Some("GIF supports up to 100 fps. Lower the frame rate or choose another format.")
    } else {
        None
    };
    if let Some(text) = warning {
        ui.colored_label(ui.visuals().warn_fg_color, text);
    } else if timeline.lossless_mp4() {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            "QuickTime and Finder can display incorrect colours. Use ProRes for Mac playback.",
        )
        .on_hover_text("Lossless H.264 preserves RGB without alpha. Some players interpret RGB as YUV, turning whites pink and shadows green.");
    } else {
        ui.weak(format.hint());
    }
    warning.is_none()
}

pub(super) fn window(
    ctx: &egui::Context,
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    stretch: &mut bool,
    doc: &Doc,
    params: &mut Params,
    encoders: Option<(bool, bool)>,
) -> Option<PathBuf> {
    let source = &doc.source;
    let name = &doc.name;
    let mut save = false;
    let modal = shared::dialog(ctx, "timeline render").show(ctx, |ui| {
        shared::header(ui, "Render", name);
        ui.separator();
        let usable = format_controls(ui, timeline, encoders);
        let mut first = timeline
            .variation_frame(params, timeline.start_frame)
            .and_then(|frame| frame.single_look())
            .unwrap_or_else(|| timeline.sample(params, timeline.start_frame));
        if timeline.composites_looks() && !matches!(first.output, Output::Custom { .. }) {
            first.output = Output::Source;
        }
        let previous = first.output;
        let mut summary = shared::resolution_controls(
            ui,
            source,
            &mut first,
            stretch,
            timeline.composites_looks(),
        );
        if first.output != previous {
            params.output = first.output;
        }
        if timeline.format.needs_movie_encoder()
            && let Ok(raster) = timeline.raster(source, params)
        {
            let (w, h) = raster.movie_size();
            let scale = raster.movie_scale();
            if scale > 1 {
                summary = Some(format!("{w} × {h} px · Auto {scale}×"));
            } else if timeline.format == Format::Mp4
                && !timeline.lossless_mp4()
                && (w % 2 != 0 || h % 2 != 0)
            {
                summary = Some(format!("{} × {} px · Padded", w + w % 2, h + h % 2));
            }
        }
        shared::row(ui, "Timeline", |ui| {
            let timing = format!(
                "{} frames  ·  {} fps  ·  {:.2} s",
                timeline.output_frames(),
                timeline.fps,
                timeline.output_frames() as f64 / timeline.fps as f64
            );
            ui.label(timing);
            if timeline.looping() {
                ui.weak("Seamless loop");
            }
        });
        ui.separator();
        design::action_row(ui, |ui| {
            if let Some(text) = &summary {
                ui.strong(text)
                    .on_hover_text("The first frame sets the size for the whole animation.");
            }
            save = shared::actions(
                ui,
                widgets::export_button(ui, "Render…"),
                usable && summary.is_some(),
                &mut player.render_open,
            );
        });
    });
    if modal.should_close() {
        player.render_open = false;
    }
    if !save {
        return None;
    }
    let format = timeline.format;
    let dialog = rfd::FileDialog::new();
    let dialog = match format.extension() {
        Some(ext) => dialog
            .set_file_name(format!("{name}-dither.{ext}"))
            .add_filter(format.label(), &[ext]),
        None => dialog.set_file_name(format!("{name}-frames")),
    };
    let path = dialog.save_file()?;
    player.render_open = false;
    Some(format.destination(&path))
}

fn render_status(completed: usize, total: usize, elapsed: std::time::Duration) -> String {
    let frame = format!("Rendering frame {} of {total}", completed + 1);
    if completed == 0 {
        return frame;
    }
    let remaining = elapsed.as_secs_f64() / completed as f64 * (total - completed) as f64;
    let seconds = remaining.ceil() as u64;
    let estimate = match seconds {
        _ if remaining < 1.0 => "<1s".to_owned(),
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h {:02}m", seconds / 3600, seconds / 60 % 60),
    };
    format!("{frame}  ·  {estimate} left")
}

impl App {
    pub(super) fn start_render(&mut self, path: PathBuf) {
        let Some(doc) = self.store.current() else {
            return;
        };
        let timeline = doc.book.timeline.clone();
        let src = doc.source.clone();
        let base = self.store.active.params.clone();
        self.exporting = true;
        let stop = Arc::new(AtomicBool::new(false));
        self.studio.cancel = Some(stop.clone());
        self.worker.spawn(move |send| {
            let mut started = None;
            let total = timeline.output_frames();
            let result = timeline.export_until(
                &src,
                &base,
                &path,
                |i| {
                    let elapsed = started.get_or_insert_with(Instant::now).elapsed();
                    send(Event::Message(render_status(i, total, elapsed)));
                },
                || stop.load(Ordering::Relaxed),
            );
            send(Event::ExportDone(match result {
                Ok(()) => format!("Rendered {}", path.display()),
                Err(e) => format!("Timeline: {e}"),
            }));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::render_status;
    use std::time::Duration;

    #[test]
    fn opening_render_queues_one_probe_and_keeps_stills_available() {
        use super::*;
        let ctx = egui::Context::default();
        let (worker, _) = Worker::new(ctx.clone());
        let mut state = Encoders::default();
        let (send, receive) = std::sync::mpsc::channel();
        let result = state.probe(&worker, &ctx, move || {
            receive.recv_timeout(Duration::from_secs(5)).unwrap()
        });
        assert_eq!(result, None);
        assert!(state.get(&worker, &ctx).is_none());
        let timeline = Timeline {
            mp4_quality: Mp4Quality::Lossless,
            ..Default::default()
        };
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let mut t = Cow::Borrowed(&timeline);
            for (capabilities, can_render) in [
                (None, false),
                (Some((false, false)), false),
                (Some((true, false)), false),
                (Some((true, true)), true),
            ] {
                assert_eq!(format_controls(ui, &mut t, capabilities), can_render);
                assert_eq!(*t, timeline);
            }
            for format in [Format::Gif, Format::Webp, Format::Frames] {
                t.to_mut().format = format;
                assert!(format_controls(ui, &mut t, None));
            }
        });
        output.textures_delta.clear();
        send.send((true, false)).unwrap();
        assert_eq!(state.0.as_ref().unwrap().wait(), &(true, false));
        assert_eq!(state.get(&worker, &ctx), Some((true, false)));
    }

    #[test]
    fn estimate_counts_the_current_frame_until_it_is_written() {
        assert_eq!(
            render_status(0, 8, Duration::ZERO),
            "Rendering frame 1 of 8"
        );
        assert_eq!(
            render_status(2, 8, Duration::from_secs(21)),
            "Rendering frame 3 of 8  ·  1m 03s left"
        );
        assert!(render_status(7, 8, Duration::from_secs(14)).ends_with("2s left"));
        assert!(render_status(7, 8, Duration::from_millis(70)).ends_with("<1s left"));
        assert!(render_status(1, 62, Duration::from_secs(60)).ends_with("1h 01m left"));
    }
}
