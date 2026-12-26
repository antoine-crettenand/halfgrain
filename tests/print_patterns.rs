use halfgrain::{engine::*, params::*};
use std::sync::Arc;

fn sample() -> Arc<Source> {
    let bytes: Vec<_> = (0..96 * 72)
        .flat_map(|i| {
            let x = i % 96;
            let v = (x * 255 / 95) as u8;
            [v, v, v, if i % 17 == 0 { 0 } else { 255 }]
        })
        .collect();
    Arc::new(Source::new(96, 72, 96, 72, &bytes))
}

fn render(src: &Source, p: &Params) -> RenderedFrame {
    RenderRequest::production(src, p, Output::Source)
        .render()
        .unwrap()
}

#[test]
fn overprint_uses_two_separate_plates() {
    let mode = Mode::ALL
        .into_iter()
        .find(|(_, label)| *label == "Overprint")
        .expect("Overprint in Colour mode list")
        .0;
    let src = sample();
    let p = Params {
        mode,
        ..Params::default()
    };
    let f = render(&src, &p);
    let masks = f.masks.as_ref().unwrap();
    for value in 0..4 {
        assert!(masks.contains(&value));
    }
    assert_eq!(coverage(&f).len(), 2);
    for (i, (&mask, &px)) in masks.iter().zip(&f.px).enumerate() {
        if i % 17 == 0 {
            assert_eq!((mask, px), (0, 0));
        } else {
            assert_eq!(px, f.cmyk.unwrap()[mask as usize]);
        }
    }
}

#[test]
fn split_keeps_the_primary_pattern_in_shadows() {
    let p: Params = serde_json::from_str(
        r#"{"algorithm":"floyd","split":{"enabled":true,"point":50,"softness":0}}"#,
    )
    .unwrap();
    let src = sample();
    let original = render(&src, &Params::default());
    let mixed = render(&src, &p);
    let mut changed = false;
    for (i, (a, b)) in original.px.iter().zip(mixed.px).enumerate() {
        if i % 96 < 48 {
            assert_eq!(*a, b);
        } else {
            changed |= *a != b;
        }
    }
    assert!(changed);
}

fn overprint() -> Params {
    Params {
        mode: Mode::Overprint,
        ..Default::default()
    }
}

#[test]
fn contour_density_limit_reduces_speckles_only_on_the_selected_plate() {
    // Narrow, slanted shadow with a steep gradient on either side.
    let (w, h) = (192, 128);
    let rgba: Vec<_> = (0..w * h)
        .flat_map(|i| {
            let d = ((i % w) as f64 + (i / w) as f64 * 0.31 - 116.).abs();
            let v = (20. + (d - 4.).max(0.) * 12.) as u8;
            [v, v, v, 255]
        })
        .collect();
    let source = Arc::new(Source::new(w, h, w, h, &rgba));
    let mut p = overprint();
    p.add_ink();
    let mut contour = Params {
        algorithm: Algorithm::Contour,
        size: 1.,
        depth: 40.,
        ..Default::default()
    };
    for ink in 0..3 {
        p.set_pattern_for(ink, false, &contour);
    }
    let original = render(&source, &p);
    contour.shape.density_limit = 1.;
    p.set_pattern_for(2, false, &contour);
    let limited = render(&source, &p);
    let preview = RenderRequest::preview(&source, &p, Quality::Full, 1024)
        .render()
        .unwrap();
    assert!(preview.px == limited.px && preview.masks == limited.masks);
    assert_eq!(original.cmyk, limited.cmyk);
    let before = original.masks.unwrap();
    let after = limited.masks.unwrap();
    assert!(before.iter().zip(&after).all(|(a, b)| (a ^ b) & 3 == 0));
    assert!(after.contains(&7));
    let isolated = |m: &[u8]| {
        (w..w * (h - 1))
            .filter(|&i| {
                i % w > 0
                    && i % w < w - 1
                    && m[i] & 4 != 0
                    && (m[i - 1] | m[i + 1] | m[i - w] | m[i + w]) & 4 == 0
            })
            .count()
    };
    assert!(isolated(&after) * 2 < isolated(&before));
}

