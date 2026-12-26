use halfgrain::engine::{RenderRequest, Source, unpack};
use halfgrain::files;
use halfgrain::params::*;

fn ramp(w: usize, h: usize) -> Source {
    let px: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let v = ((i % w) as f64 / w as f64 * 255.0) as u8;
            [v, v, v, 255]
        })
        .collect();
    Source::new(w, h, w, h, &px)
}
fn plain() -> Params {
    Params {
        size: 2.0,
        sharpen: 0.0,
        inks: 1,
        highlights: [255; 3],
        background: [0; 3],
        ..Params::default()
    }
}

#[test]
fn coverage_matches_tone() {
    let src = ramp(400, 300);
    for &algorithm in Algorithm::ALL {
        if matches!(
            algorithm.group(),
            Group::Mosaic | Group::Ordered | Group::Beam | Group::Screens | Group::Glyph
        ) || matches!(
            algorithm,
            Algorithm::Text
                | Algorithm::Atkinson
                | Algorithm::GridDiffusion
                | Algorithm::XeroxGrain
                | Algorithm::Tilt
                | Algorithm::Circuit
                | Algorithm::LineWarp
        ) {
            continue;
        }
        let f = RenderRequest::production(
            &src,
            &Params {
                shape: Shape {
                    contrast: 0.,
                    ..Shape::default()
                },
                algorithm,
                ..plain()
            },
            Output::Source,
        )
        .render()
        .unwrap();
        for (half, expected) in [(0, 0.25), (1, 0.75)] {
            let lit =
                f.px.iter()
                    .enumerate()
                    .filter(|(i, p)| (i % 400) / 200 == half && unpack(**p)[0] > 127)
                    .count();
            let got = lit as f64 / 60_000.0;
            assert!(
                (got - expected).abs() < 0.05,
                "{algorithm:?} half {half}: {got:.3}"
            );
        }
    }
}

#[test]
fn every_pattern_works_in_every_mode_and_awkward_size() {
    for (w, h) in [(1, 1), (1, 40), (37, 2), (61, 43)] {
        let src = std::sync::Arc::new(ramp(w, h));
        for &algorithm in Algorithm::ALL {
            for (mode, _) in Mode::ALL {
                for size in [1.0, 7.5, 25.0] {
                    let p = Params {
                        algorithm,
                        mode,
                        size,
                        noise: 40.0,
                        bleed: 30.0,
                        round_dots: true,
                        hue: 45.,
                        saturation: -25.,
                        ..Params::default()
                    };
                    let f = RenderRequest::production(
                        &src,
                        &p,
                        Output::Custom {
                            width: w * 2,
                            height: h * 2,
                        },
                    )
                    .render()
                    .unwrap();
                    assert_eq!((f.width, f.height, f.px.len()), (w * 2, h * 2, w * h * 4));
                    let v = RenderRequest::preview(
                        &src,
                        &p,
                        halfgrain::engine::Quality::Standard,
                        usize::MAX,
                    )
                    .render()
                    .unwrap();
                    assert_eq!(v.px.len(), v.width * v.height);
                }
            }
        }
    }
}

#[test]
fn indexed_output_uses_only_active_print_colours() {
    let mut palette = vec![
        Swatch::new([0; 3]),
        Swatch::new([40; 3]),
        Swatch::new([180; 3]),
        Swatch::new([255; 3]),
    ];
    palette[2].off = true;
    palette[3].print = [1, 2, 3];
    let allowed: Vec<Rgb> = palette.iter().filter(|s| !s.off).map(|s| s.print).collect();
    let p = Params {
        mode: Mode::Indexed,
        palette: Some(palette),
        ..plain()
    };
    assert!(
        RenderRequest::production(&ramp(120, 80), &p, Output::Source)
            .render()
            .unwrap()
            .px
            .iter()
            .all(|c| allowed.contains(&unpack(*c)))
    );
}

