use super::*;

fn output_pixel(src: &Source, p: &Params, plan: &Layout) -> f64 {
    if plan.native {
        cell_step(src, p) as f64 / plan.pitch.0
    } else {
        src.width as f64 / plan.size.0 as f64
    }
}

pub fn dot_spacing(src: &Source, p: &Params) -> Option<f64> {
    let plan = layout(src, p, p.output).ok()?;
    (p.algorithm.group() == Group::Halftone).then(|| period(src, p) / output_pixel(src, p, &plan))
}

pub(super) fn period(src: &Source, p: &Params) -> f64 {
    let unit = src.unit();
    let relative = p.size * unit * 2. + 2. * unit;
    match p.algorithm.group() {
        Group::Glyph => relative * 2.,
        Group::Beam => p.shape.beam_gap * unit,
        Group::Modulation if p.algorithm == Algorithm::LineWarp => {
            (4. + (p.size - 1.) / 3.).round() * unit
        }
        Group::Modulation => relative * (p.shape.spacing / 100.),
        _ => relative,
    }
}

pub(crate) const MAX_PIXELS: usize = 200_000_000;

pub(super) fn cell_step(src: &Source, p: &Params) -> usize {
    let size = if p.algorithm.is_fine() {
        p.pixel
    } else {
        p.size
    };
    (size.clamp(1., 25.) * src.unit()).round().max(1.) as usize
}

impl Output {
    pub fn resolved(self, p: &Params) -> Self {
        match self {
            Output::Auto if native_available(p) => Output::Native(1),
            Output::Auto => Output::Source,
            other => other,
        }
    }
}

pub fn native_available(p: &Params) -> bool {
    !p.multiple_patterns() && p.draws_cells() && !p.shapes_cells()
}

pub fn dither_grid(src: &Source, p: &Params) -> Option<(usize, usize)> {
    let step = cell_step(src, p);
    (p.draws_cells() && !p.multiple_patterns())
        .then(|| (src.width.div_ceil(step), src.height.div_ceil(step)))
}

