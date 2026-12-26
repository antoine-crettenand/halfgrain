use super::*;
use std::{collections::HashMap, sync::LazyLock};

static FONTS: LazyLock<Vec<HashMap<char, Vec<u8>>>> = LazyLock::new(|| {
    include_str!("../../../assets/unscii.hex")
        .lines()
        .map(|line| {
            line.split(',')
                .map(|entry| {
                    let (code, rows) = entry.split_once(':').unwrap();
                    let ch = char::from_u32(u32::from_str_radix(code, 16).unwrap()).unwrap();
                    let bytes = (0..rows.len())
                        .step_by(2)
                        .map(|i| u8::from_str_radix(&rows[i..i + 2], 16).unwrap())
                        .collect();
                    (ch, bytes)
                })
                .collect()
        })
        .collect()
});

pub(super) struct Stamp {
    pub(super) bits: Vec<u8>,
    pub(super) ink: f64,
    pub(super) coarse: [f32; 16],
    pub(super) bins: [f32; 64],
}
impl Stamp {
    pub(super) fn new(g: &Cells, mut draw: impl FnMut(f64, f64) -> bool) -> Self {
        Self::raster(g, |x, y| {
            draw(
                (x as f64 + 0.5) / g.mw as f64,
                (y as f64 + 0.5) / g.mh as f64,
            )
        })
    }

    pub(super) fn raster(g: &Cells, mut draw: impl FnMut(usize, usize) -> bool) -> Self {
        let mut bits = Vec::with_capacity(g.mw * g.mh);
        let mut bins = [0f32; 64];
        let mut counts = [0f32; 64];
        let mut sum = 0;
        for y in 0..g.mh {
            for x in 0..g.mw {
                let bit = u8::from(draw(x, y));
                bits.push(bit);
                sum += bit as usize;
                let i = y * g.mh.min(8) / g.mh * g.mw.min(8) + x * g.mw.min(8) / g.mw;
                counts[i] += 1.;
                bins[i] += bit as f32;
            }
        }
        for (v, n) in bins.iter_mut().zip(counts) {
            *v /= n.max(1.);
        }
        Self {
            ink: sum as f64 / bits.len() as f64,
            bits,
            coarse: pool(&bins[..g.mw.min(8) * g.mh.min(8)], g.mw.min(8)).0,
            bins,
        }
    }
}

fn bitmap(g: &Cells, rows: &[u8], width: usize, weight: f64, scale: f64, mirror: bool) -> Stamp {
    let (w, h) = (width as f64, rows.len() as f64);
    let extent = (1. + scale) / 2. - (1. - scale) / 2.;
    let rx = weight.max(0.5 * w / (g.mw as f64 * extent));
    let ry = weight.max(0.5 * h / (g.mh as f64 * extent));
    Stamp::new(g, |x, y| {
        let axis = |t: f64, dim: usize, source: f64| {
            let start = (1. - scale) / 2.;
            let end = (1. + scale) / 2.;
            (t * dim as f64 - start * dim as f64) / ((end - start) * dim as f64) * source
        };
        let x = axis(x, g.mw, w);
        let x = if mirror { w - x } else { x };
        let y = axis(y, g.mh, h);
        if x < -1. || y < -1. || x > w + 1. || y > h + 1. {
            return false;
        }
        ((y - ry) as usize..=((y + ry) as usize).min(rows.len() - 1)).any(|j| {
            (y - j as f64 - 0.5).abs() <= ry
                && ((x - rx) as usize..=((x + rx) as usize).min(width - 1)).any(|i| {
                    (x - i as f64 - 0.5).abs() <= rx && rows[j] & (1 << (width - 1 - i)) != 0
                })
        })
    })
}
pub(super) fn letter(g: &Cells, ch: char, scale: f64, bold: bool) -> Option<Stamp> {
    let face = g.s.glyph_font.round() as usize - 1;
    let rows = FONTS[face].get(&ch).or_else(|| FONTS[0].get(&ch))?;
    let weight = (g.s.glyph_weight / 100. + if bold { 0.3 } else { 0. }).min(1.);
    Some(bitmap(g, rows, 8, weight, scale, g.a == MatrixRain))
}

