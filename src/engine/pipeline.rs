use super::*;
use crate::files::Result;
use std::borrow::Cow;
use std::sync::Weak;

#[derive(Clone, Copy)]
enum Target<'a> {
    Production(&'a Source),
    Preview {
        source: &'a Arc<Source>,
        quality: Quality,
        max_side: usize,
    },
}

pub(super) struct ReferenceKey {
    params: Params,
    preview: Option<(Weak<Source>, Quality, usize)>,
}

impl ReferenceKey {
    fn matches(&self, params: &Params, target: Target<'_>) -> bool {
        self.params == *params
            && match (&self.preview, target) {
                (None, Target::Production(_)) => true,
                (
                    Some((id, q, side)),
                    Target::Preview {
                        source,
                        quality,
                        max_side,
                    },
                ) => id.ptr_eq(&Arc::downgrade(source)) && *q == quality && *side == max_side,
                _ => false,
            }
    }
}

pub struct RenderRequest<'a> {
    target: Target<'a>,
    params: &'a Params,
    output: Output,
    clean: bool,
    history: Option<(f64, &'a mut Memory)>,
    reference: Option<&'a Params>,
}

impl<'a> RenderRequest<'a> {
    pub fn production(source: &'a Source, params: &'a Params, output: Output) -> Self {
        Self {
            target: Target::Production(source),
            params,
            output,
            clean: false,
            history: None,
            reference: None,
        }
    }

    pub fn preview(
        source: &'a Arc<Source>,
        params: &'a Params,
        quality: Quality,
        max_side: usize,
    ) -> Self {
        Self {
            target: Target::Preview {
                source,
                quality,
                max_side,
            },
            params,
            output: params.output,
            clean: false,
            history: None,
            reference: None,
        }
    }

    pub fn clean(mut self) -> Self {
        self.clean = true;
        self
    }

    pub fn temporal(self, amount: f64, memory: &'a mut Memory) -> Self {
        self.animation(amount, memory, None)
    }

    /// Use one Memory per sequence. A loop reads the same unanimated print at every position.
    /// Start a fresh Memory when replacing the production still. Preview sources are tracked here.
    pub fn animation(
        mut self,
        amount: f64,
        memory: &'a mut Memory,
        reference: Option<&'a Params>,
    ) -> Self {
        self.history = Some((amount, memory));
        self.reference = reference.filter(|_| amount > 0.);
        self
    }

    pub fn render(self) -> Result<RenderedFrame> {
        RenderContext::default().render(self)
    }
}

#[derive(Default)]
pub struct RenderContext {
    cache: PreviewCache,
    planes: [Plane; 4],
}

// Keep ordinary preview frames and their finishing scratch warm between edits.
const CACHED_PIXELS: usize = 5_000_000;

impl RenderContext {
    /// Discard oversized post-effect scratch without invalidating the cached
    /// print, source adjustments or playback history.
    pub fn release_idle_scratch(&mut self) {
        if self.planes[0].capacity() > CACHED_PIXELS {
            self.planes = Default::default();
        }
    }

    pub fn set_proxy(&mut self, source: &Arc<Source>, proxy: &Arc<Source>) {
        self.cache.select(source);
        if !Arc::ptr_eq(source, proxy)
            && self.cache.scaled[Quality::Standard as usize].is_none()
            && (source.width, source.height) == (proxy.width, proxy.height)
            && proxy.w.max(proxy.h) == BASE_SIDE
        {
            self.cache.scaled[Quality::Standard as usize] = Some(proxy.clone());
        }
    }

    /// Resolve automatic inks before smoothing so a still uses the normal
    /// preview's palette at every playback quality.
    pub fn prepare_still_palette(
        &mut self,
        source: &Arc<Source>,
        params: &mut Params,
        quality: Quality,
    ) {
        if params.mode == Mode::Indexed && params.palette.is_none() {
            self.cache.select(source);
            self.cache.prepare_preview(source, quality, params, false);
        }
    }

