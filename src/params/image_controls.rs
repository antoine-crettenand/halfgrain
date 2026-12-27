use super::{Mode, Params, bounded};

pub struct ImageControl {
    pub label: &'static str,
    pub unit: &'static str,
    pub help: &'static str,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub default: f64,
    colour_only: bool,
    read: fn(&Params) -> f64,
    field: fn(&mut Params) -> &mut f64,
}

impl ImageControl {
    pub fn applies(&self, mode: Mode) -> bool {
        !self.colour_only || mode != Mode::Tonal
    }

    pub fn get(&self, p: &Params) -> f64 {
        (self.read)(p)
    }

    pub fn value<'a>(&self, p: &'a mut Params) -> &'a mut f64 {
        (self.field)(p)
    }

    pub(crate) fn effective(&self, p: &Params) -> f64 {
        if self.applies(p.mode) {
            self.get(p)
        } else {
            self.default
        }
    }

    pub fn modified(&self, p: &Params) -> bool {
        self.effective(p) != self.default
    }

    pub(super) fn sanitise(&self, p: &mut Params) {
        let v = self.value(p);
        *v = bounded(*v, self.min, self.max, self.default);
    }
}

pub const HUE: ImageControl = ImageControl {
    label: "Hue",
    unit: "°",
    help: "Rotate source colours before dithering. Fixed palette inks stay unchanged.",
    min: -180.,
    max: 180.,
    step: 1.,
    default: 0.,
    colour_only: true,
    read: |p| p.hue,
    field: |p| &mut p.hue,
};

pub const SATURATION: ImageControl = ImageControl {
    label: "Saturation",
    unit: "%",
    help: "Adjust source colour intensity before dithering. At −100 the source is grey.",
    min: -100.,
    max: 100.,
    step: 1.,
    default: 0.,
    colour_only: true,
    read: |p| p.saturation,
    field: |p| &mut p.saturation,
};

pub const BLUR: ImageControl = ImageControl {
    label: "Blur",
    unit: "%",
    help: "Softens the picture before dithering.",
    min: 0.,
    max: 100.,
    step: 1.,
    default: 0.,
    colour_only: false,
    read: |p| p.blur,
    field: |p| &mut p.blur,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_controls_keep_fractional_values_and_bound_invalid_input() {
        for (control, low, high) in [
            (HUE, -180., 180.),
            (SATURATION, -100., 100.),
            (BLUR, 0., 100.),
        ] {
            let mut p = Params::default();
            assert_eq!(control.get(&p), 0.);
            assert_eq!(control.step, 1.);
            for (input, expected) in [
                (low - 1., low),
                (high + 1., high),
                (7.5, 7.5),
                (f64::NAN, 0.),
            ] {
                *control.value(&mut p) = input;
                p = p.sanitised();
                assert_eq!(control.get(&p), expected, "{}", control.label);
            }
        }
    }
}
