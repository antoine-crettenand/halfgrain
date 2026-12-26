use super::*;

struct Spot {
    cell: (usize, usize),
    offset: (f64, f64),
}

impl Rendered {
    fn ink_at(&self, spot: &Spot, p: &Params) -> u32 {
        let (gx, gy) = spot.cell;
        let own = self.px[gy * self.w + gx];
        let reach = 0.5 + p.cell_bleed() / 100.0 * 0.7;
        let (mut best, mut colour) = (f64::MAX, if own == 0 { 0 } else { self.paper });
        let around: &[isize] = if p.cell_bleed() > 0.0 {
            &[-1, 0, 1]
        } else {
            &[0]
        };
        for (j, i) in around
            .iter()
            .flat_map(|&j| around.iter().map(move |&i| (j, i)))
        {
            let cell = gx.checked_add_signed(i).zip(gy.checked_add_signed(j));
            let Some((cx, cy)) = cell.filter(|c| c.0 < self.w && c.1 < self.h) else {
                continue;
            };
            let c = self.px[cy * self.w + cx];
            if c == self.paper || c == 0 {
                continue;
            }
            let (dx, dy) = (spot.offset.0 - i as f64, spot.offset.1 - j as f64);
            let d = if p.round_dots {
                dx.hypot(dy)
            } else {
                dx.abs().max(dy.abs())
            };
            if d <= reach && d < best {
                (best, colour) = (d, c);
            }
        }
        if p.mode == Mode::Indexed && colour == self.paper && colour != 0 {
            colour | PAPER_TAG
        } else {
            colour
        }
    }
}

fn sample_index(i: usize, pixels: usize, cells: usize) -> usize {
    (2 * i + 1) * cells / (2 * pixels)
}

/// The sampling geometry of one printed axis, before the final texture fit.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct CellAxis {
    raster: usize,
    samples: usize,
    pitch: f64,
    source: usize,
    step: usize,
}

impl CellAxis {
    fn coordinate(self, i: usize) -> f64 {
        let centre = i as f64 + 0.5;
        if self.raster == self.samples {
            centre / self.pitch
        } else {
            ((centre * self.samples as f64 / self.raster as f64).floor() + 0.5) / self.pitch
        }
    }

    /// Return the centre of the visible part of a cell in source coordinates, doubled.
    pub(super) fn centre(self, i: usize, pixels: usize) -> (usize, usize) {
        let raster = sample_index(i, pixels, self.raster);
        let start = self.coordinate(raster) as usize * self.step;
        (
            start + (start + self.step).min(self.source),
            2 * self.source,
        )
    }
}

fn expand(r: Rendered, plan: Layout, axes: [CellAxis; 2], shaped: bool, p: &Params) -> Vec<u32> {
    let Layout {
        size: (width, height),
        pitch,
        ..
    } = plan;
    if r.fine || (!shaped && pitch == (1., 1.) && width == r.w && height == r.h) {
        return r.px;
    }
    let mut out = vec![0u32; width * height];
    out.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        let v = axes[1].coordinate(y);
        let gy = if plan.native {
            sample_index(y, height, r.h)
        } else {
            (v as usize).min(r.h - 1)
        };
        for (x, o) in row.iter_mut().enumerate() {
            let u = axes[0].coordinate(x);
            let gx = if plan.native {
                sample_index(x, width, r.w)
            } else {
                (u as usize).min(r.w - 1)
            };
            *o = if shaped {
                let spot = Spot {
                    cell: (gx, gy),
                    offset: (u.fract() - 0.5, v.fract() - 0.5),
                };
                r.ink_at(&spot, p)
            } else {
                r.px[gy * r.w + gx]
            };
        }
    });
    out
}

fn print_plates(px: &mut [u32], mixes: &[u32; 16]) -> Vec<u8> {
    px.par_iter_mut()
        .map(|v| {
            let code = *v;
            let mask = (code & 15) as u8;
            *v = if code == 0 { 0 } else { mixes[mask as usize] };
            mask
        })
        .collect()
}

fn alpha_byte(opacity: f64, x: usize, y: usize, p: &Params) -> u32 {
    match p.alpha_mode {
        AlphaMode::Preserve => (opacity * 255.).round() as u32,
        AlphaMode::Threshold => {
            255 * u32::from(opacity > 0. && opacity >= p.alpha_threshold / 100.)
        }
        AlphaMode::Dither => 255 * u32::from(opacity > hash(x as i64, y as i64)),
    }
}