    pub fn drag_palette(
        &mut self,
        source: &Arc<Source>,
        start: &Params,
        current: &Params,
    ) -> Vec<Swatch> {
        self.cache.select(source);
        let picture = self.cache.picture(source, Quality::Standard);
        let mut base = start.clone().sanitised();
        let colour = (start.hue, start.saturation) != (current.hue, current.saturation);
        if colour {
            base.hue = 0.;
            base.saturation = 0.;
        }
        let adjusted = self.cache.standard.get(&picture, &base);
        let mut inks = self.cache.palette(adjusted, &base);
        if colour {
            let transform = colour_transform(current.hue, current.saturation);
            for ink in &mut inks {
                if ink.source == ink.print && !base.locked.contains(&ink.source) {
                    ink.source = unpack(pack(transform(to_f64(ink.source))));
                    ink.print = ink.source;
                }
            }
        }
        inks
    }

    pub fn render(&mut self, request: RenderRequest<'_>) -> Result<RenderedFrame> {
        self.render_inner(request, false)
    }

    pub fn preview_variations(
        &mut self,
        source: &Arc<Source>,
        frame: &crate::motion::VariationFrame,
        quality: Quality,
        max_side: usize,
    ) -> Result<RenderedFrame> {
        self.cache.select(source);
        let mut variations = std::mem::take(&mut self.cache.variations);
        let result = variations.render(source, frame, Some((quality, max_side)), |p| {
            let request = RenderRequest::preview(source, p, quality, max_side);
            let mut job = request.prepare(&mut self.cache, false)?;
            // Glyph, screen and pixel patterns must use one preview budget.
            job.export.as_mut().unwrap().shared = true;
            let image = job.rasterise(&mut self.cache);
            Ok(self.finish_frame(job, image))
        });
        self.cache.variations = variations;
        result
    }

    pub fn preview_plate(
        &mut self,
        request: RenderRequest<'_>,
        index: usize,
    ) -> Result<RenderedFrame> {
        if request.params.mode != Mode::Overprint
            || index >= request.params.overprint.inks.len().min(4)
        {
            return Err("Solo requires an Overprint ink.".into());
        }
        let mut frame = self.render(request.clean())?;
        let masks = frame.masks.as_mut().ok_or("Missing ink separations")?;
        let mixes = frame.cmyk.as_ref().ok_or("Missing ink colours")?;
        overprint::apply_inks(&mut frame.px, masks, mixes, 1 << index);
        Ok(frame)
    }

    pub fn preview_adjusted(&mut self, request: RenderRequest<'_>) -> Result<RenderedFrame> {
        self.render_inner(request, true)
    }

    fn render_inner(
        &mut self,
        mut request: RenderRequest<'_>,
        adjusted: bool,
    ) -> Result<RenderedFrame> {
        request.prepare_history(&mut self.cache)?;
        let mut job = request.prepare(&mut self.cache, adjusted)?;
        let frame = job.clean_frame(&mut self.cache);
        Ok(self.finish_frame(job, frame))
    }

    fn finish_frame(&mut self, job: PreparedRender<'_>, mut frame: RenderedFrame) -> RenderedFrame {
        if job.preview.is_some() && self.planes[0].capacity() / 4 > frame.px.len() {
            self.release_idle_scratch();
        }
        if job.finishing {
            let pitch = job.effect_pitch(&frame);
            self.finish(&mut frame, &job.params, pitch, job.history.map(|(_, m)| m));
        }
        if let Some((_, max_side)) = job.preview {
            frame.fit_texture(max_side);
        }
        frame
    }

    fn finish(
        &mut self,
        frame: &mut RenderedFrame,
        p: &Params,
        pitch: (usize, usize),
        memory: Option<&mut Memory>,
    ) {
        if p.print.enabled {
            print::composite(
                p,
                frame
                    .masks
                    .as_deref()
                    .zip(frame.cmyk.as_ref())
                    .filter(|_| !frame.is_overprint()),
                &mut frame.px,
                frame.width,
                frame.cover,
            );
        }
        effects::apply_packed(p, frame, pitch, &mut self.planes, memory);
    }
}

