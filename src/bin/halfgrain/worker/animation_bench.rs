use super::*;
use halfgrain::motion::{Macro, Property, Timeline};
use halfgrain::params::Output;

#[test]
#[ignore = "timing benchmark, run alone with FFmpeg and libx264"]
fn animation_preview_benchmark() {
    let (w, h) = if std::env::var_os("HALFGRAIN_BENCH_4K").is_some() {
        (3840, 2160)
    } else {
        (1920, 1080)
    };
    println!("Input {w} × {h}");
    let path = std::env::temp_dir().join(format!("hg-animation-{}.mp4", std::process::id()));
    assert!(
        std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-n",
                "-f",
                "lavfi",
                "-i",
                &format!("testsrc2=size={w}x{h}:rate=30:duration=3"),
                "-c:v",
                "libx264",
                "-preset",
                "veryfast"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let mut bytes = Vec::new();
    motion::VideoReader::open(&path, (w, h), 30, 0, 1)
        .unwrap()
        .read(&mut bytes)
        .unwrap();
    let src = Arc::new(Source::new(w, h, w, h, &bytes));
    let proxy = Arc::new(src.proxy());
    for video in [false, true] {
        for quality in [Quality::Draft, Quality::Standard] {
            for smoothing in [0., 50.] {
                let timeline = Timeline {
                    frames: 65,
                    fps: 30,
                    smoothing,
                    macros: vec![Macro {
                        keys: [(0, 0.), (64, 45.)].into(),
                        ..Macro::parameter(Property::Angle)
                    }],
                    ..Default::default()
                };
                let base = Params {
                    algorithm: Algorithm::Dots45,
                    mode: Mode::Tonal,
                    output: Output::Source,
                    size: 3.,
                    ..Default::default()
                };
                let (worker, events) = Worker::new(Context::default());
                let mut times = Vec::new();
                let mut render = Vec::new();
                let mut first = 0.;
                for frame in 0..timeline.frames {
                    let start = Instant::now();
                    let raster = timeline.raster(&src, &base).unwrap();
                    let params = timeline.live_frame(&src, &base, None, Some(&raster), frame);
                    worker.preview(
                        PreviewJob {
                            id: frame as u64,
                            source: src.clone(),
                            proxy: proxy.clone(),
                            quality,
                            video: video.then(|| VideoRequest {
                                document: 0,
                                identity: None,
                                path: path.clone(),
                                fps: timeline.fps,
                                frame,
                                end: timeline.frames,
                            }),
                            content: PreviewContent::Live {
                                params: Box::new(params),
                                reference: None,
                                adjusted: false,
                                solo: None,
                                image_drag: None,
                                steady: Some(PlaybackFrame {
                                    document: 0,
                                    start: timeline.start_frame,
                                    frame,
                                    smoothing: smoothing / 100.,
                                }),
                            },
                        },
                        false,
                    );
                    let result = match events.recv_timeout(Duration::from_secs(15)).unwrap() {
                        Event::Preview(result) => result,
                        Event::Failed { error, .. } => panic!("{error}"),
                        _ => panic!("unexpected worker event"),
                    };
                    let ms = start.elapsed().as_secs_f64() * 1000.;
                    assert_eq!(result.id, frame as u64);
                    assert_eq!(result.video.is_some(), video);
                    if frame == 0 {
                        first = ms;
                    }
                    if frame >= 5 {
                        times.push(ms);
                        render.push(result.elapsed.as_secs_f64() * 1000.);
                    }
                }
                times.sort_by(f64::total_cmp);
                render.sort_by(f64::total_cmp);
                let median = |v: &[f64]| (v[29] + v[30]) / 2.;
                let on_time = |fps: f64| times.iter().filter(|&&ms| ms <= 1000. / fps).count();
                let input = if video { "H264" } else { "still" };
                println!(
                    "{input} {quality:?} smooth={smoothing}% first={first:.1}ms median={:.2}ms p95={:.2}ms render={:.2}ms throughput={:.1}fps 24fps={}/60 30fps={}/60",
                    median(&times),
                    times[56],
                    median(&render),
                    60000. / times.iter().sum::<f64>(),
                    on_time(24.),
                    on_time(30.)
                );
            }
        }
    }
    // Check both initial playback and an accurate seek outside the timed section.
    for first in [0, 63] {
        let width = Quality::Standard.side().unwrap();
        let size = (width, width * h / w);
        let mut reference = motion::VideoReader::open(&path, size, 30, first, 8).unwrap();
        let mut preview = motion::VideoReader::open_preview(&path, size, 30, first, 8).unwrap();
        let (mut expected, mut actual) = (Vec::new(), Vec::new());
        for frame in first..first + 8 {
            reference.read(&mut expected).unwrap();
            preview.read(&mut actual).unwrap();
            assert!(
                expected == actual,
                "Preview decode differs at frame {frame}"
            );
        }
    }
    std::fs::remove_file(path).unwrap();
}
