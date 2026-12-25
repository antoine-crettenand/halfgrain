use super::*;
use halfgrain::{
    engine::{gamut_map, oklch},
    inks,
    params::Rgb,
};

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Lab {
    #[serde(skip)]
    pub(super) open: bool,
    #[serde(skip)]
    pub(super) picking: bool,
    anchor: Rgb,
    other: Rgb,
    harmony: usize,
    count: usize,
    hue: f64,
    light: f64,
    dark: f64,
    chroma: f64,
    inks: [Rgb; 3],
    opacity: [f64; 3],
    paper: Rgb,
    mixing: bool,
    #[serde(skip)]
    draft: Vec<Rgb>,
}
impl Default for Lab {
    fn default() -> Self {
        Self {
            open: false,
            picking: false,
            anchor: [40, 86, 165],
            other: [252, 172, 64],
            harmony: 2,
            count: 5,
            hue: 0.,
            light: 96.,
            dark: 18.,
            chroma: 14.,
            inks: [[0, 149, 220], [219, 38, 93], [252, 195, 45]],
            opacity: [88.; 3],
            paper: [247, 243, 224],
            mixing: false,
            draft: vec![],
        }
    }
}
const HARMONIES: [&str; 7] = [
    "Monochrome",
    "Complementary",
    "Analogous",
    "Split complementary",
    "Triadic",
    "Duotone",
    "Temperature",
];
impl Lab {
    pub(super) fn restore(mut self) -> Self {
        if self.harmony >= HARMONIES.len() {
            self.harmony = Self::default().harmony;
        }
        self.count = self.count.clamp(2, 64);
        self.hue = self.hue.clamp(-180., 180.);
        self.chroma = self.chroma.clamp(0., 40.);
        self.dark = self.dark.clamp(0., 100.);
        self.light = self.light.clamp(0., 100.);
        self.opacity = self.opacity.map(|v| v.clamp(0., 100.));
        self
    }

