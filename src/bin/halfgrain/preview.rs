use super::{
    App, Coverage, Mode, Preview, Quality, TextureHandle, TextureOptions, egui, fit_texture,
    timeline, worker,
};
use std::sync::Arc;
use std::time::Duration;

const PREVIEW_OPTIONS: TextureOptions = TextureOptions {
    magnification: egui::TextureFilter::Nearest,
    ..TextureOptions::LINEAR
};

#[derive(Clone)]
pub(super) struct Frame {
    pub texture: TextureHandle,
    pub cover: (usize, usize),
    coverage: Vec<Coverage>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Request {
    pub id: u64,
    pub quality: Quality,
    pub adjusted: bool,
    pub solo: Option<usize>,
}

#[derive(Default)]
pub(super) struct PreviewState {
    frame: Option<Frame>,
    before_hold: Option<Frame>,
    error: Option<String>,
    latest: Request,
    // Results through this ID have been displayed, failed, or invalidated.
    settled: u64,
    palette_preview: bool,
    quality: Quality,
    slow: bool,
}

impl PreviewState {
    pub(super) fn new(quality: Quality) -> Self {
        Self {
            quality,
            ..Self::default()
        }
    }

    pub(super) fn latest(&self) -> Request {
        self.latest
    }

    pub(super) fn pending(&self) -> bool {
        self.settled < self.latest.id
    }

    pub(super) fn quality(&self) -> Quality {
        self.quality
    }

    pub(super) fn set_quality(&mut self, quality: Quality) -> bool {
        if self.quality == quality {
            return false;
        }
        self.quality = quality;
        self.slow = false;
        true
    }

    fn view_changed(&self, adjusted: bool, solo: Option<usize>) -> bool {
        adjusted != self.latest.adjusted || solo != self.latest.solo
    }

    pub(super) fn needs_refresh(
        &self,
        adjusted: bool,
        solo: Option<usize>,
        dragging: bool,
    ) -> bool {
        self.view_changed(adjusted, solo) || (!dragging && self.latest.quality != self.quality)
    }

    // An automatic palette audition sends an extraction pass before the print.
    // Its pixels must never surface after a seek, bypass or another selection.
    pub(super) fn set_palette_preview(&mut self, active: bool) {
        if active || self.palette_preview {
            self.invalidate();
        }
        self.palette_preview = active;
    }

    pub(super) fn begin(&mut self, adjusted: bool, solo: Option<usize>, dragging: bool) -> Request {
        // Edits, seeks and other new renders supersede the frame saved on A-down.
        self.before_hold = None;
        if self.view_changed(adjusted, solo) {
            self.invalidate();
        }
        self.latest = Request {
            id: self.latest.id + 1,
            quality: if dragging && self.slow {
                Quality::Draft
            } else {
                self.quality
            },
            adjusted,
            solo,
        };
        self.latest
    }

    pub(super) fn invalidate(&mut self) {
        self.before_hold = None;
        self.settled = self.latest.id;
    }

    pub(super) fn reset_document(&mut self) {
        self.invalidate();
        self.frame = None;
        self.error = None;
        self.slow = false;
    }

    pub(super) fn frame(&self) -> Option<&Frame> {
        self.frame.as_ref()
    }

    pub(super) fn coverage(&self) -> &[Coverage] {
        self.frame.as_ref().map_or(&[], |frame| &frame.coverage)
    }

    pub(super) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub(super) fn capture(&mut self) -> Option<Frame> {
        let settled = !self.pending() && self.latest.quality == self.quality;
        self.invalidate();
        if settled { self.frame.clone() } else { None }
    }

    pub(super) fn restore(&mut self, frame: Option<Frame>, adjusted: bool) -> bool {
        // A late draft must never replace a restored frame or a fresh request.
        self.invalidate();
        let Some(frame) = frame else { return false };
        self.frame = Some(frame);
        self.error = None;
        self.latest.adjusted = adjusted;
        self.latest.quality = self.quality;
        true
    }