pub fn pixels_hide_pattern(src: &Source, p: &Params) -> bool {
    if !p.algorithm.is_fine() || !p.draws_cells() {
        return false;
    }
    let (cell, period) = (cell_step(src, p) as f64, period(src, p));
    match p.algorithm {
        Algorithm::Contour => false,
        Algorithm::Xerox => p.size * src.unit() < cell,
        Algorithm::Text => period / 3. < cell,
        a if a.group() == Group::Glyph => period < 5. * cell,
        Algorithm::Beam => {
            let (band, stripe) = p.shape.beam_spacing();
            period * band.min(stripe) < 2. * cell
        }
        Algorithm::LinesFlat | Algorithm::Lines45 => {
            let dy = cell;
            let base = halftone(p.algorithm).unwrap().1;
            let channels = match p.mode {
                Mode::Rgb => 3,
                Mode::Cmyk => 4,
                _ => 1,
            };
            plate_angles(p).into_iter().take(channels).any(|angle| {
                let (cos, sin) = patterns::rotation(p.algorithm, base + p.angle + angle, &p.shape);
                period < 2. * (cell * sin).hypot(dy * cos)
            })
        }
        _ => {
            let shape = p.shape.effective(p.algorithm);
            let (wide, tall) = shape.scale();
            let dy = cell;
            let fastest = wide.max(tall) * cell.max(dy);
            if p.algorithm.has_centre() && shape.growth != 0. {
                let reach = (src.width as f64).hypot(src.height as f64) / 2.;
                let delta =
                    |r: f64| shape.radius(r + fastest, 0., reach) - shape.radius(r, 0., reach);
                period < 2. * delta(0.).max(delta((reach - fastest).max(0.)))
            } else {
                period < 2. * fastest
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub size: (usize, usize),
    pub(super) native: bool,
    pub(super) pitch: (f64, f64),
}

impl Layout {
    pub fn draws_shapes(&self, p: &Params) -> bool {
        p.shapes_cells() && self.pitch.0.min(self.pitch.1) >= 3.
    }
}

fn native_dimensions(src: &Source, p: &Params, k: usize) -> crate::files::Result<(usize, usize)> {
    if p.multiple_patterns() {
        return Err("Multiple patterns use separate grids. Choose Auto, Source or Custom.".into());
    }
    if !native_available(p) {
        return Err(
            "Native requires plain square cells. Raise Pixel size, or choose Source or Custom."
                .into(),
        );
    }
    if !matches!(k, 1 | 2 | 4 | 8 | 16) {
        return Err("Native scale must be 1, 2, 4, 8 or 16".into());
    }
    let (w, h) = dither_grid(src, p).unwrap();
    Ok((w * k, h * k))
}

pub fn layout(src: &Source, p: &Params, out: Output) -> crate::files::Result<Layout> {
    let (sw, sh) = (src.width, src.height);
    if sw == 0 || sh == 0 || sw > MAX_PIXELS / sh {
        return Err("Invalid source dimensions".into());
    }
    let out = out.resolved(p);
    let step = cell_step(src, p) as f64;
    let (width, height) = match out {
        Output::Native(k) => native_dimensions(src, p, k)?,
        Output::Custom { width, height } => (width, height),
        Output::Source | Output::Auto => (sw, sh),
    };
    if width == 0 || height == 0 || width > MAX_PIXELS / height {
        return Err("Export dimensions must be positive and at most 200 MP.".into());
    }
    let pitch = if let Output::Native(k) = out {
        (k as f64, k as f64)
    } else {
        (
            width as f64 / sw as f64 * step,
            height as f64 / sh as f64 * step,
        )
    };
    Ok(Layout {
        size: (width, height),
        native: matches!(out, Output::Native(_)),
        pitch,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Draft,
    #[default]
    Standard,
    High,
    Full,
}

impl Quality {
    pub const ALL: [Quality; 4] = [Self::Draft, Self::Standard, Self::High, Self::Full];
    pub fn label(self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Standard => "Standard",
            Self::High => "High",
            Self::Full => "Full",
        }
    }
    pub fn side(self) -> Option<usize> {
        match self {
            Self::Draft => Some(BASE_SIDE / 2),
            Self::Standard => Some(BASE_SIDE),
            Self::High => Some(BASE_SIDE * 2),
            Self::Full => None,
        }
    }
    fn limits(
        self,
        max_side: usize,
        size: (usize, usize),
        algorithm: Algorithm,
        shared: bool,
    ) -> (f64, f64) {
        let (w, h) = (size.0 as f64, size.1 as f64);
        let fits = w * h * (max_side.max(1) as f64 / w.max(h)).min(1.).powi(2);
        let (screen, cells) = self.budget();
        if shared {
            let limit = if self == Quality::Full {
                screen
            } else {
                screen.min(fits)
            };
            return (limit, limit);
        }
        let letters = algorithm.group() == Group::Glyph || algorithm == Algorithm::Text;
        if self == Quality::Full || (letters && w * h <= screen) {
            (screen, cells)
        } else {
            (screen.min(fits), cells.min(fits))
        }
    }
    fn budget(self) -> (f64, f64) {
        match self {
            Self::Draft => (0.8e6, 1.25e6),
            Self::Standard => (3.2e6, 5e6),
            Self::High => (12.8e6, 20e6),
            Self::Full => (64e6, 64e6),
        }
    }
}

pub(super) struct RenderPlan {
    pub(super) export: Layout,
    pub(super) raster: Layout,
    pub(super) grid: Grid,
    pub(super) step: f64,
}

impl RenderPlan {
    pub(super) fn new(
        src: &Source,
        p: &Params,
        mut export: Layout,
        preview: Option<(Quality, usize)>,
        shared: bool,
    ) -> Self {
        if shared {
            let step = cell_step(src, p) as f64;
            export.pitch = (
                export.size.0 as f64 / src.width as f64 * step,
                export.size.1 as f64 / src.height as f64 * step,
            );
        }
        let mut raster = export;
        let (screen, cells) = preview.map_or((f64::MAX, f64::MAX), |(quality, max_side)| {
            quality.limits(max_side, export.size, p.algorithm, shared)
        });
        let (grid, step) = Grid::new(src, p, export.size, screen);
        if preview.is_some() {
            if !p.draws_cells() {
                raster.size = (grid.w, grid.h);
            } else if export.native {
                let scale = (cells / (grid.w * grid.h) as f64)
                    .sqrt()
                    .min(export.pitch.0);
                let k = if scale < 1. { scale } else { scale.floor() };
                raster.size = (
                    ((grid.w as f64 * k).round() as usize).max(1),
                    ((grid.h as f64 * k).round() as usize).max(1),
                );
                raster.pitch = (
                    raster.size.0 as f64 / grid.w as f64,
                    raster.size.1 as f64 / grid.h as f64,
                );
            } else if (export.size.0 * export.size.1) as f64 > cells {
                let (w, h) = export.size;
                let f = (cells / (w * h) as f64).sqrt();
                raster.size = (
                    ((w as f64 * f).round() as usize).max(1),
                    ((h as f64 * f).round() as usize).max(1),
                );
                raster.pitch = (
                    raster.size.0 as f64 / src.width as f64 * step,
                    raster.size.1 as f64 / src.height as f64 * step,
                );
            }
        }
        Self {
            export,
            raster,
            grid,
            step,
        }
    }
}
