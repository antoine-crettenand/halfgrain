use halfgrain::engine::{Memory, RenderRequest, Source, unpack};
use halfgrain::params::*;

const W: usize = 320;
const H: usize = 160;

fn frame(n: usize, noise: f64, bar: Option<usize>) -> Source {
    let px: Vec<u8> = (0..W * H)
        .flat_map(|i| {
            let (x, y) = (i % W, i / W);
            let mut v = 30. + 190. * (x + y / 2) as f64 / (W + H / 2) as f64;
            let h = (x as u32)
                .wrapping_mul(374_761_393)
                .wrapping_add((y as u32).wrapping_mul(668_265_263))
                .wrapping_add((n as u32).wrapping_mul(2_246_822_519));
            let h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
            v += (f64::from(h ^ (h >> 16)) / 4_294_967_296.0 - 0.5) * 2. * noise;
            if let Some(b) = bar
                && x >= b
                && x < b + 24
            {
                v = 250.;
            }
            let v = v.round().clamp(0., 255.) as u8;
            [v, v, v, 255]
        })
        .collect();
    Source::new(W, H, W, H, &px)
}

fn params(mode: Mode) -> Params {
    Params {
        size: 1.0,
        sharpen: 0.0,
        mode,
        inks: 1,
        highlights: [255; 3],
        background: [0; 3],
        colours: 4,
        algorithm: Algorithm::ALL[0],
        output: Output::Native(1),
        ..Params::default()
    }
}

fn sequence(p: &Params, smoothing: f64, noise: f64, frames: usize) -> (f64, f64) {
    let mut memory = Memory::default();
    let mut last: Option<Vec<u32>> = None;
    let (mut changed, mut bright, mut count) = (0usize, 0f64, 0usize);
    for n in 0..frames {
        let f = RenderRequest::production(&frame(n, noise, None), p, p.output)
            .temporal(smoothing, &mut memory)
            .render()
            .unwrap();
        if let Some(l) = &last {
            let far = |a: u32, b: u32| {
                let (a, b) = (unpack(a), unpack(b));
                (0..3).any(|k| a[k].abs_diff(b[k]) > 24)
            };
            changed += f.px.iter().zip(l).filter(|(a, b)| far(**a, **b)).count();
            count += f.px.len();
        }
        bright += f.px.iter().map(|v| f64::from(unpack(*v)[0])).sum::<f64>() / f.px.len() as f64;
        last = Some(f.px);
    }
    (changed as f64 / count as f64, bright / frames as f64)
}

#[test]
fn smoothed_shimmer_reduces_diffusion_flicker_across_the_loop_seam() {
    use halfgrain::engine::temporal::{MotionKind, Temporal};
    use halfgrain::motion::Timeline;
    let src = frame(0, 0., None);
    let base = Params {
        algorithm: Algorithm::FloydSteinberg,
        temporal: Temporal {
            kind: MotionKind::Shimmer,
            amount: 20.,
            ..Default::default()
        },
        ..params(Mode::Tonal)
    };
    let changes = |smoothing| {
        let t = Timeline {
            frames: 48,
            fps: 24,
            seamless: true,
            smoothing,
            ..Default::default()
        };
        let reference = t.smoothing_reference(&src, &base, None, None);
        let mut memory = Memory::default();
        let mut render = |i| {
            let p = t.sample(&base, i);
            RenderRequest::production(&src, &p, p.output)
                .animation(t.smoothing_amount(p.mode), &mut memory, reference.as_ref())
                .render()
                .unwrap()
                .px
        };
        let first = render(0);
        let mut prev = first.clone();
        let mut steps = Vec::new();
        for i in 1..=t.frames {
            let next = render(i);
            steps.push(
                prev.iter().zip(&next).filter(|(a, b)| a != b).count() as f64 / first.len() as f64,
            );
            prev = next;
        }
        assert!(prev == first);
        let seam = steps.pop().unwrap();
        (steps.iter().sum::<f64>() / steps.len() as f64, seam)
    };
    let (plain, _) = changes(0.);
    let (average, seam) = changes(50.);
    println!("Shimmer: {plain:.4} → {average:.4} changed, {seam:.4} across seam");
    assert!(average > 0. && average < plain * 0.8);
    assert!((0.85..1.15).contains(&(seam / average)));
}

