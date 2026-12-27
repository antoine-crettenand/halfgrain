use super::*;
use crate::project::PatternSettings;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ToneColours {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ink_pair: Option<[usize; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ink: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
}

fn empty_colours(colours: &[ToneColours; 2]) -> bool {
    *colours == [ToneColours::default(); 2]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitKind {
    #[default]
    Tone,
    Detail,
}

impl SplitKind {
    fn is_tone(&self) -> bool {
        *self == Self::Tone
    }
}

fn default_sensitivity(value: &f64) -> bool {
    *value == 50.
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ToneSplit {
    pub enabled: bool,
    #[serde(skip_serializing_if = "SplitKind::is_tone")]
    pub kind: SplitKind,
    pub point: f64,
    #[serde(skip_serializing_if = "default_sensitivity")]
    pub sensitivity: f64,
    pub softness: f64,
    /// Both passes share the palette and the tonal paper.
    #[serde(skip_serializing_if = "empty_colours")]
    pub colours: [ToneColours; 2],
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(super) independent_pairs: bool,
    highlights: Option<Box<PatternSettings>>,
}

impl Default for ToneSplit {
    fn default() -> Self {
        Self {
            enabled: false,
            kind: SplitKind::Tone,
            point: 50.,
            sensitivity: 50.,
            softness: 10.,
            colours: Default::default(),
            independent_pairs: false,
            highlights: None,
        }
    }
}

impl ToneSplit {
    pub fn labels(&self) -> [&'static str; 2] {
        match self.kind {
            SplitKind::Tone => ["Shadows", "Highlights"],
            SplitKind::Detail => ["Smooth", "Detailed"],
        }
    }

    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn sanitise(&mut self) {
        self.point = bounded(self.point, 0., 100., 50.);
        self.sensitivity = bounded(self.sensitivity, 0., 100., 50.);
        self.softness = bounded(self.softness, 0., 100., 10.);
        for tone in &mut self.colours {
            tone.amount = tone.amount.map(|v| bounded(v, 0., 100., 50.));
        }
        sanitise_slot(&mut self.highlights);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SpotInk {
    pub colour: Rgb,
    pub black: f64,
    pub mid: f64,
    pub white: f64,
    pub invert: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reference: Option<Rgb>,
    pub opacity: f64,
    pub x: f64,
    pub y: f64,
    pub angle: f64,
}

impl Default for SpotInk {
    fn default() -> Self {
        Self {
            colour: [23, 84, 128],
            black: 0.,
            mid: 128.,
            white: 255.,
            invert: false,
            reference: None,
            opacity: 100.,
            x: 0.,
            y: 0.,
            angle: 0.,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Overprint {
    pub inks: Vec<SpotInk>,
    pub coverage: f64,
    second: Option<Box<PatternSettings>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    third: Option<Box<PatternSettings>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fourth: Option<Box<PatternSettings>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    inactive_primary: Option<Box<PatternSettings>>,
}

impl Default for Overprint {
    fn default() -> Self {
        Self {
            inks: vec![
                SpotInk::default(),
                SpotInk {
                    colour: [241, 85, 48],
                    ..SpotInk::default()
                },
            ],
            coverage: 0.,
            second: None,
            third: None,
            fourth: None,
            inactive_primary: None,
        }
    }
}

impl SpotInk {
    pub(crate) fn separation_colour(&self) -> Rgb {
        self.reference.unwrap_or(self.colour)
    }
}

impl Overprint {
    pub fn locked(&self) -> bool {
        self.inks.iter().all(|ink| ink.reference.is_some())
    }

    pub fn set_locked(&mut self, locked: bool) {
        for ink in &mut self.inks {
            ink.reference = locked.then(|| ink.separation_colour());
        }
    }

    fn patterns_mut(&mut self) -> [&mut Option<Box<PatternSettings>>; 3] {
        [&mut self.second, &mut self.third, &mut self.fourth]
    }

    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn sanitise(&mut self) {
        self.coverage = bounded(self.coverage, 0., 100., 0.);
        self.inks.truncate(4);
        if self.inks.len() < 2 {
            self.inks
                .extend(Self::default().inks.into_iter().skip(self.inks.len()));
        }
        if !self.locked() {
            self.set_locked(false);
        }
        for ink in &mut self.inks {
            ink.black = bounded(ink.black, 0., 247., 0.);
            ink.white = bounded(ink.white, ink.black + 8., 255., 255.);
            ink.mid = bounded(ink.mid, ink.black, ink.white, 128.).clamp(ink.black, ink.white);
            ink.opacity = bounded(ink.opacity, 0., 100., 100.);
            for n in [&mut ink.x, &mut ink.y, &mut ink.angle] {
                *n = bounded(*n, -60., 60., 0.);
            }
        }
        sanitise_slot(&mut self.inactive_primary);
        let n = self.inks.len() - 1;
        for (i, slot) in self.patterns_mut().into_iter().enumerate() {
            if i < n {
                sanitise_slot(slot);
            } else {
                *slot = None;
            }
        }
    }
}

fn sanitise_slot(slot: &mut Option<Box<PatternSettings>>) {
    if let Some(settings) = slot {
        let mut p = Params::default();
        settings.restore(&mut p);
        p.algorithm = settings.variant;
        p.sanitise_pattern();
        **settings = PatternSettings::capture(&p);
    }
}

impl Algorithm {
    fn continuous_lines(self) -> bool {
        matches!(self, Self::LineWarp | Self::BeamModulation)
    }
}

impl Params {
    pub(crate) fn screen_slots(&mut self) -> impl Iterator<Item = &mut Option<ScreenMap>> {
        let o = &mut self.overprint;
        let passes = [
            &mut self.split.highlights,
            &mut o.second,
            &mut o.third,
            &mut o.fourth,
            &mut o.inactive_primary,
        ];
        std::iter::once(&mut self.screen)
            .chain(passes.into_iter().flatten().map(|pass| &mut pass.screen))
    }

    pub(super) fn sanitise_print_patterns(&mut self) {
        self.split.sanitise();
        self.overprint.sanitise();
        if self.mode == Mode::Overprint
            && self.split.enabled
            && self.overprint.inactive_primary.is_none()
        {
            self.overprint.inactive_primary = Some(Box::new(PatternSettings::capture(self)));
        }
    }

    pub fn split_enabled(&self) -> bool {
        self.mode != Mode::Overprint && self.split.enabled
    }

    pub fn multiple_patterns(&self) -> bool {
        self.mode == Mode::Overprint || self.split_enabled()
    }

    /// Patterns that use the shared colour controls instead of a dedicated ink pair.
    pub fn colour_passes(&self) -> impl Iterator<Item = Algorithm> {
        std::iter::once(self.algorithm)
            .chain(self.split_enabled().then(|| self.algorithm_for(0, true)))
            .filter(|a| !a.two_colour())
    }

    pub fn has_continuous_rgb(&self) -> bool {
        self.mode == Mode::Rgb && self.colour_passes().any(Algorithm::continuous_lines)
    }

    pub fn uses_rgb_steps(&self) -> bool {
        self.mode == Mode::Rgb && self.colour_passes().any(|a| !a.continuous_lines())
    }

    pub fn uses_spread(&self) -> bool {
        self.colour_passes().any(|a| match self.mode {
            Mode::Tonal | Mode::Overprint => false,
            _ if a.continuous_lines() => false,
            // Indexed uses Spread to mix swatches even with fixed screen thresholds.
            Mode::Indexed => true,
            Mode::Rgb | Mode::Cmyk => {
                a.group() != Group::Screens && !matches!(a, Algorithm::Text | Algorithm::XeroxGrain)
            }
        })
    }

    pub fn set_colour_mode(&mut self, mode: Mode) {
        if (self.mode == Mode::Overprint) != (mode == Mode::Overprint) {
            let previous = self.overprint.inactive_primary.take();
            if self.split.enabled {
                self.overprint.inactive_primary = Some(Box::new(PatternSettings::capture(self)));
                if let Some(pattern) = previous {
                    self.algorithm = pattern.variant;
                    pattern.restore(self);
                }
            }
        }
        self.mode = mode;
    }

    pub fn add_ink(&mut self) -> bool {
        let n = self.overprint.inks.len();
        if self.mode != Mode::Overprint || !(2..4).contains(&n) {
            return false;
        }
        let colour = [[255, 207, 27], [83, 49, 108]][n - 2];
        self.overprint.inks.push(SpotInk {
            colour,
            reference: self.overprint.locked().then_some(colour),
            ..SpotInk::default()
        });
        let pattern = Params {
            algorithm: Algorithm::GrainTouch,
            size: 1.5,
            ..Params::default()
        };
        self.set_pattern_for(n, false, &pattern);
        if let Some(previous) = &mut self.standard_colours {
            previous.spot_inks.push(self.overprint.inks[n]);
        }
        true
    }

    pub fn remove_ink(&mut self, index: usize) -> bool {
        let count = self.overprint.inks.len();
        if self.mode != Mode::Overprint || !(3..=4).contains(&count) || index >= count {
            return false;
        }
        // Ink 1 uses the document's primary pattern, including its timeline tracks.
        if index == 0 {
            let next = self.pattern_for(1, false);
            self.set_pattern_for(0, false, &next);
        }
        let slots = self.overprint.patterns_mut();
        for i in index.max(1)..count - 1 {
            *slots[i - 1] = slots[i].take();
        }
        *slots[count - 2] = None;
        self.overprint.inks.remove(index);
        self.temporal.inks.remap(Mode::Overprint, |slot| {
            (slot != index).then(|| slot - usize::from(slot > index))
        });
        if let Some(previous) = &mut self.standard_colours
            && index < previous.spot_inks.len()
        {
            previous.spot_inks.remove(index);
        }
        true
    }

    fn secondary_plate(&self, plate: usize) -> bool {
        self.mode == Mode::Overprint && (1..self.overprint.inks.len().min(4)).contains(&plate)
    }

    fn slot(&self, plate: usize, highlights: bool) -> Option<&PatternSettings> {
        if highlights {
            self.split.highlights.as_deref()
        } else if self.secondary_plate(plate) {
            let o = &self.overprint;
            [&o.second, &o.third, &o.fourth][plate - 1].as_deref()
        } else {
            None
        }
    }

    pub fn algorithm_for(&self, plate: usize, highlights: bool) -> Algorithm {
        if let Some(saved) = self.slot(plate, highlights) {
            return saved.variant;
        }
        if highlights {
            Algorithm::Stipple
        } else if self.secondary_plate(plate) {
            Algorithm::Circle
        } else {
            self.algorithm
        }
    }

    pub fn pattern_for(&self, plate: usize, highlights: bool) -> Params {
        let mut p = self.clone();
        p.split = ToneSplit::default();
        p.overprint = Overprint::default();
        p.algorithm = self.algorithm_for(plate, highlights);
        if let Some(saved) = self.slot(plate, highlights) {
            saved.restore(&mut p);
        } else if highlights || self.secondary_plate(plate) {
            PatternSettings::capture(&Params::default()).restore(&mut p);
            p.size = if highlights { 1. } else { 3. };
        }
        p
    }

    pub fn set_pattern_for(&mut self, plate: usize, highlights: bool, pattern: &Params) {
        let saved = PatternSettings::capture(pattern);
        if highlights {
            self.split.highlights = Some(Box::new(saved));
        } else if self.secondary_plate(plate) {
            *self.overprint.patterns_mut()[plate - 1] = Some(Box::new(saved));
        } else {
            self.algorithm = saved.variant;
            saved.restore(self);
        }
    }
}
