use super::*;
use crate::files::{ExportKind, export_batch};

fn source(w: usize, h: usize) -> Arc<Source> {
    let bytes: Vec<_> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [
                (x * 7 + y) as u8,
                (x + 11 * y) as u8,
                (x ^ y) as u8,
                [0, 99, 255, 255, 255][i % 5],
            ]
        })
        .collect();
    Arc::new(Source::new(w, h, w, h, &bytes))
}

#[test]
fn preview_pixels_match_decoded_png_at_native_and_limited_texture_sizes() {
    let src = source(127, 83);
    let mut ctx = RenderContext::default();
    for (mode, name) in Mode::ALL {
        let p = Params {
            algorithm: match mode {
                Mode::Tonal => Algorithm::FloydSteinberg,
                Mode::Indexed => Algorithm::Bayer4,
                Mode::Rgb => Algorithm::Dots45,
                Mode::Cmyk | Mode::Overprint => Algorithm::RoundDot,
            },
            mode,
            output: Output::Custom {
                width: 157,
                height: 103,
            },
            size: 3.,
            angle: 17.,
            ..Default::default()
        };
        let path =
            std::env::temp_dir().join(format!("hg-preview-{}-{name}.png", std::process::id()));
        export_batch(
            &[(src.clone(), ExportKind::Image(path.clone()), p.clone())],
            |_| {},
        )
        .unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let png = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(png.dimensions(), (157, 103));
        for (quality, limit) in Quality::ALL
            .into_iter()
            .map(|q| (q, 2048))
            .chain([(Quality::Full, 47)])
        {
            let frame = ctx
                .render(RenderRequest::preview(&src, &p, quality, limit))
                .unwrap();
            assert_eq!(frame.cover, (157, 103));
            assert_eq!(
                (frame.width, frame.height),
                if limit == 47 { (47, 31) } else { (157, 103) }
            );
            for (i, px) in frame.px.iter().enumerate() {
                let x = (2 * (i % frame.width) + 1) * 157 / (2 * frame.width);
                let y = (2 * (i / frame.width) + 1) * 103 / (2 * frame.height);
                assert_eq!(
                    px.to_le_bytes(),
                    png.get_pixel(x as u32, y as u32).0,
                    "{name} {quality:?} at {x},{y}"
                );
            }
        }
    }
}

#[test]
fn indexed_slider_cache_tracks_ink_edits_and_image_adjustments() {
    let src = source(97, 63);
    let mut ctx = RenderContext::default();
    let mut p = Params {
        mode: Mode::Indexed,
        algorithm: Algorithm::Bayer4,
        colours: 6,
        ..Default::default()
    };
    for step in 0..7 {
        match step {
            0 => (),
            1 => p.spread = 21.,
            2 => p.locked.push([219, 51, 87]),
            3 => p.disabled_inks.push([219, 51, 87]),
            4 => p.colours = 4,
            5 => p.hue = 82.,
            _ => p.disabled_inks.clear(),
        }
        let preview = ctx
            .render(RenderRequest::preview(&src, &p, Quality::Full, 2048))
            .unwrap();
        let saved = RenderRequest::production(&src, &p, p.output)
            .render()
            .unwrap();
        assert_eq!(preview.palette, saved.palette, "step {step}");
        assert!(preview.px == saved.px, "step {step}");
    }
}

#[test]
fn warm_image_adjustments_match_fresh_pixels_and_automatic_inks() {
    let source = source(97, 63);
    for mode in [Mode::Tonal, Mode::Indexed, Mode::Rgb] {
        let mut context = RenderContext::default();
        let base = Params {
            algorithm: Algorithm::Bayer4,
            mode,
            colours: 6,
            ..Default::default()
        };
        let render = |ctx: &mut RenderContext, p: &Params| {
            ctx.render(RenderRequest::preview(&source, p, Quality::Draft, 2048))
                .unwrap()
        };
        let original = render(&mut context, &base);
        for (hue, saturation, blur) in [
            (0., -80., 0.),
            (0., 0., 0.),
            (120., 0., 0.),
            (0., 0., 0.),
            (0., 0., 80.),
            (0., 0., 0.),
        ] {
            let p = Params {
                hue,
                saturation,
                blur,
                ..base.clone()
            };
            let warm = render(&mut context, &p);
            let fresh = render(&mut RenderContext::default(), &p);
            let changed = blur != 0. || (mode != Mode::Tonal && (hue != 0. || saturation != 0.));
            assert!(warm.px == fresh.px, "{mode:?} {hue} {saturation} {blur}");
            assert_eq!(warm.palette, fresh.palette);
            assert_eq!(
                warm.px != original.px,
                changed,
                "{mode:?} {hue} {saturation} {blur}"
            );
            if mode == Mode::Indexed {
                assert!(warm.palette.is_some());
                assert_eq!(warm.palette != original.palette, changed);
            }
        }
    }
}

#[test]
fn proxy_quality_changes_keep_the_expected_raster_and_alpha() {
    let src = source(3401, 73);
    let mut ctx = RenderContext::default();
    ctx.set_proxy(&src, &Arc::new(src.proxy()));
    let p = Params {
        algorithm: Algorithm::Bayer4,
        mode: Mode::Rgb,
        output: Output::Source,
        size: 1.,
        ..Default::default()
    };
    for (quality, expected) in [
        (Quality::Draft, 809901007),
        (Quality::Standard, 4084503487),
        (Quality::High, 1044615828),
        (Quality::Full, 1829633184),
        (Quality::Draft, 809901007),
    ] {
        let f = ctx
            .render(RenderRequest::preview(&src, &p, quality, 4096))
            .unwrap();
        assert_eq!(f.cover, (3401, 73));
        let mut hash = crc32fast::Hasher::new();
        for pixel in f.px {
            hash.update(&pixel.to_le_bytes());
        }
        assert_eq!(hash.finalize(), expected, "{quality:?}");
    }
}

#[test]
fn standard_halftone_angle_sweep_preserves_pixels() {
    let src = source(2560, 1440);
    let mut ctx = RenderContext::default();
    let mut hash = crc32fast::Hasher::new();
    for (angle, stretch, row_shift, hex) in [
        (1., 0., 0., 0.),
        (17., 34., 0., 0.),
        (33., -30., 27., 0.),
        (-23., 14., 0., 1.),
    ] {
        let p = Params {
            algorithm: Algorithm::Dots45,
            mode: Mode::Tonal,
            output: Output::Source,
            size: 3.,
            angle,
            shape: Shape {
                stretch,
                row_shift,
                hex,
                ..Default::default()
            },
            ..Default::default()
        };
        let frame = ctx
            .render(RenderRequest::preview(&src, &p, Quality::Standard, 8192))
            .unwrap();
        hash.update(&(frame.width as u32).to_le_bytes());
        hash.update(&(frame.height as u32).to_le_bytes());
        for px in frame.px {
            hash.update(&px.to_le_bytes());
        }
    }
    assert_eq!(hash.finalize(), 1_139_881_855);
}
