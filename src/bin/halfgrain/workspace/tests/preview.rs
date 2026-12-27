use super::*;
use crate::worker::{PreviewResult, VideoFrame};

// Deliver results directly between requests. No UI frame drains the worker queue.
fn result(app: &App, ink: u8) -> PreviewResult {
    PreviewResult {
        id: app.preview.latest().id,
        quality: app.preview.latest().quality,
        elapsed: std::time::Duration::from_millis(5),
        video: None,
        image: egui::ColorImage::filled([1, 1], Color32::from_gray(ink)),
        cover: (1, 1),
        palette: Some(vec![Swatch::new([ink; 3])]),
        coverage: vec![Coverage {
            ink: [ink; 3],
            share: 1.,
            plate: None,
        }],
    }
}

#[test]
fn intermediate_stills_can_display_but_only_the_latest_can_replace_the_palette() {
    let mut desk = Desk::new();
    let app = &mut desk.app;
    app.choose_palette(None);
    app.request_preview();
    let first = result(app, 16);
    app.request_preview();
    let last = result(app, 32);
    let palette = last.palette.clone();
    app.accept_preview(&desk.ctx, first);
    assert_eq!(app.preview.coverage()[0].ink, [16; 3]);
    assert!(app.preview.pending() && app.extracted.is_none());
    app.accept_preview(&desk.ctx, last);
    assert_eq!(app.preview.coverage()[0].ink, [32; 3]);
    assert_eq!(app.extracted, palette);
    assert!(!app.preview.pending());
}

#[test]
fn discarded_palette_extractions_never_reach_the_canvas_or_the_base() {
    let mut desk = Desk::new();
    let app = &mut desk.app;
    let original = [0, 255].map(|v| Swatch::new([v; 3])).to_vec();
    app.choose_palette(Some(original.clone()));
    app.store
        .editing()
        .unwrap()
        .0
        .book
        .timeline
        .palette
        .keys
        .insert(0, original.clone());
    app.studio.player.seek(0);
    app.request_preview();
    let texture = app.preview.frame().unwrap().texture.id();
    app.choose_palette(None);
    let stale = result(app, 90);
    assert!(app.current_palette().is_none());
    app.studio.player.enable_bypass();
    app.request_preview();
    app.accept_preview(&desk.ctx, stale);
    assert_eq!(app.preview.frame().unwrap().texture.id(), texture);
    assert_eq!(app.current_palette(), Some(original.as_slice()));
    assert_eq!(app.store.active.params.palette, Some(original));
}

#[test]
fn late_frames_and_failures_leave_the_displayed_result_intact() {
    let mut desk = Desk::new();
    let app = &mut desk.app;
    app.request_preview();
    let mut old = result(app, 8);
    old.elapsed = std::time::Duration::from_millis(100);
    app.request_preview();
    app.accept_preview(&desk.ctx, result(app, 64));
    let texture = app.preview.frame().unwrap().texture.id();
    app.reject_preview(old.id, "late failure".into());
    app.accept_preview(&desk.ctx, old);
    assert_eq!(app.preview.frame().unwrap().texture.id(), texture);
    assert_eq!(app.preview.coverage()[0].ink, [64; 3]);
    assert!(app.preview.error().is_none() && !app.preview.pending() && !app.preview.slow());
}

#[test]
fn a_seek_rejects_late_video_frames_and_stills() {
    let mut desk = Desk::new();
    let app = &mut desk.app;
    let texture = app.preview.frame().unwrap().texture.id();
    app.studio.player.seek(1);
    app.request_preview();
    let mut previous = result(app, 32);
    previous.video = Some(VideoFrame {
        source: app.doc().unwrap().source.clone(),
        image: previous.image.clone(),
    });
    app.studio.player.seek(2);
    app.request_preview();
    app.accept_preview(&desk.ctx, previous);
    assert_eq!(app.preview.frame().unwrap().texture.id(), texture);
    assert!(app.studio.player.original.is_none() && app.preview.pending());

    // Simulate switching to a clip while the last still is in flight.
    let still = result(app, 64);
    app.store.editing().unwrap().0.book.timeline.clip = Some(halfgrain::motion::Clip {
        path: "clip.mp4".into(),
        fps: 24,
        first: 0,
        end: 24,
    });
    app.preview.begin(false, None, false);
    app.accept_preview(&desk.ctx, still);
    assert_eq!(app.preview.frame().unwrap().texture.id(), texture);
    assert!(app.studio.player.original.is_none() && app.preview.pending());
}

#[test]
fn changing_document_view_or_solo_plate_invalidates_in_flight_stills() {
    let mut desk = Desk::new();
    let app = &mut desk.app;
    app.set_colour_mode(Mode::Overprint);
    app.request_preview();
    for (mode, solo) in [
        (Preview::Adjusted, None),
        (Preview::Dithered, Some(0)),
        (Preview::Dithered, Some(1)),
        (Preview::Dithered, None),
    ] {
        let old = result(app, 8);
        let texture = app.preview.frame().unwrap().texture.id();
        app.workspace.mode = mode;
        app.patterns.solo = solo;
        app.request_preview();
        app.accept_preview(&desk.ctx, old);
        assert_eq!(app.preview.frame().unwrap().texture.id(), texture);
        assert!(app.preview.pending());
    }
    let old = result(app, 16);
    app.document_changed(app.active_algorithm());
    app.accept_preview(&desk.ctx, old);
    assert!(app.preview.frame().is_none() && app.preview.pending());
}

#[test]
fn only_a_newer_result_can_clear_a_preview_failure() {
    let mut desk = Desk::new();
    let app = &mut desk.app;
    app.request_preview();
    let previous = result(app, 8);
    app.request_preview();
    let failed = result(app, 16);
    app.reject_preview(failed.id, "cannot render".into());
    app.accept_preview(&desk.ctx, previous);
    app.accept_preview(&desk.ctx, failed);
    assert_eq!(app.preview.error(), Some("cannot render"));
    assert!(app.preview.frame().is_none() && app.preview.coverage().is_empty());
    assert!(!app.preview.pending());
    app.request_preview();
    app.accept_preview(&desk.ctx, result(app, 32));
    assert!(app.preview.error().is_none());
    assert_eq!(app.preview.coverage()[0].ink, [32; 3]);
}
