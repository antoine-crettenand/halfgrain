use crate::params::Algorithm;
use serde::{Deserialize, Serialize};

pub struct Control {
    pub id: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub default: f64,
    read: fn(&Shape) -> f64,
    field: fn(&mut Shape) -> &mut f64,
}

impl Control {
    pub fn get(&self, s: &Shape) -> f64 {
        (self.read)(s)
    }
    pub fn value<'a>(&self, s: &'a mut Shape) -> &'a mut f64 {
        (self.field)(s)
    }
}

macro_rules! shape {
    ($($id:ident $label:literal $min:literal..$max:literal step $step:literal = $default:literal $help:literal)*) => {
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default, deny_unknown_fields)]
        pub struct Shape { $(pub $id: f64,)* }
        impl Default for Shape {
            fn default() -> Self { Self { $($id: $default,)* } }
        }
        pub static CONTROLS: &[Control] = &[$(Control {
            id: stringify!($id), label: $label, help: $help,
            min: $min, max: $max, step: $step, default: $default, read: |s| s.$id, field: |s| &mut s.$id,
        },)*];
    };
}

shape! {
    calibrate "Calibrate tones" 0.0..1.0 step 1.0 = 1.0 "Match ink coverage to the image across screen shapes. Turn off for the original screen response."
    screen_gain "Dot gain %" -100.0..100.0 step 1.0 = 0.0 "Increase or reduce the area covered by ink."
    glyph_aspect "Aspect %" 20.0..400.0 step 1.0 = 100.0 "Scale character width relative to its natural proportions."
    glyph_font "Font" 1.0..6.0 step 1.0 = 1.0 "Bitmap typeface for this character set."
    glyph_weight "Weight %" 0.0..100.0 step 1.0 = 50.0 "Adjust the thickness of strokes and dots."
    glyph_negative "Negative" 0.0..1.0 step 1.0 = 0.0 "Swap the ink and paper roles before selecting marks."
    glyph_typed "As typed" 0.0..1.0 step 1.0 = 0.0 "Keep the character order instead of sorting by ink coverage."
    glyph_dither "Tone dither %" 0.0..100.0 step 1.0 = 50.0 "Diffuse the residual error between cells. Matrix uses random thresholds."
    glyph_detail "Detail %" 0.0..100.0 step 1.0 = 60.0 "Balance local structure against average tone."
    glyph_edges "Edges %" 0.0..100.0 step 1.0 = 50.0 "Increase sensitivity to directional edges."
    glyph_fill "Fill %" 0.0..100.0 step 1.0 = 100.0 "Amount of character texture away from edges."
    glyph_gap "Gap %" 0.0..100.0 step 1.0 = 0.0 "Separate adjacent blocks within a character."
    glyph_grid "Grid" 1.0..3.0 step 1.0 = 2.0 "Number of rows per two-column cell."
    glyph_levels "Levels" 2.0..24.0 step 1.0 = 8.0 "Number of contour intervals."
    glyph_chaos "Chaos %" 0.0..100.0 step 1.0 = 30.0 "Chance of ignoring the local edge direction."
    glyph_rain "Rain %" 0.0..100.0 step 1.0 = 70.0 "Strength of vertical trails."
    glyph_trail "Trail" 2.0..60.0 step 1.0 = 12.0 "Length of each trail in cells."
    glyph_jitter "Jitter %" 0.0..100.0 step 1.0 = 50.0 "Shift the baseline and individual strikes."
    glyph_wear "Wear %" 0.0..100.0 step 1.0 = 45.0 "Remove ink from typewriter strikes."
    glyph_seed "Glyph seed" 1.0..9999.0 step 1.0 = 1.0 "Repeatable random arrangement."
    mod_weight "Weight" 0.0..6.0 step 0.1 = 0.0 "Extends bright marks backwards along each scan."
    skip_distance "Distance" 1.0..16.0 step 1.0 = 2.0 "Spacing between cells receiving diffusion error."
    rotate_tile "Rotate 90°" 0.0..1.0 step 1.0 = 0.0 "Turn the ordered screen by a quarter turn."
    threshold "Threshold %" 0.0..100.0 step 1.0 = 50.0 "Raises or lowers the cutoff for bright marks."
    beam_axis "Orientation" 1.0..3.0 step 1.0 = 1.0 "Horizontal, vertical or both passes combined."
    beam_wave "Waveform" 1.0..4.0 step 1.0 = 1.0 "Shape of the displacement along each line."
    beam_width "Line width" 0.1..5.0 step 0.1 = 0.5 "Half-width of the line before tone thickens it."
    beam_gap "Line gap" 1.0..64.0 step 1.0 = 7.0 "Distance between parallel scan lines."
    beam_fade "Fade width %" 0.0..100.0 step 1.0 = 20.0 "Tone range over which a line grows to full strength."
    beam_smooth "Smoothness %" 0.0..100.0 step 1.0 = 25.0 "Smooths displacement along the scan direction."
    beam_blur "Blur radius" 0.0..64.0 step 1.0 = 0.0 "Softens the source guiding the beam. Zero uses the automatic radius."
    centre_x "Centre X %" -100.0..100.0 step 0.5 = 0.0 "Moves the centre sideways, from the middle of the picture. 50 is the right edge, and it can go beyond. You can also drag the marker on the picture."
    centre_y "Centre Y %" -100.0..100.0 step 0.5 = 0.0 "Moves the centre up or down, from the middle of the picture. 50 is the bottom edge, and it can go beyond."
    spacing "Spacing %" 25.0..800.0 step 5.0 = 100.0 "Distance between lines, on top of Size. Use it for much wider or finer lines than Size allows."
    growth "Spacing growth" -100.0..100.0 step 1.0 = 0.0 "Above zero, rings get wider apart towards the outside. Below zero, they crowd together."
    arms "Arms" -12.0..12.0 step 1.0 = 3.0 "Number of spiral arms. Below zero winds the other way, and zero gives plain rings."
    sides "Sides" 0.0..12.0 step 1.0 = 0.0 "Makes the rings polygons: 3 for triangles, 4 for squares and so on. Below 3 they stay round."
    stretch "Stretch" -100.0..100.0 step 1.0 = 0.0 "Elongates the shapes along one axis or the other. Angle sets the direction."
    phase "Phase°" 0.0..360.0 step 1.0 = 0.0 "Slides the lines along by part of a cycle. 360 brings them back to where they began."
    skew "Skew" -100.0..100.0 step 1.0 = 0.0 "Makes lines grow from one edge instead of both. Average tone stays the same."
    band "Band height %" 25.0..400.0 step 5.0 = 100.0 "Height of each row of stripes."
    dash "Stripe width %" 25.0..400.0 step 5.0 = 100.0 "Distance between stripes within a row."
    stagger "Stagger %" 0.0..100.0 step 1.0 = 50.0 "How far every other row is shifted. 50 interlocks them, and 0 lines them up."
    shift_x "Shift X %" -50.0..50.0 step 1.0 = 0.0 "Slides the screen along its own rows, as a share of one dot."
    shift_y "Shift Y %" -50.0..50.0 step 1.0 = 0.0 "Slides the screen across its own rows, as a share of one dot."
    row_shift "Row offset %" 0.0..100.0 step 1.0 = 0.0 "Shifts every other row. 50 packs the dots like bricks."
    hex "Hex grid" 0.0..1.0 step 1.0 = 0.0 "Packs the dots in a honeycomb: each dot has six neighbours at equal distance. Replaces Row offset."
    roundness "Roundness" 0.0..100.0 step 1.0 = 0.0 "Softens the corners. At 100 the dots are round."
    ring_radius "Ring radius %" 5.0..60.0 step 1.0 = 27.0 "Radius of each ring, as a share of the spacing. Large rings touch their neighbours."
    cross_balance "Cross weight" 0.0..100.0 step 1.0 = 25.0 "How early the crossings fill in. At 0 both sets of lines grow evenly."
    sway "Sway" 0.0..100.0 step 1.0 = 0.0 "Bends the whole pattern into a wave, whatever the picture."
    sway_length "Sway length" 2.0..100.0 step 1.0 = 20.0 "Length of one sway, in lines or dots."
    smoothing "Smoothing %" 0.0..400.0 step 5.0 = 100.0 "How much picture detail is blurred before it bends the lines. Low values follow fine detail, high values give calm curves."
    density_limit "Density limit" 0.0..1.0 step 1.0 = 0.0 "Keep contour lines from crowding together where tones change sharply."
    grain "Edge grain" 0.0..100.0 step 1.0 = 0.0 "Roughens the edges of the shapes."
    grain_size "Grain size %" 25.0..400.0 step 5.0 = 100.0 "Coarseness of the edge grain."
    angle_c "Cyan angle" 0.0..180.0 step 1.0 = 15.0 "Screen angle of the cyan plate, before Angle turns all four."
    angle_m "Magenta angle" 0.0..180.0 step 1.0 = 75.0 "Screen angle of the magenta plate. Keep strong inks 30 degrees apart to avoid moiré."
    angle_y "Yellow angle" 0.0..180.0 step 1.0 = 0.0 "Screen angle of the yellow plate. Its moiré is the least visible."
    angle_k "Black angle" 0.0..180.0 step 1.0 = 45.0 "Screen angle of the black plate."
    cluster "Clustering" 0.0..100.0 step 1.0 = 45.0 "Gathers fine grains into larger, uneven patches."
    toner "Toner" -100.0..100.0 step 1.0 = 0.0 "Amount of toner. Low values look starved, high values fill in."
    contrast "Copy contrast" 0.0..100.0 step 1.0 = 50.0 "Pushes tones towards solid black and clean paper, like a copy of a copy."
    erosion "Edge erosion" 0.0..100.0 step 1.0 = 35.0 "Wears away the outlines in the picture."
    seed "Seed" 0.0..999.0 step 1.0 = 0.0 "Picks a different arrangement of the same grain."
}

