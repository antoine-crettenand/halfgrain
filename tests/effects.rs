use halfgrain::engine::effects::{Effect, EffectKind};
use halfgrain::engine::{RenderContext, RenderRequest, Source, extract_palette};
use halfgrain::params::*;
use std::collections::HashSet;

fn picture() -> Source {
    let (w, h) = (120, 80);
    let px: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [(x * 2) as u8, (y * 3) as u8, ((x + y) * 2) as u8, 255]
        })
        .collect();
    Source::new(w, h, w, h, &px)
}

fn base() -> Params {
    Params {
        mode: Mode::Indexed,
        palette: Some(
            [[20, 20, 40], [200, 60, 60], [60, 180, 120], [240, 230, 200]]
                .map(Swatch::new)
                .to_vec(),
        ),
        output: Output::Source,
        ..Params::default()
    }
}

#[test]
fn moving_glitches_keep_the_inks() {
    let src = picture();
    let plain = RenderRequest::production(&src, &base(), Output::Source)
        .render()
        .unwrap();
    let inks: HashSet<u32> = plain.px.iter().copied().collect();
    for kind in [EffectKind::Sort, EffectKind::Slices, EffectKind::Blocks] {
        let mut e = Effect::new(kind);
        e.amount = 80.;
        if kind == EffectKind::Blocks {
            e.spread = 100.;
        }
        let p = Params {
            effects: vec![e],
            ..base()
        };
        let f = RenderRequest::production(&src, &p, Output::Source)
            .render()
            .unwrap();
        assert_ne!(f.px, plain.px, "{kind:?} did nothing");
        assert!(
            f.px.iter().all(|c| inks.contains(c)),
            "{kind:?} made a new colour"
        );
    }
}

#[test]
fn each_supported_effect_stage_is_visible_repeatable_and_bypassable() {
    let src = picture();
    let plain = RenderRequest::production(&src, &base(), Output::Source)
        .render()
        .unwrap();
    for kind in EffectKind::ALL {
        for before in [true, false] {
            if before && kind.after_only() {
                continue;
            }
            let mut e = Effect::new(kind);
            e.before = before;
            let p = Params {
                effects: vec![e],
                ..base()
            };
            let a = RenderRequest::production(&src, &p, Output::Source)
                .render()
                .unwrap();
            let b = RenderRequest::production(&src, &p, Output::Source)
                .render()
                .unwrap();
            assert!(a.px != plain.px, "{kind:?} before={before} had no effect");
            assert_eq!(a.px, b.px, "{kind:?} before={before} is not repeatable");
            e.on = false;
            let off = Params {
                effects: vec![e],
                ..base()
            };
            let c = RenderRequest::production(&src, &off, Output::Source)
                .render()
                .unwrap();
            assert_eq!(c.px, plain.px, "{kind:?} changed the picture while off");
        }
    }
}

#[test]
fn post_only_effects_are_corrected_before_rendering() {
    let src = picture();
    for kind in [
        EffectKind::Phosphor,
        EffectKind::Separation,
        EffectKind::Erosion,
    ] {
        let mut p = base();
        p.effects.push(Effect::new(kind));
        let render = |params: &Params| {
            RenderRequest::production(&src, params, Output::Source)
                .render()
                .unwrap()
                .px
        };
        let expected = render(&p);
        p.effects[0].before = true;
        assert!(render(&p) == expected, "{kind:?}");
        assert!(!p.sanitised().effects[0].before);
    }
}

#[test]
fn palette_sampling_clamps_zero_scanline_spacing_before_dithering() {
    let src = std::sync::Arc::new(picture());
    let sample = |size| {
        let p = Params {
            mode: Mode::Indexed,
            effects: vec![Effect {
                before: true,
                size,
                ..Effect::new(EffectKind::Crt)
            }],
            ..Default::default()
        };
        let inks = RenderContext::default().drag_palette(&src, &p, &p);
        (inks, extract_palette(&src, &p, 4))
    };
    assert_eq!(sample(0.), sample(2.));
}

#[test]
fn full_repeat_never_averages_the_first_block() {
    let src = picture();
    let mut p = base();
    p.mode = Mode::Rgb;
    p.levels = 6;
    p.algorithm = Algorithm::Bayer4;
    let render = |p: &Params| {
        RenderRequest::production(&src, p, Output::Source)
            .render()
            .unwrap()
            .px
    };
    let clean = render(&p);
    let inks: HashSet<_> = clean.iter().copied().collect();
    p.effects.push(Effect {
        amount: 100.,
        spread: 100.,
        size: 60.,
        ..Effect::new(EffectKind::Blocks)
    });
    let out = render(&p);
    assert!(out.iter().all(|c| inks.contains(c)));
    assert!(out != clean);
}

