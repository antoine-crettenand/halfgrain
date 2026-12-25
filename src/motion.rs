mod export;
mod transitions;
pub use transitions::{TransitionKind, TransitionSettings, TransitionTrack, VariationFrame};
mod video;
use crate::params::image_controls::{BLUR, HUE, SATURATION};
use crate::{
    engine::effects::{Effect, EffectKind, Field},
    engine::{self, Source},
    files::Result,
    params::{Mode, Output, Params, Rgb, Swatch},
};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::BTreeMap,
    io::Read,
    path::Path,
    process::{Child, Command, Stdio},
};
pub use video::{lossless_mp4_available, movie_export_available};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Property {
    Size,
    Pixel,
    Angle,
    Depth,
    Bleed,
    Hue,
    Saturation,
    Black,
    Mid,
    White,
    Sharpen,
    Noise,
    Blur,
    Spread,
    Gain,
    Drift,
    Motion,
    Effect {
        id: u32,
        kind: EffectKind,
        field: Field,
    },
}

impl Property {
    pub const BASIC: [Property; 17] = [
        Property::Size,
        Property::Pixel,
        Property::Angle,
        Property::Depth,
        Property::Bleed,
        Property::Hue,
        Property::Saturation,
        Property::Black,
        Property::Mid,
        Property::White,
        Property::Sharpen,
        Property::Noise,
        Property::Blur,
        Property::Spread,
        Property::Gain,
        Property::Drift,
        Property::Motion,
    ];

    pub fn effect(effect: &Effect, field: Field) -> Self {
        // Channel shift is an in-place mode of Slice shift with the same controls.
        let kind = match effect.kind {
            EffectKind::Split => EffectKind::Slices,
            kind => kind,
        };
        Self::Effect {
            id: effect.id,
            kind,
            field,
        }
    }

    pub fn label(self, p: &Params) -> String {
        let name = match self {
            Self::Size if p.algorithm.is_fine() => "Pattern size",
            Self::Size => "Pixel size",
            Self::Pixel if !p.algorithm.is_fine() => "Pixel size (inactive)",
            Self::Pixel => "Pixel size",
            Self::Angle => "Angle",
            Self::Depth => "Depth",
            Self::Bleed => "Bleed",
            Self::Hue => HUE.label,
            Self::Saturation => SATURATION.label,
            Self::Black => "Black point",
            Self::Mid => "Midtone",
            Self::White => "White point",
            Self::Sharpen => "Sharpen",
            Self::Noise => "Noise",
            Self::Blur => BLUR.label,
            Self::Spread => "Spread",
            Self::Gain => "Ink gain",
            Self::Drift => "Ink drift",
            Self::Motion => "Motion strength",
            Self::Effect { field, .. } => {
                return match p.effects.iter().find(|e| Self::effect(e, field) == self) {
                    Some(e) => {
                        let i = Field::ALL.iter().position(|f| *f == field).unwrap_or(0);
                        let slider = e.kind.controls()[i].as_ref().map_or("", |c| c.label);
                        format!("{} · {slider}", e.kind.label())
                    }
                    None => "Removed effect".into(),
                };
            }
        };
        name.into()
    }

    pub fn get(self, p: &Params) -> Option<f64> {
        Some(match self {
            Self::Size => p.size,
            Self::Pixel => p.pixel,
            Self::Angle => p.angle,
            Self::Depth => p.depth,
            Self::Bleed => p.bleed,
            Self::Hue => HUE.get(p),
            Self::Saturation => SATURATION.get(p),
            Self::Black => p.black,
            Self::Mid => p.mid,
            Self::White => p.white,
            Self::Sharpen => p.sharpen,
            Self::Noise => p.noise,
            Self::Blur => BLUR.get(p),
            Self::Spread => p.spread,
            Self::Gain => p.print.gain,
            Self::Drift => p.print.drift,
            Self::Motion => p.temporal.amount,
            Self::Effect { field, .. } => p
                .effects
                .iter()
                .find(|e| Self::effect(e, field) == self)?
                .get(field),
        })
    }

