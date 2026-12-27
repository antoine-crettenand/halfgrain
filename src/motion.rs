mod export;
mod macros;
pub use macros::{Macro, MacroTarget};
mod property;
pub use property::Property;
mod stored;
mod track;
use track::segment;
pub use track::{Ease, PaletteTrack, Repeat};
mod timing;
pub use timing::TimingMap;
mod transitions;
pub(crate) use transitions::Looks;
pub use transitions::{TransitionKind, TransitionSettings, TransitionTrack, VariationFrame};
mod video;
use crate::{
    engine::effects::Effect,
    engine::{self, Source},
    files::Result,
    params::{Mode, Output, Params, Rgb, Swatch},
};
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, path::Path};
pub use video::{
    MovieIdentity, VideoReader, linked_poster, lossless_mp4_available, movie_export_available,
    poster, video_timing,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    #[default]
    Mp4,
    ProRes,
    Gif,
    Webp,
    Frames,
}
impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Format::Mp4 => "MP4 film",
            Format::ProRes => "ProRes film",
            Format::Gif => "GIF",
            Format::Webp => "WebP",
            Format::Frames => "PNG frames",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Format::Mp4 => "H.264 · Auto enlarges native pixels 2× or 4× when space allows.",
            Format::ProRes => "ProRes 4444 · High colour fidelity and transparency. Large files.",
            Format::Gif => "Animated GIF, up to 100 fps",
            Format::Webp => "Lossless animated WebP",
            Format::Frames => "A new folder of numbered, lossless PNGs",
        }
    }
    pub fn extension(self) -> Option<&'static str> {
        match self {
            Format::Mp4 => Some("mp4"),
            Format::ProRes => Some("mov"),
            Format::Gif => Some("gif"),
            Format::Webp => Some("webp"),
            Format::Frames => None,
        }
    }
    pub fn needs_movie_encoder(self) -> bool {
        matches!(self, Format::Mp4 | Format::ProRes)
    }
    pub fn destination(self, path: &Path) -> std::path::PathBuf {
        let mut path = path.to_path_buf();
        match self.extension() {
            Some(ext) => {
                path.set_extension(ext);
            }
            None if path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("png")) =>
            {
                path.set_extension("");
            }
            None => {}
        }
        path
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mp4Quality {
    #[default]
    Compatible,
    Lossless,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "stored::StoredTimeline")]
pub struct Timeline {
    pub clip: Option<Clip>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub movie_identity: Option<MovieIdentity>,
    pub frames: usize,
    pub start_frame: usize,
    pub fps: usize,
    pub animate_seed: bool,
    pub seamless: bool,
    pub smoothing: f64,
    pub format: Format,
    pub mp4_quality: Mp4Quality,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub macros: Vec<Macro>,
    #[serde(skip_serializing_if = "TimingMap::is_default")]
    pub timing: TimingMap,
    pub palette: PaletteTrack,
    #[serde(skip_serializing_if = "TransitionTrack::is_default")]
    pub transitions: TransitionTrack,
}
#[derive(Clone, Debug, PartialEq)]
pub struct PaletteKey<'a> {
    adjustments: engine::Adjustments,
    colours: usize,
    locked: Cow<'a, [Rgb]>,
    disabled_inks: Cow<'a, [Rgb]>,
    ink_edits: Cow<'a, [(Rgb, Rgb)]>,
    start_frame: usize,
    frames: usize,
    fps: usize,
    animate_seed: bool,
    seamless: bool,
    clip: Option<Cow<'a, Clip>>,
    movie_identity: Option<MovieIdentity>,
    macros: Cow<'a, [Macro]>,
}
impl PaletteKey<'_> {
    pub fn into_owned(self) -> PaletteKey<'static> {
        PaletteKey {
            adjustments: self.adjustments,
            colours: self.colours,
            locked: Cow::Owned(self.locked.into_owned()),
            disabled_inks: Cow::Owned(self.disabled_inks.into_owned()),
            ink_edits: Cow::Owned(self.ink_edits.into_owned()),
            start_frame: self.start_frame,
            frames: self.frames,
            fps: self.fps,
            animate_seed: self.animate_seed,
            seamless: self.seamless,
            movie_identity: self.movie_identity,
            clip: self.clip.map(|clip| Cow::Owned(clip.into_owned())),
            macros: Cow::Owned(self.macros.into_owned()),
        }
    }
}