type CleanKey = (Params, Quality, usize);

impl Params {
    fn has_finishing(&self) -> bool {
        self.print.enabled || self.effects.iter().any(|e| !e.before && e.active())
    }

    pub(crate) fn without_finishing(mut self) -> Self {
        self.print = Default::default();
        self.effects.retain(|e| e.before);
        self
    }
}

struct PreparedRender<'a> {
    target: Target<'a>,
    params: Params,
    preview: Option<(Quality, usize)>,
    export: Option<Layout>,
    history: Option<(f64, &'a mut Memory)>,
    finishing: bool,
}

impl<'a> RenderRequest<'a> {
    fn prepare_history(&mut self, cache: &mut PreviewCache) -> Result<()> {
        let Some((amount, memory)) = &mut self.history else {
            return Ok(());
        };
        let Some(params) = self.reference else {
            if memory.reference.is_some() {
                memory.clear();
            }
            return Ok(());
        };
        if memory
            .reference
            .as_ref()
            .is_some_and(|key| key.matches(params, self.target))
        {
            return Ok(());
        }
        memory.clear();
        let request = RenderRequest {
            target: self.target,
            params,
            output: params.output,
            clean: true,
            history: Some((*amount, memory)),
            reference: None,
        };
        // Capture the adjusted image and the separate diffusion grids, before any finishing effects.
        request.prepare(cache, false)?.rasterise(cache);
        let preview = match self.target {
            Target::Production(_) => None,
            Target::Preview {
                source,
                quality,
                max_side,
            } => Some((Arc::downgrade(source), quality, max_side)),
        };
        memory.reference = Some(Box::new(ReferenceKey {
            params: params.clone(),
            preview,
        }));
        Ok(())
    }

    fn prepare(self, cache: &mut PreviewCache, adjusted: bool) -> Result<PreparedRender<'a>> {
        let RenderRequest {
            target,
            params,
            output,
            clean,
            history,
            ..
        } = self;
        if params.effects.len() > MAX_EFFECTS {
            return Err("At most 16 effects are supported".into());
        }
        let mut p = params.clone().sanitised();
        p.shape = p.shape.effective(p.algorithm);
        let (original, preview) = match target {
            Target::Production(src) => {
                if (src.w, src.h) != (src.width, src.height) {
                    return Err("Cannot export a preview proxy".into());
                }
                (src, None)
            }
            Target::Preview {
                source,
                quality,
                max_side,
            } => {
                cache.select(source);
                (source.as_ref(), Some((quality, max_side)))
            }
        };
        let export = if adjusted {
            None
        } else {
            Some(layout(original, &p, output)?)
        };
        let include_effects = !adjusted && !clean;
        let history = history.and_then(|(amount, memory)| {
            memory.update_trails(&p, include_effects);
            (amount > 0. || p.effects.iter().any(|e| e.persistent())).then_some((amount, memory))
        });
        let finishing = include_effects && p.has_finishing();

        Ok(PreparedRender {
            target,
            params: p,
            preview,
            export,
            history,
            finishing,
        })
    }
}

impl Memory {
    fn update_trails(&mut self, p: &Params, include_effects: bool) {
        self.trails.retain(|t| {
            include_effects && p.effects.iter().any(|e| e.id == t.id && e.persistent())
        });
    }

    fn adjusted_still(&self, adjustments: &Adjustments) -> Option<Arc<Adjusted>> {
        let key = self.reference.as_ref()?;
        if key.params.adjustments() == *adjustments {
            self.picture.clone()
        } else {
            None
        }
    }
}