pub(super) fn ramp(g: &Cells, p: &Params) -> Vec<Stamp> {
    const CLASSIC: &str = " .:-=+*#%@";
    let set = match g.a {
        DenseAscii => {
            " .'\x60^\",:;Il!i><~+_-?][}{1)(|\\/tfjrxnuvczXYUJCLQ0OZmwqpdbkhao*#MW&8%B@$".into()
        }
        Digits => " 0123456789".into(),
        Binary => " 01".into(),
        Cards => " ·♢♡♤♧♦♥♣♠".into(),
        Geometric => " ·▫◦○◌◇□◍◎◈▣◉●■".into(),
        Shades => " ░▒▓█".into(),
        Katakana => std::iter::once(' ').chain('ｦ'..='ﾝ').collect(),
        MatrixRain => ('ｦ'..='ﾝ').chain('0'..='9').collect(),
        Structure => (' '..='~').collect(),
        Petscii => std::iter::once(' ')
            .chain('▀'..='▟')
            .chain("─│┌┐└┘├┤┬┴┼━┃╭╮╯╰╱╲╳◢◣◤◥●○■□▪".chars())
            .chain((129792..=129931).filter_map(char::from_u32))
            .collect(),
        CustomAscii => {
            if g.s.glyph_typed < 0.5 && !p.glyph_chars.contains(' ') {
                format!(" {}", p.glyph_chars)
            } else {
                p.glyph_chars.clone()
            }
        }
        _ => String::from(CLASSIC),
    };
    let mut seen = std::collections::HashSet::new();
    let mut stamps: Vec<_> = match g.a {
        AsciiBlocks | AsciiStrokes => {
            let rows: &[[u8; 5]] = if g.a == AsciiBlocks {
                &[
                    [0; 5],
                    [0, 4, 0, 4, 0],
                    [20, 0, 5, 0, 20],
                    [21, 10, 21, 10, 21],
                    [27, 14, 27, 14, 27],
                    [31, 27, 31, 27, 31],
                    [31; 5],
                ]
            } else {
                &[
                    [0; 5],
                    [0, 0, 31, 0, 0],
                    [1, 2, 4, 8, 16],
                    [16, 8, 4, 2, 1],
                    [17, 10, 4, 10, 17],
                    [4, 4, 31, 4, 4],
                    [31, 17, 17, 17, 31],
                    [31; 5],
                ]
            };
            rows.iter()
                .map(|r| bitmap(g, r, 5, g.s.glyph_weight / 100., 1., false))
                .collect()
        }
        _ => set
            .chars()
            .filter(|&ch| seen.insert(ch))
            .filter_map(|ch| letter(g, ch, 1., false))
            .collect(),
    };
    if matches!(g.a, Structure | Petscii) {
        let mut unique = std::collections::HashSet::new();
        stamps.retain(|m| unique.insert(m.bits.clone()));
    }
    if stamps.len() < 2 {
        stamps = CLASSIC
            .chars()
            .filter_map(|ch| letter(g, ch, 1., false))
            .collect();
    }
    if g.a == Petscii {
        stamps = stamps
            .into_iter()
            .flat_map(|m| {
                let inverse = Stamp {
                    bits: m.bits.iter().map(|b| 1 - b).collect(),
                    ink: 1. - m.ink,
                    coarse: m.coarse.map(|b| 1. - b),
                    bins: m.bins.map(|b| 1. - b),
                };
                [m, inverse]
            })
            .collect();
    }
    if g.a == MatrixRain {
        stamps.extend(set.chars().filter_map(|ch| letter(g, ch, 1., true)));
    } else if g.s.glyph_typed >= 0.5 {
        let lo = stamps.iter().map(|m| m.ink).fold(1., f64::min);
        let hi = stamps.iter().map(|m| m.ink).fold(0., f64::max);
        let step = (hi - lo) / (stamps.len() - 1) as f64;
        for (i, m) in stamps.iter_mut().enumerate() {
            m.ink = lo + i as f64 * step;
        }
    } else {
        stamps.sort_by(|a, b| a.ink.total_cmp(&b.ink));
    }
    stamps
}
