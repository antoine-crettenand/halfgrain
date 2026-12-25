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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ToneSplit {
    pub enabled: bool,
    pub point: f64,
    pub softness: f64,
    /// Shadows and highlights share the palette and the tonal paper.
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
            point: 50.,
            softness: 10.,
            colours: Default::default(),
            independent_pairs: false,
            highlights: None,
        }
    }
}

impl ToneSplit {
    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn sanitise(&mut self) {
        self.point = bounded(self.point, 0., 100., 50.);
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
    pub opacity: f64,
    pub x: f64,
    pub y: f64,
    pub angle: f64,
}

impl Default for SpotInk {
    fn default() -> Self {
        Self {
            colour: [23, 84, 128],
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
    pub inks: [SpotInk; 2],
    pub coverage: f64,
    second: Option<Box<PatternSettings>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    inactive_primary: Option<Box<PatternSettings>>,
    #[serde(rename = "split", skip_serializing_if = "ToneSplit::is_default")]
    legacy_split: ToneSplit,
}

impl Default for Overprint {
    fn default() -> Self {
        Self {
            inks: [
                SpotInk::default(),
                SpotInk {
                    colour: [241, 85, 48],
                    ..SpotInk::default()
                },
            ],
            coverage: 0.,
            second: None,
            inactive_primary: None,
            legacy_split: ToneSplit::default(),
        }
    }
}

impl Overprint {
    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn sanitise(&mut self) {
        self.coverage = bounded(self.coverage, 0., 100., 0.);
        for ink in &mut self.inks {
            ink.opacity = bounded(ink.opacity, 0., 100., 100.);
            for n in [&mut ink.x, &mut ink.y, &mut ink.angle] {
                *n = bounded(*n, -60., 60., 0.);
            }
        }
        self.legacy_split.sanitise();
        sanitise_slot(&mut self.inactive_primary);
        sanitise_slot(&mut self.second);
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

impl Params {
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

    fn second_plate(&self, plate: usize) -> bool {
        self.mode == Mode::Overprint && plate == 1
    }

    fn slot(&self, plate: usize, highlights: bool) -> Option<&PatternSettings> {
        if highlights {
            self.split.highlights.as_deref()
        } else if self.second_plate(plate) {
            self.overprint.second.as_deref()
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
        } else if self.second_plate(plate) {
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
        } else if highlights || self.second_plate(plate) {
            PatternSettings::capture(&Params::default()).restore(&mut p);
            p.size = if highlights { 1. } else { 3. };
        }
        p
    }

    pub fn set_pattern_for(&mut self, plate: usize, highlights: bool, pattern: &Params) {
        let saved = PatternSettings::capture(pattern);
        if highlights {
            self.split.highlights = Some(Box::new(saved));
        } else if self.second_plate(plate) {
            self.overprint.second = Some(Box::new(saved));
        } else {
            self.algorithm = saved.variant;
            saved.restore(self);
        }
    }
}