impl PreparedRender<'_> {
    fn effect_pitch(&self, frame: &RenderedFrame) -> (usize, usize) {
        let p = &self.params;
        let scaled = |pitch: f64, actual: usize, target: usize| {
            (pitch * actual as f64 / target as f64).round().max(1.) as usize
        };
        if !p.draws_cells() {
            return (1, 1);
        }
        let layout = self.export.unwrap();
        (
            scaled(layout.pitch.0, frame.width, layout.size.0),
            scaled(layout.pitch.1, frame.height, layout.size.1),
        )
    }

    fn clean_key(&self, cache: &PreviewCache) -> Option<CleanKey> {
        let (quality, side) = self.preview?;
        if self.export.is_none()
            || self.history.is_some()
            || (!self.finishing && cache.clean.is_none())
        {
            return None;
        }
        let mut params = self.params.clone().without_finishing();
        if !params.temporal.enabled(params.mode) {
            params.time = 0.;
        }
        Some((params, quality, side))
    }

    fn clean_frame(&mut self, cache: &mut PreviewCache) -> RenderedFrame {
        let key = self.clean_key(cache);
        if let Some((cached, frame)) = &cache.clean
            && Some(cached) == key.as_ref()
        {
            return frame.clone();
        }
        if self.preview.is_some() && self.export.is_some() {
            cache.clean = None;
        }
        let mut frame = self.rasterise(cache);
        if self.preview.is_some() && self.export.is_some() {
            frame.coverage = coverage(&frame);
        }
        if self.finishing
            && frame.px.len() <= CACHED_PIXELS
            && let Some(key) = key
        {
            cache.clean = Some((key, frame.clone()));
        }
        frame
    }

    fn rasterise(&mut self, cache: &mut PreviewCache) -> RenderedFrame {
        #[cfg(test)]
        {
            cache.rasterisations += 1;
        }
        let p = &mut self.params;
        let preview = self.preview;
        let mut history = self
            .history
            .as_mut()
            .filter(|(a, _)| *a > 0.)
            .map(|(a, m)| (*a, &mut **m));
        let picture;
        let (src, adj) = match self.target {
            Target::Production(src) => {
                let adjustments = p.adjustments();
                let adj = history
                    .as_ref()
                    .and_then(|(_, m)| m.adjusted_still(&adjustments))
                    .unwrap_or_else(|| Arc::new(adjust(src, &adjustments)));
                (src, adj)
            }
            Target::Preview {
                source, quality, ..
            } => {
                let (proxy, adj) = cache.prepare_preview(source, quality, p, history.is_some());
                picture = proxy;
                (picture.as_ref(), adj)
            }
        };

        let adj = match &mut history {
            Some((amount, memory)) => memory.steady(adj, *amount),
            None => adj,
        };
        let Some(export) = self.export else {
            if let Some((_, memory)) = history
                && memory.reference.is_none()
            {
                memory.cells = Default::default();
            }
            return adjusted_frame(&adj, src.size(), p.palette.take());
        };
        let split = p.temporal.inks.filtered(p.mode)
            && p.temporal.enabled(p.mode)
            && (p.mode != Mode::Overprint || p.overprint.coverage > 0.);
        let cached = cache.motion_print.take();
        let field = cache.split_field(&adj, p, preview.is_some());
        let render = |params: &mut Params, previous: Option<PatternHistory<'_>>| {
            layers::render(src, &adj, params, export, preview, previous, &field)
        };
        let primary_off = p.temporal.kind == temporal::MotionKind::Off;
        let mut frame = render(
            p,
            history
                .as_mut()
                .filter(|_| !split || !primary_off)
                .map(|(amount, memory)| memory.patterns(*amount, false)),
        );
        if !split {
            return frame;
        }

        let mut other = p.clone().without_finishing();
        // Reuse the same automatic palette across the motion and reference passes.
        if other.mode == Mode::Indexed && other.palette.is_none() {
            other.palette.clone_from(&frame.palette);
        }
        let plates = frame.masks.is_some();
        let remaining = if p.temporal.other.kind != temporal::MotionKind::Off {
            other.use_remaining_motion();
            let second = render(
                &mut other,
                history.map(|(amount, m)| m.patterns(amount, true)),
            );
            if plates {
                frame.combine_plates(p, &second);
                return frame;
            }
            if primary_off {
                frame.combine_dots(p, None, &second);
                return frame;
            }
            Some(second)
        } else {
            None
        };

        // For two moving colours a third, static print supplies the mask.
        // If Remaining is off this print also supplies the stationary dots.
        let reference =
            MotionPrint::resolve(cached, other, &adj, preview, export.shared, |still| {
                render(still, None)
            });
        if plates {
            frame.combine_plates(p, &reference.frame);
        } else {
            frame.combine_dots(
                p,
                Some(&reference.frame),
                remaining.as_ref().unwrap_or(&reference.frame),
            );
        }
        if preview.is_some() && reference.frame.px.len() <= CACHED_PIXELS {
            cache.motion_print = Some(reference);
        }
        frame
    }
}

