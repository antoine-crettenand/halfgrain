use super::*;

pub(super) fn render(
    src: &Source,
    adj: &Adjusted,
    p: &mut Params,
    export: Layout,
    preview: Option<(Quality, usize)>,
    history: Option<PatternHistory<'_>>,
    split_field: &[f32],
) -> RenderedFrame {
    if p.split_enabled() && p.mode == Mode::Indexed && p.palette.is_none() {
        p.palette = Some(Clusters::new(adj).swatches(p));
    }
    let mut renderer = Patterns {
        src,
        adj,
        p,
        export,
        preview,
        history,
    };
    if p.mode == Mode::Overprint {
        renderer.overprint()
    } else if p.split_enabled() {
        let mut first = if p.algorithm.two_colour() && matches!(p.mode, Mode::Tonal | Mode::Indexed)
        {
            renderer.pass(adj, &p.split_colour_pass(false), 0)
        } else {
            renderer.pass(adj, p, 0)
        };
        let mut other = p.split_colour_pass(true);
        other.shape = other.shape.effective(other.algorithm);
        let second = renderer.pass(adj, &other, 1);
        merge_patterns(&mut first, second, adj, &p.split, split_field);
        first
    } else {
        renderer.pass(adj, p, 0)
    }
}

struct Patterns<'a> {
    src: &'a Source,
    adj: &'a Adjusted,
    p: &'a Params,
    export: Layout,
    preview: Option<(Quality, usize)>,
    history: Option<PatternHistory<'a>>,
}

impl Patterns<'_> {
    fn pass(&mut self, adj: &Adjusted, p: &Params, index: usize) -> RenderedFrame {
        let plan = RenderPlan::new(self.src, p, self.export, self.preview);
        let previous = self.history.as_ref().and_then(|m| m.previous(index));
        let mut raster = dither(self.src, adj, p, &plan, previous);
        if let Some(m) = &mut self.history {
            m.keep(index, &raster);
        }
        // The last plate carries the composite alpha. Empty cells mean no ink
        // here, even where an earlier plate still covers part of a scaled edge.
        if self.p.mode == Mode::Overprint
            && index + 1 == self.p.overprint.inks.len()
            && adj.alpha.is_some()
        {
            for pixel in &mut raster.px {
                if *pixel == 0 {
                    *pixel = raster.paper;
                }
            }
        }
        composition::compose(
            self.src,
            adj.alpha.as_deref(),
            raster,
            plan.raster,
            plan.export,
            p,
        )
    }

    fn plate(&mut self, adj: &Adjusted, plate: usize) -> RenderedFrame {
        let mut p = self.p.pattern_for(plate, false);
        // Without fill marks the plates are independent. Screen each just once.
        if self.p.overprint.coverage == 0.
            && p.temporal.inks.filtered(Mode::Overprint)
            && !p.temporal.inks.selected(Mode::Overprint, plate)
        {
            p.use_remaining_motion();
        }
        p.shape = p.shape.effective(p.algorithm);
        if p.algorithm == Algorithm::GrainTouch {
            p.shape.seed += 1000. * plate as f64;
        }
        p.mode = Mode::Tonal;
        p.inks = 1;
        p.highlights = [0; 3];
        p.highlights_amount = 50.;
        p.background = [255; 3];
        p.knockout = false;
        self.pass(adj, &p, plate)
    }

    fn fill_paper(&self, masks: &mut [u8], frame: &RenderedFrame) {
        let inks = &self.p.overprint.inks;
        let amount = self.p.overprint.coverage / 100.;
        let step = self.p.draws_cells().then(|| cell_step(self.src, self.p));
        let averaged = step
            .map(|s| Grid::cells(self.src, s))
            .filter(|grid| grid.w < self.adj.w || grid.h < self.adj.h)
            .map(|grid| grid.picture(self.adj, Mode::Overprint));
        let samples = averaged.as_ref().unwrap_or(self.adj);
        let axis = |source: usize, output: usize, pixels, count| {
            let cells = step.map_or(output as f64, |s| source as f64 / s as f64);
            coverage_axis(cells, pixels, count, averaged.is_some())
        };
        let x = axis(self.src.width, frame.cover.0, frame.width, samples.w);
        let y = axis(self.src.height, frame.cover.1, frame.height, samples.h);
        masks
            .par_chunks_mut(frame.width)
            .enumerate()
            .for_each(|(j, row)| {
                let (gy, sy) = y(j);
                for (i, mask) in row.iter_mut().enumerate() {
                    if *mask != 0 {
                        continue;
                    }
                    let (gx, sx) = x(i);
                    if screens::stochastic(gx + 31, gy + 17) < amount {
                        *mask = overprint::nearest_ink(inks, samples, sy * samples.w + sx);
                    }
                }
            });
    }

    fn overprint(&mut self) -> RenderedFrame {
        let inks = &self.p.overprint.inks;
        let mut masks = Vec::new();
        let mut cell_grid = None;
        // Keep only one screened plate in memory, even for four-ink prints.
        let mut i = 0;
        let mut frame = loop {
            let adj = overprint::separate(self.adj, inks, i);
            let plate = self.plate(&adj, i);
            let ink = inks[i];
            if i == 0 {
                cell_grid = plate.cell_grid;
            }
            if plate.cell_grid != cell_grid || (ink.x, ink.y, ink.angle) != (0., 0., 0.) {
                cell_grid = None;
            }
            masks.resize(plate.px.len(), 0);
            overprint::register(&mut masks, &plate, ink, 1 << i);
            if i + 1 == inks.len() {
                break plate;
            }
            i += 1;
        };
        if self.p.overprint.coverage > 0. {
            self.fill_paper(&mut masks, &frame);
        }
        let mixes = overprint::mixes(inks, self.p.knockout);
        overprint::apply_inks(&mut frame.px, &mut masks, &mixes, u8::MAX);
        frame.masks = Some(masks);
        frame.cmyk = Some(mixes);
        frame.spot_inks = inks.len();
        frame.cell_grid = cell_grid;
        frame
    }
}