impl Algorithm {
    fn glyph_controls(self) -> &'static [&'static str] {
        use Algorithm::*;
        match self {
            Ascii | DenseAscii | Digits | Binary | Cards | Geometric | Shades | Katakana
            | TypeHalftone => &[
                "glyph_aspect",
                "glyph_negative",
                "glyph_font",
                "glyph_weight",
                "glyph_dither",
            ],
            CustomAscii => &[
                "glyph_aspect",
                "glyph_negative",
                "glyph_font",
                "glyph_weight",
                "glyph_typed",
                "glyph_dither",
            ],
            AsciiBlocks | AsciiStrokes | Braille | GlyphCircuit => &[
                "glyph_aspect",
                "glyph_negative",
                "glyph_weight",
                "glyph_dither",
            ],
            Structure => &[
                "glyph_aspect",
                "glyph_negative",
                "glyph_font",
                "glyph_weight",
                "glyph_detail",
                "glyph_dither",
            ],
            Petscii => &[
                "glyph_aspect",
                "glyph_weight",
                "glyph_detail",
                "glyph_dither",
            ],
            EdgeAscii => &[
                "glyph_aspect",
                "glyph_negative",
                "glyph_font",
                "glyph_weight",
                "glyph_edges",
                "glyph_fill",
                "glyph_dither",
            ],
            Teletext => &[
                "glyph_aspect",
                "glyph_negative",
                "glyph_grid",
                "glyph_gap",
                "glyph_dither",
            ],
            Topographic => &[
                "glyph_aspect",
                "glyph_negative",
                "glyph_weight",
                "glyph_levels",
            ],
            Maze | Truchet => &[
                "glyph_aspect",
                "glyph_negative",
                "glyph_chaos",
                "glyph_seed",
                "glyph_dither",
            ],
            MatrixRain => &[
                "glyph_aspect",
                "glyph_negative",
                "glyph_font",
                "glyph_weight",
                "glyph_rain",
                "glyph_trail",
                "glyph_seed",
                "glyph_dither",
            ],
            Typewriter => &[
                "glyph_aspect",
                "glyph_negative",
                "glyph_font",
                "glyph_weight",
                "glyph_jitter",
                "glyph_wear",
                "glyph_seed",
                "glyph_dither",
            ],

            _ => &[],
        }
    }
    pub fn controls(self, cmyk: bool) -> impl Iterator<Item = &'static Control> {
        use Algorithm::*;
        let ids: &[&str] = match self {
            a if a.group() == crate::params::Group::Screens => &["screen_gain", "calibrate"],
            Horizontal | Vertical | GridDiffusion => &["mod_weight"],
            SkipNeighbours => &["skip_distance"],
            BeamModulation => &[
                "beam_axis",
                "beam_wave",
                "beam_width",
                "beam_gap",
                "beam_fade",
                "beam_smooth",
                "beam_blur",
            ],
            XeroxGrain => &["threshold"],
            a if a.group() == crate::params::Group::Ordered => &["rotate_tile", "threshold"],
            Wave => &[
                "spacing",
                "phase",
                "skew",
                "sway",
                "sway_length",
                "smoothing",
            ],
            Beam => &[
                "spacing",
                "band",
                "dash",
                "stagger",
                "phase",
                "skew",
                "sway",
                "sway_length",
                "smoothing",
            ],
            Contour => &["phase", "skew", "smoothing", "density_limit"],
            Ripple => &["centre_x", "centre_y"],
            Spiral => &["centre_x", "centre_y", "arms"],
            Square | Diamond => &["roundness"],
            Rings => &["ring_radius"],
            Crosshatch => &[
                "cross_balance",
                "stretch",
                "shift_x",
                "shift_y",
                "sway",
                "sway_length",
                "grain",
                "grain_size",
            ],
            Lines45 | LinesFlat => &["shift_y", "sway", "sway_length", "grain", "grain_size"],
            Mezzotint | Stipple | Voronoi | Flow | Woodcut | Reaction | Cellular => &["seed"],
            Burin | Hatch | EtchedCross => &["phase", "skew", "sway", "sway_length"],
            GrainTouch => &["cluster", "seed"],
            Xerox => &["cluster", "toner", "contrast", "erosion", "seed"],
            _ => self.glyph_controls(),
        };
        let shared: &[&str] = match self {
            Ripple | Spiral => &[
                "spacing",
                "growth",
                "sides",
                "stretch",
                "phase",
                "skew",
                "sway",
                "sway_length",
                "smoothing",
            ],
            Dots45 | GrainyDots | Ellipse | Gooey | Circle | Square | Diamond | Rings => &[
                "hex",
                "stretch",
                "shift_x",
                "shift_y",
                "row_shift",
                "sway",
                "sway_length",
                "grain",
                "grain_size",
            ],
            _ => &[],
        };
        let plates: &[&str] = if cmyk && self.has_plate_angles() {
            &["angle_c", "angle_m", "angle_y", "angle_k"]
        } else {
            &[]
        };
        ids.iter().chain(shared).chain(plates).map(|id| {
            CONTROLS
                .iter()
                .find(|c| c.id == *id)
                .expect("a known control")
        })
    }

    pub fn has_centre(self) -> bool {
        matches!(self, Self::Ripple | Self::Spiral)
    }

    fn has_plate_angles(self) -> bool {
        self.has_angle() && !self.has_centre()
    }
}