#[test]
fn transparency_and_files_survive() {
    let dir = std::env::temp_dir().join(format!("halfgrain-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let px: Vec<u8> = (0..100 * 60)
        .flat_map(|i| {
            if i % 100 < 50 {
                [0, 0, 0, 0]
            } else {
                [200, 90, 40, 255]
            }
        })
        .collect();
    let src = Source::new(100, 60, 100, 60, &px);
    let file = dir.join("a.png");
    let src = std::sync::Arc::new(src);
    let p = Params {
        output: Output::Custom {
            width: 300,
            height: 180,
        },
        ..Default::default()
    };
    files::export_batch(
        &[(src.clone(), files::ExportKind::Image(file.clone()), p)],
        |_| {},
    )
    .unwrap();
    let back = files::open(&file).unwrap();
    assert_eq!(back.source.size(), (300, 180));
    assert_eq!(back.view.get_pixel(10, 10).0[3], 0);
    assert_eq!(back.view.get_pixel(290, 10).0[3], 255);

    let p = Params {
        mode: Mode::Cmyk,
        output: Output::Source,
        ..Default::default()
    };
    let kind = files::ExportKind::Layers {
        dir: dir.clone(),
        stem: "p".into(),
    };
    let layers = files::export_batch(&[(src, kind, p)], |_| {}).unwrap();
    assert_eq!(layers.len(), 4);
    for path in &layers {
        let img = files::open(path).unwrap().view;
        let inked: std::collections::HashSet<_> = img
            .pixels()
            .filter(|p| p.0[3] != 0)
            .map(|p| [p.0[0], p.0[1], p.0[2]])
            .collect();
        assert!(inked.len() <= 1, "{}: {inked:?}", path.display());
    }
    {
        let p = Params {
            size: 7.,
            alpha_mode: AlphaMode::Dither,
            ..plain()
        };
        files::save_params(&dir.join("s.json"), &p).unwrap();
        assert_eq!(files::load_params(&dir.join("s.json")).unwrap(), p);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn source_hue_and_saturation_change_colour_and_desaturate_to_grey() {
    let px: Vec<u8> = (0..64 * 64)
        .flat_map(|i| [(i % 64 * 4) as u8, (i / 64 * 4) as u8, 120, 255])
        .collect();
    let src = Source::new(64, 64, 64, 64, &px);
    let mut seen = std::collections::HashSet::new();
    for (hue, saturation) in [(0., 0.), (90., 0.), (0., 60.), (0., -100.)] {
        let p = Params {
            mode: Mode::Rgb,
            levels: 6,
            hue,
            saturation,
            ..plain()
        };
        let json = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Params>(&json).unwrap(), p);
        assert!(
            seen.insert(
                RenderRequest::production(&src, &p, Output::Source)
                    .render()
                    .unwrap()
                    .px
            ),
            "{hue} {saturation}"
        );
        if saturation == -100. {
            for c in halfgrain::engine::extract_palette(&src, &p, 8) {
                assert!(
                    c.iter().max().unwrap() - c.iter().min().unwrap() <= 1,
                    "{c:?}"
                );
            }
        }
    }
}

#[test]
fn preview_quality_changes_detail_but_not_geometry() {
    use halfgrain::engine::Quality;
    let src = std::sync::Arc::new(ramp(3400, 1800));
    for algorithm in [Algorithm::Dots45, Algorithm::FloydSteinberg] {
        let p = Params {
            algorithm,
            size: 4.,
            output: halfgrain::params::Output::Source,
            ..plain()
        };
        let mut last = 0;
        for q in Quality::ALL {
            let v = RenderRequest::preview(&src, &p, q, usize::MAX)
                .render()
                .unwrap();
            assert_eq!(v.cover, (3400, 1800));
            assert!(v.px.len() >= last, "{q:?}");
            last = v.px.len();
            if q == Quality::Full {
                assert_eq!(
                    v.px,
                    RenderRequest::production(&src, &p, p.output)
                        .render()
                        .unwrap()
                        .px
                );
            }
            let small = RenderRequest::preview(&src, &p, q, 500).render().unwrap();
            assert!(small.width.max(small.height) <= 500);
        }
    }
}

fn sample() -> halfgrain::files::Picture {
    halfgrain::files::open(std::path::Path::new("assets/sample.jpg")).unwrap()
}

#[test]
fn a_vivid_object_survives_a_tiny_palette() {
    let pic = sample();
    let p = Params {
        mode: Mode::Rgb,
        ..Params::default()
    };
    let found = halfgrain::engine::extract_palette(&pic.source, &p, 4);
    assert!(
        found.iter().any(|c| c[0] > 200 && c[1] < 120 && c[2] < 110),
        "{found:?}"
    );
}

#[test]
fn preview_honours_locked_colours() {
    let pic = sample();
    let brand = [1, 2, 250];
    let p = Params {
        mode: Mode::Indexed,
        locked: vec![brand],
        ..Params::default()
    };
    let full = RenderRequest::preview(
        &pic.source,
        &p,
        halfgrain::engine::Quality::Standard,
        usize::MAX,
    )
    .render()
    .unwrap();
    assert!(full.palette.unwrap().iter().any(|s| s.source == brand));
}

#[test]
fn small_vivid_details_get_an_ink() {
    let mut img = image::open("assets/sample.jpg").unwrap().to_rgb8();
    let (w, h) = img.dimensions();
    let side = (f64::from(w * h) * 0.001).sqrt() as u32;
    for (x, y) in (0..side).flat_map(|x| (0..side).map(move |y| (x, y))) {
        img.put_pixel(x + 40, y + h / 2, image::Rgb([0, 60, 255]));
    }
    let mut data = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut data, image::ImageFormat::Png)
        .unwrap();
    let pic = files::open_bytes(data.get_ref()).unwrap();
    let p = Params {
        mode: Mode::Rgb,
        ..Params::default()
    };
    let found = halfgrain::engine::extract_palette(&pic.source, &p, 16);
    assert!(found.iter().any(|c| c[2] > 200 && c[0] < 60), "{found:?}");
}

#[test]
fn coverage_counts_visible_ink() {
    use halfgrain::engine::coverage;
    let px: Vec<u8> = (0..80 * 40)
        .flat_map(|i| [0, 0, 0, if i % 80 < 40 { 0 } else { 255 }])
        .collect();
    let src = Source::new(80, 40, 80, 40, &px);
    let c = coverage(
        &RenderRequest::production(&src, &plain(), Output::Source)
            .render()
            .unwrap(),
    );
    assert_eq!((c.len(), c[0].share), (1, 1.));
    let p = Params {
        mode: Mode::Cmyk,
        ..plain()
    };
    let c = coverage(
        &RenderRequest::production(&src, &p, Output::Source)
            .render()
            .unwrap(),
    );
    let shares: Vec<_> = c.iter().map(|c| (c.plate.unwrap(), c.share)).collect();
    assert_eq!(
        shares,
        [("cyan", 0.), ("magenta", 0.), ("yellow", 0.), ("black", 1.)]
    );
    let c = coverage(
        &RenderRequest::production(&ramp(400, 200), &plain(), Output::Source)
            .render()
            .unwrap(),
    );
    assert!((c.iter().map(|c| c.share).sum::<f64>() - 1.).abs() < 1e-9);
}

#[test]
fn rgb_line_warp_coverage_preserves_every_colour_and_weights_alpha() {
    use halfgrain::engine::{Quality, coverage};
    use std::sync::Arc;

    // One black band, then the same 1,023 inks at two different opacities.
    // With no displacement, Line warp draws one sampled row in every four.
    let (w, h) = (1024, 192);
    let pixels: Vec<_> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let alpha = if x == 0 {
                0
            } else if (64..128).contains(&y) {
                128
            } else {
                255
            };
            if y < 64 {
                [0, 0, 0, alpha]
            } else {
                [x as u8, (x >> 8) as u8, 17, alpha]
            }
        })
        .collect();
    let src = Arc::new(Source::new(w, h, w, h, &pixels));
    let p = Params {
        mode: Mode::Rgb,
        algorithm: Algorithm::LineWarp,
        depth: 0.,
        ..Default::default()
    };
    let preview = RenderRequest::preview(&src, &p, Quality::Standard, 2048)
        .render()
        .unwrap();
    let counts = &preview.coverage;
    assert_eq!(counts.len(), w);
    assert_eq!(counts[0].ink, [0; 3]);
    let total = 64. * (255. + 128. + 255.);
    assert_eq!(counts[0].share, (64. * 255. + 48. * (128. + 255.)) / total);
    let share = 16. * (128. + 255.) / (total * (w - 1) as f64);
    let mut inks: Vec<_> = (1..w).map(|x| [x as u8, (x >> 8) as u8, 17]).collect();
    let luma = |[r, g, b]: Rgb| 0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64;
    inks.sort_by(|a, b| luma(*a).total_cmp(&luma(*b)).then(a.cmp(b)));
    for (count, ink) in counts[1..].iter().zip(inks) {
        assert_eq!((count.ink, count.share, count.plate), (ink, share, None));
    }
    assert_eq!(coverage(&preview), *counts);
}

