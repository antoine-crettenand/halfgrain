use super::*;
use halfgrain::project::PatternSettings;
use std::collections::HashSet;

pub(super) use halfgrain::project::PatternParameter as Parameter;

#[derive(Default)]
pub(super) struct Editing {
    source: Option<u64>,
    token: Arc<()>,
    requested: HashSet<Algorithm>,
    pub(super) target: Target,
    // Colour edits must not switch the variable-height Pattern section above them.
    pub(super) colour_plate: usize,
    pub(super) solo: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Target {
    pub(super) plate: usize,
    pub(super) highlights: bool,
}

impl Target {
    pub(super) fn active(self, p: &Params) -> Self {
        let plate = if p.mode == Mode::Overprint {
            self.plate.min(p.overprint.inks.len().saturating_sub(1))
        } else {
            0
        };
        Self {
            plate,
            highlights: self.highlights && p.split_enabled(),
        }
    }

    pub(super) fn algorithm(self, p: &Params) -> Algorithm {
        p.algorithm_for(self.plate, self.highlights)
    }

    pub(super) fn view(self, p: &Params) -> std::borrow::Cow<'_, Params> {
        if self == Self::default() {
            std::borrow::Cow::Borrowed(p)
        } else {
            std::borrow::Cow::Owned(p.pattern_for(self.plate, self.highlights))
        }
    }

    pub(super) fn edit<T>(self, p: &mut Params, edit: impl FnOnce(&mut Params) -> T) -> T {
        if self == Self::default() {
            return edit(p);
        }
        let mut current = p.pattern_for(self.plate, self.highlights);
        let before = PatternSettings::capture(&current);
        let result = edit(&mut current);
        if PatternSettings::capture(&current) != before {
            p.set_pattern_for(self.plate, self.highlights, &current);
        }
        result
    }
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

fn apply_locks(p: &mut Params, locks: &HashMap<Parameter, f64>) {
    for (&key, &value) in locks {
        apply_lock(p, key, value);
    }
}

fn apply_lock(p: &mut Params, key: Parameter, value: f64) {
    if key.applies(p.algorithm) {
        *key.value(p) = if key == Parameter::Depth && p.algorithm == Algorithm::Contour {
            value.max(0.)
        } else {
            value
        };
    }
}

fn remember_locks(locks: &mut HashMap<Parameter, f64>, p: &mut Params) {
    for (&key, value) in locks {
        if key == Parameter::Depth
            && p.algorithm == Algorithm::Contour
            && *value < 0.
            && p.depth == 0.
        {
            continue;
        }
        if key.applies(p.algorithm) {
            *value = *key.value(p);
        }
    }
}

fn active_targets(p: &Params) -> impl Iterator<Item = Target> + use<> {
    let split = p.split_enabled();
    let count = if split {
        2
    } else if p.mode == Mode::Overprint {
        p.overprint.inks.len()
    } else {
        1
    };
    (0..count).map(move |i| Target {
        plate: if split { 0 } else { i },
        highlights: split && i == 1,
    })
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
    pub(super) fn pattern_target(&self) -> Target {
        self.patterns.target.active(&self.store.active.params)
    }

    pub(super) fn active_algorithm(&self) -> Algorithm {
        self.pattern_target().algorithm(&self.store.active.params)
    }

    fn settings_for(&self, a: Algorithm) -> Params {
        let target = self.pattern_target();
        let mut p = self
            .store
            .active
            .params
            .pattern_for(target.plate, target.highlights);
        let mut previous = p.algorithm;
        p.algorithm = a;
        let empty = HashMap::new();
        let locks = self.doc().map_or(&empty, |doc| &doc.book.pattern_locks);
        let key = settings_key(a);
        let mut sanitise = !locks.is_empty();
        if key != settings_key(previous) {
            if let Some(saved) = self.doc().and_then(|d| d.book.patterns.get(&key)) {
                saved.restore(&mut p);
                previous = saved.variant;
                sanitise = true;
            } else {
                PatternSettings::capture(&defaults(a)).restore(&mut p);
            }
        }
        apply_locks(&mut p, locks);
        if sanitise {
            p = p.sanitised();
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
        if a == self.active_algorithm() {
            return;
        }
        self.remember_pattern();
        let target = self.pattern_target();
        let p = self.settings_for(a);
        self.store
            .active
            .params
            .set_pattern_for(target.plate, target.highlights, &p);
        self.sync_pattern_colours();
        self.sync_pattern_locks();
    }

    pub(super) fn sync_pattern_colours(&mut self) {
        let p = &mut self.store.active.params;
        let paired = p.standard_colours.is_some();
        p.sync_pattern_colours();
        if paired != p.standard_colours.is_some() {
            self.selected.clear();
            self.palettes.sampling = None;
            self.extracted = None;
        }
    }

    fn visit_linked_patterns(
        &mut self,
        mut visit: impl FnMut(&mut HashMap<Parameter, f64>, &mut Params),
    ) {
        if let Some((doc, editor)) = self.store.editing()
            && editor.params.multiple_patterns()
            && !doc.book.pattern_locks.is_empty()
        {
            for target in active_targets(&editor.params) {
                target.edit(&mut editor.params, |p| {
                    visit(&mut doc.book.pattern_locks, p)
                });
            }
        }
    }

    pub(super) fn sync_pattern_locks(&mut self) {
        self.visit_linked_patterns(|locks, p| apply_locks(p, locks));
    }

    pub(super) fn restore_pattern_lock_values(&mut self) {
        self.visit_linked_patterns(remember_locks);
    }

    /// Applying a complete look preserves its pixels. Keep a link only when all
    /// applicable passes agree. A setting unsupported by every pass stays dormant.
    pub(super) fn rebase_pattern_locks(&mut self) {
        let Some((doc, editor)) = self.store.editing() else {
            return;
        };
        let locks = &mut doc.book.pattern_locks;
        if locks.is_empty() {
            return;
        }
        let mut seen = HashSet::new();
        for target in active_targets(&editor.params) {
            target.edit(&mut editor.params, |p| {
                locks.retain(|&key, value| {
                    if !key.applies(p.algorithm) {
                        return true;
                    }
                    let incoming = *key.value(p);
                    if seen.insert(key) {
                        *value = incoming;
                    }
                    *value == incoming
                });
            });
        }
    }

    pub(super) fn remember_pattern(&mut self) {
        let target = self.pattern_target();
        if let Some((d, editor)) = self.store.editing() {
            if !editor.params.multiple_patterns() {
                remember_locks(&mut d.book.pattern_locks, &mut editor.params);
            }
            let p = target.view(&editor.params);
            let a = p.algorithm;
            let tile = catalogue::tile_for(a).key();
            if tile == a {
                d.book.pattern_choices.remove(&tile);
            } else {
                d.book.pattern_choices.insert(tile, a);
            }
            let key = settings_key(a);
            let settings = PatternSettings::capture(&p);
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
