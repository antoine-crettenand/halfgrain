use halfgrain::engine::temporal::{MotionKind, Temporal};
use halfgrain::engine::{Quality, RenderRequest, RenderedFrame, Source, unpack};
use halfgrain::params::*;
use std::sync::Arc;

fn ramp() -> Arc<Source> {
    let (w, h) = (96, 48);
    let rgba: Vec<_> = (0..w * h)
        .flat_map(|i| {
            let v = ((i % w) * 255 / (w - 1)) as u8;
            let alpha = [0, 127, 255][(i / (w * 4)).min(2)];
            [v, v, v, alpha]
        })
        .collect();
    Arc::new(Source::new(w, h, w, h, &rgba))
}

fn settings(mode: Mode) -> Params {
    Params {
        mode,
        algorithm: Algorithm::FloydSteinberg,
        output: Output::Source,
        temporal: Temporal {
            kind: MotionKind::Shimmer,
            amount: 80.,
            ..Default::default()
        },
        time: 0.25,
        ..Default::default()
    }
}

fn render(src: &Source, p: &Params) -> RenderedFrame {
    RenderRequest::production(src, p, p.output)
        .render()
        .unwrap()
}

fn still(src: &Source, p: &Params) -> RenderedFrame {
    let mut reference = p.clone();
    reference.temporal = Temporal::default();
    render(src, &reference)
}

fn check_dots(src: &Source, p: &Params, selected: &[Rgb]) {
    let fixed = still(src, p);
    let filtered = render(src, p);
    let mut all = p.clone();
    all.temporal.inks.clear(p.mode);
    let moving = render(src, &all);
    let mut changed = vec![false; selected.len()];
    let mut protected = false;
    for (i, &dot) in fixed.px.iter().enumerate() {
        let moves = dot != moving.px[i];
        if let Some(slot) = selected.iter().position(|&ink| ink == unpack(dot)) {
            changed[slot] |= moves;
            assert_eq!(filtered.px[i], moving.px[i], "selected dot {i}");
        } else {
            protected |= moves;
            assert_eq!(filtered.px[i], dot, "unselected dot {i}");
        }
    }
    assert!(protected && changed.iter().all(|&v| v));
}

#[test]
fn indexed_diffusion_follows_printed_inks_across_non_adjacent_slots() {
    let src = ramp();
    let mut p = settings(Mode::Indexed);
    let red = [218, 34, 17];
    let blue = [18, 60, 120];
    let mut unused = Swatch::new([0; 3]);
    unused.off = true;
    let mut palette = vec![unused; 256];
    palette[0] = Swatch::new([255; 3]);
    palette[1] = Swatch::new([128; 3]);
    palette[1].print = red;
    palette[255] = Swatch::new([0; 3]);
    palette[255].print = blue;
    p.palette = Some(palette);
    p.temporal.inks.toggle(p.mode, 1);
    check_dots(&src, &p, &[red]);
    p.temporal.inks.toggle(p.mode, 255);
    check_dots(&src, &p, &[red, blue]);
}

#[test]
fn tonal_split_can_target_the_highlight_glyph_ink_alone() {
    let src = ramp();
    let mut p = settings(Mode::Tonal);
    p.temporal.kind = MotionKind::Pulse;
    p.temporal.speed = 1.;
    p.split.enabled = true;
    p.split.point = 30.;
    p.split.softness = 0.;
    let red = [218, 34, 17];
    p.split.colours[1].ink = Some(red);
    let mut glyphs = p.pattern_for(0, true);
    glyphs.algorithm = Algorithm::Braille;
    glyphs.size = 3.;
    p.set_pattern_for(0, true, &glyphs);
    assert!(p.motion_inks(None).contains(&(5, red)));
    p.temporal.inks.toggle(p.mode, 5);
    check_dots(&src, &p, &[red]);
}

#[test]
fn plate_motion_preserves_other_masks_and_composite_alpha_in_preview_and_export() {
    let src = ramp();
    for (mode, coverage) in [
        (Mode::Cmyk, 0.),
        (Mode::Overprint, 0.),
        (Mode::Overprint, 60.),
    ] {
        let mut p = settings(mode);
        p.knockout = true;
        if mode == Mode::Overprint {
            p.overprint.coverage = coverage;
            p.overprint.inks[1].x = 3.;
            p.overprint.inks[1].angle = 6.;
        }
        let fixed = still(&src, &p).masks.unwrap();
        let moving = render(&src, &p).masks.unwrap();
        p.temporal.inks.toggle(mode, 1);
        let frame = render(&src, &p);
        let preview = RenderRequest::preview(&src, &p, Quality::Full, 1024)
            .render()
            .unwrap();
        assert!(frame.px == preview.px && frame.masks == preview.masks);
        let masks = frame.masks.unwrap();
        assert!(masks != fixed && masks != moving, "{mode:?} {coverage}");
        let mixes = frame.cmyk.unwrap();
        for (i, &mask) in masks.iter().enumerate() {
            assert_eq!(mask, (moving[i] & 2) | (fixed[i] & !2), "{mode:?} dot {i}");
            let alpha = src.rgba8(i % frame.width, i / frame.width)[3];
            let expected = mixes[mask as usize] & (0xffffff | u32::from(alpha) << 24);
            assert_eq!(frame.px[i], expected, "{mode:?} dot {i}");
        }
    }
}