const PALETTE_FRAMES: usize = 12;
const PALETTE_SIDE: usize = 480;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    pub path: std::path::PathBuf,
    pub fps: usize,
    pub first: usize,
    pub end: usize,
}
impl Clip {
    fn tick(&self, n: usize, fps: usize) -> usize {
        (n as f64 * fps as f64 / self.fps as f64).round() as usize
    }
    pub fn length(&self, fps: usize) -> usize {
        self.tick(self.end, fps)
            .saturating_sub(self.tick(self.first, fps))
    }
    pub fn start(&self, fps: usize) -> usize {
        self.tick(self.first, fps)
    }
}
impl Default for Timeline {
    fn default() -> Self {
        Self {
            clip: None,
            movie_identity: None,
            frames: 72,
            start_frame: 0,
            fps: 24,
            animate_seed: false,
            seamless: false,
            smoothing: 0.,
            format: Format::Mp4,
            mp4_quality: Mp4Quality::Compatible,
            macros: Vec::new(),
            timing: TimingMap::default(),
            palette: PaletteTrack::default(),
            transitions: TransitionTrack::default(),
        }
    }
}
#[derive(Clone, Copy)]
pub struct FrameRaster {
    size: (usize, usize),
    output: Output,
    movie_scale: usize,
}

fn auto_movie_scale((w, h): (usize, usize)) -> usize {
    let long = w.max(h);
    let short = w.min(h);
    if long <= 480 && short <= 270 {
        4
    } else if long <= 1920 && short <= 1080 {
        2
    } else {
        1
    }
}

impl FrameRaster {
    pub fn movie_scale(self) -> usize {
        self.movie_scale
    }

    pub fn movie_size(self) -> (usize, usize) {
        (
            self.size.0 * self.movie_scale,
            self.size.1 * self.movie_scale,
        )
    }

    pub fn output(self, src: &Source, p: &Params) -> Output {
        if engine::layout(src, p, self.output).is_ok_and(|plan| plan.size == self.size) {
            self.output
        } else {
            let (width, height) = self.size;
            Output::Custom { width, height }
        }
    }
}

fn vary_seeds(p: &mut Params, frame: usize) {
    let vary_pattern = |pass: &mut Params| {
        pass.shape.seed = (pass.shape.seed + frame as f64) % 1000.;
        if pass.algorithm.controls(false).any(|c| c.id == "glyph_seed") {
            // Glyph seeds start at one, unlike the other seed controls.
            pass.shape.glyph_seed = 1. + (pass.shape.glyph_seed - 1. + frame as f64) % 9999.;
        }
    };
    vary_pattern(p);
    if p.multiple_patterns() {
        let split = p.split_enabled();
        let passes = if split { 2 } else { p.overprint.inks.len() };
        for index in 1..passes {
            let plate = if split { 0 } else { index };
            let mut pass = p.pattern_for(plate, split);
            vary_pattern(&mut pass);
            p.set_pattern_for(plate, split, &pass);
        }
    }
    if p.gaussian > 0. {
        p.grain_seed = p.grain_seed.wrapping_add(frame) % 10_000;
    }
    for e in &mut p.effects {
        e.seed = e.seed.wrapping_add(frame as u32) % 10_000;
    }
    p.print.seed = p.print.seed.wrapping_add(frame) % 100_000;
}

impl Timeline {
    pub fn output_frames(&self) -> usize {
        self.frames.saturating_sub(self.start_frame)
    }