impl Shape {
    pub(crate) fn effective(&self, a: Algorithm) -> Self {
        let mut out = Self::default();
        for c in a.controls(true) {
            *c.value(&mut out) = c.get(self);
        }
        out
    }

    pub(crate) fn sanitise(&mut self) {
        for c in CONTROLS {
            let v = c.value(self);
            *v = if v.is_finite() {
                v.clamp(c.min, c.max)
            } else {
                c.default
            };
        }
    }

    pub(crate) fn is_symmetric(&self) -> bool {
        [
            self.stretch,
            self.shift_x,
            self.shift_y,
            self.row_shift,
            self.hex,
            self.sway,
        ]
        .iter()
        .all(|v| *v == 0.)
    }

    pub(crate) fn sway_at(&self, along: f64) -> f64 {
        if self.sway == 0. {
            return 0.;
        }
        self.sway / 100. * self.sway_length / 8.
            * (std::f64::consts::TAU * along / self.sway_length).sin()
    }

    pub(crate) fn beam_spacing(&self) -> (f64, f64) {
        (1.5 * self.band / 100., 1.6 * self.dash / 100.)
    }

    pub(crate) fn scale(&self) -> (f64, f64) {
        let k = 2f64.powf(self.stretch / 100.);
        (1. / k, k)
    }