#[test]
fn all_motions_use_the_still_print_even_when_the_preview_is_reused() {
    use halfgrain::engine::RenderContext;
    let src = ramp();
    let mut p = settings(Mode::Indexed);
    let mut palette = [0, 115, 255].map(|v| Swatch::new([v; 3]));
    palette[1].print = [210, 45, 70];
    p.palette = Some(palette.to_vec());
    let mut ctx = RenderContext::default();
    for kind in MotionKind::ALL.into_iter().skip(1) {
        p.temporal.kind = kind;
        let reference = still(&src, &p);
        let mut changed = 0;
        for time in [0.25, 0.75] {
            p.time = time;
            p.temporal.inks.toggle(p.mode, 1);
            let filtered = ctx
                .render(RenderRequest::preview(&src, &p, Quality::Full, 1024))
                .unwrap();
            assert!(filtered.px == render(&src, &p).px);
            for (a, b) in reference.px.iter().zip(&filtered.px) {
                if a != b {
                    assert_eq!(unpack(*a), p.palette.as_ref().unwrap()[1].print, "{kind:?}");
                    changed += 1;
                }
            }
            p.temporal.inks.clear(p.mode);
        }
        assert!(changed > 0, "{kind:?}");
        // Recolour the same slot to exercise invalidation of the still print.
        p.palette.as_mut().unwrap()[1].print[1] += 5;
    }
}

#[test]
fn ink_targets_survive_temporary_palettes_and_follow_plate_removal() {
    let mut p = settings(Mode::Indexed);
    p.palette = Some([0, 128, 255].map(|v| Swatch::new([v; 3])).to_vec());
    p.temporal.inks.toggle(Mode::Indexed, 1);
    p.algorithm = Algorithm::Braille;
    p.sync_pattern_colours();
    p.palette = Some([24, 200].map(|v| Swatch::new([v; 3])).to_vec());
    p.temporal.inks.clear(Mode::Indexed);
    p.temporal.inks.toggle(Mode::Indexed, 0);
    let mut p: Params = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    p.algorithm = Algorithm::Bayer8;
    p.sync_pattern_colours();
    assert!(p.temporal.inks.selected(Mode::Indexed, 1));
    assert!(!p.temporal.inks.selected(Mode::Indexed, 0));

    p.set_colour_mode(Mode::Overprint);
    assert!(!p.temporal.inks.filtered(p.mode));
    assert!(p.add_ink());
    p.temporal.inks.toggle(p.mode, 2);
    assert!(p.remove_ink(0));
    assert!(p.temporal.inks.selected(p.mode, 1));
    assert!(!p.temporal.inks.selected(p.mode, 2));
    p.temporal.inks.clear(p.mode);
    assert!(p.temporal.inks.selected(Mode::Indexed, 1));
}

#[test]
fn smoothing_cannot_recall_hidden_marks_at_zero_strength() {
    use halfgrain::engine::Memory;
    let src = Source::new(1, 1, 1, 1, &[125, 125, 125, 255]);
    let mut p = settings(Mode::Tonal);
    p.inks = 1;
    p.highlights = [0; 3];
    p.background = [255; 3];
    p.temporal.kind = MotionKind::Pulse;
    p.temporal.speed = 1.;
    let fixed = still(&src, &p).px;
    assert_ne!(fixed, render(&src, &p).px);
    assert_eq!(unpack(fixed[0]), p.highlights);
    p.temporal.inks.toggle(p.mode, 3);
    let mut memory = Memory::default();
    for strength in [80., 0.] {
        p.temporal.amount = strength;
        let frame = RenderRequest::production(&src, &p, p.output)
            .temporal(1., &mut memory)
            .render()
            .unwrap();
        assert_eq!(frame.px, fixed);
    }
}

fn split_with_drift(selected: &Params) -> (Params, Params) {
    let mut split = selected.clone();
    split.temporal.inks.toggle(split.mode, 1);
    let drift = &mut split.temporal.other;
    drift.kind = MotionKind::Drift;
    drift.speed = -1.65;
    drift.amount = 61.;
    drift.scale = 23.;
    drift.angle = -42.;
    let mut remaining = selected.clone();
    remaining.temporal = Temporal {
        kind: drift.kind,
        speed: drift.speed,
        amount: drift.amount,
        scale: drift.scale,
        angle: drift.angle,
        ..Default::default()
    };
    (split, remaining)
}

