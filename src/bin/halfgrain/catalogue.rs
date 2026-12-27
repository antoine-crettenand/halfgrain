use super::Algorithm;
use Algorithm::*;

pub(super) struct Tile {
    pub section: &'static str,
    pub title: &'static str,
    pub selector: &'static str,
    pub members: &'static [Algorithm],
}

impl Tile {
    pub(super) fn key(&self) -> Algorithm {
        self.members[0]
    }

    pub(super) fn selected(&self, current: Algorithm, saved: Option<Algorithm>) -> Algorithm {
        if self.members.contains(&current) {
            current
        } else {
            saved
                .filter(|a| self.members.contains(a))
                .unwrap_or(self.key())
        }
    }
}

pub(super) fn tile_for(a: Algorithm) -> &'static Tile {
    TILES
        .iter()
        .find(|tile| tile.members.contains(&a))
        .expect("every algorithm has a browser tile")
}

pub(super) fn variant_name(a: Algorithm) -> &'static str {
    match a {
        Horizontal => "Horizontal",
        Vertical => "Vertical",
        GridDiffusion => "Grid",
        Stitch => "Vertical stitch",
        Circle => "Round",
        Dots45 => "Euclidean",
        Gooey => "Gooey",
        Lines45 => "45°",
        LinesFlat => "0°",
        _ => a.label(),
    }
}

pub(super) fn menu_heading(a: Algorithm) -> Option<&'static str> {
    match a {
        Ascii => Some("Standard"),
        Digits => Some("Character sets"),
        CustomAscii => Some("Custom"),
        Reaction => Some("Organic"),
        Truchet => Some("Connected tiles"),
        _ => None,
    }
}

macro_rules! catalogue {
    ($($section:literal { $($name:literal, $selector:literal => [$($member:ident),+];)+ })+) => {
        &[$($(Tile {section:$section, title:$name, selector:$selector, members:&[$($member),+]}),+),+]
    };
}

pub(super) const TILES: &[Tile] = catalogue! {
    "Diffusion" {
        "Floyd–Steinberg", "Kernel" => [FloydSteinberg, FastFloyd, SkipNeighbours, Dispersed];
        "Atkinson", "" => [Atkinson];
        "Jarvis", "Kernel" => [Jarvis, Stucki, Sierra, SierraLite, SierraTwoRow, Burkes];
        "Directional", "Direction" => [Horizontal, Vertical, GridDiffusion];
        "Circuit", "Style" => [Circuit, Tilt];
        "Wave diffusion", "Style" => [RowWaves, ColumnWaves, ToneBands];
    }
    "Ordered" {
        "Bayer", "Matrix" => [Bayer4, Bayer2, Bayer8, BayerHorizontal, BayerVertical];
        "Clustered", "Motif" => [Clustered, CrossSquare, Plus, Star];
        "Textile", "Weave" => [Knit, Stitch, HorizontalStitch, Weave, FineWeave, BiThread];
        "Grid", "Motif" => [GridPattern, RektBlock, Serpentine, Clock, Cyber, Bytewav];
    }
    "Halftone" {
        "Dots", "Dot shape" => [Circle, Dots45, Diamond, Square, Ellipse, Gooey];
        "Grainy dots", "" => [GrainyDots];
        "Lines", "Base angle" => [Lines45, LinesFlat];
        "Crosshatch", "" => [Crosshatch];
        "Rings", "" => [Rings];
        "Print screen", "Screen" => [RoundDot, SquareDot, DiamondDot, EllipseDot, ScreenLine, ScreenCrosshatch];
    }
    "Grain" {
        "Blue noise", "Method" => [BlueNoise, Stochastic];
        "Static", "" => [Static];
        "Grain Touch", "" => [GrainTouch];
        "Xerox", "Process" => [Xerox, XeroxGrain];
    }
    "Engraving" {
        "Mezzotint", "" => [Mezzotint];
        "Burin", "" => [Burin];
        "Adaptive hatch", "Method" => [Hatch, VariableHatch, Bitslash];
        "Cross engraving", "" => [EtchedCross];
        "Woodcut", "" => [Woodcut];
        "Stipple", "" => [Stipple];
    }
    "Modulation" {
        "Wave", "Method" => [Wave, LineWarp];
        "Contour", "Method" => [Contour, Topography];
        "Spiral", "" => [Spiral];
        "Ripple", "" => [Ripple];
        "Beam", "Method" => [BeamModulation, Beam];
        "Scanlines", "" => [Scanlines];
    }
    "Typography" {
        "ASCII", "Style" => [Ascii, EdgeAscii, DenseAscii, AsciiBlocks, AsciiStrokes, Structure, Digits, Binary, Katakana, Geometric, Shades, Cards, MatrixRain, CustomAscii];
        "Braille", "" => [Braille];
        "Retro type", "Character set" => [Petscii, Teletext];
        "Typewriter", "Style" => [Typewriter, Text];
        "Type Halftone", "" => [TypeHalftone];
    }
    "Experimental" {
        "Flow field", "" => [Flow];
        "Mosaic", "Shape" => [MosaicRound, MosaicBrick, MosaicDiamond, MosaicSquare];
        "Generative", "Method" => [Reaction, Cellular, Voronoi, Truchet, Maze, GlyphCircuit, Topographic];
        "Custom screen", "" => [ThresholdMap];
    }
};

