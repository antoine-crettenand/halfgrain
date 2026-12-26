use super::design;
use eframe::egui::{
    self, Align2, Color32, FontId, Mesh, Rect, Response, Sense, Stroke, StrokeKind, TextureId, Ui,
    pos2, vec2,
};
use halfgrain::params::{Params, Rgb, image_controls::ImageControl};
use std::ops::RangeInclusive;

pub(super) const LABEL: f32 = 110.0;

pub(super) fn primary_button(ui: &Ui, label: &'static str) -> egui::Button<'static> {
    action_button(ui, label, None)
}

pub(super) fn export_button(ui: &Ui, label: &'static str) -> egui::Button<'static> {
    action_button(ui, label, Some(super::Icon::Export))
}

fn action_button(ui: &Ui, label: &'static str, icon: Option<super::Icon>) -> egui::Button<'static> {
    let selection = ui.visuals().selection;
    let text = egui::RichText::new(label)
        .color(selection.stroke.color)
        .strong();
    let button = match icon {
        Some(icon) => egui::Button::new((icon.atom(), text)),
        None => egui::Button::new(text),
    };
    button
        .fill(selection.bg_fill)
        .min_size(vec2(92., design::CONTROL_HEIGHT))
}

pub(super) fn panel_scroll() -> egui::ScrollArea {
    egui::ScrollArea::vertical()
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .auto_shrink(false)
}

pub(super) fn row_label(ui: &mut Ui, text: &str, width: f32) -> Response {
    ui.allocate_ui_with_layout(
        vec2(width, 20.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            ui.add(egui::Label::new(text).sense(Sense::click()))
        },
    )
    .inner
}

fn help(label: &str) -> Option<&'static str> {
    Some(match label {
        "Pattern size" => "Changes the spacing of marks independently of the pixel grid.",
        "Pixel size" => {
            "Sets the pixel grid for every pattern. Lock it to keep the same grid when switching patterns."
        }
        "Angle" => "Turns the screen. In CMYK the four inks keep their angles to each other.",
        "Depth" => {
            "How far light and dark areas bend the pattern. Zero leaves it straight, and below zero bends it the other way."
        }
        "Ink bleed" => "Spreads the ink, as on absorbent paper. Dots grow and neighbours join up.",
        "Spread" => {
            "How strongly colours are mixed by dithering. Zero uses the nearest ink and gives flat areas. 80 and above mixes fully."
        }
        "Colours" => {
            "How many inks to extract. Adding one splits a single colour and leaves the rest in place."
        }
        "Sharpen" => "Strengthens edges before dithering, so detail survives large cells.",
        "Sharpen radius" => "Width of the edges that Sharpen works on.",
        "Denoise / noise" => {
            "Below zero smooths the picture. Above zero adds random grain, which breaks up regular texture."
        }
        _ => return None,
    })
}

pub(super) fn unit(label: &str) -> &'static str {
    match label {
        "Angle" | "Rotation" => "°",
        "Ink bleed" | "Spread" | "Sharpen" | "Denoise / noise" | "Ink density" | "Dot gain"
        | "Softness" | "Paper grain" | "Drift" | "Pressure" | "Dropout" | "Streaks"
        | "Ink amount" | "Midtone amount" | "Shadow amount" | "Alpha cutoff" => "%",
        _ => "",
    }
}

pub(super) fn image_sliders(ui: &mut Ui, p: &mut Params, controls: &[ImageControl]) -> bool {
    let mut shown = false;
    for control in controls {
        if control.applies(p.mode) {
            slider_with_help(
                ui,
                (control.label, control.unit),
                Some(control.help),
                control.value(p),
                control.min..=control.max,
                control.step,
                control.default,
            );
            shown = true;
        }
    }
    shown
}

pub(super) fn slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
    step: f64,
    reset: f64,
) {
    slider_with_help(
        ui,
        (label, unit(label)),
        help(label),
        value,
        range,
        step,
        reset,
    );
}

fn slider_label(ui: &mut Ui, label: &str, help: Option<&str>, width: f32) -> Response {
    row_label(ui, label, width).on_hover_ui(|ui| {
        if let Some(text) = help {
            ui.label(text);
        }
        ui.weak("Double-click to reset");
    })
}

pub(super) fn slider_with_help(
    ui: &mut Ui,
    (label, suffix): (&str, &str),
    help: Option<&str>,
    value: &mut f64,
    range: RangeInclusive<f64>,
    step: f64,
    reset: f64,
) {
    ui.horizontal(|ui| {
        let name = slider_label(ui, label, help, LABEL);
        if name.double_clicked() {
            *value = reset;
        }
        slider_body(ui, value, range, step, reset, suffix);
    });
}