#[test]
fn overprint_ignores_stored_split_settings_in_preview_and_export() {
    let src = sample();
    let mut p = overprint();
    p.overprint.coverage = 40.;
    let original = render(&src, &p);
    p.split.enabled = true;
    p.split.point = 0.;
    p.split.softness = 0.;
    for frame in [
        render(&src, &p),
        RenderRequest::preview(&src, &p, Quality::Full, 1024)
            .render()
            .unwrap(),
    ] {
        assert!(frame.masks == original.masks);
        assert!(frame.px == original.px);
    }
}

#[test]
fn split_picks_the_same_marks_as_the_two_originals_outside_overprint() {
    let source = sample();
    for (mode, _) in Mode::ALL {
        if mode == Mode::Overprint {
            continue;
        }
        let mut p = Params {
            mode,
            size: 3.,
            ..Params::default()
        };
        let alt = Params {
            algorithm: Algorithm::Lines45,
            angle: 17.,
            size: 5.,
            ..Params::default()
        };
        p.set_pattern_for(0, true, &alt);
        let dark = render(&source, &p);
        let mut bright = p.clone();
        bright.set_pattern_for(0, false, &alt);
        let light = render(&source, &bright);
        assert_ne!(dark.px, light.px);
        p.split.enabled = true;
        p.split.softness = 0.;
        let mixed = render(&source, &p);
        assert_eq!(Output::Auto.resolved(&p), Output::Source);
        for i in 0..mixed.px.len() {
            let f = if i % 96 < 48 { &dark } else { &light };
            assert_eq!(mixed.px[i], f.px[i], "{mode:?} at {i}");
            if let Some(masks) = &f.masks {
                assert_eq!(mixed.masks.as_ref().unwrap()[i], masks[i]);
            }
        }
        p.split.enabled = false;
        assert_eq!(render(&source, &p).px, dark.px);
    }
}

#[test]
fn plate_offsets_and_opacity_affect_only_the_selected_ink() {
    let src = Source::new(23, 13, 23, 13, &[0, 0, 0, 255].repeat(23 * 13));
    let mut p = overprint();
    p.overprint.inks[0].colour = [100, 80, 0];
    let second = &mut p.overprint.inks[1];
    second.colour = [255, 1, 65];
    second.opacity = 50.;
    second.x = 3.;
    second.y = -2.;
    let f = render(&src, &p);
    assert_eq!(unpack(f.cmyk.unwrap()[2]), [255, 128, 160]);
    for (i, &mask) in f.masks.unwrap().iter().enumerate() {
        let overlap = i % 23 >= 3 && i / 23 < 11;
        assert_eq!(mask, if overlap { 3 } else { 1 });
        assert_eq!(
            unpack(f.px[i]),
            if overlap { [100, 40, 0] } else { [100, 80, 0] }
        );
    }
    p.overprint.inks[1].opacity = 0.;
    assert!(render(&src, &p).masks.unwrap().iter().all(|v| *v == 1));
    p.overprint.inks[0].opacity = 0.;
    p.knockout = true;
    assert!(render(&src, &p).px.iter().all(|v| *v == 0));
}

