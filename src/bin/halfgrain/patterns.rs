use super::*;
use halfgrain::project::PatternSettings;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Parameter {
    Size,
    Pixel,
    Angle,
    Depth,
    Bleed,
}

impl Parameter {
    pub(super) fn applies(self, a: Algorithm) -> bool {
        match self {
            Self::Size => a.is_fine() && a != Algorithm::BeamModulation,
            Self::Pixel => true,
            Self::Angle => a.has_angle(),
            Self::Depth => matches!(a.group(), Group::Modulation | Group::Beam),
            Self::Bleed => {
                !matches!(a, Algorithm::LineWarp | Algorithm::BeamModulation)
                    && !matches!(a.group(), Group::Glyph | Group::Screens)
            }
        }
    }

    pub(super) fn value(self, p: &mut Params) -> &mut f64 {
        match self {
            Self::Size => &mut p.size,
            Self::Pixel if p.algorithm.is_fine() => &mut p.pixel,
            Self::Pixel => &mut p.size,
            Self::Angle => &mut p.angle,
            Self::Depth => &mut p.depth,
            Self::Bleed => &mut p.bleed,
        }
    }
}

#[derive(Default)]
pub(super) struct Editing {
    pub locks: HashMap<Parameter, f64>,
    source: Option<u64>,
    token: Arc<()>,
    requested: HashSet<Algorithm>,
}

pub(super) fn defaults(a: Algorithm) -> Params {
    let mut p = Params {
        algorithm: a,
        ..Default::default()
    };
    if a.group() == Group::Halftone {
        p.size = 3.;
    }
    p
}

fn settings_key(a: Algorithm) -> Algorithm {
    use Algorithm::*;
    match a {
        BayerHorizontal | BayerVertical => BayerHorizontal,
        Stitch | HorizontalStitch => Stitch,
        Bayer2 | Bayer8 => Bayer4,
        LinesFlat => Lines45,
        Vertical | GridDiffusion => Horizontal,
        MosaicBrick | MosaicDiamond | MosaicSquare => MosaicRound,
        SquareDot | DiamondDot | EllipseDot | ScreenLine | ScreenCrosshatch => RoundDot,
        _ if a.is_dot_shape() => Circle,
        _ => a,
    }
}

impl App {
    fn settings_for(&self, a: Algorithm) -> Params {
        let from = &self.params;
        let mut p = from.clone();
        p.algorithm = a;
        let locks = &self.patterns.locks;
        let key = settings_key(a);
        let mut previous = from.algorithm;
        if key != settings_key(previous) {
            if let Some(saved) = self.doc().and_then(|d| d.book.patterns.get(&key)) {
                saved.restore(&mut p);
                previous = saved.variant;
                p = p.sanitised();
            } else {
                PatternSettings::capture(&defaults(a)).restore(&mut p);
            }
        }
        for (&key, &value) in locks {
            if key.applies(a) {
                *key.value(&mut p) = value;
            }
        }
        if a != previous
            && a.is_dot_shape()
            && previous.is_dot_shape()
            && !locks.contains_key(&Parameter::Angle)
        {
            p.angle = (p.angle + previous.natural_angle() - a.natural_angle() + 90.)
                .rem_euclid(180.)
                - 90.;
        }
        if a == Algorithm::Contour {
            p.depth = p.depth.max(0.);
        }
        p
    }

    pub(super) fn select_pattern(&mut self, a: Algorithm) {
        if a == self.params.algorithm {
            return;
        }
        self.remember_pattern();
        for (&key, value) in &mut self.patterns.locks {
            if key == Parameter::Depth
                && self.params.algorithm == Algorithm::Contour
                && *value < 0.
                && self.params.depth == 0.
            {
                continue;
            }
            if key.applies(self.params.algorithm) {
                *value = *key.value(&mut self.params);
            }
        }
        self.params = self.settings_for(a);
    }

    pub(super) fn remember_pattern(&mut self) {
        if let Some(d) = self.docs.get_mut(self.current) {
            let a = self.params.algorithm;
            let tile = catalogue::tile_for(a).key();
            if tile == a {
                d.book.pattern_choices.remove(&tile);
            } else {
                d.book.pattern_choices.insert(tile, a);
            }
            let key = settings_key(a);
            let settings = PatternSettings::capture(&self.params);
            if settings == PatternSettings::capture(&defaults(key)) {
                d.book.patterns.remove(&key);
            } else {
                d.book.patterns.insert(key, settings);
            }
        }
    }

    pub(super) fn request_tiles(&mut self, id: u64, thumb: Arc<Source>, visible: Vec<Algorithm>) {
        if self.patterns.source != Some(id) {
            self.tiles.clear();
            self.patterns.source = Some(id);
            self.patterns.token = Arc::new(());
            self.patterns.requested.clear();
        }
        let mut jobs = Vec::new();
        for algorithm in visible {
            if !self.patterns.requested.insert(algorithm) {
                continue;
            }
            jobs.push(Params {
                highlights: [255; 3],
                background: [25, 23, 27],
                sharpen: 20.,
                output: Output::Source,
                ..defaults(algorithm)
            });
        }
        if !jobs.is_empty() {
            self.worker
                .tiles(id, thumb, Arc::downgrade(&self.patterns.token), jobs);
        }
    }
}

#[cfg(test)]
#[test]
fn line_base_angles_match_in_pixels_plates_and_svg() {
    use halfgrain::engine::RenderRequest;
    use halfgrain::params::*;
    let data: Vec<_> = (0..79 * 53)
        .flat_map(|i| {
            [
                (i * 7) as u8,
                (i * 13) as u8,
                i as u8,
                if i % 7 == 0 { 120 } else { 255 },
            ]
        })
        .collect();
    let src = Source::new(79, 53, 79, 53, &data);
    for (mode, _) in Mode::ALL {
        let render = |algorithm, angle| {
            let p = Params {
                algorithm,
                angle,
                mode,
                size: 3.,
                ..Default::default()
            };
            let f = RenderRequest::production(&src, &p, Output::Source)
                .render()
                .unwrap();
            let svg = halfgrain::vector::svg(&f, &p, false);
            (f.px, f.masks, svg)
        };
        assert_eq!(
            render(Algorithm::LinesFlat, 13.),
            render(Algorithm::Lines45, -32.)
        );
    }
}
