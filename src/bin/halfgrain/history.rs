use super::*;
use halfgrain::params::SplitKind;
use halfgrain::params::image_controls::{BLUR, HUE, SATURATION};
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

pub(super) type Settings = Vec<Record<SettingsEdit>>;

const LIMIT: usize = 100;

pub(super) fn push<T>(stack: &mut Vec<Record<T>>, value: T) {
    stack.push(Record::new(value));
    if stack.len() > LIMIT {
        stack.remove(0);
    }
}

#[derive(Clone)]
pub(super) struct SettingsEdit {
    pub(super) params: Params,
    links: Vec<PatternLink>,
}

#[derive(Clone, Copy)]
struct PatternLink {
    document: u64,
    key: patterns::Parameter,
    before: Option<f64>,
    after: Option<f64>,
}

pub(super) struct HeldLocks(HashMap<patterns::Parameter, f64>);

impl HeldLocks {
    pub(super) fn capture(doc: &Doc) -> Self {
        Self(doc.book.pattern_locks.clone())
    }
}

impl SettingsEdit {
    pub(super) fn new(params: Params) -> Self {
        Self {
            params,
            links: Vec::new(),
        }
    }

    pub(super) fn with_lock_changes(mut self, doc: &Doc, previous: HeldLocks) -> Self {
        // Keep unrelated padlock choices independent of this settings edit.
        let current = &doc.book.pattern_locks;
        let added = current.keys().filter(|k| !previous.0.contains_key(k));
        for &key in previous.0.keys().chain(added) {
            let before = previous.0.get(&key).copied();
            let after = current.get(&key).copied();
            if before != after {
                self.links.push(PatternLink {
                    document: doc.id,
                    key,
                    before,
                    after,
                });
            }
        }
        self
    }
}

pub(super) enum Edit {
    Timeline(Box<halfgrain::motion::Timeline>),
    Remove(u64),
    Rename(u64, String),
    Restore(usize, Box<projects::VariationEntry>),
}

impl Edit {
    fn label(&self) -> &'static str {
        match self {
            Self::Timeline(_) => "Timeline",
            Self::Rename(..) => "Rename variation",
            Self::Remove(_) => "Remove variation",
            Self::Restore(..) => "Restore variation",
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
    /// A new edit ends the redo chain in both histories.
    pub(super) fn record(&mut self, edit: Edit, settings: &mut projects::Editor) {
        push(&mut self.undo, edit);
        self.redo.clear();
        settings.redo.clear();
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

/// The later edit wins. The undo hint and the operation both go through here.
fn latest<'a>(
    settings: Option<&'a Record<SettingsEdit>>,
    local: Option<&'a Record<Edit>>,
) -> Option<Target<'a>> {
    match (settings, local) {
        (Some(s), Some(l)) if l.order > s.order => Some(Target::Local(&l.value)),
        (Some(s), _) => Some(Target::Settings(&s.value.params)),
        (_, Some(l)) => Some(Target::Local(&l.value)),
        _ => None,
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
        latest(settings, local)
    }
    pub(super) fn step_history(&mut self, step: Step) {
        let Some(target) = self.target(step) else {
            return;
        };
        let detail = target.detail(&self.store.active.params);
        let local = matches!(target, Target::Local(_));
        self.studio.player.discard_palette_preview();
        if local {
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
                Edit::Rename(key, name) => {
                    let Some(shot) = b.variations.iter_mut().find(|s| s.key == key) else {
                        return;
                    };
                    Edit::Rename(key, std::mem::replace(&mut shot.data.name, name))
                }
                Edit::Remove(key) => {
                    let Some(i) = b.variations.iter().position(|s| s.key == key) else {
                        return;
                    };
                    Edit::Restore(i, Box::new(b.remove_variation(i, &mut self.workspace.mode)))
                }
                Edit::Restore(i, shot) => {
                    let key = shot.key;
                    if shot.thumb.is_none() {
                        self.worker.variations(
                            d.id,
                            d.proxy.clone(),
                            vec![(key, shot.data.params.clone())],
                            false,
                        );
                    }
                    b.variations.insert(i.min(b.variations.len()), *shot);
                    Edit::Remove(key)
                }
            };
            b.history.stacks(step).1.push(Record::new(inverse));
        } else {
            self.step_settings(step);
        }
        self.workspace.feedback.applied(step, detail);
        self.dragging = false;
        self.refresh();
    }

    fn step_settings(&mut self, step: Step) {
        let editor = &mut self.store.active;
        let (from, to) = step.stacks(&mut editor.undo, &mut editor.redo);
        let SettingsEdit { params, links } = from.pop().unwrap().value;
        to.push(Record::new(SettingsEdit {
            params: editor.params.clone(),
            links: links.clone(),
        }));
        for link in links {
            let Some(book) = self.store.settings_book_mut(link.document) else {
                continue;
            };
            let value = match step {
                Step::Back => link.before,
                Step::Forward => link.after,
            };
            if let Some(value) = value {
                if link.before.is_none()
                    || link.after.is_none()
                    || book.pattern_locks.contains_key(&link.key)
                {
                    book.pattern_locks.insert(link.key, value);
                }
            } else {
                book.pattern_locks.remove(&link.key);
            }
        }
        self.apply(params);
        self.restore_pattern_lock_values();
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
        self.notify(format!("{action} · {detail}"));
    }

