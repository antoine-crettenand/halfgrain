use super::*;

/// Each colour mode remembers its own selection when the split is off.
/// Slots follow ink edits and palette keyframes, even when the colour changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MotionInks {
    pub(crate) indexed: [u32; 8],
    tonal: u32,
    overprint: u32,
    cmyk: u32,
    suspended: u8,
}

impl MotionInks {
    pub(super) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub(super) fn sanitise(&mut self) {
        self.tonal &= 0x3f;
        self.overprint &= 0xf;
        self.cmyk &= 0xf;
        self.suspended &= 0xf;
    }

    fn words(&self, mode: Mode) -> &[u32] {
        match mode {
            Mode::Indexed => &self.indexed,
            Mode::Tonal => std::slice::from_ref(&self.tonal),
            Mode::Overprint => std::slice::from_ref(&self.overprint),
            Mode::Cmyk => std::slice::from_ref(&self.cmyk),
            Mode::Rgb => &[],
        }
    }

    fn flag(mode: Mode) -> u8 {
        match mode {
            Mode::Indexed => 1,
            Mode::Tonal => 2,
            Mode::Overprint => 4,
            Mode::Cmyk => 8,
            Mode::Rgb => 0,
        }
    }

    pub fn filtered(&self, mode: Mode) -> bool {
        self.suspended & Self::flag(mode) == 0 && self.has_slots(mode)
    }

    pub fn has_slots(&self, mode: Mode) -> bool {
        self.words(mode).iter().any(|&v| v != 0)
    }

    pub fn set_enabled(&mut self, mode: Mode, enabled: bool, first_slot: usize) {
        if enabled {
            self.suspended &= !Self::flag(mode);
            if !self.has_slots(mode) {
                self.toggle(mode, first_slot);
            }
        } else if self.has_slots(mode) {
            self.suspended |= Self::flag(mode);
        }
    }

    pub fn selected(&self, mode: Mode, slot: usize) -> bool {
        self.words(mode)
            .get(slot / 32)
            .is_some_and(|bits| bits & (1 << (slot % 32)) != 0)
    }

    pub fn toggle(&mut self, mode: Mode, slot: usize) {
        let word = match mode {
            Mode::Indexed if slot < 256 => &mut self.indexed[slot / 32],
            Mode::Tonal if slot < 6 => &mut self.tonal,
            Mode::Overprint if slot < 4 => &mut self.overprint,
            Mode::Cmyk if slot < 4 => &mut self.cmyk,
            _ => return,
        };
        *word ^= 1 << (slot % 32);
    }

    pub fn clear(&mut self, mode: Mode) {
        self.suspended &= !Self::flag(mode);
        match mode {
            Mode::Indexed => self.indexed.fill(0),
            Mode::Tonal => self.tonal = 0,
            Mode::Overprint => self.overprint = 0,
            Mode::Cmyk => self.cmyk = 0,
            Mode::Rgb => {}
        }
    }

    pub fn remap(&mut self, mode: Mode, slot: impl Fn(usize) -> Option<usize>) {
        if !self.has_slots(mode) {
            return;
        }
        let previous = *self;
        self.clear(mode);
        for i in 0..previous.words(mode).len() * 32 {
            if previous.selected(mode, i)
                && let Some(j) = slot(i)
                && !self.selected(mode, j)
            {
                self.toggle(mode, j);
            }
        }
        if !previous.filtered(mode) {
            self.set_enabled(mode, false, 0);
        }
    }
}

impl Params {
    pub(in crate::engine) fn use_remaining_motion(&mut self) {
        self.temporal.set_settings(false, self.temporal.other);
        self.time = self.temporal.other_time.unwrap_or(self.time);
    }

    /// Printed swatches in inspector order. Keep the underlying slots when
    /// disabled inks, merged sources or two-colour patterns hide a swatch.
    pub fn motion_inks(&self, extracted: Option<&[Swatch]>) -> Vec<(usize, Rgb)> {
        match self.mode {
            Mode::Rgb => Vec::new(),
            Mode::Cmyk => CMYK_INK
                .map(|c| c.map(|v| v as u8))
                .into_iter()
                .enumerate()
                .collect(),
            Mode::Overprint => self
                .overprint
                .inks
                .iter()
                .map(|ink| ink.colour)
                .enumerate()
                .collect(),
            Mode::Indexed => effects::separation_slots(self, self.palette.as_deref().or(extracted))
                .into_iter()
                .enumerate()
                .filter_map(|(i, ink)| Some((i, ink?)))
                .collect(),
            Mode::Tonal => {
                let mut inks = Vec::with_capacity(6);
                if !self.split_enabled() || !self.two_colour() {
                    let warp = !self.two_colour()
                        && self.colour_passes().all(|a| a == Algorithm::LineWarp);
                    if !warp || self.inks == 1 || !light_paper(self.background) {
                        inks.push((0, self.highlights));
                    }
                    if !warp && self.inks == 3 {
                        inks.push((1, self.midtones));
                    }
                    if self.inks > 1 && (!warp || light_paper(self.background)) {
                        inks.push((2, self.shadows));
                    }
                }
                if self.has_split_inks() {
                    for side in [false, true] {
                        if self.algorithm_for(0, side).two_colour() {
                            inks.push((4 + usize::from(side), self.split_tonal_ink(side).0));
                        }
                    }
                }
                if !self.knockout {
                    inks.push((3, self.background));
                }
                inks
            }
        }
    }
}

impl RenderedFrame {
    pub(in crate::engine) fn combine_plates(&mut self, p: &Params, remaining: &Self) {
        let masks = self.masks.as_mut().expect("plate masks");
        let other = remaining.masks.as_ref().expect("same plate layout");
        let mixes = self.cmyk.as_ref().expect("ink colours");
        // Coverage can fill gaps with a different Overprint plate. Combine
        // the final separations so that those extra marks follow their plate.
        let selected = p.temporal.inks.words(p.mode)[0] as u8;
        self.px
            .par_iter_mut()
            .zip(masks)
            .enumerate()
            .for_each(|(i, (pixel, mask))| {
                *mask = (*mask & selected) | (other[i] & !selected);
                let alpha = (*pixel >> 24).max(remaining.px[i] >> 24);
                *pixel = if alpha == 0 {
                    0
                } else {
                    mixes[*mask as usize] & (alpha << 24 | 0xffffff)
                };
            });
    }

    /// The still print decides which group owns a dot. When Selected is off
    /// the first pass already is the still print.
    pub(in crate::engine) fn combine_dots(
        &mut self,
        p: &Params,
        still: Option<&Self>,
        remaining: &Self,
    ) {
        let selection = p.temporal.inks;
        let mut colours: Vec<_> = p
            .motion_inks(self.palette.as_deref())
            .into_iter()
            .filter(|(slot, _)| selection.selected(p.mode, *slot))
            .map(|(_, rgb)| pack(to_f64(rgb)) & 0xffffff)
            .collect();
        colours.sort_unstable();
        self.px.par_iter_mut().enumerate().for_each(|(i, pixel)| {
            let original = still.map_or(*pixel, |image| image.px[i]);
            if original == 0 || colours.binary_search(&(original & 0xffffff)).is_err() {
                *pixel = remaining.px[i];
            }
        });
    }
}
