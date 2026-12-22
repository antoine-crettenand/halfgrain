use super::*;

pub(super) struct Tones<'a> {
    planes: [&'a [f32]; 4],
    cells: Option<([Plane; 4], Option<Plane>)>,
    pub(super) grid: Grid,
}

impl<'a> Tones<'a> {
    fn new(adj: &'a Adjusted, p: &Params, grid: Grid) -> Self {
        let planes: [&[f32]; 4] = if p.mode == Mode::Tonal {
            [&[], &[], &[], &adj.y]
        } else {
            [&adj.rgb[0], &adj.rgb[1], &adj.rgb[2], &adj.y]
        };
        let cells = (!p.algorithm.is_fine()).then(|| {
            let average = |plane: &[f32]| {
                if plane.is_empty() {
                    vec![]
                } else {
                    grid.average_colour(adj, plane)
                }
            };
            let alpha = adj.alpha.as_ref().map(|a| grid.average(adj, a));
            (planes.map(average), alpha)
        });
        Self {
            planes,
            cells,
            grid,
        }
    }

    pub(super) fn opacity(&self, adj: &Adjusted, x: usize, y: usize) -> f64 {
        adj.alpha.as_ref().map_or(1., |a| {
            let (fx, fy) = self.grid.centre(x, y);
            sample(a, adj.w, adj.h, fx, fy, None)
        })
    }

    pub(super) fn at(
        &self,
        field: &Field,
        x: usize,
        y: usize,
        mosaic: Option<&Mosaic>,
    ) -> Option<[f64; 4]> {
        if let Some((cells, alpha)) = &self.cells {
            let i = y * self.grid.w + x;
            let visible = alpha.as_ref().is_none_or(|a| a[i] > 0.);
            return visible.then(|| {
                cells
                    .each_ref()
                    .map(|c| c.get(i).map_or(0., |v| f64::from(*v)))
            });
        }
        let adj = field.adj;
        if self.opacity(adj, x, y) <= 0. {
            return None;
        }
        if let Some(tiles) = mosaic {
            return Some([0., 0., 0., tiles.means[tiles.index(x, y)]]);
        }
        let point = reading_point(field, x, y, self.grid.centre(x, y));
        Some(self.sample(adj, point))
    }

    pub(super) fn sample(&self, adj: &Adjusted, (fx, fy): (f64, f64)) -> [f64; 4] {
        self.planes.map(|plane| {
            if plane.is_empty() {
                0.
            } else {
                adj.sample(plane, fx, fy)
            }
        })
    }
}

pub(super) struct Mosaic {
    means: Vec<f64>,
    columns: usize,
    pitch: f64,
    brick: bool,
}

impl Mosaic {
    fn index(&self, x: usize, y: usize) -> usize {
        let row = (y as f64 / self.pitch) as usize;
        let offset = if self.brick && row % 2 == 1 { 0.5 } else { 0. };
        row * self.columns + (x as f64 / self.pitch + offset) as usize
    }

    fn mark(&self, x: usize, y: usize, algorithm: Algorithm, tone: f64) -> bool {
        let row = y as f64 / self.pitch;
        let shift = if self.brick && row as usize % 2 == 1 {
            0.5
        } else {
            0.
        };
        let dx = (fract(x as f64 / self.pitch + shift) - 0.5).abs();
        let dy = (fract(row) - 0.5).abs();
        let distance = match algorithm {
            Algorithm::MosaicDiamond => dx + dy,
            Algorithm::MosaicSquare => dx.max(dy),
            _ => dx.hypot(dy),
        };
        let light = tone >= 0.5;
        let radius = if light {
            let eased = 1. - 2. * (1. - tone).powi(2);
            0.85 * (1. - eased.min(0.9) / 0.9)
        } else {
            0.85 * (1. - 0.5 / 0.9) * 4. * tone * tone
        };
        light ^ (distance <= radius)
    }

