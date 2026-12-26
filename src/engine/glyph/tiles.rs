use super::*;

fn contour(g: &Cells, i: usize) -> usize {
    let (x, y) = g.xy(i);
    let corner = |x: i32, y: i32| {
        let mut sum = 0.;
        let mut n = 0.;
        for j in (y - 1).max(0)..(y + 1).min(g.rows as i32) {
            for k in (x - 1).max(0)..(x + 1).min(g.cols as i32) {
                sum += g.ink[j as usize * g.cols + k as usize];
                n += 1.;
            }
        }
        sum / n
    };
    let v = [
        corner(x, y),
        corner(x + 1, y),
        corner(x + 1, y + 1),
        corner(x, y + 1),
    ];
    let mean = v.iter().sum::<f32>() / 4.;
    let mut code = 0;
    let levels = g.s.glyph_levels.round() as usize;
    for j in 1..levels {
        let t = j as f32 / levels as f32;
        let pattern = v.iter().fold(0, |n, &a| n * 2 + usize::from(a >= t));
        let bits = match pattern {
            5 | 10 => {
                if (mean >= t) == (pattern == 5) {
                    9
                } else {
                    6
                }
            }
            _ => [0, 2, 8, 16, 4, 0, 32, 1, 1, 32, 0, 4, 16, 8, 2, 0][pattern],
        };
        if bits != 0 && j % 4 == 0 {
            code |= 64;
        }
        code |= bits;
    }
    code
}

// A stamp pixel can represent several marks on grids smaller than 2 × 4.
// Bits follow the same row-major order as the diffusion pass.
fn braille_masks(w: usize, h: usize, weight: f64) -> Vec<u8> {
    let (dx, dy) = (w as f64 / 2., h as f64 / 4.);
    let radius = (0.24 + 0.32 * (weight / 100.)) * dx.min(dy);
    let mut masks = vec![0; w * h];
    let mut sampled = 0;
    for y in 0..h {
        let b = (y as f64 + 0.5) / h as f64 * 4.;
        let cy = (b.fract() - 0.5).abs() * dy;
        for x in 0..w {
            let a = (x as f64 + 0.5) / w as f64 * 2.;
            let cx = (a.fract() - 0.5).abs() * dx;
            if cx.hypot(cy) <= radius {
                let bit = 1 << (b as usize * 2 + a as usize);
                masks[y * w + x] = bit;
                sampled |= bit;
            }
        }
    }

    // Only dots missed by every pixel centre need a nearest-pixel fallback.
    for k in 0..8 {
        let bit = 1 << k;
        if sampled & bit == 0 {
            let x = (2 * (k % 2) + 1) * w / 4;
            let y = (2 * (k / 2) + 1) * h / 8;
            masks[y * w + x] |= bit;
        }
    }
    masks
}

fn teletext_masks(w: usize, h: usize, rows: usize, gap_percent: f64) -> Vec<u8> {
    let gap = 0.0032 * gap_percent * (w as f64 / 2.).min(h as f64 / rows as f64);
    // Resolve each axis independently so a missed row keeps the block's width.
    let span = |pixels: usize, count: usize, index: usize| {
        let pitch = pixels as f64 / count as f64;
        let mut hits = (0..pixels).filter(|&i| {
            let t = (i as f64 + 0.5) / pixels as f64 * count as f64;
            t as usize == index && (t.fract() - 0.5).abs() * pitch <= pitch / 2. - gap
        });
        let centre = (2 * index + 1) * pixels / (2 * count);
        let first = hits.next().unwrap_or(centre);
        first..=hits.next_back().unwrap_or(first)
    };
    let columns = [span(w, 2, 0), span(w, 2, 1)];
    let mut masks = vec![0; w * h];
    for row in 0..rows {
        for y in span(h, rows, row) {
            for (col, xs) in columns.iter().enumerate() {
                for x in xs.clone() {
                    masks[y * w + x] |= 1 << (row * 2 + col);
                }
            }
        }
    }
    masks
}

