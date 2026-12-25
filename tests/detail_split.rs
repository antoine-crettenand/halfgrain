use halfgrain::{
    engine::{Quality, RenderContext, RenderRequest, RenderedFrame, Source, unpack},
    params::{Algorithm, Mode, Output, Params, SplitKind, Swatch},
};
use std::sync::Arc;

fn sample() -> Arc<Source> {
    // Two flat patches and a texture using the very same dark and light values.
    let pixels: Vec<_> = (0..256 * 64)
        .flat_map(|i| {
            let x = i % 256;
            let light = if x < 128 {
                x >= 64
            } else {
                (x + i / 256) % 2 == 0
            };
            let v = if light { 224 } else { 32 };
            [v, v, v, 255]
        })
        .collect();
    Arc::new(Source::new(256, 64, 256, 64, &pixels))
}

fn split(mode: Mode, primary: Algorithm, secondary: Algorithm) -> Params {
    let mut p = Params {
        mode,
        algorithm: primary,
        output: Output::Source,
        ..Params::default()
    };
    p.split.enabled = true;
    p.split.kind = SplitKind::Detail;
    p.set_pattern_for(
        0,
        true,
        &Params {
            algorithm: secondary,
            size: 3.,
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

fn paired_inks() -> Params {
    let mut p = split(Mode::Indexed, Algorithm::Ascii, Algorithm::Braille);
    p.palette = Some([0, 80, 160, 255].map(|v| Swatch::new([v; 3])).to_vec());
    p.split.colours[0].ink_pair = Some([0, 1]);
    p.split.colours[1].ink_pair = Some([2, 3]);
    p
}

#[test]
fn detail_uses_adjusted_local_contrast_and_preserves_each_ink_pair() {
    let src = sample();
    let p = paired_inks();
    let frame = render(&src, &p);
    for (i, &px) in frame.px.iter().enumerate() {
        match i % frame.width {
            24..40 | 88..104 => assert!(matches!(unpack(px)[0], 0 | 80)),
            160..224 => assert!(matches!(unpack(px)[0], 160 | 255)),
            _ => {}
        }
    }

    // Invisible neighbours must not add texture to a flat area.
    let holes = Source::new(8, 1, 8, 1, &[128, 128, 128, 255, 0, 0, 0, 0].repeat(4));
    assert_eq!(
        render(&holes, &p).px,
        render(&holes, &p.split_colour_pass(false)).px
    );
}

#[test]
fn higher_sensitivity_adds_fainter_texture_and_edits_refresh_the_preview() {
    let pixels: Vec<_> = (0..128 * 96)
        .flat_map(|i| {
            let contrast = [0, 2, 8, 40][i % 128 / 32];
            let v = if i % 2 == 0 {
                128 - contrast
            } else {
                128 + contrast
            };
            [v, v, v, 255]
        })
        .collect();
    let src = Arc::new(Source::new(128, 96, 128, 96, &pixels));
    let mut p = paired_inks();
    p.split.softness = 0.;
    let mut ctx = RenderContext::default();
    let mut check = |p: &Params| {
        let preview = ctx
            .render(RenderRequest::preview(&src, p, Quality::Full, 512))
            .unwrap();
        assert_eq!(preview.px, render(&src, p).px);
        let detailed = |i| unpack(preview.px[i])[0] >= 160;
        assert!(!detailed(0));
        [16, 48, 80, 112].map(|x| detailed(32 * 128 + x))
    };
    for (sensitivity, expected) in [
        (20., [false, false, false, true]),
        (50., [false, false, true, true]),
        (85., [false, true, true, true]),
    ] {
        p.split.sensitivity = sensitivity;
        assert_eq!(check(&p), expected);
    }
    p.out_low = 128.;
    p.out_high = 128.;
    p.split.sensitivity = 99.;
    p.split.softness = 100.;
    assert_eq!(check(&p), [false; 4]);
}

#[test]
fn sensitivity_endpoints_and_soft_split_keep_cmyk_plates_in_sync() {
    let src = sample();
    let mut p = split(Mode::Cmyk, Algorithm::Atkinson, Algorithm::Lines45);
    p.output = Output::Custom {
        width: 191,
        height: 45,
    };
    p.split.softness = 80.;
    let passes = [false, true].map(|side| render(&src, &p.pattern_for(0, side)));
    assert!(passes[0].masks != passes[1].masks);
    for (sensitivity, pass) in [0., 100.].into_iter().zip(&passes) {
        p.split.sensitivity = sensitivity;
        let frame = render(&src, &p);
        assert_eq!(frame.px, pass.px);
        assert_eq!(frame.masks, pass.masks);
    }

    p.split.sensitivity = 50.;
    let mixed = render(&src, &p);
    assert!(passes.iter().all(|pass| mixed.masks != pass.masks));
    for quality in Quality::ALL {
        let preview = RenderRequest::preview(&src, &p, quality, 512)
            .render()
            .unwrap();
        assert_eq!(preview.px, mixed.px);
        assert_eq!(preview.masks, mixed.masks);
    }
    for (i, mask) in mixed.masks.unwrap().into_iter().enumerate() {
        assert!(
            passes
                .iter()
                .any(|pass| pass.px[i] == mixed.px[i] && pass.masks.as_ref().unwrap()[i] == mask)
        );
    }
}

#[test]
fn splits_default_to_tone_and_preserve_both_thresholds() {
    let mut p: Params = serde_json::from_str(r#"{"split":{"enabled":true,"point":37}}"#).unwrap();
    assert_eq!(p.split.kind, SplitKind::Tone);
    assert_eq!(p.split.sensitivity, 50.);
    p.split.kind = SplitKind::Detail;
    p.split.sensitivity = 71.;
    let encoded = serde_json::to_vec(&p).unwrap();
    let restored = serde_json::from_slice::<Params>(&encoded)
        .unwrap()
        .sanitised();
    assert_eq!(restored.split, p.split);
    p.split.sensitivity = f64::NAN;
    assert_eq!(p.sanitised().split.sensitivity, 50.);
}