    fn new(field: &Field, tones: &Tones) -> Self {
        let grid = tones.grid;
        let pitch = (field.period / field.step).round().max(1.);
        let columns = (grid.w as f64 / pitch).ceil() as usize + 1;
        let rows = (grid.h as f64 / pitch).ceil() as usize;
        let mut tiles = Self {
            means: vec![0.; columns * rows],
            columns,
            pitch,
            brick: field.algo == Algorithm::MosaicBrick,
        };
        let mut weights = vec![0f64; columns * rows];
        let adj = field.adj;
        for y in 0..grid.h {
            for x in 0..grid.w {
                let weight = tones.opacity(adj, x, y);
                if weight <= 0. {
                    continue;
                }
                let (fx, fy) = grid.centre(x, y);
                let i = tiles.index(x, y);
                weights[i] += weight;
                tiles.means[i] += adj.sample(&adj.y, fx, fy) * weight;
            }
        }
        for (mean, weight) in tiles.means.iter_mut().zip(weights) {
            if weight > 0. {
                *mean /= weight;
            }
        }
        tiles
    }
}

fn reading_point(field: &Field, x: usize, y: usize, (fx, fy): (f64, f64)) -> (f64, f64) {
    let (x, y) = (x as f64 * field.step, y as f64 * field.step);
    let (sx, sy) = (
        field.adj.w as f64 / field.span.0,
        field.adj.h as f64 / field.span.1,
    );
    match field.algo {
        Algorithm::Text => {
            let dot = field.period / 3.0;
            (
                ((x / dot / 6.0).floor() * 6.0 + 3.0) * dot * sx,
                ((y / dot / 8.0).floor() * 8.0 + 4.0) * dot * sy,
            )
        }
        Algorithm::Xerox if field.shape.erosion > 0. => {
            let (dx, dy) = patterns::erosion(x, y, field.size, field.shape);
            (fx + dx * sx, fy + dy * sy)
        }
        _ => (fx, fy),
    }
}

fn response(p: &Params, dark_ink: bool) -> (f64, f64) {
    let scale = if p.mode == Mode::Tonal {
        1.0
    } else {
        (p.spread / 100.0 * 1.25).clamp(0.0, 1.0)
    };
    if !p.algorithm.is_fine() {
        return (0., scale);
    }
    let gain = p.bleed / 100.0 * 0.3 * if dark_ink { -1. } else { 1. };
    if p.algorithm.group() == Group::Screens {
        return (0., scale);
    }
    if p.algorithm != Algorithm::Xerox {
        return (gain, scale);
    }
    let toner = p.shape.toner / 100. * 0.35;
    let darker = dark_ink || matches!(p.mode, Mode::Rgb | Mode::Indexed);
    (
        gain + if darker { -toner } else { toner },
        scale * (1. - p.shape.contrast / 100. * 0.9),
    )
}

pub(super) fn grain(field: &Field, x: usize, y: usize) -> f64 {
    if !field.algo.is_fine() {
        return hash(x as i64, y as i64);
    }
    let size = field.step.max(field.size * 0.7);
    let cell = |v: usize| (v as f64 * field.step / size) as i64;
    hash(cell(x), cell(y))
}

fn quantise(nodes: &[f64], v: f64, inked: impl Fn(f64) -> bool) -> usize {
    let n = nodes[1..nodes.len() - 1]
        .iter()
        .take_while(|n| v >= **n)
        .count();
    let share = ((v - nodes[n]) / (nodes[n + 1] - nodes[n])).clamp(0.0, 1.0);
    n + usize::from(inked(share))
}

pub(super) fn binary_mark(sys: &System, white: bool) -> u32 {
    match sys {
        System::Palette { lut, print, .. } => print[lut.get([if white { 255. } else { 0. }; 3])],
        System::Cmyk { .. } => {
            if white {
                16
            } else {
                24
            }
        }
        _ => sys.compose(&[if white { sys.nodes().len() - 1 } else { 0 }; 4]),
    }
}

