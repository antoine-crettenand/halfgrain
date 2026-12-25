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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_algorithm_has_one_reachable_tile() {
        let mut seen = HashSet::new();
        let mut sections = HashSet::new();
        assert_eq!(TILES.len(), 41);
        for section in TILES.chunk_by(|a, b| a.section == b.section) {
            assert!(sections.insert(section[0].section));
            for tile in section {
                assert_eq!(tile.selector.is_empty(), tile.members.len() == 1);
                for &a in tile.members {
                    assert!(seen.insert(a), "{a:?}");
                    assert_eq!(tile_for(a).key(), tile.key());
                    assert_eq!(tile.selected(a, None), a);
                    let other = if tile.key() == Ascii { Jarvis } else { Ascii };
                    assert_eq!(tile.selected(other, Some(a)), a);
                    assert_eq!(tile.selected(other, Some(other)), tile.key());
                }
            }
        }
        assert_eq!(sections.len(), 8);
        assert_eq!(seen, Algorithm::ALL.iter().copied().collect());
    }
}