#[test]
fn switching_modes_after_reopening_restores_both_pattern_pairs() {
    use halfgrain::project::Project;
    use std::path::Path;
    let mut project =
        Project::open(Path::new("tests/fixtures/v2-embedded.halfgrain"), None).unwrap();
    let src = sample();
    let mut p = Params {
        algorithm: Algorithm::Bayer4,
        size: 3.,
        ..Default::default()
    };
    p.split.enabled = true;
    p.split.point = 32.;
    p.split.softness = 7.;
    p.set_pattern_for(
        0,
        true,
        &Params {
            algorithm: Algorithm::LinesFlat,
            angle: 23.,
            ..Default::default()
        },
    );
    let before = render(&src, &p);
    let split = p.split.clone();
    p.set_colour_mode(Mode::Overprint);
    assert!(!p.split_enabled());
    assert_eq!(p.algorithm_for(1, false), Algorithm::Circle);
    p.algorithm = Algorithm::Atkinson;
    p.size = 6.;
    p.set_pattern_for(
        1,
        false,
        &Params {
            algorithm: Algorithm::CustomAscii,
            glyph_chars: " /#".into(),
            ..Default::default()
        },
    );
    p.add_ink();
    p.add_ink();
    p.overprint.set_locked(true);
    p.overprint.inks[3].colour = [4, 97, 81];
    p.overprint.inks[3].mid = 202.;
    p.overprint.inks[2].invert = true;
    p.overprint.inks[1].angle = 3.;
    p.overprint.coverage = 38.;
    project.session.params = p.clone();
    project.session.variations[0].params = p.clone();
    let path = std::env::temp_dir().join(format!("hg-spot-{}.halfgrain", std::process::id()));
    project.save(&path, false, false).unwrap();
    let saved = Project::open(&path, None).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(saved.session, project.session);
    let mut restored = saved.session.params;
    let f = render(&src, &restored);
    let preview = RenderRequest::preview(&src, &p, Quality::Full, 2048)
        .render()
        .unwrap();
    assert_eq!(f.px, preview.px);
    assert_eq!(f.masks, preview.masks);
    restored.set_colour_mode(Mode::Tonal);
    assert!(restored.split_enabled());
    assert_eq!(restored.split, split);
    assert_eq!((restored.algorithm, restored.size), (Algorithm::Bayer4, 3.));
    assert!(render(&src, &restored).px == before.px);
    restored.set_colour_mode(Mode::Overprint);
    assert_eq!(restored, p);
    assert!(render(&src, &restored).px == f.px);
}

#[test]
fn mixed_grids_share_a_preview_size_and_keep_soft_transitions_repeatable() {
    let source = sample();
    for (mode, _) in Mode::ALL {
        let mut p = Params {
            mode,
            output: Output::Custom {
                width: 74,
                height: 59,
            },
            ..Params::default()
        };
        p.split.enabled = true;
        p.split.softness = 60.;
        p.set_pattern_for(
            0,
            true,
            &Params {
                algorithm: Algorithm::Ascii,
                ..Params::default()
            },
        );
        let show = |quality, side| {
            RenderRequest::preview(&source, &p, quality, side)
                .render()
                .unwrap()
        };
        let a = show(Quality::Standard, 39);
        assert_eq!(a.width, 39);
        assert_eq!(a.px, show(Quality::Standard, 39).px);
        let f = RenderRequest::production(&source, &p, p.output)
            .render()
            .unwrap();
        assert_eq!(f.px, show(Quality::Full, 2048).px);
    }
}

#[test]
fn smoothing_keeps_independent_passes_in_preview_and_export() {
    let src = sample();
    for mode in [Mode::Overprint, Mode::Tonal] {
        let mut p = Params {
            mode,
            ..Default::default()
        };
        p.split.enabled = true;
        let alt = Params {
            algorithm: Algorithm::Atkinson,
            size: 3.,
            ..Default::default()
        };
        if mode == Mode::Overprint {
            p.add_ink();
            p.add_ink();
            p.set_pattern_for(1, false, &alt);
            p.set_pattern_for(3, false, &alt);
        } else {
            p.set_pattern_for(0, true, &alt);
        }
        let mut export = Memory::default();
        let mut preview = Memory::default();
        for mid in [128., 124., 132.] {
            p.mid = mid;
            let saved = RenderRequest::production(&src, &p, p.output)
                .temporal(0.8, &mut export)
                .render()
                .unwrap();
            let seen = RenderRequest::preview(&src, &p, Quality::Full, 1024)
                .temporal(0.8, &mut preview)
                .render()
                .unwrap();
            assert_eq!(saved.masks, seen.masks);
            assert_eq!(saved.px, seen.px);
        }
    }
}

#[test]
fn invalid_slot_values_are_normalised_before_rendering() {
    let mut p = overprint();
    p.split.point = 290.;
    p.split.softness = f64::NAN;
    p.overprint.coverage = 125.;
    p.overprint.inks[1].x = -125.;
    p.overprint.inks[0].opacity = f64::INFINITY;
    p.set_pattern_for(
        1,
        false,
        &Params {
            size: f64::INFINITY,
            angle: -700.,
            ..Params::default()
        },
    );
    let p = p.sanitised();
    assert_eq!((p.split.point, p.split.softness), (100., 10.));
    assert_eq!(p.overprint.coverage, 100.);
    assert_eq!(p.overprint.inks[1].x, -60.);
    assert_eq!(p.overprint.inks[0].opacity, 100.);
    let v = p.pattern_for(1, false);
    assert_eq!((v.size, v.angle), (1., -360.));
}

