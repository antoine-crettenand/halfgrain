use super::*;

impl App {
    fn sampling_ink(&mut self, ui: &Ui) -> bool {
        if self.workspace.hide_right
            || self.store.active.params.mode != Mode::Indexed
            || self.palettes.adjustment.is_some()
            || self.selected.last().copied() != self.palettes.sampling
            || ui.input(|i| i.key_pressed(Key::Escape) || i.pointer.secondary_clicked())
        {
            self.palettes.sampling = None;
        }
        self.palettes.sampling.is_some()
    }
    pub(super) fn stage(&mut self, ui: &mut Ui, framing: Rect) {
        let (rect, r) = canvas_frame(ui);
        let sampling = self.doc().is_some() && self.sampling_ink(ui);
        let painting = self.editing_field(ui, sampling);
        let target = self.pattern_target();
        let Some((d, editor)) = self.store.editing() else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Drop an image or video here or press ⌘O",
                egui::FontId::proportional(design::BODY),
                ui.visuals().text_color(),
            );
            return;
        };
        let framing = Rect::from_x_y_ranges(framing.x_range(), rect.y_range());
        let video = self.studio.player.original.as_ref();
        let (source, original_tex) = video.map_or((&d.source, &d.original), |(s, t)| (s, t));
        let original = sampling || self.workspace.show_original(ui);
        let preview = self.preview.frame().filter(|_| !original);
        let divider = split_divider(ui, rect, &mut self.workspace, preview.is_some());
        let (width, height) = preview.map_or_else(|| source.size(), |frame| frame.cover);
        let size = vec2(width as f32, height as f32);

        self.workspace.unit = source.size().0 as f32 / size.x;
        let area = canvas_area(
            ui,
            &r,
            framing,
            size,
            painting,
            &mut self.workspace,
            &mut self.view,
        );
        let painter = ui.painter().with_clip_rect(rect.intersect(area));
        let centre = canvas_centre(
            ui,
            area,
            rect,
            target,
            &mut editor.params,
            original || painting,
            self.workspace.preview_mode(),
        );
        if source.has_alpha() || editor.params.knockout {
            checker(&painter, rect.intersect(area), area.min);
        }
        let image = CanvasImage {
            source,
            original_tex,
            area,
            tiled: video.is_none() && !Arc::ptr_eq(&d.source, &d.proxy),
        };
        image.display(
            &painter,
            &mut self.original_tiles,
            preview.map(|frame| &frame.texture),
            original,
            divider,
            d.book.reference.as_ref(),
        );
        if let Some(x) = divider {
            draw_divider(ui, rect, x);
        }
        draw_canvas_handles(ui, rect, centre, r.hovered());

        if painting {
            self.field_canvas(ui, &r, area);
        } else if let Some(colour) = image.sample(ui, &r, sampling) {
            self.sample_ink(colour);
        }
    }
}

fn canvas_centre(
    ui: &mut Ui,
    area: Rect,
    rect: Rect,
    target: patterns::Target,
    params: &mut Params,
    original: bool,
    mode: Preview,
) -> Option<(Pos2, bool)> {
    (!original && mode != Preview::Adjusted && target.algorithm(params).has_centre())
        .then(|| target.edit(params, |p| pattern_centre(ui, area, rect, &mut p.shape)))
}

fn canvas_frame(ui: &mut Ui) -> (Rect, egui::Response) {
    let (rect, r) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    ui.painter().rect_filled(
        rect,
        0.0,
        if ui.visuals().dark_mode {
            Color32::from_gray(22)
        } else {
            Color32::from_gray(206)
        },
    );
    r.clone().on_hover_cursor(if r.dragged() {
        egui::CursorIcon::Grabbing
    } else {
        egui::CursorIcon::Grab
    });
    (rect, r)
}

type Tiles = HashMap<(usize, usize), TextureHandle>;

