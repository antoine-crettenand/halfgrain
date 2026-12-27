use super::{Params, Quality, RenderedFrame, Source, transition::Order};
use crate::{
    files::Result,
    motion::{Looks, TransitionSettings, VariationFrame},
};
use rayon::prelude::*;
use std::sync::Arc;

/// Scoped to one source image. Both treatments are fully printed before the
/// reveal, so even unrelated palettes and post-processing can share a frame.
#[derive(Default)]
pub(crate) struct VariationCache {
    preview: Option<(Quality, usize)>,
    transient: bool,
    endpoints: Vec<(Params, Arc<RenderedFrame>)>,
    order: Option<(TransitionSettings, (usize, usize), Order)>,
}

impl VariationCache {
    /// Decoded video frames are consumed once during export.
    pub(crate) fn transient() -> Self {
        Self {
            transient: true,
            ..Default::default()
        }
    }

    fn endpoint(
        &mut self,
        params: &Params,
        render: &mut impl FnMut(&Params) -> Result<RenderedFrame>,
    ) -> Result<Arc<RenderedFrame>> {
        if let Some(i) = self.endpoints.iter().position(|(key, _)| key == params) {
            let hit = self.endpoints.remove(i);
            let frame = hit.1.clone();
            self.endpoints.push(hit);
            return Ok(frame);
        }
        if self.endpoints.len() == 2 {
            self.endpoints.remove(0);
        }
        let mut frame = render(params)?;
        // A composite has no single set of plates or editable palette.
        frame.palette = None;
        frame.coverage.clear();
        frame.masks = None;
        frame.cmyk = None;
        frame.spot_inks = 0;
        let frame = Arc::new(frame);
        if !self.transient && frame.px.len() <= 10_000_000 {
            self.endpoints.push((params.clone(), frame.clone()));
        }
        Ok(frame)
    }

    pub(crate) fn render(
        &mut self,
        source: &Source,
        frame: &VariationFrame,
        preview: Option<(Quality, usize)>,
        mut render: impl FnMut(&Params) -> Result<RenderedFrame>,
    ) -> Result<RenderedFrame> {
        if preview != self.preview {
            self.endpoints.clear();
            self.preview = preview;
        }
        let (base, rest) = frame
            .samples
            .split_first()
            .expect("one or more timing samples");
        let mut result = self.render_pair(source, base, frame.settings, &mut render)?;
        if rest.is_empty() || rest.iter().all(|sample| sample == base) {
            return Ok(result);
        }

        // Where all looks have the same pixel grid, take one decision for the
        // entire cell even for cropped final cells or a scaled preview.
        let (w, h) = (result.width, result.height);
        let axes = result.cell_grid.filter(|_| {
            let step = super::cell_step(source, &base.first);
            frame.samples.iter().all(|pair| {
                std::iter::once(&pair.first)
                    .chain(&pair.second)
                    .all(|p| p.draws_cells() && super::cell_step(source, p) == step)
            })
        });
        let position = |i, n, axis: usize| {
            let (centre, extent) = axes.map_or((2 * i + 1, 2 * n), |grid| grid[axis].centre(i, n));
            (centre as f64 / extent as f64, centre as i64)
        };
        let columns: Vec<_> = (0..w).map(|x| position(x, w, 0)).collect();
        let field = &base.first.timing;
        let mut assignment = vec![0u8; w * h];
        let used = assignment
            .par_chunks_mut(w)
            .enumerate()
            .map(|(y, row)| {
                let (v, cy) = position(y, h, 1);
                let mut used = 0u16;
                for (slot, &(u, cx)) in row.iter_mut().zip(&columns) {
                    let value = field.sample(u, v) * rest.len() as f64;
                    let index = value as usize + usize::from(value.fract() > super::hash(cx, cy));
                    *slot = index as u8;
                    used |= 1 << index;
                }
                used
            })
            .reduce(|| 0, |a, b| a | b);
        for (index, pair) in frame.samples.iter().enumerate().skip(1) {
            if used & (1 << index) == 0 || pair == base {
                continue;
            }
            let sample = self.render_pair(source, pair, frame.settings, &mut render)?;
            if (sample.width, sample.height) != (w, h) {
                return Err("Field samples must share the same dimensions".into());
            }
            result
                .px
                .par_iter_mut()
                .zip(&sample.px)
                .zip(&assignment)
                .with_min_len(16384)
                .for_each(|((dst, src), &slot)| {
                    if slot as usize == index {
                        *dst = *src;
                    }
                });
        }
        Ok(result)
    }

    fn render_pair(
        &mut self,
        source: &Source,
        frame: &Looks,
        settings: TransitionSettings,
        render: &mut impl FnMut(&Params) -> Result<RenderedFrame>,
    ) -> Result<RenderedFrame> {
        let first = self.endpoint(&frame.first, render)?;
        let mut result = Arc::unwrap_or_clone(first);
        let Some(params) = &frame.second else {
            return Ok(result);
        };
        let second = self.endpoint(params, render)?;
        let size = (result.width, result.height);
        if size != (second.width, second.height) {
            return Err("Variation frames must share the same dimensions".into());
        }
        if !matches!(&self.order, Some((previous, dims, _)) if *previous == settings && *dims == size)
        {
            self.order = Some((settings, size, Order::new(source, size, settings)));
        }
        if result.cell_grid != second.cell_grid {
            result.cell_grid = None;
        }
        let (_, _, order) = self.order.as_mut().unwrap();
        order.align(result.cell_grid);
        order.apply(&mut result.px, &second.px, frame.progress);
        Ok(result)
    }
}
