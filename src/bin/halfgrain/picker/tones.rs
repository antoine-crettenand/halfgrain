use super::*;
use halfgrain::engine::{ChromaRamp, oklch};

const HUE_STEPS: usize = 124;
const LIGHTNESS_STEPS: usize = 44;

#[derive(Clone, Copy)]
struct Tone {
    lightness: f64,
    hue: f64,
    strength: f64,
}

impl Tone {
    fn from_rgb(colour: Rgb) -> Self {
        let [lightness, chroma, hue] = oklch(colour);
        let grey = colour == [colour[0]; 3];
        let limit = ChromaRamp::new(lightness, hue).max_chroma();
        Self {
            lightness: lightness.clamp(0., 1.),
            hue: if grey { 0. } else { hue },
            strength: if grey || limit == 0. {
                0.
            } else {
                (chroma / limit).min(1.)
            },
        }
    }

    fn field_strength(self) -> f64 {
        if self.strength == 0. {
            0.8
        } else {
            self.strength
        }
    }
}

pub(super) fn show(ui: &mut Ui, colour: &mut Rgb) {
    let id = ui.scope_id().with("tones");
    let mut tone = ui
        .data(|d| d.get_temp::<(Rgb, Tone)>(id))
        .filter(|(last, _)| last == colour)
        .map_or_else(|| Tone::from_rgb(*colour), |(_, tone)| tone);

    let (area, point) = pad(
        ui,
        88.,
        Some("Hue and lightness · Hold Shift to keep lightness"),
    );
    let (strip, strength) = pad(ui, 16., Some("Chroma · Grey to vivid"));
    let neutral = Rect::from_min_size(area.min, vec2(16., area.height()));
    let field = Rect::from_min_max(pos2(neutral.right() + 4., area.top()), area.max);
    if let Some(p) = point {
        if !ui.input(|i| i.modifiers.shift) {
            tone.lightness = 1. - f64::from(p.y);
        }
        let x = area.left() + p.x * area.width();
        if x < field.left() {
            tone.strength = 0.;
        } else {
            tone.hue = 360. * f64::from((x - field.left()) / field.width());
            tone.strength = tone.field_strength();
        }
    }
    if let Some(p) = strength {
        tone.strength = f64::from(p.x);
    }
    let ramp = ChromaRamp::new(tone.lightness, tone.hue);
    if point.is_some() || strength.is_some() {
        *colour = ramp.rgb(tone.strength);
    }
    ui.data_mut(|d| d.insert_temp(id, (*colour, tone)));

    let texture = field_texture(ui, tone.field_strength());
    let size = texture.resolution_vec2();
    let uv = |x: usize, y: usize| pos2((x as f32 + 0.5) / size.x, (y as f32 + 0.5) / size.y);
    let grey_uv = Rect::from_min_max(uv(0, 0), uv(0, LIGHTNESS_STEPS));
    let colour_uv = Rect::from_min_max(uv(1, 0), uv(HUE_STEPS + 1, LIGHTNESS_STEPS));
    ui.painter()
        .image(texture.id(), neutral, grey_uv, Color32::WHITE);
    ui.painter()
        .image(texture.id(), field, colour_uv, Color32::WHITE);
    gradient(ui, strip, 24, |x| [paint(ramp.rgb(f64::from(x))); 2]);
    let x = if tone.strength == 0. {
        neutral.center().x
    } else {
        egui::lerp(field.x_range(), (tone.hue / 360.) as f32)
    };
    marker(
        ui,
        pos2(x, egui::lerp(area.y_range(), 1. - tone.lightness as f32)),
    );
    marker(
        ui,
        pos2(
            egui::lerp(strip.x_range(), tone.strength as f32),
            strip.center().y,
        ),
    );
}

fn field_texture(ui: &Ui, strength: f64) -> TextureHandle {
    let id = egui::Id::unique("tone field");
    if let Some((last, texture)) = ui.data(|d| d.get_temp::<(f64, TextureHandle)>(id))
        && last == strength
    {
        return texture;
    }
    let size = [HUE_STEPS + 2, LIGHTNESS_STEPS + 1];
    let mut pixels = Vec::with_capacity(size[0] * size[1]);
    for y in 0..=LIGHTNESS_STEPS {
        let lightness = 1. - y as f64 / LIGHTNESS_STEPS as f64;
        pixels.push(paint(ChromaRamp::new(lightness, 0.).rgb(0.)));
        for x in 0..=HUE_STEPS {
            let hue = 360. * x as f64 / HUE_STEPS as f64;
            pixels.push(paint(ChromaRamp::new(lightness, hue).rgb(strength)));
        }
    }
    let image = egui::ColorImage::new(size, pixels);
    let texture = ui
        .ctx()
        .load_texture("Tones", image, TextureOptions::LINEAR);
    ui.data_mut(|d| d.insert_temp(id, (strength, texture.clone())));
    texture
}