struct MotionPrint {
    params: Params,
    picture: Weak<Adjusted>,
    preview: Option<(Quality, usize)>,
    shared: bool,
    frame: RenderedFrame,
}

impl MotionPrint {
    fn resolve(
        cached: Option<Self>,
        mut params: Params,
        adj: &Arc<Adjusted>,
        preview: Option<(Quality, usize)>,
        shared: bool,
        render: impl FnOnce(&mut Params) -> RenderedFrame,
    ) -> Self {
        params.temporal = Default::default();
        params.time = 0.;
        let picture = Arc::downgrade(adj);
        if let Some(saved) = cached
            && saved.picture.ptr_eq(&picture)
            && saved.params == params
            && saved.preview == preview
            && saved.shared == shared
        {
            return saved;
        }
        let frame = render(&mut params);
        Self {
            params,
            picture,
            preview,
            shared,
            frame,
        }
    }
}

#[derive(Default)]
struct PreviewCache {
    #[cfg(test)]
    rasterisations: usize,
    variations: VariationCache,
    source: Weak<Source>,
    scaled: [Option<Arc<Source>>; Quality::ALL.len()],
    adjusted: AdjustCache,
    standard: AdjustCache,
    palette: Option<PreviewPalette>,
    detail: (Weak<Adjusted>, Plane),
    clean: Option<(CleanKey, RenderedFrame)>,
    motion_print: Option<MotionPrint>,
}

impl PreviewCache {
    fn split_field<'a>(
        &'a mut self,
        adj: &'a Arc<Adjusted>,
        p: &Params,
        preview: bool,
    ) -> Cow<'a, [f32]> {
        match (p.split_enabled(), p.split.kind) {
            (true, SplitKind::Detail) if preview => Cow::Borrowed(self.detail(adj)),
            (true, SplitKind::Detail) => Cow::Owned(detail::contrast(adj)),
            _ => Cow::Borrowed(&adj.y),
        }
    }

    fn detail(&mut self, picture: &Arc<Adjusted>) -> &[f32] {
        // Changing the split or either pattern leaves the adjusted image intact.
        let id = Arc::downgrade(picture);
        let (key, field) = &mut self.detail;
        if !key.ptr_eq(&id) {
            *key = id;
            detail::contrast_into(picture, field);
        }
        field
    }

    fn prepare_preview(
        &mut self,
        source: &Arc<Source>,
        quality: Quality,
        p: &mut Params,
        temporal: bool,
    ) -> (Arc<Source>, Arc<Adjusted>) {
        let picture = self.picture(source, quality);
        let adj = self.adjusted.get(&picture, p);
        if p.mode == Mode::Indexed && p.palette.is_none() && !temporal {
            let inks = match quality {
                Quality::Draft | Quality::High => {
                    let standard = self.picture(source, Quality::Standard);
                    self.standard.get(&standard, p)
                }
                _ => adj.clone(),
            };
            p.palette = Some(self.palette(inks, p));
        }
        (picture, adj)
    }

    fn select(&mut self, source: &Arc<Source>) {
        let id = Arc::downgrade(source);
        if !self.source.ptr_eq(&id) {
            *self = Self {
                source: id,
                ..Self::default()
            };
        }
    }

    fn picture(&mut self, source: &Arc<Source>, quality: Quality) -> Arc<Source> {
        let Some(side) = quality.side() else {
            return source.clone();
        };
        if side >= source.w.max(source.h) {
            return source.clone();
        }
        let index = quality as usize;
        if let Some(pic) = &self.scaled[index] {
            return pic.clone();
        }
        let from = if quality == Quality::Draft {
            self.picture(source, Quality::Standard)
        } else {
            source.clone()
        };
        let pic = Arc::new(from.proxy_to(side));
        self.scaled[index] = Some(pic.clone());
        pic
    }

    fn palette(&mut self, picture: Arc<Adjusted>, p: &Params) -> Vec<Swatch> {
        let id = Arc::downgrade(&picture);
        if let Some(entry) = &mut self.palette
            && entry.picture.ptr_eq(&id)
        {
            if entry.count != p.colours
                || entry.locked != p.locked
                || entry.disabled != p.disabled_inks
            {
                entry.update(p);
            }
            return entry.printed(p);
        }
        let mut entry = PreviewPalette {
            picture: id,
            clusters: Clusters::new(&picture),
            count: 0,
            locked: vec![],
            disabled: vec![],
            inks: vec![],
        };
        entry.update(p);
        let inks = entry.printed(p);
        self.palette = Some(entry);
        inks
    }
}