#[test]
fn effects_run_in_stage_order_and_zero_amount_is_a_bypass() {
    let src = picture();
    let mut p = base();
    let render = |p: &Params| {
        RenderRequest::production(&src, p, Output::Source)
            .render()
            .unwrap()
            .px
    };
    let clean = render(&p);
    let before = Effect {
        before: true,
        id: 1,
        ..Effect::new(EffectKind::Crt)
    };
    let after = Effect {
        id: 2,
        ..Effect::new(EffectKind::Glow)
    };
    p.effects = vec![after, before];
    let staged = render(&p);
    p.effects.swap(0, 1);
    assert!(render(&p) == staged);
    p.effects[0].before = false;
    let first = render(&p);
    p.effects.swap(0, 1);
    assert!(render(&p) != first);
    for effect in &mut p.effects {
        effect.amount = 0.;
    }
    p.effects[1].before = true;
    assert!(render(&p) == clean);
}

#[test]
fn animated_paper_uses_the_selected_seed_on_frame_zero() {
    let mut p = base();
    p.print.enabled = true;
    p.print.grain = 65.;
    p.print.seed = 99_999;
    let timeline = halfgrain::motion::Timeline {
        animate_seed: true,
        ..Default::default()
    };
    assert_eq!(timeline.sample(&p, 0).print.seed, p.print.seed);
    assert_eq!(timeline.sample(&p, 1).print.seed, 0);
}

#[test]
fn diffusion_effects_work_on_small_grids_and_scale_with_cells() {
    let src = picture();
    let mut p = Params {
        size: 2.,
        ..Default::default()
    };
    let render = |p: &Params, k| {
        RenderRequest::production(&src, p, Output::Native(k))
            .render()
            .unwrap()
    };
    let clean = render(&p, 1);
    let inks: HashSet<_> = clean.px.iter().copied().collect();
    assert_eq!(inks.len(), 2);
    use EffectKind::*;
    for kind in [
        Chromatic, Crt, Sort, Blocks, Slices, Erosion, Separation, Phosphor,
    ] {
        p.effects = vec![Effect::new(kind)];
        let small = render(&p, 1);
        assert!(small.px != clean.px, "{kind:?} was invisible");
        if matches!(kind, Sort | Blocks | Slices | Erosion | Separation) {
            assert!(
                small.px.iter().all(|v| inks.contains(v)),
                "{kind:?} changed the inks"
            );
        }
        if kind != Phosphor {
            let big = render(&p, 4);
            assert!(
                big.px
                    .iter()
                    .enumerate()
                    .all(|(i, v)| *v
                        == small.px[i / big.width / 4 * small.width + i % big.width / 4]),
                "{kind:?} split enlarged cells"
            );
        }
    }
}

#[test]
fn scanlines_keep_contrast_at_minimum_spacing_and_maximum_softness() {
    let src = Source::new(8, 8, 8, 8, &[255; 256]);
    let p = Params {
        effects: vec![Effect {
            size: 2.,
            spread: 100.,
            ..Effect::new(EffectKind::Crt)
        }],
        ..Default::default()
    };
    let frame = RenderRequest::production(&src, &p, Output::Auto)
        .render()
        .unwrap();
    assert_ne!(frame.px[0], frame.px[8]);
    assert_eq!(frame.px[0], frame.px[16]);
}

#[test]
fn phosphor_history_is_optional_and_independent_of_smoothing() {
    let white = Source::new(8, 8, 8, 8, &[255; 256]);
    let black = Source::new(8, 8, 8, 8, &[0, 0, 0, 255].repeat(64));
    let p = Params {
        effects: vec![Effect {
            angle: 50.,
            ..Effect::new(EffectKind::Phosphor)
        }],
        ..Default::default()
    };
    let mut memory = halfgrain::engine::Memory::default();
    let render = |src: &Source, m: &mut halfgrain::engine::Memory| {
        RenderRequest::production(src, &p, Output::Auto)
            .temporal(0., m)
            .render()
            .unwrap()
            .px[9]
            & 255
    };
    assert_eq!(render(&white, &mut memory), 255);
    assert_eq!(render(&black, &mut memory), 128);
    assert_eq!(render(&black, &mut memory), 64);
    memory.clear();
    assert_eq!(render(&black, &mut memory), 0);
}