fn line_warp(p: &Params, sys: &System, field: &Field, tones: &Tones) -> Vec<u32> {
    let Grid { w, h, .. } = tones.grid;
    let pitch = (field.period / field.step).round().max(1.) as usize;
    let mut out = vec![binary_mark(sys, false); w * h];
    let wobble = temporal::Wobble::new(p, w, h);
    for y in (0..h).step_by(pitch) {
        for x in 0..w {
            let Some(v) = tones.at(field, x, y, None) else {
                continue;
            };
            let noise = (grain(field, x, y) - 0.5) * p.noise.max(0.) * 2.;
            let shift = wobble.as_ref().map_or(0., |m| m.at(x, y) * 128.);
            let tone = ((v[3] + noise + shift) / 255.).clamp(0., 1.);
            let offset = ((tone - 0.5) * field.depth * pitch as f64 * 1.8 + 0.5).floor();
            let row = (y as f64 + offset).clamp(0., (h - 1) as f64) as usize;
            let rgb = [v[0], v[1], v[2]];
            out[row * w + x] = match sys {
                System::Tonal { .. } => binary_mark(sys, true),
                System::Rgb { .. } => pack(rgb),
                System::Palette { lut, print, .. } => print[lut.get(rgb)],
                System::Cmyk { .. } => {
                    sys.compose(&process_inks(rgb).map(|v| usize::from(v >= 127.5)))
                }
            };
        }
    }
    out
}

fn screen_mark(p: &Params, field: &Field, x: usize, y: usize, k: usize, share: f64) -> bool {
    let plate = p.mode == Mode::Cmyk;
    let brightness = if plate { 1. - share } else { share };
    let t = screens::threshold(field, x, y, k);
    let mark = t < screens::level(
        brightness,
        p.mode != Mode::Rgb && p.shape.calibrate < 0.5,
        p.shape.screen_gain,
    );
    mark == plate
}

#[derive(Clone, Copy)]
enum MarkRule {
    Screen,
    Ordered,
    XeroxGrain,
    Text { dark_ink: bool },
    DarkHalftone,
    Standard,
}

impl MarkRule {
    fn select(algorithm: Algorithm, dark_ink: bool) -> Self {
        match algorithm {
            Algorithm::Text => Self::Text { dark_ink },
            Algorithm::XeroxGrain => Self::XeroxGrain,
            _ => match algorithm.group() {
                Group::Screens => Self::Screen,
                Group::Ordered => Self::Ordered,
                Group::Halftone | Group::Engraving | Group::Experimental if dark_ink => {
                    Self::DarkHalftone
                }
                _ => Self::Standard,
            },
        }
    }
}

struct Threshold<'a> {
    params: &'a Params,
    field: &'a Field<'a>,
    rule: MarkRule,
    gain: f64,
    scale: f64,
}

fn below_one(t: f64) -> f64 {
    t.clamp(0., 1. - f64::EPSILON)
}

impl Threshold<'_> {
    #[inline]
    fn inked(&self, x: usize, y: usize, k: usize, share: f64) -> bool {
        let p = self.params;
        let field = self.field;
        let cutoff = p.shape.threshold / 100.;
        match self.rule {
            MarkRule::Screen => screen_mark(p, field, x, y, k, share),
            MarkRule::Ordered => {
                let t = field.at(x, y, share, k);
                t.is_finite() && share >= cutoff + (t - 0.5) * self.scale
            }
            MarkRule::XeroxGrain => share.powf(0.6) >= cutoff,
            MarkRule::Text { dark_ink: true } => field.at(x, y, 1. - share, k) > 0.,
            MarkRule::Text { dark_ink: false } => share > field.at(x, y, share, k),
            MarkRule::DarkHalftone | MarkRule::Standard => {
                let t = 0.5 + (field.at(x, y, share, k) - 0.5) * self.scale;
                if matches!(self.rule, MarkRule::DarkHalftone) {
                    1. - share <= below_one(t + self.gain)
                } else {
                    share > below_one(t - self.gain)
                }
            }
        }
    }

    #[inline]
    fn indexed(&self, x: usize, y: usize, tone: f64) -> f64 {
        let shape = &self.params.shape;
        let t = match self.rule {
            MarkRule::Screen => {
                let cutoff = screens::threshold(self.field, x, y, 0);
                let gain = 0.8 * (1. + shape.screen_gain / 100.);
                if gain > 0. { 1. - cutoff / gain } else { 0. }
            }
            MarkRule::XeroxGrain => (shape.threshold / 100.).powf(1. / 0.6),
            _ => self.field.at(x, y, tone, 0) + (shape.threshold - 50.) / 100.,
        };
        below_one(t - self.gain)
    }

    #[inline]
    fn colour(&self, sys: &System, x: usize, y: usize, v: [f64; 4]) -> u32 {
        let channels = match sys {
            System::Palette { print, lut, .. } => {
                let pair = lut.pair([v[0], v[1], v[2]], self.scale);
                return print[pair.at(self.indexed(x, y, (v[3] / 255.).clamp(0., 1.)))];
            }
            System::Tonal { .. } => [ink_tone(v[3], self.params), 0., 0., 0.],
            System::Cmyk { .. } => process_inks([v[0], v[1], v[2]]),
            System::Rgb { .. } => v,
        };
        let mut ix = [0; 4];
        for k in 0..sys.channels() {
            ix[k] = quantise(sys.nodes(), channels[k], |share| self.inked(x, y, k, share));
        }
        sys.compose(&ix)
    }
}

