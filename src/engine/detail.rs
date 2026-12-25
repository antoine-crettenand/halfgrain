use super::{Adjusted, Plane};
use rayon::prelude::*;

pub(super) fn contrast(adj: &Adjusted) -> Plane {
    let mut result = Plane::new();
    contrast_into(adj, &mut result);
    result
}

/// Local luminance contrast, measured before either pattern adds its own texture.
/// Scale the neighbourhood with the image so preview and print cover the same area.
pub(super) fn contrast_into(adj: &Adjusted, result: &mut Plane) {
    let (w, h) = (adj.w, adj.h);
    let radius = ((w.max(h) as f64 * 0.0175).round() as usize).max(1);
    let rows = (2 * radius + 1).max(32);
    result.resize(w * h, 0.);
    // Slide a box over each band, keeping just the column sums for its current
    // rows. Each band reads past its boundaries so the join never prints.
    result
        .par_chunks_mut(w * rows)
        .enumerate()
        .for_each(|(band, pixels)| {
            let start = band * rows;
            let mut columns = vec![Moments::default(); w];
            for y in start.saturating_sub(radius)..(start + radius).min(h) {
                update(&mut columns, adj, y, 1.);
            }
            for (dy, row) in pixels.chunks_mut(w).enumerate() {
                let y = start + dy;
                if y + radius < h {
                    update(&mut columns, adj, y + radius, 1.);
                }
                if dy > 0 && y > radius {
                    update(&mut columns, adj, y - radius - 1, -1.);
                }
                let mut window = Moments::default();
                for column in columns.iter().take(radius) {
                    window.accumulate(column, 1.);
                }
                for (x, value) in row.iter_mut().enumerate() {
                    if x + radius < w {
                        window.accumulate(&columns[x + radius], 1.);
                    }
                    if x > radius {
                        window.accumulate(&columns[x - radius - 1], -1.);
                    }
                    *value = window.score();
                }
            }
        });
}

#[derive(Clone, Copy, Default)]
struct Moments {
    weight: f64,
    sum: f64,
    squares: f64,
}

impl Moments {
    fn accumulate(&mut self, other: &Self, sign: f64) {
        self.weight += sign * other.weight;
        self.sum += sign * other.sum;
        self.squares += sign * other.squares;
    }

    fn score(self) -> f32 {
        if self.weight <= 0. {
            return 0.;
        }
        let mean = self.sum / self.weight;
        let deviation = (self.squares / self.weight - mean * mean).max(0.).sqrt();
        // Give fine textures room on the slider. A deviation of about five
        // grey levels lands at the midpoint and the maximum (127.5) at 255.
        (265. * deviation / (deviation + 5.)) as f32
    }
}

fn update(columns: &mut [Moments], adj: &Adjusted, y: usize, sign: f64) {
    let offset = y * adj.w;
    for (x, column) in columns.iter_mut().enumerate() {
        let i = offset + x;
        let luma = f64::from(adj.y[i]);
        let weight = sign * adj.alpha.as_ref().map_or(1., |a| f64::from(a[i]));
        column.weight += weight;
        column.sum += weight * luma;
        column.squares += weight * luma * luma;
    }
}