    fn set(self, p: &mut Params, v: f64) {
        let slot = match self {
            Self::Size => &mut p.size,
            Self::Pixel => &mut p.pixel,
            Self::Angle => &mut p.angle,
            Self::Depth => &mut p.depth,
            Self::Bleed => &mut p.bleed,
            Self::Hue => HUE.value(p),
            Self::Saturation => SATURATION.value(p),
            Self::Black => &mut p.black,
            Self::Mid => &mut p.mid,
            Self::White => &mut p.white,
            Self::Sharpen => &mut p.sharpen,
            Self::Noise => &mut p.noise,
            Self::Blur => BLUR.value(p),
            Self::Spread => &mut p.spread,
            Self::Gain => &mut p.print.gain,
            Self::Drift => &mut p.print.drift,
            Self::Motion => &mut p.temporal.amount,
            Self::Effect { field, .. } => match p
                .effects
                .iter_mut()
                .find(|e| Self::effect(e, field) == self)
            {
                Some(e) => e.get_mut(field),
                None => return,
            },
        };
        *slot = v;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ease {
    Linear,
    In,
    Out,
    #[default]
    InOut,
    Hold,
}

impl Ease {
    pub const ALL: [Ease; 5] = [Ease::Linear, Ease::In, Ease::Out, Ease::InOut, Ease::Hold];
    pub fn label(self) -> &'static str {
        match self {
            Ease::Linear => "Linear",
            Ease::In => "Ease in",
            Ease::Out => "Ease out",
            Ease::InOut => "Ease in-out",
            Ease::Hold => "Hold",
        }
    }
    fn apply(self, t: f64) -> f64 {
        match self {
            Ease::Linear => t,
            Ease::In => t * t * t,
            Ease::Out => 1. - (1. - t).powi(3),
            Ease::InOut => t * t * (3. - 2. * t),
            Ease::Hold => 0.,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Once,
    Loop,
    PingPong,
}

impl Repeat {
    pub const ALL: [Repeat; 3] = [Repeat::Once, Repeat::Loop, Repeat::PingPong];
    pub fn label(self) -> &'static str {
        match self {
            Repeat::Once => "Once",
            Repeat::Loop => "Loop",
            Repeat::PingPong => "Ping-pong",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Track {
    pub property: Property,
    pub ease: Ease,
    pub repeat: Repeat,
    pub keys: BTreeMap<usize, f64>,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            property: Property::Size,
            ease: Ease::default(),
            repeat: Repeat::Once,
            keys: BTreeMap::new(),
        }
    }
}

impl Track {
    pub fn new(property: Property) -> Self {
        Self {
            property,
            ..Self::default()
        }
    }

    pub fn record(&mut self, params: &Params, frame: usize) {
        if let Some(value) = self.property.get(params) {
            self.keys.insert(frame, value);
        }
    }

    pub fn value(&self, frame: usize) -> Option<f64> {
        self.sample(frame, None)
    }

    fn sample(&self, frame: usize, period: Option<(usize, usize)>) -> Option<f64> {
        let (a, b, t) = segment(&self.keys, self.ease, self.repeat, frame, period)?;
        Some(a * (1. - t) + b * t)
    }
}

impl Repeat {
    fn frame(self, frame: usize, first: usize, last: usize) -> usize {
        if frame <= last || first == last {
            return frame.clamp(first, last);
        }
        let span = last - first;
        let elapsed = frame - first;
        match self {
            Self::Once => last,
            Self::Loop => first + elapsed % span,
            Self::PingPong => {
                let phase = elapsed % (2 * span);
                first + phase.min(2 * span - phase)
            }
        }
    }
}

fn loop_segment<T: PartialEq>(
    keys: &BTreeMap<usize, T>,
    ease: Ease,
    frame: usize,
    (start, end): (usize, usize),
) -> Option<(&T, &T, f64)> {
    let mut active = keys.range(start..end);
    let (&head, initial) = active.next()?;
    let Some((&last, closing)) = active.next_back() else {
        return Some((initial, initial, 0.));
    };
    // A matching closing key sits one tick beyond the last rendered frame.
    if head == start && last + 1 == end && initial == closing {
        let (&i, a) = active.next_back().unwrap_or((&head, initial));
        return (frame >= i).then(|| {
            (
                a,
                closing,
                ease.apply((frame - i) as f64 / (end - i) as f64),
            )
        });
    }
    if (head..=last).contains(&frame) {
        return None;
    }
    let n = end - start;
    let elapsed = (frame + n - last) % n;
    Some((
        closing,
        initial,
        ease.apply(elapsed as f64 / (n + head - last) as f64),
    ))
}

fn segment<T: PartialEq>(
    keys: &BTreeMap<usize, T>,
    ease: Ease,
    repeat: Repeat,
    frame: usize,
    period: Option<(usize, usize)>,
) -> Option<(&T, &T, f64)> {
    if let Some(period) = period
        && let Some(segment) = loop_segment(keys, ease, frame, period)
    {
        return Some(segment);
    }
    let frame = repeat.frame(frame, *keys.first_key_value()?.0, *keys.last_key_value()?.0);
    let (&i, a) = keys.range(..=frame).next_back()?;
    if frame == i {
        return Some((a, a, 0.));
    }
    let (&j, b) = keys.range(frame..).next()?;
    Some((a, b, ease.apply((frame - i) as f64 / (j - i) as f64)))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PaletteTrack {
    pub ease: Ease,
    pub repeat: Repeat,
    pub keys: BTreeMap<usize, Vec<Swatch>>,
    pub recolour: bool,
}

impl PaletteTrack {
    pub fn value(&self, frame: usize) -> Option<Vec<Swatch>> {
        self.sample(frame, None)
    }

    fn reference(&self) -> Option<Vec<Rgb>> {
        if !self.recolour {
            return None;
        }
        let (_, first) = self.keys.first_key_value()?;
        Some(first.iter().take(256).map(|s| s.print).collect())
    }

    fn apply(&self, p: &mut Params, frame: usize, period: Option<(usize, usize)>) {
        if p.mode == Mode::Indexed
            && let Some(inks) = self.sample(frame, period)
        {
            // Both split passes share the palette. Each resolves its own overlaps.
            p.recolour_reference = self.reference();
            p.palette = Some(inks);
        }
    }

    fn sample(&self, frame: usize, period: Option<(usize, usize)>) -> Option<Vec<Swatch>> {
        let (a, b, t) = segment(&self.keys, self.ease, self.repeat, frame, period)?;
        if self.recolour {
            let mut inks = self.keys.first_key_value()?.1.clone();
            for (i, ink) in inks.iter_mut().enumerate() {
                let colour = |key: &[Swatch]| key.get(i).map_or(ink.print, |s| s.print);
                ink.print = engine::mix_oklab(colour(a), colour(b), t);
            }
            return Some(inks);
        }
        let near = if t < 0.5 { a } else { b };
        Some(
            near.iter()
                .enumerate()
                .map(|(i, s)| match (a.get(i), b.get(i)) {
                    (Some(x), Some(y)) => Swatch {
                        source: crate::engine::mix_oklab(x.source, y.source, t),
                        print: crate::engine::mix_oklab(x.print, y.print, t),
                        ..s.clone()
                    },
                    _ => s.clone(),
                })
                .collect(),
        )
    }
}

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
#[serde(default, deny_unknown_fields)]
pub struct Timeline {
    pub clip: Option<Clip>,
    pub frames: usize,
    pub start_frame: usize,
    pub fps: usize,
    pub animate_seed: bool,
    pub seamless: bool,
    pub smoothing: f64,
    pub format: Format,
    pub mp4_quality: Mp4Quality,
    pub tracks: Vec<Track>,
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
    tracks: Cow<'a, [Track]>,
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
            clip: self.clip.map(|clip| Cow::Owned(clip.into_owned())),
            tracks: Cow::Owned(self.tracks.into_owned()),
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
            frames: 72,
            start_frame: 0,
            fps: 24,
            animate_seed: false,
            seamless: false,
            smoothing: 0.,
            format: Format::Mp4,
            mp4_quality: Mp4Quality::Compatible,
            tracks: Vec::new(),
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
        let output = if self.has_variations() {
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

    pub fn next_effect_id(&self, effects: &[Effect]) -> u32 {
        Self::allocate_effect_id(effects, [self])
    }

    pub fn allocate_effect_id<'a>(
        effects: impl IntoIterator<Item = &'a Effect>,
        timelines: impl IntoIterator<Item = &'a Timeline>,
    ) -> u32 {
        let mut used: std::collections::HashSet<_> = effects.into_iter().map(|e| e.id).collect();
        for timeline in timelines {
            used.extend(
                timeline
                    .tracks
                    .iter()
                    .filter_map(|track| match track.property {
                        Property::Effect { id, .. } => Some(id),
                        _ => None,
                    }),
            );
            for key in timeline.transitions.keys.values() {
                used.extend(key.params.effects.iter().map(|e| e.id));
            }
        }
        (1..=u32::MAX)
            .find(|id| !used.contains(id))
            .expect("available effect ID")
    }

    pub fn validate(&self) -> Result<()> {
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

    pub fn smoothing_amount(&self, mode: Mode) -> f64 {
        if self.looping() || self.recolouring(mode) || self.has_variations() {
            0.
        } else {
            self.smoothing / 100.
        }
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
        let (frame, period) = self.position(frame);
        let n = self.output_frames().max(1);
        let mut p = base.clone();
        p.time = frame as f64 / self.fps.max(1) as f64;
        if period.is_some() && p.temporal.kind != engine::temporal::MotionKind::Off {
            let speed = p.temporal.speed;
            if speed != 0. {
                let cycles = (speed.abs() * n as f64 / self.fps.max(1) as f64)
                    .round()
                    .max(1.);
                p.time = ((frame - self.start_frame) as f64 * cycles % n as f64)
                    / n as f64
                    / speed.abs();
            }
        }
        for track in &self.tracks {
            if let Some(v) = track.sample(frame, period) {
                track.property.set(&mut p, v);
            }
        }
        self.palette.apply(&mut p, frame, period);
        if self.animate_seed && !self.looping() && frame > 0 {
            vary_seeds(&mut p, frame);
        }
        p.sanitised()
    }
    pub fn last_key(&self) -> Option<usize> {
        let tracks = self
            .tracks
            .iter()
            .filter_map(|t| t.keys.keys().next_back().copied())
            .max();
        let inks = self.palette.keys.keys().next_back().copied();
        tracks
            .max(inks)
            .max(self.transitions.keys.keys().next_back().copied())
    }

    pub fn key_frames(&self) -> std::collections::BTreeSet<usize> {
        let mut all = std::collections::BTreeSet::new();
        for t in &self.tracks {
            all.extend(t.keys.keys().copied());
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

    pub fn palette_key<'a>(&'a self, base: &'a Params) -> Option<PaletteKey<'a>> {
        self.automatic_palette(base).then(|| PaletteKey {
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
            tracks: Cow::Borrowed(&self.tracks),
        })
    }

    pub fn sequence_palette_until(
        &self,
        src: &Source,
        base: &Params,
        cancelled: impl Fn() -> bool,
    ) -> Result<Option<Vec<Swatch>>> {
        if !self.automatic_palette(base) {
            return Ok(None);
        }
        let video = self.clip.as_ref().map(|c| c.path.as_path());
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
                    let mut reader = VideoReader::open(path, size, self.fps, first + frame, 1)?;
                    let mut bytes = Vec::new();
                    reader.read(&mut bytes)?;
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

pub struct VideoReader {
    child: Process,
    size: (usize, usize),
}

impl VideoReader {
    pub fn open(
        path: &Path,
        size: (usize, usize),
        fps: usize,
        first: usize,
        count: usize,
    ) -> Result<Self> {
        Self::start(path, size, fps, first, count, video::Input::Frames)
    }

    pub fn open_preview(
        path: &Path,
        size: (usize, usize),
        fps: usize,
        first: usize,
        count: usize,
    ) -> Result<Self> {
        Self::start(path, size, fps, first, count, video::Input::Preview)
    }

    fn start(
        path: &Path,
        size: (usize, usize),
        fps: usize,
        first: usize,
        count: usize,
        input: video::Input,
    ) -> Result<Self> {
        let (width, height) = size;
        if !path.is_file() {
            return Err("Video file missing. Reattach it in Timeline.".into());
        }
        if width == 0
            || height == 0
            || width > engine::MAX_PIXELS / height
            || !(1..=120).contains(&fps)
            || count == 0
        {
            return Err("Invalid video dimensions or timing".into());
        }
        let mut cmd = video::input(path, fps, first, Some(size), count, input)?;
        let child = cmd
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot start video decoder: {e}"))?;
        Ok(Self {
            child: Process(child),
            size,
        })
    }

    pub fn read(&mut self, bytes: &mut Vec<u8>) -> Result<()> {
        bytes.resize(self.size.0 * self.size.1 * 4, 0);
        self.child
            .0
            .stdout
            .as_mut()
            .unwrap()
            .read_exact(bytes)
            .map_err(
                |_| "Video ended early or failed to decode. Check the frame count and video file.",
            )?;
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        if !self.child.0.wait()?.success() {
            return Err("Video decode failed".into());
        }
        Ok(())
    }
}

pub fn video_timing(path: &Path) -> Result<(usize, usize)> {
    video::check_import(path)?;
    let (rate, seconds) = if let Some(cmd) = video::native() {
        video::timing(cmd, path)?
    } else {
        ffprobe_timing(path)?
    };
    let fps = rate.round().clamp(1., 120.) as usize;
    let frames = (seconds * fps as f64).round() as usize;
    if frames < 2 {
        return Err("Video is shorter than two timeline frames".into());
    }
    Ok((fps, frames.min(1_000_000_000)))
}

fn ffprobe_timing(path: &Path) -> Result<(f64, f64)> {
    let info = tool("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "V:0",
            "-show_entries",
            "stream=avg_frame_rate,r_frame_rate,duration,nb_frames:format=duration",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("Cannot start ffprobe: {e}"))?;
    if !info.status.success() {
        return Err("Cannot read the selected video".into());
    }
    let data: serde_json::Value = serde_json::from_slice(&info.stdout)?;
    let track = &data["streams"][0];
    let rate = ["avg_frame_rate", "r_frame_rate"]
        .into_iter()
        .find_map(|field| {
            let (n, d) = track[field].as_str()?.split_once('/')?;
            let r = n.parse::<f64>().ok()? / d.parse::<f64>().ok()?;
            (r.is_finite() && r > 0.).then_some(r)
        })
        .ok_or("No readable video stream")?;
    let num = |v: &serde_json::Value| {
        v.as_str()?
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && *x > 0.)
    };
    let seconds = num(&track["duration"])
        .or_else(|| num(&track["nb_frames"]).map(|n| n / rate))
        .or_else(|| num(&data["format"]["duration"]))
        .ok_or("Unknown video duration")?;
    Ok((rate, seconds))
}

fn video_input(
    path: &Path,
    fps: usize,
    first: usize,
    size: Option<(usize, usize)>,
    count: usize,
    input: video::Input,
) -> Command {
    let mut cmd = ffmpeg();
    if matches!(input, video::Input::Preview) {
        // Frame threading queues decoded pictures before the first one can be displayed.
        cmd.args(["-threads:v", "2"]);
    }
    let seek = (first / fps).saturating_sub(1);
    if seek > 0 {
        cmd.args(["-ss", &seek.to_string()]);
    }
    let mut filter =
        format!("setpts=PTS+{seek}/TB,fps={fps},trim=start_pts={first},setpts=PTS-STARTPTS");
    if let Some((width, height)) = size {
        filter.push_str(&format!(
            ",scale={width}:{height}:force_original_aspect_ratio=decrease"
        ));
        filter.push_str(&format!(",pad={width}:{height}:(ow-iw)/2:(oh-ih)/2"));
    }
    cmd.arg("-i").arg(path).args([
        "-map",
        "0:V:0",
        "-an",
        "-vf",
        &filter,
        "-frames:v",
        &count.to_string(),
    ]);
    cmd
}

pub fn poster(clip: &Clip, thumbnail: bool) -> Result<Vec<u8>> {
    if clip.fps == 0 {
        return Err("Invalid video rate".into());
    }
    let mut cmd = video::input(
        &clip.path,
        clip.fps,
        clip.first,
        thumbnail.then_some((640, 360)),
        1,
        video::Input::Poster,
    )?;
    let output = cmd
        .output()
        .map_err(|e| format!("Cannot start video decoder: {e}"))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err("Cannot decode first video frame".into());
    }
    Ok(output.stdout)
}

fn tool(name: &str) -> Command {
    for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
        let path = Path::new(dir).join(name);
        if path.is_file() {
            return Command::new(path);
        }
    }
    Command::new(name)
}
fn ffmpeg() -> Command {
    let mut cmd = tool("ffmpeg");
    cmd.args(["-nostdin", "-loglevel", "error"]);
    cmd
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_lookup_borrows_tracks_and_invalidates_on_edit() {
        let mut t = Timeline::default();
        t.tracks.push(Track::new(Property::Hue));
        let p = Params {
            mode: Mode::Indexed,
            ..Default::default()
        };
        let lookup = t.palette_key(&p).unwrap();
        assert!(matches!(lookup.tracks, Cow::Borrowed(_)));
        let cached = lookup.into_owned();
        t.smoothing = 25.;
        assert_eq!(cached, t.palette_key(&p).unwrap());
        t.tracks[0].keys.insert(1, 30.);
        assert_ne!(cached, t.palette_key(&p).unwrap());
        t.palette.keys.insert(0, vec![Swatch::new([0; 3])]);
        assert!(t.palette_key(&p).is_none());
    }

    #[test]
    fn sequence_palette_depends_on_adjustments_ink_edits_and_ordered_input_effects() {
        let timeline = Timeline::default();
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
            let mut track = Track::new(property);
            let value = if property == Property::White {
                240.
            } else {
                2. + i as f64
            };
            track.keys.insert(0, value);
            timeline.tracks.push(track);
            expected.push((property, value));
        }
        let effect = Property::effect(&p.effects[0], Field::Amount);
        let mut track = Track::new(effect);
        track.keys.insert(0, 31.);
        timeline.tracks.push(track);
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