pub(super) fn render(p: &Params, sys: &System, field: &Field, grid: Grid) -> Vec<u32> {
    let tones = Tones::new(field.adj, p, grid);
    let dark_ink = p.mode == Mode::Tonal && pack_lum(pack(to_f64(p.background))) > 127.;
    match p.algorithm {
        Algorithm::BeamModulation => return beam::render(p, sys, field, &tones),
        Algorithm::LineWarp => return line_warp(p, sys, field, &tones),
        a if a.group() == Group::Glyph => return glyph::render(p, sys, field, &tones, dark_ink),
        _ => {}
    }
    let (gain, scale) = response(p, dark_ink);
    let threshold = Threshold {
        params: p,
        field,
        rule: MarkRule::select(p.algorithm, dark_ink),
        gain,
        scale,
    };
    rasterise(&threshold, sys, &tones)
}

fn rasterise(threshold: &Threshold, sys: &System, tones: &Tones) -> Vec<u32> {
    let p = threshold.params;
    let field = threshold.field;
    let grid = tones.grid;
    let noise = p.noise.max(0.) * 2.;
    let wobble = temporal::Wobble::new(p, grid.w, grid.h);
    let modulate = |mut v: [f64; 4], x: usize, y: usize| {
        if noise > 0.0 {
            let d = (grain(field, x, y) - 0.5) * noise;
            v = v.map(|v| v + d);
        }
        if let Some(wobble) = &wobble {
            let d = wobble.at(x, y) * 128.;
            v = v.map(|v| v + d);
        }
        v
    };
    if p.cell_sampling
        && p.algorithm.supports_cell_sampling()
        && let System::Palette { print, lut, .. } = sys
    {
        return indexed_cells(
            field,
            tones,
            |x, y| {
                let v = modulate(tones.sample(field.adj, grid.centre(x, y)), x, y);
                [v[0], v[1], v[2]]
            },
            |rgb| lut.pair(rgb, threshold.scale),
            |pair, x, y| print[pair.at(threshold.indexed(x, y, 0.))],
        );
    }

    let mosaic = (p.algorithm.group() == Group::Mosaic).then(|| Mosaic::new(field, tones));
    let mut px = vec![0u32; grid.w * grid.h];
    px.par_chunks_mut(grid.w).enumerate().for_each(|(y, row)| {
        for (x, out) in row.iter_mut().enumerate() {
            let Some(sample) = tones.at(field, x, y, mosaic.as_ref()) else {
                continue;
            };
            let v = modulate(sample, x, y);
            *out = if let Some(tiles) = &mosaic {
                let tone = (v[3] / 255. + threshold.gain).clamp(0., 1.);
                binary_mark(sys, tiles.mark(x, y, p.algorithm, tone))
            } else {
                threshold.colour(sys, x, y, v)
            };
        }
    });
    px
}

