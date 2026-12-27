use halfgrain::{
    engine::{RenderRequest, RenderedFrame, Source, temporal::MotionKind},
    params::{Algorithm, Mode, Output, Params},
};

// The three audited Overprint recipes share the same ink colours and levels.
fn contours(
    size: f64,
    depth: f64,
    mid: f64,
    smoothing: [f64; 3],
    registration: [[f64; 3]; 3],
) -> Params {
    let mut p = Params {
        mode: Mode::Overprint,
        algorithm: Algorithm::Contour,
        size,
        depth,
        mid,
        ..Default::default()
    };
    p.add_ink();
    let inks = [
        ([64, 195, 175], [20., 137., 252.]),
        ([255, 104, 161], [6., 85., 202.]),
        ([255, 196, 54], [3., 104., 219.]),
    ];
    for (i, (colour, levels)) in inks.into_iter().enumerate() {
        let ink = &mut p.overprint.inks[i];
        ink.colour = colour;
        [ink.black, ink.mid, ink.white] = levels;
        [ink.x, ink.y, ink.angle] = registration[i];
        let mut pass = p.pattern_for(0, false);
        pass.shape.smoothing = smoothing[i];
        p.set_pattern_for(i, false, &pass);
    }
    p
}

fn render(src: &Source, p: &Params, limit: bool) -> RenderedFrame {
    let mut p = p.clone();
    for i in 0..3 {
        let mut pass = p.pattern_for(i, false);
        pass.shape.density_limit = if limit { 1. } else { 0. };
        p.set_pattern_for(i, false, &pass);
    }
    let f = RenderRequest::production(src, &p, Output::Source)
        .render()
        .unwrap();
    let masks = f.masks.as_ref().unwrap();
    let palette = f.cmyk.unwrap();
    assert_eq!((f.width, f.height), src.size());
    assert_eq!(masks.len(), f.px.len());
    assert!(masks.contains(&0) && masks.contains(&7));
    assert!(
        masks
            .iter()
            .zip(&f.px)
            .all(|(&m, &px)| m < 8 && px == palette[m as usize])
    );
    f
}

const W: usize = 2048;
const H: usize = 1366;

// Recreate the upper sky of the lake chart. Keep the whole canvas so that
// the guide scale and the centre of rotation of each plate stay unchanged.
fn sky() -> Source {
    let mut rgba = vec![[255; 4]; W * H];
    for (j, row) in rgba.as_chunks_mut::<W>().0.iter_mut().enumerate() {
        let y = (j as f32 + 0.5) * 1000. / H as f32;
        let t = (y / 560.).min(1.);
        let channel = |a: f32, b: f32| (a + (b - a) * t + 0.5) as u8;
        row.fill([
            channel(100., 255.),
            channel(183., 230.),
            channel(195., 186.),
            255,
        ]);
        let cloud = [252, 230, 191, 255];
        for (x, cy, rx, ry, colour) in [
            (1110., 242., 159., 159., [255, 102, 62, 255]),
            (1294., 188., 207., 3.2, cloud),
            (1388., 176., 94., 1., cloud),
            (1151., 198., 56., 1.4, cloud),
        ] {
            let dy = (y - cy) / ry;
            if dy.abs() < 1. {
                let dx = rx * (1. - dy * dy).sqrt();
                let pixel = |x: f32| (x * W as f32 / 1500.).round() as usize;
                row[pixel(x - dx)..pixel(x + dx).min(W)].fill(colour);
            }
        }
    }
    Source::new(W, H, W, H, rgba.as_flattened())
}

// Diagonal neighbours also keep a one-pixel contour connected.
fn isolated(i: usize, width: usize, same: impl Fn(usize) -> bool) -> bool {
    [i - width, i, i + width]
        .into_iter()
        .flat_map(|j| j - 1..=j + 1)
        .all(|j| i == j || !same(j))
}

// Same 3–48 px band outside the upper rim for both recipes.
fn sky_marks(f: &RenderedFrame, bit: u8) -> (usize, f64, f64) {
    let masks = f.masks.as_ref().unwrap();
    let (mut n, mut changes, mut dots, mut ink) = (0, 0, 0, 0);
    for y in 1..229 {
        for x in 1200..1830 {
            let dx = (x as f64 + 0.5) * 1500. / W as f64 - 1110.;
            let dy = (y as f64 + 0.5) * 1000. / H as f64 - 242.;
            let distance = (dx.hypot(dy) - 159.) * W as f64 / 1500.;
            if distance <= 3. || distance >= 48. {
                continue;
            }
            let i = y * W + x;
            n += 1;
            changes += usize::from(f.px[i] != f.px[i - 1]) + usize::from(f.px[i] != f.px[i - W]);
            if masks[i] & bit == 0 {
                continue;
            }
            ink += 1;
            if isolated(i, W, |j| masks[j] & bit != 0) {
                dots += 1;
            }
        }
    }
    assert_eq!(n, 24_850);
    (dots, changes as f64 / (2 * n) as f64, ink as f64 / n as f64)
}

