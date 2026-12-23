use super::*;
use std::time::{Duration, Instant};

#[derive(Debug)]
pub(super) struct Record<T> {
    order: u64,
    pub(super) value: T,
}

impl<T> Record<T> {
    pub(super) fn new(value: T) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            order: NEXT.fetch_add(1, Ordering::Relaxed),
            value,
        }
    }
}

pub(super) type Settings = Vec<Record<Params>>;
pub(super) type Parked = (Params, Settings, Settings);

pub(super) enum Edit {
    Timeline(Box<halfgrain::motion::Timeline>),
    Remove(u64),
    Restore(usize, Box<projects::Shot>),
}

impl Edit {
    fn label(&self) -> &'static str {
        match self {
            Self::Timeline(_) => "Timeline",
            Self::Remove(_) => "Remove snapshot",
            Self::Restore(..) => "Restore snapshot",
        }
    }
}

#[derive(Default)]
pub(super) struct Local {
    undo: Vec<Record<Edit>>,
    redo: Vec<Record<Edit>>,
}

impl Local {
    pub(super) fn record(&mut self, edit: Edit) {
        self.undo.push(Record::new(edit));
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub(super) fn clear_redo(&mut self) {
        self.redo.clear();
    }
    fn stack(&self, step: Step) -> &[Record<Edit>] {
        if step == Step::Back {
            &self.undo
        } else {
            &self.redo
        }
    }
}

enum Target<'a> {
    Settings(&'a Params),
    Local(&'a Edit),
}
impl Target<'_> {
    fn detail(&self, current: &Params) -> String {
        match self {
            Self::Settings(target) => describe(current, target),
            Self::Local(edit) => edit.label().into(),
        }
    }
}

impl App {
    fn target(&self, step: Step) -> Option<Target<'_>> {
        let settings = if step == Step::Back {
            self.undo.last()
        } else {
            self.redo.last()
        };
        let local = self.doc().and_then(|d| d.book.history.stack(step).last());
        match (settings, local) {
            (Some(s), Some(l)) if l.order > s.order => Some(Target::Local(&l.value)),
            (Some(s), _) => Some(Target::Settings(&s.value)),
            (_, Some(l)) => Some(Target::Local(&l.value)),
            _ => None,
        }
    }
    pub(super) fn step_history(&mut self, step: Step) {
        let Some(target) = self.target(step) else {
            return;
        };
        let detail = target.detail(&self.params);
        if matches!(target, Target::Local(_)) {
            let d = &mut self.docs[self.current];
            let b = &mut d.book;
            let (from, to) = if step == Step::Back {
                (&mut b.history.undo, &mut b.history.redo)
            } else {
                (&mut b.history.redo, &mut b.history.undo)
            };
            let inverse = match from.pop().unwrap().value {
                Edit::Timeline(t) => {
                    let old = std::mem::replace(&mut b.timeline, *t);
                    let player = &mut self.studio.player;
                    player.playing = false;
                    player.frame = player.frame.min(b.timeline.frames - 1);
                    player.original = None;
                    player.open = true;
                    Edit::Timeline(Box::new(old))
                }
                Edit::Remove(key) => {
                    let Some(i) = b.shots.iter().position(|s| s.key == key) else {
                        return;
                    };
                    if b.compare == Some(key) {
                        b.compare = None;
                        b.reference = None;
                        self.workspace.mode = Preview::Dithered;
                    }
                    Edit::Restore(i, Box::new(b.shots.remove(i)))
                }
                Edit::Restore(i, shot) => {
                    let key = shot.key;
                    if shot.thumb.is_none() {
                        self.worker.snapshots(
                            d.id,
                            d.proxy.clone(),
                            vec![(key, shot.data.params.clone())],
                            false,
                        );
                    }
                    b.shots.insert(i.min(b.shots.len()), *shot);
                    Edit::Remove(key)
                }
            };
            to.push(Record::new(inverse));
        } else {
            let (from, to) = if step == Step::Back {
                (&mut self.undo, &mut self.redo)
            } else {
                (&mut self.redo, &mut self.undo)
            };
            let p = from.pop().unwrap().value;
            to.push(Record::new(self.params.clone()));
            self.apply(p);
        }
        self.workspace.feedback.applied(step, detail);
        self.dragging = false;
        self.refresh();
    }
}

#[derive(Default)]
pub(super) struct Feedback {
    hint: Option<String>,
    recent: Option<(Instant, String)>,
}

impl Feedback {
    pub(super) fn applied(&mut self, step: Step, detail: String) {
        let action = match step {
            Step::Back => "Undid",
            Step::Forward => "Redid",
        };
        self.recent = Some((Instant::now(), format!("{action} · {detail}")));
    }

    pub(super) fn clear(&mut self) {
        self.recent = None;
    }

    pub(super) fn show(&self, ui: &mut Ui) {
        let message = if let Some(text) = &self.hint {
            text
        } else if let Some((at, text)) = &self.recent
            && let Some(left) = Duration::from_millis(1500).checked_sub(at.elapsed())
        {
            ui.ctx().request_repaint_after(left);
            text
        } else {
            return;
        };
        ui.add(
            egui::Label::new(
                egui::RichText::new(message)
                    .size(12.)
                    .color(ui.visuals().selection.bg_fill),
            )
            .truncate(),
        )
        .on_hover_text(message);
    }
}