#[test]
fn independent_grids_use_source_dimensions_even_if_the_first_ink_has_large_cells() {
    let src = sample();
    let mut p = overprint();
    p.size = 6.;
    assert_eq!(layout(&src, &p, Output::Auto).unwrap().size, (96, 72));
    assert!(layout(&src, &p, Output::Native(1)).is_err());
    p.mode = Mode::Tonal;
    p.split.enabled = true;
    assert!(!native_available(&p));
    p.split.enabled = false;
    assert_eq!(layout(&src, &p, Output::Auto).unwrap().size, (16, 12));
}

#[test]
fn overprint_coverage_only_fills_paper_and_preserves_source_transparency() {
    let src = sample();
    let mut p = overprint();
    let original = render(&src, &p);
    let mut previous = original.masks.unwrap();
    let count = |m: &[u8]| {
        m.iter()
            .enumerate()
            .filter(|(i, v)| i % 17 != 0 && **v == 0)
            .count()
    };
    let paper = count(&previous);
    assert!(paper > 1000);
    for amount in [0, 25, 50, 75, 100] {
        p.overprint.coverage = amount as f64;
        let frame = render(&src, &p);
        let masks = frame.masks.unwrap();
        for (i, (&old, &new)) in previous.iter().zip(&masks).enumerate() {
            if i % 17 == 0 {
                assert_eq!((new, frame.px[i]), (0, 0));
            } else if old != 0 {
                assert_eq!(old, new);
            } else {
                assert!(new < 3);
                assert_eq!(frame.px[i], frame.cmyk.unwrap()[new as usize]);
            }
        }
        let ratio = count(&masks) as f64 / paper as f64;
        assert!(
            (ratio - (1. - amount as f64 / 100.)).abs() < 0.05,
            "{amount} left {ratio} paper"
        );
        if amount == 100 {
            assert_eq!(count(&masks), 0);
        }
        previous = masks;
    }
}

#[test]
fn coverage_uses_the_closest_enabled_ink_after_registration() {
    let mut p = overprint();
    p.knockout = true;
    p.overprint.coverage = 100.;
    let bytes = p
        .overprint
        .inks
        .iter()
        .map(|ink| ink.colour)
        .flat_map(|[r, g, b]| [r, g, b, 128])
        .collect::<Vec<_>>();
    let src = Source::new(2, 1, 2, 1, &bytes);
    for ink in &mut p.overprint.inks {
        ink.x = 4.;
    }
    for (opacity, expected) in [
        ([100., 100.], [1, 2]),
        ([80., 0.], [1, 1]),
        ([0., 100.], [2, 2]),
        ([0., 0.], [0, 0]),
    ] {
        for (ink, value) in p.overprint.inks.iter_mut().zip(opacity) {
            ink.opacity = value;
        }
        let f = render(&src, &p);
        assert_eq!(f.masks.unwrap(), expected);
        for (px, mask) in f.px.iter().zip(expected) {
            assert_eq!(px >> 24, if mask == 0 { 0 } else { 128 });
        }
    }
}

#[test]
fn coverage_follows_the_reference_grid_at_custom_sizes() {
    let src = Arc::new(Source::new(64, 64, 64, 64, &[255; 64 * 64 * 4]));
    let mut p = overprint();
    p.overprint.coverage = 50.;
    p.size = 4.;
    p.output = Output::Custom {
        width: 128,
        height: 64,
    };
    p.set_pattern_for(
        1,
        false,
        &Params {
            size: 2.,
            ..Default::default()
        },
    );
    for split in [false, true] {
        let step = 4;
        p.split.enabled = split;
        let f = RenderRequest::production(&src, &p, p.output)
            .render()
            .unwrap();
        let preview = RenderRequest::preview(&src, &p, Quality::Full, 2048)
            .render()
            .unwrap();
        assert_eq!(f.px, preview.px);
        let masks = f.masks.unwrap();
        assert!(masks.contains(&0) && masks.contains(&2));
        for (i, &mask) in masks.iter().enumerate() {
            let x = i % f.width;
            let y = i / f.width;
            let first = (y - y % step) * f.width + x - x % (2 * step);
            assert_eq!(mask, masks[first]);
        }
    }
}

