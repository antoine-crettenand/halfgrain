pub use crate::shape::{CONTROLS, Control, Shape};
use serde::{Deserialize, Serialize};

pub type Rgb = [u8; 3];
pub mod image_controls;
mod print_patterns;
mod two_colour;
pub use print_patterns::{Overprint, SplitKind, SpotInk, ToneColours, ToneSplit};
pub use two_colour::StandardColours;

macro_rules! algorithms {
    ($($group:ident { $($v:ident $id:literal $label:literal),* $(,)? })*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum Algorithm { $($(#[serde(rename = $id)] $v,)*)* }
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Group { $($group),* }
        impl Group {
            pub fn members(self) -> &'static [Algorithm] { match self { $(Group::$group => &[$(Algorithm::$v),*]),* } }
        }
        impl Algorithm {
            pub const ALL: &[Algorithm] = &[$($(Algorithm::$v),*),*];
            pub fn id(self) -> &'static str { match self { $($(Algorithm::$v => $id),*),* } }
            pub fn label(self) -> &'static str { match self { $($(Algorithm::$v => $label),*),* } }
            pub fn group(self) -> Group { match self { $($(Algorithm::$v => Group::$group),*),* } }
        }
    };
}

algorithms! {
    Diffusion {
        FloydSteinberg "floyd" "Floyd–Steinberg", Jarvis "jarvis" "Jarvis", Stucki "stucki" "Stucki",
        Burkes "burkes" "Burkes", Atkinson "atkinson" "Atkinson", Sierra "sierra" "Sierra",
        SierraLite "sierralite" "Sierra Lite", SierraTwoRow "sierra2" "Sierra two-row",
        Horizontal "horizontal" "Modulation", Vertical "vertical" "Vertical modulation",
        Dispersed "dispersed" "Dispersed",
        Tilt "tilt" "Tilt", Circuit "circuit" "Circuit", GridDiffusion "grid" "Grid modulation",
        SkipNeighbours "skip" "Skip diffusion",
        FastFloyd "falsefloyd" "Fast Floyd", RowWaves "wavediff" "Row waves",
        ColumnWaves "combdiff" "Column waves", ToneBands "contourdiff" "Tone bands",
    }
    Ordered {
        Bayer2 "bayer2" "Bayer 2×2", Bayer4 "bayer4" "Bayer 4×4", Bayer8 "bayer8" "Bayer 8×8",
        BayerHorizontal "bayerh" "Bayer rows", BayerVertical "bayerv" "Bayer columns",
        Knit "knit" "Knit", CrossSquare "crosssquare" "Cross square", Serpentine "serpentine" "Serpentine",
        RektBlock "rekt" "Rekt block", VariableHatch "variablehatch" "Variable hatch",
        Star "star" "Star", GridPattern "gridpattern" "Grid", Stitch "stitch" "Stitch",
        HorizontalStitch "stitchh" "Horizontal stitch", Clock "clock" "Clock", Cyber "cyber" "Cyber",
        BiThread "bithread" "Bi-thread", Bytewav "bytewav" "Bytewav", Bitslash "bitslash" "Bitslash",
    }
    Beam { BeamModulation "beammod" "Beam modulation" }
    Grain {
        GrainTouch "graintouch" "Grain Touch",
        XeroxGrain "xeroxgrain" "Xerox grain", Xerox "xerox" "Xerox",
    }
    Mosaic {
        MosaicRound "mosaic" "Round mosaic", MosaicBrick "brick" "Brick mosaic",
        MosaicDiamond "mosaicdiamond" "Diamond mosaic", MosaicSquare "mosaicsquare" "Square mosaic",
    }
    Screens {
        RoundDot "rounddot" "Round Dot",
        SquareDot "squaredot" "Square Dot",
        DiamondDot "diamonddot" "Diamond Dot",
        EllipseDot "ellipsedot" "Ellipse Dot",
        ScreenLine "screenline" "Screen Line",
        ScreenCrosshatch "screencrosshatch" "Screen Crosshatch",
        Stochastic "stochastic" "Stochastic",
    }
    Glyph {
        Ascii "ascii" "ASCII",
        AsciiBlocks "asciiblocks" "ASCII Blocks",
        AsciiStrokes "asciistrokes" "ASCII Strokes",
        DenseAscii "denseascii" "Dense ASCII",
        Digits "digits" "Digits",
        Binary "binary" "Binary",
        Cards "cards" "Cards",
        Geometric "geometric" "Geometric",
        Shades "shades" "Shades",
        Katakana "katakana" "Katakana",
        CustomAscii "customascii" "Custom ASCII",
        Structure "structure" "Structure",
        Petscii "petscii" "PETSCII",
        EdgeAscii "edgeascii" "Edge ASCII",
        Braille "braille" "Braille",
        Teletext "teletext" "Teletext",
        GlyphCircuit "glyphcircuit" "Glyph Circuit",
        Topographic "topographic" "Topographic",
        Maze "maze" "Maze",
        Truchet "truchet" "Truchet",
        MatrixRain "matrix" "Matrix",
        Typewriter "typewriter" "Typewriter",
        TypeHalftone "typehalftone" "Type Halftone",
    }
    Pattern {
        Clustered "cluster" "Clustered", Plus "plus" "Plus", Scanlines "scan" "Scanlines", Weave "weave" "Weave",
        BlueNoise "blue" "Blue noise", FineWeave "gradient" "Fine weave", Static "random" "Static", Text "text" "Text",
    }
    Modulation { LineWarp "linewarp" "Line warp", Beam "beam" "Beam", Wave "wave" "Wave", Contour "contour" "Contour", Ripple "ripple" "Ripple", Spiral "spiral" "Spiral" }
    Halftone {
        Dots45 "dot45" "Euclidean dots", GrainyDots "grain" "Grainy dots",
        Diamond "diamond" "Diamond", Square "square" "Square", Ellipse "ellipse" "Ellipse", Gooey "gooey" "Gooey dots", Circle "circle" "Dots",
        Lines45 "line" "Lines 45°", LinesFlat "lineh" "Lines flat", Crosshatch "cross" "Crosshatch", Rings "ring" "Rings",
    }
    Engraving {
        Mezzotint "mezzotint" "Mezzotint", Burin "burin" "Burin", Hatch "hatch" "Adaptive hatch",
        EtchedCross "etchedcross" "Cross engraving", Woodcut "woodcut" "Woodcut", Stipple "stipple" "Stipple",
    }
    Experimental {
        Voronoi "voronoi" "Voronoi", Flow "flow" "Flow field", Topography "topography" "Topography",
        ThresholdMap "map" "Custom screen", Reaction "reaction" "Reaction", Cellular "cellular" "Cellular",
    }
}

impl Algorithm {
    pub fn two_colour(self) -> bool {
        matches!(self.group(), Group::Glyph | Group::Mosaic)
    }

    pub fn fixed_scan(self) -> bool {
        use Algorithm::*;
        matches!(
            self,
            Horizontal | Vertical | GridDiffusion | Dispersed | Tilt | Circuit | SkipNeighbours
        )
    }

    pub fn is_dot_shape(self) -> bool {
        use Algorithm::*;
        matches!(self, Dots45 | Diamond | Square | Ellipse | Gooey | Circle)
    }

    pub fn natural_angle(self) -> f64 {
        match self {
            Self::Square => 0.,
            _ => 45.,
        }
    }
    pub fn is_fine(self) -> bool {
        matches!(
            self.group(),
            Group::Beam
                | Group::Screens
                | Group::Glyph
                | Group::Mosaic
                | Group::Halftone
                | Group::Modulation
                | Group::Engraving
                | Group::Experimental
        ) || matches!(self, Self::Text | Self::Xerox | Self::GrainTouch)
    }
    pub(crate) fn follows_tone(self) -> bool {
        matches!(
            self,
            Self::Hatch | Self::EtchedCross | Self::Woodcut | Self::Topography
        ) || (self.group() == Group::Modulation && self != Self::LineWarp)
            || matches!(self, Self::RowWaves | Self::ColumnWaves | Self::ToneBands)
    }
    pub fn supports_cell_sampling(self) -> bool {
        matches!(self.group(), Group::Halftone | Group::Screens) && self != Self::Stochastic
    }

    pub fn has_angle(self) -> bool {
        matches!(
            self.group(),
            Group::Engraving | Group::Experimental | Group::Halftone
        ) || (self.group() == Group::Screens && self != Self::Stochastic)
            || matches!(self, Self::Wave | Self::Beam | Self::Ripple | Self::Spiral)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Tonal,
    Indexed,
    Overprint,
    Rgb,
    Cmyk,
}

impl Mode {
    pub const ALL: [(Mode, &'static str); 5] = [
        (Mode::Tonal, "Tonal"),
        (Mode::Indexed, "Indexed"),
        (Mode::Overprint, "Overprint"),
        (Mode::Rgb, "RGB"),
        (Mode::Cmyk, "CMYK"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlphaMode {
    Preserve,
    Threshold,
    Dither,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Swatch {
    pub source: Rgb,
    pub print: Rgb,
    #[serde(default)]
    pub off: bool,
    #[serde(default)]
    pub merged: Option<usize>,
}
impl Swatch {
    pub fn active(&self) -> bool {
        !self.off && self.merged.is_none()
    }

    pub fn new(c: Rgb) -> Self {
        Self {
            source: c,
            print: c,
            off: false,
            merged: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Output {
    #[default]
    Auto,
    Native(usize),
    Source,
    Custom {
        width: usize,
        height: usize,
    },
}

pub const MAX_EFFECTS: usize = 16;

fn write_effects<S: serde::Serializer>(
    effects: &[crate::engine::effects::Effect],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    if effects.len() > MAX_EFFECTS {
        return Err(serde::ser::Error::custom(
            "At most 16 effects are supported",
        ));
    }
    effects.serialize(serializer)
}

fn read_effects<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<crate::engine::effects::Effect>, D::Error> {
    let effects = Vec::deserialize(d)?;
    if effects.len() > MAX_EFFECTS {
        return Err(serde::de::Error::custom("At most 16 effects are supported"));
    }
    Ok(effects)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Params {
    pub glyph_chars: String,
    pub glyph_text: String,
    pub screen: Option<ScreenMap>,
    pub print: crate::engine::print::Print,
    pub output: Output,
    pub alpha_mode: AlphaMode,
    pub alpha_threshold: f64,
    pub linear_filters: bool,
    pub algorithm: Algorithm,
    pub size: f64,
    pub pixel: f64,
    pub cell_sampling: bool,
    pub angle: f64,
    pub depth: f64,
    pub shape: Shape,
    pub serpentine: bool,
    pub round_dots: bool,
    pub bleed: f64,

    pub black: f64,
    pub mid: f64,
    pub white: f64,
    pub out_low: f64,
    pub out_high: f64,
    pub sharpen: f64,
    pub sharpen_threshold: f64,
    pub median: f64,
    pub gaussian: f64,
    pub grain_seed: usize,
    pub radius: f64,
    pub noise: f64,
    pub blur: f64,
    pub invert: bool,

    pub mode: Mode,
    /// Explicit dark and light slots in the full Indexed palette. None uses automatic matching.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ink_pair: Option<[usize; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standard_colours: Option<Box<StandardColours>>,
    #[serde(skip_serializing_if = "ToneSplit::is_default")]
    pub split: ToneSplit,
    #[serde(skip_serializing_if = "Overprint::is_default")]
    pub overprint: Overprint,
    pub inks: usize,
    pub highlights: Rgb,
    pub highlights_amount: f64,
    pub midtones: Rgb,
    pub midtones_amount: f64,
    pub shadows: Rgb,
    pub shadows_amount: f64,
    pub background: Rgb,
    pub knockout: bool,

    pub colours: usize,
    pub palette: Option<Vec<Swatch>>,
    pub locked: Vec<Rgb>,
    pub disabled_inks: Vec<Rgb>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ink_edits: Vec<(Rgb, Rgb)>,
    pub levels: usize,
    pub spread: f64,
    pub hue: f64,
    pub saturation: f64,
    #[serde(deserialize_with = "read_effects", serialize_with = "write_effects")]
    pub effects: Vec<crate::engine::effects::Effect>,
    pub temporal: crate::engine::temporal::Temporal,
    /// Supplied by the timeline when sampling. Styles never own a copy of the field.
    #[serde(skip)]
    pub timing: crate::motion::TimingMap,
    pub time: f64,
    /// Original print colours used to order overlapping dots in a captured Recolour frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recolour_reference: Option<Vec<Rgb>>,
    // Variations captured with first-key grouping may still contain this palette.
    #[serde(default, skip_serializing, rename = "motion_palette")]
    pub ignored_motion_palette: serde::de::IgnoredAny,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            output: Output::Auto,
            alpha_mode: AlphaMode::Preserve,
            glyph_chars: " .oO@".into(),
            glyph_text: "TYPOGRAPHY ".into(),
            screen: None,
            print: Default::default(),
            alpha_threshold: 50.,
            linear_filters: true,
            algorithm: Algorithm::FloydSteinberg,
            size: 1.0,
            pixel: 1.0,
            cell_sampling: false,
            angle: 0.0,
            depth: 40.0,
            shape: Shape::default(),
            serpentine: false,
            round_dots: false,
            bleed: 0.0,
            black: 0.0,
            mid: 128.0,
            white: 255.0,
            out_low: 0.0,
            out_high: 255.0,
            sharpen: 0.0,
            sharpen_threshold: 0.,
            median: 0.,
            gaussian: 0.,
            grain_seed: 1,
            radius: 20.0,
            noise: 0.0,
            blur: image_controls::BLUR.default,
            invert: false,
            mode: Mode::Tonal,
            ink_pair: None,
            standard_colours: None,
            split: ToneSplit::default(),
            overprint: Overprint::default(),
            inks: 1,
            highlights: [0; 3],
            highlights_amount: 50.0,
            midtones: [128; 3],
            midtones_amount: 50.0,
            shadows: [64; 3],
            shadows_amount: 50.0,
            background: [255; 3],
            knockout: false,
            colours: 8,
            palette: None,
            locked: vec![],
            disabled_inks: vec![],
            ink_edits: vec![],
            levels: 2,
            spread: 80.0,
            hue: image_controls::HUE.default,
            saturation: image_controls::SATURATION.default,
            effects: Vec::new(),
            temporal: Default::default(),
            timing: Default::default(),
            time: 0.,
            recolour_reference: None,
            ignored_motion_palette: Default::default(),
        }
    }
}

impl Params {
    pub fn draws_cells(&self) -> bool {
        !self.algorithm.is_fine() || self.pixel > 1.
    }
    pub(crate) fn cell_bleed(&self) -> f64 {
        if self.algorithm.is_fine() {
            0.
        } else {
            self.bleed
        }
    }
    pub fn shapes_cells(&self) -> bool {
        self.draws_cells() && (self.round_dots || self.cell_bleed() > 0.)
    }

    fn sanitise_pattern(&mut self) {
        if self.screen.as_ref().is_some_and(|m| !m.valid()) {
            self.screen = None;
        }
        self.bleed = bounded(self.bleed, 0., 100., 0.);
        self.size = bounded(self.size, 1.0, 25.0, 1.0);
        self.pixel = bounded(self.pixel, 1.0, 25.0, 1.0);
        self.depth = bounded(self.depth, -100.0, 100.0, 40.0);
        self.glyph_chars = self.glyph_chars.chars().take(64).collect();
        self.glyph_text = self.glyph_text.chars().take(256).collect();
        self.shape.sanitise();
        self.angle = bounded(self.angle, -360.0, 360.0, 0.0);
    }

    pub fn sanitised(mut self) -> Self {
        self.sanitise_pattern();
        self.sanitise_print_patterns();
        self.print.sanitise();
        let mut seen = std::collections::HashSet::new();
        let reserved: std::collections::HashSet<_> = self.effects.iter().map(|e| e.id).collect();
        let mut free = (1..=u32::MAX).filter(|id| !reserved.contains(id));
        for e in &mut self.effects {
            if e.id == 0 || !seen.insert(e.id) {
                e.id = free.next().expect("effect stack fits in the ID space");
            }
        }
        self.temporal.sanitise();
        if !self.time.is_finite() || self.time < 0. {
            self.time = 0.;
        }
        for e in &mut self.effects {
            e.sanitise();
        }
        let pct = |v: &mut f64| {
            *v = if v.is_finite() {
                v.clamp(0.0, 100.0)
            } else {
                0.0
            }
        };
        for v in [
            &mut self.sharpen,
            &mut self.sharpen_threshold,
            &mut self.median,
            &mut self.gaussian,
            &mut self.radius,
            &mut self.highlights_amount,
            &mut self.midtones_amount,
            &mut self.shadows_amount,
            &mut self.spread,
        ] {
            pct(v);
        }
        self.grain_seed = self.grain_seed.min(9999);
        pct(&mut self.alpha_threshold);
        self.noise = bounded(self.noise, -100.0, 100.0, 0.0);
        image_controls::HUE.sanitise(&mut self);
        image_controls::SATURATION.sanitise(&mut self);
        image_controls::BLUR.sanitise(&mut self);
        self.black = bounded(self.black, 0.0, 247.0, 0.0);
        self.white = bounded(self.white, self.black + 8.0, 255.0, 255.0);
        self.mid = bounded(self.mid, self.black, self.white, 128.0);
        self.out_low = bounded(self.out_low, 0.0, 255.0, 0.0);
        self.out_high = bounded(self.out_high, 0.0, 255.0, 255.0);
        self.inks = self.inks.clamp(1, 3);
        self.levels = self.levels.clamp(2, 6);
        self.sanitise_palette();
        self
    }

    fn sanitise_palette(&mut self) {
        self.locked.truncate(64);
        self.disabled_inks.truncate(64);
        self.ink_edits.truncate(64);
        self.colours = self.colours.clamp(self.locked.len().max(2), 64);
        if let Some(p) = &mut self.palette {
            sanitise_swatches(p);
        }
        self.palette = self.palette.take().filter(|p| !p.is_empty());
        self.recolour_reference = self.recolour_reference.take().filter(|reference| {
            self.palette
                .as_ref()
                .is_some_and(|p| p.len() == reference.len())
        });
    }
}

fn bounded(x: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if x.is_finite() {
        x.clamp(min, max)
    } else {
        fallback
    }
}

pub fn sanitise_swatches(palette: &mut Vec<Swatch>) {
    palette.truncate(256);
    sync_merged_swatches(palette);
}

/// Keep each matching source in its own slot, but print it as its visible owner.
pub fn sync_merged_swatches(palette: &mut [Swatch]) {
    if palette.iter().all(|s| s.merged.is_none()) {
        return;
    }
    // Snapshot ownership before removing invalid references, so chains and
    // cycles cannot turn into valid merges just because of their slot order.
    let owners: Vec<_> = palette
        .iter()
        .map(|s| s.merged.is_none().then_some((s.print, s.off)))
        .collect();
    for s in palette {
        if let Some(to) = s.merged {
            if let Some(&Some((print, off))) = owners.get(to) {
                s.print = print;
                s.off = off;
            } else {
                s.merged = None;
            }
        }
    }
}

pub fn parse_hex(s: &str) -> Option<Rgb> {
    let s = s.strip_prefix('#').unwrap_or(s);
    let digits = s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit());
    let v = digits.then(|| u32::from_str_radix(s, 16).ok())??;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}
pub fn hex([r, g, b]: Rgb) -> String {
    format!("{r:02x}{g:02x}{b:02x}")
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenMap {
    pub width: usize,
    pub height: usize,
    pub(crate) samples: Vec<u8>,
}
impl ScreenMap {
    pub(crate) fn valid(&self) -> bool {
        (1..=256).contains(&self.width)
            && (1..=256).contains(&self.height)
            && self.samples.len() == self.width * self.height
    }
    pub fn read(path: &std::path::Path) -> crate::files::Result<Self> {
        let reader = image::ImageReader::open(path)?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(256);
        limits.max_image_height = Some(256);
        let decoder = crate::files::image_decoder(reader, limits)?;
        let img = image::DynamicImage::from_decoder(decoder)?.into_luma8();
        Ok(Self {
            width: img.width() as usize,
            height: img.height() as usize,
            samples: img.into_raw(),
        })
    }
}

#[cfg(test)]
mod screen_map_tests {
    use super::ScreenMap;

    #[test]
    fn reads_every_screen_row_and_rejects_oversized_maps() {
        let path = std::env::temp_dir().join(format!("hg-map-{}.png", std::process::id()));
        let write = |w, h| {
            image::GrayImage::from_fn(w, h, |x, y| image::Luma([(x + 2 * y) as u8]))
                .save(&path)
                .unwrap();
        };
        write(2, 2);
        let map = ScreenMap::read(&path).unwrap();
        assert_eq!((map.width, map.height), (2, 2));
        assert_eq!(map.samples, [0, 1, 2, 3]);
        write(256, 256);
        assert!(ScreenMap::read(&path).unwrap().valid());
        write(257, 1);
        assert!(ScreenMap::read(&path).is_err());
        write(1, 257);
        assert!(ScreenMap::read(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
