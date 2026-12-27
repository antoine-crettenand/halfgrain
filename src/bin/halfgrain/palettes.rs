use super::*;
use halfgrain::params::Rgb;

mod adjust;
mod pair;

#[derive(Default)]
pub(super) struct Palettes {
    pub(super) import_preview: Option<u64>,
    pub(super) adjustment: Option<adjust::Adjustment>,
    pub(super) sampling: Option<usize>,
    pub(super) saved: Library<Vec<Swatch>>,
    pub(super) name: Option<String>,
}

type Preset = (&'static str, &'static [u32]);
const COLLECTIONS: &[(&str, &[Preset])] = &[
    (
        "Electric nights",
        &[
            ("Lava lamp", &[0x051f39, 0x4a2480, 0xc53a9d, 0xff8e80]),
            ("Neon kana", &[0x13051d, 0xa60d6e, 0xff0000, 0x95c7bb]),
            ("Sunset mosaic", &[0x000000, 0x4c38e8, 0xff0468, 0xf29765]),
            ("Chiptune", &[0x001552, 0x5a00e0, 0xd35dff, 0x00fac8]),
            (
                "Rave tiles",
                &[0x000000, 0xff0084, 0x72ff00, 0xafc7d2, 0xcfe0e8],
            ),
            (
                "Heat diffusion",
                &[0x050504, 0x1d3e93, 0xb8299b, 0xff6630, 0xffc333, 0xbbdaef],
            ),
            ("Flamingo dot", &[0x000000, 0xec1799, 0xff9000, 0xffffff]),
            (
                "Tilt shift",
                &[0x1b1b1b, 0x7200ff, 0x00e4ff, 0xecc4c4, 0xffd3d3],
            ),
            ("Neon geometry", &[0x000000, 0x604498, 0xe78e2f, 0x47c1df]),
            ("Haze lines", &[0x0b0630, 0x6b1fb1, 0xcc3495, 0xf8e3c4]),
            (
                "Northern beam",
                &[0x000500, 0x03aa72, 0x11a4ab, 0xc17edb, 0xded9db],
            ),
            (
                "Midnight grain",
                &[
                    0x130208, 0x1f0510, 0x31051e, 0x460e2b, 0x7c183c, 0xd53c6a, 0xff8274,
                ],
            ),
        ],
    ),
    (
        "Small press",
        &[
            ("Carbon copy", &[0x1e2026, 0xeee6ce]),
            ("Cyanotype", &[0x092f54, 0xc1e8e7]),
            ("Oxide", &[0x72261c, 0xf8dfb0]),
            ("Newsprint", &[0x242325, 0x8f8b80, 0xebe9de]),
            ("Signal red", &[0x191827, 0xe53528, 0xfff2da]),
            ("Quayside", &[0x102e38, 0x488d86, 0xe7d6ac]),
            ("Night train", &[0x13152a, 0x48497e, 0xe68365, 0xf8deaf]),
            ("Botanical", &[0x192f25, 0x596a3e, 0xafae6d, 0xf2e7c6]),
        ],
    ),
    (
        "Paperbacks",
        &[
            (
                "Dusk comic",
                &[0x292831, 0x333f58, 0x4a7a96, 0xee8695, 0xfbbbad],
            ),
            ("Pulp cover", &[0x3e2007, 0x2864d1, 0xf24603, 0xfaedfc]),
            (
                "Retro dot",
                &[0x000000, 0x2a161c, 0x7d2819, 0x528363, 0xc67839, 0xfde194],
            ),
            ("Full house", &[0x181415, 0x002651, 0xff304f, 0xffffff]),
            (
                "Fresh ink dot",
                &[
                    0x362d23, 0x4b572f, 0xa33f35, 0x5c9288, 0xcf854b, 0xcab588, 0xeed5a5,
                ],
            ),
            (
                "Type poster",
                &[0x280c1b, 0xdd1f13, 0xfa690c, 0x39a7e6, 0x80c0b2, 0xf3f3f3],
            ),
            (
                "Oil dot",
                &[
                    0x271d1d, 0x3a292b, 0x604b37, 0x924a48, 0x4363a0, 0xb27059, 0xd6ad7d, 0xebdbca,
                ],
            ),
            (
                "Gallery grain",
                &[
                    0x0a0f24, 0x970a32, 0x50582d, 0x3473ea, 0xd8423a, 0xe59585, 0xead8b7,
                ],
            ),
        ],
    ),
    (
        "Summer radio",
        &[
            (
                "Tropicana",
                &[0x050504, 0x053d4f, 0xb8299b, 0xff6630, 0xffc333, 0x8eefb5],
            ),
            ("Coral code", &[0x00152d, 0xed6b7d, 0xe7c978]),
            ("Ice cream grain", &[0x7c3f58, 0xeb6b6f, 0xf9a875, 0xfff6d3]),
            ("Sea spray", &[0x1a1a1a, 0x29828a, 0x35e992, 0xd2e4e0]),
            ("Byte wave", &[0x361003, 0xdb30a9, 0x00baff]),
            (
                "Block party",
                &[0x000000, 0x002d0c, 0xff6800, 0x00e256, 0xffffff],
            ),
            ("Mint signal", &[0x242527, 0x3052ff, 0x33f9c8]),
            ("Broadcast", &[0x0a00b2, 0xff0000, 0xfffc00]),
        ],
    ),
    (
        "Old machines",
        &[
            ("1-bit Mac", &[0x2e3037, 0xebe5ce]),
            ("Brick phone", &[0x312b25, 0x43523d, 0x778d90, 0xc7f0d8]),
            ("Handheld", &[0x1b2a09, 0x0e450b, 0x496b22, 0x9a9e3f]),
            (
                "Home computer",
                &[
                    0x000000, 0x4e318d, 0x683f11, 0x736788, 0xb76954, 0x869d8d, 0xbbdd86, 0xffffff,
                ],
            ),
            ("Phosphor digits", &[0x242527, 0x33f9c8]),
            ("Green screen", &[0x242527, 0x04b100]),
            ("Blue scan", &[0x000000, 0x5b66de]),
            (
                "Binary signal",
                &[0x272222, 0x28638d, 0x6f5caf, 0x80a9d0, 0xa8ff00, 0xe9e9e9],
            ),
            ("Circuit board", &[0x040404, 0x084cff, 0x21ff0d, 0xffffff]),
            ("Digital rain", &[0x000000, 0x5a00ff, 0x0ad731, 0xd2ff00]),
            (
                "Glitch terminal",
                &[0x040404, 0x6300ff, 0xff0210, 0x9af03b, 0xffffff],
            ),
            ("Scanline", &[0x000000, 0x6af028, 0xe4e076, 0xffffff]),
        ],
    ),
    (
        "Darkroom",
        &[
            (
                "Archival",
                &[0x360f00, 0x4b2512, 0x674228, 0x93bcc8, 0xc5b38b, 0xdbdfe0],
            ),
            (
                "Gothic",
                &[
                    0x0e0e12, 0x1a1a24, 0x333346, 0x535373, 0x8080a4, 0xa6a6bf, 0xc1c1d2, 0xe6e6ec,
                ],
            ),
            ("Etching", &[0x252722, 0x86887b, 0xe49acc, 0xcfc8e4]),
            ("Pen and ink", &[0x252727, 0x663f84, 0x389199, 0xc6bcae]),
            ("Cold print", &[0x182022, 0x09597a, 0xffffff]),
            (
                "Blueprint strokes",
                &[0x0e153a, 0x3d5af1, 0x22d1ee, 0xffffff],
            ),
            ("Deep end", &[0x121212, 0x3b232e, 0x3150c4, 0x5cb4d5]),
            (
                "Clockwork",
                &[
                    0x2b1934, 0x442a31, 0x544f36, 0x764232, 0x58644f, 0x916f46, 0x6a8872, 0xbe7740,
                    0xab935e, 0xc0a87c,
                ],
            ),
            ("Gold shades", &[0x000000, 0x421738, 0xecc511, 0xffffff]),
            ("Honey knit", &[0x292b30, 0xcfab4a]),
            ("Hot coals", &[0x111112, 0xf97d33]),
            ("Furnace skip", &[0x000000, 0xe63e14, 0xffbe2a, 0xeee6e1]),
        ],
    ),
];

