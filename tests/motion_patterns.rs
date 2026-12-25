use halfgrain::engine::RenderRequest;
use halfgrain::engine::temporal::{MotionKind, Temporal};
use halfgrain::engine::{Source, unpack};
use halfgrain::motion::{Ease, Property, Repeat, Timeline, Track};
use halfgrain::params::*;

fn grey() -> Source {
    let (w, h) = (96, 64);
    Source::new(w, h, w, h, &[128, 128, 128, 255].repeat(w * h))
}

fn brightness(p: &Params) -> f64 {
    let f = RenderRequest::production(&grey(), p, p.output)
        .render()
        .unwrap();
    f.px.iter()
        .map(|v| {
            let [r, g, b] = unpack(*v);
            (f64::from(r) + f64::from(g) + f64::from(b)) / 3.
        })
        .sum::<f64>()
        / f.px.len() as f64
}

#[test]
fn a_positive_pulse_lightens_everywhere() {
    for mode in [Mode::Tonal, Mode::Rgb, Mode::Indexed, Mode::Cmyk] {
        for algorithm in [
            Algorithm::FloydSteinberg,
            Algorithm::Bayer8,
            Algorithm::Dots45,
            Algorithm::Wave,
        ] {
            let mut p = Params {
                mode,
                algorithm,
                output: Output::Source,
                ..Params::default()
            };
            if mode == Mode::Indexed {
                p.palette = Some(vec![Swatch::new([0; 3]), Swatch::new([255; 3])]);
            }
            let still = brightness(&p);
            p.temporal = Temporal {
                kind: MotionKind::Pulse,
                amount: 60.,
                speed: 1.,
                ..Temporal::default()
            };
            p.time = 0.25;
            let light = brightness(&p);
            p.time = 0.75;
            let dark = brightness(&p);
            println!(
                "{mode:?} {algorithm:?}: dark {dark:.0} < still {still:.0} < light {light:.0}"
            );
            assert!(
                light > still + 10. && dark < still - 10.,
                "{mode:?} {algorithm:?}"
            );
        }
    }
}

#[test]
fn tracks_ease_loop_and_ping_pong() {
    let mut t = Track::new(Property::Angle);
    t.ease = Ease::Linear;
    t.keys.insert(10, 0.);
    t.keys.insert(20, 100.);
    assert_eq!(t.value(0), Some(0.));
    assert_eq!(t.value(15), Some(50.));
    assert_eq!(t.value(30), Some(100.));
    t.repeat = Repeat::Loop;
    assert_eq!(t.value(25), Some(50.));
    t.repeat = Repeat::PingPong;
    assert_eq!(t.value(25), Some(50.));
    assert_eq!(t.value(28), Some(20.));
    assert_eq!(t.value(32), Some(20.));
    t.ease = Ease::Hold;
    t.repeat = Repeat::Once;
    assert_eq!(t.value(19), Some(0.));
    t.ease = Ease::In;
    assert!(t.value(15).unwrap() < 50.);
    t.ease = Ease::Out;
    assert!(t.value(15).unwrap() > 50.);
}

#[test]
fn tracks_drive_effect_sliders_by_id() {
    use halfgrain::engine::effects::{Effect, EffectKind, Field};
    let mut base = Params::default();
    let mut glow = Effect::new(EffectKind::Glow);
    glow.id = 7;
    base.effects = vec![Effect::new(EffectKind::Blur), glow];
    let mut t = Timeline::default();
    let mut track = Track::new(Property::Effect {
        id: 7,
        field: Field::Amount,
    });
    track.ease = Ease::Linear;
    track.keys.insert(0, 0.);
    track.keys.insert(10, 100.);
    t.tracks.push(track);
    base.effects.swap(0, 1);
    assert_eq!(t.sample(&base, 5).effects[0].amount, 50.);
    assert_eq!(t.sample(&base, 5).effects[1].amount, base.effects[1].amount);
}