fn shaped(algorithm: Algorithm, edit: impl Fn(&mut Shape)) -> Params {
    let mut p = Params {
        algorithm,
        size: 5.,
        ..Params::default()
    };
    edit(&mut p.shape);
    p
}

#[test]
fn inactive_shape_controls_have_no_effect_on_the_print() {
    let rgba: Vec<_> = (0..128 * 128)
        .flat_map(|i| [(i / 64) as u8, i as u8, (i % 113) as u8, 255])
        .collect();
    let ramp = Source::new(128, 128, 128, 128, &rgba);
    let small = sample().source.proxy_to(128);
    for src in [ramp, small].map(std::sync::Arc::new).iter() {
        let draw = |p: &Params| {
            RenderRequest::preview(src, p, halfgrain::engine::Quality::Full, 128)
                .render()
                .unwrap()
                .px
        };
        for mode in [Mode::Tonal, Mode::Rgb, Mode::Indexed, Mode::Cmyk] {
            for cell_sampling in [false, true] {
                let mut p = Params {
                    algorithm: Algorithm::Stochastic,
                    mode,
                    cell_sampling,
                    ..Default::default()
                };
                let calibrated = draw(&p);
                p.shape.calibrate = 0.;
                assert_eq!(
                    draw(&p) == calibrated,
                    matches!(mode, Mode::Rgb | Mode::Indexed),
                    "{mode:?} cell={cell_sampling}"
                );
                p.algorithm = Algorithm::Circle;
                for hex in [0., 1.] {
                    p.shape.hex = hex;
                    p.shape.row_shift = 0.;
                    let aligned = draw(&p);
                    p.shape.row_shift = 31.;
                    assert_eq!(
                        draw(&p) == aligned,
                        hex == 1.,
                        "{mode:?} cell={cell_sampling} hex={hex}"
                    );
                }
            }
        }
    }
}

