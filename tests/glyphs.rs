use halfgrain::{
    engine::{RenderRequest, Source},
    params::*,
};

fn image(w: usize, h: usize, pixel: impl Fn(usize, usize) -> [u8; 4]) -> Source {
    let rgba: Vec<_> = (0..w * h).flat_map(|i| pixel(i % w, i / w)).collect();
    Source::new(w, h, w, h, &rgba)
}

#[test]
fn reference_screen_ramps() {
    let reference = include_bytes!("fixtures/screens.bin");
    let src = image(256, 64, |x, _| [x as u8, x as u8, x as u8, 255]);
    for (j, &algorithm) in Group::Screens.members().iter().enumerate() {
        let p = Params {
            algorithm,
            size: 3.,
            shape: Shape {
                calibrate: 0.,
                ..Default::default()
            },
            ..Params::default()
        };
        let full = RenderRequest::production(&src, &p, Output::Source)
            .render()
            .unwrap();
        for (i, &px) in full.px.iter().enumerate() {
            let bit = (reference[j * 2048 + i / 8] >> (i % 8)) & 1;
            assert_eq!(
                (px & 255) as u8,
                bit * 255,
                "{algorithm:?} {},{}",
                i % 256,
                i / 256
            );
        }
    }
}

#[test]
fn preview_matches_export_for_all_new_looks() {
    let src = image(85, 49, |x, y| {
        [(x * 3) as u8, (y * 5) as u8, (x + y) as u8, 255]
    });
    let src = std::sync::Arc::new(src);
    for &algorithm in Group::Glyph
        .members()
        .iter()
        .chain(Group::Screens.members())
    {
        for (mode, _) in Mode::ALL {
            let p = Params {
                algorithm,
                mode,
                glyph_chars: " .i#M".into(),
                glyph_text: "HALFGRAIN ".into(),
                ..Params::default()
            };
            let saved: Params = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
            let full = RenderRequest::production(&src, &saved, Output::Source)
                .render()
                .unwrap();
            let preview =
                RenderRequest::preview(&src, &p, halfgrain::engine::Quality::Standard, usize::MAX)
                    .render()
                    .unwrap();
            let mismatch = full.px.iter().zip(&preview.px).position(|(a, b)| a != b);
            assert_eq!(preview.px.len(), full.px.len());
            assert_eq!(mismatch, None, "{algorithm:?} {mode:?}");
        }
    }
}

#[test]
fn reference_glyphs() {
    let reference = include_bytes!("fixtures/glyphs.bin");
    let src = image(128, 96, |x, y| {
        let v = if y < 48 {
            (x * 2) as u8
        } else if y >= 72 {
            128
        } else if x + y < 132 {
            25
        } else {
            240
        };
        [v, v, v, 255]
    });
    for (j, &algorithm) in Group::Glyph.members().iter().enumerate() {
        let p = Params {
            algorithm,
            ..Params::default()
        };
        let full = RenderRequest::production(&src, &p, Output::Source)
            .render()
            .unwrap();
        let diff = full
            .px
            .iter()
            .enumerate()
            .filter(|&(i, &px)| {
                let bit = (reference[j * 1536 + i / 8] >> (i % 8)) & 1;
                (px & 255) as u8 != bit * 255
            })
            .count();
        assert_eq!(diff, 0, "{algorithm:?}");
    }
}

#[test]
fn reference_rgb_screens() {
    let src = image(96, 32, |x, _| {
        if x < 47 {
            [37, 139, 219, 255]
        } else {
            [171, 53, 109, 255]
        }
    });
    let reference = include_bytes!("fixtures/colour.bin");
    for (j, &algorithm) in Group::Screens.members().iter().enumerate() {
        let p = Params {
            algorithm,
            mode: Mode::Rgb,
            size: 7.,
            angle: 11.,
            shape: Shape {
                calibrate: 0.,
                screen_gain: 12.,
                ..Default::default()
            },
            ..Params::default()
        };
        let full = RenderRequest::production(&src, &p, Output::Source)
            .render()
            .unwrap();
        for (i, &px) in full.px.iter().enumerate() {
            for (k, v) in px.to_le_bytes()[..3].iter().enumerate() {
                let n = i * 3 + k;
                let bit = (reference[j * 1152 + n / 8] >> (n % 8)) & 1;
                assert_eq!(*v, bit * 255, "{algorithm:?} pixel {i} channel {k}");
            }
        }
    }
}

#[test]
fn glyph_alpha_and_seed() {
    let src = image(103, 57, |x, _| [35, 35, 35, if x < 7 { 0 } else { 255 }]);
    for &algorithm in Group::Glyph.members() {
        let p = Params {
            algorithm,
            ..Params::default()
        };
        let a = RenderRequest::production(&src, &p, Output::Source)
            .render()
            .unwrap();
        assert!(
            a.px.chunks(103)
                .all(|row| row[..7].iter().all(|v| v >> 24 == 0))
        );
        if matches!(
            algorithm,
            Algorithm::MatrixRain | Algorithm::Maze | Algorithm::Truchet | Algorithm::Typewriter
        ) {
            let b = RenderRequest::production(&src, &p, Output::Source)
                .render()
                .unwrap();
            assert!(a.px == b.px, "{algorithm:?} changed on an identical frame");
        }
    }
}

#[test]
fn reference_window_crosses_tile_boundaries() {
    let src = image(99, 80, |_, _| [128, 128, 128, 255]);
    let reference = include_bytes!("fixtures/crop.bin");
    for (j, &algorithm) in Group::Screens.members().iter().enumerate() {
        let p = Params {
            algorithm,
            size: 3.,
            shape: Shape {
                calibrate: 0.,
                ..Default::default()
            },
            ..Params::default()
        };
        let full = RenderRequest::production(&src, &p, Output::Source)
            .render()
            .unwrap();
        for i in 0..40 * 19 {
            let bit = (reference[j * 95 + i / 8] >> (i % 8)) & 1;
            let px = full.px[(61 + i / 40) * 99 + 59 + i % 40];
            assert_eq!((px & 255) as u8, bit * 255, "{algorithm:?} at {i}");
        }
    }
}