#[test]
fn palettes_blend_between_keys() {
    use halfgrain::motion::PaletteTrack;
    let red = Swatch::new([220, 30, 40]);
    let blue = Swatch::new([30, 60, 220]);
    let mut track = PaletteTrack {
        ease: Ease::Linear,
        ..Default::default()
    };
    track.keys.insert(0, vec![red.clone(), Swatch::new([0; 3])]);
    track.keys.insert(10, vec![blue.clone()]);
    assert_eq!(track.value(0).unwrap()[0].print, red.print);
    assert_eq!(track.value(10).unwrap()[0].print, blue.print);
    let mid = track.value(5).unwrap();
    assert!(mid[0].print != red.print && mid[0].print != blue.print);
    assert_eq!(track.value(3).unwrap().len(), 2);
    assert_eq!(track.value(7).unwrap().len(), 1);
    track.repeat = Repeat::PingPong;
    assert_eq!(track.value(20).unwrap()[0].print, red.print);

    let base = Params {
        mode: Mode::Indexed,
        ..Params::default()
    };
    let t = Timeline {
        frames: 20,
        palette: track,
        ..Default::default()
    };
    assert!(t.palette_key(&base).is_none());
    assert_eq!(t.sample(&base, 0).palette.unwrap()[0].print, red.print);
    let tonal = Params::default();
    assert!(t.sample(&tonal, 0).palette.is_none());
}

fn palette_loop() -> Timeline {
    let mut t = Timeline {
        frames: 8,
        fps: 8,
        seamless: true,
        animate_seed: true,
        smoothing: 80.,
        format: halfgrain::motion::Format::Frames,
        ..Default::default()
    };
    let black = Swatch::new([0; 3]);
    let white = Swatch::new([255; 3]);
    t.palette.recolour = true;
    t.palette.ease = Ease::Linear;
    t.palette.keys.insert(0, vec![black.clone(), white.clone()]);
    t.palette.keys.insert(4, vec![white.clone(), black.clone()]);
    t.palette.keys.insert(7, vec![black, white]);
    t
}

#[test]
fn recolour_preserves_dot_positions_when_brightness_reverses() {
    let t = palette_loop();
    let src = grey();
    for &algorithm in Algorithm::ALL {
        let mut base = Params {
            algorithm,
            mode: Mode::Indexed,
            output: Output::Source,
            ..Default::default()
        };
        base.shape.mod_weight = 2.;
        let render = |i| {
            RenderRequest::production(&src, &t.sample(&base, i), Output::Source)
                .render()
                .unwrap()
                .px
        };
        let a = render(0);
        let b = render(4);
        assert!(
            a.iter().zip(b).all(|(&x, y)| x ^ y == 0xffffff),
            "{algorithm:?}"
        );
    }
}

#[test]
fn recolour_keeps_first_slots_and_falls_back_for_short_palettes() {
    let mut t = palette_loop();
    t.palette.keys.get_mut(&0).unwrap()[1].off = true;
    t.palette.keys.get_mut(&4).unwrap().truncate(1);
    let inks = t.palette.value(4).unwrap();
    assert_eq!(inks.len(), 2);
    assert_eq!(inks[0].source, [0; 3]);
    assert_eq!(inks[0].print, [255; 3]);
    assert_eq!(inks[1], t.palette.keys[&0][1]);
    t.seamless = false;
    assert_eq!(t.smoothing_amount(Mode::Indexed), 0.);
    t.palette.recolour = false;
    assert_eq!(t.smoothing_amount(Mode::Indexed), 0.8);
    assert_eq!(t.palette.value(4).unwrap().len(), 1);
}