fn preset(values: &[u32]) -> Vec<Swatch> {
    values
        .iter()
        .map(|v| {
            let [_, r, g, b] = v.to_be_bytes();
            Swatch::new([r, g, b])
        })
        .collect()
}

pub(super) struct Collection {
    pub name: &'static str,
    pub palettes: Vec<(&'static str, Vec<Swatch>)>,
}

pub(super) fn collections() -> &'static [Collection] {
    static BUILT: std::sync::OnceLock<Vec<Collection>> = std::sync::OnceLock::new();
    BUILT.get_or_init(|| {
        COLLECTIONS
            .iter()
            .map(|&(name, palettes)| Collection {
                name,
                palettes: palettes
                    .iter()
                    .map(|&(name, values)| (name, preset(values)))
                    .collect(),
            })
            .collect()
    })
}

fn ink_status(ink: &Swatch, coverage: &[Coverage]) -> Option<String> {
    if ink.off {
        return Some("Disabled".into());
    }
    coverage
        .iter()
        .find(|c| c.plate.is_none() && c.ink == ink.print)
        .map(|c| format!("{:.1}% coverage", c.share * 100.))
}

enum InkAction {
    Edit(usize),
    Shortcut(usize, Modifiers),
    Toggle(usize),
    Remove(usize),
    Add,
}

fn ink_picker_id(index: usize) -> egui::Id {
    egui::Id::unique(("indexed picker", index))
}