    fn generate(&self, locked: &[Rgb]) -> Vec<Rgb> {
        let hue = oklch(self.anchor)[2] + self.hue;
        let (a, b) = (oklch(self.anchor), oklch(self.other));
        let mut out: Vec<_> = (0..self.count)
            .map(|i| {
                let t = i as f64 / (self.count - 1) as f64;
                let l = (self.dark + (self.light - self.dark) * t) * 0.01;
                let c = self.chroma * 0.01;
                let h = match self.harmony {
                    0 => hue,
                    1 => hue + 180. * (i % 2) as f64,
                    2 => hue + (t - 0.5) * 90.,
                    3 => hue + [0., 150., 210.][i % 3],
                    4 => hue + 120. * (i % 3) as f64,
                    5 => {
                        return gamut_map(
                            a[0] + (b[0] - a[0]) * t,
                            a[1] + (b[1] - a[1]) * t,
                            a[2] + ((b[2] - a[2] + 180.).rem_euclid(360.) - 180.) * t,
                        );
                    }
                    _ => 250. + 165. * t + self.hue,
                };
                gamut_map(l, c, h)
            })
            .collect();
        for (i, &ink) in locked.iter().take(out.len()).enumerate() {
            out[i] = ink;
        }
        out
    }
    fn mixes(&self) -> Vec<Rgb> {
        (0..8)
            .map(|mask| {
                std::array::from_fn(|k| {
                    let mut light = self.paper[k] as f64;
                    for (i, ink) in self.inks.iter().enumerate() {
                        if mask & (1 << i) != 0 {
                            light *= 1. - self.opacity[i] * 0.01 * (1. - ink[k] as f64 / 255.);
                        }
                    }
                    light.round() as u8
                })
            })
            .collect()
    }
}
fn strip(ui: &mut Ui, colours: &[Rgb], height: f32) {
    if colours.is_empty() {
        return;
    }
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let x = |i: usize| rect.left() + rect.width() * i as f32 / colours.len() as f32;
    for (i, &c) in colours.iter().enumerate() {
        let area = Rect::from_min_max(pos2(x(i), rect.top()), pos2(x(i + 1), rect.bottom()));
        ui.painter()
            .rect_filled(area, 0., Color32::from_rgb(c[0], c[1], c[2]));
        if r.hover_pos().is_some_and(|p| area.contains(p)) {
            let [l, ch, h] = oklch(c);
            r.clone().on_hover_text(format!(
                "#{}  ·  RGB {} {} {}\nOKLCH {:.1}% {:.3} {:.0}°",
                hex(c),
                c[0],
                c[1],
                c[2],
                100. * l,
                ch,
                h
            ));
        }
    }
}
impl App {
    pub(super) fn lab_ui(&mut self, ctx: &egui::Context) {
        let lab = &mut self.lab;
        let mut open = lab.open;
        let mut apply = None;
        egui::Window::new("Colour laboratory")
            .open(&mut open)
            .default_width(344.)
            .resizable(false)
            .vscroll(true)
            .show(ctx, |ui| {
                lab.draft_controls(ui, &self.store.active.params.locked);
                strip(ui, &lab.draft, 54.);
                if ui
                    .add_sized(
                        [ui.available_width(), 26.],
                        egui::Button::new("Apply as indexed palette"),
                    )
                    .clicked()
                {
                    apply = Some(lab.draft.clone());
                }
                ui.separator();
                let current: Vec<_> = self
                    .store
                    .active
                    .params
                    .palette
                    .as_ref()
                    .or(self.extracted.as_ref())
                    .filter(|_| self.store.active.params.mode == Mode::Indexed)
                    .into_iter()
                    .flatten()
                    .filter(|s| !s.off && s.merged.is_none())
                    .map(|s| s.print)
                    .collect();
                if !current.is_empty() {
                    ui.small("Current palette");
                    strip(ui, &current, 24.);
                }
                ui.horizontal(|ui| {
                    if ui.button("Import…").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter(
                                "Palette",
                                &["ase", "gpl", "pal", "hex", "txt", "json", "png"],
                            )
                            .pick_file()
                    {
                        match inks::load(&path) {
                            Ok(v) => apply = Some(v),
                            Err(e) => self.status = e.to_string(),
                        }
                    }
                    for (name, values) in [("Save draft…", &lab.draft), ("Save current…", &current)]
                    {
                        if ui
                            .add_enabled(!values.is_empty(), egui::Button::new(name))
                            .clicked()
                            && let Some(path) = rfd::FileDialog::new()
                                .add_filter("Palette", &["ase", "gpl", "pal", "hex", "json", "png"])
                                .set_file_name("inks.ase")
                                .save_file()
                        {
                            self.status = inks::save(&path, values).map_or_else(
                                |e| e.to_string(),
                                |_| format!("Saved {}", path.display()),
                            );
                        }
                    }
                });
            });
        lab.open = open;
        if !open || lab.mixing || lab.harmony == 6 {
            lab.picking = false;
        }
        if let Some(c) = apply {
            self.choose_palette(Some(c.into_iter().map(Swatch::new).collect()));
        }
    }
}
impl Lab {
    fn draft_controls(&mut self, ui: &mut Ui, locked: &[Rgb]) {
        segments(
            ui,
            &mut self.mixing,
            &[(false, "Palette"), (true, "Overprint")],
        );
        if self.mixing {
            ui.horizontal(|ui| {
                ui.label("Paper");
                super::picker::button(ui, &mut self.paper);
            });
            for i in 0..3 {
                ink(
                    ui,
                    ["A", "B", "C"][i],
                    &mut self.inks[i],
                    &mut self.opacity[i],
                );
            }
            ui.small("Paper · A · B · AB · C · AC · BC · ABC");
            self.draft = self.mixes();
        } else {
            egui::ComboBox::from_id_salt("harmony")
                .width(ui.available_width())
                .selected_text(HARMONIES[self.harmony])
                .show_ui(ui, |ui| {
                    for (i, h) in HARMONIES.iter().enumerate() {
                        ui.selectable_value(&mut self.harmony, i, *h);
                    }
                });
            ui.horizontal(|ui| {
                if self.harmony != 6 {
                    super::picker::button(ui, &mut self.anchor);
                    if ui
                        .selectable_label(self.picking, "Pick from canvas")
                        .clicked()
                    {
                        self.picking = !self.picking;
                    }
                }
                if self.harmony == 5 {
                    super::picker::button(ui, &mut self.other);
                }
            });
            let min = locked.len().max(2);
            self.count = self.count.max(min);
            int_slider(ui, "Colours", &mut self.count, min..=64, 5.max(min));
            if self.harmony != 5 {
                slider(ui, "Hue rotation", &mut self.hue, -180.0..=180., 1., 0.);
                slider(ui, "Chroma", &mut self.chroma, 0.0..=40., 1., 14.);
                slider(ui, "Dark end", &mut self.dark, 0.0..=100., 1., 18.);
                slider(ui, "Light end", &mut self.light, 0.0..=100., 1., 96.);
            }
            if !locked.is_empty() {
                ui.small(format!("{} locked inks retained", locked.len()));
            }
            self.draft = self.generate(locked);
        }
    }
    pub(super) fn sample(&mut self, c: Rgb) {
        self.anchor = c;
        self.picking = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harmony_palettes_respect_locked_inks_and_duotone_endpoints() {
        let locked = [[19, 37, 44], [208, 128, 111]];
        for (harmony, name) in HARMONIES.iter().enumerate() {
            let lab = Lab {
                harmony,
                ..Default::default()
            };
            let inks = lab.generate(&locked);
            assert_eq!(inks.len(), lab.count);
            assert_eq!(&inks[..2], &locked);
            if *name == "Duotone" {
                let ramp = lab.generate(&[]);
                assert_eq!(ramp[0], lab.anchor);
                assert_eq!(ramp.last(), Some(&lab.other));
            }
        }
    }
}