#[test]
fn seamless_samples_wrap_tracks_and_fit_motion_without_changing_settings() {
    let mut t = palette_loop();
    let mut track = Track::new(Property::Angle);
    track.ease = Ease::Linear;
    track.keys.extend([(2, 0.), (6, 80.)]);
    t.tracks.push(track);
    let p = Params {
        mode: Mode::Indexed,
        temporal: Temporal {
            kind: MotionKind::Drift,
            speed: -1.8,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(t.sample(&p, 0).angle, 40.);
    assert_eq!(t.sample(&p, 7).angle, 60.);
    assert_eq!(t.sample(&p, 8), t.sample(&p, 0));
    assert_eq!(t.sample(&p, 4).time, 0.);
    assert_eq!(t.sample(&p, 7).shape.seed, p.shape.seed);
    assert_eq!(t.smoothing_amount(p.mode), 0.);
    assert_eq!(t.sample(&p, 7).palette, t.sample(&p, 1).palette);
    assert_ne!(t.sample(&p, 7).palette, t.sample(&p, 0).palette);
    assert_eq!(
        serde_json::from_slice::<Timeline>(&serde_json::to_vec(&t).unwrap()).unwrap(),
        t
    );
    t.seamless = false;
    assert_eq!(t.sample(&p, 7).palette, t.sample(&p, 0).palette);
    assert_ne!(t.sample(&p, 7).shape.seed, p.shape.seed);
    assert_eq!(t.sample(&p, 7).time, 7. / 8.);
}

#[test]
fn seamless_png_sequence_matches_preview_including_last_frame() {
    check_png_range(palette_loop());
}

#[test]
fn selected_range_matches_preview_and_wraps_to_start() {
    let mut t = palette_loop();
    t.start_frame = 2;
    let p = Params {
        mode: Mode::Indexed,
        ..Default::default()
    };
    assert_eq!(t.sample(&p, t.frames), t.sample(&p, 2));
    check_png_range(t);
}

fn check_png_range(t: halfgrain::motion::Timeline) {
    use halfgrain::engine::{Quality, RenderContext};
    let src = std::sync::Arc::new(grey());
    let p = Params {
        mode: Mode::Indexed,
        algorithm: Algorithm::GridDiffusion,
        output: Output::Source,
        ..Default::default()
    };
    let dir = std::env::temp_dir().join(format!(
        "hg-recolour-{}-{}",
        std::process::id(),
        t.start_frame
    ));
    t.export_until(&src, &p, &dir, |_| {}, || false).unwrap();
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), t.output_frames());
    let mut ctx = RenderContext::default();
    for i in 0..t.output_frames() {
        let preview = ctx
            .render(RenderRequest::preview(
                &src,
                &t.sample(&p, t.start_frame + i),
                Quality::Full,
                1024,
            ))
            .unwrap();
        let image = image::open(dir.join(format!("{:06}.png", i + 1)))
            .unwrap()
            .into_rgba8();
        assert!(
            preview
                .px
                .iter()
                .copied()
                .flat_map(u32::to_le_bytes)
                .eq(image.into_raw()),
            "frame {i}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn starting_frame_must_leave_at_least_one_output_frame() {
    let mut t = Timeline {
        frames: 72,
        ..Default::default()
    };
    for start in [0, 71, 72, 73] {
        t.start_frame = start;
        assert_eq!(t.validate().is_ok(), start < 72);
        assert_eq!(t.output_frames(), 72usize.saturating_sub(start));
    }
}

#[test]
fn trimmed_loop_uses_only_in_range_keys_and_closes_one_tick_after_playback() {
    let p = Params::default();
    let mut t = Timeline {
        frames: 12,
        start_frame: 4,
        seamless: true,
        ..Default::default()
    };
    let mut track = Track::new(Property::Angle);
    track.ease = Ease::Linear;
    track.keys.extend([(1, 90.), (6, 0.), (10, 80.)]);
    t.tracks.push(track);
    let sample = |t: &Timeline, frames: [usize; 5]| frames.map(|f| t.sample(&p, f).angle);
    assert_eq!(sample(&t, [1, 4, 5, 11, 12]), [90., 40., 20., 60., 40.]);
    t.tracks[0].keys.remove(&6);
    assert_eq!(sample(&t, [1, 4, 9, 11, 12]), [90., 80., 80., 80., 80.]);
    t.tracks[0].keys = [(1, 90.), (4, 0.), (8, 80.), (11, 0.)].into();
    assert_eq!(sample(&t, [4, 6, 8, 11, 12]), [0., 40., 80., 20., 0.]);
}

#[test]
fn repeats_keep_the_last_key_and_hold_single_keys() {
    let mut t = Track::new(Property::Angle);
    t.ease = Ease::Linear;
    for repeat in [Repeat::Once, Repeat::Loop, Repeat::PingPong] {
        t.repeat = repeat;
        t.keys.clear();
        assert_eq!(t.value(8), None);
        t.keys.insert(4, 10.);
        assert_eq!(t.value(8), Some(10.));
        t.keys.insert(8, 50.);
        assert_eq!(t.value(8), Some(50.));
        let expected = match repeat {
            Repeat::Once => [50., 50., 50.],
            Repeat::Loop => [20., 10., 10.],
            Repeat::PingPong => [40., 10., 50.],
        };
        assert_eq!([9, 12, 16].map(|f| t.value(f).unwrap()), expected);
    }
}
