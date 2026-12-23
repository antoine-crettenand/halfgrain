use halfgrain::engine::{RenderRequest, Source};
use halfgrain::files;
use halfgrain::params::*;

fn picture(alpha: bool) -> Source {
    let (w, h) = (97, 301);
    let px: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let v = (x * 255 / w) as u8;
            let a = if alpha { (y * 255 / h) as u8 } else { 255 };
            [v, 255 - v, (y / 2) as u8, a]
        })
        .collect();
    Source::new(w, h, w, h, &px)
}

#[test]
fn png_export_is_lossless() {
    let mut cases = vec![
        ("tonal", Params::default(), false),
        (
            "rgb",
            Params {
                mode: Mode::Rgb,
                ..Params::default()
            },
            false,
        ),
        (
            "indexed",
            Params {
                mode: Mode::Indexed,
                colours: 12,
                ..Params::default()
            },
            false,
        ),
        (
            "transparent",
            Params {
                alpha_mode: AlphaMode::Preserve,
                ..Params::default()
            },
            true,
        ),
    ];
    let mut print = Params::default();
    print.print.enabled = true;
    cases.push(("print", print, false));
    let dir = std::env::temp_dir().join(format!("hg-png-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, p, alpha) in cases {
        let src = picture(alpha);
        let want = RenderRequest::production(&src, &p, p.output)
            .render()
            .unwrap();
        let path = dir.join(format!("{name}.png"));
        files::export_batch(
            &[(
                std::sync::Arc::new(src),
                files::ExportKind::Image(path.clone()),
                p,
            )],
            |_| {},
        )
        .unwrap();
        let got = image::open(&path).unwrap().to_rgba8();
        let colours: std::collections::HashSet<_> = want.px.iter().collect();
        println!("{name}: {} colours", colours.len());
        assert_eq!(
            (got.width() as usize, got.height() as usize),
            (want.width, want.height)
        );
        for (i, (g, w)) in got.pixels().zip(&want.px).enumerate() {
            assert_eq!(g.0, w.to_le_bytes(), "{name} pixel {i}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
