use super::*;

pub(super) fn render(
    adj: &Adjusted,
    p: &Params,
    sys: &System,
    k: Kernel,
    soft: Option<&Plane>,
    grid: Grid,
    previous: Option<(&Cells, f64)>,
) -> Vec<u32> {
    let recall = previous
        .filter(|(c, _)| (c.w, c.h) == (grid.w, grid.h))
        .map(|(c, amount)| Recall::new(sys, &c.px, amount));
    let pass =
        |kernel, vertical| diffuse(adj, p, sys, (kernel, recall.as_ref(), vertical), soft, grid);
    let mut pixels = pass(k, p.algorithm == Algorithm::Vertical);
    if p.algorithm == Algorithm::GridDiffusion {
        let columns = pass(kernel(Algorithm::Vertical).unwrap(), true);
        for (row, col) in pixels.iter_mut().zip(columns) {
            if *row == col {
                continue;
            }
            *row = sys.lighten(*row, col, false);
        }
    }
    pixels
}

fn diffusion_channels(adj: &Adjusted, p: &Params, grid: Grid) -> Vec<Plane> {
    let average = |plane: &Plane| grid.average_colour(adj, plane);
    let mut ch: Vec<Plane> = if p.mode == Mode::Tonal {
        let mut y = average(&adj.y);
        for v in &mut y {
            *v = ink_tone(f64::from(*v), p) as f32;
        }
        vec![y]
    } else {
        adj.rgb.iter().map(average).collect()
    };
    if p.noise > 0.0 {
        let amount = p.noise * 2.0;
        for c in &mut ch {
            for (i, v) in c.iter_mut().enumerate() {
                let n = hash((i % grid.w) as i64, (i / grid.w) as i64);
                *v += ((n - 0.5) * amount) as f32;
            }
        }
    }
    if p.mode == Mode::Cmyk {
        ch.resize_with(4, || vec![0.; grid.w * grid.h]);
        let [c, m, y, k] = &mut ch[..] else {
            unreachable!("CMYK has four plates")
        };
        for (((c, m), y), k) in c.iter_mut().zip(m).zip(y).zip(k) {
            let inks = process_inks([*c, *m, *y].map(f64::from));
            [*c, *m, *y, *k] = inks.map(|v| v as f32);
        }
    }
    ch
}

fn wave(algorithm: Algorithm, x: usize, y: usize, tone: f64) -> f64 {
    match algorithm {
        Algorithm::RowWaves => (y as f64 * 0.9 + tone * 0.07).sin() * 70.0,
        Algorithm::ColumnWaves => (x as f64 * 0.42 + tone * 0.07).sin() * 105.0,
        _ => {
            let band = (tone * 0.25).sin().max(0.).sqrt();
            ((x + y) as f64 * 1.35).sin() * 110.0 * band
        }
    }
}

fn nearest(
    sys: &System,
    v: [f64; 4],
    push: f64,
    was: Option<[usize; 4]>,
    stick: f64,
    forward: bool,
) -> (u32, [f64; 4]) {
    let mut err = [0f64; 4];
    if let System::Palette { print, lut, .. } = sys {
        let match_to = &lut.colours;
        let c = [v[0], v[1], v[2]].map(|v| v.clamp(-60.0, 315.0));
        let q = c.map(|v| v + push * 0.5);
        let mut k = lut.get(q);
        if let Some([j, ..]) = was
            && j != k
            && j < match_to.len()
            && distance(q, match_to[j]) <= distance(q, match_to[k]) + stick
        {
            k = j;
        }
        for j in 0..3 {
            err[j] = c[j] - match_to[k][j];
        }
        return (print[k], err);
    }
    let nodes = sys.nodes();
    let push = push * if nodes.len() > 2 { 0.6 } else { 1.0 };
    let mut ix = [0; 4];
    for c in 0..sys.channels() {
        let t = v[c] + push;
        let mut k = nodes
            .windows(2)
            .take_while(|n| {
                let mid = (n[0] + n[1]) / 2.;
                if forward { t >= mid } else { t > mid }
            })
            .count();
        if let Some(was) = was {
            let j = was[c];
            if j != k && j < nodes.len() && (t - nodes[j]).abs() <= (t - nodes[k]).abs() + stick {
                k = j;
            }
        }
        ix[c] = k;
        err[c] = (v[c] - nodes[k]).clamp(-200.0, 200.0);
    }
    (sys.compose(&ix), err)
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

struct Recall<'a> {
    px: &'a [u32],
    colours: std::collections::HashMap<u32, usize>,
    stick: f64,
}

