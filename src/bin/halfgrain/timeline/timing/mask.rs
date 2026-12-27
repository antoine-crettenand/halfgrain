use super::TimingMap;
use image::imageops::{FilterType, resize, sample_bilinear};
use image::{GrayAlphaImage, LumaA, RgbaImage};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Fit {
    Contain,
    Cover,
    Stretch,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Placement {
    pub fit: Fit,
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
    pub rotation: f64,
    pub invert: bool,
    pub contrast: f64,
    pub strength: f64,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            fit: Fit::Contain,
            x: 0.,
            y: 0.,
            zoom: 100.,
            rotation: 0.,
            invert: false,
            contrast: 100.,
            strength: 100.,
        }
    }
}

pub(super) struct Mask {
    levels: Vec<GrayAlphaImage>,
}

impl Mask {
    /// Build the filtered levels once on the import worker from the bounded image proxy.
    pub(super) fn new(view: &RgbaImage) -> Self {
        let gray = GrayAlphaImage::from_fn(view.width(), view.height(), |x, y| {
            let [r, g, b, a] = view.get_pixel(x, y).0.map(f32::from);
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            LumaA([(luma * a / 255.).round() as u8, a as u8])
        });
        let levels = std::iter::successors(Some(gray), |level| {
            let (w, h) = level.dimensions();
            (w.max(h) > 1)
                .then(|| resize(level, w.div_ceil(2), h.div_ceil(2), FilterType::Triangle))
        })
        .collect();
        Self { levels }
    }

    pub(super) fn pixels(&self, aspect: f64, p: Placement) -> Vec<u8> {
        let side = TimingMap::SIDE;
        let (w, h) = self.levels[0].dimensions();
        let ratio = w as f64 / h as f64;
        // Work in picture heights so a rotation preserves the shape on a non-square canvas.
        let (width, height) = match p.fit {
            Fit::Contain => (ratio.min(aspect), (aspect / ratio).min(1.)),
            Fit::Cover => (ratio.max(aspect), (aspect / ratio).max(1.)),
            Fit::Stretch => (aspect, 1.),
        };
        let width = width * p.zoom / 100.;
        let height = height * p.zoom / 100.;
        let (sin, cos) = p.rotation.to_radians().sin_cos();

        // Pick the closest filtered source that still resolves the longer projected edge.
        let projected = (width / aspect).max(height) * side as f64;
        let level = (w.max(h) as f64 / projected).log2().floor() as usize;
        let source = &self.levels[level.min(self.levels.len() - 1)];
        let gain = p.contrast / 100. * if p.invert { -1. } else { 1. };
        let mut pixels = Vec::with_capacity(side * side);
        for y in 0..side {
            let dy = (y as f64 + 0.5) / side as f64 - 0.5 - p.y / 100.;
            for x in 0..side {
                let dx = ((x as f64 + 0.5) / side as f64 - 0.5 - p.x / 100.) * aspect;
                let u = 0.5 + (dx * cos + dy * sin) / width;
                let v = 0.5 + (dy * cos - dx * sin) / height;
                let value = sample_bilinear(source, u as f32, v as f32).map_or(0, |sample| {
                    let [luma, alpha] = sample.0.map(f64::from);
                    // Mid-grey in premultiplied space keeps transparent pixels clear on invert.
                    let mid = alpha * 0.5;
                    let tone = (mid + (luma - mid) * gain).clamp(0., alpha);
                    (tone * p.strength / 100.).round() as u8
                });
                pixels.push(value);
            }
        }
        pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    const N: usize = TimingMap::SIDE;

    fn strip(pixels: &[[u8; 4]]) -> Mask {
        Mask::new(&RgbaImage::from_fn(pixels.len() as u32, 1, |x, _| {
            Rgba(pixels[x as usize])
        }))
    }

    #[test]
    fn stretch_uses_brightness_and_alpha_and_fills_the_frame() {
        let mask = strip(&[
            [255, 255, 255, 0],
            [255, 255, 255, 128],
            [0, 255, 0, 255],
            [255; 4],
        ]);
        let placement = Placement {
            fit: Fit::Stretch,
            ..Default::default()
        };
        let data = mask.pixels(1., placement);
        assert_eq!(data.len(), N * N);
        for row in data.as_chunks::<N>().0 {
            assert_eq!(row[0], 0);
            assert!(row[3 * N / 8].abs_diff(128) <= 1);
            assert!(row[5 * N / 8].abs_diff(182) <= 1);
            assert_eq!(row[N - 1], 255);
        }
    }

    #[test]
    fn default_fits_the_whole_mask_and_cover_crops_the_edges() {
        let black = [0, 0, 0, 255];
        let mask = strip(&[black, [255; 4], [255; 4], black]);
        let fit = mask.pixels(2., Placement::default());
        assert_eq!(fit[N / 4 * N + N / 2], 255);
        assert_eq!(fit[(N / 4 - 1) * N + N / 2], 0);
        let cover = mask.pixels(
            1.,
            Placement {
                fit: Fit::Cover,
                ..Default::default()
            },
        );
        assert!(cover.iter().all(|&v| v == 255));
    }

    #[test]
    fn clockwise_rotation_uses_picture_units_and_offsets_use_canvas_percentages() {
        let mask = strip(&[[0, 0, 0, 255], [255; 4]]);
        let p = Placement {
            x: 25.,
            y: -12.5,
            zoom: 50.,
            rotation: 90.,
            ..Default::default()
        };
        let data = mask.pixels(2., p);
        let x = 3 * N / 4;
        assert_eq!(data[(N / 8 - 1) * N + x], 0);
        assert_eq!(data[3 * N / 4 * N + x], 255);
        assert_eq!(data[3 * N / 4 * N + x + N / 8], 0);
        assert_eq!(data[7 * N / 8 * N + x], 0);
    }

    #[test]
    fn invert_and_contrast_respect_transparency_and_the_mask_boundary() {
        let mask = strip(&[[0; 4], [0, 0, 0, 128], [96, 96, 96, 255], [255; 4]]);
        let p = Placement {
            invert: true,
            contrast: 200.,
            strength: 50.,
            ..Default::default()
        };
        let data = mask.pixels(1., p);
        let row = &data[N / 2 * N..];
        assert_eq!(row[0], 0);
        assert!(row[3 * N / 8].abs_diff(64) <= 1);
        assert!(row[5 * N / 8].abs_diff(95) <= 2);
        assert_eq!(row[N - 1], 0);
        assert_eq!(data[3 * N / 8], 0);
    }
}
