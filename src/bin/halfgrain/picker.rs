use super::*;
use egui::ecolor::{hsv_from_rgb, rgb_from_hsv};
use halfgrain::params::{Rgb, parse_hex};

#[derive(Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
enum View {
    #[default]
    Spectrum,
    Channels,
    Swatches,
}

fn paint([r, g, b]: Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub(super) fn button(ui: &mut Ui, colour: &mut Rgb) -> egui::Response {
    let mut response = ui.add(
        egui::Button::new("")
            .fill(paint(*colour))
            .min_size(ui.spacing().interact_size),
    );
    let before = *colour;
    egui::Popup::from_toggle_button_response(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .layout(egui::Layout::top_down(egui::Align::Min))
        .width(268.)
        .show(|ui| {
            ui.set_width(268.);
            editor(ui, colour, None);
        });
    if *colour != before {
        response.mark_changed();
    }
    response
}

pub(super) fn editor(ui: &mut Ui, colour: &mut Rgb, sampling: Option<&mut bool>) {
    ui.horizontal(|ui| {
        let (chip, _) = ui.allocate_exact_size(vec2(26., 22.), Sense::hover());
        ui.painter().rect_filled(chip, design::CHIP, paint(*colour));
        ui.painter().rect_stroke(
            chip,
            design::CHIP,
            ui.visuals().window_stroke,
            StrokeKind::Inside,
        );
        ui.label("Ink colour");
        hex_field(ui, colour);
        if let Some(active) = sampling {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(widgets::segment(
                        *active,
                        if *active { "Cancel" } else { "Sample" },
                    ))
                    .on_hover_text("Pick an ink from the original image. Esc cancels.")
                    .clicked()
                {
                    *active = !*active;
                }
            });
        }
    });
    let id = egui::Id::unique("colour picker view");
    let mut view = ui.data_mut(|d| *d.get_persisted_mut_or_default::<View>(id));
    segments(
        ui,
        &mut view,
        &[
            (View::Spectrum, "Spectrum"),
            (View::Channels, "RGB"),
            (View::Swatches, "Swatches"),
        ],
    );
    ui.data_mut(|d| d.insert_persisted(id, view));
    ui.push_id(view as u8, |ui| match view {
        View::Spectrum => spectrum(ui, colour),
        View::Channels => channels(ui, colour),
        View::Swatches => swatches(ui, colour),
    });
}

fn hex_field(ui: &mut Ui, colour: &mut Rgb) {
    let id = ui.scope_id().with("ink hex");
    let mut value = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| format!("#{}", hex(*colour).to_uppercase()));
    let response = ui.add(
        egui::TextEdit::singleline(&mut value)
            .id(id)
            .font(egui::TextStyle::Monospace)
            .desired_width(68.),
    );
    if let Some(rgb) = parse_hex(value.trim()) {
        if response.changed() {
            *colour = rgb;
        }
    } else {
        ui.painter().hline(
            response.rect.x_range(),
            response.rect.bottom(),
            Stroke::new(1., ui.visuals().error_fg_color),
        );
    }
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, value));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    response.on_hover_text("Hex colour · #RRGGBB");
}

fn gradient(ui: &Ui, rect: Rect, steps: u32, colours: impl Fn(f32) -> [Color32; 2]) {
    let mut mesh = egui::Mesh::default();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = egui::lerp(rect.x_range(), t);
        let [top, bottom] = colours(t);
        mesh.colored_vertex(pos2(x, rect.top()), top);
        mesh.colored_vertex(pos2(x, rect.bottom()), bottom);
        if i > 0 {
            let n = 2 * i;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    ui.painter().add(mesh);
}

fn pad(ui: &mut Ui, height: f32) -> (Rect, Option<Vec2>) {
    let (rect, r) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());
    let r = r.on_hover_cursor(egui::CursorIcon::Crosshair);
    let point = r
        .interact_pointer_pos()
        .filter(|_| {
            r.clicked() || (r.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()))
        })
        .map(|p| ((p - rect.min) / rect.size()).clamp(Vec2::ZERO, vec2(1., 1.)));
    (rect, point)
}

fn marker(ui: &Ui, centre: Pos2) {
    ui.painter()
        .circle_stroke(centre, 4.5, Stroke::new(3., Color32::BLACK));
    ui.painter()
        .circle_stroke(centre, 4.5, Stroke::new(1.5, Color32::WHITE));
}

fn rgb(h: f32, s: f32, v: f32) -> Rgb {
    rgb_from_hsv((h, s, v)).map(|x| (x * 255.).round() as u8)
}