fn ink_shortcuts(
    picker_open: bool,
    index: usize,
    selected: &[usize],
    off: bool,
    locked: bool,
    lock_count: usize,
) -> impl Iterator<Item = (&'static str, &'static str)> {
    let lock = match (locked, lock_count) {
        (true, _) => ("Unlock", "⌥ Click"),
        (false, 64..) => ("Lock limit reached", "64 inks"),
        _ => ("Lock", "⌥ Click"),
    };
    let merge = selected.iter().any(|&other| other != index);
    [
        Some((
            if picker_open {
                "Close picker"
            } else {
                "Edit colour"
            },
            "Click",
        )),
        Some((if off { "Enable" } else { "Disable" }, "Right-click")),
        Some(lock),
        Some((
            if selected.contains(&index) {
                "Deselect"
            } else {
                "Add to selection"
            },
            "⇧ Click",
        )),
        merge.then_some(("Merge here", "⌘ Click")),
        Some(("Remove", "⌥ Right-click")),
    ]
    .into_iter()
    .flatten()
}

impl App {
    pub(super) fn replace_palette(&mut self, palette: Option<Vec<Swatch>>) {
        let p = &mut self.store.active.params;
        p.palette = palette;
        p.recolour_reference = None;
        remap_ink_slots(p, |_| None);
    }

    pub(super) fn choose_palette(&mut self, pal: Option<Vec<Swatch>>) {
        self.set_colour_mode(Mode::Indexed);
        if self.animating_palette() {
            self.preview_palette(pal);
        } else {
            self.replace_palette(pal);
            self.store.active.params.disabled_inks.clear();
            self.store.active.params.ink_edits.clear();
        }
        self.selected.clear();
        self.workspace.hide_right = false;
    }
}

fn new_ink(pal: &[Swatch]) -> Swatch {
    let colour = (0..=255)
        .map(|v| [v; 3])
        .max_by_key(|c| {
            pal.iter()
                .map(|s| {
                    s.source
                        .iter()
                        .map(|v| u32::from(v.abs_diff(c[0])).pow(2))
                        .sum::<u32>()
                })
                .min()
        })
        .unwrap_or([128; 3]);
    Swatch::new(colour)
}

// All assignments refer to slots in the same palette, even while the split is off.
fn remap_ink_slots(p: &mut Params, remap: impl Fn(usize) -> Option<usize>) {
    p.temporal.inks.remap(Mode::Indexed, &remap);
    let [shadows, highlights] = &mut p.split.colours;
    for pair in [
        &mut p.ink_pair,
        &mut shadows.ink_pair,
        &mut highlights.ink_pair,
    ] {
        *pair = pair.and_then(|[dark, light]| {
            let slots = [remap(dark)?, remap(light)?];
            (slots[0] != slots[1]).then_some(slots)
        });
    }
}

fn remove_ink(pal: &mut Vec<Swatch>, index: usize, base: Option<&mut Params>) -> bool {
    let keep = |i: usize, s: &Swatch| i != index && s.merged != Some(index);
    if !pal
        .iter()
        .enumerate()
        .any(|(i, s)| keep(i, s) && s.active())
    {
        return false;
    }
    let mut indices = vec![None; pal.len()];
    let mut next = Vec::new();
    for (i, s) in pal.iter().enumerate() {
        if keep(i, s) {
            indices[i] = Some(next.len());
            next.push(s.clone());
        }
    }
    let remap = |i: usize| indices.get(i).copied().flatten();
    for s in &mut next {
        s.merged = s.merged.and_then(remap);
    }
    if let Some(p) = base {
        remap_ink_slots(p, remap);
    }
    *pal = next;
    true
}

fn ink_group_locks(inks: &[Swatch], locked: &[Rgb]) -> Vec<bool> {
    let mut groups = vec![false; inks.len()];
    for (i, ink) in inks.iter().enumerate() {
        if locked.contains(&ink.source) {
            groups[ink.merged.unwrap_or(i)] = true;
        }
    }
    groups
}

fn padlock(painter: &egui::Painter, swatch: Rect, rgb: Rgb) {
    let ink = design::ink_on(rgb);
    let body = Rect::from_min_size(swatch.left_bottom() + vec2(3., -9.), vec2(8., 6.));
    painter.rect_filled(body, 1., ink);
    let shackle = Rect::from_min_max(
        pos2(body.left() + 1.5, body.top() - 4.),
        pos2(body.right() - 1.5, body.top() + 2.),
    );
    painter.rect_stroke(shackle, 2.5, Stroke::new(1.2, ink), StrokeKind::Inside);
}

pub(super) fn effective_palette<'a>(
    params: &'a Params,
    extracted: Option<&'a [Swatch]>,
) -> Option<&'a [Swatch]> {
    if params.mode != Mode::Indexed {
        return None;
    }
    params
        .palette
        .as_deref()
        .or(extracted)
        .filter(|inks| !inks.is_empty())
}

impl App {
    pub(super) fn extraction_ready(&self) -> bool {
        !self.preview.pending()
            && !self.previewing_variations()
            && !self.studio.player.extracting_inks()
    }