fn indexed_cells(
    field: &Field,
    tones: &Tones,
    sample: impl Fn(usize, usize) -> [f64; 3] + Sync,
    pair: impl Fn([f64; 3]) -> palette::InkPair + Sync,
    ink: impl Fn(&palette::InkPair, usize, usize) -> u32 + Sync,
) -> Vec<u32> {
    let Grid { w, h, .. } = tones.grid;
    let (sx, sy) = field.scale;
    // A staggered spot can win in either neighbouring row. Sway adds at
    // most pi/4 times the horizontal span to the unrotated height.
    let rows = if field.shape.hex >= 0.5 || field.shape.row_shift != 0. {
        3.
    } else {
        1.
    };
    let sway = field.shape.sway / 100. * std::f64::consts::FRAC_PI_4;
    let overlap = (((1. + sway) / sx + rows / sy) * field.period / field.step).ceil() as usize;
    let height = (262144usize.div_ceil(w)).max(overlap * 2).min(h);
    let mut out = vec![0; w * h];
    out.par_chunks_mut(height * w)
        .enumerate()
        .for_each(|(band, buf)| {
            let start = band * height;
            let end = start + buf.len() / w;
            let mut ids = std::collections::HashMap::new();
            let mut sums = Vec::<[f64; 4]>::new();
            for y in start.saturating_sub(overlap)..(end + overlap).min(h) {
                for x in 0..w {
                    let alpha = tones.opacity(field.adj, x, y);
                    if alpha <= 0. {
                        continue;
                    }
                    let id = *ids.entry(field.screen_cell(x, y)).or_insert_with(|| {
                        sums.push([0.; 4]);
                        sums.len() - 1
                    });
                    let rgb = sample(x, y);
                    let sum = &mut sums[id];
                    for i in 0..3 {
                        sum[i] += rgb[i] * alpha;
                    }
                    sum[3] += alpha;
                    if (start..end).contains(&y) {
                        buf[(y - start) * w + x] = id as u32 + 1;
                    }
                }
            }
            drop(ids);
            let inks: Vec<_> = sums
                .into_iter()
                .map(|[r, g, b, a]| pair([r / a, g / a, b / a]))
                .collect();
            for (i, v) in buf.iter_mut().enumerate() {
                if *v != 0 {
                    *v = ink(&inks[*v as usize - 1], i % w, start + i / w);
                }
            }
        });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    #[test]
    fn ordered_spread_preserves_bayer_rank_order() {
        let src = Source::new(4, 4, 4, 4, &[96, 96, 96, 255].repeat(16));
        let render = |spread| {
            let p = Params {
                algorithm: Algorithm::Bayer4,
                mode: Mode::Rgb,
                pixel: 1.,
                spread,
                ..Default::default()
            };
            let frame = RenderRequest::production(&src, &p, Output::Source)
                .render()
                .unwrap();
            frame
                .px
                .iter()
                .enumerate()
                .filter_map(|(i, &px)| (px == 0xffffffff).then_some(i))
                .collect::<Vec<_>>()
        };
        assert_eq!(render(40.), [0, 2, 8, 10]);
        assert_eq!(render(80.), [0, 2, 5, 8, 10, 15]);
    }

    #[test]
    fn ordered_rgb_includes_the_cutoff_at_zero_spread() {
        let src = Source::new(2, 1, 2, 1, &[0, 0, 0, 255, 255, 0, 255, 255]);
        let mut p = Params {
            algorithm: Algorithm::Bayer4,
            mode: Mode::Rgb,
            spread: 0.,
            pixel: 1.,
            ..Default::default()
        };
        let render = |p: &Params| {
            RenderRequest::production(&src, p, Output::Source)
                .render()
                .unwrap()
                .px
        };
        p.shape.threshold = 0.;
        assert_eq!(render(&p), [0xffffffff, 0xffffffff]);
        p.shape.threshold = 100.;
        assert_eq!(render(&p), [0xff000000, 0xffff00ff]);
    }

    #[test]
    fn quantisation_uses_the_local_interval_even_at_exact_nodes() {
        let nodes = [0., 16., 80., 255.];
        for (value, expected_share, index) in [
            (-1., 0., 0),
            (8., 0.5, 1),
            (16., 0., 1),
            (32., 0.25, 1),
            (48., 0.5, 2),
            (80., 0., 2),
            (255., 1., 3),
            (300., 1., 3),
        ] {
            let result = quantise(&nodes, value, |share| {
                assert_eq!(share, expected_share);
                share >= 0.5
            });
            assert_eq!(result, index);
        }
    }

    fn indexed(algorithm: Algorithm) -> Params {
        Params {
            algorithm,
            mode: Mode::Indexed,
            size: 5.,
            cell_sampling: true,
            palette: Some(
                [
                    [112, 66, 37],
                    [191, 155, 155],
                    [255, 73, 61],
                    [206, 162, 60],
                    [255, 232, 151],
                    [27, 71, 83],
                ]
                .map(Swatch::new)
                .to_vec(),
            ),
            ..Default::default()
        }
    }

    #[test]
    fn one_palette_pair_per_cell_across_rotated_hex_rows_and_render_bands() {
        let (w, h) = (512, 535);
        let mut p = indexed(Algorithm::Circle);
        p.shape.hex = 1.;
        let palette = p.palette.as_ref().unwrap();
        let data: Vec<_> = (0..w * h)
            .flat_map(|i| {
                let [r, g, b] = palette[(i % w / 4 + i / w / 3) % palette.len()].source;
                [r, g, b, 255]
            })
            .collect();
        let source = Arc::new(Source::new(w, h, w, h, &data));
        let render = |p: &Params| {
            RenderRequest::production(&source, p, Output::Source)
                .render()
                .unwrap()
                .px
        };
        let cells = render(&p);
        let preview = RenderRequest::preview(&source, &p, Quality::Full, w.max(h))
            .render()
            .unwrap();
        assert_eq!(cells, preview.px);
        p.cell_sampling = false;
        let pixels = render(&p);
        let mut colours = HashMap::<_, (HashSet<u32>, HashSet<u32>)>::new();
        let pitch = 12.;
        let spacing = 0.75f64.sqrt();
        for i in 0..w * h {
            let (x, y) = ((i % w) as f64 + 0.75, (i / w) as f64 + 0.75);
            let u = (x + y) * std::f64::consts::FRAC_1_SQRT_2 / pitch;
            let v = (y - x) * std::f64::consts::FRAC_1_SQRT_2 / pitch;
            let row = (v / spacing).floor() as i32;
            let mut best = (f64::INFINITY, (0, 0));
            for j in row - 1..=row + 1 {
                let a = u + f64::from(j.rem_euclid(2)) * 0.5;
                let distance = (a.fract() - 0.5).hypot(v - (j as f64 + 0.5) * spacing);
                if distance < best.0 {
                    best = (distance, (a.floor() as i32, j));
                }
            }
            let (sampled, original) = colours.entry(best.1).or_default();
            sampled.insert(cells[i]);
            original.insert(pixels[i]);
        }
        assert!(colours.values().any(|(_, b)| b.len() > 2));
        assert!(colours.values().any(|(a, _)| a.len() == 2));
        assert!(colours.values().all(|(a, _)| a.len() <= 2));
    }

    #[test]
    fn cell_mean_weights_alpha_and_preserves_uncovered_pixels() {
        let mut p = indexed(Algorithm::RoundDot);
        p.spread = 0.;
        p.palette = Some(
            [[0; 3], [51; 3], [128; 3], [255; 3]]
                .map(Swatch::new)
                .to_vec(),
        );
        let src = Source::new(3, 1, 3, 1, &[0, 0, 0, 255, 255, 255, 255, 64, 255, 0, 0, 0]);
        for a in [Algorithm::RoundDot, Algorithm::Square] {
            p.algorithm = a;
            let f = RenderRequest::production(&src, &p, Output::Source)
                .render()
                .unwrap();
            assert_eq!(unpack(f.px[0]), [51; 3]);
            assert_eq!(unpack(f.px[1]), [51; 3]);
            assert_eq!(f.px[1] >> 24, 64);
            assert_eq!(f.px[2], 0);
        }
    }

    #[test]
    fn uniform_colour_retains_the_same_screen_in_both_modes() {
        let src = Source::new(57, 41, 57, 41, &[141, 94, 77, 255].repeat(57 * 41));
        for &a in Algorithm::ALL.iter().filter(|a| a.supports_cell_sampling()) {
            let mut p = indexed(a);
            p.angle = 29.;
            let render = |p: &Params| {
                RenderRequest::production(&src, p, Output::Source)
                    .render()
                    .unwrap()
                    .px
            };
            let cells = render(&p);
            p.cell_sampling = false;
            assert_eq!(cells, render(&p), "{a:?}");
        }
    }
}
