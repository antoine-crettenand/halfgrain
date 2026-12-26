use super::filters::{encoded, linear};
use super::{Plane, resample_with};
use crate::params::Rgb;
use rayon::prelude::*;
use std::borrow::Cow;
use std::ops::Range;

pub(crate) const BASE_SIDE: usize = 1600;

/// One channel of a source image. Eight-bit input stays packed while the
/// document is open. Rendering reads the same float values either way.
pub(crate) enum Samples {
    Bytes { data: Vec<u8>, divisor: f32 },
    Floats(Plane),
}

impl Samples {
    fn from_pixels<const N: usize>(pixels: &[[u8; N]], channel: usize, divisor: f32) -> Self {
        let data = pixels
            .par_iter()
            .with_min_len(65536)
            .map(|p| p[channel])
            .collect();
        Self::Bytes { data, divisor }
    }

    #[inline]
    pub(crate) fn get(&self, i: usize) -> f32 {
        match self {
            Self::Bytes { data, divisor } => f32::from(data[i]) / divisor,
            Self::Floats(data) => data[i],
        }
    }

    pub(super) fn floats(&self, range: Range<usize>) -> Cow<'_, [f32]> {
        match self {
            Self::Bytes { data, divisor } => Cow::Owned(
                data[range]
                    .par_iter()
                    .with_min_len(65536)
                    .map(|&v| f32::from(v) / divisor)
                    .collect(),
            ),
            Self::Floats(data) => Cow::Borrowed(&data[range]),
        }
    }

    pub(crate) fn to_plane(&self) -> Plane {
        match self {
            Self::Bytes { data, .. } => self.floats(0..data.len()).into_owned(),
            Self::Floats(data) => data.clone(),
        }
    }

    /// Linear light for a colour channel. Bytes need only 256 conversions.
    pub(super) fn linear(&self, range: Range<usize>) -> Plane {
        match self {
            Self::Bytes { data, .. } => {
                let table = self.linear_table();
                data[range].iter().map(|&v| table[v as usize]).collect()
            }
            Self::Floats(data) => data[range].iter().copied().map(linear).collect(),
        }
    }

    fn linear_table(&self) -> [f32; 256] {
        let divisor = match self {
            Self::Bytes { divisor, .. } => *divisor,
            Self::Floats(_) => 1.,
        };
        std::array::from_fn(|v| linear(v as f32 / divisor))
    }
}

pub struct Source {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) w: usize,
    pub(crate) h: usize,
    /// Values from 0 to 255.
    pub(crate) rgb: [Samples; 3],
    /// Values from 0 to 1.
    pub(crate) alpha: Option<Samples>,
}

impl Source {
    pub fn new(width: usize, height: usize, w: usize, h: usize, rgba: &[u8]) -> Self {
        Self::from_bytes::<4>(width, height, w, h, rgba)
    }