pub(super) fn pattern_slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
    step: f64,
    reset: f64,
    locked: bool,
) -> Response {
    ui.horizontal(|ui| {
        let width = LABEL - 22. - ui.spacing().item_spacing.x;
        let name = slider_label(ui, label, help(label), width);
        if name.double_clicked() {
            *value = reset;
        }
        let (rect, r) = ui.allocate_exact_size(vec2(22., 22.), Sense::click());
        let v = ui.visuals();
        let ink = if locked {
            v.selection.bg_fill
        } else if r.hovered() || r.has_focus() {
            v.strong_text_color()
        } else {
            v.weak_text_color().gamma_multiply(0.75)
        };
        design::hover(ui, &r, rect);
        let centre = rect.center();
        let body = Rect::from_center_size(centre + vec2(0., 2.5), vec2(10., 7.));
        let stroke = Stroke::new(1.3, ink);
        let mut arc = vec![centre + vec2(-3., 0.)];
        for i in 0..=10 {
            let t = std::f32::consts::PI * i as f32 / 10.;
            arc.push(centre + vec2(-3. * t.cos(), -3. - 3. * t.sin()));
        }
        if locked {
            arc.push(centre + vec2(3., 0.));
            ui.painter().rect_filled(body, 1.5, ink);
        } else {
            ui.painter()
                .rect_stroke(body, 1.5, stroke, StrokeKind::Inside);
        }
        ui.painter().add(egui::Shape::line(arc, stroke));
        let action = if locked { "Unlock" } else { "Lock" };
        r.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::Button,
                true,
                locked,
                format!("{action} {label}"),
            )
        });
        let r = r
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if locked {
                format!(
                    "Unlock {label} to adjust each pattern independently.\nOption-click to unlock all."
                )
            } else {
                format!("Keep {label} across patterns, inks and splits.\nOption-click to unlock all.")
            });
        slider_body(ui, value, range, step, reset, unit(label));
        r
    })
    .inner
}

pub(super) enum Heading {
    Browser(bool),
    Section(f32),
    Subsection,
}

pub(super) fn section_icon(pen: &egui::Painter, center: egui::Pos2, title: &str, colour: Color32) {
    let stroke = Stroke::new(1.25, colour);
    let at = |x, y| center + vec2(x, y);
    let line = |points: &[(f32, f32)]| {
        let path = points.iter().map(|&(x, y)| at(x, y)).collect();
        pen.add(egui::Shape::line(path, stroke));
    };
    match title {
        "Pattern" | "Patterns" => {
            for row in 0..3 {
                for col in 0..3 {
                    let radius = 1.85 - 0.30 * (row + col) as f32;
                    let dot = at(5. * col as f32 - 4.5, 5. * row as f32 - 4.5);
                    pen.circle_filled(dot, radius, colour);
                }
            }
        }
        "Colour" | "Palettes" => {
            let tip = at(0., -6.5);
            let base = at(0., 6.);
            for side in [-1., 1.] {
                let curve = egui::epaint::CubicBezierShape::from_points_stroke(
                    [tip, at(side * 1.8, -4.), at(side * 10., 5.5), base],
                    false,
                    Color32::TRANSPARENT,
                    stroke,
                );
                pen.add(curve);
            }
            line(&[(-2.5, 1.25), (-2., 2.5), (-1., 3.25)]);
        }
        "Image" => {
            let frame = Rect::from_center_size(center, vec2(13., 11.));
            pen.rect_stroke(frame, 2., stroke, StrokeKind::Middle);
            pen.circle_filled(at(-2.8, -2.), 1.15, colour);
            line(&[(-5.5, 5.), (1.5, -2.), (6.5, 3.)]);
        }
        "Motion" => {
            pen.circle_stroke(at(2.25, 0.), 4.5, stroke);
            line(&[(-7., 0.), (-4.5, 0.)]);
            for y in [-3.5, 3.5] {
                line(&[(-5.5, y), (-2.5, y)]);
            }
        }
        "Effects" => {
            line(&[(0., -6.), (6.5, -3.), (0., 0.), (-6.5, -3.), (0., -6.)]);
            for y in [0., 3.] {
                line(&[(-6.5, y), (0., y + 3.), (6.5, y)]);
            }
        }
        _ => {}
    }
}

