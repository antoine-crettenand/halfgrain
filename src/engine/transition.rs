use super::{
    Adjusted, BASE_SIDE, Plane, Source, composition::CellAxis, detail, filters, hash, lum,
    resample_with,
};
use crate::motion::{TransitionKind, TransitionSettings};
use rayon::prelude::*;
use std::ops::Range;

/// One switch time per cell, independent of frame rate and playback direction.
pub(super) struct Order {
    size: (usize, usize),
    grid: (usize, usize),
    aligned: Option<[CellAxis; 2]>,
    columns: Vec<(usize, Range<usize>)>,
    times: Vec<u16>,
}

impl Order {
    pub(super) fn new(src: &Source, size: (usize, usize), settings: TransitionSettings) -> Self {
        use TransitionKind::*;
        // Use the logical source even when the preview holds a smaller proxy.
        let step = settings.size.max(1) as f64 * src.unit();
        let cells = |n: usize| (n as f64 / step).round().max(1.) as usize;
        let (cols, rows) = (cells(src.width), cells(src.height));
        let grid = (cols, rows);
        let tones = match settings.kind {
            Darks | Lights | Detail => percentiles(src, grid, settings.kind == Detail),
            _ => Plane::new(),
        };
        let (w, h) = (size.0 as f64, size.1 as f64);
        let (sin, cos) = settings.angle.to_radians().sin_cos();
        let span = w * cos.abs() + h * sin.abs();
        let [cx, cy] = settings.centre.map(|v| v / 100.);
        let radius = (w * cx.max(1. - cx)).hypot(h * cy.max(1. - cy));
        let times = (0..cols * rows)
            .into_par_iter()
            .map(|i| {
                let (x, y) = (i % cols, i / cols);
                let (u, v) = (
                    (x as f64 + 0.5) / cols as f64,
                    (y as f64 + 0.5) / rows as f64,
                );
                let t = match settings.kind {
                    Darks => f64::from(tones[i]),
                    Lights | Detail => 1. - f64::from(tones[i]),
                    Sweep => 0.5 + ((u - 0.5) * w * cos + (v - 0.5) * h * sin) / span,
                    Radial => ((u - cx) * w).hypot((v - cy) * h) / radius,
                    Scatter => scatter(x, y),
                };
                (t * 65536.) as u16
            })
            .collect();
        Self {
            size,
            grid,
            aligned: None,
            columns: columns(size.0, cols, None),
            times,
        }
    }

    // A Pixel size track can change the grid without changing the source or reveal order.
    pub(super) fn align(&mut self, axes: Option<[CellAxis; 2]>) {
        if self.aligned != axes {
            self.columns = columns(self.size.0, self.grid.0, axes.map(|a| a[0]));
            self.aligned = axes;
        }
    }

    pub(super) fn apply(&self, first: &mut [u32], second: &[u32], progress: f64) {
        let (w, h) = self.size;
        let (cols, rows) = self.grid;
        debug_assert_eq!(first.len(), w * h);
        debug_assert_eq!(second.len(), first.len());
        if progress <= 0. {
            return;
        }
        if progress >= 1. {
            first.copy_from_slice(second);
            return;
        }
        let cutoff = (progress * 65536.) as u16;
        first
            .par_chunks_mut(w)
            .zip(second.par_chunks(w))
            .enumerate()
            .for_each(|(y, (a, b))| {
                let row = index(y, h, rows, self.aligned.map(|a| a[1]));
                let times = &self.times[row * cols..][..cols];
                for (x, span) in &self.columns {
                    if times[*x] < cutoff {
                        a[span.clone()].copy_from_slice(&b[span.clone()]);
                    }
                }
            });
    }
}

// Sample the reveal once per shared print cell. With unrelated grids keep
// sampling at output pixel centres, including the original tie break.
fn index(i: usize, pixels: usize, count: usize, axis: Option<CellAxis>) -> usize {
    let (centre, extent) = axis.map_or((2 * i + 1, 2 * pixels), |a| a.centre(i, pixels));
    (centre * count - 1) / extent
}

fn columns(width: usize, cols: usize, axis: Option<CellAxis>) -> Vec<(usize, Range<usize>)> {
    let mut spans = Vec::with_capacity(cols.min(width));
    let mut start = 0;
    let mut column = index(0, width, cols, axis);
    for x in 1..width {
        let next = index(x, width, cols, axis);
        if next != column {
            spans.push((column, start..x));
            start = x;
            column = next;
        }
    }
    spans.push((column, start..width));
    spans
}

fn scatter(x: usize, y: usize) -> f64 {
    hash(x as i64 + 1, y as i64 + 1)
}

fn average(
    from: (usize, usize),
    to: (usize, usize),
    alpha: Option<impl Fn(usize) -> f32 + Sync>,
    sample: impl Fn(usize) -> f32 + Sync,
) -> (Plane, Option<Plane>) {
    let pitch = (from.0 as f64 / to.0 as f64, from.1 as f64 / to.1 as f64);
    let mut values = resample_with(from, to, pitch, |i| {
        sample(i) * alpha.as_ref().map_or(1., |a| a(i))
    });
    let opacity = alpha.map(|a| resample_with(from, to, pitch, a));
    if let Some(a) = &opacity {
        filters::unpremultiply(&mut values, a);
    }
    (values, opacity)
}