fn spectrum(ui: &mut Ui, colour: &mut Rgb) {
    let id = ui.scope_id().with("spectrum");
    let (mut h, mut s, mut v) = hsv_from_rgb(colour.map(|x| f32::from(x) / 255.));
    if let Some((last, hue, sat, val)) = ui.data(|d| d.get_temp::<(Rgb, f32, f32, f32)>(id)) {
        if last == *colour {
            (h, s, v) = (hue, sat, val);
        } else if s == 0. {
            h = hue;
        }
    }
    let (field, sv) = pad(ui, 88.);
    let (strip, hue) = pad(ui, 16.);
    if let Some(p) = sv {
        s = p.x;
        v = 1. - p.y;
    }
    if let Some(p) = hue {
        h = p.x;
    }
    if sv.is_some() || hue.is_some() {
        *colour = rgb(h, s, v);
    }
    ui.data_mut(|d| d.insert_temp(id, (*colour, h, s, v)));
    gradient(ui, field, 32, |x| [paint(rgb(h, x, 1.)), Color32::BLACK]);
    gradient(ui, strip, 6, |x| [paint(rgb(x, 1., 1.)); 2]);
    marker(ui, field.min + field.size() * vec2(s, 1. - v));
    marker(ui, pos2(egui::lerp(strip.x_range(), h), strip.center().y));
}

fn channels(ui: &mut Ui, colour: &mut Rgb) {
    for (index, label) in ["R", "G", "B"].into_iter().enumerate() {
        ui.horizontal(|ui| {
            widgets::row_label(ui, label, 14.);
            let (rect, r) = ui.allocate_exact_size(
                vec2(ui.available_width() - 54., 33.),
                Sense::click_and_drag(),
            );
            let track = rect.shrink2(vec2(4., 9.));
            let r = r.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if (r.clicked()
                || (r.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down())))
                && let Some(p) = r.interact_pointer_pos()
            {
                colour[index] = egui::remap_clamp(p.x, track.x_range(), 0.0..=255.).round() as u8;
            }
            widgets::number(
                ui,
                egui::DragValue::new(&mut colour[index]).range(0..=255),
                Some([46., 22.]),
            );
            gradient(ui, track, 1, |x| {
                let mut c = *colour;
                c[index] = (x * 255.) as u8;
                [paint(c); 2]
            });
            marker(
                ui,
                pos2(
                    egui::lerp(track.x_range(), f32::from(colour[index]) / 255.),
                    track.center().y,
                ),
            );
        });
    }
}

fn swatches(ui: &mut Ui, colour: &mut Rgb) {
    static SHEET: std::sync::OnceLock<[Rgb; 60]> = std::sync::OnceLock::new();
    let sheet = SHEET.get_or_init(|| {
        std::array::from_fn(|i| {
            let column = i % 10;
            if i >= 50 {
                return [(column * 255 / 9) as u8; 3];
            }
            let (light, chroma) = [
                (0.92, 0.055),
                (0.79, 0.12),
                (0.64, 0.20),
                (0.48, 0.14),
                (0.32, 0.08),
            ][i / 10];
            halfgrain::engine::gamut_map(light, chroma, 24. + 36. * column as f64)
        })
    });
    let (rect, point) = pad(ui, 109.);
    let hover = ui
        .rect_contains_pointer(rect)
        .then(|| ui.input(|i| i.pointer.hover_pos()))
        .flatten();
    let size = rect.size() / vec2(10., 6.);
    if let Some(p) = point {
        let col = ((p.x * 10.) as usize).min(9);
        let row = ((p.y * 6.) as usize).min(5);
        *colour = sheet[row * 10 + col];
    }
    for (i, &ink) in sheet.iter().enumerate() {
        let origin = rect.min + size * vec2((i % 10) as f32, (i / 10) as f32);
        let chip = Rect::from_min_size(origin, size).shrink(1.);
        ui.painter().rect_filled(chip, design::CHIP, paint(ink));
        if hover.is_some_and(|p| chip.contains(p)) {
            ui.painter().rect_stroke(
                chip.expand(0.5),
                design::CHIP,
                Stroke::new(design::BORDER, ui.visuals().weak_text_color()),
                StrokeKind::Inside,
            );
        }
        if ink == *colour {
            marker(ui, chip.center());
        }
    }
}

pub(super) fn sample(ui: &Ui, canvas: &egui::Response, area: Rect, source: &Source) -> Option<Rgb> {
    let pos = canvas.hover_pos().filter(|p| area.contains(*p))?;
    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    let rel = (pos - area.min) / area.size();
    let (w, h) = source.raster_size();
    let x = ((rel.x * w as f32) as usize).min(w - 1);
    let y = ((rel.y * h as f32) as usize).min(h - 1);
    let colour = source.rgb_at(x, y).map(|v| v.round() as u8);
    let pen = ui.painter().with_clip_rect(canvas.rect);
    let offset = vec2(
        if pos.x + 110. > canvas.rect.right() {
            -108.
        } else {
            14.
        },
        if pos.y < canvas.rect.top() + 40. {
            16.
        } else {
            -38.
        },
    );
    let tag = Rect::from_min_size(pos + offset, vec2(94., 25.));
    pen.rect_filled(tag, 4., Color32::from_gray(28));
    pen.rect_filled(
        Rect::from_min_size(tag.min + vec2(4., 4.), vec2(17., 17.)),
        2.,
        paint(colour),
    );
    pen.text(
        tag.left_center() + vec2(27., 0.),
        egui::Align2::LEFT_CENTER,
        format!("#{}", hex(colour).to_uppercase()),
        egui::FontId::monospace(design::SMALL),
        Color32::WHITE,
    );
    canvas.clicked().then_some(colour)
}
