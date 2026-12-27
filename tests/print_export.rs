use halfgrain::engine::{RenderRequest, Source};
use halfgrain::files::{ExportKind, PrintOptions, export_batch};
use halfgrain::params::{Mode, Output, Params, hex};
use std::fs;
use std::io::BufReader;
use std::path::Path;
use std::sync::Arc;

fn print_job(dir: &Path, options: PrintOptions) -> ExportKind {
    ExportKind::Print {
        dir: dir.into(),
        stem: "portrait".into(),
        options,
    }
}

fn overprint() -> Params {
    Params {
        mode: Mode::Overprint,
        ..Params::default()
    }
}

#[test]
fn print_plates_match_clean_overprint_masks_with_dpi_and_white_backing() {
    let dir = std::env::temp_dir().join(format!("hg-screened-{}", std::process::id()));
    let bytes: Vec<_> = (0..256)
        .flat_map(|i| {
            let v = (i % 16 * 17) as u8;
            [v, v, v, (i / 16 * 17) as u8]
        })
        .collect();
    let src = Arc::new(Source::new(16, 16, 16, 16, &bytes));
    let mut p = overprint();
    assert!(p.add_ink() && p.add_ink());
    p.print.enabled = true;
    p.overprint.coverage = 35.;
    p.overprint.inks[0].opacity = 50.;
    p.overprint.inks[2].x = 2.;
    p.overprint.inks[3].angle = 6.;
    p.output = Output::Custom {
        width: 48,
        height: 48,
    };
    let frame = RenderRequest::production(&src, &p, p.output)
        .clean()
        .render()
        .unwrap();
    let mut options = PrintOptions {
        dpi: 600,
        proof: true,
        ..Default::default()
    };
    options.names[0] = "Marine blue".into();
    let paths = export_batch(&[(src, print_job(&dir, options), p.clone())], |_| {}).unwrap();
    assert_eq!(paths.len(), 5);
    assert!(paths[0].ends_with("portrait-plate-01-Marine blue.png"));
    assert!(paths[1].ends_with(format!(
        "portrait-plate-02-{}.png",
        hex(p.overprint.inks[1].colour)
    )));
    assert!(paths[4].ends_with("portrait-proof.png"));
    let masks = frame.masks.unwrap();
    let mut proof = vec![[255_u8; 3]; 48 * 48];
    for (i, path) in paths.iter().enumerate() {
        let image = image::open(path).unwrap();
        assert_eq!((image.width(), image.height()), (48, 48));
        let png = png::Decoder::new(BufReader::new(fs::File::open(path).unwrap()))
            .read_info()
            .unwrap();
        let dpi = png.info().pixel_dims.unwrap();
        assert_eq!(
            (dpi.xppu, dpi.yppu, dpi.unit),
            (23622, 23622, png::Unit::Meter)
        );
        if i == 4 {
            assert_eq!(image.as_rgb8().unwrap().as_raw(), proof.as_flattened());
            continue;
        }
        let ink = p.overprint.inks[i];
        let levels = image.as_luma8().unwrap().as_raw();
        for (j, &level) in levels.iter().enumerate() {
            let alpha = f64::from(frame.px[j] >> 24);
            let density = if masks[j] & (1 << i) == 0 {
                0.
            } else {
                alpha * ink.opacity / 100.
            };
            assert_eq!(level, (255. - density).round() as u8);
            for (v, colour) in proof[j].iter_mut().zip(ink.colour) {
                let absorption = u32::from(255 - colour) * u32::from(255 - level);
                *v = ((u32::from(*v) * (65025 - absorption) + 32512) / 65025) as u8;
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unscreened_files_keep_continuous_tones_and_apply_plate_adjustments() {
    let dir = std::env::temp_dir().join(format!("hg-unscreened-{}", std::process::id()));
    let bytes: Vec<_> = (0..=255_u8).flat_map(|v| [v, v, v, 255]).collect();
    let src = Arc::new(Source::new(256, 1, 256, 1, &bytes));
    let mut p = overprint();
    p.overprint.coverage = 100.;
    p.overprint.inks[1].invert = true;
    p.overprint.inks[1].x = 3.;
    let options = PrintOptions {
        unscreened: true,
        ..Default::default()
    };
    let paths = export_batch(&[(src, print_job(&dir, options), p)], |_| {}).unwrap();
    assert_eq!(paths.len(), 2);
    let read = |i: usize| image::open(&paths[i]).unwrap().into_luma8().into_raw();
    assert_eq!(read(0), (0..=255_u8).collect::<Vec<_>>());
    assert_eq!(
        read(1),
        (0..=255_u8)
            .map(|v| 255 - v.saturating_sub(3))
            .collect::<Vec<_>>()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_print_jobs_and_existing_proofs_leave_no_partial_set() {
    let dir = std::env::temp_dir().join(format!("hg-print-collision-{}", std::process::id()));
    let src = Arc::new(Source::new(1, 1, 1, 1, &[0, 0, 0, 255]));
    let reject = |p, options| {
        assert!(export_batch(&[(src.clone(), print_job(&dir, options), p)], |_| {}).is_err());
    };
    reject(Params::default(), PrintOptions::default());
    reject(
        overprint(),
        PrintOptions {
            dpi: 0,
            ..Default::default()
        },
    );
    let mut options = PrintOptions {
        proof: true,
        ..Default::default()
    };
    options.names[1] = "../unsafe".into();
    reject(overprint(), options.clone());
    assert!(!dir.exists());
    fs::create_dir(&dir).unwrap();
    let proof = dir.join("portrait-proof.png");
    fs::write(&proof, b"old").unwrap();
    options.names[1].clear();
    reject(overprint(), options);
    assert_eq!(fs::read(proof).unwrap(), b"old");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_dir_all(dir).unwrap();
}