fn percentiles(src: &Source, grid: (usize, usize), by_detail: bool) -> Plane {
    // Measure contrast before averaging into cells so fine texture survives.
    // Bound the temporary planes to the standard preview size even for print.
    let scale = (BASE_SIDE as f64 / src.w.max(src.h) as f64).min(1.);
    let dim = |n: usize| (n as f64 * scale).round().max(1.) as usize;
    let (w, h) = if by_detail {
        (dim(src.w), dim(src.h))
    } else {
        grid
    };
    let size = (w, h);
    let [r, g, b] = &src.rgb;
    let opacity = src.alpha.as_ref().map(|a| |i| a.get(i));
    let (y, alpha) = average(src.raster_size(), size, opacity, |i| {
        lum(r.get(i).into(), g.get(i).into(), b.get(i).into()) as f32
    });
    let (mut scores, alpha) = if by_detail {
        let adj = Adjusted {
            w,
            h,
            rgb: Default::default(),
            y,
            alpha,
        };
        let contrast = detail::contrast(&adj);
        average(size, grid, adj.alpha.as_ref().map(|a| |i| a[i]), |i| {
            contrast[i]
        })
    } else {
        (y, alpha)
    };

    // Spread equal tones through their share of the duration. Otherwise a flat
    // background would switch in a single frame. Invisible cells take no time.
    let bin = |v: f32| v.round() as u8 as usize;
    let weight = |i: usize| alpha.as_ref().map_or(1., |a| f64::from(a[i]));
    let mut counts = [0.; 256];
    for (i, &v) in scores.iter().enumerate() {
        counts[bin(v)] += weight(i);
    }
    let mut starts = [0.; 256];
    let mut total = 0.;
    for (start, count) in starts.iter_mut().zip(counts) {
        *start = total;
        total += count;
    }
    for (i, v) in scores.iter_mut().enumerate() {
        let k = bin(*v);
        let noise = scatter(i % grid.0, i / grid.0);
        *v = if weight(i) > 0. {
            ((starts[k] + counts[k] * noise) / total) as f32
        } else {
            noise as f32
        };
    }
    scores
}

#[cfg(test)]
mod tests {
    use super::*;
    use TransitionKind::*;

    fn settings(kind: TransitionKind, size: usize) -> TransitionSettings {
        TransitionSettings {
            kind,
            size,
            angle: 0.,
            centre: [50.; 2],
        }
    }

    fn reveal(order: &Order, progress: f64) -> Vec<u32> {
        let n = order.size.0 * order.size.1;
        let mut pixels = vec![0; n];
        order.apply(&mut pixels, &vec![u32::MAX; n], progress);
        pixels
    }

    #[test]
    fn flat_images_reveal_repeatably_without_blending_or_reversing() {
        let src = Source::new(32, 16, 32, 16, &[100, 100, 100, 255].repeat(512));
        for kind in [Darks, Lights, Detail, Scatter, Sweep, Radial] {
            let order = Order::new(&src, (51, 17), settings(kind, 2));
            let proxy = Order::new(&src.proxy_to(8), (51, 17), settings(kind, 2));
            assert_eq!(order.times, proxy.times);
            let mut last = reveal(&order, 0.);
            assert!(last.iter().all(|&p| p == 0));
            for step in 1..=8 {
                let next = reveal(&order, step as f64 / 8.);
                assert!(
                    last.iter()
                        .zip(&next)
                        .all(|(&a, &b)| b == a || b == u32::MAX)
                );
                if step == 4 {
                    assert!(next.contains(&0) && next.contains(&u32::MAX));
                }
                last = next;
            }
            assert!(last.iter().all(|&p| p == u32::MAX));
        }
    }

    #[test]
    fn hidden_colours_do_not_change_cell_averages() {
        let src = Source::new(
            4,
            1,
            4,
            1,
            &[
                60, 60, 60, 255, 255, 255, 255, 0, 190, 190, 190, 255, 0, 0, 0, 0,
            ],
        );
        let half = |kind| reveal(&Order::new(&src, src.size(), settings(kind, 2)), 0.5);
        assert_eq!(half(Darks), [u32::MAX, u32::MAX, 0, 0]);
        assert_eq!(half(Lights), [0, 0, u32::MAX, u32::MAX]);
    }

    #[test]
    fn detail_finds_texture_inside_a_cell_with_the_same_average_tone() {
        let pixels: Vec<_> = (0..16)
            .flat_map(|x| {
                let v = if x < 8 {
                    128
                } else if x % 2 == 0 {
                    32
                } else {
                    224
                };
                [v, v, v, 255]
            })
            .collect();
        let src = Source::new(16, 1, 16, 1, &pixels);
        let order = Order::new(&src, (2, 1), settings(Detail, 8));
        assert_eq!(reveal(&order, 0.5), [0, u32::MAX]);
    }

    #[test]
    fn geometry_respects_direction_centre_and_output_aspect() {
        let src = Source::new(4, 2, 2, 1, &[255; 8]);
        let half = |s| reveal(&Order::new(&src, (8, 2), s), 0.5);
        let mut sweep = settings(Sweep, 1);
        let left = [u32::MAX, u32::MAX, u32::MAX, u32::MAX, 0, 0, 0, 0].repeat(2);
        assert_eq!(half(sweep), left);
        sweep.angle = 90.;
        assert_eq!(half(sweep), [[u32::MAX; 8], [0; 8]].concat());
        let mut radial = settings(Radial, 1);
        radial.centre = [0.; 2];
        assert_eq!(half(radial), left);
    }
}