    pub fn lossless_mp4(&self) -> bool {
        self.format == Format::Mp4 && self.mp4_quality == Mp4Quality::Lossless
    }

    pub fn raster(&self, src: &Source, base: &Params) -> Result<FrameRaster> {
        let first = self.sample(base, self.start_frame);
        let output = if self.composites_looks() {
            Self::variation_output(base.output)
        } else {
            base.output.resolved(&first)
        };
        let size = engine::layout(src, &first, output)?.size;
        let movie_scale = match (self.format, base.output, output) {
            (Format::Mp4 | Format::ProRes, Output::Auto, Output::Native(1)) => {
                auto_movie_scale(size)
            }
            _ => 1,
        };
        Ok(FrameRaster {
            size,
            output,
            movie_scale,
        })
    }

    pub fn allocate_effect_id<'a>(
        effects: impl IntoIterator<Item = &'a Effect>,
        timelines: impl IntoIterator<Item = &'a Timeline>,
    ) -> u32 {
        let mut used: std::collections::HashSet<_> = effects.into_iter().map(|e| e.id).collect();
        for timeline in timelines {
            used.extend(timeline.animated_properties().filter_map(|p| match p {
                Property::Effect { id, .. } => Some(id),
                _ => None,
            }));
            for key in timeline.transitions.keys.values() {
                used.extend(key.params.effects.iter().map(|e| e.id));
            }
        }
        (1..=u32::MAX)
            .find(|id| !used.contains(id))
            .expect("available effect ID")
    }

    pub fn validate(&self) -> Result<()> {
        self.timing.validate()?;
        self.validate_macros()?;
        if !(2..=36000).contains(&self.frames)
            || self.start_frame >= self.frames
            || !(1..=120).contains(&self.fps)
            || self.last_key().is_some_and(|k| k >= self.frames)
            || !(0.0..=100.0).contains(&self.smoothing)
        {
            return Err("Invalid timeline range".into());
        }
        if !self.transitions.settings.valid() {
            return Err("Invalid variation transition settings".into());
        }
        if let Some(id) = self.movie_identity
            && !self.clip.as_ref().is_some_and(|c| id.fits(c))
        {
            return Err("Invalid linked movie details".into());
        }
        if let Some(c) = &self.clip
            && (!(1..=120).contains(&c.fps)
                || c.first >= c.end
                || c.end > 1_000_000_000
                || !c.path.is_absolute()
                || self.frames > c.length(self.fps))
        {
            return Err("Timeline exceeds the selected video range".into());
        }
        Ok(())
    }
    pub fn looping(&self) -> bool {
        self.seamless && self.clip.is_none()
    }

    pub fn recolouring(&self, mode: Mode) -> bool {
        mode == Mode::Indexed && self.palette.recolour && !self.palette.keys.is_empty()
    }

    pub fn allows_smoothing(&self, mode: Mode) -> bool {
        !self.recolouring(mode) && !self.composites_looks()
    }

    pub fn smoothing_amount(&self, mode: Mode) -> f64 {
        if self.allows_smoothing(mode) {
            self.smoothing / 100.
        } else {
            0.
        }
    }

    /// The unanimated print at the start of the selected range, independent of seek order.
    pub fn smoothing_reference(
        &self,
        src: &Source,
        base: &Params,
        inks: Option<&[Swatch]>,
        raster: Option<&FrameRaster>,
    ) -> Option<Params> {
        if !self.looping() || self.smoothing_amount(base.mode) == 0. {
            return None;
        }
        let mut still = self.live_frame(src, base, inks, raster, self.start_frame);
        still.temporal = Default::default();
        still.time = 0.;
        Some(still.without_finishing())
    }

    fn position(&self, frame: usize) -> (usize, Option<(usize, usize)>) {
        let n = self.output_frames().max(1);
        let period =
            (self.looping() && frame >= self.start_frame && self.start_frame < self.frames)
                .then_some((self.start_frame, self.frames));
        let frame = period.map_or(frame, |(start, _)| start + (frame - start) % n);
        (frame, period)
    }

    pub fn sample(&self, base: &Params, frame: usize) -> Params {
        self.sample_with_field(base, frame, 0.)
    }

    pub(crate) fn sample_with_field(&self, base: &Params, frame: usize, weight: f64) -> Params {
        let (frame, period) = self.position(frame);
        let n = self.output_frames().max(1);
        let mut p = base.clone();
        p.timing = self.timing.at_frame(self, frame);
        let clock = |kind, speed: f64| {
            let fps = self.fps.max(1) as f64;
            if period.is_none() || kind == engine::temporal::MotionKind::Off || speed == 0. {
                return frame as f64 / fps;
            }
            let cycles = (speed.abs() * n as f64 / fps).round().max(1.);
            ((frame - self.start_frame) as f64 * cycles % n as f64) / n as f64 / speed.abs()
        };
        let motion = &mut p.temporal;
        p.time = clock(motion.kind, motion.speed);
        motion.other_time = (period.is_some()
            && motion.inks.filtered(p.mode)
            && motion.other.kind != engine::temporal::MotionKind::Off)
            .then(|| clock(motion.other.kind, motion.other.speed));
        for control in &self.macros {
            control.apply(&mut p, frame, period, weight);
        }
        self.palette.apply(&mut p, frame, period);
        if self.animate_seed && !self.looping() && frame > 0 {
            vary_seeds(&mut p, frame);
        }
        p.sanitised()
    }
    /// The live settings at one position, for playback and export alike. `inks` is
    /// the palette shared by an automatic Indexed sequence, once it is extracted.
    /// See [`Timeline::variation_frame`] for a timeline that has variations.
    pub fn live_frame(
        &self,
        src: &Source,
        base: &Params,
        inks: Option<&[Swatch]>,
        raster: Option<&FrameRaster>,
        frame: usize,
    ) -> Params {
        let mut p = self.sample(base, frame);
        if let Some(inks) = inks {
            p.palette = Some(inks.to_vec());
        }
        if let Some(raster) = raster {
            p.output = raster.output(src, &p);
        }
        p
    }

    pub fn last_key(&self) -> Option<usize> {
        self.macros
            .iter()
            .filter_map(|m| m.keys.last_key_value().map(|(&frame, _)| frame))
            .max()
            .max(self.palette.keys.keys().next_back().copied())
            .max(self.transitions.keys.keys().next_back().copied())
    }

    pub fn key_frames(&self) -> std::collections::BTreeSet<usize> {
        let mut all = std::collections::BTreeSet::new();
        for m in &self.macros {
            all.extend(m.keys.keys().copied());
        }
        all.extend(self.palette.keys.keys().copied());
        all.extend(self.transitions.keys.keys().copied());
        all
    }

    fn automatic_palette(&self, base: &Params) -> bool {
        !self.has_variations()
            && base.mode == Mode::Indexed
            && base.palette.is_none()
            && self.palette.keys.is_empty()
    }

    // Sampling a sequence uses a smaller proxy and different colour samples
    // than a still. Only switch extractors when the input to dithering changes.
    fn needs_sequence_palette(&self, base: &Params) -> bool {
        if !self.automatic_palette(base) {
            return false;
        }
        if self.clip.is_some() {
            return true;
        }
        let frames = self.output_frames();
        let vary_seed = frames > 1 && self.animate_seed && !self.looping();
        let keyed = frames > 1 && self.macros.iter().any(|m| m.keys.len() > 1);
        let field = self.timing.active() && self.has_field_macros();
        if frames == 0 || !(keyed || field || vary_seed) {
            return false;
        }

        // Use the renderer's adjustment inputs so pattern, motion and finishing
        // controls cannot affect extraction, even in a mixed macro.
        let (mut low, mut high) = (base.clone(), base.clone());
        for control in &self.macros {
            control.apply_bounds(self, &mut low, &mut high);
        }
        let (mut low, mut high) = (low.sanitised(), high.sanitised());
        low.effects.retain(Effect::active);
        high.effects.retain(Effect::active);
        low.adjustments() != high.adjustments()
            || (vary_seed
                && (low.gaussian > 0. || low.effects.iter().any(|e| e.before && e.kind.has_seed())))
    }

    pub fn palette_key<'a>(&'a self, base: &'a Params) -> Option<PaletteKey<'a>> {
        self.needs_sequence_palette(base).then(|| PaletteKey {
            adjustments: base.adjustments(),
            colours: base.colours,
            locked: Cow::Borrowed(&base.locked),
            disabled_inks: Cow::Borrowed(&base.disabled_inks),
            ink_edits: Cow::Borrowed(&base.ink_edits),
            start_frame: self.start_frame,
            frames: self.frames,
            fps: self.fps,
            animate_seed: self.animate_seed,
            seamless: self.seamless,
            clip: self.clip.as_ref().map(Cow::Borrowed),
            movie_identity: self.movie_identity,
            macros: Cow::Borrowed(&self.macros),
        })
    }

    pub fn sequence_palette_until(
        &self,
        src: &Source,
        base: &Params,
        cancelled: impl Fn() -> bool,
    ) -> Result<Option<Vec<Swatch>>> {
        if !self.needs_sequence_palette(base) {
            return Ok(None);
        }
        let video = self.clip.as_ref().map(|c| c.path.as_path());
        let identity = match (self.movie_identity, video) {
            (Some(id), Some(path)) => {
                id.check_file(path)?;
                Some(id)
            }
            (None, Some(_)) => self.movie_for_export(&cancelled)?,
            _ => None,
        };
        let count = self.output_frames();
        let n = PALETTE_FRAMES.min(count).max(1);
        let picks: Vec<usize> = (0..n)
            .map(|i| {
                self.start_frame
                    + if n == 1 {
                        0
                    } else {
                        (i * (count - 1) + (n - 1) / 2) / (n - 1)
                    }
            })
            .collect();
        let first = self.clip.as_ref().map_or(0, |c| c.start(self.fps));
        let long = src.width.max(src.height);
        let side = PALETTE_SIDE.min(long);
        let dim = |v: usize| ((v * side + long / 2) / long).max(1);
        let size = (dim(src.width), dim(src.height));
        let still = video.is_none().then(|| src.proxy_to(side));
        let frames = picks.iter().map(|&frame| -> Result<engine::Adjusted> {
            if cancelled() {
                return Err("Palette extraction cancelled".into());
            }
            let p = self.sample(base, frame);
            let decoded;
            let picture = match (&still, video) {
                (Some(s), _) => s,
                (None, Some(path)) => {
                    let mut reader =
                        VideoReader::open_linked(path, size, self.fps, first + frame, 1, identity)?;
                    let mut bytes = Vec::new();
                    reader.read_until(&mut bytes, &cancelled)?;
                    decoded = Source::new(src.width, src.height, size.0, size.1, &bytes);
                    &decoded
                }
                (None, None) => unreachable!("a still is used without video"),
            };
            Ok(engine::adjust(picture, &p.adjustments()))
        });
        Ok(Some(engine::Clusters::sequence(frames)?.swatches(base)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::effects::{EffectKind, Field};

    #[test]
    fn only_changing_inputs_to_dithering_need_sequence_inks() {
        let base = Params {
            mode: Mode::Indexed,
            ..Default::default()
        };
        let mut t = Timeline::default();
        assert!(t.palette_key(&base).is_none());
        for property in [
            Property::Size,
            Property::Motion,
            Property::Spread,
            Property::Noise,
        ] {
            let mut control = Macro::parameter(property);
            control.keys = [(0, 1.), (10, 20.)].into();
            t.macros.push(control);
        }
        assert!(t.palette_key(&base).is_none());
        t.macros.last_mut().unwrap().keys.insert(5, -10.);
        assert!(
            t.palette_key(&base).is_some(),
            "negative noise denoises the source"
        );
        t.start_frame = 10;
        assert!(t.palette_key(&base).is_none());
        t.clip = Some(Clip {
            path: "movie.mov".into(),
            fps: t.fps,
            first: 0,
            end: t.frames,
        });
        assert!(t.palette_key(&base).is_some());
    }

    #[test]
    fn constant_or_clamped_image_controls_preserve_still_inks() {
        let base = Params {
            mode: Mode::Indexed,
            ..Default::default()
        };
        let mut hue = Macro::parameter(Property::Hue);
        hue.keys = [(0, 30.), (5, 30.)].into();
        let mut t = Timeline {
            macros: vec![hue],
            ..Default::default()
        };
        assert!(t.palette_key(&base).is_none());
        t.macros[0].keys.insert(5, 60.);
        t.macros[0].amount_range = [50., 50.];
        assert!(t.palette_key(&base).is_none());
        t.macros[0].amount_range = [0., 100.];
        assert!(t.palette_key(&base).is_some());
        t.macros[0].targets.push(MacroTarget {
            property: Property::Size,
            from: 1.,
            to: 10.,
        });
        t.macros[0].targets[0].from = t.macros[0].targets[0].to;
        assert!(t.palette_key(&base).is_none());
    }

    #[test]
    fn trimmed_repeats_use_only_reachable_image_adjustments() {
        let base = Params {
            mode: Mode::Indexed,
            ..Default::default()
        };
        let mut hue = Macro::parameter(Property::Hue);
        hue.keys = [(0, 90.), (8, 0.), (12, 0.)].into();
        let mut t = Timeline {
            macros: vec![hue],
            ..Default::default()
        };
        for repeat in Repeat::ALL {
            t.macros[0].repeat = repeat;
            for end in 13..=29 {
                t.frames = end;
                for start in 0..end {
                    t.start_frame = start;
                    let first = t.macro_value(0, start);
                    let varies = (start..end).any(|f| t.macro_value(0, f) != first);
                    assert_eq!(
                        t.palette_key(&base).is_some(),
                        varies,
                        "{repeat:?} {start}..{end}"
                    );
                }
            }
        }
    }

    #[test]
    fn constrained_levels_and_spatial_fields_use_effective_values() {
        let base = Params {
            mode: Mode::Indexed,
            black: 100.,
            ..Default::default()
        };
        let mut mid = Macro::parameter(Property::Mid);
        mid.keys = [(0, 10.), (10, 50.)].into();
        mid.field = 50.;
        let mut t = Timeline {
            macros: vec![mid],
            ..Default::default()
        };
        assert!(t.palette_key(&base).is_none());
        t.timing.gradient([0., 0.], [1., 1.], 1.);
        assert!(t.palette_key(&base).is_some());
    }

    #[test]
    fn effect_position_and_varying_grain_determine_palette_sampling() {
        let effect = Effect {
            id: 3,
            ..Effect::new(EffectKind::Slices)
        };
        let mut amount = Macro::parameter(Property::effect(&effect, Field::Amount));
        amount.keys = [(0, 0.), (10, 50.)].into();
        let mut base = Params {
            mode: Mode::Indexed,
            effects: vec![effect],
            ..Default::default()
        };
        let mut t = Timeline {
            macros: vec![amount],
            ..Default::default()
        };
        assert!(t.palette_key(&base).is_none());
        base.effects[0].before = true;
        assert!(t.palette_key(&base).is_some());
        base.effects[0].on = false;
        assert!(t.palette_key(&base).is_none());
        t.macros.clear();
        t.animate_seed = true;
        assert!(t.palette_key(&base).is_none());
        base.effects[0].on = true;
        assert!(t.palette_key(&base).is_some());
        base.effects.clear();
        base.gaussian = 10.;
        assert!(t.palette_key(&base).is_some());
        t.seamless = true;
        assert!(t.palette_key(&base).is_none());
    }

    #[test]
    fn palette_lookup_borrows_macros_and_invalidates_on_edit() {
        let mut t = Timeline::default();
        t.macros.push(Macro::parameter(Property::Hue));
        t.macros[0].keys = [(0, 0.), (5, 60.)].into();
        let p = Params {
            mode: Mode::Indexed,
            ..Default::default()
        };
        let lookup = t.palette_key(&p).unwrap();
        assert!(matches!(lookup.macros, Cow::Borrowed(_)));
        let cached = lookup.into_owned();
        t.smoothing = 25.;
        assert_eq!(cached, t.palette_key(&p).unwrap());
        t.macros[0].keys.insert(1, 30.);
        assert_ne!(cached, t.palette_key(&p).unwrap());
        t.palette.keys.insert(0, vec![Swatch::new([0; 3])]);
        assert!(t.palette_key(&p).is_none());
    }

    #[test]
    fn sequence_palette_depends_on_adjustments_ink_edits_and_ordered_input_effects() {
        let mut timeline = Timeline::default();
        let mut sharpen = Macro::parameter(Property::Sharpen);
        sharpen.keys = [(0, 0.), (5, 20.)].into();
        timeline.macros.push(sharpen);
        let mut base = Params {
            mode: Mode::Indexed,
            gaussian: 10.,
            ..Params::default()
        };
        let key = timeline.palette_key(&base).unwrap().into_owned();
        base.noise = 50.;
        base.effects.push(Effect::new(EffectKind::Glow));
        assert_eq!(key, timeline.palette_key(&base).unwrap());
        let changes_key = |edit: fn(&mut Params)| {
            let mut p = base.clone();
            edit(&mut p);
            assert_ne!(key, timeline.palette_key(&p).unwrap());
        };
        changes_key(|p| p.noise = -50.);
        changes_key(|p| p.saturation = 20.);
        changes_key(|p| p.hue = 20.);
        changes_key(|p| p.blur = 20.);
        changes_key(|p| p.grain_seed = 31);
        changes_key(|p| p.colours = 5);
        changes_key(|p| p.locked.push([9; 3]));
        changes_key(|p| p.disabled_inks.push([10; 3]));
        changes_key(|p| p.ink_edits.push(([1; 3], [2; 3])));
        base.effects[0].before = true;
        base.effects.push(Effect {
            before: true,
            ..Effect::new(EffectKind::Slices)
        });
        let ordered = timeline.palette_key(&base).unwrap().into_owned();
        assert_ne!(ordered, key);
        base.effects.reverse();
        assert_ne!(ordered, timeline.palette_key(&base).unwrap());
    }

    #[test]
    fn animated_controls_record_independent_values_and_follow_effect_ids() {
        use engine::effects::Effect;
        let p = Params {
            effects: vec![Effect {
                id: 42,
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut timeline = Timeline::default();
        let mut expected = vec![];
        for (i, property) in Property::BASIC.into_iter().enumerate() {
            assert!(!property.label(&p).is_empty());
            let mut track = Macro::parameter(property);
            let value = if property == Property::White {
                240.
            } else {
                2. + i as f64
            };
            track.keys.insert(0, value);
            timeline.macros.push(track);
            expected.push((property, value));
        }
        let effect = Property::effect(&p.effects[0], Field::Amount);
        let mut track = Macro::parameter(effect);
        track.keys.insert(0, 31.);
        timeline.macros.push(track);
        let sample = timeline.sample(&p, 0);
        for (property, value) in expected {
            assert_eq!(property.get(&sample), Some(value), "{property:?}");
        }
        assert_eq!(effect.get(&sample), Some(31.));
        assert!(effect.label(&sample).contains("Glow"));
        let removed = timeline.sample(&Params::default(), 0);
        assert_eq!(effect.get(&removed), None);
        assert_eq!(effect.label(&removed), "Removed effect");
    }
}