impl App {
    pub(super) fn history_buttons(&mut self, ui: &mut Ui) {
        self.workspace.feedback.hint = None;
        for (step, label, key) in [(Step::Back, "Undo", "⌘Z"), (Step::Forward, "Redo", "⇧⌘Z")]
        {
            let target = self.target(step);
            let response = ui.add_enabled(
                target.is_some(),
                egui::Button::new(label)
                    .frame_when_inactive(false)
                    .min_size(vec2(48., 26.)),
            );
            let Some(target) = target else {
                response.on_disabled_hover_text(format!("Nothing to {}", label.to_lowercase()));
                continue;
            };
            if response.hovered()
                || (response.has_focus() && self.workspace.feedback.hint.is_none())
            {
                let detail = target.detail(&self.params);
                let accent = ui.visuals().selection.bg_fill;
                let line = response.rect.shrink2(vec2(7., 2.));
                ui.painter()
                    .hline(line.x_range(), line.bottom(), Stroke::new(1.5, accent));
                self.workspace.feedback.hint = Some(format!("{label} · {detail}"));
                response.clone().on_hover_ui(|ui| {
                    ui.horizontal(|ui| {
                        ui.strong(label);
                        ui.weak(key);
                    });
                    ui.colored_label(accent, detail);
                });
            }
            if response.clicked() {
                self.history = Some(step);
            }
        }
    }
}

fn describe(a: &Params, b: &Params) -> String {
    let mut changes = Vec::new();
    macro_rules! field {
        ($field:ident,$label:literal,$fmt:expr) => {
            if a.$field != b.$field {
                let fmt = $fmt;
                changes.push(format!("{}  {} → {}", $label, fmt(a.$field), fmt(b.$field)));
            }
        };
        ($field:ident,$label:literal) => {
            field!($field, $label, |v| format!("{v}{}", widgets::unit($label)))
        };
    }
    let state = |on: bool| if on { "On" } else { "Off" };
    let colour = |v| format!("#{}", hex(v).to_uppercase());
    field!(algorithm, "Pattern", |v: Algorithm| v.label());
    if a.glyph_chars != b.glyph_chars {
        changes.push("Custom characters".into());
    }
    if a.glyph_text != b.glyph_text {
        changes.push("Halftone text".into());
    }
    field!(mode, "Colour", |v: Mode| Mode::ALL
        .iter()
        .find(|(m, _)| *m == v)
        .unwrap()
        .1);
    if a.print != b.print {
        changes.push("Print simulation".to_owned());
    }
    if b.algorithm.is_fine() {
        field!(size, "Pattern size");
        field!(pixel, "Pixel size");
    } else {
        field!(size, "Pixel size");
    }
    field!(cell_sampling, "Sampling", |v| if v {
        "Cell"
    } else {
        "Pixel"
    });
    field!(angle, "Angle");
    field!(depth, "Depth");
    field!(bleed, "Ink bleed");
    for c in halfgrain::params::CONTROLS {
        let (from, to) = (c.get(&a.shape), c.get(&b.shape));
        if from != to {
            let tidy = |v: f64| (v * 10.).round() / 10.;
            changes.push(format!("{}  {} → {}", c.label, tidy(from), tidy(to)));
        }
    }
    field!(serpentine, "Alternate rows", state);
    field!(round_dots, "Round dots", state);
    field!(invert, "Invert", state);
    field!(sharpen, "Sharpen");
    field!(radius, "Sharpen radius");
    field!(noise, "Denoise / noise");
    field!(blur, "Blur");
    field!(linear_filters, "Linear-light filters", state);
    field!(black, "Black point");
    field!(mid, "Midpoint");
    field!(white, "White point");
    field!(out_low, "Output black");
    field!(out_high, "Output white");
    field!(inks, "Inks");
    field!(highlights, "Ink", colour);
    field!(shadows, "Shadows", colour);
    field!(midtones, "Midtones", colour);
    field!(background, "Background", colour);
    field!(highlights_amount, "Ink amount");
    field!(midtones_amount, "Midtone amount");
    field!(shadows_amount, "Shadow amount");
    field!(knockout, "Transparent background", state);
    field!(colours, "Colours");
    field!(spread, "Spread");
    field!(hue, "Hue");
    field!(saturation, "Saturation");
    field!(levels, "Steps per channel");
    field!(alpha_threshold, "Alpha cutoff");
    for (changed, label) in [
        (a.palette != b.palette, "Palette"),
        (a.locked != b.locked, "Locked colours"),
        (a.disabled_inks != b.disabled_inks, "Disabled inks"),
        (a.ink_edits != b.ink_edits, "Ink colour"),
        (a.alpha_mode != b.alpha_mode, "Source alpha"),
        (a.output != b.output, "Output resolution"),
        (a.effects != b.effects, "Effects"),
        (a.temporal != b.temporal, "Motion"),
    ] {
        if changed {
            changes.push(label.to_owned());
        }
    }
    match changes.len() {
        0 => "Settings".into(),
        1 => changes.pop().unwrap(),
        n => format!("{}  ·  +{} more", changes[0], n - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hints_follow_history_direction() {
        let from = Params::default();
        let to = Params {
            size: 3.5,
            ..from.clone()
        };
        assert_eq!(describe(&to, &from), "Pixel size  3.5 → 1");
        assert_eq!(describe(&from, &to), "Pixel size  1 → 3.5");
    }
}
