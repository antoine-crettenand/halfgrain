use halfgrain::{engine::*, params::*};
fn picture(w: usize, h: usize) -> Source {
    shifted(w, h, 0)
}
fn shifted(w: usize, h: usize, red: i8) -> Source {
    let data: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [
                ((x * 7 + y) as u8).saturating_add_signed(red),
                (x + 11 * y) as u8,
                (i * 73) as u8,
                if i % 7 == 0 {
                    0
                } else if i % 3 == 0 {
                    131
                } else {
                    255
                },
            ]
        })
        .collect();
    Source::new(w, h, w, h, &data)
}
#[test]
fn spread_strength_is_saturated_at_eighty_and_ignored_in_tonal() {
    let src = picture(79, 53);
    for algorithm in [Algorithm::Bayer4, Algorithm::FloydSteinberg] {
        let render = |mode, spread| {
            let p = Params {
                mode,
                algorithm,
                spread,
                ..Default::default()
            };
            RenderRequest::production(&src, &p, Output::Source)
                .render()
                .unwrap()
                .px
        };
        let [zero, near, full, max] = [0., 79., 80., 100.].map(|s| render(Mode::Rgb, s));
        assert!(zero != near && near != full && full == max, "{algorithm:?}");
        let tonal = render(Mode::Tonal, 0.);
        for spread in [79., 80., 100.] {
            assert!(tonal == render(Mode::Tonal, spread));
        }
    }
}

#[test]
fn production_fingerprints() {
    let src = picture(79, 53);
    let mut actual = String::new();
    for &algorithm in Algorithm::ALL {
        // The original fixture includes native-grid output for each single-pattern colour mode.
        for mode in [Mode::Tonal, Mode::Indexed, Mode::Rgb, Mode::Cmyk] {
            let p = Params {
                algorithm,
                mode,
                size: 3.5,
                angle: 13.,
                glyph_chars: " .:X".into(),
                glyph_text: "GRAIN".into(),
                ..Default::default()
            };
            let mut hash = crc32fast::Hasher::new();
            for (pixel, out) in [
                (1., Output::Source),
                (4., Output::Native(2)),
                (
                    1.,
                    Output::Custom {
                        width: 93,
                        height: 61,
                    },
                ),
            ] {
                let p = Params { pixel, ..p.clone() };
                let f = RenderRequest::production(&src, &p, out).render().unwrap();
                for v in f.px {
                    hash.update(&v.to_le_bytes());
                }
                if let Some(m) = f.masks {
                    hash.update(&m);
                }
            }
            actual.push_str(&format!(
                "{} {mode:?} {:08x}\n",
                algorithm.id(),
                hash.finalize()
            ));
        }
    }
    assert_eq!(actual, include_str!("fixtures/production.crc"));
}

use halfgrain::engine::effects::{Effect, EffectKind};
use std::sync::Arc;

#[test]
fn native_thumbnail_samples_colour_alpha_and_plates_together() {
    let source = Arc::new(picture(113, 69));
    let p = Params {
        mode: Mode::Cmyk,
        algorithm: Algorithm::GridDiffusion,
        size: 1.,
        output: Output::Native(4),
        ..Default::default()
    };
    let full = RenderRequest::production(&source, &p, p.output)
        .render()
        .unwrap();
    let thumb = RenderRequest::preview(&source, &p, Quality::Standard, 37)
        .render()
        .unwrap();
    assert_eq!(thumb.cover, (452, 276));
    assert_eq!(thumb.width, 37);
    for (i, px) in thumb.px.iter().enumerate() {
        let x = (2 * (i % thumb.width) + 1) * full.width / (2 * thumb.width);
        let y = (2 * (i / thumb.width) + 1) * full.height / (2 * thumb.height);
        let j = y * full.width + x;
        assert_eq!(*px, full.px[j]);
        assert_eq!(
            thumb.masks.as_ref().unwrap()[i],
            full.masks.as_ref().unwrap()[j]
        );
    }
}

