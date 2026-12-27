use halfgrain::{
    engine::{
        Quality, RenderContext, RenderRequest, Source,
        effects::{Effect, EffectKind},
    },
    motion::{Format, Repeat, Timeline, TransitionKind},
    params::{Algorithm, Mode, Output, Params, Swatch},
    project::{Project, Variation},
};
use std::{fs, path::Path};

fn solid_transition(step: f64) -> Timeline {
    let mut timeline = Timeline {
        frames: 3,
        format: Format::Frames,
        ..Default::default()
    };
    timeline.transitions.settings.kind = TransitionKind::Scatter;
    for (frame, ink) in [(0, [255, 0, 0]), (2, [0, 0, 255])] {
        let params = Params {
            size: step,
            highlights: ink,
            background: ink,
            ..Default::default()
        };
        timeline.transitions.keys.insert(
            frame,
            Variation {
                name: format!("Ink {frame}"),
                params,
            },
        );
    }
    timeline
}

#[test]
fn matching_pixel_sizes_switch_whole_cells() {
    let (w, h) = (67usize, 43usize);
    let src = std::sync::Arc::new(Source::new(w, h, w, h, &[0, 0, 0, 255].repeat(w * h)));
    let mut context = RenderContext::default();
    for kind in TransitionKind::ALL {
        // Keep the cached reveal order while changing only the print grid.
        for step in [8, 6, 5] {
            let mut timeline = solid_transition(step as f64);
            timeline.transitions.settings.kind = kind;
            let pair = timeline.variation_frame(&Params::default(), 1).unwrap();
            let frame = context
                .preview_variations(&src, &pair, Quality::Full, 4096)
                .unwrap();
            let mut cells = vec![0u8; w.div_ceil(step) * h.div_ceil(step)];
            for (i, &pixel) in frame.px.iter().enumerate() {
                let cell = (i / w / step) * w.div_ceil(step) + i % w / step;
                cells[cell] |= match pixel.to_le_bytes() {
                    [255, 0, 0, 255] => 1,
                    [0, 0, 255, 255] => 2,
                    other => panic!("unexpected ink {other:?}"),
                };
            }
            let split = cells.iter().filter(|&&c| c == 3).count();
            assert_eq!(split, 0, "{kind:?}, step {step}, {} cells", cells.len());
            assert!(cells.contains(&1) && cells.contains(&2));
        }
    }
}

#[test]
fn matching_diffusion_and_halftone_pixels_survive_custom_export_and_texture_fit() {
    let (w, h) = (68, 46);
    let src = std::sync::Arc::new(Source::new(w, h, w, h, &[0, 0, 0, 255].repeat(w * h)));
    let mut timeline = solid_transition(6.);
    timeline.transitions.settings.size = 2;
    let screen = &mut timeline.transitions.keys.get_mut(&2).unwrap().params;
    screen.algorithm = Algorithm::Dots45;
    screen.size = 3.;
    screen.pixel = 6.;

    let mut context = RenderContext::default();
    let mut preview = |output, limit| {
        let pair = timeline
            .variation_frame(
                &Params {
                    output,
                    ..Default::default()
                },
                1,
            )
            .unwrap();
        context
            .preview_variations(&src, &pair, Quality::Full, limit)
            .unwrap()
    };
    let original = preview(Output::Source, 4096);
    let custom = Output::Custom {
        width: 85,
        height: 57,
    };
    let scaled = preview(custom, 4096);
    let fitted = preview(custom, 43);
    let sample = |i, pixels, full| (2 * i + 1) * full / (2 * pixels);
    for (frame, reference) in [(&scaled, &original), (&fitted, &scaled)] {
        for (i, &px) in frame.px.iter().enumerate() {
            let x = sample(i % frame.width, frame.width, reference.width);
            let y = sample(i / frame.width, frame.height, reference.height);
            assert_eq!(px, reference.px[y * reference.width + x], "at {x}, {y}");
        }
    }

    let dir = std::env::temp_dir().join(format!("hg-cell-transition-{}", std::process::id()));
    let base = Params {
        output: custom,
        ..Default::default()
    };
    timeline
        .export_until(&src, &base, &dir, |_| {}, || false)
        .unwrap();
    let png = image::open(dir.join("000002.png")).unwrap().into_rgba8();
    fs::remove_dir_all(dir).unwrap();
    assert!(png.pixels().map(|p| u32::from_le_bytes(p.0)).eq(scaled.px));
}

