use super::*;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub(super) struct Record<T> {
    pub(super) order: u64,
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

impl Step {
    fn stacks<'a, T>(self, undo: &'a mut T, redo: &'a mut T) -> (&'a mut T, &'a mut T) {
        if self == Step::Back {
            (undo, redo)
        } else {
            (redo, undo)
        }
    }
}
impl Local {
    fn stacks(&mut self, step: Step) -> (&mut Vec<Record<Edit>>, &mut Vec<Record<Edit>>) {
        step.stacks(&mut self.undo, &mut self.redo)
    }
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
            self.store.active.undo.last()
        } else {
            self.store.active.redo.last()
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
        let detail = target.detail(&self.store.active.params);
        if matches!(target, Target::Local(_)) {
            let Some((d, _)) = self.store.editing() else {
                return;
            };
            let b = &mut d.book;
            let inverse = match b.history.stacks(step).0.pop().unwrap().value {
                Edit::Timeline(t) => {
                    let old = std::mem::replace(&mut b.timeline, *t);
                    if b.path.is_none() && b.timeline.clip.is_none() {
                        self.timeline_defaults = timeline::preferences(&b.timeline);
                    }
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
                    Edit::Restore(i, Box::new(b.remove_shot(i, &mut self.workspace.mode)))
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
            b.history.stacks(step).1.push(Record::new(inverse));
        } else {
            let editor = &mut self.store.active;
            let (from, to) = step.stacks(&mut editor.undo, &mut editor.redo);
            let p = from.pop().unwrap().value;
            to.push(Record::new(editor.params.clone()));
            self.apply(p);
            self.restore_pattern_lock_values();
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
                    .small()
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
            let icon = if step == Step::Back {
                Icon::Undo
            } else {
                Icon::Redo
            };
            let response = ui.add_enabled(
                target.is_some(),
                egui::Button::new(icon.atom())
                    .frame_when_inactive(false)
                    .min_size(vec2(28., design::CONTROL_HEIGHT)),
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, target.is_some(), label)
            });
            let Some(target) = target else {
                response.on_disabled_hover_text(format!("Nothing to {}", label.to_lowercase()));
                continue;
            };
            if response.hovered()
                || (response.has_focus() && self.workspace.feedback.hint.is_none())
            {
                let detail = target.detail(&self.store.active.params);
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
                self.dispatch(ui.ctx(), Command::Edit(EditAction::History(step)));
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
    field!(sharpen_threshold, "Sharpen threshold");
    field!(median, "Median");
    field!(gaussian, "Gaussian noise");
    field!(grain_seed, "Noise seed");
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
        (a.split != b.split, "Split by tone"),
        (a.overprint != b.overprint, "Overprint"),
        (a.palette != b.palette, "Palette"),
        (a.ink_pair != b.ink_pair, "Ink and paper"),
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