#[test]
fn cached_finishing_and_clean_inks_match_fresh_renders() {
    let mut context = RenderContext::default();
    let mut before = Effect::new(EffectKind::Slices);
    before.before = true;
    let mut p = Params {
        mode: Mode::Cmyk,
        algorithm: Algorithm::Dots45,
        effects: vec![before, Effect::new(EffectKind::Glow)],
        ..Default::default()
    };
    p.print.enabled = true;
    for source in [
        Arc::new(picture(119, 79)),
        Arc::new(Source::new(
            119,
            79,
            119,
            79,
            &[89, 71, 53, 192].repeat(119 * 79),
        )),
    ] {
        for grain in [15., 64.] {
            p.print.grain = grain;
            p.effects[1].amount = grain;
            let preview = context
                .render(RenderRequest::preview(&source, &p, Quality::Full, 1024))
                .unwrap();
            let saved = RenderRequest::production(&source, &p, p.output)
                .render()
                .unwrap();
            assert_eq!(preview.px, saved.px);
            let clean = context
                .render(RenderRequest::preview(&source, &p, Quality::Full, 1024).clean())
                .unwrap();
            let plain = Params {
                effects: vec![before],
                print: Default::default(),
                ..p.clone()
            };
            let inks = RenderRequest::production(&source, &plain, p.output)
                .render()
                .unwrap();
            assert_eq!(clean.px, inks.px);
            assert_eq!(preview.masks, inks.masks);
            assert_eq!(preview.coverage, coverage(&inks));
        }
    }
}

#[test]
fn full_playback_matches_sequence_with_automatic_inks() {
    let mut context = RenderContext::default();
    let (mut play, mut save) = (Memory::default(), Memory::default());
    let mut p = Params {
        mode: Mode::Indexed,
        algorithm: Algorithm::FloydSteinberg,
        output: Output::Source,
        ..Default::default()
    };
    p.print.enabled = true;
    for (n, hue, saturation) in [(0, 0., 0.), (5, 75., -30.), (-2, -90., 40.)] {
        p.hue = hue;
        p.saturation = saturation;
        let src = Arc::new(shifted(111, 73, n));
        let _ = context
            .render(RenderRequest::preview(&src, &p, Quality::Full, 1024))
            .unwrap();
        let preview = context
            .render(RenderRequest::preview(&src, &p, Quality::Full, 1024).temporal(0.8, &mut play))
            .unwrap();
        let frame = RenderRequest::production(&src, &p, p.output)
            .temporal(0.8, &mut save)
            .render()
            .unwrap();
        assert_eq!(preview.palette, frame.palette);
        assert_eq!(preview.px, frame.px);
    }
}

#[test]
fn standard_inks_are_shared_by_reduced_previews() {
    let src = Arc::new(picture(1837, 63));
    let p = Params {
        mode: Mode::Indexed,
        algorithm: Algorithm::Text,
        output: Output::Source,
        ..Default::default()
    };
    let mut context = RenderContext::default();
    let proxy = Arc::new(src.proxy());
    context.set_proxy(&src, &proxy);
    let variation = RenderRequest::preview(&proxy, &p, Quality::Standard, 512)
        .render()
        .unwrap();
    for q in [Quality::Standard, Quality::Draft, Quality::High] {
        let frame = context
            .render(RenderRequest::preview(&src, &p, q, 512))
            .unwrap();
        assert_eq!(frame.palette, variation.palette);
        assert_eq!(frame.cover, (1837, 63));
        if q == Quality::Standard {
            assert_eq!(frame.px, variation.px);
        }
    }
}

