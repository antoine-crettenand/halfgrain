use super::*;

pub(super) fn render(
    src: &Source,
    adj: &Adjusted,
    p: &mut Params,
    export: Layout,
    preview: Option<(Quality, usize)>,
    history: Option<(f64, &mut Memory)>,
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
        let mut shadows =
            if p.algorithm.two_colour() && matches!(p.mode, Mode::Tonal | Mode::Indexed) {
                renderer.pass(adj, &p.split_colour_pass(false), 0)
            } else {
                renderer.pass(adj, p, 0)
            };
        let mut highlights = p.split_colour_pass(true);
        highlights.shape = highlights.shape.effective(highlights.algorithm);
        let lights = renderer.pass(adj, &highlights, 1);
        merge_tones(&mut shadows, lights, adj, &p.split);
        shadows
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
    history: Option<(f64, &'a mut Memory)>,
}

impl Patterns<'_> {
    fn pass(&mut self, adj: &Adjusted, p: &Params, index: usize) -> RenderedFrame {
        let plan = RenderPlan::new(
            self.src,
            p,
            self.export,
            self.preview,
            self.p.multiple_patterns(),
        );
        let previous = self
            .history
            .as_ref()
            .and_then(|(amount, m)| m.previous(index, *amount));
        let raster = dither(self.src, adj, p, &plan, previous);
        if let Some((_, m)) = &mut self.history {
            m.keep(index, &raster);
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
        p.shape = p.shape.effective(p.algorithm);
        p.mode = Mode::Tonal;
        p.inks = 1;
        p.highlights = [0; 3];
        p.highlights_amount = 50.;
        p.background = [255; 3];
        p.knockout = false;
        self.pass(adj, &p, plate)
    }

    fn fill_paper(&self, masks: &mut [u8], frame: &RenderedFrame) {
        let inks = self.p.overprint.inks;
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
                        *mask = nearest_ink(inks, samples, sy * samples.w + sx);
                    }
                }
            });
    }

    fn overprint(&mut self) -> RenderedFrame {
        let inks = self.p.overprint.inks;
        let axis = separation_axis(inks);
        let mut masks = {
            let first = self.plate(&separate(self.adj, axis, -1.), 0);
            let mut masks = vec![0; first.px.len()];
            register(&mut masks, &first, inks[0], 1);
            masks
        };
        let mut frame = self.plate(&separate(self.adj, axis, 1.), 1);
        register(&mut masks, &frame, inks[1], 2);
        if self.p.overprint.coverage > 0. {
            self.fill_paper(&mut masks, &frame);
        }
        let mixes = mixes(inks, self.p.knockout);
        frame
            .px
            .par_iter_mut()
            .zip(&mut masks)
            .for_each(|(v, mask)| {
                let alpha = *v & 0xff000000;
                if alpha == 0 {
                    *mask = 0;
                    *v = 0;
                    return;
                }
                *v = mixes[*mask as usize] & (alpha | 0xffffff);
            });
        frame.masks = Some(masks);
        frame.cmyk = Some(mixes);
        frame.spot_inks = true;
        frame
    }
}

fn merge_tones(dark: &mut RenderedFrame, light: RenderedFrame, adj: &Adjusted, split: &ToneSplit) {
    let (w, h) = (dark.width, dark.height);
    let (sx, sy) = (adj.w as f64 / w as f64, adj.h as f64 / h as f64);
    let point = split.point * 2.55;
    let softness = split.softness * 2.55;
    let select = |i: usize| {
        let (x, y) = ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
        let luma = if (w, h) == (adj.w, adj.h) {
            f64::from(adj.y[i])
        } else {
            adj.sample(&adj.y, x * sx, y * sy)
        };
        luma >= point + softness * (hash(x as i64, y as i64) - 0.5)
    };
    let blend = |i: usize, v: &mut u32| {
        if select(i) {
            *v = light.px[i];
            true
        } else {
            false
        }
    };
    if let (Some(dst), Some(src)) = (&mut dark.masks, light.masks) {
        dark.px
            .par_iter_mut()
            .zip(dst)
            .enumerate()
            .for_each(|(i, (v, mask))| {
                if blend(i, v) {
                    *mask = src[i];
                }
            });
    } else {
        dark.px.par_iter_mut().enumerate().for_each(|(i, v)| {
            blend(i, v);
        });
    }
}