fn tile(g: &Cells, code: usize) -> Stamp {
    let (w, h) = (g.mw as f64, g.mh as f64);
    let side = w.min(h);
    let weight = g.s.glyph_weight / 100.;
    Stamp::new(g, |u, v| {
        let x = (u - 0.5) * w;
        let y = (v - 0.5) * h;
        match g.a {
            GlyphCircuit => {
                if code == 0 {
                    return false;
                }
                let thick = ((0.05 + ((code >> 4) - 1) as f64 / 7. * 0.15) * (0.5 + weight) * side)
                    .max(0.5);
                let links = code & 15;
                if links == 0 {
                    return x.abs().max(y.abs()) <= 2. * thick;
                }
                (x.abs() <= thick && (y.abs() <= thick || links & if y > 0. { 2 } else { 8 } != 0))
                    || (y.abs() <= thick && links & if x > 0. { 1 } else { 4 } != 0)
            }
            Topographic => {
                let thick = ((0.03 + 0.12 * weight) * side * if code & 64 != 0 { 1.9 } else { 1. })
                    .max(0.55);
                (code & 16 != 0 && y.abs() <= thick)
                    || (code & 32 != 0 && x.abs() <= thick)
                    || [(1, 0., 0.), (2, 0., 1.), (4, 1., 0.), (8, 1., 1.)]
                        .iter()
                        .any(|&(bit, a, b)| {
                            code & bit != 0 && ((u - a).hypot(v - b) - 0.5).abs() * side <= thick
                        })
            }
            Maze | Truchet => {
                let t = (code % 16) as f64 / 15.;
                let a = if code >= 16 { 1. - u } else { u };
                t > 0.
                    && if g.a == Maze {
                        (a - v).abs() <= 1. - (1. - t).sqrt()
                    } else {
                        (a.hypot(v) - 0.5)
                            .abs()
                            .min(((1. - a).hypot(1. - v) - 0.5).abs())
                            <= 0.51 * t
                    }
            }
            _ => unreachable!(),
        }
    })
}

pub(super) fn build(g: &Cells) -> (Vec<Stamp>, Vec<usize>) {
    let mut ids = vec![0; g.ink.len()];
    match g.a {
        Braille | Teletext => {
            let rows = if g.a == Braille {
                4
            } else {
                1 + g.s.glyph_grid.round() as usize
            };
            diffuse(g.cols * 2, g.rows * rows, g.s.glyph_dither, |j, e| {
                let (x, y) = (j % (g.cols * 2), j / (g.cols * 2));
                let i = y / rows * g.cols + x / 2;
                let k = y % rows * 2 + x % 2;
                let v = g.bins[i * 2 * rows + k] as f64 + e;
                ids[i] |= usize::from(v >= 0.5) << k;
                v - f64::from(v >= 0.5)
            });
            let masks = if g.a == Braille {
                braille_masks(g.mw, g.mh, g.s.glyph_weight)
            } else {
                teletext_masks(g.mw, g.mh, rows, g.s.glyph_gap)
            };
            return cached_stamps(ids, |code| {
                Stamp::raster(g, |x, y| masks[y * g.mw + x] & code as u8 != 0)
            });
        }
        GlyphCircuit => {
            let mut active = vec![false; ids.len()];
            diffuse(g.cols, g.rows, g.s.glyph_dither, |i, e| {
                let v = g.ink[i] as f64 + e;
                active[i] = v >= 0.5;
                v - f64::from(active[i])
            });
            for (i, id) in ids.iter_mut().enumerate() {
                if !active[i] {
                    continue;
                }
                let (x, y) = g.xy(i);
                *id = (1 + (g.ink[i] * 7.).round() as usize) * 16;
                for (dx, dy, bit) in [(1, 0, 1), (0, 1, 2), (-1, 0, 4), (0, -1, 8)] {
                    let (x, y) = ((x + dx) as usize, (y + dy) as usize);
                    if x < g.cols && y < g.rows && active[y * g.cols + x] {
                        *id |= bit;
                    }
                }
            }
        }
        Topographic => {
            for (i, id) in ids.iter_mut().enumerate() {
                *id = contour(g, i);
            }
        }
        Maze | Truchet => {
            let mut stamps: Vec<_> = (0..32).map(|code| tile(g, code)).collect();
            for set in stamps.chunks_mut(16) {
                set.sort_by(|a, b| a.ink.total_cmp(&b.ink));
            }
            diffuse(g.cols, g.rows, g.s.glyph_dither, |i, e| {
                let (x, y) = g.xy(i);
                let (angle, strength) = g.edge(i);
                let flip = if strength <= 0.06 || random(x, y, g.seed(), 2) < g.s.glyph_chaos / 100.
                {
                    random(x, y, g.seed(), 1) < 0.5
                } else {
                    angle > PI / 2.
                };
                let start = usize::from(flip) * 16;
                let v = g.ink[i] as f64 + e;
                ids[i] = start + nearest(&stamps[start..start + 16], v);
                v - stamps[ids[i]].ink
            });
            return (stamps, ids);
        }
        _ => unreachable!(),
    }
    cached_stamps(ids, |code| tile(g, code))
}

fn cached_stamps(mut ids: Vec<usize>, draw: impl Fn(usize) -> Stamp) -> (Vec<Stamp>, Vec<usize>) {
    let mut cache = HashMap::new();
    let mut stamps = vec![];
    for id in &mut ids {
        let code = *id;
        *id = *cache.entry(code).or_insert_with(|| {
            stamps.push(draw(code));
            stamps.len() - 1
        });
    }
    (stamps, ids)
}

fn wear(x: i32, y: i32, size: f64, seed: u32) -> f64 {
    let axis = |v: i32| {
        let t = v as f64 / size;
        let f = t.fract();
        (t as i32, f * f * (3. - 2. * f))
    };
    let ((x, u), (y, v)) = (axis(x), axis(y));
    let line = |j| random(x, j, seed, 11) * (1. - u) + random(x + 1, j, seed, 11) * u;
    line(y) * (1. - v) + line(y + 1) * v
}