#[test]
fn shrinking_glyphs_preserves_letter_positions_and_finishing() {
    let src = Arc::new(picture(277, 143));
    for algorithm in [Algorithm::Ascii, Algorithm::Text, Algorithm::Braille] {
        let mut p = Params {
            algorithm,
            glyph_text: "HALFGRAIN".into(),
            mode: Mode::Cmyk,
            output: Output::Source,
            ..Default::default()
        };
        p.print.enabled = true;
        p.print.grain = 55.;
        let saved = RenderRequest::production(&src, &p, p.output)
            .render()
            .unwrap();
        for q in [Quality::Standard, Quality::Full] {
            let small = RenderRequest::preview(&src, &p, q, 91).render().unwrap();
            assert_eq!(small.width, 91);
            for (i, px) in small.px.iter().enumerate() {
                let x = (2 * (i % small.width) + 1) * saved.width / (2 * small.width);
                let y = (2 * (i / small.width) + 1) * saved.height / (2 * small.height);
                let j = y * saved.width + x;
                assert_eq!(*px, saved.px[j]);
                assert_eq!(
                    small.masks.as_ref().unwrap()[i],
                    saved.masks.as_ref().unwrap()[j]
                );
            }
        }
    }
}

#[test]
fn replacing_one_ink_preserves_every_pixel_assignment() {
    let src = std::sync::Arc::new(picture(128, 96));
    let mut context = RenderContext::default();
    for algorithm in [Algorithm::Jarvis, Algorithm::Bayer4, Algorithm::Circle] {
        for preset in [false, true] {
            let mut p = Params {
                mode: Mode::Indexed,
                algorithm,
                colours: 5,
                output: Output::Source,
                palette: preset.then(|| {
                    vec![
                        Swatch::new([0; 3]),
                        Swatch::new([160, 30, 70]),
                        Swatch::new([180; 3]),
                    ]
                }),
                ..Default::default()
            };
            let before = context
                .render(RenderRequest::preview(&src, &p, Quality::Standard, 1024))
                .unwrap();
            let inks = before.palette.as_ref().unwrap();
            let old = inks[0].source;
            let new = [255, 255, 254];
            if let Some(fixed) = &mut p.palette {
                fixed[0].print = new;
            } else {
                p.ink_edits.push((old, new));
            }
            let preview = context
                .render(RenderRequest::preview(&src, &p, Quality::Standard, 1024))
                .unwrap();
            let export = RenderRequest::production(&src, &p, p.output)
                .render()
                .unwrap();
            let mut expected = inks.clone();
            expected[0].print = new;
            let mut changed = 0;
            for frame in [preview, export] {
                assert_eq!(frame.palette.as_ref(), Some(&expected));
                assert_eq!(frame.px.len(), before.px.len());
                for (&a, &b) in before.px.iter().zip(&frame.px) {
                    if unpack(a) == old && a != 0 {
                        assert_eq!(unpack(b), new, "{algorithm:?}");
                        assert_eq!(a >> 24, b >> 24);
                        changed += 1;
                    } else {
                        assert_eq!(a, b, "{algorithm:?}");
                    }
                }
            }
            assert!(changed > 0);
        }
    }
}

#[test]
fn ink_bleed_preserves_cells_even_when_two_inks_print_the_same_colour() {
    let src = picture(96, 72);
    let mut p = Params {
        mode: Mode::Indexed,
        algorithm: Algorithm::Jarvis,
        size: 24.,
        bleed: 100.,
        round_dots: true,
        palette: Some(vec![
            Swatch::new([0; 3]),
            Swatch::new([120; 3]),
            Swatch::new([255; 3]),
        ]),
        output: Output::Custom {
            width: 768,
            height: 576,
        },
        ..Params::default()
    };
    let render = |p: &Params| {
        RenderRequest::production(&src, p, p.output)
            .render()
            .unwrap()
            .px
    };
    let before = render(&p);
    for replacement in [[255; 3], [255, 65, 220]] {
        p.palette.as_mut().unwrap()[0].print = replacement;
        let after = render(&p);
        for (&a, &b) in before.iter().zip(&after) {
            if a != 0 && unpack(a) == [0; 3] {
                assert_eq!(unpack(b), replacement);
                assert_eq!(a >> 24, b >> 24);
            } else {
                assert_eq!(a, b);
            }
        }
    }
}
