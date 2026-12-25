use halfgrain::{
    engine::{Quality, RenderRequest, RenderedFrame, Source, unpack},
    files::{ExportKind, export_batch},
    params::{Algorithm, Mode, Output, Params, Swatch},
};
use std::sync::Arc;

fn ramp() -> Arc<Source> {
    let bytes: Vec<_> = (0..128 * 64)
        .flat_map(|i| {
            let v = (i % 128 * 2) as u8;
            [v, v, v, 255]
        })
        .collect();
    Arc::new(Source::new(128, 64, 128, 64, &bytes))
}

fn split(mode: Mode, dark: Algorithm, light: Algorithm) -> Params {
    let mut p = Params {
        mode,
        algorithm: dark,
        output: Output::Source,
        ..Params::default()
    };
    p.split.enabled = true;
    p.split.softness = 0.;
    p.set_pattern_for(
        0,
        true,
        &Params {
            algorithm: light,
            ..Params::default()
        },
    );
    p
}

fn render(src: &Source, p: &Params) -> RenderedFrame {
    RenderRequest::production(src, p, p.output)
        .render()
        .unwrap()
}

fn side(i: usize) -> usize {
    usize::from(i % 128 >= 64)
}

#[test]
fn previous_shared_assignment_migrates_once_and_auto_is_local() {
    let mut p = split(Mode::Indexed, Algorithm::Ascii, Algorithm::Braille);
    p.ink_pair = Some([1, 2]);
    p.palette = Some([0, 80, 140, 255].map(|v| Swatch::new([v; 3])).to_vec());
    let before = render(&ramp(), &p);
    p.sync_pattern_colours();
    assert_eq!(p.split.colours.map(|c| c.ink_pair), [Some([1, 2]); 2]);
    assert_eq!(render(&ramp(), &p).px, before.px);
    for i in [0, 1] {
        p.split.colours[i].ink_pair = None;
        let saved = serde_json::to_string(&p).unwrap();
        p = serde_json::from_str::<Params>(&saved).unwrap().sanitised();
        p.sync_pattern_colours();
        assert_eq!(p.split_colour_pass(false).ink_pair, None);
        assert_eq!(
            p.split_colour_pass(true).ink_pair,
            (i == 0).then_some([1, 2])
        );
    }
    assert_eq!(p.ink_pair, Some([1, 2]));
}

#[test]
fn multi_ink_tonal_defaults_keep_the_existing_marks_and_coverage() {
    let src = ramp();
    let mut p = split(Mode::Tonal, Algorithm::Ascii, Algorithm::Bayer4);
    p.inks = 3;
    p.highlights_amount = 85.;
    p.shadows = [11, 33, 55];
    p.highlights = [213, 160, 70];
    for paper in [[0; 3], [255; 3]] {
        p.background = paper;
        let before = render(&src, &p.pattern_for(0, false));
        let after = render(&src, &p.split_colour_pass(false));
        assert_eq!(before.px, after.px);
        assert_eq!(p.split_colour_pass(true).inks, 3);
    }
}

#[test]
fn mixed_split_assigns_only_the_binary_pattern_and_keeps_the_live_palette() {
    let src = ramp();
    for binary in [0, 1] {
        let mut patterns = [Algorithm::Bayer4; 2];
        patterns[binary] = Algorithm::Ascii;
        let mut p = split(Mode::Indexed, patterns[0], patterns[1]);
        let before = render(&src, &p);
        p.split.colours[binary].ink_pair = Some([1, 4]);
        p.split.colours[1 - binary].ink_pair = Some([3, 2]);
        let after = render(&src, &p);
        assert_eq!(before.palette, after.palette);
        let palette = after.palette.unwrap();
        let mut changed = false;
        for (i, (&old, &new)) in before.px.iter().zip(&after.px).enumerate() {
            if side(i) == binary {
                assert!([palette[1].print, palette[4].print].contains(&unpack(new)));
                changed |= old != new;
            } else {
                assert_eq!(old, new);
            }
        }
        assert!(changed && p.palette.is_none());
    }
}

#[test]
fn independent_indexed_pairs_match_standalone_renders_preview_and_png() {
    let src = ramp();
    let mut p = split(Mode::Indexed, Algorithm::Ascii, Algorithm::MosaicBrick);
    p.palette = Some([0, 60, 120, 175, 255].map(|v| Swatch::new([v; 3])).to_vec());
    p.shape.glyph_negative = 1.;
    let pairs = [[1, 3], [4, 2]];
    let reference = [0, 1].map(|i| {
        p.split.colours[i].ink_pair = Some(pairs[i]);
        let mut single = p.pattern_for(0, i == 1);
        single.ink_pair = Some(pairs[i]);
        render(&src, &single)
    });
    let preview = RenderRequest::preview(&src, &p, Quality::Full, 512)
        .render()
        .unwrap();
    let path = std::env::temp_dir().join(format!("halfgrain-split-{}.png", std::process::id()));
    export_batch(&[(src, ExportKind::Image(path.clone()), p)], |_| {}).unwrap();
    let png = image::open(&path).unwrap().into_rgba8();
    std::fs::remove_file(path).unwrap();
    assert_eq!(png.dimensions(), (128, 64));
    for (i, pixel) in png.pixels().enumerate() {
        let expected = reference[side(i)].px[i];
        assert_eq!(preview.px[i], expected);
        assert_eq!(pixel.0, expected.to_le_bytes());
    }
}

#[test]
fn tonal_inks_share_paper_and_transparency_and_do_not_leak_outside_the_split() {
    let src = ramp();
    let mut p = split(Mode::Tonal, Algorithm::Ascii, Algorithm::Braille);
    let inks = [[21, 35, 64], [216, 40, 16]];
    p.background = [246, 225, 185];
    for (tone, ink) in p.split.colours.iter_mut().zip(inks) {
        tone.ink = Some(ink);
    }
    for transparent in [false, true] {
        p.knockout = transparent;
        let mut printed = [false; 2];
        let mut paper = [false; 2];
        for (i, pixel) in render(&src, &p).px.into_iter().enumerate() {
            let tone = side(i);
            if unpack(pixel) == inks[tone] {
                printed[tone] = true;
            } else {
                assert_eq!(pixel == 0, transparent);
                if !transparent {
                    assert_eq!(unpack(pixel), p.background);
                }
                paper[tone] = true;
            }
        }
        assert!(printed.into_iter().all(|v| v) && paper.into_iter().all(|v| v));
    }
    p.split.enabled = false;
    assert_eq!(
        render(&src, &p).px,
        render(&src, &p.pattern_for(0, false)).px
    );
}
