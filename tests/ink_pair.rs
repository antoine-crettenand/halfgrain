use halfgrain::{engine::*, params::*};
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

fn render(src: &Source, p: &Params) -> RenderedFrame {
    RenderRequest::production(src, p, Output::Source)
        .render()
        .unwrap()
}

#[test]
fn automatic_pair_matches_originals_and_returns_visible_palette_indices() {
    let mut inks = [0, 100, 140, 250, 255].map(|v| Swatch::new([v; 3]));
    inks[0].print = [240; 3];
    inks[4].off = true;
    assert_eq!(indexed_pair(&inks, None), Some([0, 3]));
    assert_eq!(indexed_pair(&inks, Some([2, 1])), Some([2, 1]));
    inks[0].merged = Some(2);
    inks[0].print = inks[2].print;
    for invalid in [[0, 1], [1, 4], [1, 1], [99, 2]] {
        assert_eq!(indexed_pair(&inks, Some(invalid)), Some([2, 3]));
    }
    assert_eq!(indexed_pair(&inks[1..2], None), Some([0, 0]));
    assert_eq!(indexed_pair(&[], None), None);
}

#[test]
fn explicit_pair_changes_only_the_printed_endpoints() {
    let src = ramp();
    let mut inks = [0, 70, 180, 255].map(|v| Swatch::new([v; 3]));
    inks[1].print = [215, 108, 37];
    inks[2].print = [26, 32, 81];
    for algorithm in [Algorithm::Ascii, Algorithm::MosaicRound] {
        let mut p = Params {
            algorithm,
            mode: Mode::Indexed,
            palette: Some(inks.to_vec()),
            ..Params::default()
        };
        let auto = render(&src, &p);
        p.ink_pair = Some([2, 1]);
        let manual = render(&src, &p);
        assert_eq!(manual.palette, p.palette);
        assert_eq!(coverage(&manual).len(), 2);
        for (&before, &after) in auto.px.iter().zip(&manual.px) {
            let i = if unpack(before) == [0; 3] { 2 } else { 1 };
            assert_eq!(unpack(after), inks[i].print);
        }
        p.ink_pair = Some([99, 1]);
        assert_eq!(render(&src, &p).px, auto.px);
    }
}

#[test]
fn rounded_ascii_cells_use_the_paper_role_including_negative() {
    let src = ramp();
    let mut p = Params {
        algorithm: Algorithm::Ascii,
        mode: Mode::Indexed,
        palette: Some([0, 70, 180, 255].map(|v| Swatch::new([v; 3])).to_vec()),
        pixel: 4.,
        size: 6.,
        round_dots: true,
        ..Params::default()
    };
    for (pair, dark, light) in [(None, 0, 255), (Some([2, 1]), 180, 70)] {
        p.ink_pair = pair;
        for (negative, paper) in [(0., light), (1., dark)] {
            p.shape.glyph_negative = negative;
            let frame = render(&src, &p);
            assert_eq!(unpack(frame.px[0]), [paper; 3]);
            assert_eq!(coverage(&frame).len(), 2);
        }
    }
}

#[test]
fn rounded_pixels_change_the_marks_only_at_sufficient_output_size() {
    let src = ramp();
    for algorithm in [Algorithm::Ascii, Algorithm::MosaicDiamond] {
        let mut p = Params {
            algorithm,
            size: 7.,
            pixel: 4.,
            ..Params::default()
        };
        for width in [64, 96, 128] {
            let output = Output::Custom {
                width,
                height: width / 2,
            };
            let draw = |p: &Params| {
                RenderRequest::production(&src, p, output)
                    .render()
                    .unwrap()
                    .px
            };
            p.round_dots = false;
            let square = draw(&p);
            p.round_dots = true;
            let round = draw(&p);
            assert_eq!(square != round, width == 128, "{algorithm:?} at {width}");
        }
    }
}

#[test]
fn a_split_uses_the_live_pair_only_on_the_binary_pass() {
    let src = ramp();
    let mut p = Params {
        mode: Mode::Indexed,
        colours: 4,
        algorithm: Algorithm::Bayer4,
        ..Params::default()
    };
    let original = render(&src, &p);
    p.ink_pair = Some([1, 2]);
    assert_eq!(render(&src, &p).px, original.px);
    let mut ascii = p.clone();
    ascii.algorithm = Algorithm::Ascii;
    p.set_pattern_for(0, true, &ascii);
    p.split.enabled = true;
    p.split.softness = 0.;
    let mixed = render(&src, &p);
    let preview = RenderRequest::preview(&src, &p, Quality::Full, 512)
        .render()
        .unwrap();
    assert_eq!(mixed.px, preview.px);
    let palette = mixed.palette.unwrap();
    assert_eq!(palette.len(), 4);
    for (i, &px) in mixed.px.iter().enumerate() {
        if i % 128 < 64 {
            assert_eq!(px, original.px[i]);
        } else {
            assert!([palette[1].print, palette[2].print].contains(&unpack(px)));
        }
    }
}
