use super::{Params, Quality, RenderedFrame, Source, transition::Order};
use crate::{
    files::Result,
    motion::{TransitionSettings, VariationFrame},
};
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
        let first = self.endpoint(&frame.first, &mut render)?;
        let mut result = Arc::unwrap_or_clone(first);
        let Some(params) = &frame.second else {
            return Ok(result);
        };
        let second = self.endpoint(params, &mut render)?;
        let size = (result.width, result.height);
        if size != (second.width, second.height) {
            return Err("Variation frames must share the same dimensions".into());
        }
        if !matches!(&self.order, Some((settings, dims, _)) if *settings == frame.settings && *dims == size)
        {
            self.order = Some((
                frame.settings,
                size,
                Order::new(source, size, frame.settings),
            ));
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