pub(super) fn typewriter(g: &Cells, w: usize, h: usize) -> Vec<u8> {
    let keys = [
        "", ".", ",", "'", ":", "-", ";", "=", "+", "o", "c", "x", "*", "O", "X", "#", "@", "%",
        "M", "W", "8", "OX", "MW", "#@", "XO#", "MW@", "#@M8",
    ];
    let mut strikes: Vec<_> = keys
        .iter()
        .map(|s| {
            let letters: Vec<_> = s.chars().filter_map(|c| letter(g, c, 1., false)).collect();
            let count = (0..g.mw * g.mh)
                .filter(|&i| letters.iter().any(|l| l.bits[i] != 0))
                .count();
            (count as f64 / (g.mw * g.mh) as f64, letters)
        })
        .collect();
    strikes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = vec![0; w * h];
    let seed = g.seed();
    let jitter = g.s.glyph_jitter / 100.;
    let size = (g.ch as f64 / 9.).max(1.5);
    diffuse(g.cols, g.rows, g.s.glyph_dither, |i, e| {
        let v = (g.ink[i] as f64 * strikes.last().unwrap().0) as f32 as f64 + e;
        let j = strikes.partition_point(|s| s.0 < v).min(strikes.len() - 1);
        let j = if j > 0 && (strikes[j - 1].0 - v).abs() <= (strikes[j].0 - v).abs() {
            j - 1
        } else {
            j
        };
        let (ink, letters) = &strikes[j];
        let (x, y) = g.xy(i);
        let baseline = ((random(y, 0, seed, 6) - 0.5) * jitter * 0.14 * g.ch as f64).round() as i32;
        for (k, mask) in letters.iter().enumerate() {
            let r = |lane| random(x, y, seed, lane + k as u32);
            let left =
                x * g.cw as i32 + ((r(20) - 0.5) * jitter * 0.24 * g.cw as f64).round() as i32;
            let top = y * g.ch as i32
                + baseline
                + ((r(40) - 0.5) * jitter * 0.16 * g.ch as f64).round() as i32;
            let cutoff = 0.0075 * g.s.glyph_wear * (1.25 - 0.5 * (0.55 + 0.45 * r(60)));
            for dy in 0..g.ch {
                for dx in 0..g.cw {
                    let (a, b) = (left + dx as i32, top + dy as i32);
                    if a as usize >= w
                        || b as usize >= h
                        || mask.bits[dy * g.mh / g.ch * g.mw + dx * g.mw / g.cw] == 0
                    {
                        continue;
                    }
                    if cutoff == 0.
                        || 0.6 * wear(a, b, (g.ch as f64 * 0.8).max(3.), seed)
                            + 0.4 * wear(a, b, size, seed + 1)
                            >= cutoff
                    {
                        out[b as usize * w + a as usize] = 1;
                    }
                }
            }
        }
        v - ink
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mark_can_print_even_when_the_stamp_is_smaller_than_the_grid() {
        for w in 1..=16 {
            for h in 2..=16 {
                for weight in [0., 18., 50., 100.] {
                    let dots = braille_masks(w, h, weight);
                    assert_eq!(dots.iter().fold(0, |a, b| a | b), 0xff);
                }
                for rows in 2..=4 {
                    for gap in [0., 52., 100.] {
                        let blocks = teletext_masks(w, h, rows, gap);
                        let expected = (1_u16 << (2 * rows)) - 1;
                        assert_eq!(blocks.iter().fold(0, |a, b| a | b) as u16, expected);
                    }
                }
            }
        }
    }

    #[test]
    fn braille_only_adds_a_single_pixel_for_each_missed_dot() {
        assert_eq!(braille_masks(1, 2, 0.), [0x0f, 0xf0]);
        let thin = braille_masks(4, 8, 18.);
        let regular = braille_masks(4, 8, 50.);
        for k in 0..8 {
            let bit = 1 << k;
            assert_eq!(thin.iter().filter(|&&m| m == bit).count(), 1);
            assert_eq!(regular.iter().filter(|&&m| m == bit).count(), 4);
        }
    }

    #[test]
    fn teletext_restores_the_missing_middle_row_without_closing_the_gap() {
        // Case 9361 has space for both columns but no centres in the middle row.
        let masks = teletext_masks(9, 4, 3, 52.);
        assert_eq!(masks[..9], [1, 1, 1, 1, 0, 2, 2, 2, 2]);
        assert_eq!(masks[9..18], [0; 9]);
        assert_eq!(masks[18..27], [4, 4, 4, 4, 0, 8, 8, 8, 8]);
        assert_eq!(masks[27..], [16, 16, 16, 16, 0, 32, 32, 32, 32]);
    }
}
