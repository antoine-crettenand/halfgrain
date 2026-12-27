use halfgrain::{
    engine::{Quality, RenderContext, RenderRequest, Source, temporal::MotionKind},
    motion::{Ease, Format, Macro, MacroTarget, Property, Timeline, TimingMap},
    params::{Algorithm, Mode, Output, Params, Swatch},
    project::{Project, Variation},
};
use std::{fs, path::Path, sync::Arc};

fn half() -> TimingMap {
    let mut field = TimingMap::default();
    field.phase = 0.;
    field.gradient([0.499, 0.], [0.501, 0.], 1.);
    field
}

fn source(w: usize, h: usize) -> Arc<Source> {
    Arc::new(Source::new(w, h, w, h, &[126, 126, 126, 255].repeat(w * h)))
}

#[test]
fn brush_uses_picture_geometry_and_keeps_the_original_for_undo() {
    let mut field = TimingMap::default();
    field.paint([0.3, 0.5], [0.7, 0.5], 2., 0.1, 0.5, false);
    assert!(field.active());
    for (u, v) in [(0.3, 0.5), (0.5, 0.5), (0.7, 0.5)] {
        assert_eq!(field.sample(u, v), 1.);
    }
    assert_eq!(field.sample(0.5, 0.61), 0.);
    assert_eq!(field.sample(0.24, 0.5), 0.);
    assert!((field.sample(0.2625, 0.5) - field.sample(0.5, 0.575)).abs() < 0.02);
    let original = field.clone();
    field.paint([0.5, 0.5], [0.5, 0.5], 2., 0.05, 0.4, true);
    assert_eq!(field.sample(0.5, 0.5), 0.);
    assert_eq!(original.sample(0.5, 0.5), 1.);
    field.translate([0., 0.25]);
    assert_eq!(field.sample(0.3, 0.75), 1.);
    assert_eq!(field.sample(0.3, 0.5), 0.);
    field.translate([-1., 0.]);
    assert!(field.is_empty());
}

#[test]
fn delay_and_phase_follow_trimmed_clocks_and_both_speed_signs() {
    let mut t = Timeline {
        frames: 18,
        fps: 10,
        start_frame: 3,
        timing: half(),
        ..Default::default()
    };
    t.timing.delay = 4;
    let mut p = Params::default();
    p.temporal.kind = MotionKind::Pulse;
    p.temporal.speed = 1.;
    assert!(!t.composites_looks());
    let clock = t.sample(&p, 5).timing;
    for (weight, expected) in [(0., 0.), (0.25, -0.1), (0.5, -0.2), (1., -0.2)] {
        assert!((clock.phase_for(weight, 1.) - expected).abs() < 1e-10);
    }
    t.timing.delay = -4;
    assert!((t.sample(&p, 16).timing.phase_for(1., -1.) + 0.1).abs() < 1e-10);
    t.timing.phase = 90.;
    t.seamless = true;
    let looped = t.sample(&p, 3);
    assert_eq!(looped, t.sample(&p, 18));
    // Two complete cycles fit 15 frames at the requested speed.
    assert!((looped.timing.phase_for(1., -1.) - (0.25 - 8. / 15.)).abs() < 1e-10);
    assert_eq!(looped.timing.phase_for(1., 0.), 0.25);
}

#[test]
fn creating_the_first_key_keeps_the_continuous_motion_clock() {
    let mut t = Timeline {
        timing: half(),
        ..Default::default()
    };
    t.timing.delay = 12;
    let mut base = Params::default();
    base.temporal.kind = MotionKind::Shimmer;
    let before = t.sample(&base, 20);
    let mut size = Macro::parameter(Property::Size);
    size.record(&base, 20);
    t.macros.push(size);
    assert!(!t.composites_looks());
    assert_eq!(t.sample(&base, 20), before);
    t.macros[0].keys.insert(32, 12.);
    assert!(t.mixes_field_samples());
}

#[test]
fn field_delay_spans_three_variations_and_wraps_only_in_the_play_range() {
    let src = source(64, 48);
    let mut t = Timeline {
        frames: 11,
        start_frame: 2,
        timing: half(),
        ..Default::default()
    };
    t.timing.delay = 6;
    t.transitions.ease = Ease::Hold;
    for (frame, ink) in [
        (0, [0; 3]),
        (2, [255, 0, 0]),
        (5, [0, 255, 0]),
        (8, [0, 0, 255]),
    ] {
        t.transitions.keys.insert(
            frame,
            Variation {
                name: frame.to_string(),
                params: Params {
                    size: 1.,
                    highlights: ink,
                    background: ink,
                    ..Default::default()
                },
            },
        );
    }
    let mut ctx = RenderContext::default();
    let render = |t: &Timeline, ctx: &mut RenderContext, frame| {
        let mix = t.variation_frame(&Params::default(), frame).unwrap();
        ctx.preview_variations(&src, &mix, Quality::Full, 4096)
            .unwrap()
            .px
    };
    let reference = render(&t, &mut ctx, 8);
    let red = u32::from_le_bytes([255, 0, 0, 255]);
    let blue = u32::from_le_bytes([0, 0, 255, 255]);
    assert_eq!((reference[1], reference[63]), (blue, red));
    assert_eq!(render(&t, &mut ctx, 3)[63], red);
    t.timing.gradient([0., 0.], [1., 0.], 1.);
    let sweep = render(&t, &mut ctx, 8);
    let green = u32::from_le_bytes([0, 255, 0, 255]);
    assert!(sweep.contains(&green) && sweep.contains(&red) && sweep.contains(&blue));
    t.timing = half();
    t.seamless = true;
    t.timing.delay = 3;
    let start = render(&t, &mut ctx, 2);
    assert_eq!((start[1], start[63]), (red, blue));
    assert!(start == render(&t, &mut ctx, 11));
    t.timing.delay = -6;
    assert!(start == render(&t, &mut ctx, 2));
    t.timing.enabled = false;
    assert!(render(&t, &mut ctx, 2).iter().all(|&c| c == red));
}