    pub(crate) fn current_palette(&self) -> Option<&[Swatch]> {
        if self.animating_palette() {
            return match &self.studio.player.palette_preview {
                Some(timeline::PalettePreview::Inks(inks)) => Some(inks),
                Some(timeline::PalettePreview::CurrentImage) => None,
                None => self.extracted.as_deref(),
            };
        }
        let extracted = self
            .extracted
            .as_deref()
            .filter(|_| self.extraction_ready());
        effective_palette(&self.store.active.params, extracted)
    }

    pub(super) fn palette_ui(&mut self, ui: &mut Ui) {
        let p = &self.store.active.params;
        let animated = self.animating_palette();
        let automatic = !animated && p.palette.is_none();
        let count = p.colours;
        let pal = if animated {
            self.current_palette().unwrap_or_default().to_vec()
        } else {
            p.palette
                .as_ref()
                .or(self.extracted.as_ref())
                .cloned()
                .unwrap_or_default()
        };
        let waiting =
            pal.is_empty() || (automatic && self.preview.pending() && self.selected.is_empty());
        if p.mode == Mode::Indexed && !p.split_enabled() && p.two_colour() {
            let negative = pair::negative(p);
            ui.add_enabled_ui(!waiting, |ui| {
                pair::row(ui, &pal, &mut self.store.active.params.ink_pair, negative);
            });
        }
        let name = if automatic {
            "Current image"
        } else {
            self.palettes
                .saved
                .iter()
                .find(|(_, inks)| **inks == pal)
                .map(|(name, _)| name.as_str())
                .or_else(|| {
                    collections()
                        .iter()
                        .flat_map(|c| &c.palettes)
                        .find(|(_, inks)| inks == &pal)
                        .map(|(name, _)| *name)
                })
                .unwrap_or(if animated { "Animated" } else { "Custom" })
        };
        let name = if self.studio.player.palette_preview.is_some() {
            egui::RichText::new(format!("{name} · Preview"))
                .color(design::accent(ui.visuals()).color)
        } else {
            egui::RichText::new(name)
        };
        ui.horizontal(|ui| {
            widgets::row_label(ui, "Palette", widgets::LABEL);
            let combo = egui::ComboBox::from_id_salt("palette source")
                .width(ui.available_width())
                .truncate()
                .selected_text(name)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(false, "Browse palettes…").clicked() {
                        self.workspace.tab = workspace::Tab::Palettes;
                        self.workspace.hide_left = false;
                        ui.close();
                    }
                    if ui
                        .selectable_label(false, "From file…")
                        .on_hover_text("Extract colours from a different image")
                        .clicked()
                    {
                        ui.close();
                        if let Some(f) = image_only_dialog().pick_file() {
                            self.revision += 1;
                            self.palettes.import_preview =
                                animated.then(|| self.preview.latest().id);
                            if animated {
                                self.studio.player.playing = false;
                            }
                            self.worker.palette_from(
                                f,
                                self.store.active.params.colours,
                                self.revision,
                            );
                        }
                    }
                    ui.separator();
                    self.adjust_palette_entry(ui);
                });
            if self.studio.player.palette_preview.is_some() {
                combo.response.on_hover_text("Choose + → Palette to key these inks. Move the playhead to discard the preview.");
            }
        });
        if automatic {
            let least = self.store.active.params.locked.len().max(2);
            int_slider(
                ui,
                "Colours",
                &mut self.store.active.params.colours,
                least..=64,
                8.max(least),
            );
            if count != self.store.active.params.colours {
                self.selected.clear();
            }
        }
        ui.scope(|ui| {
            if waiting || count != self.store.active.params.colours {
                let alpha = ui.visuals().disabled_alpha;
                ui.visuals_mut().disabled_alpha = 1.;
                ui.disable();
                ui.visuals_mut().disabled_alpha = alpha;
            }
            self.edit_inks(ui, pal, automatic);
            let p = &mut self.store.active.params;
            if p.mode == Mode::Indexed && p.split_enabled() {
                let displayed = self
                    .extracted
                    .as_deref()
                    .filter(|_| animated || p.palette.is_none());
                pair::split_rows(ui, p, displayed);
            }
        });
    }

    pub(super) fn toggle_lock(&mut self, colour: Rgb) {
        let p = &mut self.store.active.params;
        if p.locked.contains(&colour) {
            p.locked.retain(|c| *c != colour);
        } else if p.locked.len() < 64 {
            p.locked.push(colour);
            p.colours = p.colours.max(p.locked.len());
        }
    }

    fn toggle_group_lock(&mut self, inks: &[Swatch], index: usize) {
        let locks = &mut self.store.active.params.locked;
        let source = inks[index].source;
        let hidden = |c: &Rgb| {
            inks.iter()
                .any(|ink| ink.merged == Some(index) && ink.source == *c)
        };
        if locks.iter().any(hidden) {
            locks.retain(|c| *c != source && !hidden(c));
        } else {
            self.toggle_lock(source);
        }
    }

    fn swatch(&self, ui: &mut Ui, i: usize, ink: &Swatch, locked: bool) -> egui::Response {
        let (rect, r) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
        let [cr, cg, cb] = ink.print;
        ui.painter()
            .rect_filled(rect, design::CHIP, Color32::from_rgb(cr, cg, cb));
        let v = ui.visuals();
        let stroke = if self.selected.contains(&i) || r.has_focus() {
            design::accent(v)
        } else if r.hovered() {
            Stroke::new(design::BORDER, v.weak_text_color())
        } else {
            v.window_stroke
        };
        ui.painter()
            .rect_stroke(rect, design::CHIP, stroke, StrokeKind::Outside);
        if ink.off {
            ui.painter().line_segment(
                [rect.left_top(), rect.right_bottom()],
                Stroke::new(4.0, Color32::WHITE),
            );
            ui.painter().line_segment(
                [rect.left_top(), rect.right_bottom()],
                Stroke::new(2.0, Color32::BLACK),
            );
        }
        if locked {
            padlock(ui.painter(), rect, ink.print);
        }
        r.on_hover_ui(|ui| self.ink_hint(ui, i, ink, locked))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    fn ink_hint(&self, ui: &mut Ui, index: usize, ink: &Swatch, locked: bool) {
        ui.set_width(210.);
        ui.spacing_mut().item_spacing.y = 2.;
        ui.horizontal(|ui| {
            let (chip, _) = ui.allocate_exact_size(vec2(16., 16.), Sense::hover());
            let [r, g, b] = ink.print;
            ui.painter()
                .rect_filled(chip, design::CHIP, Color32::from_rgb(r, g, b));
            ui.painter().rect_stroke(
                chip,
                design::CHIP,
                ui.visuals().window_stroke,
                StrokeKind::Inside,
            );
            ui.label(
                egui::RichText::new(format!("#{}", hex(ink.print).to_uppercase()))
                    .monospace()
                    .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(status) = ink_status(ink, self.preview.coverage()) {
                    ui.weak(status);
                }
            });
        });
        ui.separator();
        for (action, shortcut) in ink_shortcuts(
            egui::Popup::is_id_open(ui.ctx(), ink_picker_id(index)),
            index,
            &self.selected,
            ink.off,
            locked,
            self.store.active.params.locked.len(),
        ) {
            ui.horizontal(|ui| {
                ui.label(action);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(shortcut).small().weak());
                });
            });
        }
        if !self.animating_palette() && self.store.active.params.palette.is_none() {
            ui.add_space(2.);
            ui.label(
                egui::RichText::new("Removing an ink creates a custom palette.")
                    .small()
                    .weak(),
            );
        }
    }

    fn toggle_ink(&mut self, pal: &mut [Swatch], i: usize) -> bool {
        if !toggle(pal, i) {
            return false;
        }
        if self.animating_palette() || self.store.active.params.palette.is_some() {
            return true;
        }
        self.store.active.params.disabled_inks = pal
            .iter()
            .filter(|ink| ink.off)
            .map(|ink| ink.source)
            .collect();
        false
    }

    fn ink_shortcut(&mut self, pal: &mut [Swatch], i: usize, m: Modifiers) -> bool {
        if m.alt {
            self.toggle_group_lock(pal, i);
        } else if m.command && !self.selected.is_empty() {
            let from: Vec<_> = self.selected.iter().copied().filter(|s| *s != i).collect();
            if from.is_empty() {
                return false;
            }
            merge(pal, &from, i);
            if !self.animating_palette() {
                remap_ink_slots(&mut self.store.active.params, |slot| {
                    Some(if from.contains(&slot) { i } else { slot })
                });
            }
            self.selected = vec![i];
            return true;
        } else if m.shift {
            if self.selected.contains(&i) {
                self.selected.retain(|s| *s != i)
            } else {
                self.selected.push(i)
            }
        } else {
            self.selected = vec![i];
        }

        false
    }

    fn ink_grid(&self, ui: &mut Ui, pal: &[Swatch]) -> egui::InnerResponse<Option<InkAction>> {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            let mut action = None;
            let m = ui.input(|input| input.modifiers);
            let locked = ink_group_locks(pal, &self.store.active.params.locked);
            for (i, ink) in pal
                .iter()
                .enumerate()
                .filter(|(_, ink)| ink.merged.is_none())
            {
                let r = self.swatch(ui, i, ink, locked[i]);
                if r.secondary_clicked() {
                    action = Some(if m.alt {
                        InkAction::Remove(i)
                    } else {
                        InkAction::Toggle(i)
                    });
                } else if r.clicked() {
                    action = Some(if m.alt || m.shift || m.command {
                        InkAction::Shortcut(i, m)
                    } else {
                        InkAction::Edit(i)
                    });
                }
            }
            if ui
                .add_enabled(
                    pal.len() < 256,
                    egui::Button::new("+").min_size(vec2(28., 28.)),
                )
                .on_hover_text("Add ink")
                .clicked()
            {
                return Some(InkAction::Add);
            }
            action
        })
    }

    fn edit_inks(&mut self, ui: &mut Ui, mut pal: Vec<Swatch>, automatic: bool) {
        self.selected
            .retain(|i| pal.get(*i).is_some_and(|s| s.merged.is_none()));
        let grid = if automatic {
            widgets::panel_scroll()
                .id_salt("automatic-inks")
                .auto_shrink([false, true])
                .min_scrolled_height(61.)
                .max_height(61.)
                .show(ui, |ui| self.ink_grid(ui, &pal))
                .inner
        } else {
            self.ink_grid(ui, &pal)
        };
        let toggle = matches!(grid.inner, Some(InkAction::Edit(_) | InkAction::Add));
        let animated = self.animating_palette();
        let mut edited = match grid.inner {
            Some(InkAction::Edit(i)) => {
                self.selected = vec![i];
                false
            }
            Some(InkAction::Add) => {
                pal.push(new_ink(&pal));
                self.selected = vec![pal.len() - 1];
                true
            }
            Some(InkAction::Shortcut(i, m)) => self.ink_shortcut(&mut pal, i, m),
            Some(InkAction::Toggle(i)) => self.toggle_ink(&mut pal, i),
            Some(InkAction::Remove(i))
                if remove_ink(
                    &mut pal,
                    i,
                    (!animated).then_some(&mut self.store.active.params),
                ) =>
            {
                self.selected.clear();
                true
            }
            _ => false,
        };
        let anchor = grid.response;
        if let [index] = self.selected[..]
            && anchor.interact_rect.is_positive()
            && self.ink_picker(&anchor, index, toggle, &mut pal)
        {
            edited |= !automatic;
        }
        if edited && animated {
            self.preview_palette(Some(pal));
        } else if edited {
            let p = &mut self.store.active.params;
            if p.palette.as_ref().is_none_or(|old| old.len() != pal.len()) {
                p.recolour_reference = None;
            }
            p.palette = Some(pal);
        }
    }

    fn ink_picker(
        &mut self,
        anchor: &egui::Response,
        index: usize,
        toggle: bool,
        pal: &mut [Swatch],
    ) -> bool {
        let id = ink_picker_id(index);
        let popup = egui::Popup::from_response(anchor)
            .id(id)
            .open_memory(toggle.then_some(egui::SetOpenCommand::Toggle));
        if !toggle && !popup.is_open() {
            return false;
        }
        let mut colour = pal[index].print;
        let mut sampling = self.palettes.sampling == Some(index);
        if sampling
            && anchor
                .ctx
                .input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            sampling = false;
        }
        picker::popup(popup, index, &mut colour, Some(&mut sampling));
        if !egui::Popup::is_id_open(&anchor.ctx, id) {
            self.selected.clear();
            sampling = false;
        }
        self.palettes.sampling = sampling.then_some(index);
        if colour == pal[index].print {
            return false;
        }
        self.palettes.sampling = None;
        self.set_ink_colour(pal, index, colour);
        true
    }

    pub(super) fn sample_ink(&mut self, colour: Rgb) {
        let Some(index) = self.palettes.sampling.take() else {
            return;
        };
        let Some(mut inks) = self.current_palette().map(<[_]>::to_vec) else {
            return;
        };
        if inks.get(index).is_some_and(|ink| ink.print != colour) {
            self.set_ink_colour(&mut inks, index, colour);
            if self.animating_palette() {
                self.preview_palette(Some(inks));
            } else if self.store.active.params.palette.is_some() {
                self.store.active.params.palette = Some(inks);
            }
        }
    }

    fn set_ink_colour(&mut self, pal: &mut [Swatch], index: usize, colour: Rgb) {
        pal[index].print = colour;
        for ink in pal.iter_mut().filter(|s| s.merged == Some(index)) {
            ink.print = colour;
        }
        if !self.animating_palette() && self.store.active.params.palette.is_none() {
            self.store.active.params.ink_edits = pal
                .iter()
                .filter(|ink| ink.source != ink.print)
                .map(|ink| (ink.source, ink.print))
                .collect();
            self.extracted = Some(pal.to_vec());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_swatch_does_not_unlock_another_groups_hidden_sources() {
        let cc = eframe::CreationContext::_new_kittest(egui::Context::default());
        let mut app = App::new(&cc, vec![]);
        let mut inks = [[22; 3], [98; 3], [98; 3]].map(Swatch::new);
        merge(&mut inks, &[0], 1);
        app.choose_palette(Some(inks.to_vec()));
        app.toggle_lock(inks[0].source);
        app.ink_shortcut(&mut inks, 2, Modifiers::ALT);
        assert_eq!(app.store.active.params.locked, [[22; 3], [98; 3]]);
        app.ink_shortcut(&mut inks, 1, Modifiers::ALT);
        assert!(app.store.active.params.locked.is_empty());
    }

    #[test]
    fn editing_a_locked_ink_preserves_matching_and_updates_merged_output() {
        let cc = eframe::CreationContext::_new_kittest(egui::Context::default());
        let mut app = App::new(&cc, vec![]);
        let mut inks = [Swatch::new([0; 3]), Swatch::new([255; 3])];
        inks[0].print = [20; 3];
        merge(&mut inks, &[1], 0);
        app.choose_palette(Some(inks.to_vec()));
        app.toggle_lock(inks[0].source);
        let colour = [14, 64, 122];
        app.set_ink_colour(&mut inks, 0, colour);
        assert_eq!(inks[0].source, [0; 3]);
        assert_eq!(inks[0].print, colour);
        assert_eq!(inks[1].source, [255; 3]);
        assert_eq!(inks[1].print, colour);
        assert_eq!(app.store.active.params.locked, [[0; 3]]);
    }

    #[test]
    fn extracted_grid_matches_custom_height_after_toggling_last_ink() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(&cc, vec![]);
        let mut measure = |inks: &[Swatch], automatic| {
            let mut height = 0.;
            ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(280.);
                height = ui
                    .scope(|ui| app.edit_inks(ui, inks.to_vec(), automatic))
                    .response
                    .rect
                    .height();
            })
            .textures_delta
            .clear();
            height
        };
        for count in [2, 7, 8, 15] {
            let mut inks: Vec<_> = (0..count).map(|i| Swatch::new([i as u8; 3])).collect();
            let original = measure(&inks, true);
            for _ in 0..2 {
                assert!(toggle(&mut inks, count - 1));
                assert_eq!(measure(&inks, false), original, "{count} inks");
            }
        }
    }

    #[test]
    fn automatic_palette_fits_its_rows_and_stays_stable_while_rendering() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(&cc, vec![]);
        app.store.active.params.mode = Mode::Indexed;
        let measure = |app: &mut App| {
            let mut bottom = 0.;
            ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(280.);
                app.palette_ui(ui);
                bottom = ui.next_widget_position().y;
            })
            .textures_delta
            .clear();
            bottom
        };
        let one_row = measure(&mut app);
        for count in [2, 7, 8, 9, 15, 16, 17, 64, 3] {
            let height = if count < 8 { one_row } else { one_row + 33. };
            app.store.active.params.colours = count;
            app.extracted = Some((0..count).map(|v| Swatch::new([v as u8; 3])).collect());
            app.preview.invalidate();
            assert_eq!(measure(&mut app), height, "ready, {count} inks");
            app.refresh();
            app.preview.begin(false, None, false);
            assert_eq!(app.extracted.as_ref().unwrap().len(), count);
            assert_eq!(measure(&mut app), height, "pending, {count} inks");
        }
        let event = crate::tests::TestWait::new("opening the sample for palette extraction")
            .next_event(&app);
        let Event::Opened(document) = event else {
            panic!("sample failed to open")
        };
        app.accept_document(&ctx, document);
        assert!(app.extracted.is_none());
    }

    #[test]
    fn reference_palettes_are_unique_and_keep_their_source_colours() {
        let mut seen = std::collections::HashSet::new();
        for &(_, inks) in COLLECTIONS.iter().flat_map(|(_, p)| *p) {
            let mut key = inks.to_vec();
            key.sort_unstable();
            assert!(seen.insert(key));
        }
        assert_eq!(collections().len(), 6);
        assert_eq!(seen.len(), 60);
        let lava = &collections()[0].palettes[0];
        assert_eq!(lava.0, "Lava lamp");
        assert_eq!(lava.1, preset(&[0x051f39, 0x4a2480, 0xc53a9d, 0xff8e80]));
    }

    #[test]
    fn presets_are_distinct_and_run_from_dark_to_light() {
        let mut names = std::collections::HashSet::new();
        let light = |v: u32| {
            let [_, r, g, b] = v.to_be_bytes().map(u32::from);
            299 * r + 587 * g + 114 * b
        };
        for &(name, inks) in COLLECTIONS.iter().flat_map(|(_, p)| *p) {
            assert!(names.insert(name), "{name} appears twice");
            assert!((2..=64).contains(&inks.len()));
            let unique: std::collections::HashSet<_> = inks.iter().collect();
            assert_eq!(unique.len(), inks.len(), "{name}");
            assert!(
                inks.windows(2).all(|pair| light(pair[0]) <= light(pair[1])),
                "{name}"
            );
        }
    }

    #[test]
    fn compact_split_pairs_align_and_fit_the_colour_box() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut p = Params {
            algorithm: Algorithm::Ascii,
            mode: Mode::Indexed,
            palette: Some(preset(&[0x191827, 0xe53528, 0xfff2da])),
            ..Params::default()
        };
        p.split.enabled = true;
        let mut highlights = p.clone();
        highlights.algorithm = Algorithm::MosaicRound;
        p.set_pattern_for(0, true, &highlights);
        for width in [258., 274., 438.] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(width);
                pair::split_rows(ui, &mut p, None);
                assert!(ui.min_rect().width() <= width + 0.5);
            });
            output.textures_delta.clear();
            let positions = |label: &str| {
                output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Text(t) if t.galley.text() == label => {
                            Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            let rows = [positions("Shadows")[0], positions("Highlights")[0]];
            for name in ["Ink", "Paper"] {
                let labels = positions(name);
                assert_eq!(labels.len(), 2);
                assert_eq!(labels[0].x, labels[1].x);
                for (label, tone) in labels.iter().zip(rows) {
                    assert!((label.y - tone.y).abs() <= 1.);
                }
            }
        }
    }

    #[test]
    fn merging_or_replacing_a_palette_updates_dormant_tone_pairs() {
        let cc = eframe::CreationContext::_new_kittest(egui::Context::default());
        let mut app = App::new(&cc, vec![]);
        let mut inks = preset(&[0x191827, 0xe53528, 0xfff2da]);
        app.choose_palette(Some(inks.clone()));
        let p = &mut app.store.active.params;
        p.ink_pair = Some([0, 2]);
        p.split.colours[0].ink_pair = Some([1, 2]);
        p.split.colours[1].ink_pair = Some([0, 1]);
        p.split.colours[1].ink = Some([23; 3]);
        app.selected = vec![1];
        assert!(app.ink_shortcut(&mut inks, 0, Modifiers::COMMAND));
        let p = &app.store.active.params;
        assert_eq!(p.ink_pair, Some([0, 2]));
        assert_eq!(p.split.colours[0].ink_pair, Some([0, 2]));
        assert_eq!(p.split.colours[1].ink_pair, None);
        app.choose_palette(None);
        let p = &app.store.active.params;
        assert_eq!(p.ink_pair, None);
        assert!(p.split.colours.iter().all(|c| c.ink_pair.is_none()));
        assert_eq!(p.split.colours[1].ink, Some([23; 3]));
    }

    #[test]
    fn removing_inks_preserves_merge_targets_and_last_active_ink() {
        let mut inks = preset(&[0x101010, 0x305050, 0x656565, 0xaaaaaa, 0xffffff]);
        merge(&mut inks, &[1, 2], 4);
        let mut p = Params {
            ink_pair: Some([3, 4]),
            ..Params::default()
        };
        p.split.colours[0].ink_pair = Some([0, 4]);
        p.split.colours[1].ink_pair = Some([4, 3]);
        assert!(remove_ink(&mut inks, 0, Some(&mut p)));
        assert_eq!(p.ink_pair, Some([2, 3]));
        assert_eq!(p.split.colours[0].ink_pair, None);
        assert_eq!(p.split.colours[1].ink_pair, Some([3, 2]));
        assert_eq!(inks[0].merged, Some(3));
        assert_eq!(inks[1].merged, Some(3));
        assert!(toggle(&mut inks, 3));
        assert!(inks[0].off && inks[1].off);
        assert!(!remove_ink(&mut inks, 2, Some(&mut p)));
        assert_eq!(p.ink_pair, Some([2, 3]));
        assert!(remove_ink(&mut inks, 3, Some(&mut p)));
        assert_eq!(p.ink_pair, None);
        assert_eq!(p.split.colours[1].ink_pair, None);
        assert_eq!(inks.len(), 1);
        assert!(!remove_ink(&mut inks, 0, Some(&mut p)));
    }
}