#[test]
fn limiting_contours_avoids_a_halo_of_broken_lines_outside_the_sun() {
    let src = sky();
    let still = [0.; 3];
    let pink = contours(
        3.,
        80.,
        170.,
        [0., 0., 400.],
        [still, still, [0.5, 1., -3.]],
    );
    let yellow = contours(
        8.,
        100.,
        167.,
        [0., 400., 0.],
        [still, [0.5, -1., 3.], [0.5, 1., 0.]],
    );
    for (pair, p, bit, expected) in [(137, pink, 2, 0.10..0.20), (467, yellow, 4, 0.16..0.30)] {
        let (dots, rate, ink) = sky_marks(&render(&src, &p, true), bit);
        assert!(
            expected.contains(&ink),
            "pair {pair} had {ink:.3} ink coverage"
        );
        // The old limiter produced 213 pink or 55 yellow singletons
        // and changed colour on over half of all neighbour comparisons.
        assert!(
            dots < 40 && (0.05..0.40).contains(&rate),
            "pair {pair} had {dots} isolated marks and a colour change rate of {rate:.3}"
        );
    }
}

#[test]
fn narrow_paper_gaps_stay_connected_on_the_dark_side_of_a_curve() {
    const SIDE: usize = 352;
    let radius = |i: usize| {
        let centre = (SIDE - 1) as f64 / 2.;
        let x = (i % SIDE) as f64 - centre;
        let y = (i / SIDE) as f64 - centre;
        x.hypot(y)
    };
    let rgba: Vec<_> = (0..SIDE * SIDE)
        .flat_map(|i| {
            let v = if radius(i) < 88. { 240 } else { 40 };
            [v, v, v, 255]
        })
        .collect();
    let src = Source::new(SIDE, SIDE, SIDE, SIDE, &rgba);
    let mut p = Params {
        algorithm: Algorithm::Contour,
        depth: 80.,
        ..Default::default()
    };
    p.shape.smoothing = 0.;
    p.shape.density_limit = 1.;
    let f = RenderRequest::production(&src, &p, Output::Source)
        .render()
        .unwrap();
    // Measure where the source asks for about 16% paper. Filling in the
    // gaps would hide the old 248 isolated white pixels but darken the band.
    let ring = (0..SIDE * SIDE).filter(|&i| (92.0..132.0).contains(&radius(i)));
    let area = ring.clone().count();
    let white = ring.filter(|&i| f.px[i] == u32::MAX);
    let coverage = white.clone().count() as f64 / area as f64;
    let dots = white
        .filter(|&i| isolated(i, SIDE, |j| f.px[j] == u32::MAX))
        .count();
    assert!(
        (0.10..0.22).contains(&coverage),
        "paper coverage {coverage:.3}"
    );
    assert!(dots < 40, "{dots} isolated paper pixels");
}

#[test]
fn limiting_contours_still_reduces_speckling_on_the_pear_stem() {
    let photo = halfgrain::files::open_bytes(include_bytes!("../assets/sample.jpg")).unwrap();
    let mut p = contours(
        1.,
        40.,
        128.,
        [100., 100., 275.],
        [[0.; 3], [-1., 1., 0.], [2., 0., 0.]],
    );
    p.temporal.kind = MotionKind::Roll;
    p.temporal.amount = 25.;
    p.temporal.speed = 0.05;
    // The original still-life check counts composite colours differing from
    // all four direct neighbours in a fixed 112 × 144 patch.
    let isolated = |limit| {
        let f = render(&photo.source, &p, limit);
        let w = f.width;
        let stem = (296..440).flat_map(|y| (269..381).map(move |x| y * w + x));
        let masks = f.masks.unwrap();
        assert!(stem.clone().filter(|&i| masks[i] == 7).count() > 200);
        assert!(stem.clone().filter(|&i| masks[i] == 0).count() > 1000);
        stem.filter(|&i| {
            [i - 1, i + 1, i - w, i + w]
                .into_iter()
                .all(|j| f.px[i] != f.px[j])
        })
        .count()
    };
    let (before, after) = (isolated(false), isolated(true));
    assert!(before > 1000 && after <= 300, "{before} → {after}");
}