    pub(crate) fn radius(&self, u: f64, v: f64, reach: f64) -> f64 {
        let mut r = u.hypot(v);
        let sides = self.sides.round();
        if sides >= 3. {
            let wedge = std::f64::consts::TAU / sides;
            let a = v.atan2(u).rem_euclid(wedge) - wedge / 2.;
            r *= a.cos() / (wedge / 4.).cos();
        }
        if self.growth != 0. {
            r = reach * (r / reach).powf(2f64.powf(-self.growth / 100.));
        }
        r
    }

    // Merge neighbouring contours gradually, keeping the threshold distribution
    // uniform so thinning the screen doesn't wash out a plate.
    pub(crate) fn contour_profile(&self, cycles: f64, scale: f64) -> f64 {
        if scale <= 1. {
            return self.profile(cycles);
        }
        let period = scale.log2().floor().exp2();
        let t = scale / period - 1.;
        let half = 0.5 * (1. - t * t * (3. - 2. * t));
        let x = (cycles + (self.phase / 360.).fract()) / (2. * period);
        let x = x - x.floor();
        let low = 0.5 + self.skew / 100. * 0.49;
        let left = low * (1. - half);
        let right = left + half;
        let distance = if x < left {
            (left - x) / low
        } else if x > right {
            (x - right) / (1. - low)
        } else {
            ((x - left) / (1. - low)).min((right - x) / low)
        };
        (distance + distance.min(half)).clamp(0.004, 0.996)
    }

