use super::*;
use crate::files::Result;
use std::sync::Weak;

enum Target<'a> {
    Production(&'a Source),
    Preview {
        source: &'a Arc<Source>,
        quality: Quality,
        max_side: usize,
    },
}

pub struct RenderRequest<'a> {
    target: Target<'a>,
    params: &'a Params,
    output: Output,
    clean: bool,
    history: Option<(f64, &'a mut Memory)>,
}

impl<'a> RenderRequest<'a> {
    pub fn production(source: &'a Source, params: &'a Params, output: Output) -> Self {
        Self {
            target: Target::Production(source),
            params,
            output,
            clean: false,
            history: None,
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
        }
    }

    pub fn clean(mut self) -> Self {
        self.clean = true;
        self
    }

    pub fn temporal(mut self, amount: f64, memory: &'a mut Memory) -> Self {
        self.history = Some((amount, memory));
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

impl RenderContext {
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

    pub fn drag_palette(
        &mut self,
        source: &Arc<Source>,
        start: &Params,
        current: &Params,
    ) -> Vec<Swatch> {
        self.cache.select(source);
        let picture = self.cache.picture(source, Quality::Standard);
        let mut base = start.clone();
        let colour = (start.hue, start.saturation) != (current.hue, current.saturation);
        if colour {
            base.hue = 0.;
            base.saturation = 0.;
        }
        let adjusted = self.cache.standard.get(&picture, &base);
        let mut inks = self.cache.palette(adjusted, &base);
        if colour {
            let settings = Params {
                mode: Mode::Indexed,
                hue: current.hue,
                saturation: current.saturation,
                ..Default::default()
            };
            let transform = image_transform(&settings);
            for ink in &mut inks {
                if ink.source == ink.print && !base.locked.contains(&ink.source) {
                    ink.source = unpack(pack(transform(ink.source.map(f32::from))));
                    ink.print = ink.source;
                }
            }
        }
        inks
    }

    pub fn render(&mut self, request: RenderRequest<'_>) -> Result<RenderedFrame> {
        self.render_inner(request, false)
    }

    pub fn preview_adjusted(&mut self, request: RenderRequest<'_>) -> Result<RenderedFrame> {
        self.render_inner(request, true)
    }

    fn render_inner(
        &mut self,
        request: RenderRequest<'_>,
        adjusted: bool,
    ) -> Result<RenderedFrame> {
        let mut job = request.prepare(&mut self.cache, adjusted)?;
        let mut frame = job.clean_frame(&mut self.cache);
        if job.finishing {
            let layout = job.export.unwrap();
            let step = |pitch: f64, actual: usize, target: usize| {
                if job.params.draws_cells() {
                    (pitch * actual as f64 / target as f64).round().max(1.) as usize
                } else {
                    1
                }
            };
            let pitch = (
                step(layout.pitch.0, frame.width, layout.size.0),
                step(layout.pitch.1, frame.height, layout.size.1),
            );
            self.finish(&mut frame, &job.params, pitch, job.history.map(|(_, m)| m));
        }
        if let Some((_, max_side)) = job.preview {
            frame.fit_texture(max_side);
        }
        Ok(frame)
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
                frame.masks.as_deref().zip(frame.cmyk.as_ref()),
                &mut frame.px,
                frame.width,
                frame.cover,
            );
        }
        effects::apply_packed(p, frame, pitch, &mut self.planes, memory);
    }
}

type CleanKey = (Params, Quality, usize);

struct PreparedRender<'a> {
    target: Target<'a>,
    params: Params,
    preview: Option<(Quality, usize)>,
    export: Option<Layout>,
    history: Option<(f64, &'a mut Memory)>,
    finishing: bool,
}

impl<'a> RenderRequest<'a> {
    fn prepare(self, cache: &mut PreviewCache, adjusted: bool) -> Result<PreparedRender<'a>> {
        let RenderRequest {
            target,
            params,
            output,
            clean,
            history,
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
        let mut history = history;
        if let Some((_, m)) = &mut history {
            m.trails.retain(|t| {
                !clean && !adjusted && p.effects.iter().any(|e| e.id == t.id && e.persistent())
            });
        }
        let history =
            history.filter(|(amount, _)| *amount > 0. || p.effects.iter().any(|e| e.persistent()));
        let finishing = !adjusted
            && !clean
            && (p.print.enabled || p.effects.iter().any(|e| !e.before && e.active()));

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

impl PreparedRender<'_> {
    fn clean_key(&self, cache: &PreviewCache) -> Option<CleanKey> {
        let (quality, side) = self.preview?;
        if self.export.is_none()
            || self.history.is_some()
            || (!self.finishing && cache.clean.is_none())
        {
            return None;
        }
        let mut key = self.params.clone();
        key.print = Default::default();
        key.effects.retain(|e| e.before);
        Some((key, quality, side))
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
        let frame = self.rasterise(cache);
        if self.finishing
            && frame.px.len() <= 5_000_000
            && let Some(key) = key
        {
            cache.clean = Some((key, frame.clone()));
        }
        frame
    }

    fn rasterise(&mut self, cache: &mut PreviewCache) -> RenderedFrame {
        let p = &mut self.params;
        let preview = self.preview;
        let mut history = self
            .history
            .as_mut()
            .filter(|(a, _)| *a > 0.)
            .map(|(a, m)| (*a, &mut **m));
        let picture;
        let (src, adj) = match self.target {
            Target::Production(src) => (src, Arc::new(adjust(src, p))),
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
            if let Some((_, memory)) = history {
                memory.cells = None;
            }
            return adjusted_frame(&adj, src.size(), p.palette.take());
        };
        let plan = RenderPlan::new(src, p, export, preview);
        let previous = history
            .as_ref()
            .and_then(|(amount, memory)| memory.previous(*amount));
        let raster = dither(src, &adj, p, &plan, previous);
        if let Some((_, memory)) = history {
            memory.keep(&raster);
        }
        let mut frame = composition::compose(
            src,
            adj.alpha.as_deref(),
            raster,
            plan.raster,
            plan.export,
            p,
        );
        if preview.is_some() {
            frame.coverage = coverage(&frame);
        }

        frame
    }
}

#[derive(Default)]
struct PreviewCache {
    source: Weak<Source>,
    scaled: [Option<Arc<Source>>; Quality::ALL.len()],
    adjusted: AdjustCache,
    standard: AdjustCache,
    palette: Option<PreviewPalette>,
    clean: Option<(CleanKey, RenderedFrame)>,
}

impl PreviewCache {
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
struct AdjustCache(Option<(std::sync::Weak<Source>, Params, Arc<Adjusted>)>);

impl AdjustCache {
    fn get(&mut self, src: &Arc<Source>, p: &Params) -> Arc<Adjusted> {
        let (id, key) = (Arc::downgrade(src), p.adjust_key());
        match &self.0 {
            Some((i, k, a)) if i.ptr_eq(&id) && *k == key => a.clone(),
            _ => {
                self.0 = None;
                let a = Arc::new(adjust(src, p));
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
    }
}