#[test]
fn changing_to_unrelated_grids_restores_the_original_reveal() {
    let src = std::sync::Arc::new(Source::new(64, 32, 64, 32, &[0, 0, 0, 255].repeat(64 * 32)));
    let mut context = RenderContext::default();
    let mut timeline = solid_transition(6.);
    timeline.transitions.settings.kind = TransitionKind::Sweep;
    for (step, edge) in [(6., 30), (5., 32), (6., 30)] {
        timeline.transitions.keys.get_mut(&2).unwrap().params.size = step;
        let pair = timeline.variation_frame(&Params::default(), 1).unwrap();
        let frame = context
            .preview_variations(&src, &pair, Quality::Full, 4096)
            .unwrap();
        for (x, pixel) in frame.px[..64].iter().enumerate() {
            assert_eq!(pixel.to_le_bytes()[2], if x < edge { 255 } else { 0 });
        }
    }
}

#[test]
fn rendered_transitions_only_use_pixels_from_the_two_finished_prints() {
    let bytes: Vec<_> = (0..64 * 48)
        .flat_map(|i| [(i * 3) as u8, (i / 12) as u8, i as u8, 255])
        .collect();
    let src = std::sync::Arc::new(Source::new(64, 48, 64, 48, &bytes));
    let mut preview = RenderContext::default();
    let mut timeline = Timeline {
        start_frame: 2,
        frames: 7,
        format: Format::Frames,
        ..Default::default()
    };
    timeline.transitions.repeat = Repeat::PingPong;
    let from = Params {
        size: 3.,
        output: Output::Native(2),
        ..Default::default()
    };
    let to = Params {
        mode: Mode::Indexed,
        algorithm: Algorithm::Dots45,
        palette: Some(vec![Swatch::new([14, 33, 75]), Swatch::new([250, 140, 62])]),
        effects: vec![Effect::new(EffectKind::Glow)],
        ..Default::default()
    }
    .sanitised();
    for (frame, name, params) in [(2, "Diffusion", from), (4, "Screen", to)] {
        timeline.transitions.keys.insert(
            frame,
            Variation {
                name: name.into(),
                params,
            },
        );
    }

    let dir = std::env::temp_dir().join(format!("hg-transition-{}", std::process::id()));
    let custom = Output::Custom {
        width: 73,
        height: 55,
    };
    for (output, expected) in [(Output::Auto, Output::Source), (custom, custom)] {
        let base = Params {
            output,
            size: 4.,
            ..Default::default()
        };
        let render = |frame| {
            let p = &timeline.transitions.keys[&frame].params;
            RenderRequest::production(&src, p, expected)
                .render()
                .unwrap()
                .px
        };
        let [first, last] = [2, 4].map(render);
        for kind in TransitionKind::ALL {
            timeline.transitions.settings.kind = kind;
            timeline
                .export_until(&src, &base, &dir, |_| {}, || false)
                .unwrap();
            let read = |n| {
                image::open(dir.join(format!("{n:06}.png")))
                    .unwrap()
                    .into_rgba8()
                    .pixels()
                    .map(|p| u32::from_le_bytes(p.0))
                    .collect::<Vec<_>>()
            };
            let [a, mix, b, reverse, end] = [1, 2, 3, 4, 5].map(read);
            fs::remove_dir_all(&dir).unwrap();
            assert_eq!(a, first, "{kind:?}");
            assert_eq!(b, last, "{kind:?}");
            assert_ne!(mix, a);
            assert_ne!(mix, b);
            assert_eq!(mix.len(), a.len());
            assert!(
                mix.iter()
                    .enumerate()
                    .all(|(i, &px)| px == a[i] || px == b[i])
            );
            let frame = timeline.variation_frame(&base, 3).unwrap();
            let shown = preview
                .preview_variations(&src, &frame, Quality::Full, 4096)
                .unwrap();
            assert_eq!(shown.px, mix);
            assert!(shown.palette.is_none() && shown.masks.is_none());
            assert_eq!(reverse, mix);
            assert_eq!(end, a);
        }
    }
}