impl<'a> Recall<'a> {
    fn new(sys: &System, px: &'a [u32], amount: f64) -> Self {
        let mut colours = std::collections::HashMap::new();
        let gap = match sys {
            System::Tonal { nodes, .. } | System::Rgb { nodes } => {
                255.0 / (nodes.len() - 1).max(1) as f64
            }
            System::Cmyk { .. } => 255.0,
            System::Palette { lut, .. } => {
                let match_to = &lut.colours;
                let near: Vec<f64> = match_to
                    .iter()
                    .enumerate()
                    .filter_map(|(i, a)| {
                        match_to
                            .iter()
                            .enumerate()
                            .filter(|(j, _)| *j != i)
                            .map(|(_, b)| distance(*a, *b))
                            .reduce(f64::min)
                    })
                    .collect();
                if near.is_empty() {
                    0.0
                } else {
                    near.iter().sum::<f64>() / near.len() as f64
                }
            }
        };
        let list: Option<Vec<[f64; 3]>> = match sys {
            System::Tonal { colours, .. } => {
                Some(colours.iter().map(|c| to_f64(unpack(*c))).collect())
            }
            System::Palette { print, .. } => {
                Some(print.iter().map(|c| to_f64(unpack(*c))).collect())
            }
            _ => None,
        };
        if let Some(list) = list {
            for &c in px {
                if colours.contains_key(&c) {
                    continue;
                }
                let rgb = to_f64(unpack(c));
                let best = list
                    .iter()
                    .enumerate()
                    .map(|(i, l)| (i, distance(rgb, *l)))
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((i, d)) = best
                    && d <= 24.0
                {
                    colours.insert(c, i);
                }
            }
        }
        Self {
            px,
            colours,
            stick: amount.clamp(0.0, 1.0) * gap * HOLD,
        }
    }

    fn at(&self, sys: &System, i: usize) -> Option<[usize; 4]> {
        let c = *self.px.get(i)?;
        match sys {
            System::Tonal { .. } | System::Palette { .. } => {
                self.colours.get(&c).map(|&k| [k, 0, 0, 0])
            }
            System::Rgb { nodes } => {
                let rgb = to_f64(unpack(c));
                let mut ix = [0; 4];
                for k in 0..3 {
                    ix[k] = (0..nodes.len())
                        .min_by(|&a, &b| {
                            (nodes[a] - rgb[k])
                                .abs()
                                .total_cmp(&(nodes[b] - rgb[k]).abs())
                        })
                        .unwrap_or(0);
                }
                Some(ix)
            }
            System::Cmyk { .. } => (c & !0xf == 16).then(|| {
                let b = c as usize;
                [b & 1, b >> 1 & 1, b >> 2 & 1, b >> 3 & 1]
            }),
        }
    }
}

const HOLD: f64 = 0.25;

fn diffuse(
    adj: &Adjusted,
    p: &Params,
    sys: &System,
    ((kernel, div), recall, vertical): (Kernel, Option<&Recall>, bool),
    soft: Option<&Plane>,
    grid: Grid,
) -> Vec<u32> {
    let Grid { w, h, .. } = grid;
    let mut ch = diffusion_channels(adj, p, grid);
    let stride = if p.algorithm == Algorithm::SkipNeighbours {
        p.shape.skip_distance.round() as usize
    } else {
        1
    };
    let extension = p.shape.mod_weight;
    let stick = recall.map_or(0.0, |r| r.stick);
    let wobble = temporal::Wobble::new(p, w, h);
    let lighter = if p.mode == Mode::Cmyk { -128. } else { 128. };
    let alpha = adj.alpha.as_ref().map(|a| grid.average(adj, a));
    let visible = |i: usize| alpha.as_ref().is_none_or(|a| a[i] > 0.);
    let strength = if p.mode == Mode::Tonal {
        1.0
    } else {
        (p.spread / 100.0 * 1.25).min(1.0)
    } / div;
    let mut px = vec![0u32; w * h];
    for y in 0..h {
        let reverse = p.serpentine && !p.algorithm.fixed_scan() && y % 2 == 1;
        for q in 0..w {
            let x = if reverse { w - 1 - q } else { q };
            let i = y * w + x;
            if !visible(i) {
                continue;
            }
            let push = soft.map_or(0.0, |s| {
                let (fx, fy) = grid.centre(x, y);
                wave(p.algorithm, x, y, adj.sample(s, fx, fy))
            });
            let mut v = [0.; 4];
            let shift = wobble.as_ref().map_or(0.0, |m| m.at(x, y) * lighter);
            for (v, plane) in v.iter_mut().zip(&ch) {
                *v = f64::from(plane[i]) + shift;
            }
            let was = recall.and_then(|r| r.at(sys, i));
            let (colour, err) = nearest(sys, v, push, was, stick, p.algorithm.fixed_scan());
            px[i] = colour;
            if extension > 0. {
                let (pos, step) = if vertical { (y, w) } else { (x, 1) };
                let extra = extension.fract() > fract(pos as f64 * 0.6180339887498949);
                let reach = (extension as usize + usize::from(extra)).min(pos);
                for distance in 1..=reach {
                    let j = i - distance * step;
                    if visible(j) {
                        px[j] = sys.lighten(px[j], colour, true);
                    }
                }
            }
            for &(dx, dy, weight) in kernel {
                let (dx, dy) = (dx * stride as isize, dy * stride);
                let nx = x.checked_add_signed(if reverse { -dx } else { dx });
                let Some(nx) = nx.filter(|&nx| nx < w && y + dy < h) else {
                    continue;
                };
                let j = (y + dy) * w + nx;
                if !visible(j) {
                    continue;
                }
                for (plane, e) in ch.iter_mut().zip(err) {
                    plane[j] = (f64::from(plane[j]) + e * weight * strength) as f32;
                }
            }
        }
    }
    px
}