struct PreviewPalette {
    picture: Weak<Adjusted>,
    clusters: Clusters,
    count: usize,
    locked: Vec<Rgb>,
    disabled: Vec<Rgb>,
    inks: Vec<Swatch>,
}

impl PreviewPalette {
    fn printed(&self, p: &Params) -> Vec<Swatch> {
        let mut inks = self.inks.clone();
        p.apply_ink_edits(&mut inks);
        inks
    }

    fn update(&mut self, p: &Params) {
        self.count = p.colours;
        self.locked.clone_from(&p.locked);
        self.disabled.clone_from(&p.disabled_inks);
        self.inks = self.clusters.extract(p);
    }
}

#[derive(Default)]
struct AdjustCache(Option<(Weak<Source>, Adjustments, Arc<Adjusted>)>);

impl AdjustCache {
    fn get(&mut self, src: &Arc<Source>, p: &Params) -> Arc<Adjusted> {
        let (id, key) = (Arc::downgrade(src), p.adjustments());
        match &self.0 {
            Some((i, k, a)) if i.ptr_eq(&id) && *k == key => a.clone(),
            _ => {
                self.0 = None;
                let a = Arc::new(adjust(src, &key));
                self.0 = Some((id, key, a.clone()));
                a
            }
        }
    }
}