pub(super) fn hint(a: Algorithm) -> &'static str {
    match a {
        FloydSteinberg => "Shares each pixel’s rounding error with four neighbours.",
        FastFloyd => "Spreads error to three neighbours, giving less to the diagonal.",
        SkipNeighbours => "Sends rounding error to four pixels at a distance you can adjust.",
        Dispersed => "Splits rounding error equally between the pixels to the right and below.",
        Atkinson => "Shares 75% of the rounding error with six neighbours for higher contrast.",
        Jarvis => "Spreads error across twelve pixels in three rows for smooth gradients.",
        Stucki => "Uses Jarvis’s twelve neighbours with more weight on the closest ones.",
        Sierra => "Spreads rounding error over ten pixels, tapering to three in the last row.",
        SierraLite => "Sends half the error ahead and splits the rest between two pixels below.",
        SierraTwoRow => "Spreads rounding error over seven pixels in the current row and the next.",
        Burkes => "Uses the first two rows of Stucki to spread rounding error over seven pixels.",
        Horizontal => "Passes rounding error along each row, creating horizontal streaks.",
        Vertical => "Passes rounding error down each column, creating vertical streaks.",
        GridDiffusion => "Combines horizontal and vertical diffusion passes to form a grid.",
        Circuit => "Reverses the sign of the error in two directions to form angular traces.",
        Tilt => "Sends opposite corrections to the right and lower left for a diagonal slant.",
        RowWaves => "Shifts the Floyd–Steinberg threshold in horizontal waves that bend with tone.",
        ColumnWaves => {
            "Shifts the Floyd–Steinberg threshold in vertical waves that bend with tone."
        }
        ToneBands => "Adds diagonal ripples to Floyd–Steinberg in alternating bands of brightness.",

        Bayer4 => "Repeats a 4×4 threshold grid to form a fine checkerboard in the midtones.",
        Bayer2 => "Repeats a 2×2 threshold grid for bold steps between tones.",
        Bayer8 => "Uses an 8×8 threshold grid for finer steps in gradients.",
        BayerHorizontal => "Repeats Bayer thresholds in a grid four pixels wide and two high.",
        BayerVertical => "Repeats Bayer thresholds in a grid two pixels wide and four high.",
        Clustered => "Fills each 6×6 tile from the centre out to form compact dots.",
        CrossSquare => "Alternates the direction of fine stripes in neighbouring squares.",
        Plus => "Builds tone from five staggered sets of dots on a 5×5 grid.",
        Star => "Pairs dots diagonally in a 4×4 tile to form small stars.",
        Knit => "Interlocks clusters of dots in a repeating 8×8 knit pattern.",
        Stitch => "Staggers short vertical runs of pixels like stitches.",
        HorizontalStitch => "Fills short rows of pixels from either end to form stitches.",
        Weave => "Offsets short runs of pixels in a 4×4 tile to suggest woven threads.",
        FineWeave => "Shifts the threshold slightly from row to row for a fine woven grain.",
        BiThread => "Alternates pairs of dotted columns to form parallel threads.",
        GridPattern => "Grows a small cross from the centre of each 4×4 tile.",
        RektBlock => "Switches groups of pixels at the same threshold to form small blocks.",
        Serpentine => "Shifts half of an 8×8 knit pattern to make the rows wind.",
        Clock => "Fills a 4×4 tile in a spiral from the centre out.",
        Cyber => "Uses four thresholds to build a tight 2×2 checkerboard.",
        Bytewav => "Switches horizontal pairs of pixels together in alternating rows.",

        Circle => "Grows circular dots from the centre of each cell until they touch.",
        Dots45 => "Round dots square off and meet in a checkerboard at 50% coverage.",
        Diamond => "Grows diamonds from each cell centre until their tips meet.",
        Square => "Fills each cell with a square that grows evenly on all sides.",
        Ellipse => "Stretches dots into ovals so they join into chains in the midtones.",
        Gooey => "Blends neighbouring dots so they merge along smooth curves.",
        GrainyDots => "Mixes blue noise into a halftone screen to roughen the edges of the dots.",
        Lines45 => "Varies the width of parallel lines with tone, starting at 45°.",
        LinesFlat => "Varies the width of parallel lines with tone, starting at 0°.",
        Crosshatch => "Builds tone by thickening crossed lines around their intersections.",
        Rings => "Thickens a hollow ring inside each cell as coverage increases.",
        RoundDot => "Uses distance from each cell centre to size round print dots.",
        SquareDot => "Sizes square dots by the larger distance along the two cell axes.",
        DiamondDot => "Adds distances along both cell axes to form diamond dots.",
        EllipseDot => "Weights distance along one axis more heavily to form oval print dots.",
        ScreenLine => "Sets the width of parallel ink lines from the local tone.",
        ScreenCrosshatch => "Widens two perpendicular sets of lines equally as coverage increases.",

        BlueNoise => "Spaces dots apart with a blue noise threshold map to reduce clumping.",
        Stochastic => "Repeats a 64×64 blue noise screen with adjustable scale and dot gain.",
        Static => "Gives each pixel a random threshold for a speckled texture.",
        GrainTouch => "Grows rough ink droplets that merge and leave pinholes in the shadows.",
        Xerox => "Mixes fine and coarse noise to mimic clumps of photocopier toner.",
        XeroxGrain => "Applies a tone curve and a single cutoff for stark photocopy contrast.",

        Mezzotint => "Layers fine speckles over winding patches of noise for a pitted texture.",
        Burin => "Makes parallel strokes drift and swell like cuts from an engraving tool.",
        Hatch => "Turns hatch lines to follow local changes in brightness.",
        VariableHatch => "Repeats a 4×4 threshold grid to build short, broken hatches.",
        Bitslash => "Repeats a 4×4 threshold grid to form diagonal slashes.",
        EtchedCross => "Turns two crossing sets of lines to follow changes in brightness.",
        Woodcut => "Follows changes in tone with broad, uneven cuts that taper at the ends.",
        Stipple => "Grows dots around scattered points, with size set by the local tone.",

        Wave => "Bends parallel bands according to the smoothed brightness of the image.",
        LineWarp => "Shifts each point on a horizontal line up or down with brightness.",
        Contour => "Traces bands of equal brightness across a smoothed copy of the image.",
        Topography => "Adds a gentle slope to the brightness so contours cross flat areas too.",
        Spiral => "Bends the arms of a spiral as the local brightness changes.",
        Ripple => "Bends concentric rings around changes in brightness.",
        BeamModulation => "Bends and thickens scan lines according to the tones along each line.",
        Beam => "Samples the centre of each band to shift the stripes along it.",
        Scanlines => "Fills alternate rows first using a repeating 4×4 threshold grid.",

        Ascii => "Matches each cell’s tone to the ink coverage of an ASCII character.",
        EdgeAscii => "Traces strong edges with dashes, bars and slashes over ASCII shading.",
        DenseAscii => "Uses a larger set of ASCII characters for finer steps between tones.",
        AsciiBlocks => "Builds tone from 5×5 dot patterns that grow into solid blocks.",
        AsciiStrokes => "Matches each cell’s tone to strokes, crosses and boxes on a 5×5 grid.",
        Structure => "Matches ASCII characters to both the tone and the shapes inside each cell.",
        Digits => "Chooses digits by how much ink they cover in each cell.",
        Binary => "Uses spaces, zeros and ones to represent three levels of tone.",
        Katakana => "Matches each cell’s tone to the ink coverage of a katakana character.",
        Geometric => "Builds tone from hollow and filled circles, diamonds and squares.",
        Shades => "Maps tone to five steps from a blank cell to a solid block.",
        Cards => "Builds tone from outlined and filled playing card suits.",
        MatrixRain => "Uses brightness to reveal vertical trails of mirrored katakana and digits.",
        CustomAscii => "Maps tone to your characters by ink coverage or typing order.",
        Braille => "Samples eight regions per cell to switch dots on or off in a 2×4 grid.",
        Petscii => "Matches local shapes to block and line symbols or their inverse forms.",
        Teletext => "Samples each cell in two columns of small rectangular blocks.",
        Typewriter => "Overprints characters to build up ink, with uneven strikes and ribbon wear.",
        Text => "Samples each cell’s centre to choose one of ten fixed 5×7 symbols.",
        TypeHalftone => "Repeats your text and varies each letter’s size with the local tone.",

        Flow => "Bends parallel lines with two scales of noise to create flowing bands.",
        MosaicRound => "Uses each tile’s average tone to size a light or dark circle.",
        MosaicBrick => "Staggers rows of circles by half a tile and sizes them by average tone.",
        MosaicDiamond => "Uses each tile’s average tone to size a light or dark diamond.",
        MosaicSquare => "Uses each tile’s average tone to size a light or dark square.",
        Reaction => "Simulates reaction and diffusion to grow an organic threshold pattern.",
        Cellular => "Builds a repeating threshold pattern row by row with the Rule 30 automaton.",
        Voronoi => "Draws borders where the two nearest scattered points are equally far away.",
        Truchet => "Joins quarter circles into winding paths whose width follows the tone.",
        Maze => "Uses local edges to orient diagonal strokes and tone to set their width.",
        GlyphCircuit => "Connects neighbouring dithered cells with horizontal and vertical traces.",
        Topographic => "Joins arcs and straight lines where the image crosses each tone level.",
        ThresholdMap => "Tiles a greyscale image to set the threshold at each position.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_algorithm_has_one_reachable_tile() {
        let mut seen = HashSet::new();
        let mut sections = HashSet::new();
        for section in TILES.chunk_by(|a, b| a.section == b.section) {
            assert!(sections.insert(section[0].section));
            for tile in section {
                assert_eq!(tile.selector.is_empty(), tile.members.len() == 1);
                for &a in tile.members {
                    assert!(seen.insert(a), "{a:?}");
                    assert!(!hint(a).trim().is_empty(), "{a:?}");
                    assert_eq!(tile_for(a).key(), tile.key());
                    assert_eq!(tile.selected(a, None), a);
                    let other = if tile.key() == Ascii { Jarvis } else { Ascii };
                    assert_eq!(tile.selected(other, Some(a)), a);
                    assert_eq!(tile.selected(other, Some(other)), tile.key());
                }
            }
        }
        assert_eq!(seen, Algorithm::ALL.iter().copied().collect());
    }
}