    pub(crate) fn profile(&self, cycles: f64) -> f64 {
        let f = cycles + self.phase / 360.;
        let f = f - f.floor();
        let v = if self.skew == 0. {
            (f - 0.5).abs() * 2.0
        } else {
            let low = 0.5 + self.skew / 100. * 0.49;
            if f < low {
                1. - f / low
            } else {
                (f - low) / (1. - low)
            }
        };
        v.clamp(0.004, 0.996)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_exist_and_defaults_are_in_range() {
        let mut used = std::collections::HashSet::new();
        for a in Algorithm::ALL {
            used.extend(a.controls(true).map(|c| c.id));
        }
        for c in CONTROLS {
            assert!(used.contains(c.id), "{} is never shown", c.id);
            assert_eq!(c.get(&Shape::default()), c.default);
            assert!((c.min..=c.max).contains(&c.default));
        }
        let mut s = Shape {
            spacing: f64::NAN,
            sides: 99.,
            ..Default::default()
        };
        s.sanitise();
        assert_eq!((s.spacing, s.sides), (100., 12.));
    }
    #[test]
    fn skew_keeps_the_average_tone() {
        for skew in [-100., -40., 0., 70., 100.] {
            let s = Shape {
                skew,
                ..Default::default()
            };
            for tone in [0.2, 0.5, 0.8] {
                let n = (0..10_000)
                    .filter(|i| s.profile(f64::from(*i) / 10_000.) < tone)
                    .count();
                assert!((n as f64 / 10_000. - tone).abs() < 0.002, "{skew} {tone}");
            }
        }
    }
}
