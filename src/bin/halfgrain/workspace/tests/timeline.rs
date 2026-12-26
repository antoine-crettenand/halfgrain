use super::*;

#[test]
#[ignore = "requires FFmpeg and ffprobe"]
fn trim_and_play_video() {
    use std::process::Command;
    let dir = std::env::temp_dir().join(format!("hg-ui-movie-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("alternating.mp4");
    assert!(
        Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "nullsrc=s=96x64:r=10:d=4,geq=lum='16+219*mod(N,2)':cb=128:cr=128",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1.5,adelay=2500:all=1",
                "-c:v",
                "libx264",
                "-c:a",
                "aac"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let mut d = Desk::new();
    let at = |d: &mut Desk, label: &str| {
        d.draw(vec![]);
        let labels = d.draw(vec![]);
        labels
            .iter()
            .find(|t| t.0 == label)
            .unwrap_or_else(|| panic!("missing {label} in {labels:?}"))
            .1
            .center()
    };
    let click = |d: &mut Desk, label: &str| {
        let pos = at(d, label);
        d.press(pos, true);
        d.press(pos, false);
    };
    d.app.worker.open(vec![path]);
    d.wait_for("probing the video", |a| !a.studio.imports.is_empty());
    let start = at(&mut d, "00:00:00.000");
    d.type_into(start, "2.2");
    d.key(Key::Enter);
    let end = at(&mut d, "00:00:04.000");
    d.type_into(end, "00:03.200");
    d.key(Key::Enter);
    click(&mut d, "Import");
    d.wait_for("rendering the imported video frame", |a| {
        a.studio.player.original.is_some() && !a.preview.pending()
    });
    let timeline = d.app.doc().unwrap().book.timeline.clone();
    assert_eq!((timeline.fps, timeline.frames), (10, 10));
    let clip = timeline.clip.as_ref().unwrap();
    assert_eq!((clip.first, clip.end), (22, 32));
    let value = |a: &App| a.studio.player.original.as_ref().unwrap().0.rgb_at(0, 0)[0];
    assert!(value(&d.app) < 10.);
    let texture = d.app.preview.frame().unwrap().texture.id();
    d.key(Key::Space);
    d.wait_for("playing the next light frame", |a| value(a) > 240.);
    assert_ne!(texture, d.app.preview.frame().unwrap().texture.id());
    d.key(Key::Space);
    d.settle();
    assert!(!d.app.studio.player.playing);
    d.key(Key::ArrowLeft);
    d.settle();
    assert!(value(&d.app) < 10.);
    d.key(Key::ArrowRight);
    d.settle();
    assert!(value(&d.app) > 240.);
    d.app.choose_palette(Some(
        [[29, 73, 118], [220, 130, 68]].map(Swatch::new).to_vec(),
    ));
    d.app.refresh();
    d.settle();
    let key = d.app.capture_current().unwrap();
    d.app.compare_variation(key);
    d.wait_for("rendering the variation comparison", |a| {
        a.doc().unwrap().book.reference.is_some()
    });
    assert_eq!(d.app.doc().unwrap().book.compare, Some(key));
    let original = d.app.studio.player.original.as_ref().unwrap().1.id();
    super::colour::open_palette_adjustments(&mut d, "Custom");
    super::colour::rotate_palette_hue(&mut d);
    d.open_controls("Cancel");
    d.settle();
    assert_eq!(d.app.doc().unwrap().book.compare, Some(key));
    assert!(d.app.doc().unwrap().book.reference.is_some());
    assert_eq!(
        d.app.studio.player.original.as_ref().unwrap().1.id(),
        original
    );
    d.key(Key::ArrowLeft);
    d.settle();
    assert!(d.app.doc().unwrap().book.compare.is_none());
    assert!(d.app.doc().unwrap().book.reference.is_none());
    d.key(Key::ArrowRight);
    d.settle();
    click(&mut d, "Trim…");
    d.wait_for("probing the video", |a| !a.studio.imports.is_empty());
    at(&mut d, "00:00:02.200");
    at(&mut d, "00:00:03.200");
    click(&mut d, "Cancel");
    assert_eq!(d.app.doc().unwrap().book.timeline, timeline);
    let movie = dir.join("trimmed.mp4");
    timeline
        .export_until(
            &d.app.doc().unwrap().source,
            &Params::default(),
            &movie,
            |_| {},
            || false,
        )
        .unwrap();
    assert_eq!(halfgrain::motion::video_timing(&movie).unwrap(), (10, 10));
    let mut output = halfgrain::motion::VideoReader::open(&movie, (96, 64), 10, 0, 10).unwrap();
    let mut bytes = vec![];
    for frame in 0..10 {
        output.read(&mut bytes).unwrap();
        assert_eq!(bytes[0] > 127, frame % 2 == 1);
    }
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(movie)
        .args(["-vn", "-f", "s16le", "-ar", "8000", "-ac", "1", "pipe:1"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let peak = |part: &[u8]| {
        part.as_chunks::<2>()
            .0
            .iter()
            .map(|x| i16::from_le_bytes([x[0], x[1]]).unsigned_abs())
            .max()
            .unwrap()
    };
    assert!(peak(&out.stdout[..3000]) < 200);
    assert!(peak(&out.stdout[8000..12000]) > 1000);
    click(&mut d, "Advanced");
    d.draw(vec![]);
    click(&mut d, "Unlink video");
    d.settle();
    assert!(d.app.studio.player.original.is_none());
    let id = d.app.doc().unwrap().id;
    d.app.worker.probe(clip.path.clone(), id);
    d.wait_for("probing the video", |a| !a.studio.imports.is_empty());
    let start = at(&mut d, "00:00:00.000");
    d.type_into(start, "3.7");
    d.key(Key::Enter);
    click(&mut d, "Import");
    d.wait_for("rendering the imported video frame", |a| {
        a.studio.player.original.is_some() && !a.preview.pending()
    });
    assert_eq!(d.app.doc().unwrap().book.timeline.frames, 3);
    assert!(value(&d.app) > 240.);
    d.key(Key::ArrowRight);
    d.settle();
    assert!(value(&d.app) < 10.);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn timeline_toolbar_fits_and_settings_are_one_click_away() {
    use halfgrain::motion::{Ease, Property, Track};
    let mut d = Desk::new();
    d.app.studio.player.open = true;
    let mut track = Track::new(Property::Black);
    track.keys.insert(0, 0.);
    track.keys.insert(71, 128.);
    d.app
        .store
        .editing()
        .unwrap()
        .0
        .book
        .timeline
        .tracks
        .push(track);
    for size in [vec2(760., 480.), vec2(1380., 880.)] {
        d.draw_at(vec![], size);
        let labels = d.draw_at(vec![], size);
        let find = |label: &str| {
            labels
                .iter()
                .find(|(s, _)| s == label)
                .unwrap_or_else(|| panic!("missing {label}: {labels:?}"))
                .1
        };
        let export = find("Export…").center().x;
        let render = find("Render…").center().x;
        assert!(
            (export - render).abs() <= 1.,
            "{size:?}: {export} vs {render}"
        );
        let top = find("Edit live").top();
        let bottom = find("Black point").bottom();
        if size.x > 1000. {
            for name in ["Advanced", "Render…", "Video input…"] {
                assert!(
                    (top - find(name).top()).abs() <= 1.,
                    "{name}: {top} vs {:?}",
                    find(name)
                );
            }
        }
        for name in [
            "Edit live",
            "Capture",
            "Animate",
            "Set key",
            "Remove key",
            "Advanced",
            "Video input…",
            "Render…",
        ] {
            let rect = find(name);
            assert!(
                rect.left() >= 0. && rect.right() <= size.x && rect.bottom() <= size.y,
                "{name} {rect:?}"
            );
        }
        assert!(bottom - top < 130. && bottom > top, "{top} {bottom}");
        assert!(!labels.iter().any(|(s, _)| matches!(
            s.as_str(),
            "Play"
                | "Pause"
                | "✕"
                | "Smoothing"
                | "Vary seed"
                | "Interpolation"
                | "Dot motion"
                | "MP4 film"
        )));
    }
    let click = |d: &mut Desk, label: &str| {
        d.draw(vec![]);
        let labels = d.draw(vec![]);
        let pos = labels
            .iter()
            .find(|(s, _)| s == label)
            .unwrap_or_else(|| panic!("missing {label}: {labels:?}"))
            .1
            .center();
        d.press(pos, true);
        d.press(pos, false);
    };
    let y = d
        .draw(vec![])
        .into_iter()
        .find(|(s, _)| s == "Black point")
        .unwrap()
        .1
        .center()
        .y;
    for (x, frame) in [(1351., 71), (203., 0)] {
        let pos = pos2(x, y);
        d.press(pos, true);
        d.press(pos, false);
        assert_eq!(d.app.studio.player.frame, frame);
    }
    let labels = d.draw(vec![]);
    let total = labels.iter().find(|(s, _)| s == "/ 72").unwrap().1;
    let number = labels
        .iter()
        .find(|(s, r)| {
            s == "1" && r.right() < total.left() && (r.center().y - total.center().y).abs() < 4.
        })
        .unwrap()
        .1;
    d.type_into(number.center(), "39");
    d.key(Key::Enter);
    assert_eq!(d.app.studio.player.frame, 38);
    click(&mut d, "Advanced");
    assert!(!d.draw(vec![]).iter().any(|(s, _)| s == "Drift"));
    let field = |fields: &[(String, Rect)], name: &str| {
        let label = fields.iter().find(|(s, _)| s == name).unwrap().1;
        fields
            .iter()
            .filter(|(_, rect)| {
                rect.left() > label.right() && (rect.center().y - label.center().y).abs() < 4.
            })
            .min_by(|a, b| a.1.left().total_cmp(&b.1.left()))
            .unwrap_or_else(|| panic!("Missing {name} field in {fields:?}"))
            .1
            .center()
    };
    let fields = d.draw(vec![]);
    d.type_into(field(&fields, "Starting frame"), "13");
    d.key(Key::Enter);
    assert_eq!(d.app.studio.player.frame, 12);
    assert_eq!(d.app.doc().unwrap().book.timeline.output_frames(), 60);
    assert!(d.draw(vec![]).iter().any(|(s, _)| s == "2.50 s"));
    click(&mut d, "Vary seed");
    let before = d.draw(vec![]);
    click(&mut d, "Seamless loop");
    assert!(d.app.store.docs()[0].book.timeline.looping());
    let after = d.draw(vec![]);
    for name in ["Vary seed", "Smoothing"] {
        let position = |labels: &[(String, egui::Rect)]| {
            labels.iter().find(|(s, _)| s == name).unwrap().1.center()
        };
        assert_eq!(position(&before), position(&after), "{name}");
    }
    d.type_into(field(&after, "Smoothing"), "37");
    d.key(Key::Enter);
    assert_eq!(d.app.doc().unwrap().book.timeline.smoothing, 37.);
    click(&mut d, "Vary seed");
    click(&mut d, "Seamless loop");
    assert!(!d.app.store.docs()[0].book.timeline.looping());
    assert!(d.app.store.docs()[0].book.timeline.animate_seed);
    assert_eq!(d.app.doc().unwrap().book.timeline.smoothing, 37.);
    d.key(Key::Escape);
    click(&mut d, "Black point");
    click(&mut d, "Linear");
    assert_eq!(
        d.app.store.docs()[0].book.timeline.tracks[0].ease,
        Ease::Linear
    );
    click(&mut d, "Loop");
    assert_eq!(
        d.app.store.docs()[0].book.timeline.tracks[0].repeat,
        halfgrain::motion::Repeat::Loop
    );
    d.key(Key::Escape);
    d.app
        .store
        .editing()
        .unwrap()
        .0
        .book
        .timeline
        .palette
        .keys
        .insert(0, vec![Swatch::new([0; 3])]);
    click(&mut d, "Palette");
    click(&mut d, "Recolour");
    assert!(d.app.store.docs()[0].book.timeline.palette.recolour);
    d.key(Key::Escape);
    click(&mut d, "Render…");
    click(&mut d, "GIF");
    assert_eq!(
        d.app.store.docs()[0].book.timeline.format,
        halfgrain::motion::Format::Gif
    );
}

#[test]
fn timeline_navigation_pauses_and_clamps_without_changing_keys() {
    let mut d = Desk::new();
    d.app.studio.player.open = true;
    let timeline = &mut d.app.store.editing().unwrap().0.book.timeline;
    timeline.frames = 2;
    timeline.fps = 1;
    timeline.palette.keys.insert(0, vec![Swatch::new([45; 3])]);
    let before = timeline.clone();
    d.draw(vec![]);
    d.key(Key::Space);
    assert!(d.app.studio.player.playing);
    for (key, expected) in [
        (Key::ArrowRight, 1),
        (Key::ArrowRight, 1),
        (Key::ArrowLeft, 0),
        (Key::ArrowLeft, 0),
    ] {
        d.key(key);
        assert_eq!(d.app.studio.player.frame, expected);
        assert!(!d.app.studio.player.playing);
    }
    assert_eq!(d.app.store.docs()[0].book.timeline, before);
}

#[test]
fn loop_preview_matches_export_after_seeks_and_start_key_edits() {
    use halfgrain::engine::temporal::MotionKind;
    use halfgrain::motion::{Format, Property, Timeline, Track};
    let mut desk = Desk::new();
    let (doc, editor) = desk.app.store.editing().unwrap();
    let src = Arc::new(Source::new(
        96,
        64,
        96,
        64,
        &[128, 128, 128, 255].repeat(96 * 64),
    ));
    doc.source = src.clone();
    doc.proxy = src.clone();
    editor.params.algorithm = Algorithm::FloydSteinberg;
    editor.params.mode = Mode::Tonal;
    editor.params.output = Output::Source;
    editor.params.temporal.kind = MotionKind::Drift;
    doc.book.timeline = Timeline {
        start_frame: 2,
        frames: 10,
        seamless: true,
        smoothing: 70.,
        format: Format::Frames,
        tracks: vec![Track::new(Property::Black)],
        ..Default::default()
    };
    let dir = std::env::temp_dir().join(format!("hg-loop-preview-{}", std::process::id()));
    let mut first = None;
    for black in [0., 40.] {
        let (doc, editor) = desk.app.store.editing().unwrap();
        let t = &mut doc.book.timeline;
        t.tracks[0].keys.extend([(2, black), (6, 12.)]);
        t.export_until(&src, &editor.params, &dir, |_| {}, || false)
            .unwrap();
        for frame in [6, 7, 9, 2, 3, 6] {
            desk.app.studio.player.seek(frame);
            desk.app.request_preview();
            let shown = desk.requested_image();
            let png = image::open(dir.join(format!("{:06}.png", frame - 1)))
                .unwrap()
                .into_rgba8();
            assert!(
                shown
                    .pixels()
                    .iter()
                    .flat_map(|p| p.to_array())
                    .eq(png.into_raw()),
                "frame {frame}"
            );
            if frame == 6 {
                let original = first.get_or_insert_with(|| shown.clone());
                assert_eq!(original.pixels() == shown.pixels(), black == 0.);
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn adjusted_view_uses_the_live_image_during_variation_playback() {
    let mut desk = Desk::new();
    desk.app.studio.player.seek(0);
    desk.app.store.active.params.invert = true;
    let preview = |desk: &mut Desk, mode| {
        desk.app.workspace.mode = mode;
        desk.app.request_preview();
        desk.requested_image()
    };
    let adjusted = preview(&mut desk, Preview::Adjusted);
    let live = preview(&mut desk, Preview::Dithered);
    let (doc, _) = desk.app.store.editing().unwrap();
    doc.book.timeline.transitions.keys.insert(
        0,
        halfgrain::project::Variation {
            name: "Original".into(),
            params: Params::default(),
        },
    );
    let variation = preview(&mut desk, Preview::Dithered);
    assert!(variation.pixels() != live.pixels());
    assert!(preview(&mut desk, Preview::Adjusted).pixels() == adjusted.pixels());
    assert!(preview(&mut desk, Preview::Dithered).pixels() == variation.pixels());
}

#[test]
fn variation_timeline_and_recovery() {
    let mut desk = Desk::new();
    desk.app.select_pattern(Algorithm::Dots45);
    panels::open_variations(&mut desk);
    panels::click_style(&mut desk, "Capture");
    panels::click_style(&mut desk, "Close");
    assert_eq!(desk.app.store.docs()[0].book.variations.len(), 1);
    desk.app.studio.player.open = true;
    desk.app
        .store
        .editing()
        .unwrap()
        .0
        .book
        .timeline
        .tracks
        .push(halfgrain::motion::Track::new(
            halfgrain::motion::Property::Angle,
        ));
    desk.draw(vec![]);
    click_control(&mut desk, "Set key");
    assert_eq!(
        desk.app.store.docs()[0].book.timeline.tracks[0].keys.len(),
        1
    );
    desk.app.step_history(Step::Back);
    assert!(
        desk.app.store.docs()[0].book.timeline.tracks[0]
            .keys
            .is_empty()
    );
    desk.app.step_history(Step::Back);
    assert!(desk.app.store.docs()[0].book.variations.is_empty());
    desk.app.step_history(Step::Forward);
    desk.app.step_history(Step::Forward);
    assert_eq!(
        desk.app.store.docs()[0].book.timeline.tracks[0].keys.len(),
        1
    );
    assert_eq!(desk.app.store.docs()[0].book.variations.len(), 1);
    let book = &mut desk.app.store.editing().unwrap().0.book;
    book.path = Some("test.halfgrain".into());
    book.saved = Some(Default::default());
    let data: serde_json::Value = serde_json::from_str(&desk.app.recovery_data().unwrap()).unwrap();
    assert_eq!(
        data["test.halfgrain"][0]["draft"]["variations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(data["test.halfgrain"][0]["draft"]["timeline"]["tracks"][0]["keys"]["0"].is_number());
}
#[test]
fn palette_keys_snapshot_automatic_inks_without_freezing_shared_settings() {
    let mut d = Desk::new();
    let path = std::env::current_dir().unwrap().join("assets/sample.jpg");
    d.app.worker.open(vec![path.clone(), path]);
    d.wait_for("opening two pictures", |a| a.store.docs().len() == 2);
    d.app.choose_palette(None);
    d.app.store.active.params.locked.push([15, 20, 45]);
    d.app.store.active.params.colours = 4;
    d.app.studio.player.open = true;
    d.app.workspace.hide_right = true;
    d.app.refresh();
    d.settle();
    let first = d.app.current_palette().unwrap().to_vec();
    let live = d.app.store.active.params.clone();
    d.app.studio.player.seek(0);
    d.app.request_preview();
    d.wait_for("finding the sequence inks", |a| {
        a.current_palette().is_some()
    });
    click_control(&mut d, "Animate");
    click_control(&mut d, "Palette");
    assert!(d.app.doc().unwrap().book.timeline.palette.keys.is_empty());
    d.key(Key::Escape);
    click_control(&mut d, "Edit live");
    d.settle();
    click_control(&mut d, "Animate");
    click_control(&mut d, "Palette");
    assert_eq!(d.app.doc().unwrap().book.timeline.palette.keys[&0], first);
    assert_eq!(d.app.store.active.params, live);
    d.app.step_history(Step::Back);
    assert!(d.app.doc().unwrap().book.timeline.palette.keys.is_empty());
    assert_eq!(d.app.store.active.params, live);
    d.app.step_history(Step::Forward);
    assert_eq!(d.app.doc().unwrap().book.timeline.palette.keys[&0], first);
    d.app.studio.player.frame = 5;
    d.app.store.active.params.colours = 6;
    d.app.refresh();
    d.settle();
    let next = d.app.current_palette().unwrap().to_vec();
    assert_ne!(first, next);
    click_control(&mut d, "Set key");
    assert_eq!(d.app.doc().unwrap().book.timeline.palette.keys[&5], next);
    let other = 1 - d.app.store.current_index();
    d.app.select(other);
    assert!(d.app.store.active.params.palette.is_none());
    assert!(d.app.doc().unwrap().book.timeline.palette.keys.is_empty());
}

#[test]
fn timeline_adds_a_track_from_animate() {
    let mut d = Desk::new();
    let click = |d: &mut Desk, label: &str| {
        d.draw(vec![]);
        let at = d
            .draw(vec![])
            .into_iter()
            .find(|(s, _)| s == label)
            .unwrap_or_else(|| panic!("missing {label}"))
            .1
            .center();
        d.press(at, true);
        d.press(at, false);
    };
    d.app.studio.player.open = true;
    d.app.workspace.hide_right = true;
    click(&mut d, "Animate");
    click(&mut d, "Black point");
    assert_eq!(
        d.app.store.docs()[0].book.timeline.tracks[0].property,
        halfgrain::motion::Property::Black
    );
}

#[test]
fn timeline_drags_move_one_row_or_a_whole_column_atomically() {
    use halfgrain::motion::{Property, Track};
    let mut d = Desk::new();
    d.app.studio.player.open = true;
    let t = &mut d.app.store.editing().unwrap().0.book.timeline;
    t.frames = 11;
    let mut track = Track::new(Property::Black);
    track.keys.extend([(5, 45.), (8, 80.)]);
    t.tracks.push(track);
    let inks = vec![Swatch::new([23, 50, 180])];
    t.palette.keys.insert(5, inks.clone());
    let original = t.clone();
    d.draw(vec![]);
    let labels = d.draw(vec![]);
    let label = |name: &str| {
        labels
            .iter()
            .find(|(s, r)| s == name && r.left() < 200.)
            .unwrap()
            .1
    };
    let numeric = label("Black point").center().y;
    let palette = label("Palette").center().y;
    let ruler = label("/ 11").center().y + 10.;
    let drag = |d: &mut Desk, y, target: f32| {
        let start = pos2(777., y);
        d.press(start, true);
        d.draw(vec![Event::PointerMoved(pos2(730., y))]);
        d.draw(vec![Event::PointerMoved(pos2(target, y))]);
        assert_eq!(d.app.doc().unwrap().book.timeline, original);
        d.press(pos2(target, y), false);
        d.draw(vec![]);
    };
    d.press(pos2(777., ruler - 12.), true);
    d.draw(vec![Event::PointerMoved(pos2(548., ruler - 12.))]);
    d.press(pos2(548., ruler - 12.), false);
    assert_eq!(d.app.studio.player.frame, 3);
    assert_eq!(d.app.doc().unwrap().book.timeline, original);
    d.press(pos2(777., numeric), true);
    d.draw(vec![Event::PointerMoved(pos2(548., numeric))]);
    d.key(Key::Escape);
    d.press(pos2(548., numeric), false);
    assert_eq!(d.app.doc().unwrap().book.timeline, original);
    d.press(pos2(777., ruler), true);
    d.draw(vec![Event::PointerMoved(pos2(548., ruler))]);
    d.key(Key::Escape);
    d.draw(vec![Event::PointerMoved(pos2(432., ruler))]);
    d.press(pos2(432., ruler), false);
    assert_eq!(d.app.doc().unwrap().book.timeline, original);
    assert_eq!(d.app.studio.player.frame, 5);
    drag(&mut d, numeric, 548.);
    assert_eq!(d.app.doc().unwrap().book.timeline.tracks[0].keys[&3], 45.);
    assert_eq!(d.app.doc().unwrap().book.timeline.palette, original.palette);
    assert_eq!(d.app.studio.player.frame, 3);
    d.app.step_history(Step::Back);
    assert_eq!(d.app.doc().unwrap().book.timeline, original);
    drag(&mut d, palette, 1390.);
    assert_eq!(d.app.doc().unwrap().book.timeline.palette.keys[&10], inks);
    assert_eq!(d.app.doc().unwrap().book.timeline.tracks, original.tracks);
    d.app.step_history(Step::Back);
    drag(&mut d, ruler, 1121.);
    assert_eq!(d.app.doc().unwrap().book.timeline, original);
    drag(&mut d, ruler, 548.);
    let moved = d.app.doc().unwrap().book.timeline.clone();
    assert_eq!(moved.palette.keys[&3], inks);
    assert_eq!(moved.tracks[0].keys[&3], 45.);
    d.app.step_history(Step::Back);
    assert_eq!(d.app.doc().unwrap().book.timeline, original);
    d.app.step_history(Step::Forward);
    assert_eq!(d.app.doc().unwrap().book.timeline, moved);
}

#[test]
fn toolbar_timeline_toggle_stays_accessible_when_open() {
    let mut d = Desk::new();
    for size in [vec2(760., 480.), vec2(1380., 880.)] {
        d.draw_at(vec![], size);
        for open in [true, false] {
            let labels = d.draw_at(vec![], size);
            let mut toggles = labels.iter().filter(|(s, _)| s == "Timeline");
            let toggle = toggles.next().unwrap().1;
            assert!(toggle.top() < 40. && toggles.next().is_none());
            assert!(labels.iter().any(|(s, r)| {
                s.starts_with("Preview:") && r.center().y > size.y - 26. && r.right() < size.x
            }));
            let pos = toggle.center();
            for pressed in [true, false] {
                d.draw_at(
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            pressed,
                            button: egui::PointerButton::Primary,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                    size,
                );
            }
            assert_eq!(d.app.studio.player.open, open);
        }
    }
}

#[test]
fn timeline_render_modal_shares_size_and_blocks_background_shortcuts() {
    use halfgrain::motion::Format;
    let mut d = Desk::new();
    d.app.studio.player.open = true;
    d.app.store.active.params.output = Output::Custom {
        width: 321,
        height: 241,
    };
    let t = &mut d.app.store.editing().unwrap().0.book.timeline;
    t.format = Format::Mp4;
    t.fps = 120;
    t.frames = 240;
    t.seamless = true;
    let modal = |d: &mut Desk| {
        d.draw(vec![]);
        d.draw(vec![])
            .into_iter()
            .filter(|(_, r)| {
                (480.0..900.0).contains(&r.center().x) && (200.0..680.0).contains(&r.center().y)
            })
            .collect::<Vec<_>>()
    };
    let click = |d: &mut Desk, name: &str| {
        let labels = modal(d);
        let pos = labels
            .iter()
            .find(|(s, _)| s == name)
            .unwrap_or_else(|| panic!("missing {name}: {labels:?}"))
            .1
            .center();
        d.press(pos, true);
        d.press(pos, false);
    };
    d.draw(vec![]);
    let at = d
        .draw(vec![])
        .iter()
        .find(|(s, _)| s == "Render…")
        .unwrap()
        .1
        .center();
    d.press(at, true);
    d.press(at, false);
    assert!(d.app.commands_blocked());
    let labels = modal(&mut d);
    for name in [
        "Render",
        "MP4",
        "Compatible",
        "Lossless",
        "ProRes",
        "GIF",
        "WebP",
        "PNG",
        "Size",
        "Keep ratio",
        "Seamless loop",
        "240 frames  ·  120 fps  ·  2.00 s",
        "322 × 242 px · Padded",
        "Close",
        "Render…",
    ] {
        assert!(
            labels.iter().any(|(s, _)| s == name),
            "missing {name}: {labels:?}"
        );
    }
    d.key(Key::Space);
    assert!(!d.app.studio.player.playing);
    d.wait_for("checking movie encoders", |a| {
        a.studio.movie_encoders.resolved().is_some()
    });
    if let Some((true, true)) = d.app.studio.movie_encoders.resolved() {
        click(&mut d, "Lossless");
        assert!(d.app.doc().unwrap().book.timeline.lossless_mp4());
        let labels = modal(&mut d);
        assert!(labels.iter().any(|(s, _)| s.contains("QuickTime")));
        assert!(labels.iter().any(|(s, _)| s == "321 × 241 px"));
        click(&mut d, "Compatible");
        assert!(!d.app.doc().unwrap().book.timeline.lossless_mp4());
    }
    click(&mut d, "GIF");
    assert!(
        modal(&mut d)
            .iter()
            .any(|(s, _)| s.contains("Lower the frame rate"))
    );
    click(&mut d, "PNG");
    assert_eq!(d.app.doc().unwrap().book.timeline.format, Format::Frames);
    assert!(modal(&mut d).iter().any(|(s, _)| s == "321 × 241 px"));
    click(&mut d, "Source");
    assert_eq!(d.app.store.active.params.output, Output::Source);
    click(&mut d, "Close");
    assert!(!d.app.commands_blocked());
    assert!(d.app.studio.player.open);
    d.draw(vec![]);
    d.press(at, true);
    d.press(at, false);
    modal(&mut d);
    assert!(d.app.commands_blocked());
    d.key(Key::Escape);
    assert!(!d.app.commands_blocked());
    assert!(!d.app.exporting);
}

#[test]
fn motion_browser_selects_and_inspector_only_adjusts() {
    use halfgrain::engine::temporal::MotionKind;
    let mut d = Desk::new();
    let original = d.app.store.active.params.clone();
    assert!(!d.draw(vec![]).iter().any(|(s, _)| s == "Motion"));
    d.app.studio.player.open = true;
    for section in ["Pattern", "Colour", "Image"] {
        d.open_controls(section);
    }
    assert_eq!(original.temporal.kind, MotionKind::ALL[0]);
    assert!(!d.inspector_shows("Motion"));
    let choose = |d: &mut Desk, name: &str| {
        let at = d
            .draw(vec![])
            .iter()
            .find(|(s, r)| s == name && r.left() < 250.)
            .unwrap()
            .1
            .center();
        d.press(at, true);
        d.press(at, false);
        d.draw(vec![]);
    };
    choose(&mut d, "Motion");
    assert_eq!(d.app.store.active.params, original);
    choose(&mut d, "Drift");
    assert_eq!(d.app.store.active.params.temporal.kind, MotionKind::Drift);
    let labels = d.inspector_labels();
    let right = |name: &str| labels.iter().find(|(s, _)| s == name).unwrap().1;
    assert!(right("Image").bottom() < right("Motion").top());
    assert!(right("Drift").left() > right("Motion").right());
    assert!(right("Motion").bottom() < right("Effects").top());
    assert!(d.inspector_shows("Drift"));
    assert!(!d.inspector_shows("Type"));
    assert!(d.inspector_shows("Speed"));
    assert!(!d.inspector_shows("Scale"));
    let advanced = d
        .inspector_labels()
        .into_iter()
        .find(|(s, r)| s == "Advanced" && r.center().y < right("Effects").top())
        .unwrap()
        .1
        .center();
    d.press(advanced, true);
    d.press(advanced, false);
    assert!(d.inspector_shows("Scale"));
    assert!(d.inspector_shows("Angle"));
    choose(&mut d, "Drift");
    d.key(Key::ArrowRight);
    assert_eq!(d.app.studio.player.frame, 0);
    assert_eq!(d.app.store.active.params.temporal.kind, MotionKind::Ripple);
    assert!(!d.inspector_shows("Angle"));
    assert_eq!(d.app.store.active.params.algorithm, original.algorithm);
    d.app.step_history(Step::Back);
    assert_eq!(d.app.store.active.params.temporal.kind, MotionKind::Drift);
    let motion = d.app.store.active.params.temporal;
    d.app.hide_timeline();
    assert!(!d.draw(vec![]).iter().any(|(s, _)| s == "Motion"));
    assert_eq!(d.app.workspace.tab, Tab::Patterns);
    d.app.studio.player.open = true;
    assert!(d.inspector_shows("Motion"));
    assert!(d.inspector_shows("Speed"));
    assert_eq!(d.app.store.active.params.temporal, motion);
    choose(&mut d, "Motion");
    choose(&mut d, "Off");
    assert!(!d.inspector_shows("Motion"));
    assert!(!d.inspector_shows("Speed"));
    assert_eq!(d.app.store.active.params, original);
}

#[test]
fn motion_split_uses_printed_inks_without_editing_the_palette() {
    use halfgrain::engine::temporal::MotionKind;
    let mut d = Desk::new();
    d.app.studio.player.open = true;
    for section in ["Pattern", "Colour", "Image"] {
        d.open_controls(section);
    }
    let red = [218, 34, 60];
    let blue = [34, 75, 181];
    let mut inks = [[37; 3], [87; 3], blue, [220; 3]].map(Swatch::new);
    inks[0].print = red;
    inks[1].off = true;
    d.app.choose_palette(Some(inks.to_vec()));
    d.app.store.active.params.temporal.kind = MotionKind::Pulse;
    d.app.refresh();
    d.settle();
    d.open_controls("Ink");
    let target = d.inspector_label("Inks");
    let frame = d.frame_at(vec![], vec2(1380., 880.));
    let swatch = |[r, g, b]: [u8; 3]| {
        frame.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Rect(chip)
                if chip.fill == Color32::from_rgb(r, g, b)
                    && chip.rect.left() > target.right()
                    && chip.rect.y_range().contains(target.center().y) =>
            {
                Some(chip.rect.center())
            }
            _ => None,
        })
    };
    assert!(swatch(inks[1].print).is_none());
    let click = |d: &mut Desk, ink| {
        let at = swatch(ink).unwrap();
        d.press(at, true);
        d.press(at, false);
        d.draw(vec![]);
    };
    let selected = |d: &Desk, i| {
        d.app
            .store
            .active
            .params
            .temporal
            .inks
            .selected(Mode::Indexed, i)
    };
    assert!(selected(&d, 0) && !selected(&d, 2));
    click(&mut d, red); // Keep the last active swatch.
    assert!(selected(&d, 0) && !selected(&d, 2));
    click(&mut d, blue);
    assert!(selected(&d, 0) && selected(&d, 2));
    assert!(d.app.selected.is_empty());
    d.app.step_history(Step::Back);
    assert!(selected(&d, 0) && !selected(&d, 2));
    d.app.step_history(Step::Forward);
    click(&mut d, red);
    assert!(!selected(&d, 0) && selected(&d, 2));
    let split = d.app.store.active.params.clone();
    assert_eq!(split.palette.as_deref(), Some(inks.as_slice()));
    d.open_controls("Off");
    assert!(!d.inspector_shows("Remaining"));
    d.open_controls("Ink");
    assert_eq!(d.app.store.active.params, split);
    d.app.set_colour_mode(Mode::Rgb);
    assert!(!d.inspector_shows("Split by"));
    assert!(d.inspector_shows("Speed"));
}

#[test]
fn motion_split_edits_either_group_even_when_both_are_off() {
    use halfgrain::engine::temporal::MotionKind;
    let mut d = Desk::new();
    d.app.studio.player.open = true;
    for section in ["Pattern", "Colour", "Image"] {
        d.open_controls(section);
    }
    d.click_left("Motion");
    d.click_left("Drift");
    d.open_controls("Ink");
    assert!(d.inspector_shows("Speed"));
    let initial = d.app.store.active.params.temporal;
    assert_eq!(initial.other.kind, MotionKind::Off);
    d.click_left("Patterns");
    d.open_controls("Remaining");
    assert_eq!(d.app.workspace.tab, Tab::Motion);
    assert!(!d.inspector_shows("Speed"));
    d.click_left("Roll");
    let (_, strength) = d.row("Strength");
    d.type_into(strength, "78");
    d.key(Key::Enter);
    assert_eq!(d.app.store.active.params.temporal.other.amount, 78.);
    d.click_left("Roll");
    d.key(Key::ArrowRight);
    let split = d.app.store.active.params.temporal;
    assert_eq!(split.settings(false), initial.settings(false));
    assert_eq!(split.other.kind, MotionKind::Drift);
    d.open_controls("Selected");
    d.app.step_history(Step::Back);
    assert_eq!(
        d.app.store.active.params.temporal.other.kind,
        MotionKind::Roll
    );
    d.app.step_history(Step::Forward);
    d.click_left("Off");
    assert!(!d.inspector_shows("Strength"));
    assert_eq!(d.app.store.active.params.temporal.other, split.other);
    d.open_controls("Remaining");
    assert!(d.inspector_shows("Strength"));
    d.click_left("Off");
    assert!(d.inspector_shows("Selected"));
    assert!(d.inspector_shows("Remaining"));
    assert!(!d.inspector_shows("Speed"));
    d.click_left("Ripple");
    d.open_controls("Off");
    assert!(d.inspector_shows("Split by"));
    assert!(!d.inspector_shows("Remaining"));
    d.open_controls("Ink");
    assert_eq!(
        d.app.store.active.params.temporal.other.kind,
        MotionKind::Ripple
    );
    assert!(!d.inspector_shows("Speed"));
    d.open_controls("Selected");
    d.click_left("Drift");
    d.open_controls("Remaining");
    let restored = d.app.store.active.params.temporal;
    assert_eq!(restored.kind, MotionKind::Drift);
    assert_eq!(restored.other.kind, MotionKind::Ripple);
    d.open_controls("Off");
    assert!(!d.inspector_shows("Remaining"));
    assert!(d.inspector_shows("Drift"));
    d.open_controls("Ink");
    assert_eq!(d.app.store.active.params.temporal, restored);
}

fn click_control(desk: &mut Desk, label: &str) {
    let pos = desk
        .draw(vec![])
        .into_iter()
        .find(|(s, _)| s == label)
        .unwrap_or_else(|| panic!("Missing {label}"))
        .1
        .center();
    desk.press(pos, true);
    desk.press(pos, false);
    desk.draw(vec![]);
}

#[test]
fn capture_buttons_and_shortcut_agree_on_single_looks_and_blends() {
    let mut d = Desk::new();
    click_control(&mut d, "Timeline");
    for frame in [0, 24] {
        d.app.studio.player.seek(frame);
        click_control(&mut d, "Capture");
    }
    let book = &mut d.app.store.editing().unwrap().0.book;
    for (frame, entry) in [0, 24].into_iter().zip(&book.variations) {
        book.timeline
            .transitions
            .keys
            .insert(frame, entry.data.clone());
    }
    let shortcut = |d: &mut Desk| {
        for pressed in [true, false] {
            d.draw(vec![Event::Key {
                key: Key::K,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }]);
        }
    };
    d.app.studio.player.seek(12);
    d.app.request_preview();
    d.settle();
    // The stored timestamps differ but neither endpoint has motion.
    click_control(&mut d, "Capture");
    shortcut(&mut d);
    panels::open_variations(&mut d);
    panels::click_style(&mut d, "Capture");
    panels::click_style(&mut d, "Close");
    let book = &mut d.app.store.editing().unwrap().0.book;
    assert_eq!(book.variations.len(), 5);
    for entry in &book.variations[2..] {
        assert_eq!(entry.data.params, book.variations[2].data.params);
    }
    let last = &mut book.timeline.transitions.keys.get_mut(&24).unwrap().params;
    last.invert = !last.invert;
    d.app.request_preview();
    d.settle();
    click_control(&mut d, "Capture");
    shortcut(&mut d);
    panels::open_variations(&mut d);
    panels::click_style(&mut d, "Capture");
    assert_eq!(d.app.doc().unwrap().book.variations.len(), 5);
}

#[test]
fn timeline_capture_keeps_motion_visible_and_preserves_the_playhead() {
    use halfgrain::engine::temporal::MotionKind;
    let mut d = Desk::new();
    click_control(&mut d, "Timeline");
    d.click_left("Motion");
    d.click_left("Drift");
    d.app.studio.player.seek(17);
    d.app.request_preview();
    d.settle();
    let motion = d.app.store.active.params.temporal;
    assert_eq!(motion.kind, MotionKind::Drift);
    click_control(&mut d, "Capture");
    assert!(d.app.timeline_visible());
    assert_eq!(d.app.studio.player.frame, 17);
    assert_eq!(d.app.workspace.tab, Tab::Motion);
    let book = &d.app.doc().unwrap().book;
    assert_eq!(book.variations[0].data.params.temporal, motion);
    assert!(book.variations[0].data.params.time > 0.);
    assert!(d.draw(vec![]).iter().any(|(s, _)| s == "Captured · Drift"));

    d.click_left("Ripple");
    click_control(&mut d, "Capture");
    let book = &d.app.doc().unwrap().book;
    assert_eq!(book.variations.len(), 2);
    assert_eq!(book.variations[0].data.params.temporal, motion);
    assert_eq!(
        book.variations[1].data.params.temporal.kind,
        MotionKind::Ripple
    );
    assert!(!book.timeline.has_variations());
    panels::open_variations(&mut d);
    let labels = d.draw(vec![]);
    for kind in ["Drift", "Ripple"] {
        assert!(
            labels
                .iter()
                .any(|(s, rect)| { s == kind && (375.0..1005.0).contains(&rect.center().x) })
        );
    }
    panels::click_style(&mut d, "Capture");
    panels::click_style(&mut d, "Close");
    assert!(d.app.timeline_visible());
    assert_eq!(d.app.studio.player.frame, 17);
    assert_eq!(d.app.workspace.tab, Tab::Motion);
    assert_eq!(
        d.app.doc().unwrap().book.variations[2]
            .data
            .params
            .temporal
            .kind,
        MotionKind::Ripple
    );
}

#[test]
fn editing_motion_during_a_transition_captures_the_live_look_and_keeps_keys_intact() {
    use halfgrain::engine::temporal::MotionKind;
    let mut d = Desk::new();
    click_control(&mut d, "Timeline");
    d.click_left("Motion");
    d.click_left("Drift");
    click_control(&mut d, "Capture");
    d.click_left("Ripple");
    click_control(&mut d, "Capture");
    let book = &mut d.app.store.editing().unwrap().0.book;
    book.timeline
        .transitions
        .keys
        .insert(0, book.variations[0].data.clone());
    book.timeline
        .transitions
        .keys
        .insert(20, book.variations[1].data.clone());
    let keys = book.timeline.transitions.keys.clone();
    d.app.studio.player.seek(10);
    d.app.request_preview();
    d.settle();
    click_control(&mut d, "Capture");
    assert_eq!(d.app.doc().unwrap().book.variations.len(), 2);
    d.click_left("Roll");
    assert!(!d.app.previewing_variations());
    assert_eq!(d.app.studio.player.frame, 10);
    click_control(&mut d, "Capture");
    assert_eq!(
        d.app.doc().unwrap().book.variations[2]
            .data
            .params
            .temporal
            .kind,
        MotionKind::Roll
    );

    d.app.studio.player.seek(0);
    d.app.request_preview();
    d.settle();
    click_control(&mut d, "Capture");
    let book = &d.app.doc().unwrap().book;
    assert_eq!(
        book.variations[3].data.params.temporal.kind,
        MotionKind::Drift
    );
    assert_eq!(book.timeline.transitions.keys, keys);
    assert!(d.app.previewing_variations());
}

#[test]
fn frame_buttons_surround_play_pause() {
    let mut d = Desk::new();
    d.app.studio.player.open = true;
    d.draw(vec![]);
    let y = d
        .draw(vec![])
        .into_iter()
        .find(|(s, _)| s == "/ 72")
        .unwrap()
        .1
        .center()
        .y;
    let click = |d: &mut Desk, x| {
        let pos = pos2(x, y);
        d.press(pos, true);
        d.press(pos, false);
    };
    click(&mut d, 81.);
    assert_eq!(d.app.studio.player.frame, 1);
    click(&mut d, 33.);
    assert_eq!(d.app.studio.player.frame, 0);
    click(&mut d, 57.);
    assert!(d.app.studio.player.playing);
    click(&mut d, 57.);
    assert!(!d.app.studio.player.playing);
}

#[test]
fn captured_recolour_survives_save_recovery_and_palette_replacement() {
    use halfgrain::project::{Project, Session};
    let mut d = Desk::new();
    let path = std::env::temp_dir().join(format!("hg-recolour-{}.halfgrain", std::process::id()));
    let inks = [0, 255].map(|v| Swatch::new([v; 3]));
    d.app.choose_palette(Some(inks.to_vec()));
    d.app.select_pattern(Algorithm::GridDiffusion);
    let book = &mut d.app.store.editing().unwrap().0.book;
    book.path = Some(path.clone());
    book.timeline.palette.recolour = true;
    book.timeline.palette.keys.insert(0, inks.to_vec());
    book.timeline
        .palette
        .keys
        .insert(4, inks.into_iter().rev().collect());
    d.app.studio.player.open = true;
    d.app.studio.player.seek(4);
    d.app.capture_current().unwrap();
    let captured = d.app.doc().unwrap().book.variations[0].data.params.clone();
    assert_eq!(captured.recolour_reference, Some(vec![[0; 3], [255; 3]]));
    assert_eq!(captured.palette.as_ref().unwrap()[0].print, [255; 3]);
    let recovery: serde_json::Value =
        serde_json::from_str(&d.app.recovery_data().unwrap()).unwrap();
    let draft: Session =
        serde_json::from_value(recovery[path.to_str().unwrap()][0]["draft"].clone()).unwrap();

    d.app.save_project(SaveMode::Current);
    d.wait_for("saving the timeline", |a| {
        a.doc().unwrap().book.saving.is_none()
    });
    let saved = Project::open(&path, None).unwrap_or_else(|e| panic!("{e}: {}", d.app.status));
    std::fs::remove_file(path).unwrap();
    assert_eq!(saved.session.variations[0].params, captured);
    assert_eq!(draft.variations[0].params, captured);
    d.app.apply_look(captured);
    d.app
        .choose_palette(Some([200, 30].map(|v| Swatch::new([v; 3])).to_vec()));
    assert!(d.app.store.active.params.recolour_reference.is_none());
}

#[test]
fn save_includes_loop_toggled_in_the_same_frame() {
    let mut d = Desk::new();
    let path = std::env::temp_dir().join(format!("hg-loop-ui-{}.halfgrain", std::process::id()));
    d.app.store.editing().unwrap().0.book.path = Some(path.clone());
    d.app.studio.player.open = true;
    let pos = loop_checkbox(&mut d);
    d.press(pos, true);
    d.draw(vec![
        Event::PointerButton {
            pos,
            pressed: false,
            button: egui::PointerButton::Primary,
            modifiers: Modifiers::NONE,
        },
        Event::Key {
            key: Key::S,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
    ]);
    assert!(d.app.doc().unwrap().book.timeline.looping());
    d.wait_for("saving the timeline", |a| {
        a.doc().unwrap().book.saving.is_none()
    });
    let cc = eframe::CreationContext::_new_kittest(d.ctx.clone());
    d.app = App::new(&cc, vec![path.clone()]);
    d.settle();
    std::fs::remove_file(path).unwrap();
    assert!(d.app.doc().unwrap().book.timeline.looping());
}

fn loop_checkbox(d: &mut Desk) -> Pos2 {
    let locate = |d: &mut Desk, name: &str| {
        d.draw(vec![]);
        d.draw(vec![])
            .into_iter()
            .find(|(s, _)| s == name)
            .unwrap()
            .1
            .center()
    };
    let advanced = locate(d, "Advanced");
    d.press(advanced, true);
    d.press(advanced, false);
    locate(d, "Seamless loop")
}

#[test]
fn startup_restores_still_timing_without_keys_or_unsaved_changes() {
    use halfgrain::motion::{Format, Mp4Quality, Property, Track};
    let mut d = Desk::new();
    d.app.studio.player.open = true;
    let t = &mut d.app.store.editing().unwrap().0.book.timeline;
    t.frames = 180;
    t.start_frame = 12;
    t.fps = 30;
    t.smoothing = 20.;
    t.animate_seed = true;
    t.format = Format::Gif;
    t.mp4_quality = Mp4Quality::Lossless;
    t.palette.recolour = true;
    t.tracks.push(Track::new(Property::Angle));
    let pos = loop_checkbox(&mut d);
    d.press(pos, true);
    d.press(pos, false);
    let mut expected = d.app.doc().unwrap().book.timeline.clone();
    assert!(expected.looping());
    expected.tracks.clear();
    d.app.step_history(Step::Back);
    assert!(!d.app.timeline_defaults.looping());
    d.app.step_history(Step::Forward);
    let mut storage = crate::tests::Memory::default();
    d.app.save(&mut storage);
    let mut cc = eframe::CreationContext::_new_kittest(d.ctx.clone());
    cc.storage = Some(&storage);
    d.app = App::new(&cc, vec![]);
    d.settle();
    let book = &d.app.doc().unwrap().book;
    assert_eq!(book.timeline, expected);
    assert!(!book.dirty(&d.app.store.active.params));
}