#[test]
fn coverage_ignores_hidden_colours_inside_a_cell() {
    let mut p = overprint();
    p.size = 4.;
    p.overprint.coverage = 100.;
    let render_edge = |hidden| {
        let mut bytes = [255; 4 * 4 * 4];
        bytes[40..44].copy_from_slice(&[hidden, hidden, hidden, 0]);
        render(&Source::new(4, 4, 4, 4, &bytes), &p)
    };
    let a = render_edge(0);
    let b = render_edge(255);
    assert_eq!(a.px, b.px);
    assert_eq!(a.px[10], 0);
    assert_eq!(unpack(a.px[0]), p.overprint.inks[1].colour);
}

#[test]
fn inactive_split_keeps_shadows_when_ink_one_is_edited() {
    let settings: Params = serde_json::from_str(
        r#"{"mode":"overprint","algorithm":"floyd","size":4,"split":{"enabled":true,"point":62}}"#,
    )
    .unwrap();
    let mut p = settings.sanitised();
    assert!(!p.split_enabled());
    p.algorithm = Algorithm::Atkinson;
    p.size = 8.;
    p.set_colour_mode(Mode::Tonal);
    assert!(p.split_enabled());
    assert_eq!(p.split.point, 62.);
    assert_eq!((p.algorithm, p.size), (Algorithm::FloydSteinberg, 4.));
    p.set_colour_mode(Mode::Overprint);
    assert_eq!((p.algorithm, p.size), (Algorithm::Atkinson, 8.));
}