pub(super) fn paint_heading(
    ui: &Ui,
    r: &Response,
    title: &str,
    detail: &str,
    open: bool,
    heading: Heading,
) {
    let main = matches!(heading, Heading::Section(_));
    let highlight = matches!(heading, Heading::Browser(true));
    let v = ui.visuals();
    let bright = r.hovered() || r.has_focus();
    let colour = if r.has_focus() || highlight {
        v.selection.bg_fill
    } else if bright || main {
        v.strong_text_color()
    } else {
        v.text_color()
    };
    let pen = ui.painter();
    let rect = match heading {
        Heading::Section(inset) => r.rect.shrink2(vec2(inset, 0.)),
        _ => r.rect,
    };
    design::hover(ui, r, rect.expand2(vec2(4., 0.)));
    if main {
        section_icon(
            pen,
            rect.left_center() + vec2(25., 0.),
            title,
            v.text_color().gamma_multiply(0.72),
        );
    }
    let middle = rect.center().y;
    let origin = pos2(rect.left() + 6., middle);
    let rotation = egui::emath::Rot2::from_angle(
        ui.ctx().animate_bool_with_time(r.id, open, 0.09) * std::f32::consts::FRAC_PI_2,
    );
    let points = [vec2(-2., -4.), vec2(2., 0.), vec2(-2., 4.)].map(|d| origin + rotation * d);
    pen.add(egui::Shape::line(points.to_vec(), Stroke::new(1.5, colour)));
    let title_rect = pen.text(
        pos2(rect.left() + if main { 38. } else { 18. }, middle),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(if main { design::HEADING } else { design::BODY }),
        colour,
    );
    let info = pen.layout_no_wrap(
        detail.to_owned(),
        FontId::proportional(design::SMALL),
        v.weak_text_color(),
    );
    if title_rect.right() + 10. + info.size().x < rect.right() {
        pen.galley(
            pos2(rect.right() - info.size().x, middle - info.size().y / 2.),
            info,
            v.weak_text_color(),
        );
    }
}

pub(super) fn number(ui: &mut Ui, value: egui::DragValue<'_>, size: Option<[f32; 2]>) -> Response {
    let value = value.update_while_editing(false);
    let r = match size {
        Some(size) => ui.add_sized(size, value),
        None => ui.add(value),
    };
    if r.changed() && !r.dragged() {
        ui.data_mut(|d| d.insert_temp(egui::Id::unique("typed number"), true));
    }
    r
}

pub(super) fn take_typed(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique("typed number")))
        .is_some()
}

fn paint_slider(ui: &Ui, r: &Response, value: f64, range: &RangeInclusive<f64>) {
    let track = r.rect.x_range().shrink(r.rect.height() / 2.5);
    let pos = |v: f64| {
        egui::remap_clamp(
            v as f32,
            *range.start() as f32..=*range.end() as f32,
            track.min..=track.max,
        )
    };
    let (x, y) = (pos(value), r.rect.center().y);
    let bipolar = *range.start() < 0. && *range.end() > 0.;
    let origin = if bipolar { pos(0.) } else { track.min };
    let v = ui.visuals();
    let active = r.hovered() || r.dragged() || r.has_focus();
    let pen = ui.painter();
    let rail = design::rail(v);
    let accent = v.selection.bg_fill;
    pen.hline(track, y, Stroke::new(2., rail));
    if x != origin {
        pen.hline(x.min(origin)..=x.max(origin), y, Stroke::new(2., accent));
        if bipolar {
            pen.vline(
                origin,
                y - 3.5..=y + 3.5,
                Stroke::new(1., v.weak_text_color()),
            );
        }
    }
    let centre = pos2(x, y);
    pen.circle(
        centre,
        if active { 5.5 } else { 4.5 },
        if active { accent } else { v.text_color() },
        Stroke::new(1., v.panel_fill),
    );
    if r.has_focus() {
        pen.circle_stroke(centre, 8., design::accent(v));
    }
}