fn cover(px: &mut [u32], width: usize, alpha: impl Fn(usize, usize) -> u32 + Sync) {
    px.par_iter_mut().enumerate().for_each(|(i, v)| {
        if *v != 0 {
            let a = alpha(i % width, i / width);
            *v = if a == 0 {
                0
            } else {
                (*v & 0xffffff) | (a << 24)
            };
        }
    });
}

fn cover_cells(
    px: &mut [u32],
    src: &Source,
    a: &[f32],
    (gw, gh, step): (usize, usize, usize),
    plan: Layout,
    p: &Params,
) {
    let cells = resample(
        a,
        src.w,
        src.h,
        gw,
        gh,
        src.w as f64 / src.width as f64 * step as f64,
        src.h as f64 / src.height as f64 * step as f64,
    );
    cover(px, plan.size.0, |x, y| {
        let (x, y) = (
            sample_index(x, plan.size.0, gw),
            sample_index(y, plan.size.1, gh),
        );
        alpha_byte(f64::from(cells[y * gw + x]), x, y, p)
    });
}

fn cover_pixels(px: &mut [u32], src: &Source, a: &[f32], plan: Layout, p: &Params) {
    let (width, height) = plan.size;
    let (w, h) = (src.w.min(width), src.h.min(height));
    let reduced;
    let a = if (w, h) == (src.w, src.h) {
        a
    } else {
        reduced = resize(a, (src.w, src.h), (w, h));
        &reduced
    };
    let (sx, sy) = (w as f64 / width as f64, h as f64 / height as f64);
    cover(px, width, |x, y| {
        let (fx, fy) = ((x as f64 + 0.5) * sx, (y as f64 + 0.5) * sy);
        alpha_byte(sample(a, w, h, fx, fy, None), x, y, p)
    });
}

pub(super) fn compose(
    src: &Source,
    alpha: Option<&[f32]>,
    mut r: Rendered,
    plan: Layout,
    export: Layout,
    p: &Params,
) -> RenderedFrame {
    let (width, height) = plan.size;
    let cells = (r.w, r.h, r.step);
    let palette = r.palette.take();
    let cmyk = r.cmyk;
    let shaped = export.draws_shapes(p);
    let samples = if shaped { export } else { plan };
    let axis = |raster, samples, pitch, source| CellAxis {
        raster,
        samples,
        pitch,
        source,
        step: r.step,
    };
    let axes = [
        axis(width, samples.size.0, samples.pitch.0, src.width),
        axis(height, samples.size.1, samples.pitch.1, src.height),
    ];
    let cell_grid = (!r.fine && !plan.native).then_some(axes);
    let mut px = expand(r, plan, axes, shaped, p);
    let mut masks = cmyk.map(|mixes| print_plates(&mut px, &mixes));
    if let Some(a) = alpha {
        if plan.native {
            cover_cells(&mut px, src, a, cells, plan, p);
        } else {
            cover_pixels(&mut px, src, a, plan, p);
        }
        if let Some(masks) = &mut masks {
            masks.par_iter_mut().zip(&px).for_each(|(m, v)| {
                if *v == 0 {
                    *m = 0;
                }
            });
        }
    }
    RenderedFrame {
        px,
        width,
        height,
        masks,
        cmyk,
        spot_inks: 0,
        cell_grid,
        palette,
        cover: export.size,
        coverage: Vec::new(),
    }
}

impl RenderedFrame {
    pub(super) fn fit_texture(&mut self, max_side: usize) {
        let long = self.width.max(self.height);
        if long <= max_side {
            return;
        }
        let scale = max_side.max(1) as f64 / long as f64;
        let w = ((self.width as f64 * scale).round() as usize).max(1);
        let h = ((self.height as f64 * scale).round() as usize).max(1);
        let index = |i| {
            sample_index(i / w, h, self.height) * self.width + sample_index(i % w, w, self.width)
        };
        self.px = (0..w * h)
            .into_par_iter()
            .map(|i| self.px[index(i)])
            .collect();
        if let Some(m) = &mut self.masks {
            *m = (0..w * h).into_par_iter().map(|i| m[index(i)]).collect();
        }
        self.width = w;
        self.height = h;
    }
}
