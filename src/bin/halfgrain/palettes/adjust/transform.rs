use halfgrain::{
    engine::{gamut_map, oklch},
    params::Rgb,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Harmony {
    #[default]
    Original,
    Analogous,
    Complementary,
    SplitComplementary,
    Triadic,
    Monochromatic,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Settings {
    pub harmony: Harmony,
    pub amount: f64,
    pub hue: f64,
    pub saturation: f64,
    pub temperature: f64,
    pub contrast: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            harmony: Harmony::Original,
            amount: 100.,
            hue: 0.,
            saturation: 0.,
            temperature: 0.,
            contrast: 0.,
        }
    }
}

struct Tone {
    original: [f64; 3],
    hue: f64,
    locked: bool,
}

impl Tone {
    fn new(original: [f64; 3], locked: bool) -> Self {
        Self {
            original,
            hue: original[2],
            locked,
        }
    }

    fn chromatic(&self) -> bool {
        self.original[1] > 0.001
    }
}

impl Settings {
    pub(super) fn apply(&self, colours: &[(Rgb, bool)]) -> Vec<Rgb> {
        let mut tones: Vec<_> = colours
            .iter()
            .map(|&(rgb, locked)| Tone::new(oklch(rgb), locked))
            .collect();
        if self.harmony != Harmony::Original && self.amount > 0. {
            self.harmony.align(&mut tones, self.amount * 0.01);
        }
        tones
            .into_iter()
            .zip(colours)
            .map(|(tone, &(rgb, _))| self.grade(rgb, tone))
            .collect()
    }

    fn grade(&self, ink: Rgb, tone: Tone) -> Rgb {
        if tone.locked {
            return ink;
        }
        let [l, c, h] = tone.original;
        let d = l - 0.5;
        // Taper positive contrast towards the endpoints to keep adjacent tones distinct.
        let taper = if self.contrast > 0. {
            1. - 2. * d.abs()
        } else {
            1.
        };
        let lightness = l + self.contrast * 0.01 * d * taper;
        if ink == [ink[0]; 3] {
            return if lightness == l {
                ink
            } else {
                gamut_map(lightness, 0., 0.)
            };
        }
        let hue = tone.hue + self.hue;
        // Remapping an unchanged colour on the gamut boundary can lose chroma.
        if lightness == l && self.saturation == 0. && self.temperature == 0. && arc(h, hue) == 0. {
            return ink;
        }
        // Add a warm or cool tint along the 65° axis in OKLab, scaled by the ink's chroma.
        let (y, x) = hue.to_radians().sin_cos();
        let (warm_y, warm_x) = 65_f64.to_radians().sin_cos();
        let tint = self.temperature * 0.006;
        let (a, b) = (x + tint * warm_x, y + tint * warm_y);
        let chroma = c * a.hypot(b) * (1. + self.saturation * 0.01);
        gamut_map(lightness, chroma, b.atan2(a).to_degrees())
    }
}

fn arc(from: f64, to: f64) -> f64 {
    (to - from + 180.).rem_euclid(360.) - 180.
}

fn anchor_hue(tones: &[Tone]) -> Option<f64> {
    // The strongest neighbourhood wins. A locked hue takes priority over editable hues.
    let chromatic = tones.iter().filter(|t| t.chromatic());
    let locked = chromatic.clone().any(|t| t.locked);
    let candidates = chromatic.filter(|t| t.locked == locked);
    let strength = |h: f64| {
        candidates
            .clone()
            .map(|t| t.original[1] * (1. - arc(h, t.hue).abs() / 60.).max(0.))
            .sum::<f64>()
    };
    candidates
        .clone()
        .map(|t| (strength(t.hue), t.hue))
        .max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .map(|(_, hue)| hue)
}