#[test]
fn loop_preview_rebuilds_for_a_new_picture_and_releases_history_on_exit() {
    use halfgrain::engine::{Quality, RenderContext, temporal::MotionKind};
    use std::sync::Arc;
    let mut context = RenderContext::default();
    let mut memory = Memory::default();
    let still = params(Mode::Tonal);
    let mut moving = still.clone();
    moving.temporal.kind = MotionKind::Drift;
    let first = Arc::new(frame(0, 0., None));
    let second = Arc::new(frame(1, 5., Some(80)));
    for (src, side) in [
        (&first, 1024),
        (&second, 1024),
        (&second, 100),
        (&second, 1024),
    ] {
        let request = || RenderRequest::preview(src, &moving, Quality::Standard, side);
        let render = |ctx: &mut RenderContext, m: &mut Memory| {
            ctx.render(request().animation(0.7, m, Some(&still)))
                .unwrap()
                .px
        };
        let expected = render(&mut RenderContext::default(), &mut Memory::default());
        assert!(render(&mut context, &mut memory) == expected);
        context
            .preview_adjusted(request().animation(0.7, &mut memory, Some(&still)))
            .unwrap();
        assert!(render(&mut context, &mut memory) == expected);
    }
    let request = || RenderRequest::preview(&second, &moving, Quality::Standard, 1024);
    let resumed = context
        .render(request().temporal(0.7, &mut memory))
        .unwrap();
    assert!(resumed.px == request().render().unwrap().px);
}

#[test]
fn zero_smoothing_matches_a_still_render() {
    let p = params(Mode::Tonal);
    let mut memory = Memory::default();
    for n in 0..3 {
        let src = frame(n, 3., None);
        let a = RenderRequest::production(&src, &p, p.output)
            .temporal(0., &mut memory)
            .render()
            .unwrap();
        let b = RenderRequest::production(&src, &p, p.output)
            .render()
            .unwrap();
        assert_eq!(a.px, b.px);
    }
}

#[test]
fn smoothing_calms_diffusion_and_keeps_tone() {
    let fixed = Params {
        palette: Some(
            [
                [20, 20, 30],
                [110, 80, 70],
                [190, 170, 140],
                [250, 245, 235],
            ]
            .map(Swatch::new)
            .to_vec(),
        ),
        ..params(Mode::Indexed)
    };
    for (mode, p) in [
        (Mode::Tonal, params(Mode::Tonal)),
        (Mode::Rgb, params(Mode::Rgb)),
        (Mode::Indexed, fixed),
        (Mode::Cmyk, params(Mode::Cmyk)),
    ] {
        let (base, tone) = sequence(&p, 0., 6., 8);
        let (half, tone_half) = sequence(&p, 0.5, 6., 8);
        let (full, tone_full) = sequence(&p, 1., 6., 8);
        println!(
            "{mode:?}: changed {:.1}% → {:.1}% at 50% → {:.1}% at 100%; brightness {tone:.1} / {tone_half:.1} / {tone_full:.1}",
            base * 100.,
            half * 100.,
            full * 100.
        );
        assert!(half < base * 0.6, "{mode:?} at 50%: {half:.3} vs {base:.3}");
        assert!(full <= half, "{mode:?} at 100%: {full:.3} vs {half:.3}");
        assert!(
            (tone_full - tone).abs() < 2.5,
            "{mode:?} tone {tone_full} vs {tone}"
        );
    }
}

#[test]
fn a_noiseless_still_freezes() {
    let p = params(Mode::Tonal);
    let (changed, _) = sequence(&p, 1., 0., 4);
    assert_eq!(changed, 0.);
}

#[test]
fn movement_comes_through() {
    let p = params(Mode::Tonal);
    let mut memory = Memory::default();
    let mut f = None;
    for n in 0..12 {
        f = Some(
            RenderRequest::production(&frame(n, 2., Some(20 + n * 20)), &p, p.output)
                .temporal(1., &mut memory)
                .render()
                .unwrap(),
        );
    }
    let f = f.unwrap();
    let w = f.width;
    let lit = |x0: usize, x1: usize| {
        let mut on = 0;
        let mut all = 0;
        for (i, v) in f.px.iter().enumerate() {
            let x = i % w;
            if x >= x0 && x < x1 {
                all += 1;
                on += usize::from(unpack(*v)[0] > 127);
            }
        }
        on as f64 / all as f64
    };
    let now = 20 + 11 * 20;
    let before = 20 + 9 * 20;
    assert!(
        lit(now + 2, now + 22) > 0.9,
        "bar {:.2}",
        lit(now + 2, now + 22)
    );
    assert!(
        lit(before + 2, before + 18) < 0.85,
        "trail {:.2}",
        lit(before + 2, before + 18)
    );
}

