use super::TimingMap;

const N: usize = TimingMap::SIDE;

/// Squared distance to crossings along rows, measured relative to the shorter picture side.
/// Only nearby rows can contribute, even for an image with a crossing at every texel.
fn crossings(
    pixels: &[u8],
    threshold: u8,
    dx: f32,
    dy: f32,
    radius: f32,
    transpose: bool,
) -> Vec<[f32; N]> {
    let mut distances = vec![[f32::INFINITY; N]; N];
    let span = (radius / dy) as usize;
    // Keep thin strokes visible when a single texel spans more than the brush diameter.
    let half = (dx * 0.5).min(radius * 0.75);
    for y in 0..N {
        let inside = |x: usize| pixels[if transpose { x * N + y } else { y * N + x }] >= threshold;
        let mut row = [f32::INFINITY; N];
        for x in 1..N {
            if inside(x) != inside(x - 1) {
                row[x - 1] = half;
                row[x] = half;
            }
        }
        if !row.contains(&half) {
            continue;
        }
        // Sweep both ways to find the nearest crossing before adding the perpendicular distance.
        for _ in 0..2 {
            for x in 1..N {
                row[x] = row[x].min(row[x - 1] + dx);
            }
            row.reverse();
        }
        let squared = row.map(|v| v * v);
        let first = y.saturating_sub(span);
        let last = (y + span).min(N - 1);
        for (i, target) in distances[first..=last].iter_mut().enumerate() {
            let offset = (y.abs_diff(first + i) as f32 * dy).powi(2);
            for x in 0..N {
                target[x] = target[x].min(squared[x] + offset);
            }
        }
    }
    distances
}

pub(super) fn stroke(
    pixels: &[u8],
    aspect: f64,
    threshold: f64,
    width: f64,
    softness: f64,
) -> Vec<u8> {
    let aspect = aspect as f32;
    let dx = aspect.max(1.) / N as f32;
    let dy = aspect.recip().max(1.) / N as f32;
    let threshold = (threshold * 255. / 100.).ceil() as u8;
    let radius = width as f32 / 200.;
    let fade = (softness as f32 / 100.).max(f32::EPSILON) * radius;
    let rows = crossings(pixels, threshold, dx, dy, radius, false);
    let columns = crossings(pixels, threshold, dy, dx, radius, true);
    let mut result = Vec::with_capacity(N * N);
    for (y, row) in rows.iter().enumerate() {
        for (x, &distance) in row.iter().enumerate() {
            let d = distance.min(columns[x][y]).sqrt();
            let t = ((radius - d) / fade).clamp(0., 1.);
            result.push((255. * t * t * (3. - 2. * t)).round() as u8);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlines_interior_holes_without_framing_the_canvas() {
        let mut mask = vec![255; N * N];
        for y in 80..176 {
            mask[y * N + 80..y * N + 176].fill(100);
        }
        let line = stroke(&mask, 2., 50., 6.25, 0.);
        let centre = N / 2;
        assert!(line[..N].iter().all(|&v| v == 0));
        for i in 0..N {
            let near = |r: usize| (80 - r..80 + r).contains(&i) || (176 - r..176 + r).contains(&i);
            assert_eq!(line[centre * N + i] > 0, near(4));
            assert_eq!(line[i * N + centre] > 0, near(8));
        }
        assert!(stroke(&mask, 1., 25., 6., 0.).iter().all(|&v| v == 0));
    }

    #[test]
    fn soft_outline_matches_a_drawn_stroke() {
        let mut mask = vec![0; N * N];
        mask[N * N / 2..].fill(255);
        let mut field = TimingMap::default();
        field.paint([0., 0.5], [1., 0.5], 1., 0.03125, 0.5, false);
        assert_eq!(stroke(&mask, 1., 50., 6.25, 50.), field.pixels());
    }
}
