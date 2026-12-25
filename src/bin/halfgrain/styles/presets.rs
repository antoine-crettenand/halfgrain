use super::*;
use halfgrain::engine::effects::{Effect, EffectKind};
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

pub(super) static PRESETS: LazyLock<[Preset; 6]> = LazyLock::new(|| {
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