#[test]
fn separation_slots_follow_visible_owners_and_the_union_of_split_pairs() {
    use halfgrain::engine::effects::separation_slots;
    let mut p = base();
    let mut palette = p.palette.take().unwrap();
    let active = |p: &Params, inks: &[Swatch]| {
        separation_slots(p, Some(inks))
            .iter()
            .map(Option::is_some)
            .collect::<Vec<_>>()
    };
    palette[1].off = true;
    assert_eq!(active(&p, &palette), [true, false, true, true]);
    palette[1].off = false;
    palette[1].merged = Some(2);
    palette[1].print = palette[2].print;
    assert_eq!(active(&p, &palette), [true, false, true, true]);
    p.algorithm = Algorithm::MosaicSquare;
    p.ink_pair = Some([0, 2]);
    assert_eq!(active(&p, &palette), [true, false, true, false]);
    p.split.enabled = true;
    p.split.colours[0].ink_pair = Some([0, 2]);
    p.split.colours[1].ink_pair = Some([2, 3]);
    p.set_pattern_for(
        0,
        true,
        &Params {
            algorithm: Algorithm::CustomAscii,
            ..Default::default()
        },
    );
    assert_eq!(active(&p, &palette), [true, false, true, true]);
    palette[1].merged = None;
    assert_eq!(active(&p, &palette), [true, false, true, true]);
    p.set_pattern_for(0, true, &Params::default());
    assert_eq!(active(&p, &palette), [true; 4]);
    for s in &mut palette {
        s.off = true;
    }
    assert_eq!(active(&p, &palette), [true; 4]);
}

#[test]
fn disabled_separation_slot_cannot_shift_its_printed_twin() {
    let mut p = base();
    let palette = p.palette.as_mut().unwrap();
    palette[1].off = true;
    palette[1].print = palette[2].print;
    let src = picture();
    let draw = |p: &Params| {
        RenderRequest::production(&src, p, Output::Source)
            .render()
            .unwrap()
            .px
    };
    let original = draw(&p);
    p.effects.push(Effect {
        ink: 2,
        amount: 1.,
        ..Effect::new(EffectKind::Separation)
    });
    assert!(draw(&p) == original);
    p.effects[0].ink = 3;
    assert!(draw(&p) != original);
}

#[test]
fn selected_ink_moves_one_cell_and_survives_serialisation() {
    let palette = [[0, 0, 0], [255, 0, 0], [255, 255, 255]];
    let pixels: Vec<_> = [2, 1, 2, 0, 2]
        .into_iter()
        .flat_map(|i| {
            let [r, g, b] = palette[i];
            [r, g, b, 255]
        })
        .collect();
    let src = Source::new(5, 1, 5, 1, &pixels);
    let p = Params {
        palette: Some(palette.map(Swatch::new).to_vec()),
        effects: vec![Effect {
            amount: 1.,
            ink: 2,
            ..Effect::new(EffectKind::Separation)
        }],
        ..base()
    };
    let restored: Params = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    let frame = RenderRequest::production(&src, &restored, Output::Auto)
        .render()
        .unwrap();
    let rgb: Vec<_> = frame
        .px
        .into_iter()
        .map(halfgrain::engine::unpack)
        .collect();
    assert_eq!(rgb, [2, 2, 1, 0, 2].map(|i| palette[i]));
}