fn slider_body(
    ui: &mut Ui,
    value: &mut f64,
    range: RangeInclusive<f64>,
    step: f64,
    reset: f64,
    suffix: &str,
) {
    const VALUE_WIDTH: f32 = 60.;
    ui.spacing_mut().slider_width =
        (ui.available_width() - VALUE_WIDTH - ui.spacing().item_spacing.x).max(40.);
    ui.spacing_mut().button_padding = vec2(2., 3.);
    let opacity = ui.opacity();
    ui.set_opacity(0.);
    let r = ui.add(
        egui::Slider::new(value, range.clone())
            .clamping(egui::SliderClamping::Edits)
            .step_by(step)
            .show_value(false),
    );
    ui.set_opacity(opacity);
    paint_slider(ui, &r, *value, &range);
    let accent = ui.visuals().selection.bg_fill;
    let inactive = &mut ui.visuals_mut().widgets.inactive;
    inactive.weak_bg_fill = Color32::TRANSPARENT;
    inactive.bg_stroke = Stroke::NONE;
    if *value != reset {
        inactive.fg_stroke.color = accent;
    }
    number(
        ui,
        egui::DragValue::new(value)
            .range(range)
            .clamp_existing_to_range(false)
            .speed(step)
            .suffix(suffix)
            .max_decimals(2),
        Some([VALUE_WIDTH, 22.0]),
    )
    .on_hover_text("Click to type · Drag to adjust · Shift-drag for fine control");
}

pub(super) fn int_slider(
    ui: &mut Ui,
    label: &str,
    value: &mut usize,
    range: RangeInclusive<usize>,
    reset: usize,
) {
    let mut v = *value as f64;
    slider(
        ui,
        label,
        &mut v,
        *range.start() as f64..=*range.end() as f64,
        1.0,
        reset as f64,
    );
    *value = v.round() as usize;
}

pub(super) fn tonal_swatch(ui: &mut Ui, label: &str, colour: &mut Rgb) -> Response {
    let swatch = ui
        .scope(|ui| {
            ui.spacing_mut().interact_size = vec2(24., 24.);
            super::picker::button(ui, colour)
        })
        .inner;
    let width = LABEL - swatch.rect.width() - ui.spacing().item_spacing.x;
    swatch.on_hover_text(format!(
        "Change {} · #{}",
        label.to_lowercase(),
        super::hex(*colour)
    ));
    row_label(ui, label, width)
}

pub(super) fn tonal_ink(ui: &mut Ui, label: &str, colour: &mut Rgb, amount: &mut f64) {
    ui.horizontal(|ui| {
        if tonal_swatch(ui, label, colour)
            .on_hover_text("Ink amount · Double-click to restore 50")
            .double_clicked()
        {
            *amount = 50.;
        }
        slider_body(ui, amount, 0.0..=100.0, 1.0, 50., "%");
    });
}

pub(super) fn segment<'a>(
    selected: bool,
    text: impl egui::IntoAtoms<'a>,
) -> impl egui::Widget + 'a {
    sized_segment(selected, text, egui::Vec2::ZERO)
}

pub(super) fn sized_segment<'a>(
    selected: bool,
    text: impl egui::IntoAtoms<'a>,
    size: egui::Vec2,
) -> impl egui::Widget + 'a {
    let button = egui::Button::new(text)
        .min_size(size)
        .frame_when_inactive(false);
    move |ui: &mut Ui| {
        if !selected {
            return ui.add(button);
        }
        let (fill, edge) = design::selected_segment(ui.visuals());
        let r = ui.add(button.frame(true).fill(fill).stroke(edge));
        design::focus(ui, &r, r.rect);
        r
    }
}

pub(super) fn segments<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) {
    segments_with_help(ui, value, options, None);
}

pub(super) fn segments_with_help<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    options: &[(T, &str)],
    help: Option<fn(T) -> &'static str>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = design::SEGMENT_GAP;
        let w = (ui.available_width() - design::SEGMENT_GAP * (options.len() - 1) as f32)
            / options.len() as f32;
        for (v, text) in options {
            let response = ui.add_sized(
                [w, ui.spacing().interact_size.y.max(24.)],
                segment(*value == *v, *text),
            );
            if response.clicked() {
                *value = *v;
            }
            if let Some(hint) = help {
                response.on_hover_text(hint(*v));
            }
        }
    });
}