#[cfg(test)]
mod hint_tests {
    use super::*;

    #[test]
    fn ink_hint_tracks_coverage_disabled_state_and_selection() {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![]);
        let mut ink = Swatch::new([16, 32, 48]);
        let coverage = vec![
            Coverage {
                ink: ink.print,
                share: 0.75,
                plate: Some("C"),
            },
            Coverage {
                ink: ink.print,
                share: 0.125,
                plate: None,
            },
        ];
        app.preview.display(
            &ctx,
            egui::ColorImage::filled([1, 1], Color32::BLACK),
            (1, 1),
            coverage,
        );
        let labels = |app: &App, ink: &Swatch, locked| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                app.ink_hint(ui, 0, ink, locked)
            });
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        app.selected = vec![0];
        assert!(labels(&app, &ink, false).iter().any(|s| s == "Edit colour"));
        egui::Popup::open_id(&ctx, ink_picker_id(0));
        let first = labels(&app, &ink, false);
        for label in [
            "#102030",
            "12.5% coverage",
            "Close picker",
            "Disable",
            "Lock",
            "Deselect",
            "Remove",
        ] {
            assert!(first.iter().any(|s| s == label), "{first:?}");
        }
        assert!(!first.iter().any(|s| s == "Merge here"));
        egui::Popup::close_id(&ctx, ink_picker_id(0));
        app.selected = vec![1];
        ink.off = true;
        let disabled = labels(&app, &ink, true);
        for label in [
            "Disabled",
            "Edit colour",
            "Enable",
            "Unlock",
            "Merge here",
            "Add to selection",
        ] {
            assert!(disabled.iter().any(|s| s == label), "{disabled:?}");
        }
        assert!(!disabled.iter().any(|s| s.contains("coverage")));
        app.store.active.params.locked = vec![[0; 3]; 64];
        assert!(
            labels(&app, &ink, false)
                .iter()
                .any(|s| s == "Lock limit reached")
        );
    }
}
