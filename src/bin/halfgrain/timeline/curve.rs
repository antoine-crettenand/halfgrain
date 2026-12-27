use super::*;
use halfgrain::motion::{Ease, Macro};

// Leave room for a diamond at both extremes of the row.
const HEIGHT: f32 = TRACK_HEIGHT - 11.;

fn preview(control: &Macro, moving: Option<(usize, usize)>) -> Cow<'_, Macro> {
    let mut control = Cow::Borrowed(control);
    if let Some((from, to)) = moving
        && from != to
        && let Some(&value) = control.keys.get(&from)
    {
        let keys = &mut control.to_mut().keys;
        keys.remove(&from);
        keys.insert(to, value);
    }
    control
}

// Sample short takes frame for frame. On long takes keep the playhead and
// isolated keys exact, even when a peak falls between two screen samples.
fn frames(
    strip: &drag::Strip,
    control: &Macro,
    current: usize,
    focus: Option<usize>,
) -> Vec<usize> {
    let width = strip.range.span().ceil().max(1.) as usize;
    let step = strip.last.div_ceil(width).max(1);
    let mut frames: Vec<_> = (0..=strip.last).step_by(step).collect();
    if step > 1 {
        if control.keys.len() <= width {
            frames.extend(control.keys.keys().copied());
        } else {
            let mut column = None;
            for &key in control.keys.keys() {
                if column.replace(key / step) != Some(key / step) {
                    frames.push(key);
                }
            }
        }
        frames.extend([strip.last, current]);
        frames.extend(focus);
        frames.sort_unstable();
        frames.dedup();
    }
    frames
}

fn path(
    strip: &drag::Strip,
    timeline: &Timeline,
    control: &Macro,
    current: usize,
    focus: Option<usize>,
) -> (Vec<egui::Pos2>, usize) {
    let (mut low, mut high) = control.range().into_inner();
    // Fit native tracks to their take so a small motion in degrees or pixels is visible.
    if control.single_property().is_some() {
        let values = control.keys.values().map(|v| v.clamp(low, high));
        (low, high) = values.fold((high, low), |(a, b), v| (a.min(v), b.max(v)));
    }
    let frames = frames(strip, control, current, focus);
    let mut points: Vec<egui::Pos2> = Vec::with_capacity(frames.len());
    let mut cursor = 0;
    for frame in frames {
        let value = control.sample_on(timeline, frame);
        let t = if low < high {
            ((value - low) / (high - low)).clamp(0., 1.)
        } else {
            0.5
        };
        let x = strip.x(frame);
        let y = strip.y + HEIGHT * (0.5 - t as f32);
        if control.ease == Ease::Hold
            && let Some(previous) = points.last()
            && previous.y != y
        {
            points.push(pos2(x, previous.y));
        }
        if frame == current {
            cursor = points.len();
        }
        points.push(pos2(x, y));
    }
    (points, cursor)
}