#[test]
fn a_slow_fade_holds_and_follows() {
    let p = params(Mode::Tonal);
    let fade = |n: usize| {
        let s = frame(0, 0., None);
        let k = 1. - n as f32 * 0.01;
        Source::new(
            W,
            H,
            W,
            H,
            &(0..W * H)
                .flat_map(|i| {
                    let v = (s.rgb_at(i % W, i / W)[0] * k).round() as u8;
                    [v, v, v, 255]
                })
                .collect::<Vec<_>>(),
        )
    };
    for smoothing in [0., 0.5, 1.] {
        let mut memory = Memory::default();
        let mut last: Option<Vec<u32>> = None;
        let mut changed = 0.;
        let mut first = 0.;
        let mut bright = 0.;
        for n in 0..20 {
            let src = fade(n);
            let f = RenderRequest::production(&src, &p, p.output)
                .temporal(smoothing, &mut memory)
                .render()
                .unwrap();
            let b = f.px.iter().map(|v| f64::from(unpack(*v)[0])).sum::<f64>() / f.px.len() as f64;
            if n == 0 {
                first = b;
            }
            bright = b;
            if let Some(l) = &last {
                changed +=
                    f.px.iter().zip(l).filter(|(a, b)| a != b).count() as f64 / f.px.len() as f64;
            }
            last = Some(f.px);
        }
        println!(
            "fade at {smoothing}: {:.1}% change per frame, brightness {first:.1} → {bright:.1}",
            changed / 19. * 100.
        );
        assert!(
            bright / first < 0.86,
            "brightness did not follow: {first} → {bright}"
        );
    }
}

#[test]
fn automatic_inks_still_benefit() {
    let p = params(Mode::Indexed);
    let (base, tone) = sequence(&p, 0., 6., 8);
    let (full, tone_full) = sequence(&p, 1., 6., 8);
    println!(
        "Indexed auto: changed {:.1}% → {:.1}%",
        base * 100.,
        full * 100.
    );
    assert!(full < base * 0.75);
    assert!((tone_full - tone).abs() < 2.5);
}

#[test]
fn empty_indexed_timeline_exports_the_same_pixels_as_the_still() {
    use halfgrain::motion::{Format, Timeline};
    let src = halfgrain::files::open(std::path::Path::new("assets/sample.jpg"))
        .unwrap()
        .source;
    let p = Params {
        mode: Mode::Indexed,
        algorithm: Algorithm::FloydSteinberg,
        colours: 8,
        output: Output::Source,
        ..Default::default()
    };
    let t = Timeline {
        frames: 2,
        format: Format::Frames,
        ..Default::default()
    };
    assert!(
        t.sequence_palette_until(&src, &p, || false)
            .unwrap()
            .is_none()
    );
    let still = RenderRequest::production(&src, &p, p.output)
        .render()
        .unwrap();
    let dir = std::env::temp_dir().join(format!("hg-still-inks-{}", std::process::id()));
    t.export_until(&src, &p, &dir, |_| {}, || false).unwrap();
    for frame in 1..=2 {
        let png = image::open(dir.join(format!("{frame:06}.png")))
            .unwrap()
            .into_rgba8();
        assert_eq!(png.dimensions(), (still.width as u32, still.height as u32));
        let changed = png
            .pixels()
            .zip(&still.px)
            .filter(|(a, b)| u32::from_le_bytes(a.0) != **b)
            .count();
        assert_eq!(changed, 0, "changed pixels on frame {frame}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn automatic_inks_are_shared_by_a_sequence() {
    use halfgrain::motion::Timeline;
    let mut p = params(Mode::Indexed);
    p.colours = 6;
    p.output = Output::Source;
    let mut t = Timeline {
        frames: 8,
        format: halfgrain::motion::Format::Frames,
        ..Default::default()
    };
    let mut hue = halfgrain::motion::Macro::parameter(halfgrain::motion::Property::Hue);
    hue.keys.insert(0, 0.);
    hue.keys.insert(7, 120.);
    t.macros.push(hue);
    let src = frame(0, 0., None);
    assert!(
        t.sequence_palette_until(&src, &p, || false)
            .unwrap()
            .is_some()
    );
    let mut fixed = p.clone();
    fixed.palette = Some(vec![Swatch::new([0; 3]), Swatch::new([255; 3])]);
    assert!(
        t.sequence_palette_until(&src, &fixed, || false)
            .unwrap()
            .is_none()
    );

    let dir = std::env::temp_dir().join(format!("hg-inks-{}", std::process::id()));
    t.export_until(&src, &p, &dir, |_| {}, || false).unwrap();
    let mut all = std::collections::HashSet::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let img = image::open(entry.unwrap().path()).unwrap().to_rgba8();
        all.extend(img.pixels().map(|px| px.0));
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(all.len() <= 6, "{} inks across the sequence", all.len());
}
