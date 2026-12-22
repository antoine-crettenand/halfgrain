use super::*;
use files::ExportKind;
use halfgrain::engine::dither_grid;

#[derive(Default, Clone, Copy, PartialEq)]
enum Format {
    #[default]
    Png,
    Svg,
    Layers,
}

#[derive(Default)]
pub(super) struct Options {
    format: Format,
    batch: bool,
    stretch: bool,
}

impl Format {
    fn destination(self, dialog: rfd::FileDialog, name: String, black: bool) -> Option<ExportKind> {
        match self {
            Self::Layers => dialog
                .pick_folder()
                .map(|dir| ExportKind::Layers { dir, stem: name }),
            Self::Png => image_path(dialog, &name, "png").map(ExportKind::Image),
            Self::Svg => {
                image_path(dialog, &name, "svg").map(|path| ExportKind::Vector { path, black })
            }
        }
    }
}

fn image_path(dialog: rfd::FileDialog, name: &str, ext: &str) -> Option<PathBuf> {
    dialog
        .add_filter(ext.to_uppercase(), &[ext])
        .set_file_name(format!("{name}-dither.{ext}"))
        .save_file()
        .map(|file| file.with_extension(ext))
}
impl App {
    pub(super) fn export_ui(&mut self, ctx: &egui::Context) {
        let Some(doc) = self.doc() else {
            self.export_open = false;
            return;
        };
        let source = doc.source.clone();
        let name = doc.name.clone();
        let video = doc.book.timeline.clip.is_some();
        if video {
            self.studio.player.playing = false;
        }
        let black_id = egui::Id::unique("svg black only");
        let mut black = ctx.data_mut(|d| *d.get_persisted_mut_or(black_id, false));
        let options = &mut self.export_options;
        let count = self.docs.len();
        let mut save = false;
        let frame = egui::Frame::window(&ctx.global_style())
            .inner_margin(16)
            .corner_radius(10);
        let r = egui::Modal::new(egui::Id::unique("export"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(384.);
                ui.spacing_mut().item_spacing.y = 10.;
                ui.horizontal(|ui| {
                    ui.heading("Export");
                    ui.add(egui::Label::new(egui::RichText::new(&name).weak()).truncate())
                        .on_hover_text(&name);
                });
                if video {
                    ui.small("Exports the base picture. Use Render in Timeline for video.");
                }
                ui.separator();
                row(ui, "Format", |ui| {
                    segments(
                        ui,
                        &mut options.format,
                        &[
                            (Format::Png, "PNG"),
                            (Format::Svg, "SVG"),
                            (Format::Layers, "Ink layers"),
                        ],
                    )
                });
                if options.format != Format::Png || count < 2 {
                    options.batch = false;
                }
                if count > 1 && options.format == Format::Png {
                    row(ui, "", |ui| {
                        ui.checkbox(&mut options.batch, format!("All {count} pictures"))
                            .on_hover_text("Each picture uses its own export settings.");
                    });
                }
                let summary = if options.batch {
                    ui.weak("Each picture keeps its own size and settings.");
                    Some(format!("{count} PNG files"))
                } else {
                    resolution_controls(ui, &source, &mut self.params, &mut options.stretch)
                };
                match options.format {
                    Format::Svg => {
                        row(ui, "Inks", |ui| {
                            segments(
                                ui,
                                &mut black,
                                &[(false, "Separate layers"), (true, "Black only")],
                            )
                        });
                        ui.weak("SVG skips paper texture and post-dither effects.");
                    }
                    Format::Layers => {
                        ui.weak("One transparent PNG per ink in the folder you choose.");
                    }
                    Format::Png => {}
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if let Some(text) = &summary {
                        let (w, h) = source.size();
                        ui.strong(text).on_hover_text(if options.batch {
                            "One PNG per picture".to_owned()
                        } else if let Some((x, y)) = dither_grid(&source, &self.params) {
                            format!("Source  {w} × {h} px\nGrid  {x} × {y} cells")
                        } else {
                            format!("Source  {w} × {h} px\nContinuous screen")
                        });
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let accent = ui.visuals().selection;
                        let button = egui::Button::new(
                            egui::RichText::new(if self.exporting {
                                "Exporting…"
                            } else {
                                "Export…"
                            })
                            .color(accent.stroke.color)
                            .strong(),
                        )
                        .fill(accent.bg_fill)
                        .min_size(vec2(96., 28.));
                        save = ui
                            .add_enabled(summary.is_some() && !self.exporting, button)
                            .clicked();
                        if ui
                            .add_sized(
                                [72., 28.],
                                egui::Button::new("Close").frame_when_inactive(false),
                            )
                            .clicked()
                        {
                            self.export_open = false;
                        }
                    });
                });
            });
        ctx.data_mut(|d| d.insert_persisted(black_id, black));
        if save {
            self.save_export(source, name, black);
        }
        if r.should_close() {
            self.export_open = false;
        }
        if !self.export_open {
            self.export_options.batch = false;
        }
    }

    fn save_export(&mut self, source: Arc<Source>, name: String, black: bool) {
        let dialog = rfd::FileDialog::new();
        let jobs = if self.export_options.batch {
            let Some(dir) = dialog.pick_folder() else {
                return;
            };
            self.docs
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    (
                        d.source.clone(),
                        ExportKind::Image(dir.join(format!("{:03}-{}.png", i + 1, d.name))),
                        self.document_params(&d.book).clone(),
                    )
                })
                .collect()
        } else {
            let Some(kind) = self.export_options.format.destination(dialog, name, black) else {
                return;
            };
            vec![(source, kind, self.params.clone())]
        };
        self.exporting = true;
        self.export_open = false;
        self.status = "Exporting…".into();
        self.worker.export(jobs);
    }
}