#[test]
fn palette_morphs_split_two_motions_by_each_frames_printed_inks() {
    use halfgrain::motion::{Ease, Timeline};
    let src = ramp();
    let first = [0, 128, 255].map(|v| Swatch::new([v; 3])).to_vec();
    let second = [128, 0, 255].map(|v| Swatch::new([v; 3])).to_vec();
    let mut t = Timeline {
        frames: 8,
        fps: 8,
        seamless: true,
        ..Default::default()
    };
    t.palette.ease = Ease::Linear;
    t.palette.keys = [(0, first.clone()), (4, second), (7, first)].into();
    let selected = settings(Mode::Indexed);
    let (split, remaining) = split_with_drift(&selected);
    let mut errors = Vec::new();
    for recolour in [false, true] {
        t.palette.recolour = recolour;
        for frame in 0..=t.frames {
            let at = |params| render(&src, &t.sample(params, frame));
            let sampled = t.sample(&split, frame);
            let target = sampled.palette.as_ref().unwrap()[1].print;
            let mask = still(&src, &sampled);
            let actual = render(&src, &sampled);
            let a = at(&selected);
            let b = at(&remaining);
            let wrong = mask
                .px
                .iter()
                .enumerate()
                .filter(|&(i, &colour)| {
                    let owner = if colour != 0 && unpack(colour) == target {
                        &a
                    } else {
                        &b
                    };
                    actual.px[i] != owner.px[i]
                })
                .count();
            if wrong != 0 {
                errors.push((recolour, frame, wrong));
            }
        }
    }
    assert!(
        errors.is_empty(),
        "(recolour, frame, wrong motion pixels) {errors:?}"
    );
}

#[test]
fn captured_motion_ignores_obsolete_first_key_palettes() {
    let mut p = settings(Mode::Indexed);
    p.palette = Some([0, 128, 255].map(|v| Swatch::new([v; 3])).to_vec());
    p.temporal.inks.toggle(Mode::Indexed, 1);
    p.algorithm = Algorithm::Ascii;
    p.sync_pattern_colours();
    let mut capture = serde_json::to_value(&p).unwrap();
    let old = serde_json::json!([Swatch::new([255; 3])]);
    capture["motion_palette"] = old.clone();
    capture["standard_colours"]["motion_palette"] = old;
    let restored: Params = serde_json::from_value(capture).unwrap();
    assert_eq!(restored, p);
    let saved = serde_json::to_value(restored).unwrap();
    assert!(saved.get("motion_palette").is_none());
    assert!(saved["standard_colours"].get("motion_palette").is_none());
}

#[test]
fn split_inks_fit_each_motion_to_the_trimmed_loop_independently() {
    use halfgrain::motion::Timeline;
    let src = ramp();
    let timeline = Timeline {
        start_frame: 3,
        frames: 14,
        fps: 8,
        seamless: true,
        ..Default::default()
    };
    let mut selected = settings(Mode::Indexed);
    let red = [218, 34, 17];
    let mut palette = [0, 128, 255].map(|v| Swatch::new([v; 3]));
    palette[1].print = red;
    selected.palette = Some(palette.to_vec());
    let (mut split, remaining) = split_with_drift(&selected);
    let fixed = still(&src, &selected).px;
    let at = |p: &Params, frame| render(&src, &timeline.sample(p, frame)).px;
    split.temporal.inks.set_enabled(split.mode, false, 0);
    assert!(at(&split, 5) == at(&selected, 5));
    split.temporal.inks.set_enabled(split.mode, true, 0);

    // Shimmer fits one forward cycle and Drift fits two in reverse.
    let first = at(&split, timeline.start_frame);
    let mut moved = [false; 2];
    for frame in timeline.start_frame..=timeline.frames {
        let controls = [at(&selected, frame), at(&remaining, frame)];
        let actual = at(&split, frame);
        for (i, &dot) in fixed.iter().enumerate() {
            let group = usize::from(unpack(dot) != red);
            assert_eq!(actual[i], controls[group][i], "frame {frame}, dot {i}");
            moved[group] |= actual[i] != first[i];
        }
        if frame == timeline.frames {
            assert!(actual == first);
        }
    }
    assert_eq!(moved, [true; 2]);
}

#[test]
fn split_plates_use_their_own_motion_even_when_selected_is_off() {
    let src = ramp();
    for (mode, coverage) in [
        (Mode::Cmyk, 0.),
        (Mode::Overprint, 0.),
        (Mode::Overprint, 60.),
    ] {
        let mut selected = settings(mode);
        selected.overprint.coverage = coverage;
        for kind in [MotionKind::Shimmer, MotionKind::Off] {
            selected.temporal.kind = kind;
            let (split, remaining) = split_with_drift(&selected);
            let a = render(&src, &selected).masks.unwrap();
            let b = render(&src, &remaining).masks.unwrap();
            let actual = render(&src, &split).masks.unwrap();
            assert!(actual != a && actual != b, "{mode:?} {coverage} {kind:?}");
            for (i, &mask) in actual.iter().enumerate() {
                assert_eq!(mask, (a[i] & 2) | (b[i] & !2), "{mode:?} dot {i}");
            }
        }
    }
}
