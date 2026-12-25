use super::*;

#[test]
#[ignore = "requires FFmpeg and ffprobe"]
fn trim_and_play_video() {
    use std::process::Command;
    use std::time::{Duration, Instant};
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
    let wait = |d: &mut Desk, done: &dyn Fn(&App) -> bool| {
        let start = Instant::now();
        while !done(&d.app) {
            d.draw(vec![]);
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "{} {:?}",
                d.app.status,
                d.app.preview_error
            );
            std::thread::sleep(Duration::from_millis(4));
        }
    };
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
    wait(&mut d, &|a| !a.studio.imports.is_empty());
    let start = at(&mut d, "00:00:00.000");
    d.type_into(start, "2.2");
    d.key(Key::Enter);
    let end = at(&mut d, "00:00:04.000");
    d.type_into(end, "00:03.200");
    d.key(Key::Enter);
    click(&mut d, "Import");
    wait(&mut d, &|a| {
        a.studio.player.original.is_some() && !a.rendering
    });
    let timeline = d.app.doc().unwrap().book.timeline.clone();
    assert_eq!((timeline.fps, timeline.frames), (10, 10));
    let clip = timeline.clip.as_ref().unwrap();
    assert_eq!((clip.first, clip.end), (22, 32));
    let value = |a: &App| a.studio.player.original.as_ref().unwrap().0.rgb_at(0, 0)[0];
    assert!(value(&d.app) < 10.);
    let texture = d.app.preview.as_ref().unwrap().0.id();
    d.key(Key::Space);
    wait(&mut d, &|a| value(a) > 240.);
    assert_ne!(texture, d.app.preview.as_ref().unwrap().0.id());
    d.key(Key::Space);
    d.settle();
    assert!(!d.app.studio.player.playing);
    d.key(Key::ArrowLeft);
    d.settle();
    assert!(value(&d.app) < 10.);
    d.key(Key::ArrowRight);
    d.settle();
    assert!(value(&d.app) > 240.);
    click(&mut d, "Trim…");
    wait(&mut d, &|a| !a.studio.imports.is_empty());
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
    wait(&mut d, &|a| !a.studio.imports.is_empty());
    let start = at(&mut d, "00:00:00.000");
    d.type_into(start, "3.7");
    d.key(Key::Enter);
    click(&mut d, "Import");
    wait(&mut d, &|a| {
        a.studio.player.original.is_some() && !a.rendering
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
    let fields = d.draw(vec![]);
    let label = fields
        .iter()
        .find(|(s, _)| s == "Starting frame")
        .unwrap()
        .1;
    let field = fields
        .iter()
        .find(|(s, rect)| {
            s == "1"
                && rect.left() > label.right()
                && (rect.center().y - label.center().y).abs() < 4.
        })
        .unwrap()
        .1;
    d.type_into(field.center(), "13");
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
    click(&mut d, "Vary seed");
    click(&mut d, "Seamless loop");
    assert!(!d.app.store.docs()[0].book.timeline.looping());
    assert!(d.app.store.docs()[0].book.timeline.animate_seed);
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
fn snapshot_timeline_and_recovery() {
    let mut desk = Desk::new();
    desk.app.studio.show = true;
    let click = |desk: &mut Desk, text: &str| {
        let pos = desk
            .draw(vec![])
            .into_iter()
            .find(|t| t.0 == text)
            .unwrap()
            .1
            .center();
        desk.press(pos, true);
        desk.press(pos, false);
    };
    desk.draw(vec![]);
    click(&mut desk, "+ Capture");
    assert_eq!(desk.app.store.docs()[0].book.shots.len(), 1);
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
    click(&mut desk, "Set key");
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
    assert!(desk.app.store.docs()[0].book.shots.is_empty());
    desk.app.step_history(Step::Forward);
    desk.app.step_history(Step::Forward);
    assert_eq!(
        desk.app.store.docs()[0].book.timeline.tracks[0].keys.len(),
        1
    );
    assert_eq!(desk.app.store.docs()[0].book.shots.len(), 1);
    let book = &mut desk.app.store.editing().unwrap().0.book;
    book.path = Some("test.halfgrain".into());
    book.saved = Some(Default::default());
    let data: serde_json::Value = serde_json::from_str(&desk.app.recovery_data().unwrap()).unwrap();
    assert_eq!(
        data["test.halfgrain"][0]["draft"]["snapshots"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(data["test.halfgrain"][0]["draft"]["timeline"]["tracks"][0]["keys"]["0"].is_number());
}
#[test]
fn lab_applies_generated_inks_and_timeline_adds_a_track() {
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
    d.app.lab.open = true;
    click(&mut d, "Apply as indexed palette");
    assert_eq!(d.app.store.active.params.palette.as_ref().unwrap().len(), 5);
    d.app.lab.open = false;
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
fn footer_timeline_toggle_stays_accessible_when_open() {
    let mut d = Desk::new();
    for size in [vec2(760., 480.), vec2(1380., 880.)] {
        d.draw_at(vec![], size);
        for open in [true, false] {
            let labels = d.draw_at(vec![], size);
            let footer = |name: &str| {
                labels
                    .iter()
                    .find(|(s, r)| s.starts_with(name) && r.center().y > size.y - 26.)
                    .unwrap_or_else(|| panic!("missing {name} in footer: {labels:?}"))
                    .1
            };
            let toggle = footer("Timeline");
            let quality = footer("Preview:");
            assert!(
                toggle.left() >= 0. && toggle.right() < quality.left() && quality.right() < size.x
            );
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
    if halfgrain::motion::lossless_mp4_available() {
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
    let shown = |d: &mut Desk, label: &str| {
        d.draw(vec![])
            .iter()
            .any(|(s, r)| s == label && r.left() > 1000.)
    };
    assert_eq!(original.temporal.kind, MotionKind::ALL[0]);
    assert!(!shown(&mut d, "Motion"));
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
    let labels = d.draw(vec![]);
    let right = |name: &str| {
        labels
            .iter()
            .find(|(s, r)| s == name && r.left() > 1000.)
            .unwrap()
            .1
    };
    assert!(right("Image").bottom() < right("Motion").top());
    assert!(right("Drift").left() > right("Motion").right());
    assert!(right("Motion").bottom() < right("Effects").top());
    assert!(shown(&mut d, "Drift"));
    assert!(!shown(&mut d, "Type"));
    assert!(shown(&mut d, "Speed"));
    assert!(!shown(&mut d, "Scale"));
    let advanced = d
        .draw(vec![])
        .into_iter()
        .find(|(s, r)| s == "Advanced" && r.left() > 1000. && r.center().y < 500.)
        .unwrap()
        .1
        .center();
    d.press(advanced, true);
    d.press(advanced, false);
    assert!(shown(&mut d, "Scale"));
    assert!(shown(&mut d, "Angle"));
    choose(&mut d, "Drift");
    d.key(Key::ArrowRight);
    assert_eq!(d.app.studio.player.frame, 0);
    assert_eq!(d.app.store.active.params.temporal.kind, MotionKind::Ripple);
    assert!(!shown(&mut d, "Angle"));
    assert_eq!(d.app.store.active.params.algorithm, original.algorithm);
    d.app.step_history(Step::Back);
    assert_eq!(d.app.store.active.params.temporal.kind, MotionKind::Drift);
    let motion = d.app.store.active.params.temporal;
    d.app.hide_timeline();
    assert!(!d.draw(vec![]).iter().any(|(s, _)| s == "Motion"));
    assert_eq!(d.app.workspace.tab, Tab::Patterns);
    d.app.studio.player.open = true;
    assert!(shown(&mut d, "Motion"));
    assert!(shown(&mut d, "Speed"));
    assert_eq!(d.app.store.active.params.temporal, motion);
    choose(&mut d, "Motion");
    choose(&mut d, "Off");
    assert!(!shown(&mut d, "Motion"));
    assert!(!shown(&mut d, "Speed"));
    assert_eq!(d.app.store.active.params, original);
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
    let start = std::time::Instant::now();
    while d.app.doc().unwrap().book.saving.is_some() {
        d.draw(vec![]);
        assert!(start.elapsed().as_secs() < 10);
    }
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