#[test]
fn field_macro_matches_independent_prints_and_round_trips_to_png() {
    let src = source(64, 48);
    let p = Params {
        algorithm: Algorithm::Bayer4,
        size: 1.,
        output: Output::Source,
        ..Default::default()
    };
    let mut t = Timeline {
        frames: 3,
        format: Format::Frames,
        timing: half(),
        ..Default::default()
    };
    let mut control = Macro::new("Exposure".into());
    control.field = 100.;
    control.targets.push(MacroTarget {
        property: Property::Black,
        from: 0.,
        to: 180.,
    });
    t.macros.push(control);
    let print = |black| {
        RenderRequest::production(&src, &Params { black, ..p.clone() }, Output::Source)
            .render()
            .unwrap()
            .px
    };
    let (light, dark) = (print(0.), print(180.));
    assert_ne!(light, dark);
    let pair = t.variation_frame(&p, 0).unwrap();
    let preview = RenderContext::default()
        .preview_variations(&src, &pair, Quality::Full, 4096)
        .unwrap();
    assert_eq!(preview.cover, (64, 48));
    for (i, &pixel) in preview.px.iter().enumerate() {
        match i % 64 {
            0..=29 => assert_eq!(pixel, light[i]),
            34.. => assert_eq!(pixel, dark[i]),
            _ => (),
        }
    }
    let folder = std::env::temp_dir().join(format!("hg-field-png-{}", std::process::id()));
    t.export_until(&src, &p, &folder, |_| {}, || false).unwrap();
    let png = image::open(folder.join("000001.png")).unwrap().into_rgba8();
    fs::remove_dir_all(folder).unwrap();
    assert!(png.pixels().map(|p| u32::from_le_bytes(p.0)).eq(preview.px));
    t.timing.enabled = false;
    assert!(!t.composites_looks());
    assert!(t.variation_frame(&p, 0).is_none());
}

#[test]
fn local_palette_keys_do_not_cut_through_shared_cells_or_invent_inks() {
    let src = source(71, 47);
    let mut t = Timeline {
        frames: 8,
        ..Default::default()
    };
    t.timing.gradient([0., 0.], [1., 0.], 1.);
    t.timing.delay = 7;
    let p = Params {
        mode: Mode::Indexed,
        size: 6.,
        ..Default::default()
    };
    t.palette.ease = Ease::Hold;
    for i in 0..8 {
        t.palette
            .keys
            .insert(i, vec![Swatch::new([i as u8 * 30, 0, 0])]);
    }
    let mut ctx = RenderContext::default();
    let frame = t.variation_frame(&p, 7).unwrap();
    let img = ctx
        .preview_variations(&src, &frame, Quality::Full, 4096)
        .unwrap();
    for (i, &c) in img.px.iter().enumerate() {
        let x = i % 71;
        let y = i / 71;
        assert_eq!(c, img.px[(y / 6) * 6 * 71 + (x / 6) * 6]);
        let [r, g, b, a] = c.to_le_bytes();
        assert_eq!((r % 30, g, b, a), (0, 0, 0, 255));
    }
    assert!(img.px.iter().any(|&p| p != img.px[0]));
}

#[test]
fn projects_store_the_field_once_and_validate_its_data() {
    let mut project =
        Project::open(Path::new("tests/fixtures/v3-embedded.halfgrain"), None).unwrap();
    let t = &mut project.session.timeline;
    let mut track = Macro::parameter(Property::Black);
    track.keys.insert(0, 100.);
    t.macros = vec![track];
    t.timing = half();
    t.timing.delay = 2;
    let sampled = t.sample(&Params::default(), 1);
    assert!(sampled.timing.active());
    assert!(!serde_json::to_string(&sampled).unwrap().contains("timing"));
    let path = std::env::temp_dir().join(format!("hg-field-{}.halfgrain", std::process::id()));
    project.save(&path, false, false).unwrap();
    let loaded = Project::open(&path, None).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(loaded.session.timeline, project.session.timeline);
    assert!(serde_json::from_str::<TimingMap>(r#"{"pixels":[10,42]}"#).is_err());
    project.session.timeline.timing.delay = 361;
    assert!(project.session.timeline.validate().is_err());
}