#[test]
fn vertical_separation_and_erosion_leave_transparent_paper() {
    use halfgrain::engine::Quality;
    use halfgrain::files::{ExportKind, export_batch};
    use halfgrain::motion::{Format, Timeline};
    use std::{fs, sync::Arc};

    let mut pixels = [255; 5 * 5 * 4];
    pixels[3] = 0;
    pixels[48..51].fill(0);
    let src = Arc::new(Source::new(5, 5, 5, 5, &pixels));
    let dir = std::env::temp_dir().join(format!("hg-paper-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for mode in [Mode::Tonal, Mode::Cmyk, Mode::Overprint] {
        let mut p = Params {
            mode,
            knockout: true,
            output: Output::Source,
            ..Default::default()
        };
        let render = |p: &Params| {
            RenderRequest::production(&src, p, Output::Source)
                .render()
                .unwrap()
        };
        let original = render(&p);
        assert_eq!(original.px[12] >> 24, 255);
        assert_eq!(original.px.iter().filter(|&&px| px != 0).count(), 1);
        for (angle, target) in [(90., 17), (270., 7)] {
            p.effects = vec![Effect {
                angle,
                amount: 1.,
                ..Effect::new(EffectKind::Separation)
            }];
            let mut expected = original.px.clone();
            expected.swap(12, target);
            let shifted = render(&p);
            assert_eq!(shifted.px, expected, "{mode:?} at {angle}");
            assert_eq!(shifted.masks, original.masks);
            let preview = RenderRequest::preview(&src, &p, Quality::Full, 1024)
                .render()
                .unwrap();
            assert_eq!(preview.px, expected);
            let still = dir.join(format!("{mode:?}-{target}.png"));
            export_batch(
                &[(src.clone(), ExportKind::Image(still.clone()), p.clone())],
                |_| {},
            )
            .unwrap();
            let frames = dir.join(format!("{mode:?}-{target}"));
            Timeline {
                frames: 2,
                format: Format::Frames,
                ..Default::default()
            }
            .export_until(&src, &p, &frames, |_| {}, || false)
            .unwrap();
            for path in [still, frames.join("000001.png")] {
                let rgba = image::open(path).unwrap().into_rgba8();
                assert!(
                    rgba.pixels()
                        .map(|px| u32::from_le_bytes(px.0))
                        .eq(expected.iter().copied())
                );
            }
        }
        p.effects = vec![Effect {
            amount: 100.,
            ..Effect::new(EffectKind::Erosion)
        }];
        assert_eq!(render(&p).px, [0; 25], "{mode:?}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn opaque_paper_and_dormant_knockout_preserve_alpha() {
    let src = picture();
    for (mode, _) in Mode::ALL {
        for kind in [EffectKind::Separation, EffectKind::Erosion] {
            let mut p = Params {
                mode,
                effects: vec![Effect::new(kind)],
                ..base()
            };
            let render = |p: &Params| {
                RenderRequest::production(&src, p, Output::Source)
                    .render()
                    .unwrap()
                    .px
            };
            let opaque = render(&p);
            assert!(opaque.iter().all(|px| px >> 24 == 255));
            if matches!(mode, Mode::Indexed | Mode::Rgb) {
                p.knockout = true;
                assert_eq!(render(&p), opaque);
            }
        }
    }
}

#[test]
fn split_effects_follow_the_shadow_grid_in_preview_and_export() {
    use EffectKind::*;
    use halfgrain::engine::Quality;
    let src = std::sync::Arc::new(picture());
    let render = |p: &Params, preview| {
        if preview {
            RenderRequest::preview(&src, p, Quality::Full, 1024)
        } else {
            RenderRequest::production(&src, p, p.output)
        }
        .render()
        .unwrap()
        .px
    };
    for kind in [
        Split, Chromatic, Crt, Sort, Blocks, Slices, Erosion, Separation,
    ] {
        for mode in [Mode::Indexed, Mode::Overprint] {
            let mut p = Params {
                mode,
                size: 4.,
                effects: vec![Effect::new(kind)],
                ..base()
            };
            for output in [
                Output::Source,
                Output::Custom {
                    width: 240,
                    height: 120,
                },
            ] {
                p.output = output;
                p.split.enabled = false;
                let expected = render(&p, false);
                for size in [4., 2.] {
                    let highlights = Params { size, ..p.clone() };
                    p.set_pattern_for(0, true, &highlights);
                    p.split.enabled = true;
                    p.split.point = if size == 4. { 50. } else { 100. };
                    p.split.softness = 0.;
                    for preview in [false, true] {
                        assert!(
                            render(&p, preview) == expected,
                            "{mode:?} {kind:?} {output:?} highlights {size} preview {preview}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn overprint_scanlines_always_use_ink_one() {
    let src = std::sync::Arc::new(Source::new(24, 24, 24, 24, &[255; 24 * 24 * 4]));
    let mut p = Params {
        mode: Mode::Overprint,
        size: 4.,
        effects: vec![Effect {
            amount: 100.,
            size: 2.,
            spread: 0.,
            ..Effect::new(EffectKind::Crt)
        }],
        ..Default::default()
    };
    p.set_pattern_for(
        1,
        false,
        &Params {
            algorithm: Algorithm::Circle,
            pixel: 3.,
            ..Default::default()
        },
    );
    for split in [false, true] {
        p.split.enabled = split;
        for request in [
            RenderRequest::production(&src, &p, Output::Source),
            RenderRequest::preview(&src, &p, halfgrain::engine::Quality::Full, 128),
        ] {
            let frame = request.render().unwrap();
            for y in 0..frame.height {
                assert_eq!(
                    frame.px[y * frame.width] & 0xffffff == 0,
                    (y / 4) % 2 == 0,
                    "stored split {split} row {y}"
                );
            }
        }
    }
}
