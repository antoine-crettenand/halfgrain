use halfgrain::{engine::*, files, params::*};
use image::{DynamicImage, ImageBuffer, Rgba};
use std::path::PathBuf;

struct Scratch(PathBuf);
impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("halfgrain-{}-{name}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn source(w: usize, h: usize, f: impl Fn(usize) -> [u8; 4]) -> Source {
    Source::new(w, h, w, h, &(0..w * h).flat_map(f).collect::<Vec<_>>())
}
#[test]
fn image_edits_in_a_cached_full_preview_match_fresh_exports() {
    let src = std::sync::Arc::new(source(96, 80, |i| {
        [i as u8, (i / 32) as u8, (i * 7) as u8, (i * 3) as u8]
    }));
    let mut ctx = RenderContext::default();
    let mut p = Params {
        output: Output::Source,
        ..Default::default()
    };
    let mut check = |p: &Params| {
        let preview = ctx
            .render(RenderRequest::preview(&src, p, Quality::Full, 2048))
            .unwrap();
        let export = RenderRequest::production(&src, p, p.output)
            .render()
            .unwrap();
        assert!(
            preview.px == export.px,
            "image adjustments differ for {p:?}"
        );
    };
    check(&p);
    p.black = 24.;
    p.mid = 100.;
    p.white = 225.;
    check(&p);
    p.out_low = 12.;
    p.out_high = 180.;
    check(&p);
    p.invert = true;
    check(&p);
    p.sharpen = 70.;
    check(&p);
    p.radius = 99.;
    check(&p);
    p.blur = 90.;
    check(&p);
    p.noise = -70.;
    check(&p);
    p.linear_filters = false;
    check(&p);
    p.noise = 40.;
    check(&p);
    p.alpha_mode = AlphaMode::Threshold;
    check(&p);
    p.alpha_threshold = 75.;
    check(&p);
    p.alpha_mode = AlphaMode::Dither;
    check(&p);
    check(&Params {
        output: Output::Source,
        ..Default::default()
    });
}