    pub(super) fn notify(&mut self, message: String) {
        self.recent = Some((Instant::now(), message));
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
    // No `..` here, so the compiler asks for a label whenever Params gains a field.
    let Params {
        glyph_chars,
        glyph_text,
        screen,
        print,
        output,
        alpha_mode,
        alpha_threshold,
        linear_filters,
        algorithm,
        size,
        pixel,
        cell_sampling,
        angle,
        depth,
        shape,
        serpentine,
        round_dots,
        bleed,
        black,
        mid,
        white,
        out_low,
        out_high,
        sharpen,
        sharpen_threshold,
        median,
        gaussian,
        grain_seed,
        radius,
        noise,
        invert,
        mode,
        ink_pair,
        split,
        overprint,
        inks,
        highlights,
        highlights_amount,
        midtones,
        midtones_amount,
        shadows,
        shadows_amount,
        background,
        knockout,
        colours,
        palette,
        locked,
        disabled_inks,
        ink_edits,
        levels,
        spread,
        effects,
        temporal,
        // Named by their image controls.
        blur: _,
        hue: _,
        saturation: _,
        // Derived values, never edited on their own.
        standard_colours: _,
        time: _,
        recolour_reference: _,
        ignored_motion_palette: _,
        timing: _,
    } = b;
    let mut changes = Vec::new();
    macro_rules! field {
        ($field:ident,$label:literal,$fmt:expr) => {
            if a.$field != *$field {
                let fmt = $fmt;
                changes.push(format!("{}  {} → {}", $label, fmt(a.$field), fmt(*$field)));
            }
        };
        ($field:ident,$label:literal) => {
            field!($field, $label, |v| format!("{v}{}", widgets::unit($label)))
        };
        ($control:ident) => {
            let (from, to) = ($control.get(a), $control.get(b));
            if from != to {
                let suffix = $control.unit;
                changes.push(format!("{}  {from}{suffix} → {to}{suffix}", $control.label));
            }
        };
    }
    let state = |on: bool| if on { "On" } else { "Off" };
    let colour = |v| format!("#{}", hex(v).to_uppercase());
    field!(algorithm, "Pattern", |v: Algorithm| v.label());
    if a.glyph_chars != *glyph_chars {
        changes.push("Custom characters".into());
    }
    if a.glyph_text != *glyph_text {
        changes.push("Halftone text".into());
    }
    if a.screen != *screen {
        changes.push("Custom screen".into());
    }
    field!(mode, "Colour", |v: Mode| Mode::ALL
        .iter()
        .find(|(m, _)| *m == v)
        .unwrap()
        .1);
    if a.print != *print {
        changes.push("Print simulation".to_owned());
    }
    if algorithm.is_fine() {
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
        let (from, to) = (c.get(&a.shape), c.get(shape));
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
    field!(BLUR);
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
    field!(HUE);
    field!(SATURATION);
    field!(levels, "Steps per channel");
    field!(alpha_threshold, "Alpha cutoff");
    if a.split != *split {
        let label = match split.enabled.then_some(split.kind) {
            None => "Pattern split off",
            Some(SplitKind::Tone) => "Split by tone",
            Some(SplitKind::Detail) => "Split by detail",
        };
        changes.push(label.to_owned());
    }
    for (changed, label) in [
        (a.overprint != *overprint, "Overprint"),
        (a.palette != *palette, "Palette"),
        (a.ink_pair != *ink_pair, "Ink and paper"),
        (a.locked != *locked, "Locked colours"),
        (a.disabled_inks != *disabled_inks, "Disabled inks"),
        (a.ink_edits != *ink_edits, "Ink colour"),
        (a.alpha_mode != *alpha_mode, "Source alpha"),
        (a.output != *output, "Output resolution"),
        (a.effects != *effects, "Effects"),
        (a.temporal != *temporal, "Motion"),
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
    fn the_later_edit_is_undone_first_in_either_history() {
        let settings = || Record::new(SettingsEdit::new(Params::default()));
        let local = || Record::new(Edit::Remove(3));
        assert!(latest(None, None).is_none());
        let (first, second) = (settings(), local());
        assert!(matches!(
            latest(Some(&first), Some(&second)),
            Some(Target::Local(_))
        ));
        assert!(matches!(
            latest(Some(&first), None),
            Some(Target::Settings(_))
        ));
        assert!(matches!(
            latest(None, Some(&second)),
            Some(Target::Local(_))
        ));
        let third = settings();
        assert!(matches!(
            latest(Some(&third), Some(&second)),
            Some(Target::Settings(_))
        ));
    }

    #[test]
    fn image_history_uses_the_same_units_as_the_inspector() {
        let start = Params::default();
        for (control, expected) in [
            (HUE, "Hue  0° → 17°"),
            (SATURATION, "Saturation  0% → 17%"),
            (BLUR, "Blur  0% → 17%"),
        ] {
            let mut edited = start.clone();
            *control.value(&mut edited) = 17.;
            assert_eq!(describe(&start, &edited), expected);
        }
    }

    #[test]
    fn loading_a_custom_screen_is_named_in_history() {
        let path = std::env::temp_dir().join(format!("hg-hint-{}.png", std::process::id()));
        image::GrayImage::new(2, 2).save(&path).unwrap();
        let screen = halfgrain::params::ScreenMap::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let start = Params::default();
        let edited = Params {
            screen: Some(screen),
            ..start.clone()
        };
        assert_eq!(describe(&start, &edited), "Custom screen");
    }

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
