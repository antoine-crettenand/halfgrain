use super::*;

/// The editable colour controls that a temporary two-colour treatment can replace.
/// Other settings (including the multi-ink accents and RGB levels) stay in Params.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StandardColours {
    mode: Mode,
    inks: usize,
    highlights: Rgb,
    highlights_amount: f64,
    background: Rgb,
    knockout: bool,
    pub(super) spot_inks: Vec<SpotInk>,
    coverage: f64,
    colours: usize,
    palette: Option<Vec<Swatch>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    indexed_motion: Option<[u32; 8]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recolour_reference: Option<Vec<Rgb>>,
    #[serde(default, skip_serializing, rename = "motion_palette")]
    ignored_motion_palette: serde::de::IgnoredAny,
    locked: Vec<Rgb>,
    disabled_inks: Vec<Rgb>,
    ink_edits: Vec<(Rgb, Rgb)>,
}

impl StandardColours {
    fn capture(p: &Params) -> Self {
        Self {
            mode: p.mode,
            inks: p.inks,
            highlights: p.highlights,
            highlights_amount: p.highlights_amount,
            background: p.background,
            knockout: p.knockout,
            spot_inks: p.overprint.inks.clone(),
            coverage: p.overprint.coverage,
            colours: p.colours,
            palette: p.palette.clone(),
            indexed_motion: (p.temporal.inks.indexed != [0; 8]).then_some(p.temporal.inks.indexed),
            recolour_reference: p.recolour_reference.clone(),
            ignored_motion_palette: Default::default(),
            locked: p.locked.clone(),
            disabled_inks: p.disabled_inks.clone(),
            ink_edits: p.ink_edits.clone(),
        }
    }

    fn same_palette(&self, p: &Params) -> bool {
        match (&self.palette, &p.palette) {
            (Some(before), Some(now)) => {
                before.len() == now.len()
                    && before.iter().zip(now).all(|(a, b)| a.source == b.source)
            }
            (None, None) => self.colours == p.colours && self.locked == p.locked,
            _ => false,
        }
    }

    fn restore(self, p: &mut Params) {
        // An explicit split must stay visible, even when we came from Overprint.
        if self.mode != Mode::Overprint || !p.split.enabled {
            p.set_colour_mode(self.mode);
        }
        p.inks = self.inks;
        p.highlights = self.highlights;
        p.highlights_amount = self.highlights_amount;
        p.background = self.background;
        p.knockout = self.knockout;
        p.overprint.coverage = self.coverage;
        if !self.same_palette(p) {
            p.temporal.inks.indexed = self.indexed_motion.unwrap_or_default();
            for side in &mut p.split.colours {
                side.ink_pair = None;
            }
        }
        p.overprint.inks = self.spot_inks;
        p.colours = self.colours;
        p.palette = self.palette;
        p.recolour_reference = self.recolour_reference;
        p.locked = self.locked;
        p.disabled_inks = self.disabled_inks;
        p.ink_edits = self.ink_edits;
        p.ink_pair = None;
        // Dormant values may have come from an imported project or preset.
        *p = std::mem::take(p).sanitised();
    }
}

impl Params {
    /// A split shares the colour system. Keep all controls if either side needs them.
    pub fn two_colour(&self) -> bool {
        self.algorithm.two_colour()
            && (!self.split_enabled() || self.algorithm_for(0, true).two_colour())
    }

    pub fn has_split_inks(&self) -> bool {
        self.split_enabled()
            && (self.algorithm.two_colour() || self.algorithm_for(0, true).two_colour())
    }

    /// Start both sides with the selected pair. After an edit, Auto applies to one side only.
    pub fn split_ink_pair(&self, highlights: bool) -> Option<[usize; 2]> {
        if !self.split.independent_pairs && self.split.colours.iter().all(|c| c.ink_pair.is_none())
        {
            self.ink_pair
        } else {
            self.split.colours[usize::from(highlights)].ink_pair
        }
    }

    fn tonal_endpoint(&self) -> (Rgb, f64) {
        if self.inks == 1 {
            (self.highlights, self.highlights_amount)
        } else if crate::engine::light_paper(self.background) {
            (self.shadows, 50.)
        } else {
            (self.highlights, 50.)
        }
    }

    pub fn split_tonal_ink(&self, highlights: bool) -> (Rgb, f64) {
        let side = self.split.colours[usize::from(highlights)];
        let (ink, amount) = self.tonal_endpoint();
        (side.ink.unwrap_or(ink), side.amount.unwrap_or(amount))
    }

    /// Resolve only the requested pass, keeping the editor's shared settings intact.
    pub fn split_colour_pass(&self, highlights: bool) -> Params {
        let mut pass = self.pattern_for(0, highlights);
        if self.split_enabled() && pass.algorithm.two_colour() {
            match self.mode {
                Mode::Indexed => pass.ink_pair = self.split_ink_pair(highlights),
                Mode::Tonal => {
                    pass.inks = 1;
                    (pass.highlights, pass.highlights_amount) = self.split_tonal_ink(highlights);
                }
                _ => {}
            }
        }
        pass
    }

    fn initialise_split_pairs(&mut self) {
        if self.split_enabled() && self.ink_pair.is_some() && !self.split.independent_pairs {
            let pairs = [false, true].map(|light| self.split_ink_pair(light));
            for (side, pair) in self.split.colours.iter_mut().zip(pairs) {
                side.ink_pair = pair;
            }
            self.split.independent_pairs = true;
        }
    }

    fn initialise_split_inks(&mut self) {
        if self.split_enabled() && self.mode == Mode::Tonal {
            let (ink, amount) = self.tonal_endpoint();
            for light in [false, true] {
                if self.algorithm_for(0, light).two_colour() {
                    let side = &mut self.split.colours[usize::from(light)];
                    side.ink.get_or_insert(ink);
                    side.amount.get_or_insert(amount);
                }
            }
        }
    }

    /// Called at editor transitions only. Rendering a plate or a timeline frame
    /// must never change the user's saved settings.
    pub fn sync_pattern_colours(&mut self) {
        if self.mode == Mode::Overprint && self.split.enabled {
            // The split and its colour settings are suspended until we leave Overprint.
            return;
        }
        self.initialise_split_pairs();
        if !self.two_colour() {
            // A mixed split still needs the palette chosen for its two-colour side.
            // Keep its slots valid until the last such pattern is replaced.
            let keep_palette = self.has_split_inks()
                && (self.ink_pair.is_some()
                    || self
                        .standard_colours
                        .as_ref()
                        .is_some_and(|prior| !prior.same_palette(self)));
            if !keep_palette && let Some(previous) = self.standard_colours.take() {
                previous.restore(self);
            }
            self.initialise_split_inks();
            return;
        }
        if self.standard_colours.is_none() {
            self.standard_colours = Some(Box::new(StandardColours::capture(self)));
        }
        // Use the same endpoints as the original binary rendering.
        match self.mode {
            Mode::Rgb | Mode::Cmyk => {
                let cmyk = self.mode == Mode::Cmyk;
                self.mode = Mode::Tonal;
                [self.highlights, self.background] = if cmyk {
                    crate::engine::black_plate_colours()
                } else {
                    [[0; 3], [255; 3]]
                };
                self.knockout &= cmyk;
                self.highlights_amount = 50.;
            }
            _ => (self.highlights, self.highlights_amount) = self.tonal_endpoint(),
        }
        self.inks = 1;
        self.initialise_split_inks();
    }
}