#[test]
fn white_stays_paper_and_black_stays_ink() {
    for v in [0, 255] {
        let s = source(512, 512, |_| [v, v, v, 255]);
        let f = RenderRequest::production(&s, &Params::default(), Output::Source)
            .render()
            .unwrap();
        assert!(f.px.iter().all(|c| unpack(*c) == [v; 3]));
        let f = RenderRequest::production(
            &s,
            &Params {
                mode: Mode::Cmyk,
                knockout: true,
                ..Default::default()
            },
            Output::Source,
        )
        .render()
        .unwrap();
        assert!(
            f.masks
                .unwrap()
                .iter()
                .all(|&m| m == if v == 0 { 8 } else { 0 })
        );
        if v == 255 {
            assert!(f.px.iter().all(|&c| c == 0));
        }
    }
}
#[test]
fn transparent_rgb_never_leaks() {
    for algorithm in [
        Algorithm::FloydSteinberg,
        Algorithm::Circle,
        Algorithm::Bayer4,
    ] {
        for size in [1., 2.] {
            let p = Params {
                algorithm,
                size,
                blur: 4.,
                sharpen: 15.,
                noise: -20.,
                ..Default::default()
            };
            let run = |v| {
                RenderRequest::production(
                    &source(64, 32, |i| {
                        if i % 3 == 0 {
                            [v, v, v, 0]
                        } else {
                            [100, 100, 100, 255]
                        }
                    }),
                    &p,
                    Output::Source,
                )
                .render()
                .unwrap()
                .px
            };
            assert_eq!(run(0), run(230));
        }
    }
    let run = |v| {
        RenderRequest::production(
            &source(2, 1, |i| {
                if i == 0 {
                    [v, v, v, 0]
                } else {
                    [100, 100, 100, 255]
                }
            }),
            &Params::default(),
            Output::Source,
        )
        .render()
        .unwrap()
        .px
    };
    assert_eq!(run(0), run(120));
}
#[test]
fn alpha_modes_and_determinism() {
    let s = source(256, 1, |i| [0, 0, 0, i as u8]);
    let alpha = |alpha_mode| {
        RenderRequest::production(
            &s,
            &Params {
                alpha_mode,
                ..Default::default()
            },
            Output::Source,
        )
        .render()
        .unwrap()
        .px
        .into_iter()
        .map(|v| (v >> 24) as u8)
        .collect::<Vec<_>>()
    };
    assert_eq!(alpha(AlphaMode::Preserve), (0..=255).collect::<Vec<_>>());
    assert_eq!(
        alpha(AlphaMode::Threshold),
        [vec![0; 128], vec![255; 128]].concat()
    );
    let d = alpha(AlphaMode::Dither);
    assert_eq!(d, alpha(AlphaMode::Dither));
    assert!(d.iter().all(|&v| v == 0 || v == 255));
}
#[test]
fn one_dimensional_images_keep_both_ends() {
    for (w, h) in [(64, 1), (1, 64)] {
        let s = source(w, h, |i| if i < 32 { [0, 0, 0, 255] } else { [255; 4] });
        let f = RenderRequest::production(
            &s,
            &Params {
                algorithm: Algorithm::Circle,
                ..Default::default()
            },
            Output::Source,
        )
        .render()
        .unwrap();
        assert!(
            f.px.iter()
                .enumerate()
                .all(|(i, c)| unpack(*c) == [if i < 32 { 0 } else { 255 }; 3])
        );
    }
}
#[test]
fn keep_high_precision_source_and_original_resolution() {
    let img = ImageBuffer::from_fn(2000, 32, |x, _| {
        Rgba([if x % 2 == 0 { 0u16 } else { 65535 }; 4])
    });
    let mut img = img;
    for pixel in img.pixels_mut() {
        pixel[3] = 65535;
    }
    let mut data = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgba16(img)
        .write_to(&mut data, image::ImageFormat::Png)
        .unwrap();
    let pic = files::open_bytes(data.get_ref()).unwrap();
    assert_eq!(
        (pic.proxy.raster_size().0, pic.source.raster_size().0),
        (1600, 2000)
    );
    let p = Params {
        algorithm: Algorithm::Circle,
        ..Default::default()
    };
    assert!(
        RenderRequest::production(&pic.proxy, &p, Output::Source)
            .render()
            .is_err()
    );
    let f = RenderRequest::production(&pic.source, &p, Output::Source)
        .render()
        .unwrap();
    assert!(
        f.px.iter()
            .enumerate()
            .all(|(i, c)| unpack(*c) == [if i % 2 == 0 { 0 } else { 255 }; 3])
    );
    let img = ImageBuffer::from_fn(2, 1, |x, _| Rgba([20000 + x as u16, 0, 0, 65535]));
    let mut data = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgba16(img)
        .write_to(&mut data, image::ImageFormat::Png)
        .unwrap();
    let pic = files::open_bytes(data.get_ref()).unwrap();
    assert!(pic.source.rgb_at(0, 0)[0] < pic.source.rgb_at(1, 0)[0]);
}
#[test]
fn single_ink_density_and_proof() {
    let s = std::sync::Arc::new(source(32, 32, |_| [128, 128, 128, 255]));
    let mut last = 0;
    for amount in [0., 50., 100.] {
        let p = Params {
            output: Output::Custom {
                width: s.size().0 * 4,
                height: s.size().1 * 4,
            },
            highlights_amount: amount,
            round_dots: true,
            ..Default::default()
        };
        let f = RenderRequest::production(&s, &p, p.output)
            .render()
            .unwrap();
        let ink = f.px.iter().filter(|&&c| unpack(c) == [0; 3]).count();
        if amount > 0. {
            assert!(ink > last);
        }
        last = ink;
        let dir = Scratch::new(&format!("proof-{amount}"));
        let path = dir.0.join("proof.png");
        files::export_batch(
            &[(s.clone(), files::ExportKind::Image(path.clone()), p)],
            |_| {},
        )
        .unwrap();
        assert_eq!(
            image::open(path).unwrap().into_rgba8().into_raw(),
            f.px.iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<_>>()
        );
    }
}
#[test]
fn strict_size_checks() {
    let s = Source::new(10000, 6000, 1, 1, &[0; 4]);
    let p = Params::default();
    assert!(
        layout(
            &s,
            &p,
            Output::Custom {
                width: 20000,
                height: 12000
            }
        )
        .is_err()
    );
    let s = Source::new(usize::MAX, 6000, 1, 1, &[0; 4]);
    assert!(layout(&s, &p, Output::Source).is_err());
    assert!(layout(&s, &p, Output::Native(0)).is_err());
}
#[test]
fn cmyk_layers_hold_exact_ink_bits() {
    let s = source(256, 1, |i| [i as u8, 255 - i as u8, (i / 2) as u8, 255]);
    let p = Params {
        mode: Mode::Cmyk,
        round_dots: true,
        output: Output::Custom {
            width: s.size().0 * 4,
            height: s.size().1 * 4,
        },
        bleed: 20.,
        ..Default::default()
    };
    let dir = Scratch::new("layers");
    let f = RenderRequest::production(&s, &p, p.output)
        .render()
        .unwrap();
    let jobs = [(
        std::sync::Arc::new(s),
        files::ExportKind::Layers {
            dir: dir.0.clone(),
            stem: "inks".into(),
        },
        p,
    )];
    let paths = files::export_batch(&jobs, |_| {}).unwrap();
    let mut masks = vec![0u8; f.px.len()];
    for (k, path) in paths.iter().enumerate() {
        let img = image::open(path).unwrap().into_rgba8();
        for (m, v) in masks.iter_mut().zip(img.pixels()) {
            if v.0[3] != 0 {
                *m |= 1 << k;
            }
        }
    }
    assert_eq!(masks, f.masks.unwrap());
    assert_eq!(
        masks
            .iter()
            .map(|&m| f.cmyk.unwrap()[m as usize])
            .collect::<Vec<_>>(),
        f.px
    );
    assert!(files::export_batch(&jobs, |_| {}).is_err());
}
#[test]
fn png_output_is_tagged_srgb_and_keeps_alpha() {
    let dir = Scratch::new("metadata");
    let s = source(256, 5, |i| [0, 0, 0, i as u8]);
    let p = Params::default();
    let path = dir.0.join("a.png");
    let s = std::sync::Arc::new(s);
    let export = |path| {
        files::export_batch(
            &[(
                s.clone(),
                files::ExportKind::Image(path),
                Params {
                    output: Output::Source,
                    ..p.clone()
                },
            )],
            |_| {},
        )
    };
    export(path.clone()).unwrap();
    let r = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()))
        .read_info()
        .unwrap();
    assert!(r.info().srgb.is_some());
    let back = image::open(&path).unwrap().into_rgba8();
    let alphas: std::collections::HashSet<u8> = back.pixels().map(|p| p.0[3]).collect();
    assert!(alphas.len() > 200, "partial opacity kept");
    assert!(export(dir.0.join("a.tif")).is_err(), "PNG and SVG only");
}
#[test]
fn embedded_rgb_profile_is_converted_without_touching_opacity() {
    use image::ImageEncoder;
    let mut data = vec![];
    {
        let mut png = image::codecs::png::PngEncoder::new(&mut data);
        png.set_icc_profile(moxcms::ColorProfile::new_display_p3().encode().unwrap())
            .unwrap();
        png.write_image(&[180, 70, 50, 123], 1, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
    }
    let pic = files::open_bytes(&data).unwrap();
    let pixel = pic.view.get_pixel(0, 0).0;
    assert_eq!(pixel[3], 123);
    assert!(
        pixel[0] > 180 && pixel[1] < 70 && pixel[2] < 50,
        "{pixel:?}"
    );
}

#[test]
fn hex_colours_need_six_digits() {
    assert_eq!(parse_hex("#0aF1c2"), Some([10, 241, 194]));
    for bad in ["+fffff", "#-12345", "fffff", "1234567", "", "ééé"] {
        assert_eq!(parse_hex(bad), None, "{bad}");
    }
}

#[test]
fn settings_drop_merges_that_lead_nowhere() {
    let merged = |targets: &[Option<usize>]| {
        let palette = targets
            .iter()
            .map(|&merged| Swatch {
                merged,
                ..Swatch::new([9; 3])
            })
            .collect();
        let p = Params {
            palette: Some(palette),
            ..Default::default()
        };
        let kept = p.sanitised().palette.unwrap();
        kept.iter().map(|s| s.merged).collect::<Vec<_>>()
    };
    let good = [None, Some(0), Some(0)];
    assert_eq!(merged(&good), good);
    assert_eq!(merged(&[Some(7), Some(1), None]), [None; 3]);
    assert_eq!(merged(&[Some(1), Some(0), None]), [None; 3]);
}

#[test]
fn missing_files_are_named() {
    let dir = Scratch::new("missing");
    let error = files::load_params(&dir.0.join("nope.json"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("nope.json"), "{error}");
}

fn flat_tiff(width: u32, height: u32) -> Vec<u8> {
    let mut left = width as usize * 3;
    let mut row = vec![];
    while left > 0 {
        let n = left.min(128);
        row.extend([(257 - n) as u8, 90]);
        left -= n;
    }
    let strips = height as usize;
    let (depths, offsets) = (8 + row.len() as u32, 14 + row.len() as u32);
    let counts = offsets + 4 * height;
    let mut out = b"II*\0".to_vec();
    out.extend((counts + 4 * height).to_le_bytes());
    out.extend(&row);
    out.extend([8, 0, 8, 0, 8, 0]);
    out.extend(8u32.to_le_bytes().repeat(strips));
    out.extend((row.len() as u32).to_le_bytes().repeat(strips));
    let tags = [
        (256u16, 4u16, 1, width),
        (257, 4, 1, height),
        (258, 3, 3, depths),
        (259, 3, 1, 32773),
        (262, 3, 1, 2),
        (273, 4, height, offsets),
        (277, 3, 1, 3),
        (278, 4, 1, 1),
        (279, 4, height, counts),
    ];
    out.extend((tags.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in tags {
        out.extend(tag.to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(u32::to_le_bytes(count));
        out.extend(value.to_le_bytes());
    }
    out.extend([0; 4]);
    out
}

#[test]
fn packed_tiff_opens() {
    let pic = files::open_bytes(&flat_tiff(300, 200)).unwrap();
    assert_eq!(pic.source.size(), (300, 200));
    assert_eq!(pic.view.get_pixel(299, 199).0, [90, 90, 90, 255]);
}

#[test]
#[ignore = "needs 6 GB of memory"]
fn pictures_near_the_pixel_limit_open() {
    let pic = files::open_bytes(&flat_tiff(14000, 13000)).unwrap();
    assert_eq!(pic.source.size().0, 14000);
}

#[test]
fn batch_export_validates_every_job_before_publishing() {
    use files::{ExportKind, export_batch};
    use std::sync::Arc;
    let dir = Scratch::new("batch");
    let src = Arc::new(source(5, 3, |_| [100, 20, 50, 255]));
    let png = dir.0.join("a.png");
    let svg = dir.0.join("b.svg");
    let mut jobs = [
        (
            src.clone(),
            ExportKind::Image(png.clone()),
            Params::default(),
        ),
        (src, ExportKind::Image(png.clone()), Params::default()),
    ];
    assert!(export_batch(&jobs, |_| panic!("duplicate path reached the renderer")).is_err());
    jobs[1].1 = ExportKind::Image(dir.0.join("b.invalid"));
    assert!(export_batch(&jobs, |_| {}).is_err());
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 0);
    jobs[1].1 = ExportKind::Vector {
        path: svg.clone(),
        black: true,
    };
    let mut progress = vec![];
    let paths = export_batch(&jobs, |i| progress.push(i)).unwrap();
    assert_eq!(progress, [1, 2]);
    assert_eq!(paths, [png, svg]);
    assert!(paths.iter().all(|p| p.is_file()));
    assert!(export_batch(&jobs, |_| panic!("existing output reached the renderer")).is_err());
}

#[test]
#[ignore = "large photo preview and PNG export stress test"]
fn large_photo_previews_match_png_exports() {
    let dir = Scratch::new("large-photo");
    let photo = image::load_from_memory(include_bytes!("../assets/sample.jpg")).unwrap();
    for (w, h) in [(3000, 4000), (4000, 6000), (6250, 8000)] {
        let input = dir.0.join("source.bmp");
        photo
            .resize_to_fill(w, h, image::imageops::FilterType::Triangle)
            .save(&input)
            .unwrap();
        let start = std::time::Instant::now();
        let pic = files::open(&input).unwrap();
        let opened = start.elapsed();
        let p = Params {
            algorithm: Algorithm::Dots45,
            mode: Mode::Tonal,
            size: 3.,
            angle: 17.,
            output: Output::Source,
            ..Default::default()
        };
        let start = std::time::Instant::now();
        let preview = RenderContext::default()
            .render(RenderRequest::preview(&pic.source, &p, Quality::Full, 8192))
            .unwrap();
        let rendered = start.elapsed();
        assert_eq!((preview.width, preview.height), (w as usize, h as usize));
        let path = dir.0.join(format!("{w}.png"));
        let start = std::time::Instant::now();
        files::export_batch(
            &[(pic.source, files::ExportKind::Image(path.clone()), p)],
            |_| {},
        )
        .unwrap();
        let exported = start.elapsed();
        let png = image::open(path).unwrap().into_rgba8();
        assert_eq!(png.dimensions(), (w, h));
        assert!(
            png.pixels()
                .zip(preview.px)
                .all(|(a, b)| a.0 == b.to_le_bytes()),
            "{w} × {h}"
        );
        println!(
            "{w} × {h}: open {opened:.1?}, full preview {rendered:.1?}, export {exported:.1?}"
        );
    }
}