impl Harmony {
    fn align(self, tones: &mut [Tone], amount: f64) {
        let Some(anchor) = anchor_hue(tones) else {
            return;
        };
        let angle = match self {
            Self::Original => return,
            Self::Monochromatic | Self::Analogous => {
                for tone in tones.iter_mut().filter(|t| t.chromatic() && !t.locked) {
                    let offset = if self == Self::Analogous {
                        30. * (arc(anchor, tone.hue) / 60.).tanh()
                    } else {
                        0.
                    };
                    tone.hue += arc(tone.hue, anchor + offset) * amount;
                }
                return;
            }
            Self::Complementary => 180.,
            Self::SplitComplementary => 150.,
            Self::Triadic => 120.,
        };
        align_axes(tones, anchor, angle, amount);
    }
}

fn align_axes(tones: &mut [Tone], anchor: f64, angle: f64, amount: f64) {
    let furthest = tones
        .iter()
        .filter(|t| t.chromatic() && !t.locked)
        .map(|t| arc(anchor, t.hue))
        .max_by(|a, b| a.abs().total_cmp(&b.abs()))
        .unwrap_or_default();
    let step = angle.copysign(furthest);
    let axes = [anchor, anchor + step, anchor - step];
    let axes = &axes[..if angle == 180. { 2 } else { 3 }];
    let nearest = |h: f64| {
        axes.iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| arc(h, **a).abs().total_cmp(&arc(h, **b).abs()))
            .unwrap()
            .0
    };
    let mut occupied = [false; 3];
    let mut free = Vec::new();
    for tone in tones.iter_mut().filter(|t| t.chromatic()) {
        if tone.locked {
            occupied[nearest(tone.hue)] = true;
        } else {
            free.push(&mut tone.hue);
        }
    }
    // Reserve each missing axis before placing the remaining inks by proximity.
    for (i, &axis) in axes.iter().enumerate() {
        if occupied[i] {
            continue;
        }
        let Some((index, _)) = free
            .iter()
            .enumerate()
            .map(|(i, h)| (i, arc(**h, axis).abs()))
            .min_by(|a, b| a.1.total_cmp(&b.1))
        else {
            break;
        };
        let hue = free.swap_remove(index);
        *hue += arc(*hue, axis) * amount;
    }
    for hue in free {
        *hue += arc(*hue, axes[nearest(*hue)]) * amount;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Harmony::*;

    fn settings(harmony: Harmony) -> Settings {
        Settings {
            harmony,
            ..Settings::default()
        }
    }

    fn unlocked<const N: usize>(inks: [Rgb; N]) -> [(Rgb, bool); N] {
        inks.map(|rgb| (rgb, false))
    }

    #[test]
    fn original_and_zero_amount_leave_every_byte_untouched() {
        let inks = [[0, 0, 255], [255, 0, 0], [45, 70, 91], [255; 3]];
        assert_eq!(Settings::default().apply(&unlocked(inks)), inks);
        for harmony in [
            Analogous,
            Monochromatic,
            Triadic,
            SplitComplementary,
            Complementary,
        ] {
            let mut s = settings(harmony);
            s.amount = 0.;
            assert_eq!(s.apply(&unlocked(inks)), inks);
            s.hue = 60.;
            assert_ne!(s.apply(&unlocked(inks)), inks);
            assert_eq!(
                s.apply(&unlocked(inks)),
                Settings {
                    hue: 60.,
                    ..Default::default()
                }
                .apply(&unlocked(inks))
            );
        }
    }

    #[test]
    fn unchanged_hues_keep_the_source_rgb_even_at_the_edge_of_the_gamut() {
        let blue = [0, 0, 255];
        let single = [blue, [255; 3]];
        for harmony in [
            Monochromatic,
            Analogous,
            Complementary,
            SplitComplementary,
            Triadic,
        ] {
            assert_eq!(
                settings(harmony).apply(&unlocked(single)),
                single,
                "{harmony:?}"
            );
        }
        let pair = [blue, [140, 80, 46]];
        let analogous = settings(Analogous).apply(&unlocked(pair));
        assert_eq!(analogous[0], blue);
        assert_ne!(analogous[1], pair[1]);
    }

    #[test]
    fn analogous_follows_the_main_cluster_across_zero_and_uses_the_short_arc() {
        let original = [[0.4, 0.12, 358.], [0.6, 0.1, 8.], [0.5, 0.15, 170.]];
        let mut tones = original.map(|lch| Tone::new(lch, false));
        Analogous.align(&mut tones, 1.);
        assert_eq!(tones[0].hue, 358.);
        assert!((0. ..10.).contains(&arc(358., tones[1].hue)));
        assert!((28. ..30.).contains(&arc(358., tones[2].hue)));
        let mut tones = original.map(|lch| Tone::new(lch, false));
        Monochromatic.align(&mut tones, 0.5);
        assert_eq!(arc(358., tones[1].hue), 5.);
        assert_eq!(arc(358., tones[2].hue), 86.);
    }

    #[test]
    fn locked_hues_only_reserve_their_nearest_axes() {
        for (harmony, angle) in [(Triadic, 120.), (SplitComplementary, 150.)] {
            let mut tones = [
                Tone::new([0.6, 0.18, 10.], true),
                Tone::new([0.6, 0.12, 10. + angle], true),
                Tone::new([0.6, 0.11, 12.], false),
            ];
            harmony.align(&mut tones, 1.);
            assert_eq!(tones[0].hue, 10.);
            assert_eq!(tones[1].hue, 10. + angle);
            assert_eq!(arc(10., tones[2].hue), -angle);
        }
        let mut tones = [
            Tone::new([0.6, 0.18, 10.], true),
            Tone::new([0.6, 0.12, 15.], true),
            Tone::new([0.6, 0.11, 12.], false),
        ];
        Complementary.align(&mut tones, 0.5);
        assert_eq!(tones[2].hue, 101.);
    }

    #[test]
    fn a_locked_grey_neither_guides_nor_follows_the_harmony() {
        let grey = [150; 3];
        let colours = [[34, 96, 188], [219, 111, 58]];
        let settings = Settings {
            contrast: 60.,
            ..settings(Complementary)
        };
        let expected = settings.apply(&unlocked(colours));
        let result = settings.apply(&[(colours[0], false), (grey, true), (colours[1], false)]);
        assert_eq!(result, [expected[0], grey, expected[1]]);
    }

    #[test]
    fn narrow_palettes_keep_distinct_accents_and_ink_lightness() {
        let inks = [[52, 102, 144], [77, 136, 180], [135, 179, 194]];
        for (harmony, expected) in [
            (Complementary, [0., 180., 180.]),
            (SplitComplementary, [60., 150., 150.]),
            (Triadic, [120.; 3]),
            (Monochromatic, [0.; 3]),
        ] {
            let adjusted = settings(harmony).apply(&unlocked(inks));
            let mut hue = [0.; 3];
            for i in 0..3 {
                let [l, _, h] = oklch(adjusted[i]);
                assert!((l - oklch(inks[i])[0]).abs() < 0.003);
                hue[i] = h;
            }
            let mut gaps = [0, 1, 2].map(|i| arc(hue[i], hue[(i + 1) % 3]).abs());
            gaps.sort_by(f64::total_cmp);
            for (gap, target) in gaps.into_iter().zip(expected) {
                assert!((gap - target).abs() < 3., "{harmony:?} {gaps:?}");
            }
        }
    }

    #[test]
    fn grading_preserves_neutrals_and_tone_order() {
        let inks = [[0; 3], [40; 3], [170; 3], [255; 3]];
        let mut s = Settings {
            hue: 90.,
            temperature: 100.,
            saturation: 100.,
            ..settings(Triadic)
        };
        assert_eq!(s.apply(&unlocked(inks)), inks);
        s.contrast = 100.;
        let graded = s.apply(&unlocked(inks));
        assert!(graded[1] < inks[1] && graded[2] > inks[2]);
        assert!(graded.is_sorted());
        assert!(graded.iter().all(|c| *c == [c[0]; 3]));
    }
}
