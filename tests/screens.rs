use halfgrain::{
    engine::{RenderRequest, Source, unpack},
    params::*,
};
use std::f64::consts::TAU;

fn solid(n: usize, rgb: Rgb) -> Source {
    let [r, g, b] = rgb;
    Source::new(n, n, n, n, &[r, g, b, 255].repeat(n * n))
}

fn amplitude(values: &[f64], n: usize, fx: f64, fy: f64) -> f64 {
    let basis = |f: f64| {
        (0..n)
            .map(|i| (TAU * i as f64 * f).sin_cos())
            .collect::<Vec<_>>()
    };
    let x = basis(fx);
    let (mut re, mut im) = (0., 0.);
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    for (row, (sy, cy)) in values.chunks_exact(n).zip(basis(fy)) {
        for (&v, &(sx, cx)) in row.iter().zip(&x) {
            re += (v - mean) * (cx * cy - sx * sy);
            im += (v - mean) * (sx * cy + cx * sy);
        }
    }
    re.hypot(im) / values.len() as f64
}

#[test]
fn denoise_does_not_add_grain_to_flat_modulation() {
    let src = solid(128, [128; 3]);
    for algorithm in [Algorithm::LineWarp, Algorithm::BeamModulation] {
        let render = |noise| {
            RenderRequest::production(
                &src,
                &Params {
                    algorithm,
                    noise,
                    size: 5.,
                    depth: 90.,
                    ..Default::default()
                },
                Output::Source,
            )
            .render()
            .unwrap()
            .px
        };
        let clean = render(0.);
        assert_eq!(render(-80.), clean, "{algorithm:?}");
        assert_ne!(render(80.), clean, "{algorithm:?}");
    }
}

#[test]
fn equivalent_rotations_are_identical() {
    let src = solid(129, [128; 3]);
    for &algorithm in Group::Halftone.members() {
        let angle = if matches!(
            algorithm,
            Algorithm::LinesFlat | Algorithm::Lines45 | Algorithm::Ellipse
        ) {
            180.
        } else {
            90.
        };
        let pixels = |angle| {
            RenderRequest::production(
                &src,
                &Params {
                    algorithm,
                    angle,
                    ..Default::default()
                },
                Output::Source,
            )
            .render()
            .unwrap()
            .px
        };
        for a in [0., -15., 22.5] {
            let p = pixels(a);
            if algorithm == Algorithm::Ellipse {
                assert!(
                    p != pixels(a + 90.),
                    "a quarter turn must rotate the long axis"
                );
            }
            assert!(p == pixels(a + angle), "{algorithm:?} at {a}");
            let coverage = p.iter().filter(|&&v| v == u32::MAX).count() as f64 / p.len() as f64;
            assert!(
                (coverage - 128. / 255.).abs() < 0.005,
                "{algorithm:?} {coverage}"
            );
        }
    }
}