#[test]
fn sweep_keeps_the_saved_motion_on_one_side_and_the_other_side_still() {
    use halfgrain::engine::temporal::MotionKind;
    let grey = [128, 128, 128, 255].repeat(64 * 32);
    let src = std::sync::Arc::new(Source::new(64, 32, 64, 32, &grey));
    let mut timeline = Timeline {
        frames: 3,
        fps: 2,
        format: Format::Frames,
        ..Default::default()
    };
    timeline.transitions.settings.kind = TransitionKind::Sweep;
    for (frame, kind) in [(0, MotionKind::Drift), (2, MotionKind::Off)] {
        let mut params = Params {
            algorithm: Algorithm::Bayer4,
            ..Default::default()
        };
        params.temporal.kind = kind;
        params.temporal.speed = 1.;
        timeline.transitions.keys.insert(
            frame,
            Variation {
                name: kind.label().into(),
                params,
            },
        );
    }

    let mut context = RenderContext::default();
    let mut preview = |base: &Params, frame| {
        let pair = timeline.variation_frame(base, frame).unwrap();
        context
            .preview_variations(&src, &pair, Quality::Full, 4096)
            .unwrap()
            .px
    };
    let mut live = Params::default();
    let [start, middle, end] = [0, 1, 2].map(|i| preview(&live, i));
    live.temporal.kind = MotionKind::Pulse;
    assert_eq!(preview(&live, 1), middle);

    // At halfway, the left half is static and the right half still drifts.
    let mut moving = timeline.transitions.keys[&0].params.clone();
    moving.time = 0.5;
    let drift = RenderRequest::production(&src, &moving, Output::Source)
        .render()
        .unwrap();
    let mut moved = false;
    for (i, &pixel) in middle.iter().enumerate() {
        if i % 64 < 32 {
            assert_eq!(pixel, end[i]);
        } else {
            assert_eq!(pixel, drift.px[i]);
            moved |= pixel != start[i];
        }
    }
    assert!(moved);

    let dir = std::env::temp_dir().join(format!("hg-transition-motion-{}", std::process::id()));
    timeline
        .export_until(&src, &live, &dir, |_| {}, || false)
        .unwrap();
    let png = image::open(dir.join("000002.png")).unwrap().into_rgba8();
    fs::remove_dir_all(dir).unwrap();
    assert!(png.pixels().map(|p| u32::from_le_bytes(p.0)).eq(middle));
}

