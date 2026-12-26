use halfgrain::{
    engine::{Quality, RenderRequest, Source},
    motion::{Format, Mp4Quality, Timeline},
    params::{Mode, Output, Params, Swatch},
};
use std::{fs, process::Command, sync::Arc};

#[test]
#[ignore = "requires FFmpeg with libx264"]
fn imported_video_keeps_sequential_smoothing_with_a_saved_loop_preference() {
    use halfgrain::engine::Memory;
    use halfgrain::motion::{Clip, VideoReader};
    use halfgrain::params::Algorithm;
    let dir = std::env::temp_dir().join(format!("hg-smooth-video-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("gradient.mp4");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "nullsrc=s=96x64:r=8:d=1,geq=lum='30+2*X+N':cb=128:cr=128",
            "-c:v",
            "libx264",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    let t = Timeline {
        clip: Some(Clip {
            path: path.clone(),
            fps: 8,
            first: 0,
            end: 8,
        }),
        fps: 8,
        frames: 8,
        start_frame: 2,
        seamless: true,
        smoothing: 60.,
        format: Format::Frames,
        ..Default::default()
    };
    let p = Params {
        mode: Mode::Tonal,
        algorithm: Algorithm::FloydSteinberg,
        output: Output::Source,
        ..Default::default()
    };
    let poster = Source::new(96, 64, 96, 64, &[255; 96 * 64 * 4]);
    let out = dir.join("frames");
    t.export_until(&poster, &p, &out, |_| {}, || false).unwrap();
    let mut reader =
        VideoReader::open(&path, (96, 64), t.fps, t.start_frame, t.output_frames()).unwrap();
    let mut memory = Memory::default();
    let mut bytes = Vec::new();
    let mut changed = false;
    for frame in 1..=t.output_frames() {
        reader.read(&mut bytes).unwrap();
        let src = Source::new(96, 64, 96, 64, &bytes);
        let request = || RenderRequest::production(&src, &p, p.output);
        let expected = request().temporal(0.6, &mut memory).render().unwrap();
        changed |= request().render().unwrap().px != expected.px;
        let png = image::open(out.join(format!("{frame:06}.png")))
            .unwrap()
            .into_rgba8();
        assert!(
            expected
                .px
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .eq(png.into_raw()),
            "frame {frame}"
        );
    }
    fs::remove_dir_all(dir).unwrap();
    assert!(changed);
}

#[test]
fn only_auto_movies_enlarge_the_native_grid() {
    let mut timeline = Timeline::default();
    let p = Params::default();
    for (w, h, scale) in [
        (479, 269, 4),
        (270, 480, 4),
        (481, 270, 2),
        (1080, 1920, 2),
        (1921, 1080, 1),
    ] {
        let src = Source::new(w, h, 1, 1, &[128; 4]);
        let raster = timeline.raster(&src, &p).unwrap();
        assert_eq!(raster.output(&src, &p), Output::Native(1));
        assert_eq!(raster.movie_size(), (w * scale, h * scale));
    }
    let src = Source::new(99, 75, 1, 1, &[128; 4]);
    for output in [
        Output::Source,
        Output::Custom {
            width: 99,
            height: 75,
        },
        Output::Native(1),
        Output::Native(2),
    ] {
        let explicit = Params {
            output,
            ..Default::default()
        };
        assert_eq!(timeline.raster(&src, &explicit).unwrap().movie_scale(), 1);
    }
    for format in [Format::Frames, Format::Webp, Format::Gif] {
        timeline.format = format;
        assert_eq!(timeline.raster(&src, &p).unwrap().movie_size(), (99, 75));
    }
}

#[test]
#[ignore = "requires FFmpeg with libx264"]
fn auto_mp4_preserves_preview_colours() {
    let image = image::open("assets/sample.jpg")
        .unwrap()
        .resize_exact(960, 640, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let src = Arc::new(Source::new(960, 640, 960, 640, &image));
    let p = Params {
        mode: Mode::Indexed,
        size: 4.,
        colours: 6,
        palette: Some(
            [
                [21, 18, 51],
                [228, 54, 53],
                [243, 155, 36],
                [37, 156, 145],
                [66, 74, 182],
                [255, 247, 196],
            ]
            .map(Swatch::new)
            .to_vec(),
        ),
        ..Default::default()
    };
    let timeline = Timeline {
        frames: 6,
        format: Format::Mp4,
        ..Default::default()
    };
    let preview = RenderRequest::preview(&src, &p, Quality::Standard, 2048)
        .render()
        .unwrap();
    let path = std::env::temp_dir().join(format!("hg-auto-{}.mp4", std::process::id()));
    timeline
        .export_until(&src, &p, &path, |_| {}, || false)
        .unwrap();
    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&path)
        .args(["-frames:v", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
        .output()
        .unwrap();
    fs::remove_file(path).unwrap();
    assert!(decoded.status.success());
    assert_eq!(decoded.stdout.len(), 960 * 640 * 3);
    let mut error = 0u64;
    for (i, rgb) in decoded.stdout.as_chunks::<3>().0.iter().enumerate() {
        let pixel = preview.px[i / 960 / 4 * 240 + i % 960 / 4].to_le_bytes();
        for c in 0..3 {
            error += rgb[c].abs_diff(pixel[c]) as u64;
        }
    }
    let mean = error as f64 / decoded.stdout.len() as f64;
    assert!(mean < 8., "Mean RGB error {mean}");
}

#[test]
fn mp4_defaults_to_compatible_and_preserves_lossless_quality() {
    let mut t: Timeline = serde_json::from_str(r#"{"format":"Mp4"}"#).unwrap();
    assert_eq!(t.mp4_quality, Mp4Quality::Compatible);
    t.mp4_quality = Mp4Quality::Lossless;
    let saved = serde_json::to_string(&t).unwrap();
    let restored: Timeline = serde_json::from_str(&saved).unwrap();
    assert!(restored.lossless_mp4());
    let src = Source::new(99, 75, 1, 1, &[128; 4]);
    assert_eq!(
        restored
            .raster(&src, &Params::default())
            .unwrap()
            .movie_size(),
        (396, 300)
    );
    t.format = Format::ProRes;
    assert!(!t.lossless_mp4());
}

#[test]
#[ignore = "requires FFmpeg with libx264rgb"]
fn lossless_mp4_matches_every_rgb_sample_on_an_odd_grid() {
    let mut timeline = Timeline {
        frames: 6,
        mp4_quality: Mp4Quality::Lossless,
        ..Default::default()
    };
    timeline.palette.recolour = true;
    for (frame, inks) in [
        (0, [[9, 15, 81], [239, 94, 18]]),
        (5, [[213, 32, 147], [45, 241, 177]]),
    ] {
        timeline
            .palette
            .keys
            .insert(frame, inks.map(Swatch::new).to_vec());
    }
    let src = Arc::new(Source::new(
        99,
        75,
        99,
        75,
        &[128, 128, 128, 255].repeat(99 * 75),
    ));
    let p = Params {
        mode: Mode::Indexed,
        output: Output::Native(1),
        colours: 2,
        ..Default::default()
    };
    let path = std::env::temp_dir().join(format!("hg-lossless-{}.mp4", std::process::id()));
    timeline
        .export_until(&src, &p, &path, |_| {}, || false)
        .unwrap();
    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&path)
        .args(["-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
        .output()
        .unwrap();
    fs::remove_file(path).unwrap();
    assert!(decoded.status.success());
    let stride = 99 * 75 * 3;
    assert_eq!(decoded.stdout.len(), stride * timeline.frames);
    assert_ne!(
        &decoded.stdout[..3],
        &decoded.stdout[5 * stride..5 * stride + 3]
    );
    for (n, bytes) in decoded.stdout.chunks_exact(stride).enumerate() {
        let params = timeline.sample(&p, n);
        let preview = RenderRequest::preview(&src, &params, Quality::Standard, 2048)
            .render()
            .unwrap();
        assert_eq!(preview.px.len() * 3, stride);
        for (i, (rgb, pixel)) in bytes.as_chunks::<3>().0.iter().zip(preview.px).enumerate() {
            assert_eq!(rgb, &pixel.to_le_bytes()[..3], "frame {n}, pixel {i}");
        }
    }
}

#[test]
#[ignore = "requires ffprobe and FFmpeg with x264, x264rgb and ProRes"]
fn movies_report_colour_and_preserve_native_pixels() {
    let src = Source::new(99, 75, 99, 75, &[128, 128, 128, 255].repeat(99 * 75));
    for (format, mp4_quality) in [
        (Format::Mp4, Mp4Quality::Compatible),
        (Format::Mp4, Mp4Quality::Lossless),
        (Format::ProRes, Mp4Quality::Compatible),
    ] {
        let t = Timeline {
            format,
            mp4_quality,
            frames: 2,
            ..Default::default()
        };
        let rgb = t.lossless_mp4();
        for output in [Output::Auto, Output::Native(1)] {
            let p = Params {
                output,
                mode: Mode::Indexed,
                colours: 2,
                palette: Some(vec![Swatch::new([255, 54, 0]), Swatch::new([8, 69, 221])]),
                ..Default::default()
            };
            let path = std::env::temp_dir().join(format!(
                "hg-colour-{}-{:?}-{:?}.{}",
                std::process::id(),
                mp4_quality,
                output,
                format.extension().unwrap()
            ));
            t.export_until(&src, &p, &path, |_| {}, || false).unwrap();
            let probe = Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "stream=width,height,color_range,color_space,color_transfer,color_primaries",
                    "-of",
                    "json",
                ])
                .arg(&path)
                .output()
                .unwrap();
            let decoded = Command::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(&path)
                .args(["-frames:v", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
                .output()
                .unwrap();
            fs::remove_file(path).unwrap();
            assert!(probe.status.success() && decoded.status.success());
            let data: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
            let stream = &data["streams"][0];
            let scale = if output == Output::Auto { 4 } else { 1 };
            let pad = usize::from(scale == 1 && format == Format::Mp4 && !rgb);
            assert_eq!(stream["width"], 99 * scale + pad);
            assert_eq!(stream["height"], 75 * scale + pad);
            assert_eq!(stream["color_primaries"], "bt709", "{stream}");
            assert_eq!(stream["color_transfer"], "iec61966-2-1", "{stream}");
            assert_eq!(stream["color_space"], if rgb { "gbr" } else { "bt709" });
            assert_eq!(stream["color_range"], if rgb { "pc" } else { "tv" });
            if pad != 0 {
                continue;
            }
            let frame = RenderRequest::production(&src, &p, Output::Native(1))
                .render()
                .unwrap();
            assert_eq!(decoded.stdout.len(), frame.px.len() * scale * scale * 3);
            let mut total = 0usize;
            for (i, bytes) in decoded.stdout.as_chunks::<3>().0.iter().enumerate() {
                let w = 99 * scale;
                let pixel = frame.px[i / w / scale * 99 + i % w / scale].to_le_bytes();
                total += bytes
                    .iter()
                    .zip(pixel)
                    .map(|(&a, b)| usize::from(a.abs_diff(b)))
                    .sum::<usize>();
            }
            let mean = total as f64 / decoded.stdout.len() as f64;
            eprintln!("{format:?} {mp4_quality:?} {output:?}: {mean}");
            if rgb {
                assert_eq!(total, 0);
            } else if format == Format::ProRes {
                assert!(mean < 2.);
            } else {
                assert!(mean < 8.);
            }
        }
    }
}

#[test]
#[ignore = "requires FFmpeg with libx264 and ffprobe"]
fn seamless_mp4_starts_at_zero_and_has_no_frame_gaps() {
    let src = Source::new(64, 64, 64, 64, &[128, 128, 128, 255].repeat(64 * 64));
    let timeline = Timeline {
        frames: 72,
        fps: 24,
        seamless: true,
        format: Format::Mp4,
        ..Default::default()
    };
    let path = std::env::temp_dir().join(format!("hg-loop-{}.mp4", std::process::id()));
    timeline
        .export_until(&src, &Params::default(), &path, |_| {}, || false)
        .unwrap();
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "packet=pts_time,duration_time",
            "-of",
            "json",
        ])
        .arg(&path)
        .output()
        .unwrap();
    fs::remove_file(path).unwrap();
    assert!(probe.status.success());
    let data: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
    let packets = data["packets"].as_array().unwrap();
    assert_eq!(packets.len(), timeline.frames);
    let tick = 1. / timeline.fps as f64;
    let mut times = Vec::new();
    for packet in packets {
        let seconds = |key: &str| packet[key].as_str().unwrap().parse::<f64>().unwrap();
        assert!((seconds("duration_time") - tick).abs() < 1e-6);
        times.push(seconds("pts_time"));
    }
    times.sort_by(f64::total_cmp);
    for (i, time) in times.into_iter().enumerate() {
        assert!((time - i as f64 * tick).abs() < 1e-6, "frame {i} at {time}");
    }
}
