use halfgrain::engine::RenderRequest;
use halfgrain::engine::temporal::{MotionKind, Temporal};
use halfgrain::engine::{Source, unpack};
use halfgrain::motion::{Ease, Macro, Property, Repeat, Timeline};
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
fn macros_ease_loop_and_ping_pong() {
    let mut t = Macro::parameter(Property::Angle);
    t.ease = Ease::Linear;
    t.keys.insert(10, 0.);
    t.keys.insert(20, 100.);
    assert_eq!(t.sample(0), 0.);
    assert_eq!(t.sample(15), 50.);
    assert_eq!(t.sample(30), 100.);
    t.repeat = Repeat::Loop;
    assert_eq!(t.sample(25), 50.);
    t.repeat = Repeat::PingPong;
    assert_eq!(t.sample(25), 50.);
    assert_eq!(t.sample(28), 20.);
    assert_eq!(t.sample(32), 20.);
    t.ease = Ease::Hold;
    t.repeat = Repeat::Once;
    assert_eq!(t.sample(19), 0.);
    t.ease = Ease::In;
    assert!(t.sample(15) < 50.);
    t.ease = Ease::Out;
    assert!(t.sample(15) > 50.);
}

#[test]
fn macros_drive_effect_sliders_by_id() {
    use halfgrain::engine::effects::{Effect, EffectKind, Field};
    let mut base = Params::default();
    let mut glow = Effect::new(EffectKind::Glow);
    glow.id = 7;
    base.effects = vec![Effect::new(EffectKind::Crt), glow];
    let mut t = Timeline::default();
    let mut track = Macro::parameter(Property::effect(&glow, Field::Amount));
    track.ease = Ease::Linear;
    track.keys.insert(0, 0.);
    track.keys.insert(10, 100.);
    t.macros.push(track);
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

fn split_diffusion(kind: SplitKind, algorithm: Algorithm, second: bool) -> Params {
    let mut p = Params {
        mode: Mode::Indexed,
        output: Output::Source,
        ..Default::default()
    };
    // Route the entire grey test frame through the requested diffusion pass.
    p.split.enabled = true;
    p.split.kind = kind;
    p.split.softness = 0.;
    p.split.point = if second { 50. } else { 75. };
    p.split.sensitivity = if second { 100. } else { 0. };
    let mut pass = Params {
        algorithm: Algorithm::Bayer4,
        ..Default::default()
    };
    p.set_pattern_for(0, !second, &pass);
    pass.algorithm = algorithm;
    if algorithm != Algorithm::GridDiffusion {
        pass.shape.mod_weight = 1.;
    }
    p.set_pattern_for(0, second, &pass);
    p
}

#[test]
fn recolour_preserves_overlapping_dots_on_either_side_of_a_split() {
    let t = palette_loop();
    let src = grey();
    for kind in [SplitKind::Tone, SplitKind::Detail] {
        for algorithm in [
            Algorithm::GridDiffusion,
            Algorithm::Horizontal,
            Algorithm::Vertical,
        ] {
            for second in [false, true] {
                let p = split_diffusion(kind, algorithm, second);
                let [a, b] = [0, 4].map(|i| {
                    RenderRequest::production(&src, &t.sample(&p, i), Output::Source)
                        .render()
                        .unwrap()
                        .px
                });
                assert!(
                    a.iter().zip(b).all(|(&x, y)| x ^ y == 0xffffff),
                    "{kind:?} {algorithm:?} second={second}"
                );
            }
        }
    }
}

#[test]
fn a_new_palette_track_supersedes_a_captured_reference() {
    let mut t = palette_loop();
    let p = split_diffusion(SplitKind::Tone, Algorithm::GridDiffusion, true);
    let captured = t.sample(&p, 4);
    assert_eq!(captured.recolour_reference, Some(vec![[0; 3], [255; 3]]));
    t.palette.recolour = false;
    assert!(t.sample(&captured, 4).recolour_reference.is_none());
    t.palette.keys.clear();
    assert_eq!(
        t.sample(&captured, 4).recolour_reference,
        captured.recolour_reference
    );
}

#[test]
fn merged_palette_keys_keep_source_matching_and_print_the_owner() {
    use halfgrain::engine::Quality;
    use halfgrain::motion::Format;
    use std::{fs, sync::Arc};

    let red = [255, 0, 0];
    let mut separate = [[0; 3], red, [255; 3]].map(Swatch::new).to_vec();
    separate[1].print = [0, 0, 255];
    let mut merged = separate.clone();
    merged[1].merged = Some(0);
    merged[1].print = [0; 3];
    let src = Arc::new(Source::new(8, 8, 8, 8, &[255, 0, 0, 255].repeat(64)));
    let mut base = Params {
        mode: Mode::Indexed,
        algorithm: Algorithm::Bayer4,
        locked: vec![red],
        output: Output::Source,
        ..Default::default()
    };
    base.split.enabled = true;
    base.split.kind = SplitKind::Detail;
    base.split.sensitivity = 0.;
    base.set_pattern_for(
        0,
        true,
        &Params {
            algorithm: Algorithm::Ascii,
            ..Default::default()
        },
    );
    let dir = std::env::temp_dir().join(format!("hg-merged-{}", std::process::id()));
    for reverse in [false, true] {
        for recolour in [false, true] {
            let mut t = Timeline {
                frames: 5,
                format: Format::Frames,
                ..Default::default()
            };
            t.palette.ease = Ease::Linear;
            t.palette.recolour = recolour;
            let key = if reverse { 4 } else { 0 };
            t.palette.keys.insert(key, merged.clone());
            t.palette.keys.insert(4 - key, separate.clone());
            t.export_until(&src, &base, &dir, |_| {}, || false).unwrap();
            for frame in 0..5 {
                let p = t.sample(&base, frame);
                let inks = t.palette.value(frame).unwrap();
                assert_eq!(p.palette.as_ref().unwrap(), &inks);
                assert_eq!(inks[1].source, red);
                assert_eq!(p.locked, [red]);
                let owner = if recolour {
                    !reverse
                } else {
                    (frame < 2) != reverse
                };
                assert_eq!(inks[1].merged, owner.then_some(0));
                if owner {
                    assert_eq!(inks[1].print, inks[0].print);
                    let mut binary = p.clone();
                    binary.split.sensitivity = 100.;
                    let glyphs = RenderRequest::production(&src, &binary, Output::Source)
                        .render()
                        .unwrap();
                    assert!(
                        glyphs
                            .px
                            .iter()
                            .all(|&v| [[0; 3], [255; 3]].contains(&unpack(v)))
                    );
                } else if frame == 4 - key {
                    assert_eq!(inks[1].print, [0, 0, 255]);
                }
                let expected = inks[1].print;
                let preview = RenderRequest::preview(&src, &p, Quality::Full, 1024)
                    .render()
                    .unwrap();
                assert!(preview.px.iter().all(|&px| unpack(px) == expected));
                let png = image::open(dir.join(format!("{:06}.png", frame + 1)))
                    .unwrap()
                    .into_rgb8();
                assert!(png.pixels().all(|px| px.0 == expected));
            }
            fs::remove_dir_all(&dir).unwrap();
        }
    }

    merged[0].off = true;
    let mut track = halfgrain::motion::PaletteTrack::default();
    track.keys.insert(0, merged);
    track.keys.insert(4, vec![Swatch::new([89; 3])]);
    for recolour in [false, true] {
        track.recolour = recolour;
        let inks = track.value(1).unwrap();
        assert!(inks[1].off);
        assert_eq!(inks[1].print, inks[0].print);
        assert_eq!(track.value(4).unwrap().len(), if recolour { 3 } else { 1 });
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
    let mut track = Macro::parameter(Property::Angle);
    track.ease = Ease::Linear;
    track.keys.extend([(2, 0.), (6, 80.)]);
    t.macros.push(track);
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
    let t = palette_loop();
    check_png_range(&t, &grid_diffusion());
    let mut ink_split = grid_diffusion();
    ink_split.temporal.kind = MotionKind::Shimmer;
    ink_split.temporal.inks.toggle(Mode::Indexed, 1);
    ink_split.temporal.other.kind = MotionKind::Drift;
    ink_split.temporal.other.speed = -2.;
    check_png_range(&t, &ink_split);
    for kind in [SplitKind::Tone, SplitKind::Detail] {
        check_png_range(&t, &split_diffusion(kind, Algorithm::GridDiffusion, true));
    }
}

#[test]
fn palette_loops_follow_current_printed_inks_in_preview_and_export() {
    use halfgrain::engine::{Quality, RenderContext};
    use halfgrain::motion::Format;
    use std::sync::Arc;

    let ramp = (0..=255)
        .flat_map(|v| [v, v, v, 255])
        .collect::<Vec<_>>()
        .repeat(8);
    let src = Arc::new(Source::new(256, 8, 256, 8, &ramp));
    let render = |p: &Params| {
        RenderRequest::production(&src, p, Output::Source)
            .render()
            .unwrap()
            .px
    };
    let still = Params {
        mode: Mode::Indexed,
        algorithm: Algorithm::FloydSteinberg,
        output: Output::Source,
        ..Default::default()
    };
    let mut moving = still.clone();
    moving.temporal.kind = MotionKind::Shimmer;
    moving.temporal.amount = 100.;
    moving.temporal.speed = 1.;

    // The selected white slot disappears in Recalculate. In Recolour it
    // remains white but another slot prints the same colour at the turn.
    let first = [0, 128, 255].map(|v| Swatch::new([v; 3])).to_vec();
    let short = [255, 0].map(|v| Swatch::new([v; 3])).to_vec();
    let dir = std::env::temp_dir().join(format!("hg-motion-inks-{}", std::process::id()));
    for recolour in [false, true] {
        for (seamless, selected_moves) in [(true, false), (false, true)] {
            let mut t = Timeline {
                frames: 8,
                fps: 8,
                seamless,
                format: Format::Frames,
                ..Default::default()
            };
            t.palette.recolour = recolour;
            t.palette.ease = Ease::Linear;
            t.palette.repeat = Repeat::PingPong;
            t.palette
                .keys
                .extend([(0, first.clone()), (4, short.clone())]);
            let mut split = still.clone();
            split.temporal.inks.toggle(Mode::Indexed, 2);
            split
                .temporal
                .set_settings(!selected_moves, moving.temporal.settings(false));
            t.export_until(&src, &split, &dir, |_| {}, || false)
                .unwrap();
            let mut context = RenderContext::default();
            for frame in 0..=t.frames {
                let p = t.sample(&split, frame);
                let shown = context
                    .render(RenderRequest::preview(&src, &p, Quality::Full, 1024))
                    .unwrap();
                let fixed = render(&t.sample(&still, frame));
                let animated = render(&t.sample(&moving, frame));
                let target = p.palette.as_ref().unwrap().get(2).map(|ink| ink.print);
                let mut has_selected = false;
                for (i, &dot) in fixed.iter().enumerate() {
                    let selected = Some(unpack(dot)) == target;
                    has_selected |= selected;
                    let expected = if selected == selected_moves {
                        animated[i]
                    } else {
                        fixed[i]
                    };
                    assert_eq!(
                        shown.px[i], expected,
                        "recolour={recolour} selected_moves={selected_moves} frame {frame} dot {i}"
                    );
                }
                if frame == 4 {
                    assert_eq!(has_selected, recolour);
                }
                // The first frame after the loop must match the first exported PNG.
                let file = dir.join(format!("{:06}.png", frame % t.frames + 1));
                let png = image::open(file).unwrap().into_rgba8();
                assert!(
                    shown
                        .px
                        .into_iter()
                        .flat_map(u32::to_le_bytes)
                        .eq(png.into_raw()),
                    "frame {frame}"
                );
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}

#[test]
fn loop_smoothing_uses_the_trimmed_still_for_every_frame() {
    use halfgrain::engine::Memory;
    let src = grey();
    let base = Params {
        algorithm: Algorithm::FloydSteinberg,
        mode: Mode::Tonal,
        output: Output::Source,
        temporal: Temporal {
            kind: MotionKind::Shimmer,
            amount: 20.,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut t = Timeline {
        frames: 14,
        start_frame: 2,
        seamless: true,
        smoothing: 65.,
        format: halfgrain::motion::Format::Frames,
        ..Default::default()
    };
    let mut black = Macro::parameter(Property::Black);
    black.keys.extend([(0, 100.), (2, 22.), (8, 24.)]);
    t.macros.push(black);
    let mut still = t.sample(&base, t.start_frame);
    still.temporal.kind = MotionKind::Off;
    let dir = std::env::temp_dir().join(format!("hg-smooth-loop-{}", std::process::id()));
    t.export_until(&src, &base, &dir, |_| {}, || false).unwrap();
    let mut changed = false;
    for (i, frame) in (t.start_frame..t.frames).enumerate() {
        let p = t.sample(&base, frame);
        // Independently prime a fresh renderer from the still, never from frame i - 1.
        let mut memory = Memory::default();
        let mut render = |p: &Params| {
            RenderRequest::production(&src, p, p.output)
                .temporal(0.65, &mut memory)
                .render()
                .unwrap()
                .px
        };
        render(&still);
        let expected = render(&p);
        let plain = RenderRequest::production(&src, &p, p.output)
            .render()
            .unwrap();
        changed |= expected != plain.px;
        let png = image::open(dir.join(format!("{:06}.png", i + 1)))
            .unwrap()
            .into_rgba8();
        assert!(
            expected
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .eq(png.into_raw()),
            "frame {frame}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
    assert!(changed);
}

#[test]
fn crawl_and_shimmer_move_on_every_frame_across_the_loop_seam() {
    let src = grey();
    let t = Timeline {
        frames: 24,
        fps: 24,
        seamless: true,
        format: halfgrain::motion::Format::Frames,
        ..Default::default()
    };
    for kind in [MotionKind::Crawl, MotionKind::Shimmer] {
        let p = Params {
            algorithm: Algorithm::Stochastic,
            output: Output::Source,
            temporal: Temporal {
                kind,
                speed: 1.,
                ..Default::default()
            },
            ..Default::default()
        };
        let render = |i| {
            RenderRequest::production(&src, &t.sample(&p, i), p.output)
                .render()
                .unwrap()
                .px
        };
        let first = render(0);
        let mut previous = first.clone();
        for i in 1..=t.frames {
            let current = render(i);
            assert!(current != previous, "{kind:?} held still at frame {i}");
            previous = current;
        }
        assert!(previous == first, "{kind:?} failed to wrap");
        check_png_range(&t, &p);
    }
}

fn check_varied_seed(base: &Params, advanced: &Params) {
    let src = grey();
    let render = |p: &Params| {
        RenderRequest::production(&src, p, Output::Source)
            .render()
            .unwrap()
            .px
    };
    let first = render(base);
    let next = render(advanced);
    assert!(
        first != next,
        "Changing the seed must change the test picture"
    );
    let mut t = Timeline::default();
    assert!(render(&t.sample(base, 1)) == first);
    t.animate_seed = true;
    assert!(render(&t.sample(base, 1)) == next);
    assert!(render(&t.sample(base, 0)) == first);
    assert!(render(&t.sample(base, 1)) == next);
    t.seamless = true;
    assert!(render(&t.sample(base, 1)) == first);
    t.start_frame = 2;
    assert!(render(&t.sample(base, 1)) == first);
}

#[test]
fn vary_seed_advances_the_glyph_seed_from_its_selected_value() {
    for algorithm in [
        Algorithm::MatrixRain,
        Algorithm::Typewriter,
        Algorithm::Truchet,
        Algorithm::Maze,
    ] {
        let mut p = Params {
            algorithm,
            ..Default::default()
        };
        p.shape.glyph_seed = 9999.;
        let mut next = p.clone();
        next.shape.glyph_seed = 1.;
        check_varied_seed(&p, &next);
    }
}

#[test]
fn vary_seed_reaches_default_and_saved_secondary_patterns() {
    for kind in [SplitKind::Tone, SplitKind::Detail] {
        let mut p = Params::default();
        p.split.enabled = true;
        p.split.kind = kind;
        p.split.softness = 0.;
        p.split.sensitivity = 100.;
        let mut second = p.pattern_for(0, true);
        for (seed, advanced) in [(None, 1.), (Some(999.), 0.)] {
            if let Some(seed) = seed {
                second.shape.seed = seed;
                p.set_pattern_for(0, true, &second);
            }
            let mut next = p.clone();
            second.shape.seed = advanced;
            next.set_pattern_for(0, true, &second);
            check_varied_seed(&p, &next);
        }
    }
}

#[test]
fn vary_seed_advances_all_overprint_plates_independently() {
    let mut p = Params {
        mode: Mode::Overprint,
        algorithm: Algorithm::Stipple,
        ..Default::default()
    };
    let mut second = Params {
        algorithm: Algorithm::MatrixRain,
        ..Default::default()
    };
    second.shape.glyph_seed = 28.;
    p.set_pattern_for(1, false, &second);
    let mut next = p.clone();
    next.shape.seed = 1.;
    second.shape.glyph_seed = 29.;
    next.set_pattern_for(1, false, &second);
    check_varied_seed(&p, &next);
    p.add_ink();
    p.add_ink();
    let mut fourth = p.pattern_for(3, false);
    fourth.shape.seed = 998.;
    p.set_pattern_for(3, false, &fourth);
    let t = Timeline {
        frames: 4,
        start_frame: 1,
        animate_seed: true,
        format: halfgrain::motion::Format::Frames,
        ..Default::default()
    };
    let last = t.sample(&p, 3);
    assert_eq!(last.shape.seed, 3.);
    assert_eq!(last.pattern_for(1, false).shape.glyph_seed, 31.);
    assert_eq!(last.pattern_for(2, false).shape.seed, 3.);
    assert_eq!(last.pattern_for(3, false).shape.seed, 1.);
    assert_eq!(last.grain_seed, p.grain_seed);
    check_png_range(&t, &p);
}

#[test]
fn vary_seed_includes_gaussian_noise_in_image_adjustments() {
    let p = Params {
        gaussian: 25.,
        grain_seed: 9999,
        ..Default::default()
    };
    let next = Params {
        grain_seed: 0,
        ..p.clone()
    };
    check_varied_seed(&p, &next);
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
    check_png_range(&t, &grid_diffusion());
}

fn grid_diffusion() -> Params {
    Params {
        mode: Mode::Indexed,
        algorithm: Algorithm::GridDiffusion,
        output: Output::Source,
        ..Default::default()
    }
}

fn check_png_range(t: &Timeline, p: &Params) {
    use halfgrain::engine::{Quality, RenderContext};
    let src = std::sync::Arc::new(grey());
    let dir = std::env::temp_dir().join(format!(
        "hg-motion-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    t.export_until(&src, p, &dir, |_| {}, || false).unwrap();
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), t.output_frames());
    let mut ctx = RenderContext::default();
    for i in 0..t.output_frames() {
        let preview = ctx
            .render(RenderRequest::preview(
                &src,
                &t.sample(p, t.start_frame + i),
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
fn trimmed_seamless_macros_and_palette_hold_the_last_prior_key() {
    let mut t = Timeline {
        frames: 8,
        start_frame: 4,
        seamless: true,
        smoothing: 50.,
        ..Default::default()
    };
    let p = Params {
        mode: Mode::Indexed,
        ..Default::default()
    };
    let src = grey();
    let mut track = Macro::parameter(Property::Hue);
    track.ease = Ease::Linear;
    t.macros.push(track);
    assert_eq!(t.sample(&p, 4).palette, None);
    t.macros[0].keys.extend([(0, 0.), (3, 30.)]);
    t.palette.ease = Ease::Linear;
    let inks = |v| vec![Swatch::new([v; 3]), Swatch::new([255; 3])];
    t.palette.keys.extend([(0, inks(0)), (3, inks(30))]);
    let reference = t.smoothing_reference(&src, &p, None, None).unwrap();
    assert_eq!(reference.hue, 30.);
    for repeat in Repeat::ALL {
        t.macros[0].repeat = repeat;
        t.palette.repeat = repeat;
        let mut saved: Timeline = serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap();
        assert_eq!(saved.sample(&p, 1).hue, 10.);
        assert_eq!(
            saved.smoothing_reference(&src, &p, None, None).unwrap(),
            reference
        );
        for frame in 4..12 {
            let held = saved.sample(&p, frame);
            assert_eq!(held.hue, 30.);
            assert_eq!(held.palette, Some(inks(30)));
        }
        saved.palette.keys.insert(6, inks(60));
        assert_eq!(saved.sample(&p, 4).palette, Some(inks(60)));
        saved.palette.keys.insert(7, inks(90));
        assert_eq!(saved.sample(&p, 4).palette, saved.sample(&p, 8).palette);
        saved.seamless = false;
        assert_eq!(saved.sample(&p, 4).hue, saved.macros[0].sample(4));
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
    let mut track = Macro::parameter(Property::Angle);
    track.ease = Ease::Linear;
    track.keys.extend([(1, 90.), (6, 0.), (10, 80.)]);
    t.macros.push(track);
    let sample = |t: &Timeline, frames: [usize; 5]| frames.map(|f| t.sample(&p, f).angle);
    assert_eq!(sample(&t, [1, 4, 5, 11, 12]), [90., 40., 20., 60., 40.]);
    t.macros[0].keys.remove(&6);
    assert_eq!(sample(&t, [1, 4, 9, 11, 12]), [90., 80., 80., 80., 80.]);
    t.macros[0].keys = [(1, 90.), (4, 0.), (8, 80.), (11, 0.)].into();
    assert_eq!(sample(&t, [4, 6, 8, 11, 12]), [0., 40., 80., 20., 0.]);
}

#[test]
fn repeats_keep_the_last_key_and_hold_single_keys() {
    let mut t = Macro::parameter(Property::Angle);
    t.ease = Ease::Linear;
    for repeat in [Repeat::Once, Repeat::Loop, Repeat::PingPong] {
        t.repeat = repeat;
        t.keys.clear();
        assert_eq!(t.sample(8), t.value);
        t.keys.insert(4, 10.);
        assert_eq!(t.sample(8), 10.);
        t.keys.insert(8, 50.);
        assert_eq!(t.sample(8), 50.);
        let expected = match repeat {
            Repeat::Once => [50., 50., 50.],
            Repeat::Loop => [20., 10., 10.],
            Repeat::PingPong => [40., 10., 50.],
        };
        assert_eq!([9, 12, 16].map(|f| t.sample(f)), expected);
    }
}

#[test]
fn text_bleed_has_no_effect_even_at_indexed_palette_thresholds() {
    let pixels: Vec<_> = (0..=255)
        .flat_map(|v| [v, v, v, 255])
        .collect::<Vec<_>>()
        .repeat(32);
    let source = Source::new(256, 32, 256, 32, &pixels);
    for (mode, _) in Mode::ALL {
        let render = |bleed| {
            let p = Params {
                algorithm: Algorithm::Text,
                mode,
                size: 3.,
                bleed,
                palette: Some(vec![Swatch::new([0; 3]), Swatch::new([255; 3])]),
                ..Default::default()
            };
            RenderRequest::production(&source, &p, Output::Source)
                .render()
                .unwrap()
                .px
        };
        let printed = render(0.);
        assert!(printed.iter().any(|pixel| *pixel != printed[0]), "{mode:?}");
        assert!(printed == render(100.), "{mode:?}");
    }
}

#[test]
fn playback_matches_export_with_automatic_inks_and_persistent_effects() {
    use halfgrain::engine::effects::{Effect, EffectKind};
    use halfgrain::engine::{Memory, Quality, RenderContext};
    let (w, h) = (96, 64);
    let pixels: Vec<_> = (0..w * h)
        .flat_map(|i| [(i % w * 2) as u8, (i / w * 3) as u8, 90, 255])
        .collect();
    let src = std::sync::Arc::new(Source::new(w, h, w, h, &pixels));
    // Auto output on a changing grid. The first frame fixes the exported size.
    let base = Params {
        mode: Mode::Indexed,
        colours: 4,
        size: 3.,
        effects: vec![Effect {
            angle: 50.,
            ..Effect::new(EffectKind::Phosphor)
        }],
        ..Default::default()
    };
    let mut timeline = Timeline {
        frames: 7,
        start_frame: 2,
        smoothing: 40.,
        format: halfgrain::motion::Format::Frames,
        ..Default::default()
    };
    for (property, values) in [(Property::Hue, [0., 90.]), (Property::Size, [2., 4.])] {
        let mut track = Macro::parameter(property);
        track.keys.extend([(2, values[0]), (6, values[1])]);
        timeline.macros.push(track);
    }
    let dir = std::env::temp_dir().join(format!("hg-auto-inks-{}", std::process::id()));
    timeline
        .export_until(&src, &base, &dir, |_| {}, || false)
        .unwrap();

    let raster = timeline.raster(&src, &base).unwrap();
    let inks = timeline
        .sequence_palette_until(&src, &base, || false)
        .unwrap()
        .unwrap();
    let mut context = RenderContext::default();
    let mut memory = Memory::default();
    let mut frames = Vec::new();
    for n in timeline.start_frame..timeline.frames {
        // Spelled out here because export goes through `live_frame` as well.
        let mut p = timeline.sample(&base, n);
        p.palette = Some(inks.clone());
        p.output = raster.output(&src, &p);
        let live = timeline.live_frame(&src, &base, Some(&inks), Some(&raster), n);
        assert_eq!(live, p, "frame {n}");
        let request = RenderRequest::preview(&src, &p, Quality::Full, 1024)
            .temporal(timeline.smoothing_amount(base.mode), &mut memory);
        let shown = context.render(request).unwrap();
        let name = format!("{:06}.png", n - timeline.start_frame + 1);
        let png = image::open(dir.join(name)).unwrap().into_rgba8();
        assert_eq!(
            png.dimensions(),
            (shown.width as u32, shown.height as u32),
            "frame {n}"
        );
        let exported: Vec<_> = png.pixels().map(|p| u32::from_le_bytes(p.0)).collect();
        assert!(exported == shown.px, "frame {n}");
        frames.push(exported);
    }
    std::fs::remove_dir_all(dir).unwrap();
    assert!(frames[0] != frames[4]);
}
