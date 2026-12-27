use super::*;

#[derive(Clone, Copy)]
pub(super) enum Icon {
    File,
    Library,
    Styles,
    Variations,
    Undo,
    Redo,
    Fit,
    Export,
    Timeline,
    Preview,
    Zoom,
    PreviousFrame,
    Play,
    Pause,
    NextFrame,
    Edit,
    Done,
    Import,
    Trash,
    Bypass,
    Animate,
    SetKey,
    RemoveKey,
    Video,
    Trim,
}

impl Icon {
    pub(super) fn toolbar_label(self, label: &'static str, compact: bool) -> egui::Atoms<'static> {
        use egui::IntoAtoms;
        if compact {
            label.into_atoms()
        } else {
            (self.atom(), label).into_atoms()
        }
    }

    pub(super) fn atom(self) -> egui::Atom<'static> {
        egui::Atom::paint([14., 14.], move |ui, args| {
            let colour = match self {
                Self::Export => ui.visuals().selection.stroke.color,
                _ => args.fallback_text_color,
            };
            self.paint(ui.painter(), args.rect.center(), colour);
        })
    }

    pub(super) fn paint(self, pen: &egui::Painter, center: Pos2, colour: Color32) {
        let stroke = Stroke::new(1.25, colour);
        let at = |x, y| center + vec2(x, y);
        let line = |points: &[(f32, f32)]| {
            let path = points.iter().map(|&(x, y)| at(x, y)).collect();
            pen.add(egui::Shape::line(path, stroke));
        };
        match self {
            Self::Play | Self::PreviousFrame | Self::NextFrame => {
                let direction = if matches!(self, Self::PreviousFrame) {
                    -1.
                } else {
                    1.
                };
                let step = !matches!(self, Self::Play);
                let x = if step { -5. } else { -4. };
                let tip = if step { 3. } else { 5.5 };
                pen.add(egui::Shape::convex_polygon(
                    vec![
                        at(direction * x, -5.5),
                        at(direction * tip, 0.),
                        at(direction * x, 5.5),
                    ],
                    colour,
                    Stroke::NONE,
                ));
                if step {
                    line(&[(direction * 5., -5.), (direction * 5., 5.)]);
                }
            }
            Self::Pause => {
                for x in [-2.75, 2.75] {
                    pen.rect_filled(
                        Rect::from_center_size(at(x, 0.), vec2(2.75, 10.5)),
                        0.75,
                        colour,
                    );
                }
            }
            Self::Edit => {
                line(&[
                    (-6., 6.),
                    (-5., 2.5),
                    (3.5, -6.),
                    (6., -3.5),
                    (-2.5, 5.),
                    (-6., 6.),
                ]);
                line(&[(1.5, -4.), (4., -1.5)]);
            }
            Self::Done => line(&[(-5.5, 0.), (-1.5, 4.), (5.5, -4.)]),
            Self::Trash => {
                line(&[(-5.5, -3.5), (5.5, -3.5)]);
                line(&[(-2., -3.5), (-2., -5.5), (2., -5.5), (2., -3.5)]);
                line(&[(-4.5, -3.5), (-3.5, 5.5), (3.5, 5.5), (4.5, -3.5)]);
                for x in [-1.5, 1.5] {
                    line(&[(x, -1.5), (x, 3.5)]);
                }
            }
            Self::Bypass => {
                pen.circle_stroke(center, 5.5, stroke);
                line(&[(-3.9, -3.9), (3.9, 3.9)]);
            }
            Self::Animate => {
                line(&[(-6., 4.), (-2., 4.), (2., -4.), (6., -4.)]);
                pen.circle_filled(at(-5., 4.), 1.75, colour);
                pen.circle_filled(at(5., -4.), 1.75, colour);
            }
            Self::SetKey | Self::RemoveKey => {
                line(&[(0., -6.5), (6.5, 0.), (0., 6.5), (-6.5, 0.), (0., -6.5)]);
                line(&[(-2.5, 0.), (2.5, 0.)]);
                if matches!(self, Self::SetKey) {
                    line(&[(0., -2.5), (0., 2.5)]);
                }
            }
            Self::Video => {
                pen.rect_stroke(
                    Rect::from_center_size(at(-2., 0.), vec2(9., 9.)),
                    2.,
                    stroke,
                    StrokeKind::Middle,
                );
                line(&[(2.5, -1.5), (6.5, -4.), (6.5, 4.), (2.5, 1.5)]);
            }
            Self::Trim => {
                for s in [-1., 1.] {
                    line(&[(2. * s, -5.), (5. * s, -5.), (5. * s, 5.), (2. * s, 5.)]);
                }
                line(&[(0., -3.), (0., 3.)]);
            }
            Self::File => {
                line(&[
                    (-6., -2.5),
                    (-6., -5.),
                    (-1.5, -5.),
                    (0.5, -3.),
                    (5., -3.),
                    (6., -2.),
                    (6., 4.),
                    (5., 5.),
                    (-5., 5.),
                    (-6., 4.),
                    (-6., -2.5),
                ]);
                line(&[(-6., -1.), (6., -1.)]);
            }
            Self::Library => {
                for x in [-6., -2.5, 1.] {
                    line(&[(x, -5.5), (x, 5.5)]);
                }
                line(&[(3.5, -5.), (6.5, 5.5)]);
            }
            Self::Styles => {
                for (y, x) in [(-4., -2.), (0., 2.), (4., -1.)] {
                    line(&[(-6., y), (x - 1.5, y)]);
                    line(&[(x + 1.5, y), (6., y)]);
                    pen.circle_stroke(at(x, y), 1.5, stroke);
                }
            }
            Self::Variations => {
                pen.rect_stroke(
                    Rect::from_center_size(at(1.5, -1.5), vec2(10., 8.)),
                    1.5,
                    stroke,
                    StrokeKind::Middle,
                );
                line(&[(-6.5, -2.5), (-6.5, 4.), (-5., 5.5), (3.5, 5.5)]);
            }
            Self::Undo | Self::Redo => {
                let s = if matches!(self, Self::Undo) { 1. } else { -1. };
                line(&[(-2.5 * s, -6.), (-6. * s, -2.5), (-2.5 * s, 1.)]);
                line(&[(-6. * s, -2.5), (s, -2.5)]);
                pen.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    [at(s, -2.5), at(7. * s, -2.5), at(7. * s, 5.), at(s, 5.)],
                    false,
                    Color32::TRANSPARENT,
                    stroke,
                ));
                line(&[(s, 5.), (-2. * s, 5.)]);
            }
            Self::Fit => {
                for x in [-1., 1.] {
                    for y in [-1., 1.] {
                        line(&[(x * 2.5, y * 5.5), (x * 6., y * 5.5), (x * 6., y * 2.)]);
                    }
                }
            }
            Self::Import | Self::Export => {
                let (tip, base) = if matches!(self, Self::Import) {
                    (2., -1.5)
                } else {
                    (-6., -2.5)
                };
                line(&[(-3.5, base), (0., tip), (3.5, base)]);
                line(&[(0., -6.), (0., 2.)]);
                line(&[
                    (-6., 1.),
                    (-6., 5.),
                    (-5., 6.),
                    (5., 6.),
                    (6., 5.),
                    (6., 1.),
                ]);
            }
            Self::Timeline => {
                line(&[(-1., -6.), (-1., 6.)]);
                line(&[(-3., -6.), (1., -6.)]);
                for (x, y, w) in [(-4.5, -1.5, 3.), (3.5, -1.5, 5.), (2.5, 3.5, 3.)] {
                    pen.rect_stroke(
                        Rect::from_center_size(at(x, y), vec2(w, 2.5)),
                        0.75,
                        stroke,
                        StrokeKind::Middle,
                    );
                }
            }
            Self::Preview => {
                pen.rect_stroke(
                    Rect::from_center_size(center, vec2(12., 9.)),
                    2.,
                    stroke,
                    StrokeKind::Middle,
                );
                pen.circle_stroke(center, 2., stroke);
            }
            Self::Zoom => {
                pen.circle_stroke(at(-1.5, -1.5), 4.25, stroke);
                line(&[(1.5, 1.5), (5.5, 5.5)]);
            }
        }
    }
}