pub(super) fn paint(
    ui: &Ui,
    strip: &drag::Strip,
    timeline: &Timeline,
    control: &Macro,
    current: usize,
    hit: Option<usize>,
    moving: Option<(usize, usize)>,
) {
    let control = preview(control, moving);
    let focus = moving.map(|(_, to)| to).or(hit);
    let (mut points, cursor) = path(strip, timeline, &control, current, focus);
    let pen = ui.painter();
    let v = ui.visuals();
    let accent = v.selection.bg_fill;
    let now = points[cursor];
    let mut keys = control.keys.keys().copied().peekable();
    let mut marks = Vec::new();
    let mut previous = f32::NEG_INFINITY;
    while let Some(f) = keys.next() {
        let x = strip.x(f);
        let next = keys.peek().map_or(f32::INFINITY, |&k| strip.x(k));
        let gap = (next - x).min(x - previous);
        previous = x;
        let selected = moving.map_or(current, |(_, to)| to) == f;
        let major = selected || Some(f) == focus || gap >= 18.;
        if major || gap >= 5. {
            // Hold has two points at a jump. The last one is the new value.
            let p = points.partition_point(|p| p.x <= x);
            marks.push((points[p - 1], major, selected));
        }
    }
    if cursor + 1 < points.len() {
        pen.add(egui::Shape::line(
            points[cursor..].to_vec(),
            Stroke::new(1.3, design::rail(v)),
        ));
    }
    if cursor > 0 {
        points.truncate(cursor + 1);
        pen.add(egui::Shape::line(
            points,
            Stroke::new(1.3, accent.gamma_multiply(0.78)),
        ));
    }
    for (pos, major, selected) in marks {
        if major {
            let ink = if selected {
                accent
            } else {
                v.strong_text_color()
            };
            widgets::diamond(ui, pos, ink, Stroke::NONE);
        } else {
            pen.circle_filled(pos, 1.6, v.weak_text_color());
        }
    }
    if !control.keys.contains_key(&current) && moving.is_none() {
        pen.circle(now, 3., accent, Stroke::new(1., v.window_fill));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use halfgrain::motion::Property;

    fn strip(last: usize) -> drag::Strip {
        drag::Strip {
            range: egui::emath::Rangef::new(0., 400.),
            y: 12.,
            last,
            lane: drag::Lane::Macro(0),
        }
    }

    #[test]
    fn amount_rises_through_the_cursor_and_levels_out_at_the_limits() {
        let mut m = Macro::parameter(Property::Size);
        m.add_target(Property::Blur, 0., 1.);
        m.keys.extend([(0, 0.), (8, 100.)]);
        m.amount_range = [25., 75.];
        let (line, cursor) = path(&strip(8), &Timeline::default(), &m, 4, None);
        assert_eq!(line[cursor], pos2(200., 12.));
        assert_eq!(line[0].y, line[2].y);
        assert_eq!(line[6].y, line[8].y);
        assert_eq!(line[0].y - line[8].y, HEIGHT);
        m.amount_range = [50., 50.];
        let (line, _) = path(&strip(8), &Timeline::default(), &m, 4, None);
        assert!(line.iter().all(|p| p.y == 12.));
    }

    #[test]
    fn a_held_native_key_jumps_at_its_drag_preview_without_editing_the_track() {
        let mut m = Macro::parameter(Property::Angle);
        m.keys.extend([(0, -1.), (8, -2.)]);
        m.ease = Ease::Hold;
        let moved = preview(&m, Some((8, 5)));
        let (line, cursor) = path(&strip(8), &Timeline::default(), &moved, 5, None);
        assert_eq!(line[cursor - 1].x, line[cursor].x);
        assert_eq!(line[cursor].x, 250.);
        assert_eq!(line[cursor].y - line[cursor - 1].y, HEIGHT);
        assert_eq!(m.keys, [(0, -1.), (8, -2.)].into());
    }

    #[test]
    fn trimmed_seamless_curve_uses_the_same_closing_segment_as_playback() {
        let mut m = Macro::parameter(Property::Size);
        m.keys.extend([(0, 1.), (2, 1.), (6, 9.), (9, 1.)]);
        let t = Timeline {
            start_frame: 2,
            frames: 10,
            seamless: true,
            ..Default::default()
        };
        let (line, cursor) = path(&strip(9), &t, &m, 9, None);
        // In a seamless loop the closing value isn't reached until frame ten.
        assert_eq!(line[cursor].y, line[2].y - HEIGHT / 4.);
    }

    #[test]
    fn long_takes_keep_off_grid_peaks_and_the_playhead_at_screen_resolution() {
        let mut m = Macro::parameter(Property::Angle);
        m.keys.extend([(0, 0.), (1234, 90.), (35999, 0.)]);
        let strip = strip(35999);
        let samples = frames(&strip, &m, 5432, None);
        assert!(samples.contains(&1234) && samples.contains(&5432));
        m.keys = (0..36000).map(|i| (i, 1.)).collect();
        let samples = frames(&strip, &m, 5432, Some(1234));
        assert!(samples.len() <= 2 * 400 + 4);
        assert!(samples.contains(&1234) && samples.contains(&5432));
    }
}
