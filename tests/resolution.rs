use halfgrain::{engine::*, params::*};

fn test_source() -> Source {
    let px: Vec<_> = (0..13 * 7)
        .flat_map(|i| {
            [
                (i * 71) as u8,
                (i * 13) as u8,
                (i * 27) as u8,
                (i * 5) as u8,
            ]
        })
        .collect();
    Source::new(13, 7, 13, 7, &px)
}

#[test]
fn native_keeps_partial_cells_and_averages_only_covered_pixels() {
    let mut px = vec![255u8; 5 * 3 * 4];
    for i in [0, 1, 5, 6] {
        px[i * 4 + 3] = 0;
    }
    px[3] = 255;
    px[14 * 4 + 3] = 78;
    let s = Source::new(5, 3, 5, 3, &px);
    let p = Params {
        size: 2.,
        ..Default::default()
    };
    let f = RenderRequest::production(&s, &p, Output::Auto)
        .render()
        .unwrap();
    assert_eq!((f.width, f.height), (3, 2));
    assert_eq!(
        f.px.iter().map(|v| v >> 24).collect::<Vec<_>>(),
        [64, 255, 255, 255, 255, 78]
    );
    let f = RenderRequest::production(&s, &p, Output::Source)
        .render()
        .unwrap();
    assert_eq!((f.width, f.height), (5, 3));
    assert_eq!(f.px[1] >> 24, 0);
}

#[test]
fn native_upscale_repeats_completed_cells_including_alpha_and_masks() {
    let s = std::sync::Arc::new(test_source());
    for algorithm in [
        Algorithm::FloydSteinberg,
        Algorithm::Bayer8,
        Algorithm::BlueNoise,
    ] {
        for alpha_mode in [AlphaMode::Dither, AlphaMode::Preserve, AlphaMode::Threshold] {
            let mut p = Params {
                algorithm,
                size: 3.,
                mode: Mode::Cmyk,
                alpha_mode,
                ..Default::default()
            };
            let base = RenderRequest::production(&s, &p, Output::Native(1))
                .render()
                .unwrap();
            assert_eq!((base.width, base.height), (5, 3));
            for k in [1, 2, 4, 8, 16] {
                p.output = Output::Native(k);
                let f = RenderRequest::production(&s, &p, p.output)
                    .render()
                    .unwrap();
                assert_eq!((f.width, f.height), (5 * k, 3 * k));
                let preview = RenderRequest::preview(
                    &s,
                    &p,
                    halfgrain::engine::Quality::Standard,
                    usize::MAX,
                )
                .render()
                .unwrap();
                assert_eq!(preview.cover, (f.width, f.height));
                assert_eq!(preview.px, f.px);
                for (i, &pixel) in f.px.iter().enumerate() {
                    let j = i / f.width / k * 5 + i % f.width / k;
                    assert_eq!(pixel, base.px[j]);
                    assert_eq!(
                        f.masks.as_ref().unwrap()[i],
                        base.masks.as_ref().unwrap()[j]
                    );
                }
            }
        }
    }
}

#[test]
fn continuous_and_shaped_patterns_default_to_source() {
    let s = std::sync::Arc::new(test_source());
    for p in [
        Params {
            algorithm: Algorithm::Dots45,
            ..Default::default()
        },
        Params {
            algorithm: Algorithm::Wave,
            ..Default::default()
        },
        Params {
            algorithm: Algorithm::Text,
            ..Default::default()
        },
        Params {
            round_dots: true,
            ..Default::default()
        },
        Params {
            bleed: 1.,
            ..Default::default()
        },
    ] {
        assert_eq!(layout(&s, &p, Output::Auto).unwrap().size, (13, 7));
        assert!(layout(&s, &p, Output::Native(1)).is_err());
        for (width, height) in [(1, 1), (6, 5), (32, 11), (7, 27)] {
            let output = Output::Custom { width, height };
            let f = RenderRequest::production(&s, &p, output).render().unwrap();
            assert_eq!(
                (f.width, f.height, f.px.len()),
                (width, height, width * height)
            );
            assert_eq!(
                RenderRequest::preview(
                    &s,
                    &Params {
                        output,
                        ..p.clone()
                    },
                    halfgrain::engine::Quality::Standard,
                    usize::MAX
                )
                .render()
                .unwrap()
                .px,
                f.px
            );
        }
    }
}

