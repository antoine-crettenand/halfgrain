use halfgrain::engine::effects::{Effect, EffectKind};
use halfgrain::engine::{RenderRequest, Source};
use halfgrain::params::*;
use std::collections::HashSet;

fn picture() -> Source {
    let (w, h) = (120, 80);
    let px: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [(x * 2) as u8, (y * 3) as u8, ((x + y) * 2) as u8, 255]
        })
        .collect();
    Source::new(w, h, w, h, &px)
}

fn base() -> Params {
    Params {
        mode: Mode::Indexed,
        palette: Some(
            [[20, 20, 40], [200, 60, 60], [60, 180, 120], [240, 230, 200]]
                .map(Swatch::new)
                .to_vec(),
        ),
        output: Output::Source,
        ..Params::default()
    }
}

#[test]
fn moving_glitches_keep_the_inks() {
    let src = picture();
    let plain = RenderRequest::production(&src, &base(), Output::Source)
        .render()
        .unwrap();
    let inks: HashSet<u32> = plain.px.iter().copied().collect();
    for kind in [EffectKind::Sort, EffectKind::Slices, EffectKind::Blocks] {
        let mut e = Effect::new(kind);
        e.amount = 80.;
        if kind == EffectKind::Blocks {
            e.spread = 100.;
        }
        let p = Params {
            effects: vec![e],
            ..base()
        };
        let f = RenderRequest::production(&src, &p, Output::Source)
            .render()
            .unwrap();
        assert_ne!(f.px, plain.px, "{kind:?} did nothing");
        assert!(
            f.px.iter().all(|c| inks.contains(c)),
            "{kind:?} made a new colour"
        );
    }
}

#[test]
fn every_effect_repeats_and_off_is_off() {
    let src = picture();
    let plain = RenderRequest::production(&src, &base(), Output::Source)
        .render()
        .unwrap();
    for kind in EffectKind::ALL {
        for before in [true, false] {
            let mut e = Effect::new(kind);
            e.before = before;
            let p = Params {
                effects: vec![e],
                ..base()
            };
            let a = RenderRequest::production(&src, &p, Output::Source)
                .render()
                .unwrap();
            let b = RenderRequest::production(&src, &p, Output::Source)
                .render()
                .unwrap();
            assert_eq!(a.px, b.px, "{kind:?} before={before} is not repeatable");
            e.on = false;
            let off = Params {
                effects: vec![e],
                ..base()
            };
            let c = RenderRequest::production(&src, &off, Output::Source)
                .render()
                .unwrap();
            assert_eq!(c.px, plain.px, "{kind:?} changed the picture while off");
        }
    }
}

#[test]
fn full_repeat_never_averages_the_first_block() {
    let src = picture();
    let mut p = base();
    p.mode = Mode::Rgb;
    p.levels = 6;
    p.algorithm = Algorithm::Bayer4;
    let render = |p: &Params| {
        RenderRequest::production(&src, p, Output::Source)
            .render()
            .unwrap()
            .px
    };
    let clean = render(&p);
    let inks: HashSet<_> = clean.iter().copied().collect();
    p.effects.push(Effect {
        amount: 100.,
        spread: 100.,
        size: 60.,
        ..Effect::new(EffectKind::Blocks)
    });
    let out = render(&p);
    assert!(out.iter().all(|c| inks.contains(c)));
    assert!(out != clean);
}

#[test]
fn effects_run_in_stage_order_and_zero_amount_is_a_bypass() {
    let src = picture();
    let mut p = base();
    let render = |p: &Params| {
        RenderRequest::production(&src, p, Output::Source)
            .render()
            .unwrap()
            .px
    };
    let clean = render(&p);
    let before = Effect {
        before: true,
        id: 1,
        ..Effect::new(EffectKind::Crt)
    };
    let after = Effect {
        id: 2,
        ..Effect::new(EffectKind::Glow)
    };
    p.effects = vec![after, before];
    let staged = render(&p);
    p.effects.swap(0, 1);
    assert!(render(&p) == staged);
    p.effects[0].before = false;
    let first = render(&p);
    p.effects.swap(0, 1);
    assert!(render(&p) != first);
    for effect in &mut p.effects {
        effect.amount = 0.;
    }
    p.effects[1].before = true;
    assert!(render(&p) == clean);
}

#[test]
fn animated_paper_uses_the_selected_seed_on_frame_zero() {
    let mut p = base();
    p.print.enabled = true;
    p.print.grain = 65.;
    p.print.seed = 99_999;
    let timeline = halfgrain::motion::Timeline {
        animate_seed: true,
        ..Default::default()
    };
    assert_eq!(timeline.sample(&p, 0).print.seed, p.print.seed);
    assert_eq!(timeline.sample(&p, 1).print.seed, 0);
}
