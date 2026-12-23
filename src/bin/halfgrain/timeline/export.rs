use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) fn controls(
    ui: &mut Ui,
    player: &mut Player,
    timeline: &mut Cow<'_, Timeline>,
    exporting: bool,
    cancel: Option<&AtomicBool>,
) -> Option<PathBuf> {
    if exporting {
        if let Some(stop) = cancel
            && ui.button("Cancel export").clicked()
        {
            stop.store(true, Ordering::Relaxed);
        }
        return None;
    }
    let button = ui
        .button("Render…")
        .on_hover_text("Choose an animation format and destination");
    popup(&button, 196., |ui| {
        ui.strong("Render animation");
        let movies = halfgrain::motion::movie_export_available();
        let mut format = timeline.format;
        for f in halfgrain::motion::Format::ALL {
            let usable = movies || !f.needs_movie_encoder();
            ui.add_enabled_ui(usable, |ui| {
                ui.selectable_value(&mut format, f, f.label())
                    .on_hover_text(f.hint())
                    .on_disabled_hover_text("Requires macOS video support or FFmpeg");
            });
        }
        if format != timeline.format {
            timeline.to_mut().format = format;
        }
        ui.separator();
        let usable = movies || !format.needs_movie_encoder();
        if ui
            .add_enabled(usable, egui::Button::new("Choose destination…"))
            .on_hover_text(format.hint())
            .on_disabled_hover_text("Choose GIF, WebP or PNG frames, or install FFmpeg")
            .clicked()
        {
            ui.close();
            player.playing = false;
            let mut dialog = rfd::FileDialog::new();
            dialog = match format.extension() {
                Some(ext) => dialog
                    .set_file_name(format!("Film.{ext}"))
                    .add_filter(format.label(), &[ext]),
                None => dialog.set_file_name("Frames"),
            };
            return dialog.save_file().map(|p| format.destination(&p));
        }
        None
    })
    .flatten()
}

impl App {
    pub(super) fn start_render(&mut self, path: PathBuf) {
        let doc = &self.docs[self.current];
        let timeline = doc.book.timeline.clone();
        let src = doc.source.clone();
        let base = self.params.clone();
        self.exporting = true;
        let stop = Arc::new(AtomicBool::new(false));
        self.studio.cancel = Some(stop.clone());
        self.worker.spawn(move |send| {
            let result = timeline.export_until(
                &src,
                &base,
                &path,
                |i| {
                    send(Event::Message(format!(
                        "Rendering frame {} of {}",
                        i + 1,
                        timeline.frames
                    )));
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