#[test]
fn sizing_checks_the_actual_grid_and_limit() {
    let s = Source::new(6000, 4000, 1, 1, &[0; 4]);
    let p = Params::default();
    assert_eq!(dither_grid(&s, &p), Some((1500, 1000)));
    assert_eq!(
        layout(&s, &p, Output::Native(8)).unwrap().size,
        (12000, 8000)
    );
    for invalid in [
        Output::Native(16),
        Output::Native(3),
        Output::Custom {
            width: usize::MAX,
            height: 2,
        },
        Output::Custom {
            width: 0,
            height: 20,
        },
    ] {
        assert!(layout(&s, &p, invalid).is_err());
    }
}

fn fine_patterns() -> impl Iterator<Item = Algorithm> {
    Algorithm::ALL.iter().copied().filter(|a| a.is_fine())
}

#[test]
fn pixel_size_gives_fine_patterns_a_native_grid() {
    let s = std::sync::Arc::new(test_source());
    for algorithm in fine_patterns() {
        for mode in [Mode::Tonal, Mode::Cmyk] {
            let p = Params {
                algorithm,
                mode,
                pixel: 3.,
                bleed: 20.,
                ..Default::default()
            };
            let native = RenderRequest::production(&s, &p, Output::Auto)
                .render()
                .unwrap();
            assert_eq!((native.width, native.height), (5, 3), "{algorithm:?}");
            let double = RenderRequest::production(&s, &p, Output::Native(2))
                .render()
                .unwrap();
            for (i, px) in double.px.iter().enumerate() {
                assert_eq!(*px, native.px[i / 10 / 2 * 5 + i % 10 / 2]);
            }
            let full = RenderRequest::production(&s, &p, Output::Source)
                .render()
                .unwrap();
            assert_eq!((full.width, full.height), (13, 7));
            for (i, px) in full.px.iter().enumerate().filter(|(_, v)| **v != 0) {
                let cell = native.px[i / 13 / 3 * 5 + i % 13 / 3];
                assert_eq!(px & 0xffffff, cell & 0xffffff, "{algorithm:?}");
            }
            let preview =
                RenderRequest::preview(&s, &p, halfgrain::engine::Quality::Standard, usize::MAX)
                    .render()
                    .unwrap();
            assert_eq!((preview.cover, &preview.px), ((5, 3), &native.px));
            let round = Params {
                round_dots: true,
                ..p
            };
            assert!(layout(&s, &round, Output::Native(1)).is_err());
        }
    }
}

#[test]
fn pixel_size_keeps_spacing_tone_and_centre() {
    let flat = Source::new(200, 200, 200, 200, &[64, 64, 64, 255].repeat(200 * 200));
    let lit = |p: &Params| {
        let f = RenderRequest::production(&flat, p, Output::Auto)
            .render()
            .unwrap();
        let on: Vec<_> = f.px.iter().map(|v| unpack(*v)[0] > 127).collect();
        (f.width, on)
    };
    let lines = Params {
        algorithm: Algorithm::LinesFlat,
        size: 9.,
        pixel: 5.,
        ..Default::default()
    };
    let (w, on) = lit(&lines);
    assert_eq!(w, 40);
    let rows: Vec<_> = on.chunks(w).map(|row| row[0]).collect();
    assert_eq!(rows[..36], rows[4..]);
    assert_eq!(rows[..4].iter().filter(|v| **v).count(), 1);
    for &algorithm in Group::Halftone.members() {
        let (_, on) = lit(&Params {
            algorithm,
            ..lines.clone()
        });
        let share = on.iter().filter(|v| **v).count() as f64 / on.len() as f64;
        assert!((share - 64. / 255.).abs() < 0.01, "{algorithm:?} {share}");
    }
    let (w, on) = lit(&Params {
        algorithm: Algorithm::Ripple,
        ..lines
    });
    for (i, v) in on.iter().enumerate() {
        assert_eq!(*v, on[i / w * w + w - 1 - i % w], "rings stay centred");
    }
    assert!(on.iter().any(|v| *v) && !on.iter().all(|v| *v));
}

