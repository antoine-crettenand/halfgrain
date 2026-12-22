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
    click(&mut d, "Play");
    wait(&mut d, &|a| value(a) > 240.);
    assert_ne!(texture, d.app.preview.as_ref().unwrap().0.id());
    click(&mut d, "Pause");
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
    d.app.docs[0].book.timeline.tracks.push(track);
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
        let top = find("Timeline").top();
        let bottom = find("Black point").bottom();
        if size.x > 1000. {
            assert!((find("Play").center().y - find("Advanced").center().y).abs() < 4.);
        }
        for name in [
            "Play",
            "Animate",
            "Set key",
            "Remove key",
            "Advanced",
            "Video input…",
            "Render…",
            "✕",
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
            "Smoothing" | "Vary seed" | "Interpolation" | "Dot motion" | "MP4 film"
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
    click(&mut d, "Drift");
    assert_eq!(
        d.app.params.temporal.kind,
        halfgrain::engine::temporal::MotionKind::Drift
    );
    click(&mut d, "Vary seed");
    assert!(d.app.docs[0].book.timeline.animate_seed);
    d.key(Key::Escape);
    click(&mut d, "Black point");
    click(&mut d, "Linear");
    assert_eq!(d.app.docs[0].book.timeline.tracks[0].ease, Ease::Linear);
    click(&mut d, "Loop");
    assert_eq!(
        d.app.docs[0].book.timeline.tracks[0].repeat,
        halfgrain::motion::Repeat::Loop
    );
    d.key(Key::Escape);
    click(&mut d, "Render…");
    click(&mut d, "GIF");
    assert_eq!(
        d.app.docs[0].book.timeline.format,
        halfgrain::motion::Format::Gif
    );
}

#[test]
fn timeline_navigation_pauses_and_clamps_without_changing_keys() {
    let mut d = Desk::new();
    d.app.studio.player.open = true;
    let timeline = &mut d.app.docs[0].book.timeline;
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
    assert_eq!(d.app.docs[0].book.timeline, before);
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
    assert_eq!(desk.app.docs[0].book.shots.len(), 1);
    desk.app.studio.player.open = true;
    desk.app.docs[0]
        .book
        .timeline
        .tracks
        .push(halfgrain::motion::Track::new(
            halfgrain::motion::Property::Angle,
        ));
    desk.draw(vec![]);
    click(&mut desk, "Set key");
    assert_eq!(desk.app.docs[0].book.timeline.tracks[0].keys.len(), 1);
    desk.app.step_history(Step::Back);
    assert!(desk.app.docs[0].book.timeline.tracks[0].keys.is_empty());
    desk.app.step_history(Step::Back);
    assert!(desk.app.docs[0].book.shots.is_empty());
    desk.app.step_history(Step::Forward);
    desk.app.step_history(Step::Forward);
    assert_eq!(desk.app.docs[0].book.timeline.tracks[0].keys.len(), 1);
    assert_eq!(desk.app.docs[0].book.shots.len(), 1);
    let book = &mut desk.app.docs[0].book;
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
    assert_eq!(d.app.params.palette.as_ref().unwrap().len(), 5);
    d.app.lab.open = false;
    d.app.studio.player.open = true;
    d.app.workspace.hide_right = true;
    click(&mut d, "Animate");
    click(&mut d, "Black point");
    assert_eq!(
        d.app.docs[0].book.timeline.tracks[0].property,
        halfgrain::motion::Property::Black
    );
}
