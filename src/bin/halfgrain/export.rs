use super::*;
use files::ExportKind;
use halfgrain::engine::dither_grid;

mod print;

#[derive(Default, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
enum Format {
    #[default]
    Png,
    Svg,
    Layers,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Options {
    pub(super) render_stretch: bool,
    format: Format,
    #[serde(skip)]
    batch: bool,
    stretch: bool,
    for_print: bool,
    print: files::PrintOptions,
}

impl Format {
    fn destination(
        self,
        dialog: rfd::FileDialog,
        name: String,
        black: bool,
        print: Option<&files::PrintOptions>,
    ) -> Option<ExportKind> {
        match self {
            Self::Layers => {
                let dir = dialog.pick_folder()?;
                Some(match print {
                    Some(options) => ExportKind::Print {
                        dir,
                        stem: name,
                        options: options.clone(),
                    },
                    None => ExportKind::Layers { dir, stem: name },
                })
            }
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
        let doc_id = doc.id;
        let name = doc.name.clone();
        let video = doc.book.timeline.clip.is_some();
        let show_source = video || self.studio.player.previewing();
        if video {
            self.studio.player.playing = false;
        }
        let black_id = egui::Id::unique("svg black only");
        let mut black = ctx.data_mut(|d| *d.get_persisted_mut_or(black_id, false));
        let options = &mut self.export_options;
        let count = self.store.docs().len();
        let mut save = false;
        let mut print_output = None;
        let r = dialog(ctx, "export").show(ctx, |ui| {
            header(ui, "Export", &name);
            if show_source {
                ui.small("Exports the live picture. Use Timeline → Render for the sequence.");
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
            let print_available = options.format == Format::Layers
                && self.store.active.params.mode == Mode::Overprint;
            if print_available {
                row(ui, "Output", |ui| {
                    segments(
                        ui,
                        &mut options.for_print,
                        &[(false, "Transparent"), (true, "Print")],
                    );
                });
            }
            let printing = print_available && options.for_print;
            let summary = if printing {
                let result = print::controls(
                    ui,
                    doc_id,
                    &source,
                    &self.store.active.params,
                    &mut options.print,
                );
                result.map(|(output, text)| {
                    print_output = Some(output);
                    text
                })
            } else if options.batch {
                ui.weak("Each picture keeps its own size and settings.");
                Some(format!("{count} PNG files"))
            } else {
                resolution_controls(
                    ui,
                    &source,
                    &mut self.store.active.params,
                    &mut options.stretch,
                    false,
                )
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
                Format::Layers if !printing => {
                    ui.weak("One transparent PNG per ink in the folder you choose.");
                }
                _ => {}
            }
            ui.separator();
            design::action_row(ui, |ui| {
                if let Some(text) = &summary {
                    let (w, h) = source.size();
                    ui.strong(text).on_hover_text(if options.batch {
                        "One PNG per picture".to_owned()
                    } else if printing {
                        format!(
                            "Source  {w} × {h} px\nOne greyscale PNG per ink at {} dpi",
                            options.print.dpi
                        )
                    } else if let Some((x, y)) = dither_grid(&source, &self.store.active.params) {
                        format!("Source  {w} × {h} px\nGrid  {x} × {y} cells")
                    } else {
                        format!("Source  {w} × {h} px\nContinuous screen")
                    });
                }
                let label = if self.exporting {
                    "Exporting…"
                } else {
                    "Export…"
                };
                save = actions(
                    ui,
                    widgets::export_button(ui, label),
                    summary.is_some() && !self.exporting,
                    &mut self.export_open,
                );
            });
        });
        ctx.data_mut(|d| d.insert_persisted(black_id, black));
        if save {
            self.save_export(source, name, black, print_output);
        }
        if r.should_close() {
            self.export_open = false;
        }
        if !self.export_open {
            self.export_options.batch = false;
        }
    }

    fn save_export(
        &mut self,
        source: Arc<Source>,
        name: String,
        black: bool,
        print_output: Option<Output>,
    ) {
        let dialog = rfd::FileDialog::new();
        let jobs = if self.export_options.batch {
            let Some(dir) = dialog.pick_folder() else {
                return;
            };
            self.store
                .docs()
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    (
                        d.source.clone(),
                        ExportKind::Image(dir.join(format!("{:03}-{}.png", i + 1, d.name))),
                        self.store.params_for(d).clone(),
                    )
                })
                .collect()
        } else {
            let print = print_output.map(|_| &self.export_options.print);
            let Some(kind) = self
                .export_options
                .format
                .destination(dialog, name, black, print)
            else {
                return;
            };
            let mut params = self.store.active.params.clone();
            if let Some(output) = print_output {
                params.output = output;
            }
            vec![(source, kind, params)]
        };
        self.exporting = true;
        self.export_open = false;
        self.status = "Exporting…".into();
        self.worker.export(jobs);
    }
}

pub(super) fn dialog(ctx: &egui::Context, id: &'static str) -> egui::Modal {
    let frame = egui::Frame::window(&ctx.global_style())
        .inner_margin(design::DIALOG_PADDING)
        .corner_radius(design::DIALOG);
    egui::Modal::new(egui::Id::unique(id)).frame(frame)
}

pub(super) fn header(ui: &mut Ui, title: &str, name: &str) {
    header_with_width(ui, title, name, 384.);
}

pub(super) fn header_with_width(ui: &mut Ui, title: &str, name: &str, width: f32) {
    ui.set_width(width);
    ui.spacing_mut().item_spacing.y = design::DIALOG_GAP;
    ui.spacing_mut().interact_size.y = 24.;
    ui.horizontal(|ui| {
        ui.heading(title);
        ui.add(egui::Label::new(egui::RichText::new(name).weak()).truncate())
            .on_hover_text(name);
    });
}

pub(super) fn actions(
    ui: &mut Ui,
    button: egui::Button<'_>,
    enabled: bool,
    open: &mut bool,
) -> bool {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let button = button.min_size(vec2(96., design::ACTION_HEIGHT));
        let save = ui.add_enabled(enabled, button).clicked();
        if ui
            .add_sized(
                [72., design::ACTION_HEIGHT],
                egui::Button::new("Close").frame_when_inactive(false),
            )
            .clicked()
        {
            *open = false;
        }
        save
    })
    .inner
}

pub(super) fn row(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        widgets::row_label(ui, label, 68.);
        body(ui);
    });
}

pub(super) fn resolution_controls(
    ui: &mut Ui,
    src: &Source,
    p: &mut Params,
    stretch: &mut bool,
    variations: bool,
) -> Option<String> {
    let available = !variations && native_available(p);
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
        let choices = if variations {
            &sizes[1..3]
        } else {
            &sizes[..if available { 4 } else { 3 }]
        };
        segments(ui, &mut mode, choices)
    });
    if mode != p.output {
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
            let mut linked = !*stretch && !stretched(width, height);
            row(ui, "Pixels", |ui| {
                let field = |ui: &mut Ui, n: &mut usize| {
                    widgets::number(
                        ui,
                        egui::DragValue::new(n).range(1..=200_000_000),
                        Some([86., 24.]),
                    )
                    .changed()
                };
                if field(ui, &mut width) && linked {
                    height = proportional(width, sw, sh);
                }
                ui.weak("×");
                if field(ui, &mut height) && linked {
                    width = proportional(height, sh, sw);
                }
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
