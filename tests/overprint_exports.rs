use halfgrain::engine::{RenderRequest, Source, unpack};
use halfgrain::files::{ExportKind, export_batch};
use halfgrain::params::{Mode, Params, hex};
use halfgrain::vector::svg;
use std::{fs, sync::Arc};

fn overprint() -> Params {
    let mut p = Params {
        mode: Mode::Overprint,
        ..Default::default()
    };
    p.overprint.inks[0].colour = [13, 65, 140];
    p.overprint.inks[1].colour = [204, 14, 51];
    p.overprint.inks[1].opacity = 80.;
    p.split.enabled = true;
    p
}

#[test]
fn layer_pngs_keep_both_overlapping_inks_and_the_source_alpha() {
    let bytes: Vec<u8> = (0..=255u8)
        .flat_map(|alpha| (0..=255u8).flat_map(move |v| [v, v, v, alpha]))
        .collect();
    let source = Arc::new(Source::new(256, 256, 256, 256, &bytes));
    let mut p = overprint();
    p.overprint.coverage = 55.;
    let frame = RenderRequest::production(&source, &p, p.output)
        .clean()
        .render()
        .unwrap();
    let dir = std::env::temp_dir().join(format!("hg-overprint-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let job = ExportKind::Layers {
        dir: dir.clone(),
        stem: "proof".into(),
    };
    let paths = export_batch(&[(source, job, p)], |_| {}).unwrap();
    let plates: Vec<_> = paths
        .iter()
        .map(|path| image::open(path).unwrap().into_rgba8())
        .collect();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(plates.len(), 2);
    let masks = frame.masks.unwrap();
    for mask in 0..4 {
        assert!(masks.contains(&mask));
    }
    for (k, plate) in plates.iter().enumerate() {
        assert_eq!(plate.dimensions(), (256, 256));
        let [r, g, b] = unpack(frame.cmyk.unwrap()[1 << k]);
        assert!(paths[k].ends_with(format!("proof-0{}-{}.png", k + 1, hex([r, g, b]))));
        for (i, px) in plate.pixels().enumerate() {
            let expected = if masks[i] & (1 << k) != 0 {
                [r, g, b, (i / 256) as u8]
            } else {
                [0; 4]
            };
            assert_eq!(px.0, expected);
        }
    }
}

#[test]
fn svg_uses_custom_ink_colours_and_honours_transparent_paper() {
    let source = Source::new(3, 1, 3, 1, &[0, 0, 0, 128, 255, 255, 255, 255, 0, 0, 0, 0]);
    let mut p = overprint();
    for knockout in [false, true] {
        p.knockout = knockout;
        let frame = RenderRequest::production(&source, &p, p.output)
            .clean()
            .render()
            .unwrap();
        let mixes = frame.cmyk.unwrap();
        let doc = svg(&frame, &p, false);
        assert!(doc.contains(r#"fill-opacity="0.501961""#));
        assert_eq!(doc.matches("mix-blend-mode:multiply").count(), 2);
        for k in 0..2 {
            let ink = hex(unpack(mixes[1 << k]));
            assert!(doc.contains(&format!(
                r##"inkscape:label="Ink {}" fill="#{}""##,
                k + 1,
                ink
            )));
        }
        assert_eq!(doc.contains("<rect"), !knockout);
        if !knockout {
            let paper = hex(unpack(mixes[0]));
            assert!(doc.contains(&format!(r##"fill="#{paper}""##)));
        }
        let black = svg(&frame, &p, true);
        assert_eq!(black.matches("inkscape:groupmode").count(), 1);
        assert!(black.contains("#000000"));
        assert!(black.contains(r##"fill="#000000"><path d="M0 0h1v1h-1z""##));
    }
}