#[test]
fn split_belongs_to_the_image_and_cannot_be_nested_under_overprint() {
    assert!(serde_json::from_str::<Params>(r#"{"overprint":{"split":{"enabled":true}}}"#).is_err());
}

#[test]
fn locked_recolour_keeps_every_plate_including_filled_paper() {
    let mut p = overprint();
    assert!(p.add_ink() && p.add_ink());
    assert!(!p.add_ink());
    p.overprint.coverage = 58.;
    let pixels: Vec<_> = (0..4096)
        .flat_map(|i| [(i * 13) as u8, (i / 16) as u8, (i / 4) as u8, 201])
        .collect();
    let src = Source::new(64, 64, 64, 64, &pixels);
    let original = render(&src, &p);
    p.overprint.set_locked(true);
    for ink in &mut p.overprint.inks {
        ink.colour = ink.colour.map(|v| 255 - v);
    }
    let mut restored: Params = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    let recoloured = render(&src, &restored);
    assert_eq!(original.masks, recoloured.masks);
    assert_ne!(original.px, recoloured.px);
    restored.overprint.set_locked(false);
    assert_ne!(original.masks, render(&src, &restored).masks);
}

#[test]
fn solo_shows_the_registered_ink_in_colour_without_changing_the_composite() {
    let src = sample();
    let mut p = overprint();
    p.add_ink();
    p.add_ink();
    let ink = &mut p.overprint.inks[3];
    ink.colour = [255, 1, 101];
    ink.opacity = 50.;
    ink.x = 3.;
    p.print.enabled = true;
    p.print.paper = [245, 237, 177];
    let mut ctx = RenderContext::default();
    let request = || RenderRequest::preview(&src, &p, Quality::Full, 1024);
    let composite = ctx.render(request()).unwrap();
    let solo = ctx.preview_plate(request(), 3).unwrap();
    let pink = u32::from_le_bytes([255, 128, 178, 255]);
    assert!(solo.px.contains(&pink));
    for (i, mask) in composite.masks.unwrap().into_iter().enumerate() {
        let expected = if i % 17 == 0 {
            0
        } else if mask & 8 == 0 {
            0xffffffff
        } else {
            pink
        };
        assert_eq!(solo.px[i], expected);
    }
    assert!(ctx.preview_plate(request(), 4).is_err());
    assert_eq!(composite.px, ctx.render(request()).unwrap().px);
}

#[test]
fn solo_respects_transparent_paper_source_alpha_and_locked_recolouring() {
    let rgba = [0, 0, 0, 137].repeat(64 * 64);
    let src = Arc::new(Source::new(64, 64, 64, 64, &rgba));
    let mut p = overprint();
    p.knockout = true;
    p.overprint.inks[0].x = 8.;
    p.overprint.set_locked(true);
    let mut ctx = RenderContext::default();
    for colour in [[21, 107, 230], [230, 15, 98]] {
        p.overprint.inks[0].colour = colour;
        let request = RenderRequest::preview(&src, &p, Quality::Full, 32);
        let solo = ctx.preview_plate(request, 0).unwrap();
        let [r, g, b] = colour;
        let expected = u32::from_le_bytes([r, g, b, 137]);
        assert!(solo.px.contains(&expected));
        assert!(solo.px.contains(&0));
        assert!(solo.px.iter().all(|&px| px == 0 || px == expected));
    }
}

#[test]
fn per_ink_levels_are_independent_on_neutral_images() {
    let mut p = overprint();
    p.add_ink();
    p.add_ink();
    let pixels: Vec<_> = [0, 30, 70, 190, 255]
        .into_iter()
        .flat_map(|v| [v, v, v, 255])
        .collect();
    let src = Source::new(5, 1, 5, 1, &pixels);
    let ink = &mut p.overprint.inks[2];
    [ink.black, ink.mid, ink.white] = [30., 70., 190.];
    ink.invert = true;
    unscreened_plates(&src, &p, src.size(), |i, grey| {
        if i == 2 {
            assert_eq!(grey, [255, 255, 128, 0, 0]);
        } else {
            assert_eq!(grey, [0, 30, 70, 190, 255]);
        }
        Ok(())
    })
    .unwrap();
    let src = sample();
    let masks = render(&src, &p).masks.unwrap();
    let ink = &mut p.overprint.inks[2];
    [ink.black, ink.mid, ink.white] = [0., 128., 255.];
    ink.invert = false;
    let original = render(&src, &p).masks.unwrap();
    assert_ne!(masks, original);
    assert!(masks.iter().zip(original).all(|(m, n)| (m ^ n) & !4 == 0));
}

#[test]
fn switching_out_of_a_two_colour_pattern_preserves_structural_ink_edits() {
    let mut p = overprint();
    p.add_ink();
    p.algorithm = Algorithm::Ascii;
    p.sync_pattern_colours();
    assert!(p.add_ink());
    let previous = p.overprint.inks.clone();
    assert!(p.remove_ink(0));
    p.sync_pattern_colours();
    assert_eq!(p.overprint.inks, previous[1..]);
    assert_eq!(p.algorithm, Algorithm::Circle);
    assert_eq!(p.algorithm_for(1, false), Algorithm::GrainTouch);
    assert_eq!(p.algorithm_for(2, false), Algorithm::GrainTouch);
    assert!(p.remove_ink(1));
    assert!(!p.remove_ink(0));
}

#[test]
fn an_empty_cell_on_the_last_plate_does_not_clip_other_inks() {
    let source = Source::new(2, 1, 2, 1, &[0, 0, 0, 255, 0, 0, 0, 0]);
    let mut p = overprint();
    p.algorithm = Algorithm::GrainTouch;
    p.overprint.inks[1].opacity = 0.;
    let output = Output::Custom {
        width: 4,
        height: 1,
    };
    for algorithm in [Algorithm::GrainTouch, Algorithm::FloydSteinberg] {
        p.set_pattern_for(
            1,
            false,
            &Params {
                algorithm,
                ..Default::default()
            },
        );
        let frame = RenderRequest::production(&source, &p, output)
            .render()
            .unwrap();
        assert_eq!(frame.masks.unwrap(), [1, 1, 1, 0], "{algorithm:?}");
        let alpha: Vec<_> = frame.px.iter().map(|px| px >> 24).collect();
        assert_eq!(alpha, [255, 191, 64, 0]);
    }
}
