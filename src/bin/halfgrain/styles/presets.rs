use super::*;
use halfgrain::engine::effects::{Effect, EffectKind};
use halfgrain::engine::print::{Print, STOCKS};
use std::sync::LazyLock;

pub(super) struct Preset {
    pub name: &'static str,
    pub hint: &'static str,
    pub params: Params,
}

impl Preset {
    fn new(name: &'static str, hint: &'static str, params: Params) -> Self {
        Self {
            name,
            hint,
            params: params.sanitised(),
        }
    }
}

pub(super) static PRESETS: LazyLock<[Preset; 9]> = LazyLock::new(|| {
    [
        Preset::new(
            "Cyanotype",
            "Fine diffusion in two blues on pale paper.",
            Params {
                algorithm: Algorithm::FloydSteinberg,
                serpentine: true,
                inks: 2,
                shadows: [8, 28, 71],
                highlights: [29, 93, 164],
                background: [216, 241, 234],
                black: 22.,
                mid: 119.,
                white: 230.,
                sharpen: 24.,
                ..Params::default()
            },
        ),
        Preset::new(
            "Newsprint",
            "Charcoal dots on warm, uncoated paper.",
            Params {
                algorithm: Algorithm::Dots45,
                size: 3.,
                highlights: [34, 31, 31],
                background: [237, 230, 210],
                black: 18.,
                white: 239.,
                noise: 6.,
                sharpen: 28.,
                ..Params::default()
            },
        ),
        Preset::new(
            "Poolside",
            "Overlapping teal and vermilion plates, slightly out of register.",
            poolside(),
        ),
        Preset::new(
            "Etching",
            "Diagonal copper lines break into stippling in the highlights.",
            etching(),
        ),
        Preset::new(
            "Night bus",
            "An ordered pixel grid in indigo, violet and coral.",
            Params {
                mode: Mode::Indexed,
                algorithm: Algorithm::Bayer8,
                size: 2.,
                colours: 5,
                palette: Some(
                    [
                        [16, 17, 43],
                        [68, 54, 135],
                        [178, 65, 142],
                        [252, 122, 107],
                        [255, 222, 171],
                    ]
                    .map(Swatch::new)
                    .to_vec(),
                ),
                spread: 72.,
                saturation: -28.,
                ..Params::default()
            },
        ),
        Preset::new(
            "Terminal",
            "Glowing green type on a dark screen.",
            Params {
                algorithm: Algorithm::DenseAscii,
                highlights: [152, 245, 182],
                background: [9, 26, 27],
                black: 48.,
                mid: 128.,
                white: 210.,
                invert: true,
                effects: vec![Effect {
                    amount: 42.,
                    size: 4.,
                    ..Effect::new(EffectKind::Glow)
                }],
                ..Params::default()
            },
        ),
        Preset::new(
            "Riso duo",
            "Cobalt shadows and fluorescent pink on uncoated stock.",
            riso(
                STOCKS[3],
                1.,
                20.,
                &[
                    ([13, 69, 178], [10., 92., 210.], [0., 0.]),
                    ([255, 62, 136], [12., 146., 244.], [1., -1.]),
                ],
            ),
        ),
        Preset::new(
            "Riso trio",
            "Mint, pink and sunflower yellow with coarse grain on cotton.",
            riso(
                STOCKS[6],
                1.5,
                24.,
                &[
                    ([64, 195, 175], [20., 137., 252.], [0., 0.]),
                    ([255, 104, 161], [6., 85., 202.], [-1., 1.]),
                    ([255, 196, 54], [3., 104., 219.], [2., 0.]),
                ],
            ),
        ),
        Preset::new(
            "Riso quartet",
            "Fine teal, yellow and hot pink grain with a deep violet shadow plate.",
            riso(
                STOCKS[1],
                1.,
                11.,
                &[
                    ([0, 146, 161], [5., 120., 228.], [0., 0.]),
                    ([255, 218, 26], [11., 95., 212.], [0., 1.]),
                    ([249, 62, 114], [8., 96., 210.], [-1., 0.]),
                    ([87, 42, 116], [2., 73., 179.], [1., 1.]),
                ],
            ),
        ),
    ]
});

fn poolside() -> Params {
    let mut p = Params {
        mode: Mode::Overprint,
        algorithm: Algorithm::Circle,
        size: 3.,
        angle: 15.,
        black: 12.,
        white: 234.,
        mid: 112.,
        saturation: -18.,
        ..Params::default()
    };
    p.overprint.inks[0].colour = [0, 121, 132];
    p.overprint.inks[1].colour = [246, 84, 56];
    p.overprint.inks[1].x = 2.;
    p.overprint.inks[1].y = -1.;
    p.overprint.coverage = 4.;
    p.set_pattern_for(
        1,
        false,
        &Params {
            algorithm: Algorithm::BlueNoise,
            size: 2.,
            ..Params::default()
        },
    );
    p
}

fn etching() -> Params {
    let mut p = Params {
        algorithm: Algorithm::Lines45,
        size: 2.,
        highlights: [91, 43, 28],
        background: [255, 222, 171],
        black: 24.,
        white: 242.,
        sharpen: 40.,
        ..Params::default()
    };
    p.split.enabled = true;
    p.split.point = 63.;
    p.split.softness = 18.;
    p
}

fn riso(
    (_, paper, grain, fibre): (&str, Rgb, f64, f64),
    size: f64,
    cluster: f64,
    plates: &[(Rgb, [f64; 3], [f64; 2])],
) -> Params {
    let mut p = Params {
        mode: Mode::Overprint,
        algorithm: Algorithm::GrainTouch,
        size,
        print: Print {
            enabled: true,
            paper,
            grain,
            fibre,
            softness: 73.,
            pressure: 6.,
            dropout: 1.,
            ..Default::default()
        },
        ..Params::default()
    };
    p.shape.cluster = cluster;
    for (i, &(colour, [black, mid, white], [x, y])) in plates.iter().enumerate() {
        if i >= p.overprint.inks.len() {
            p.add_ink();
        }
        let ink = &mut p.overprint.inks[i];
        ink.colour = colour;
        [ink.black, ink.mid, ink.white] = [black, mid, white];
        [ink.x, ink.y] = [x, y];
        if i > 0 {
            let pattern = p.pattern_for(0, false);
            p.set_pattern_for(i, false, &pattern);
        }
    }
    p
}
