use super::*;

const TILE: &[u8; 8192] = include_bytes!("../../assets/stochastic.u16le");

pub(super) fn stochastic(x: usize, y: usize) -> f64 {
    let i = 2 * (x % 64 + 64 * (y % 64));
    (u16::from_le_bytes([TILE[i], TILE[i + 1]]) as f64 + 0.5) / 4096.
}

pub(super) fn coordinates(field: &Field, x: usize, y: usize, k: usize) -> [f64; 2] {
    let (x, y) = (x as f64 * field.step, y as f64 * field.step);
    let (c, s) = field.rotation[k];
    [
        (x * c + y * s) / field.period,
        (y * c - x * s) / field.period,
    ]
}

pub(super) fn threshold(field: &Field, x: usize, y: usize, k: usize) -> f64 {
    if field.ranks.is_empty() {
        distance(field, x, y, k)
    } else {
        0.8 * field.ranked(x, y, k)
    }
}

pub(super) fn distance(field: &Field, x: usize, y: usize, k: usize) -> f64 {
    use Algorithm::*;
    if field.algo == Stochastic {
        let (x, y) = (x as f64 * field.step, y as f64 * field.step);
        let stride = (field.period / 8.).round().max(1.);
        return 0.8 * stochastic((x / stride) as usize, (y / stride) as usize);
    }
    let [u, v] = coordinates(field, x, y, k).map(|v| (v.rem_euclid(1.) - 0.5).abs());
    match field.algo {
        RoundDot => u.hypot(v),
        SquareDot => u.max(v),
        DiamondDot => u + v,
        EllipseDot => u.hypot(1.6 * v),
        ScreenLine => 2. * v,
        ScreenCrosshatch => 2. * u.min(v),
        _ => unreachable!(),
    }
}

pub(super) fn level(brightness: f64, mono: bool, gain: f64) -> f64 {
    let value = if mono {
        (((brightness * 255.).round() / 255.).powf(0.75) as f32) as f64
    } else {
        brightness
    };
    0.8 * (1. - value) * (1. + gain / 100.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_screens_preserve_flat_tones() {
        for tone in [0, 64, 128, 192, 255] {
            let src = Source::new(
                192,
                192,
                192,
                192,
                &[tone, tone, tone, 255].repeat(192 * 192),
            );
            for &algorithm in Group::Screens.members() {
                let p = Params {
                    algorithm,
                    size: 4.,
                    inks: 1,
                    background: [0; 3],
                    highlights: [255; 3],
                    ..Params::default()
                };
                let frame = RenderRequest::production(&src, &p, Output::Source)
                    .render()
                    .unwrap();
                let white = frame.px.iter().filter(|&&p| p == u32::MAX).count() as f64
                    / frame.px.len() as f64;
                assert!(
                    (white - tone as f64 / 255.).abs() < 0.005,
                    "{algorithm:?} {tone} {white}"
                );
            }
        }
    }
}