// The neutral axis gives both plates the same tone. Project chroma onto the
// difference between the inks so changing opacity never changes the separation.
fn separation_axis(inks: [SpotInk; 2]) -> [f32; 3] {
    let diff: [f32; 3] =
        std::array::from_fn(|i| f32::from(inks[0].colour[i]) - f32::from(inks[1].colour[i]));
    let neutral = diff.iter().sum::<f32>() / 3.;
    let axis = diff.map(|v| v - neutral);
    let length = axis.iter().map(|v| v * v).sum::<f32>().sqrt().max(32.);
    axis.map(|v| v / length * 0.74)
}

fn separate(adj: &Adjusted, axis: [f32; 3], sign: f32) -> Adjusted {
    let [r, g, b] = &adj.rgb;
    let y = adj
        .y
        .par_iter()
        .enumerate()
        .map(|(i, luma)| {
            let chroma = axis[0] * (r[i] - g[i]) + axis[2] * (b[i] - g[i]);
            (luma + sign * chroma).clamp(0., 255.)
        })
        .collect();
    Adjusted {
        w: adj.w,
        h: adj.h,
        y,
        rgb: Default::default(),
        alpha: adj.alpha.clone(),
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

fn nearest_ink(inks: [SpotInk; 2], samples: &Adjusted, idx: usize) -> u8 {
    let colour = if samples.alpha.as_ref().is_some_and(|a| a[idx] == 0.) {
        [255.; 3]
    } else {
        samples.rgb.each_ref().map(|plane| plane[idx])
    };
    let distance = |ink: SpotInk| {
        let [r, g, b] = ink.colour.map(f32::from);
        (r - colour[0]).powi(2) + (g - colour[1]).powi(2) + (b - colour[2]).powi(2)
    };
    match inks.map(|ink| ink.opacity > 0.) {
        [false, false] => 0,
        [true, false] => 1,
        [false, true] => 2,
        [true, true] => {
            if distance(inks[0]) <= distance(inks[1]) {
                1
            } else {
                2
            }
        }
    }
}

fn mixes(inks: [SpotInk; 2], knockout: bool) -> [u32; 16] {
    let mut m = [0; 16];
    if !knockout {
        m[0] = pack([255.; 3]);
    }
    let [a, b] = inks.map(|ink| {
        ink.colour
            .map(|c| (255. - (255. - f64::from(c)) * ink.opacity / 100.).round())
    });
    m[1] = pack(a);
    m[2] = pack(b);
    m[3] = pack(std::array::from_fn(|i| a[i] * b[i] / 255.));
    m
}

fn register(masks: &mut [u8], f: &RenderedFrame, ink: SpotInk, bit: u8) {
    if ink.opacity == 0. {
        return;
    }
    let (w, h) = (f.width, f.height);
    let (sx, sy) = (f.cover.0 as f64 / w as f64, f.cover.1 as f64 / h as f64);
    let (sin, cos) = ink.angle.to_radians().sin_cos();
    let mark = |v: u32| v != 0 && v & 0xffffff == 0;
    if (ink.x, ink.y, ink.angle) == (0., 0., 0.) {
        masks.par_iter_mut().zip(&f.px).for_each(|(m, &v)| {
            if mark(v) {
                *m |= bit;
            }
        });
        return;
    }
    let (cx, cy) = (f.cover.0 as f64 / 2., f.cover.1 as f64 / 2.);
    masks.par_iter_mut().enumerate().for_each(|(i, m)| {
        let x = ((i % w) as f64 + 0.5) * sx - cx - ink.x;
        let y = ((i / w) as f64 + 0.5) * sy - cy - ink.y;
        let u = (x * cos + y * sin + cx) / sx;
        let v = (y * cos - x * sin + cy) / sy;
        if (0. ..w as f64).contains(&u)
            && (0. ..h as f64).contains(&v)
            && mark(f.px[v as usize * w + u as usize])
        {
            *m |= bit;
        }
    })
}
