use halfgrain::{
    engine::{Quality, RenderContext, RenderRequest, Source},
    params::{Algorithm, Mode, Output, Params},
};
use std::{hint::black_box, sync::Arc, time::Instant};

fn main() {
    let halftone = std::env::args().any(|arg| arg == "--halftone");
    let (w, h) = (2560, 1440);
    let bytes: Vec<_> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [(x / 10) as u8, (y / 6) as u8, ((x ^ y) / 4) as u8, 255]
        })
        .collect();
    let src = Arc::new(Source::new(w, h, w, h, &bytes));
    drop(bytes);
    let proxy = Arc::new(src.proxy());
    for quality in [Quality::Draft, Quality::Standard] {
        for slider in ["hue", "spread", "angle"] {
            if halftone && slider != "angle" {
                continue;
            }
            let mut ctx = RenderContext::default();
            ctx.set_proxy(&src, &proxy);
            let start = Params {
                algorithm: if slider == "angle" {
                    Algorithm::Dots45
                } else {
                    Algorithm::Bayer4
                },
                mode: if slider == "angle" {
                    Mode::Tonal
                } else {
                    Mode::Indexed
                },
                output: Output::Source,
                colours: 8,
                size: 3.,
                ..Default::default()
            };
            let mut times = Vec::new();
            for n in 0..33 {
                let mut p = start.clone();
                let t = Instant::now();
                match slider {
                    "hue" => {
                        p.hue = n as f64 + 1.;
                        p.palette = Some(ctx.drag_palette(&src, &start, &p));
                    }
                    "spread" => p.spread = n as f64 + 1.,
                    _ => p.angle = n as f64 + 1.,
                }
                let frame = ctx
                    .render(RenderRequest::preview(&src, &p, quality, 8192))
                    .unwrap();
                let ms = t.elapsed().as_secs_f64() * 1000.;
                black_box(frame);
                if n > 0 {
                    times.push(ms);
                }
            }
            times.sort_by(f64::total_cmp);
            println!(
                "{quality:?} {slider:6} median {:6.2} ms  p95 {:6.2} ms",
                (times[15] + times[16]) / 2.,
                times[30]
            );
        }
    }
}
