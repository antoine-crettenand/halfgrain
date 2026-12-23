use halfgrain::engine::RenderRequest;
use halfgrain::engine::temporal::{MotionKind, Temporal};
use halfgrain::engine::{Source, unpack};
use halfgrain::motion::{Ease, Property, Repeat, Timeline, Track};
use halfgrain::params::*;

fn grey() -> Source {
    let (w, h) = (96, 64);
    Source::new(w, h, w, h, &[128, 128, 128, 255].repeat(w * h))
}

fn brightness(p: &Params) -> f64 {
    let f = RenderRequest::production(&grey(), p, p.output)
        .render()
        .unwrap();
    f.px.iter()
        .map(|v| {
            let [r, g, b] = unpack(*v);
            (f64::from(r) + f64::from(g) + f64::from(b)) / 3.
        })
        .sum::<f64>()
        / f.px.len() as f64
}

#[test]
fn a_positive_pulse_lightens_everywhere() {
    for mode in [Mode::Tonal, Mode::Rgb, Mode::Indexed, Mode::Cmyk] {
        for algorithm in [
            Algorithm::FloydSteinberg,
            Algorithm::Bayer8,
            Algorithm::Dots45,
            Algorithm::Wave,
        ] {
            let mut p = Params {
                mode,
                algorithm,
                output: Output::Source,
                ..Params::default()
            };
            if mode == Mode::Indexed {
                p.palette = Some(vec![Swatch::new([0; 3]), Swatch::new([255; 3])]);
            }
            let still = brightness(&p);
            p.temporal = Temporal {
                kind: MotionKind::Pulse,
                amount: 60.,
                speed: 1.,
                ..Temporal::default()
            };
            p.time = 0.25;
            let light = brightness(&p);
            p.time = 0.75;
            let dark = brightness(&p);
            println!(
                "{mode:?} {algorithm:?}: dark {dark:.0} < still {still:.0} < light {light:.0}"
            );
            assert!(
                light > still + 10. && dark < still - 10.,
                "{mode:?} {algorithm:?}"
            );
        }
    }
}

#[test]
fn tracks_ease_loop_and_ping_pong() {
    let mut t = Track::new(Property::Angle);
    t.ease = Ease::Linear;
    t.keys.insert(10, 0.);
    t.keys.insert(20, 100.);
    assert_eq!(t.value(0), Some(0.));
    assert_eq!(t.value(15), Some(50.));
    assert_eq!(t.value(30), Some(100.));
    t.repeat = Repeat::Loop;
    assert_eq!(t.value(25), Some(50.));
    t.repeat = Repeat::PingPong;
    assert_eq!(t.value(25), Some(50.));
    assert_eq!(t.value(28), Some(20.));
    assert_eq!(t.value(32), Some(20.));
    t.ease = Ease::Hold;
    t.repeat = Repeat::Once;
    assert_eq!(t.value(19), Some(0.));
    t.ease = Ease::In;
    assert!(t.value(15).unwrap() < 50.);
    t.ease = Ease::Out;
    assert!(t.value(15).unwrap() > 50.);
}

#[test]
fn tracks_drive_effect_sliders_by_id() {
    use halfgrain::engine::effects::{Effect, EffectKind, Field};
    let mut base = Params::default();
    let mut glow = Effect::new(EffectKind::Glow);
    glow.id = 7;
    base.effects = vec![Effect::new(EffectKind::Blur), glow];
    let mut t = Timeline::default();
    let mut track = Track::new(Property::Effect {
        id: 7,
        field: Field::Amount,
    });
    track.ease = Ease::Linear;
    track.keys.insert(0, 0.);
    track.keys.insert(10, 100.);
    t.tracks.push(track);
    base.effects.swap(0, 1);
    assert_eq!(t.sample(&base, 5).effects[0].amount, 50.);
    assert_eq!(t.sample(&base, 5).effects[1].amount, base.effects[1].amount);
}

#[test]
fn palettes_blend_between_keys() {
    use halfgrain::motion::PaletteTrack;
    let red = Swatch::new([220, 30, 40]);
    let blue = Swatch::new([30, 60, 220]);
    let mut track = PaletteTrack {
        ease: Ease::Linear,
        ..Default::default()
    };
    track.keys.insert(0, vec![red.clone(), Swatch::new([0; 3])]);
    track.keys.insert(10, vec![blue.clone()]);
    assert_eq!(track.value(0).unwrap()[0].print, red.print);
    assert_eq!(track.value(10).unwrap()[0].print, blue.print);
    let mid = track.value(5).unwrap();
    assert!(mid[0].print != red.print && mid[0].print != blue.print);
    assert_eq!(track.value(3).unwrap().len(), 2);
    assert_eq!(track.value(7).unwrap().len(), 1);
    track.repeat = Repeat::PingPong;
    assert_eq!(track.value(20).unwrap()[0].print, red.print);

    let base = Params {
        mode: Mode::Indexed,
        ..Params::default()
    };
    let t = Timeline {
        frames: 20,
        palette: track,
        ..Default::default()
    };
    assert!(t.palette_key(&base).is_none());
    assert_eq!(t.sample(&base, 0).palette.unwrap()[0].print, red.print);
    let tonal = Params::default();
    assert!(t.sample(&tonal, 0).palette.is_none());
}