#[test]
fn seamless_variations_use_look_equality_and_hold_the_last_trimmed_key() {
    let a = Variation {
        name: "Original".into(),
        params: Params::default(),
    };
    let mut b = a.clone();
    b.params.hue = 60.;
    let mut closing = a.clone();
    closing.name.push_str(" copy");
    assert_ne!(a, closing);

    let base = Params::default();
    let mut t = Timeline {
        frames: 5,
        seamless: true,
        ..Default::default()
    };
    t.transitions.ease = halfgrain::motion::Ease::Linear;
    t.transitions
        .keys
        .extend([(0, a.clone()), (2, b.clone()), (4, closing)]);
    let single = |t: &Timeline, frame| t.variation_frame(&base, frame).unwrap().single_look();
    assert!(single(&t, 4).is_none());
    assert_eq!(single(&t, 5).unwrap().hue, 0.);
    let src = std::sync::Arc::new(Source::new(64, 64, 64, 64, &[255, 0, 0, 255].repeat(4096)));
    let preview = |t: &Timeline| {
        let frame = t.variation_frame(&base, 4).unwrap();
        RenderContext::default()
            .preview_variations(&src, &frame, Quality::Full, 1024)
            .unwrap()
            .px
    };
    let copied = preview(&t);
    t.transitions.keys.insert(4, a.clone());
    assert_eq!(copied, preview(&t));
    t.transitions.keys.get_mut(&4).unwrap().params.hue = 1.;
    assert_eq!(single(&t, 4).unwrap().hue, 1.);

    t.frames = 8;
    t.start_frame = 4;
    t.transitions.keys.remove(&4);
    for repeat in Repeat::ALL {
        t.transitions.repeat = repeat;
        let mut saved: Timeline = serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap();
        assert!(single(&saved, 1).is_none());
        for frame in 4..12 {
            assert_eq!(single(&saved, frame).unwrap().hue, 60.);
        }
        saved.transitions.keys.insert(6, a.clone());
        assert_eq!(single(&saved, 4).unwrap().hue, 0.);
        saved.transitions.keys.insert(7, b.clone());
        assert!(single(&saved, 4).is_none());
    }
}

#[test]
fn transition_keys_are_independent_of_the_variation_collection() {
    let mut project =
        Project::open(Path::new("tests/fixtures/v3-embedded.halfgrain"), None).unwrap();
    let t = &mut project.session.timeline;
    assert!(t.transitions.keys.is_empty());
    let shot = project.session.variations.remove(0);
    t.transitions.keys.insert(0, shot.clone());
    t.transitions.keys.insert(t.frames - 1, shot);
    t.transitions.settings.kind = TransitionKind::Radial;
    t.transitions.settings.centre = [18., 77.];
    t.transitions.settings.size = 3;
    let path = std::env::temp_dir().join(format!("hg-transition-{}.halfgrain", std::process::id()));
    project.save(&path, false, false).unwrap();
    let reopened = Project::open(&path, None).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(reopened.session.timeline, project.session.timeline);
    assert_eq!(reopened.session.variations, project.session.variations);
}

#[test]
#[ignore = "requires FFmpeg with libx264"]
fn both_looks_use_the_current_video_frame() {
    use halfgrain::motion::Clip;
    let dir = std::env::temp_dir().join(format!("hg-transition-video-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("blink.mp4");
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "nullsrc=s=96x64:r=5:d=1,geq=lum='16+219*mod(N,2)':cb=128:cr=128",
            "-c:v",
            "libx264",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    let mut timeline = Timeline {
        frames: 5,
        fps: 5,
        format: Format::Frames,
        clip: Some(Clip {
            path,
            fps: 5,
            first: 0,
            end: 5,
        }),
        ..Default::default()
    };
    let red = [255, 0, 0];
    let blue = [0, 0, 255];
    for (frame, ink) in [(0, red), (4, blue)] {
        timeline.transitions.keys.insert(
            frame,
            Variation {
                name: format!("Ink {frame}"),
                params: Params {
                    highlights: ink,
                    black: 16.,
                    white: 234.,
                    ..Default::default()
                },
            },
        );
    }
    let poster = Source::new(96, 64, 96, 64, &[128, 128, 128, 255].repeat(96 * 64));
    let out = dir.join("png");
    timeline
        .export_until(&poster, &Params::default(), &out, |_| {}, || false)
        .unwrap();
    for frame in 1..=5 {
        let pixels = image::open(out.join(format!("{frame:06}.png")))
            .unwrap()
            .to_rgb8();
        let colours: std::collections::BTreeSet<_> = pixels.pixels().map(|p| p.0).collect();
        let expected = match frame {
            1 => vec![red],
            3 => vec![red, blue],
            5 => vec![blue],
            _ => vec![[255; 3]],
        };
        assert_eq!(colours, expected.into_iter().collect(), "frame {frame}");
    }
    fs::remove_dir_all(dir).unwrap();
}