fn adjusted_frame(
    adj: &Adjusted,
    cover: (usize, usize),
    palette: Option<Vec<Swatch>>,
) -> RenderedFrame {
    let px = (0..adj.w * adj.h)
        .into_par_iter()
        .map(|i| {
            let rgb = pack(std::array::from_fn(|k| f64::from(adj.rgb[k][i])));
            let alpha = adj
                .alpha
                .as_ref()
                .map_or(255, |a| (a[i] * 255.).round() as u8);
            (rgb & 0xffffff) | (u32::from(alpha) << 24)
        })
        .collect();
    RenderedFrame {
        px,
        width: adj.w,
        height: adj.h,
        cover,
        palette,
        coverage: vec![],
        masks: None,
        cmyk: None,
        spot_inks: 0,
        cell_grid: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use effects::{Effect, EffectKind};

    #[test]
    fn idle_and_downsized_previews_release_only_large_finishing_scratch() {
        let src = Arc::new(Source::new(8, 8, 8, 8, &[255; 256]));
        let p = Params {
            effects: vec![Effect::new(EffectKind::Separation)],
            output: Output::Source,
            ..Default::default()
        };
        let mut ctx = RenderContext::default();
        let draw = |ctx: &mut RenderContext| {
            ctx.render(RenderRequest::preview(&src, &p, Quality::Full, 1024))
                .unwrap()
                .px
        };
        let pixels = draw(&mut ctx);
        let warm = ctx.planes[0].capacity();
        assert!(warm >= pixels.len());
        ctx.release_idle_scratch();
        assert_eq!(ctx.planes[0].capacity(), warm);

        // Reserve without writing millions of pixels in a unit test.
        ctx.planes = std::array::from_fn(|_| Vec::with_capacity(CACHED_PIXELS + 1));
        ctx.release_idle_scratch();
        assert!(ctx.planes.iter().all(|plane| plane.capacity() == 0));
        assert_eq!(draw(&mut ctx), pixels);
        assert_eq!(ctx.cache.rasterisations, 1);
        ctx.planes = std::array::from_fn(|_| Vec::with_capacity(CACHED_PIXELS + 1));
        ctx.render(RenderRequest::preview(
            &src,
            &Params::default(),
            Quality::Full,
            1024,
        ))
        .unwrap();
        assert!(ctx.planes.iter().all(|plane| plane.capacity() == 0));
    }

    #[test]
    fn finishing_animation_reuses_only_an_unchanged_still_print() {
        let src = Arc::new(Source::new(
            16,
            16,
            16,
            16,
            &[128, 128, 128, 255].repeat(256),
        ));
        let mut ctx = RenderContext::default();
        let timeline = crate::motion::Timeline::default();
        let mut p = Params {
            algorithm: Algorithm::Dots45,
            effects: vec![Effect::new(EffectKind::Chromatic)],
            output: Output::Source,
            ..Default::default()
        };
        let mut check = |p: &Params, expected| {
            let request = || RenderRequest::preview(&src, p, Quality::Full, 1024);
            assert_eq!(
                ctx.render(request()).unwrap().px,
                request().render().unwrap().px
            );
            assert_eq!(ctx.cache.rasterisations, expected);
        };
        for frame in 0..4 {
            p.effects[0].amount = 10. + frame as f64;
            check(&timeline.sample(&p, frame), 1);
        }
        p.temporal.kind = temporal::MotionKind::Crawl;
        check(&timeline.sample(&p, 1), 2);
        check(&timeline.sample(&p, 2), 3);
        p.temporal.kind = temporal::MotionKind::Off;
        p.gaussian = 15.;
        check(&p, 4);
        p.grain_seed += 1;
        check(&p, 5);
        p.effects.push(Effect {
            before: true,
            ..Effect::new(EffectKind::Glow)
        });
        check(&p, 6);
        p.split.enabled = true;
        check(&p, 7);
        p.mode = Mode::Overprint;
        check(&p, 8);
        p.overprint.inks[0].colour = [45, 70, 99];
        check(&p, 9);

        let next = Arc::new(Source::new(16, 16, 16, 16, &[255; 1024]));
        let request = || RenderRequest::preview(&next, &p, Quality::Full, 1024);
        assert_eq!(
            ctx.render(request()).unwrap().px,
            request().render().unwrap().px
        );
        // A new source starts its own cache and animated history bypasses it.
        assert_eq!(ctx.cache.rasterisations, 1);
        let mut memory = Memory::default();
        ctx.render(request().temporal(0.5, &mut memory)).unwrap();
        assert_eq!(ctx.cache.rasterisations, 2);
        assert!(ctx.cache.clean.is_none());
    }

    #[test]
    fn finishing_and_positive_noise_reuse_adjusted_pixels() {
        let source = Arc::new(Source::new(4, 4, 4, 4, &[255; 64]));
        let mut cache = AdjustCache::default();
        let mut p = Params::default();
        let original = cache.get(&source, &p);
        p.effects.push(Effect::new(EffectKind::Glow));
        p.print.enabled = true;
        p.noise = 30.;
        assert!(Arc::ptr_eq(&original, &cache.get(&source, &p)));
        p.noise = -30.;
        let denoised = cache.get(&source, &p);
        assert!(!Arc::ptr_eq(&original, &denoised));
        p.effects[0].before = true;
        assert!(!Arc::ptr_eq(&denoised, &cache.get(&source, &p)));
    }
}
