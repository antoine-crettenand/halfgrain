use crate::engine::effects::{Effect, EffectKind, Field};
use crate::params::Params;
use crate::params::image_controls::{BLUR, HUE, SATURATION};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Property {
    Size,
    Pixel,
    Angle,
    Depth,
    Bleed,
    Hue,
    Saturation,
    Black,
    Mid,
    White,
    Sharpen,
    Noise,
    Blur,
    Spread,
    Gain,
    Drift,
    Motion,
    RemainingMotion,
    Effect {
        id: u32,
        kind: EffectKind,
        field: Field,
    },
}

impl Property {
    pub const BASIC: [Property; 18] = [
        Property::Size,
        Property::Pixel,
        Property::Angle,
        Property::Depth,
        Property::Bleed,
        Property::Hue,
        Property::Saturation,
        Property::Black,
        Property::Mid,
        Property::White,
        Property::Sharpen,
        Property::Noise,
        Property::Blur,
        Property::Spread,
        Property::Gain,
        Property::Drift,
        Property::Motion,
        Property::RemainingMotion,
    ];

    pub fn effect(effect: &Effect, field: Field) -> Self {
        // Channel shift is an in-place mode of Slice shift with the same controls.
        let kind = match effect.kind {
            EffectKind::Split => EffectKind::Slices,
            kind => kind,
        };
        Self::Effect {
            id: effect.id,
            kind,
            field,
        }
    }

    pub fn label(self, p: &Params) -> String {
        let name = match self {
            Self::Size if p.algorithm.is_fine() => "Pattern size",
            Self::Size => "Pixel size",
            Self::Pixel if !p.algorithm.is_fine() => "Pixel size (inactive)",
            Self::Pixel => "Pixel size",
            Self::Angle => "Angle",
            Self::Depth => "Depth",
            Self::Bleed => "Bleed",
            Self::Hue => HUE.label,
            Self::Saturation => SATURATION.label,
            Self::Black => "Black point",
            Self::Mid => "Midtone",
            Self::White => "White point",
            Self::Sharpen => "Sharpen",
            Self::Noise => "Noise",
            Self::Blur => BLUR.label,
            Self::Spread => "Spread",
            Self::Gain => "Ink gain",
            Self::Drift => "Ink drift",
            Self::Motion if p.temporal.inks.filtered(p.mode) => "Selected strength",
            Self::Motion => "Motion strength",
            Self::RemainingMotion => "Remaining strength",
            Self::Effect { field, .. } => {
                return match p.effects.iter().find(|e| Self::effect(e, field) == self) {
                    Some(e) => {
                        let i = Field::ALL.iter().position(|f| *f == field).unwrap_or(0);
                        let slider = e.kind.controls()[i].as_ref().map_or("", |c| c.label);
                        format!("{} · {slider}", e.kind.label())
                    }
                    None => "Removed effect".into(),
                };
            }
        };
        name.into()
    }

    pub fn range(self) -> Option<std::ops::RangeInclusive<f64>> {
        Some(match self {
            Self::Size | Self::Pixel => 1.0..=25.,
            Self::Angle => -360.0..=360.,
            Self::Depth | Self::Noise => -100.0..=100.,
            Self::Hue => HUE.min..=HUE.max,
            Self::Saturation => SATURATION.min..=SATURATION.max,
            Self::Blur => BLUR.min..=BLUR.max,
            Self::Black => 0.0..=247.,
            Self::Mid => 0.0..=255.,
            Self::White => 8.0..=255.,
            Self::Effect { id, kind, field } => {
                if id == 0 || kind == EffectKind::Split {
                    return None;
                }
                let i = Field::ALL.iter().position(|f| *f == field)?;
                let controls = kind.controls();
                let control = controls[i].as_ref()?;
                control.min..=control.max
            }
            Self::Bleed
            | Self::Sharpen
            | Self::Spread
            | Self::Gain
            | Self::Drift
            | Self::Motion
            | Self::RemainingMotion => 0.0..=100.,
        })
    }

    pub fn get(self, p: &Params) -> Option<f64> {
        Some(match self {
            Self::Size => p.size,
            Self::Pixel => p.pixel,
            Self::Angle => p.angle,
            Self::Depth => p.depth,
            Self::Bleed => p.bleed,
            Self::Hue => HUE.get(p),
            Self::Saturation => SATURATION.get(p),
            Self::Black => p.black,
            Self::Mid => p.mid,
            Self::White => p.white,
            Self::Sharpen => p.sharpen,
            Self::Noise => p.noise,
            Self::Blur => BLUR.get(p),
            Self::Spread => p.spread,
            Self::Gain => p.print.gain,
            Self::Drift => p.print.drift,
            Self::Motion => p.temporal.amount,
            Self::RemainingMotion => p.temporal.other.amount,
            Self::Effect { field, .. } => p
                .effects
                .iter()
                .find(|e| Self::effect(e, field) == self)?
                .get(field),
        })
    }

    pub(super) fn set(self, p: &mut Params, v: f64) {
        let slot = match self {
            Self::Size => &mut p.size,
            Self::Pixel => &mut p.pixel,
            Self::Angle => &mut p.angle,
            Self::Depth => &mut p.depth,
            Self::Bleed => &mut p.bleed,
            Self::Hue => HUE.value(p),
            Self::Saturation => SATURATION.value(p),
            Self::Black => &mut p.black,
            Self::Mid => &mut p.mid,
            Self::White => &mut p.white,
            Self::Sharpen => &mut p.sharpen,
            Self::Noise => &mut p.noise,
            Self::Blur => BLUR.value(p),
            Self::Spread => &mut p.spread,
            Self::Gain => &mut p.print.gain,
            Self::Drift => &mut p.print.drift,
            Self::Motion => &mut p.temporal.amount,
            Self::RemainingMotion => &mut p.temporal.other.amount,
            Self::Effect { field, .. } => match p
                .effects
                .iter_mut()
                .find(|e| Self::effect(e, field) == self)
            {
                Some(e) => e.get_mut(field),
                None => return,
            },
        };
        *slot = v;
    }
}