fn row(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        widgets::row_label(ui, label, 68.);
        body(ui);
    });
}

fn resolution_controls(
    ui: &mut Ui,
    src: &Source,
    p: &mut Params,
    stretch: &mut bool,
) -> Option<String> {
    let available = native_available(p);
    let (sw, sh) = src.size();
    let stretched = |w, h| h != proportional(w, sw, sh) && w != proportional(h, sh, sw);
    let (width, height) = match p.output {
        Output::Custom { width, height } => (width, height),
        _ => layout(src, p, p.output).map_or(src.size(), |plan| plan.size),
    };
    let mut mode = p.output;
    let native = if matches!(mode, Output::Native(_)) {
        mode
    } else {
        Output::Native(1)
    };
    let sizes = [
        (Output::Auto, "Auto"),
        (Output::Source, "Source"),
        (Output::Custom { width, height }, "Custom"),
        (native, "Native"),
    ];
    row(ui, "Size", |ui| {
        segments(ui, &mut mode, &sizes[..if available { 4 } else { 3 }])
    });
    if mode != p.output {
        if matches!(mode, Output::Custom { .. }) {
            *stretch = false;
        }
        p.output = mode;
    }
    match p.output {
        Output::Native(mut k) => {
            row(ui, "Scale", |ui| {
                segments(
                    ui,
                    &mut k,
                    &[(1, "1×"), (2, "2×"), (4, "4×"), (8, "8×"), (16, "16×")],
                )
            });
            p.output = Output::Native(k);
        }
        Output::Custom {
            mut width,
            mut height,
        } => {
            if stretched(width, height) {
                *stretch = true;
            }
            row(ui, "Pixels", |ui| {
                let field = |ui: &mut Ui, n: &mut usize| {
                    widgets::number(
                        ui,
                        egui::DragValue::new(n).range(1..=200_000_000),
                        Some([86., 24.]),
                    )
                    .changed()
                };
                if field(ui, &mut width) && !*stretch {
                    height = proportional(width, sw, sh);
                }
                ui.weak("×");
                if field(ui, &mut height) && !*stretch {
                    width = proportional(height, sh, sw);
                }
                let mut linked = !*stretch;
                if ui
                    .checkbox(&mut linked, "Keep ratio")
                    .on_hover_text("Keep the source proportions")
                    .changed()
                {
                    *stretch = !linked;
                    if linked {
                        height = proportional(width, sw, sh);
                    }
                }
            });
            p.output = Output::Custom { width, height };
            if stretched(width, height) {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "These dimensions stretch the image.",
                );
            }
        }
        _ => {}
    }

    resolution_summary(ui, src, p, available)
}
fn resolution_summary(ui: &mut Ui, src: &Source, p: &Params, available: bool) -> Option<String> {
    let plan = match layout(src, p, p.output) {
        Ok(plan) => plan,
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e.to_string());
            return None;
        }
    };
    let (w, h) = plan.size;
    let warn = ui.visuals().warn_fg_color;
    if pixels_hide_pattern(src, p) {
        ui.colored_label(warn, "Reduce Pixel size to reveal the pattern.");
    }
    if p.shapes_cells() && !plan.draws_shapes(p) {
        ui.colored_label(
            warn,
            "Round dots and bleed need at least 3 pixels per cell. Increase the output size.",
        );
    }
    if dither_grid(src, p).is_some_and(|(gw, gh)| w < gw || h < gh) {
        ui.colored_label(
            warn,
            "This size skips dither cells. Increase the output size to keep them all.",
        );
    }
    let auto = match (p.output, available) {
        (Output::Auto, true) => " · Native",
        (Output::Auto, false) => " · Source",
        _ => "",
    };
    Some(format!("{w} × {h} px{auto}"))
}

fn proportional(value: usize, from: usize, to: usize) -> usize {
    ((value as u64 * to as u64 + from as u64 / 2) / from as u64).clamp(1, 200_000_000) as usize
}
