use halfgrain::{
    engine::{Quality, RenderRequest, Source},
    params::{
        Algorithm::{Braille, Teletext},
        Mode, Output, Params, Shape,
    },
};

// Only the long side sets the glyph scale. Short strips keep the audited
// stamp dimensions without rendering a whole photograph for each case.
fn chart(width: usize) -> Source {
    let height = 256;
    let pixels = (0..width * height)
        .flat_map(|i| {
            let v = if i % width < width.div_ceil(2) {
                0
            } else {
                255
            };
            [v, v, v, 255]
        })
        .collect::<Vec<_>>();
    Source::new(width, height, width, height, &pixels)
}

#[test]
fn narrow_dots_and_gapped_tiles_keep_ink_and_clear_paper() {
    // The nine failures in the source-size audit reduce to seven distinct
    // geometries. Cases 95, 2789 and 6893 share the first row.
    for width in [1200, 2048] {
        let src = chart(width);
        for (algorithm, size, pixel, aspect, weight, gap, dither) in [
            (Braille, 1., 25., 100., 100., 0., 50.),
            (Braille, 1., 25., 100., 50., 0., 50.),
            (Braille, 1., 25., 100., 0., 0., 100.),
            (Braille, 5.5, 3., 28., 50., 0., 76.),
            (Braille, 25., 25., 400., 50., 0., 50.),
            (Braille, 1., 1., 100., 18., 0., 17.),
            (Teletext, 1., 25., 100., 50., 100., 50.),
        ] {
            let p = Params {
                algorithm,
                size,
                pixel,
                knockout: true,
                shape: Shape {
                    glyph_aspect: aspect,
                    glyph_weight: weight,
                    glyph_gap: gap,
                    glyph_dither: dither,
                    ..Default::default()
                },
                ..Default::default()
            };
            let frame = RenderRequest::production(&src, &p, Output::Source)
                .render()
                .unwrap();
            let mut rows = frame.px.chunks_exact(width);
            let label = format!(
                "{algorithm:?} {width}px size {size} pixel {pixel} aspect {aspect} weight {weight}"
            );
            assert!(
                rows.clone()
                    .any(|row| row[..width / 4].iter().any(|v| v >> 24 != 0)),
                "missing ink on {label}"
            );
            assert!(
                rows.all(|row| row[3 * width / 4..].iter().all(|v| v >> 24 == 0)),
                "ink on paper on {label}"
            );
        }
    }
}

#[test]
fn both_braille_plates_survive_the_height_rounding_boundary() {
    let mut p = Params {
        algorithm: Braille,
        mode: Mode::Overprint,
        size: 1.,
        pixel: 1.,
        knockout: true,
        shape: Shape {
            glyph_weight: 18.,
            glyph_dither: 17.,
            ..Default::default()
        },
        ..Default::default()
    };
    p.set_pattern_for(1, false, &p.pattern_for(0, false));

    // A one-column change in case 7255 moves the dot grid from 4×8 to 5×9.
    for width in [1699, 1700] {
        let src = std::sync::Arc::new(chart(width));
        let frame = RenderRequest::production(&src, &p, Output::Source)
            .render()
            .unwrap();
        let masks = frame.masks.as_ref().unwrap();
        assert!(masks.contains(&3), "missing overlapping ink at {width}px");
        assert!(
            frame
                .px
                .iter()
                .zip(masks)
                .all(|(&px, &mask)| (px >> 24 != 0) == (mask != 0))
        );
        let preview = RenderRequest::preview(&src, &p, Quality::Full, 2048)
            .render()
            .unwrap();
        assert!(frame.px == preview.px && frame.masks == preview.masks);
    }
}