struct CanvasImage<'a> {
    source: &'a Source,
    original_tex: &'a TextureHandle,
    area: Rect,
    tiled: bool,
}
impl CanvasImage<'_> {
    fn sample(&self, ui: &mut Ui, r: &egui::Response, enabled: bool) -> Option<[u8; 3]> {
        if enabled {
            picker::sample(ui, r, self.area, self.source)
        } else {
            None
        }
    }
    fn display(
        &self,
        painter: &egui::Painter,
        tiles: &mut Tiles,
        preview: Option<&TextureHandle>,
        original: bool,
        divider: Option<f32>,
        reference: Option<&TextureHandle>,
    ) {
        match (preview, divider) {
            (Some(texture), Some(x)) => self.paint_split(painter, texture, reference, x, tiles),
            (Some(texture), None) => self.paint(painter, texture),
            (None, _) if original => self.paint_source(painter, tiles),
            (None, _) => self.paint(painter, self.original_tex),
        }
    }

    fn paint(&self, painter: &egui::Painter, texture: &TextureHandle) {
        painter.image(texture.id(), self.area, FULL_UV, Color32::WHITE);
    }
    fn paint_source(&self, painter: &egui::Painter, tiles: &mut Tiles) {
        let (w, h) = self.source.raster_size();
        let scale = self.area.size() / vec2(w as f32, h as f32);
        if self.tiled && scale.max_elem() * painter.ctx().pixels_per_point() >= 0.999 {
            draw_original(painter, self.source, tiles, self.area, scale);
        } else {
            self.paint(painter, self.original_tex);
        }
    }
    fn paint_split(
        &self,
        painter: &egui::Painter,
        preview: &TextureHandle,
        reference: Option<&TextureHandle>,
        divider: f32,
        tiles: &mut Tiles,
    ) {
        let mut right = painter.clip_rect();
        right.min.x = right.min.x.max(divider);
        self.paint(&painter.with_clip_rect(right), preview);
        let mut left = painter.clip_rect();
        left.max.x = left.max.x.min(divider);
        let left = painter.with_clip_rect(left);
        if let Some(texture) = reference {
            self.paint(&left, texture);
        } else {
            self.paint_source(&left, tiles);
        }
    }
}
fn split_divider(
    ui: &mut Ui,
    rect: Rect,
    workspace: &mut Workspace,
    has_preview: bool,
) -> Option<f32> {
    if workspace.preview_mode() != Preview::Split || !has_preview {
        return None;
    }
    let position = &mut workspace.split;
    let divider = rect.left() + rect.width() * position.unwrap_or(0.5);
    let handle = ui
        .interact(
            Rect::from_center_size(pos2(divider, rect.center().y), vec2(18., rect.height())),
            ui.scope_id().with("wipe"),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
        .on_hover_text("Drag to compare · Double-click to centre");
    if handle.double_clicked() {
        *position = None;
    } else if handle.dragged()
        && let Some(p) = handle.interact_pointer_pos()
    {
        *position = Some(((p.x - rect.left()) / rect.width()).clamp(0.02, 0.98));
    }
    Some(rect.left() + rect.width() * position.unwrap_or(0.5))
}
fn canvas_area(
    ui: &Ui,
    r: &egui::Response,
    framing: Rect,
    size: Vec2,
    painting: bool,
    workspace: &mut Workspace,
    view: &mut Option<(f32, Vec2)>,
) -> Rect {
    let rect = r.rect;
    let fit = {
        let room = (framing.size() - Vec2::splat(36.0)).max(Vec2::splat(20.0));
        let z = (room.x / size.x).min(room.y / size.y);
        (z, framing.center().to_vec2() - size * z / 2.)
    };
    let unit = workspace.unit;
    let (mut z, mut at) = view.map_or(fit, |(z, at)| (z * unit, at));
    if !at.is_finite() {
        at = rect.center().to_vec2() - size * z / 2.;
        *view = Some((z / unit, at));
    }
    if r.dragged() && (!painting || r.dragged_by(egui::PointerButton::Secondary)) {
        at += r.drag_delta();
        *view = Some((z / unit, at));
    }
    let mut zoom_around = |p: Vec2, k: f32| {
        if k != 1.0 {
            let next = (z * k).clamp(0.01, 64.0);
            at = p - (p - at) * (next / z);
            z = next;
            *view = Some((z / unit, at));
        }
    };
    zoom_around(
        rect.center().to_vec2(),
        workspace.zoom_by.take().unwrap_or(1.),
    );
    if let Some(p) = r.hover_pos() {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
        zoom_around(p.to_vec2(), pinch * (scroll * 0.004).exp());
    }
    let ppp = ui.ctx().pixels_per_point();
    if workspace.zoom != z {
        workspace.zoom = z;
        ui.ctx().request_repaint();
    }
    let origin = if (z * ppp - 1.).abs() < 0.0001 {
        pos2((at.x * ppp).round() / ppp, (at.y * ppp).round() / ppp)
    } else {
        at.to_pos2()
    };
    Rect::from_min_size(origin, size * z)
}
fn pattern_centre(
    ui: &mut Ui,
    area: Rect,
    rect: Rect,
    shape: &mut halfgrain::params::Shape,
) -> (Pos2, bool) {
    let place = |s: &halfgrain::params::Shape| {
        area.min
            + area.size()
                * vec2(
                    0.5 + s.centre_x as f32 / 100.,
                    0.5 + s.centre_y as f32 / 100.,
                )
    };
    let handle = ui
        .interact(
            Rect::from_center_size(place(shape), Vec2::splat(24.)).intersect(rect),
            ui.scope_id().with("pattern centre"),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::Move)
        .on_hover_text("Drag to move the centre. Double-click to put it back.");
    if handle.double_clicked() {
        (shape.centre_x, shape.centre_y) = (0., 0.);
    } else if handle.drag_delta() != Vec2::ZERO
        && let Some(at) = handle.interact_pointer_pos()
    {
        let at = (at - area.min) / area.size() * 100. - Vec2::splat(50.);
        let snap = |v: f32| (f64::from(v) * 2.).round().clamp(-200., 200.) / 2.;
        (shape.centre_x, shape.centre_y) = (snap(at.x), snap(at.y));
    }
    (place(shape), handle.hovered() || handle.dragged())
}
fn draw_canvas_handles(ui: &Ui, rect: Rect, centre: Option<(Pos2, bool)>, hovered: bool) {
    if let Some((at, active)) = centre
        && (active || hovered)
    {
        let pen = ui.painter().with_clip_rect(rect);
        let accent = ui.visuals().selection.bg_fill;
        pen.circle(
            at,
            11.,
            Color32::from_black_alpha(if active { 220 } else { 190 }),
            Stroke::new(1.5, if active { accent } else { Color32::WHITE }),
        );
        pen.circle_filled(at, 3., if active { accent } else { Color32::WHITE });
    }
    if ui.input(|i| !i.raw.hovered_files.is_empty()) {
        ui.painter().rect_stroke(
            rect.shrink(10.0),
            8.0,
            Stroke::new(4.0, ui.visuals().selection.bg_fill),
            StrokeKind::Inside,
        );
    }
}

fn draw_divider(ui: &Ui, rect: Rect, divider: f32) {
    let pen = ui.painter();
    pen.vline(
        divider,
        rect.y_range(),
        Stroke::new(3., Color32::from_black_alpha(140)),
    );
    pen.vline(divider, rect.y_range(), Stroke::new(1., Color32::WHITE));
    let center = pos2(divider, rect.center().y);
    pen.circle(
        center,
        10.,
        Color32::from_gray(35),
        Stroke::new(1., Color32::WHITE),
    );
    for dx in [-2., 2.] {
        pen.vline(
            divider + dx,
            center.y - 4.0..=center.y + 4.,
            Stroke::new(1., Color32::WHITE),
        );
    }
}

pub(super) fn draw_original(
    painter: &egui::Painter,
    src: &Source,
    cache: &mut Tiles,
    area: Rect,
    z: Vec2,
) {
    const TILE: usize = 512;
    let visible = painter.clip_rect();
    if !visible.is_positive() {
        return;
    }
    let first = (visible.min - area.min) / z;
    let end = (visible.max - area.min) / z;
    let (width, height) = src.raster_size();
    let xs = (first.x as usize / TILE)..((end.x.ceil() as usize).min(width).div_ceil(TILE));
    let ys = (first.y as usize / TILE)..((end.y.ceil() as usize).min(height).div_ceil(TILE));
    cache.retain(|(x, y), _| xs.contains(x) && ys.contains(y));
    for ty in ys {
        for tx in xs.clone() {
            let (x, y) = (tx * TILE, ty * TILE);
            let (w, h) = ((width - x).min(TILE), (height - y).min(TILE));
            let texture = cache.entry((tx, ty)).or_insert_with(|| {
                let mut bytes = Vec::with_capacity(w * h * 4);
                for row in y..y + h {
                    for col in x..x + w {
                        bytes.extend_from_slice(&src.rgba8(col, row));
                    }
                }
                painter.ctx().load_texture(
                    "Original tile",
                    egui::ColorImage::from_rgba_unmultiplied([w, h], &bytes),
                    TextureOptions::NEAREST,
                )
            });
            painter.image(
                texture.id(),
                Rect::from_min_size(
                    area.min + vec2(x as f32, y as f32) * z,
                    vec2(w as f32, h as f32) * z,
                ),
                FULL_UV,
                Color32::WHITE,
            );
        }
    }
}

pub(super) fn checker(p: &egui::Painter, area: Rect, origin: Pos2) {
    let p = p.with_clip_rect(p.clip_rect().intersect(area));
    p.rect_filled(area, 0.0, Color32::from_gray(235));
    const S: f32 = 10.0;
    let first = ((area.min - origin) / S).floor();
    let count = (area.size() / S).ceil() + Vec2::splat(1.0);
    for j in 0..count.y as i32 {
        for i in 0..count.x as i32 {
            let (cx, cy) = (first.x as i32 + i, first.y as i32 + j);
            if (cx + cy) % 2 == 0 {
                p.rect_filled(
                    Rect::from_min_size(origin + vec2(cx as f32, cy as f32) * S, Vec2::splat(S)),
                    0.0,
                    Color32::from_gray(190),
                );
            }
        }
    }
}