pub(super) fn ramp<const N: usize>(
    ui: &mut Ui,
    label: &str,
    names: [&str; N],
    values: [f64; N],
    defaults: [f64; N],
) -> [f64; N] {
    let mut result = values;
    let mut edit = None;
    ui.horizontal(|ui| {
        if ui
            .add(egui::Label::new(label).sense(Sense::click()))
            .on_hover_text("Double-click to restore the full range")
            .double_clicked()
        {
            result = defaults;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = design::GAP / 2.;
            ui.spacing_mut().button_padding.y = 3.;
            for i in (0..N).rev() {
                let mut value = values[i];
                let r = number(
                    ui,
                    egui::DragValue::new(&mut value)
                        .range(0.0..=255.)
                        .speed(1.)
                        .max_decimals(0),
                    Some([40., 22.]),
                )
                .on_hover_text(names[i]);
                if r.changed() {
                    edit = Some((i, value));
                }
            }
        });
    });
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::drag());
    let track = rect.shrink2(vec2(7., 7.));
    let id = ui.scope_id().with(label);
    let start = if ui.input(|i| i.pointer.primary_down()) {
        ui.data_mut(|d| *d.get_temp_mut_or(id, values))
    } else {
        ui.data_mut(|d| d.remove::<[f64; N]>(id));
        values
    };
    let x_at = |v: f64| egui::lerp(track.x_range(), (v / 255.) as f32);
    if r.dragged()
        && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        && let Some(pos) = r.interact_pointer_pos()
    {
        let distance = |i: usize| (x_at(start[i]) - origin.x).abs();
        let i = (0..N)
            .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
            .unwrap();
        let offset = if distance(i) <= 6. {
            origin.x - x_at(start[i])
        } else {
            0.
        };
        edit = Some((
            i,
            255. * f64::from((pos.x - offset - track.left()) / track.width()),
        ));
    }
    r.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    if let Some((i, value)) = edit {
        let last = N - 1;
        let v = value.round().clamp(0., 255.);
        if i == 0 {
            result[0] = v.min((values[last] - 8.).max(0.));
        } else if i == last {
            result[last] = v.max((values[0] + 8.).min(255.));
        }
        if N == 3 {
            let fraction = (start[1] - start[0]) / (start[2] - start[0]).max(1.);
            let mid = if i == 1 {
                v
            } else {
                (result[0] + fraction * (result[2] - result[0])).round()
            };
            result[1] = mid.clamp(result[0] + 3., result[2] - 3.);
        }
    }
    let mut mesh = Mesh::default();
    for (i, (x, c)) in [
        (track.left(), Color32::BLACK),
        (track.right(), Color32::WHITE),
    ]
    .into_iter()
    .enumerate()
    {
        mesh.colored_vertex(pos2(x, track.top()), c);
        mesh.colored_vertex(pos2(x, track.bottom()), c);
        if i == 1 {
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(1, 2, 3);
        }
    }
    ui.painter().add(mesh);
    for (i, &v) in result.iter().enumerate() {
        let knob = Rect::from_center_size(pos2(x_at(v), rect.center().y), vec2(9., 16.));
        let fill = Color32::from_gray((255 * i / (N - 1)) as u8);
        ui.painter().rect(
            knob,
            design::CHIP,
            fill,
            Stroke::new(design::BORDER, design::ink_on([fill.r(); 3])),
            StrokeKind::Inside,
        );
    }
    result
}

pub(super) const TILE_LABEL_HEIGHT: f32 = 21.;

pub(super) fn tile(
    ui: &mut Ui,
    image: Option<TextureId>,
    label: &str,
    chosen: bool,
    side: f32,
) -> Response {
    image_tile(ui, image, label, chosen, vec2(side, side * 0.58), 0.)
}

pub(super) fn image_tile(
    ui: &mut Ui,
    image: Option<TextureId>,
    label: &str,
    chosen: bool,
    size: egui::Vec2,
    reserved: f32,
) -> Response {
    let crop = (1. - size.y / size.x) * 0.5;
    let size = vec2(size.x, size.y.round());
    let (rect, r) = ui.allocate_exact_size(size + vec2(0., TILE_LABEL_HEIGHT), Sense::click());
    let pic = Rect::from_min_size(rect.min, size);
    let p = ui.painter();
    match image {
        Some(t) => {
            p.image(
                t,
                pic,
                Rect::from_min_max(pos2(0., crop), pos2(1., 1. - crop)),
                Color32::WHITE,
            );
        }
        None => {
            p.rect_filled(pic, design::ARTWORK, ui.visuals().extreme_bg_color);
        }
    }
    let accent = ui.visuals().selection.bg_fill;
    design::thumbnail(ui, &r, pic, chosen);
    let text = if chosen {
        accent
    } else {
        ui.visuals().text_color()
    };
    let font = FontId::proportional(design::SMALL);
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(), font, text);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - reserved);
    let mut title = p.layout_job(job);
    if reserved == 0. && title.elided {
        title = p.layout_no_wrap(
            label.to_owned(),
            FontId::proportional(design::CAPTION),
            text,
        );
    }
    let pos = pos2(rect.left(), rect.bottom() - 1. - title.size().y);
    p.with_clip_rect(rect).galley(pos, title, text);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, label));
    r
}