fn merge_patterns(
    first: &mut RenderedFrame,
    second: RenderedFrame,
    adj: &Adjusted,
    split: &ToneSplit,
    field: &[f32],
) {
    let (w, h) = (first.width, first.height);
    let (sx, sy) = (adj.w as f64 / w as f64, adj.h as f64 / h as f64);
    let (point, softness) = match split.kind {
        SplitKind::Tone => (split.point * 2.55, split.softness * 2.55),
        SplitKind::Detail => {
            if split.sensitivity == 0. {
                return;
            }
            // Keep the feathered threshold inside the contrast range so flat
            // regions stay smooth until the slider reaches the very end.
            let point = (100. - split.sensitivity) * 2.55;
            (
                point,
                (split.softness * 2.55).min(2. * point.min(255. - point)),
            )
        }
    };
    if first.cell_grid != second.cell_grid {
        first.cell_grid = None;
    }
    let select = |i: usize| {
        let (x, y) = ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
        let value = if (w, h) == (adj.w, adj.h) {
            f64::from(field[i])
        } else {
            adj.sample(field, x * sx, y * sy)
        };
        let threshold = point + softness * (hash(x as i64, y as i64) - 0.5);
        match split.kind {
            SplitKind::Tone => value >= threshold,
            SplitKind::Detail => point == 0. || value > threshold,
        }
    };
    let blend = |i: usize, v: &mut u32| {
        if select(i) {
            *v = second.px[i];
            true
        } else {
            false
        }
    };
    if let (Some(dst), Some(src)) = (&mut first.masks, second.masks) {
        first
            .px
            .par_iter_mut()
            .zip(dst)
            .enumerate()
            .for_each(|(i, (v, mask))| {
                if blend(i, v) {
                    *mask = src[i];
                }
            });
    } else {
        first.px.par_iter_mut().enumerate().for_each(|(i, v)| {
            blend(i, v);
        });
    }
}

fn coverage_axis(
    cells: f64,
    pixels: usize,
    count: usize,
    averaged: bool,
) -> impl Fn(usize) -> (usize, usize) {
    let stride = if averaged { 1. } else { count as f64 / cells };
    move |i| {
        let cell = ((i as f64 + 0.5) * cells / pixels as f64) as usize;
        let centre = ((cell as f64 + 0.5) * stride) as usize;
        (cell, centre.min(count - 1))
    }
}