#[test]
fn dark_ink_draws_the_same_shapes_as_light_ink() {
    for &algorithm in Group::Halftone.members() {
        for (level, bleed, row_shift) in
            [(26u8, 0., 0.), (90, 0., 0.), (204, 40., 0.), (90, 0., 50.)]
        {
            let inked = |ink: u8, paper: u8, level: u8| {
                let p = Params {
                    algorithm,
                    size: 9.,
                    bleed,
                    highlights: [ink; 3],
                    background: [paper; 3],
                    shape: Shape {
                        row_shift,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let f = RenderRequest::production(&solid(160, [level; 3]), &p, Output::Source)
                    .render()
                    .unwrap();
                f.px.iter()
                    .map(|&v| unpack(v)[0] == ink)
                    .collect::<Vec<_>>()
            };
            let light = inked(255, 0, level);
            let dark = inked(0, 255, 255 - level);
            let differ = light.iter().zip(&dark).filter(|(a, b)| a != b).count();
            assert!(
                differ < 30,
                "{algorithm:?} at {level}: {differ} pixels differ"
            );
        }
    }
}

#[test]
fn blue_noise_suppresses_low_spatial_frequencies() {
    let n = 64;
    for level in [32, 64, 128, 192, 224] {
        let src = solid(n, [level; 3]);
        let energy = |algorithm| {
            let f = RenderRequest::production(
                &src,
                &Params {
                    algorithm,
                    ..Default::default()
                },
                Output::Source,
            )
            .render()
            .unwrap();
            let values: Vec<_> =
                f.px.iter()
                    .map(|&v| f64::from(unpack(v)[0]) / 255.)
                    .collect();
            let mut power = 0.;
            for u in -6..=6 {
                for v in 0..=6 {
                    if (1..=36).contains(&(u * u + v * v)) {
                        power += amplitude(&values, n, u as f64 / 64., v as f64 / 64.).powi(2);
                    }
                }
            }
            power
        };
        let ratio = energy(Algorithm::BlueNoise) / energy(Algorithm::Static);
        eprintln!("level {level}: low-band power ratio {ratio:.5}");
        assert!(ratio < 0.1, "level {level}: {ratio}");
    }
}

#[test]
fn cmyk_fundamentals_and_low_frequency_interference() {
    let n = 256;
    let src = solid(n, [101; 3]);
    for size in [5., 3., 1.] {
        let p = Params {
            mode: Mode::Cmyk,
            algorithm: Algorithm::Circle,
            angle: -45.,
            size,
            ..Default::default()
        };
        let f = RenderRequest::production(&src, &p, Output::Source)
            .render()
            .unwrap();
        let masks = f.masks.unwrap();
        let freq = 1. / (2. * size + 2.);
        let angles: [f64; 4] = [15., 75., 0., 45.];
        for (k, angle) in angles.into_iter().enumerate() {
            let v: Vec<_> = masks.iter().map(|m| f64::from((m >> k) & 1)).collect();
            let strength = |deg: f64| {
                let (s, c) = deg.to_radians().sin_cos();
                amplitude(&v, n, c * freq, s * freq)
            };
            let main = strength(angle);
            let leakage = angles
                .into_iter()
                .filter(|&a| a != angle)
                .map(strength)
                .fold(0., f64::max);
            assert!(
                main > 0.12 && leakage < main * 0.25,
                "{k}: {main} vs {leakage}"
            );
        }
        let y: Vec<_> =
            f.px.iter()
                .map(|&v| {
                    let [r, g, b] = unpack(v).map(f64::from);
                    (0.299 * r + 0.587 * g + 0.114 * b) / 255.
                })
                .collect();
        let mut peak = 0_f64;
        for u in -8..=8 {
            for v in 0..=8 {
                if (1..=64).contains(&(u * u + v * v)) {
                    peak = peak.max(amplitude(&y, n, u as f64 / 256., v as f64 / 256.));
                }
            }
        }
        eprintln!("{} px per period: low-band peak {peak:.5}", 1. / freq);
        assert!(peak < 0.02, "low-frequency peak {peak}");
    }
}

#[test]
fn indexed_mixtures_follow_the_two_colour_reference() {
    for algorithm in [
        Algorithm::FloydSteinberg,
        Algorithm::Bayer8,
        Algorithm::BlueNoise,
        Algorithm::Circle,
    ] {
        for (a, b) in [([0; 3], [255; 3]), ([0, 0, 255], [255, 0, 0])] {
            for level in [0, 32, 64, 128, 192, 224, 255] {
                let rgb = std::array::from_fn(|k| {
                    ((a[k] as usize * (255 - level) + b[k] as usize * level) / 255) as u8
                });
                let src = solid(96, rgb);
                let p = Params {
                    mode: Mode::Indexed,
                    algorithm,
                    palette: Some(vec![Swatch::new(a), Swatch::new(b)]),
                    ..Default::default()
                };
                let f = RenderRequest::production(&src, &p, Output::Source)
                    .render()
                    .unwrap();
                let count = f.px.iter().filter(|&&c| unpack(c) == b).count();
                let fraction = count as f64 / f.px.len() as f64;
                assert!(
                    (fraction - level as f64 / 255.).abs() < 0.012,
                    "{algorithm:?} {level} {fraction}"
                );
                if level == 0 || level == 255 {
                    assert!(f.px.iter().all(|&c| unpack(c) == rgb));
                }
            }
        }
    }
}

#[test]
fn ordered_swatches_preserve_exact_matches_and_recolouring() {
    let original = [[45, 23, 95], [45, 23, 96], [240, 28, 120], [90, 170, 45]];
    let mut swatches = original.map(Swatch::new);
    swatches[1].print = [0, 255, 255];
    for algorithm in [Algorithm::Bayer4, Algorithm::Lines45, Algorithm::Static] {
        for (i, c) in original.into_iter().enumerate() {
            let p = Params {
                algorithm,
                mode: Mode::Indexed,
                palette: Some(swatches.to_vec()),
                ..Default::default()
            };
            let f = RenderRequest::production(&solid(32, c), &p, Output::Source)
                .render()
                .unwrap();
            assert!(f.px.iter().all(|&v| unpack(v) == swatches[i].print));
        }
    }
}

#[test]
fn diffusion_matches_reference_in_both_scan_directions() {
    let (w, h) = (97usize, 61usize);
    let pitch = w + 4;
    let levels: Vec<_> = (0..w * h)
        .map(|i| ((73 * i + 19 * i * i + 11 * (i / w)) % 256) as u8)
        .collect();
    let src = Source::new(
        w,
        h,
        w,
        h,
        &levels
            .iter()
            .flat_map(|&v| [v, v, v, 255])
            .collect::<Vec<_>>(),
    );
    for algorithm in [Algorithm::FloydSteinberg, Algorithm::Atkinson] {
        for serpentine in [false, true] {
            let p = Params {
                algorithm,
                serpentine,
                ..Default::default()
            };
            let f = RenderRequest::production(&src, &p, Output::Source)
                .render()
                .unwrap();
            let mut work = vec![0_f32; pitch * (h + 2)];
            for (i, &v) in levels.iter().enumerate() {
                work[(i / w) * pitch + i % w + 2] = v.into();
            }
            for y in 0..h {
                let reverse = serpentine && y % 2 == 1;
                for col in 0..w {
                    let x = if reverse { w - 1 - col } else { col };
                    let i = y * pitch + x + 2;
                    let next = if reverse { i - 1 } else { i + 1 };
                    let prev = if reverse { i + 1 } else { i - 1 };
                    let white = work[i] > 127.5;
                    assert_eq!(
                        unpack(f.px[y * w + x]),
                        [if white { 255 } else { 0 }; 3],
                        "{algorithm:?} at {x},{y}"
                    );
                    let e = f64::from(work[i]) - if white { 255. } else { 0. };
                    let mut add = |j: usize, k: f64| work[j] = (f64::from(work[j]) + e * k) as f32;
                    if algorithm == Algorithm::FloydSteinberg {
                        add(next, 7. / 16.);
                        add(prev + pitch, 3. / 16.);
                        add(i + pitch, 5. / 16.);
                        add(next + pitch, 1. / 16.);
                    } else {
                        for j in [
                            next,
                            2 * next - i,
                            prev + pitch,
                            i + pitch,
                            next + pitch,
                            i + 2 * pitch,
                        ] {
                            add(j, 1. / 8.);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn bayer_four_matches_reference_rank_order() {
    let reference = [1, 9, 4, 11, 13, 5, 15, 7, 4, 12, 2, 10, 16, 8, 14, 6];
    let p = Params {
        algorithm: Algorithm::Bayer4,
        ..Default::default()
    };
    for lit in 0..=16 {
        let level = (lit as f64 * 255. / 16.).round() as u8;
        let f = RenderRequest::production(&solid(4, [level; 3]), &p, Output::Source)
            .render()
            .unwrap();
        for (&pixel, rank) in f.px.iter().zip(reference) {
            assert_eq!(unpack(pixel)[0] == 255, i32::from(level) * 16 >= rank * 255);
        }
    }
}

#[test]
fn calibration_is_repeatable_across_worker_counts() {
    let s = solid(533, [90, 160, 30]);
    let p = Params {
        algorithm: Algorithm::GrainyDots,
        mode: Mode::Cmyk,
        ..Default::default()
    };
    let render = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                RenderRequest::production(&s, &p, Output::Source)
                    .render()
                    .unwrap()
                    .masks
                    .unwrap()
            })
    };
    assert!(render(1) == render(4));
}

#[test]
fn directional_patterns_preserve_flat_tones() {
    use Algorithm::*;
    for level in [8, 16, 32, 64, 96, 127, 128, 160, 192, 224, 240, 248] {
        let source = solid(128, [level; 3]);
        for (algorithm, skip_distance) in [
            (Horizontal, 2.),
            (Vertical, 2.),
            (Dispersed, 2.),
            (SkipNeighbours, 2.),
            (SkipNeighbours, 4.),
            (SkipNeighbours, 5.),
        ] {
            let f = RenderRequest::production(
                &source,
                &Params {
                    algorithm,
                    shape: Shape {
                        skip_distance,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                Output::Source,
            )
            .render()
            .unwrap();
            let lit = f.px.iter().filter(|&&v| v == u32::MAX).count();
            let mean = 255. * lit as f64 / f.px.len() as f64;
            assert!(
                (mean - f64::from(level)).abs() < 6.,
                "{algorithm:?} at {level} produced {mean}"
            );
        }
    }
}

#[test]
fn directional_pairs_transpose_without_row_reversal() {
    use Algorithm::*;
    let n = 41;
    let draw = |algorithm, transpose| {
        let pixels = (0..n * n)
            .flat_map(|i| {
                let (x, y) = (i % n, i / n);
                let (x, y) = if transpose { (y, x) } else { (x, y) };
                let v = (13 * x + 7 * y) as u8;
                [v, v, v, 255]
            })
            .collect::<Vec<_>>();
        let src = Source::new(n, n, n, n, &pixels);
        RenderRequest::production(
            &src,
            &Params {
                algorithm,
                serpentine: false,
                ..Default::default()
            },
            Output::Source,
        )
        .render()
        .unwrap()
        .px
    };
    for (a, b) in [(Horizontal, Vertical), (BayerHorizontal, BayerVertical)] {
        let rows = draw(a, false);
        let columns = draw(b, true);
        for i in 0..n * n {
            assert_eq!(rows[i], columns[(i % n) * n + i / n], "{a:?} at {i}");
        }
    }
}

#[test]
fn mosaics_use_one_mean_per_tile() {
    let n = 48;
    let draw = |algorithm, flipped: bool| {
        let rgba: Vec<_> = (0..n * n)
            .flat_map(|i| {
                let v = if (i % 2 == 0) ^ flipped { 30 } else { 190 };
                [v, v, v, 255]
            })
            .collect();
        let source = Source::new(n, n, n, n, &rgba);
        RenderRequest::production(
            &source,
            &Params {
                algorithm,
                size: 5.,
                ..Default::default()
            },
            Output::Source,
        )
        .render()
        .unwrap()
        .px
    };
    let mut looks = std::collections::HashSet::new();
    for &a in Group::Mosaic.members() {
        let px = draw(a, false);
        assert!(px == draw(a, true), "{a:?}");
        assert!(looks.insert(px), "{a:?} repeats another mosaic");
    }
}

#[test]
fn transparent_pixels_do_not_darken_mosaic_tiles() {
    let n = 32;
    let src = Source::new(
        n,
        n,
        n,
        n,
        &[255, 255, 255, 255, 0, 0, 0, 0].repeat(n * n / 2),
    );
    for &algorithm in Group::Mosaic.members() {
        let frame = RenderRequest::production(
            &src,
            &Params {
                algorithm,
                ..Default::default()
            },
            Output::Source,
        )
        .render()
        .unwrap();
        assert!(
            frame.px.as_chunks::<2>().0.iter().all(|pair| pair[1] == 0)
                && frame.px.iter().filter(|&&c| c == u32::MAX).count() >= n * n / 2 - n * n / 16,
            "{algorithm:?}"
        );
    }
}

#[test]
fn line_warp_depth_displaces_bands() {
    let src = solid(96, [64; 3]);
    let draw = |depth| {
        RenderRequest::production(
            &src,
            &Params {
                algorithm: Algorithm::LineWarp,
                size: 7.,
                depth,
                ..Default::default()
            },
            Output::Source,
        )
        .render()
        .unwrap()
        .px
    };
    for (depth, offset) in [(0., 0), (100., -3), (-100., 3)] {
        let frame = draw(depth);
        let rows: Vec<_> = (0..96)
            .step_by(6)
            .map(|y: i32| (y + offset).clamp(0, 95) as usize)
            .collect();
        for (i, &pixel) in frame.iter().enumerate() {
            assert_eq!(
                pixel == u32::MAX,
                rows.contains(&(i / 96)),
                "at {i}, depth {depth}"
            );
        }
    }
}

#[test]
fn directional_reference_masks() {
    use Algorithm::*;
    let rgba: Vec<u8> = (0..96)
        .flat_map(|i| {
            let v = (73 * i + 19 * i * i + 11 * (i / 12)) as u8;
            [v, v, v, 255]
        })
        .collect();
    let src = Source::new(12, 8, 12, 8, &rgba);
    for (algorithm, mod_weight, skip_distance, expected) in [
        (
            Dispersed,
            0.,
            2.,
            [0x324, 0x495, 0xb63, 0x449, 0xbec, 0xd1b, 0x692, 0xd5e],
        ),
        (
            Horizontal,
            0.,
            2.,
            [0x324, 0x28d, 0xb53, 0x852, 0xbba, 0x99a, 0xa92, 0xd5d],
        ),
        (
            Vertical,
            0.,
            2.,
            [0x314, 0x4e3, 0xa0d, 0x550, 0xaeb, 0xd9e, 0x211, 0xf6e],
        ),
        (
            GridDiffusion,
            0.,
            2.,
            [0x334, 0x6ef, 0xb5f, 0xd52, 0xbfb, 0xd9e, 0xa93, 0xf7f],
        ),
        (
            Horizontal,
            1.,
            2.,
            [0x76c, 0x79f, 0xff7, 0x8f6, 0xffe, 0xbbe, 0xfb6, 0xfff],
        ),
        (
            Horizontal,
            2.,
            2.,
            [0xffc, 0xfbf, 0xfff, 0x9fe, 0xffe, 0xffe, 0xffe, 0xfff],
        ),
        (
            Tilt,
            0.,
            2.,
            [0x324, 0x24d, 0xb53, 0x451, 0xbea, 0x596, 0xa94, 0xf1c],
        ),
        (
            Circuit,
            0.,
            2.,
            [0x314, 0x0c5, 0xf65, 0x014, 0xbee, 0xdab, 0x690, 0xb5e],
        ),
        (
            SkipNeighbours,
            0.,
            2.,
            [0x330, 0x20d, 0xf47, 0x850, 0xbe9, 0x59b, 0x612, 0xf1e],
        ),
        (
            SkipNeighbours,
            0.,
            4.,
            [0x304, 0x285, 0xf43, 0x850, 0xfeb, 0x58b, 0xa12, 0xf1e],
        ),
        (
            SkipNeighbours,
            0.,
            5.,
            [0x334, 0x285, 0xf41, 0x811, 0xbe8, 0xd0b, 0xe12, 0xf5e],
        ),
    ] {
        let frame = RenderRequest::production(
            &src,
            &Params {
                algorithm,
                shape: Shape {
                    mod_weight,
                    skip_distance,
                    ..Default::default()
                },
                ..Default::default()
            },
            Output::Source,
        )
        .render()
        .unwrap();
        let actual = frame
            .px
            .as_chunks::<12>()
            .0
            .iter()
            .map(|row| {
                row.iter()
                    .fold(0, |mask, &c| mask * 2 + i32::from(c == u32::MAX))
            })
            .collect::<Vec<_>>();
        assert_eq!(actual, expected, "{algorithm:?}");
    }
}

#[test]
fn bayer_lines_keep_the_first_site_black() {
    for level in [0, 32, 64, 96, 128, 160, 192, 224, 255] {
        let frame = RenderRequest::production(
            &solid(8, [level; 3]),
            &Params {
                algorithm: Algorithm::BayerHorizontal,
                ..Default::default()
            },
            Output::Source,
        )
        .render()
        .unwrap();
        for (i, &c) in frame.px.iter().enumerate() {
            let threshold = [256, 128, 32, 160, 192, 64, 224, 96][(i / 8) % 2 * 4 + i % 4];
            assert_eq!(c == u32::MAX, u16::from(level) >= threshold);
        }
    }
}

#[test]
fn mosaic_spots_reverse_at_mid_grey_and_brick_offsets_odd_rows() {
    use Algorithm::*;
    for level in [102, 153] {
        let src = solid(40, [level; 3]);
        for &algorithm in Group::Mosaic.members() {
            let f = RenderRequest::production(
                &src,
                &Params {
                    algorithm,
                    size: 9.,
                    ..Default::default()
                },
                Output::Source,
            )
            .render()
            .unwrap();
            let radius = if level == 102 { 4.84 } else { 4.16 };
            for (i, &pixel) in f.px.iter().enumerate() {
                let y = i / 40;
                let x = i % 40
                    + if algorithm == MosaicBrick && y >= 20 {
                        10
                    } else {
                        0
                    };
                let dx = (x % 20).abs_diff(10) as f64;
                let dy = (y % 20).abs_diff(10) as f64;
                let d = match algorithm {
                    MosaicSquare => dx.max(dy),
                    MosaicDiamond => dx + dy,
                    _ => dx.hypot(dy),
                };
                assert_eq!(
                    pixel == u32::MAX,
                    (d <= radius) ^ (level == 153),
                    "{algorithm:?} at {i}"
                );
            }
        }
    }
}

#[test]
fn modulation_weight_extends_both_grid_passes() {
    let n = 23;
    let src = solid(n, [55; 3]);
    let draw = |algorithm, mod_weight| {
        RenderRequest::production(
            &src,
            &Params {
                algorithm,
                shape: Shape {
                    mod_weight,
                    ..Default::default()
                },
                ..Default::default()
            },
            Output::Source,
        )
        .render()
        .unwrap()
        .px
    };
    let base = draw(Algorithm::Horizontal, 0.);
    for weight in [0.5, 1., 1.5, 2., 3.] {
        let mut expected = base.clone();
        for (i, &v) in base.iter().enumerate() {
            let x = i % n;
            if v == u32::MAX {
                let reach = weight as usize
                    + usize::from(weight % 1. > (x as f64 * 0.6180339887498949).fract());
                expected[i - x.min(reach)..=i].fill(v);
            }
        }
        assert_eq!(draw(Algorithm::Horizontal, weight), expected);
        let grid = draw(Algorithm::GridDiffusion, weight);
        for i in 0..n * n {
            assert_eq!(grid[i], expected[i].max(expected[i % n * n + i / n]));
        }
    }
}

#[test]
fn ordered_tiles_rotate_and_retain_their_thresholds() {
    let src = solid(16, [126; 3]);
    for &algorithm in Group::Ordered.members() {
        let draw = |rotate_tile, threshold| {
            RenderRequest::production(
                &src,
                &Params {
                    algorithm,
                    shape: Shape {
                        rotate_tile,
                        threshold,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                Output::Source,
            )
            .render()
            .unwrap()
            .px
        };
        let a = draw(0., 50.);
        let b = draw(1., 50.);
        let dark = draw(0., 75.);
        for i in 0..256 {
            assert_eq!(b[i], a[i % 16 * 16 + 15 - i / 16], "{algorithm:?}");
            assert!(dark[i] <= a[i]);
        }
    }
}

#[test]
fn xerox_grain_threshold_matches_power_curve() {
    let rgba: Vec<_> = (0..=255u8).flat_map(|v| [v, v, v, 255]).collect();
    let src = Source::new(256, 1, 256, 1, &rgba);
    for threshold in [25., 50., 75.] {
        let f = RenderRequest::production(
            &src,
            &Params {
                algorithm: Algorithm::XeroxGrain,
                shape: Shape {
                    threshold,
                    ..Default::default()
                },
                ..Default::default()
            },
            Output::Source,
        )
        .render()
        .unwrap();
        for (x, pixel) in f.px.iter().enumerate() {
            assert_eq!(
                *pixel == u32::MAX,
                (x as f64 / 255.).powf(0.6) >= threshold / 100.
            );
        }
    }
}

#[test]
fn crossed_beams_take_the_brighter_pass_and_union_the_plates() {
    let src = solid(64, [94, 140, 185]);
    for mode in [Mode::Tonal, Mode::Rgb, Mode::Cmyk] {
        let render = |beam_axis| {
            RenderRequest::production(
                &src,
                &Params {
                    algorithm: Algorithm::BeamModulation,
                    mode,
                    shape: Shape {
                        beam_axis,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                Output::Source,
            )
            .render()
            .unwrap()
        };
        let (a, b, c) = (render(1.), render(2.), render(3.));
        assert!(a.px != b.px);
        for i in 0..64 * 64 {
            if let Some(m) = &c.masks {
                assert_eq!(
                    m[i],
                    a.masks.as_ref().unwrap()[i] | b.masks.as_ref().unwrap()[i]
                );
            } else {
                let (u, v) = (unpack(a.px[i]), unpack(b.px[i]));
                assert_eq!(unpack(c.px[i]), std::array::from_fn(|k| u[k].max(v[k])));
            }
        }
    }
}