    pub(super) fn display(
        &mut self,
        ctx: &egui::Context,
        image: egui::ColorImage,
        cover: (usize, usize),
        coverage: Vec<Coverage>,
    ) {
        let image = fit_texture(image, ctx.input(|i| i.max_texture_side));
        self.frame = Some(Frame {
            texture: ctx.load_texture("preview", image, PREVIEW_OPTIONS),
            cover,
            coverage,
        });
        self.error = None;
    }

    fn accept(&mut self, result: &worker::PreviewResult, video_active: bool) -> bool {
        // Intermediate stills keep a drag responsive. A clip must match the playhead.
        if result.id <= self.settled
            || result.id > self.latest.id
            || (result.id != self.latest.id && (result.video.is_some() || video_active))
        {
            return false;
        }
        self.settled = result.id;
        self.note_duration(result.quality, result.elapsed);
        true
    }

    pub(super) fn note_duration(&mut self, quality: Quality, elapsed: Duration) {
        if quality == self.quality {
            self.slow = elapsed.as_millis() > 60;
        }
    }

    fn reject(&mut self, id: u64, error: String) -> bool {
        if id != self.latest.id || !self.pending() {
            return false;
        }
        self.settled = id;
        self.frame = None;
        self.error = Some(error);
        true
    }

    #[cfg(test)]
    pub(super) fn settled_id(&self) -> u64 {
        self.settled
    }

    #[cfg(test)]
    pub(super) fn slow(&self) -> bool {
        self.slow
    }
}

impl App {
    pub(super) fn set_adjusted_hold(&mut self, held: bool) {
        self.workspace.holding_adjusted = held;
        if held && !self.preview.latest.adjusted {
            // Reuse the exact displayed frame on release, including any afterglow.
            let before = self.preview.capture();
            self.request_preview();
            self.preview.before_hold = before;
        } else if let Some(frame) = self.preview.before_hold.take()
            && self.workspace.mode != Preview::Adjusted
        {
            self.preview.restore(Some(frame), false);
        }
    }

    pub(super) fn accept_preview(&mut self, ctx: &egui::Context, result: worker::PreviewResult) {
        let video_active = self
            .doc()
            .is_some_and(|doc| doc.book.timeline.clip.is_some());
        if self.preview.accept(&result, video_active) {
            let worker::PreviewResult {
                video,
                image,
                cover,
                palette,
                coverage,
                ..
            } = result;
            if matches!(
                self.studio.player.palette_preview,
                Some(timeline::PalettePreview::CurrentImage)
            ) {
                if let Some(inks) = palette {
                    self.preview_palette(Some(inks));
                } else {
                    self.studio.player.discard_palette_preview();
                    self.request_preview();
                }
                return;
            }
            self.preview.display(ctx, image, cover, coverage);
            if self.palettes.draft().is_some() || self.preview.before_hold.is_some() {
                return;
            }
            self.update_video_source(ctx, video);
            if !self.animating_palette() && !self.preview.pending() && !self.previewing_variations()
            {
                self.extracted = palette.filter(|_| {
                    self.store.active.params.mode == Mode::Indexed
                        && self.store.active.params.palette.is_none()
                });
            }
        }
    }

    fn update_video_source(&mut self, ctx: &egui::Context, video: Option<worker::VideoFrame>) {
        // Comparisons on a clip are tied to the paused source frame.
        if let Some(frame) = &video
            && self
                .studio
                .player
                .original
                .as_ref()
                .is_none_or(|(last, _)| !Arc::ptr_eq(last, &frame.source))
            && let Some((doc, _)) = self.store.editing()
            && doc.book.compare.is_some()
        {
            doc.book.end_comparison(&mut self.workspace.mode);
        }
        self.studio.player.original = video.map(|v| {
            let original = fit_texture(v.image, ctx.input(|i| i.max_texture_side));
            (
                v.source,
                ctx.load_texture("movie original", original, PREVIEW_OPTIONS),
            )
        });
    }

    pub(super) fn reject_preview(&mut self, id: u64, error: String) {
        if !self.preview.reject(id, error) {
            return;
        }
        if self.palettes.draft().is_none() {
            self.extracted = None;
        }
        self.studio.player.playing = false;
    }
}