#[test]
fn line_screen_warning_is_angle_independent_at_two_cells_per_period() {
    let source = Source::new(64, 64, 64, 64, &[128; 4 * 64 * 64]);
    for algorithm in [Algorithm::LinesFlat, Algorithm::Lines45] {
        for mode in [Mode::Tonal, Mode::Rgb, Mode::Cmyk] {
            for (size, hidden) in [(3.5, true), (4., false), (4.5, false)] {
                let p = Params {
                    algorithm,
                    mode,
                    size,
                    pixel: 5.,
                    angle: 27.,
                    ..Default::default()
                };
                assert_eq!(
                    pixels_hide_pattern(&source, &p),
                    hidden,
                    "{algorithm:?} {mode:?} {size}"
                );
            }
        }
    }
}

#[test]
fn pixel_size_warns_when_the_pattern_cannot_show() {
    let s = Source::new(200, 200, 200, 200, &[64; 4 * 200 * 200]);
    for (algorithm, size, pixel, hidden) in [
        (Algorithm::Wave, 9., 10., false),
        (Algorithm::Wave, 9., 11., true),
        (Algorithm::Dots45, 4., 5., false),
        (Algorithm::Dots45, 4., 6., true),
        (Algorithm::Dots45, 1., 1., false),
        (Algorithm::Text, 5., 4., false),
        (Algorithm::Text, 5., 5., true),
        (Algorithm::Contour, 1., 25., false),
        (Algorithm::FloydSteinberg, 1., 25., false),
    ] {
        let p = Params {
            algorithm,
            size,
            pixel,
            ..Default::default()
        };
        assert_eq!(pixels_hide_pattern(&s, &p), hidden, "{algorithm:?} {pixel}");
    }
}

#[test]
fn dot_spacing_counts_output_pixels() {
    let s = Source::new(200, 100, 200, 100, &[64; 4 * 200 * 100]);
    let spacing = |pixel, output| {
        let p = Params {
            algorithm: Algorithm::Dots45,
            size: 4.,
            pixel,
            output,
            ..Default::default()
        };
        dot_spacing(&s, &p).unwrap()
    };
    let wide = Output::Custom {
        width: 800,
        height: 400,
    };
    for (pixel, output, want) in [
        (1., Output::Source, 10.),
        (1., wide, 40.),
        (2., Output::Native(1), 5.),
    ] {
        let got = spacing(pixel, output);
        assert!((got - want).abs() < 1e-9, "{output:?}: {got}");
    }
    let none = Params::default();
    assert_eq!(dot_spacing(&s, &none), None);
}

#[test]
fn reduced_preview_samples_the_exported_round_dots() {
    let s = std::sync::Arc::new(Source::new(40, 40, 40, 40, &[0, 0, 0, 255].repeat(1600)));
    let p = Params {
        algorithm: Algorithm::Circle,
        pixel: 2.,
        round_dots: true,
        output: Output::Custom {
            width: 80,
            height: 80,
        },
        ..Default::default()
    };
    let f = RenderRequest::production(&s, &p, p.output)
        .render()
        .unwrap();
    assert!(f.px.iter().any(|v| *v != f.px[0]));
    let preview = RenderRequest::preview(&s, &p, Quality::Standard, 53)
        .render()
        .unwrap();
    assert_eq!((preview.width, preview.height), (53, 53));
    let sample = |x: usize| (2 * x + 1) * 80 / 106;
    for (i, v) in preview.px.iter().enumerate() {
        assert_eq!(*v, f.px[sample(i / 53) * 80 + sample(i % 53)]);
    }
}

#[test]
fn coarse_warnings_follow_active_shape_controls() {
    let s = std::sync::Arc::new(test_source());
    let mut p = Params {
        algorithm: Algorithm::Circle,
        size: 4.,
        pixel: 5.,
        ..Default::default()
    };
    p.shape.stretch = 100.;
    assert!(pixels_hide_pattern(&s, &p));
    p.algorithm = Algorithm::Beam;
    assert!(!pixels_hide_pattern(&s, &p));
    p.shape.dash = 25.;
    assert!(pixels_hide_pattern(&s, &p));
    p.shape.dash = 100.;
    p.shape.band = 25.;
    assert!(pixels_hide_pattern(&s, &p));
    p.algorithm = Algorithm::Ripple;
    p.shape.stretch = 0.;
    p.shape.growth = 100.;
    assert!(pixels_hide_pattern(&s, &p));
}