#[test]
fn every_shape_control_changes_its_pattern_and_no_other() {
    let pic = sample();
    let src = pic.source.proxy_to(160);
    let (w, h) = src.raster_size();
    let px: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let [r, g, b, _] = src.rgba8(i % w, i / w);
            [r, g, b, 255]
        })
        .collect();
    let src = Source::new(w, h, w, h, &px);
    let draw = |p: &Params| {
        RenderRequest::production(&src, p, Output::Source)
            .render()
            .unwrap()
            .px
    };
    let mut failures = vec![];
    for &a in Algorithm::ALL {
        let mut base = shaped(a, |s| (s.sway, s.grain) = (30., 30.));
        base.mode = Mode::Cmyk;
        if a == Algorithm::Teletext {
            base.shape.glyph_gap = 25.;
        }
        let plain = draw(&base);
        for c in halfgrain::params::CONTROLS {
            let mut p = base.clone();
            let v = c.value(&mut p.shape);
            *v = match c.id {
                "angle_y" => 37.,
                "glyph_fill" => 20.,
                "calibrate" | "glyph_dither" | "glyph_rain" => 0.,
                "glyph_font" => 6.,
                _ => ((*v + c.max) / 2.).round(),
            };
            let shown = a.controls(true).any(|s| s.id == c.id);
            if (draw(&p) != plain) != shown {
                failures.push((a, c.id, shown));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn contour_density_limit_leaves_gentle_gradients_and_transparent_edges_alone() {
    let rgba: Vec<_> = (0..256 * 32)
        .flat_map(|i| {
            let v = (i % 256) as u8;
            if (100..145).contains(&v) {
                [255, 0, 0, 0]
            } else {
                [v, v, v, 255]
            }
        })
        .collect();
    let source = Source::new(256, 32, 256, 32, &rgba);
    let mut p = Params {
        algorithm: Algorithm::Contour,
        size: 1.,
        depth: 40.,
        ..Default::default()
    };
    let draw = |p: &Params| {
        RenderRequest::production(&source, p, Output::Source)
            .render()
            .unwrap()
            .px
    };
    let original = draw(&p);
    p.shape.density_limit = 1.;
    assert!(original == draw(&p));
}

#[test]
fn ripple_rings_follow_their_centre() {
    let src = Source::new(200, 200, 200, 200, &[128; 200 * 200 * 4].map(|v: u8| v));
    let f = RenderRequest::production(
        &src,
        &shaped(Algorithm::Ripple, |s| {
            (s.centre_x, s.centre_y) = (-20., 10.)
        }),
        Output::Source,
    )
    .render()
    .unwrap();
    for d in 0..55 {
        for e in 0..55 {
            let at = |x: usize, y: usize| f.px[y * 200 + x] & 0xffffff;
            assert_eq!(at(60 + d, 120 + e), at(59 - d, 119 - e));
        }
    }
}

#[test]
fn grain_touch_clusters_without_changing_density_or_flickering() {
    let flat = |tone: u8, cluster: f64, time: f64| {
        let rgba = [tone, tone, tone, 255].repeat(256 * 256);
        let src = Source::new(256, 256, 256, 256, &rgba);
        let mut p = Params {
            algorithm: Algorithm::GrainTouch,
            size: 2.,
            time,
            ..Default::default()
        };
        p.shape.cluster = cluster;
        let frame = RenderRequest::production(&src, &p, Output::Auto)
            .render()
            .unwrap();
        let ink: Vec<_> = frame.px.iter().map(|&v| v == 0xff000000).collect();
        let density = ink.iter().filter(|&&v| v).count() as f64 / ink.len() as f64;
        assert!((density - (1. - f64::from(tone) / 255.)).abs() < 0.001);
        ink
    };
    let fine = flat(128, 0., 0.);
    let coarse = flat(128, 100., 0.);
    let changes = |px: &[bool]| px.windows(2).filter(|pair| pair[0] != pair[1]).count();
    assert!(changes(&coarse) < changes(&fine));
    assert!(coarse == flat(128, 100., 1.5));
    let pale = flat(218, 100., 0.);
    assert!(pale.iter().zip(coarse).all(|(&a, b)| !a || b));
}

#[test]
fn grain_touch_uses_independent_grain_for_each_overprint_plate() {
    let src = Source::new(160, 160, 160, 160, &[128, 128, 128, 255].repeat(160 * 160));
    let grain = Params {
        algorithm: Algorithm::GrainTouch,
        ..Default::default()
    };
    let mut p = Params {
        mode: Mode::Overprint,
        ..grain.clone()
    };
    assert!(p.add_ink() && p.add_ink());
    for i in 1..4 {
        p.set_pattern_for(i, false, &grain);
    }
    let masks = RenderRequest::production(&src, &p, Output::Source)
        .render()
        .unwrap()
        .masks
        .unwrap();
    // At half tone the sixteen possible overlaps should be equally likely.
    for mask in 0..16 {
        let count = masks.iter().filter(|m| **m == mask).count();
        let fraction = count as f64 / masks.len() as f64;
        assert!((fraction - 1. / 16.).abs() < 0.02, "{mask}: {fraction}");
    }
}

#[test]
fn xerox_keeps_clean_paper_and_tracks_tone() {
    let dark = |v: u8, p: &Params| {
        let src = Source::new(160, 160, 160, 160, &[v, v, v, 255].repeat(160 * 160));
        let f = RenderRequest::production(&src, p, Output::Source)
            .render()
            .unwrap();
        f.px.iter().filter(|v| **v & 0xffffff == 0).count() as f64 / f.px.len() as f64
    };
    let p = shaped(Algorithm::Xerox, |_| {});
    assert_eq!((dark(255, &p), dark(0, &p)), (0., 1.));
    let even = shaped(Algorithm::Xerox, |s| s.contrast = 0.);
    for v in [40, 100, 180] {
        let want = 1. - f64::from(v) / 255.;
        assert!((dark(v, &even) - want).abs() < 0.01, "{v}");
    }
    let more = shaped(Algorithm::Xerox, |s| s.toner = 40.);
    assert!(dark(140, &more) > dark(140, &p) + 0.1);
}