    pub(crate) fn from_bytes<const N: usize>(
        width: usize,
        height: usize,
        w: usize,
        h: usize,
        bytes: &[u8],
    ) -> Self {
        assert_eq!(bytes.len(), w * h * N);
        let (pixels, _) = bytes.as_chunks::<N>();
        let alpha = (N == 4 && pixels.iter().any(|p| p[3] != 255))
            .then(|| Samples::from_pixels(pixels, 3, 255.));
        Self {
            width,
            height,
            w,
            h,
            rgb: std::array::from_fn(|k| Samples::from_pixels(pixels, k, 1.)),
            alpha,
        }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    pub fn raster_size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    pub fn has_alpha(&self) -> bool {
        self.alpha.is_some()
    }

    #[inline]
    pub fn rgb_at(&self, x: usize, y: usize) -> [f32; 3] {
        assert!(x < self.w && y < self.h);
        self.rgb.each_ref().map(|plane| plane.get(y * self.w + x))
    }

    #[inline]
    pub fn rgba8(&self, x: usize, y: usize) -> [u8; 4] {
        let [r, g, b]: Rgb = self.rgb_at(x, y).map(|v| v.round() as u8);
        let a = self
            .alpha
            .as_ref()
            .map_or(255, |a| (a.get(y * self.w + x) * 255.).round() as u8);
        [r, g, b, a]
    }

    pub(super) fn unit(&self) -> f64 {
        (self.width.max(self.height) as f64 / BASE_SIDE as f64).max(1.0)
    }

    pub fn proxy(&self) -> Self {
        self.proxy_to(BASE_SIDE)
    }

    pub fn proxy_to(&self, side: usize) -> Self {
        let factor = (side as f64 / self.w.max(self.h) as f64).min(1.);
        let w = ((self.w as f64 * factor).round() as usize).max(1);
        let h = ((self.h as f64 * factor).round() as usize).max(1);
        let alpha = self
            .alpha
            .as_ref()
            .map(|a| self.average((w, h), |i| a.get(i)));
        let rgb = self.rgb.each_ref().map(|channel| {
            let mut small = match channel {
                Samples::Bytes { data, .. } => {
                    let table = channel.linear_table();
                    self.average_visible((w, h), |i| table[data[i] as usize])
                }
                Samples::Floats(data) => self.average_visible((w, h), |i| linear(data[i])),
            };
            for (i, v) in small.iter_mut().enumerate() {
                let a = alpha.as_ref().map_or(1., |a| a[i]);
                *v = if a > 0. { encoded(*v / a) } else { 0. };
            }
            Samples::Floats(small)
        });
        Self {
            width: self.width,
            height: self.height,
            w,
            h,
            rgb,
            alpha: alpha.map(Samples::Floats),
        }
    }

    fn average_visible(&self, size: (usize, usize), sample: impl Fn(usize) -> f32 + Sync) -> Plane {
        match &self.alpha {
            Some(a) => self.average(size, |i| sample(i) * a.get(i)),
            None => self.average(size, sample),
        }
    }

    fn average(&self, (w, h): (usize, usize), sample: impl Fn(usize) -> f32 + Sync) -> Plane {
        let scale = (self.w as f64 / w as f64, self.h as f64 / h as f64);
        resample_with((self.w, self.h), (w, h), scale, sample)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same picture with every channel already expanded to floats.
    fn expanded(src: &Source) -> Source {
        let floats = |s: &Samples| Samples::Floats(s.to_plane());
        Source {
            rgb: src.rgb.each_ref().map(floats),
            alpha: src.alpha.as_ref().map(floats),
            ..*src
        }
    }

    #[test]
    fn packed_and_float_sources_render_and_shrink_identically() {
        use crate::engine::RenderRequest;
        use crate::params::{Mode, Output, Params};
        use std::sync::Arc;
        let (w, h) = (97, 61);
        for opaque in [true, false] {
            let bytes: Vec<_> = (0..w * h)
                .flat_map(|i| {
                    let a = if opaque { 255 } else { (i * 7) as u8 };
                    [i as u8, (i / w * 4) as u8, (i * 13) as u8, a]
                })
                .collect();
            let packed = Arc::new(Source::new(w, h, w, h, &bytes));
            let floats = Arc::new(expanded(&packed));
            assert!(matches!(packed.rgb[0], Samples::Bytes { .. }));
            assert_eq!(packed.alpha.is_none(), opaque);

            let planes = |s: Source| {
                let rgb = s.rgb.each_ref().map(Samples::to_plane);
                (rgb, s.alpha.as_ref().map(Samples::to_plane))
            };
            assert_eq!(planes(packed.proxy_to(40)), planes(floats.proxy_to(40)));
            for linear_filters in [true, false] {
                let p = Params {
                    mode: Mode::Rgb,
                    linear_filters,
                    blur: 30.,
                    sharpen: 20.,
                    noise: -40.,
                    ..Default::default()
                };
                let draw = |src: &Source| {
                    RenderRequest::production(src, &p, Output::Source)
                        .render()
                        .unwrap()
                        .px
                };
                assert!(draw(&packed) == draw(&floats));
            }
        }
    }
}
