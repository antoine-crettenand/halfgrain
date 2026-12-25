use halfgrain::motion::Format;
use halfgrain::{engine::*, files, params::*, project::*};
use std::fs;

#[test]
fn invalid_source_cannot_replace_a_valid_project() {
    let path = std::env::temp_dir().join(format!("hg-name-{}.halfgrain", std::process::id()));
    let mut project = Project {
        source: SourceFile {
            name: "photo".into(),
            path: None,
            bytes: include_bytes!("../assets/sample.jpg").to_vec().into(),
        },
        session: Session::default(),
    };
    project.save(&path, false, false).unwrap();
    for name in [r"A\B", "a/b", "", ".", "..", "a\0b"] {
        project.source.name = name.into();
        assert!(project.save(&path, false, true).is_err(), "{name:?}");
        assert_eq!(Project::open(&path, None).unwrap().source.name, "photo");
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn frame_folders_can_contain_format_extensions() {
    let t = halfgrain::motion::Timeline {
        format: Format::Frames,
        frames: 2,
        ..Default::default()
    };
    let src = Source::new(8, 8, 8, 8, &[55, 55, 55, 255].repeat(64));
    let folder = std::env::temp_dir().join(format!("hg-{}.gif.frames", std::process::id()));
    let dest = t.format.destination(&folder);
    t.export_until(&src, &Params::default(), &dest, |_| {}, || false)
        .unwrap();
    assert!(dest.join("000001.png").is_file());
    assert!(dest.join("000002.png").is_file());
    assert!(!dest.join("000000.png").exists());
    assert_eq!(dest, folder);
    fs::remove_dir_all(dest).unwrap();
}

#[test]
fn projects_round_trip_and_detect_mismatches() {
    let dir = std::env::temp_dir().join(format!("hg-book-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let source = dir.join("photo.jpg");
    let original = include_bytes!("../assets/sample.jpg");
    fs::write(&source, original).unwrap();
    let mut p = Params {
        algorithm: Algorithm::Mezzotint,
        ..Default::default()
    };
    p.print.enabled = true;
    let project = Project {
        source: SourceFile {
            name: "Été".into(),
            path: Some(source.clone()),
            bytes: original.to_vec().into(),
        },
        session: Session {
            pattern_locks: [(PatternParameter::Angle, 23.), (PatternParameter::Size, 8.)].into(),
            patterns: [(
                Algorithm::MatrixRain,
                PatternSettings::capture(&Params {
                    algorithm: Algorithm::MatrixRain,
                    size: 7.,
                    shape: Shape {
                        glyph_rain: 22.,
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            )]
            .into(),
            params: p,
            variations: vec![Variation {
                name: "Before".into(),
                created: 13,
                params: Params {
                    algorithm: Algorithm::TypeHalftone,
                    glyph_text: "GENÈVE ".into(),
                    glyph_chars: " .+@".into(),
                    ..Default::default()
                },
            }],
            ..Default::default()
        },
    };
    let embedded = dir.join("test.halfgrain");
    let linked = dir.join("link.halfgrain");
    project.save(&embedded, false, false).unwrap();
    assert!(project.save(&embedded, false, false).is_err());
    project.save(&embedded, false, true).unwrap();
    project.save(&linked, true, false).unwrap();
    assert!(project.save(&source, false, true).is_err());
    let wrong = dir.join("wrong.jpg");
    fs::write(&wrong, include_bytes!("../assets/stochastic.u16le")).unwrap();
    assert!(Project::open(&linked, Some(&wrong)).is_err());
    fs::write(&source, b"changed").unwrap();
    assert!(Project::open(&linked, None).is_err());
    assert!(project.save(&linked, true, true).is_err());
    fs::write(&source, original).unwrap();
    let other = dir.join("moved.jpg");
    fs::rename(&source, &other).unwrap();
    assert!(Project::open(&linked, None).is_err());
    for loaded in [
        Project::open(&linked, Some(&other)).unwrap(),
        Project::open(&embedded, None).unwrap(),
    ] {
        assert_eq!(loaded.session, project.session);
        assert_eq!(&*loaded.source.bytes, original);
    }
    #[cfg(target_os = "macos")]
    assert!(
        std::process::Command::new("/usr/bin/unzip")
            .arg("-tq")
            .arg(&embedded)
            .status()
            .unwrap()
            .success()
    );
    let mut corrupt = fs::read(&embedded).unwrap();
    corrupt[43] ^= 1;
    fs::write(&embedded, corrupt).unwrap();
    assert!(Project::open(&embedded, None).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn paper_and_ink_changes_the_look_but_not_the_layers() {
    let src = Source::new(90, 60, 90, 60, &[90, 155, 70, 255].repeat(5400));
    let src = std::sync::Arc::new(src);
    for mode in [Mode::Cmyk, Mode::Tonal, Mode::Indexed] {
        let mut p = Params {
            mode,
            algorithm: Algorithm::Dots45,
            ..Default::default()
        };
        let base = RenderRequest::production(&src, &p, Output::Source)
            .render()
            .unwrap();
        p.print.enabled = true;
        p.print.grain = 45.;
        p.print.paper = [230, 209, 180];
        p.print.plates[0][0] = 0.6;
        let preview =
            RenderRequest::preview(&src, &p, halfgrain::engine::Quality::Standard, usize::MAX)
                .render()
                .unwrap();
        assert_ne!(base.px, preview.px);
        let out = RenderRequest::production(&src, &p, Output::Source)
            .render()
            .unwrap();
        assert_eq!(out.px, preview.px);
        assert_eq!(out.masks, base.masks);
        let dir = std::env::temp_dir().join(format!("hg-layers-{}-{mode:?}", std::process::id()));
        let layers = |p: Params, stem: &str| {
            files::export_batch(
                &[(
                    src.clone(),
                    files::ExportKind::Layers {
                        dir: dir.clone(),
                        stem: stem.into(),
                    },
                    p,
                )],
                |_| {},
            )
            .unwrap()
        };
        p.output = Output::Source;
        let files1 = layers(p.clone(), "a");
        p.print.enabled = false;
        let files2 = layers(p, "b");
        assert_eq!(files1.len(), files2.len());
        for (a, b) in files1.iter().zip(files2) {
            assert_eq!(fs::read(a).unwrap(), fs::read(b).unwrap());
        }
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn exchange_inks() {
    let dir = std::env::temp_dir().join(format!("hg-inks-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let colours = [[0, 20, 150], [0, 20, 150], [255, 255, 255], [1, 2, 3]];
    for ext in ["ase", "pal", "gpl", "json", "png", "hex", "txt"] {
        let path = dir.join(format!("test.{ext}"));
        halfgrain::inks::save(&path, &colours).unwrap();
        assert_eq!(halfgrain::inks::load(&path).unwrap(), colours, "{ext}");
    }
    let strip = dir.join("swatches.png");
    let swatches = [colours[0], colours[2], colours[0]];
    image::RgbImage::from_fn(6, 2, |x, _| image::Rgb(swatches[x as usize / 2]))
        .save(&strip)
        .unwrap();
    assert_eq!(halfgrain::inks::load(&strip).unwrap(), swatches);
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn timeline_and_cancellation() {
    use halfgrain::motion::*;
    let mut t = Timeline {
        format: Format::Frames,
        frames: 3,
        ..Default::default()
    };
    let mut p = Params {
        angle: 0.,
        output: Output::Source,
        ..Default::default()
    };
    let mut angle = Track::new(Property::Angle);
    angle.ease = Ease::Linear;
    angle.keys.insert(0, 0.);
    angle.keys.insert(2, 90.);
    t.tracks.push(angle);
    assert_eq!(t.sample(&p, 1).angle, 45.);
    t.tracks[0].ease = Ease::Hold;
    assert_eq!(t.sample(&p, 1).angle, 0.);
    assert_eq!(t.sample(&p, 2).angle, 90.);
    p.angle = 90.;
    let src = Source::new(64, 48, 64, 48, &[80, 90, 100, 255].repeat(64 * 48));
    let dir = std::env::temp_dir().join(format!("hg-render-{}", std::process::id()));
    let started = std::cell::Cell::new(false);
    assert!(
        t.export_until(&src, &p, &dir, |_| started.set(true), || started.get())
            .is_err()
    );
    assert!(started.get());
    assert!(!dir.exists());
    t.export_until(&src, &p, &dir, |_| {}, || false).unwrap();
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
    assert!(t.export_until(&src, &p, &dir, |_| {}, || false).is_err());
    fs::remove_dir_all(dir).unwrap();
}
#[test]
#[ignore = "requires FFmpeg with x264 and ProRes"]
fn movie_roundtrip() {
    let mut t = halfgrain::motion::Timeline {
        frames: 6,
        ..Default::default()
    };
    let src = Source::new(64, 48, 64, 48, &[80, 90, 100, 255].repeat(64 * 48));
    let p = Params {
        output: Output::Source,
        ..Default::default()
    };
    let dir = std::env::temp_dir().join(format!("hg-video-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let video = dir.join("test.mp4");
    for format in [Format::Mp4, Format::ProRes] {
        t.format = format;
        let ext = format.extension().unwrap();
        let path = dir.join(format!("test.{ext}"));
        t.export_until(&src, &p, &path, |_| {}, || false).unwrap();
        assert!(fs::metadata(path).unwrap().len() > 50);
    }
    let mut linked = t.clone();
    linked.clip = Some(halfgrain::motion::Clip {
        path: video,
        fps: t.fps,
        first: 0,
        end: t.frames + 2,
    });
    linked
        .export_until(&src, &p, &dir.join("again.mov"), |_| {}, || false)
        .unwrap();
    let odd = Source::new(65, 47, 65, 47, &[80, 90, 100, 255].repeat(65 * 47));
    t.format = Format::Mp4;
    t.export_until(&odd, &p, &dir.join("odd.mp4"), |_| {}, || false)
        .unwrap();
    let mut longer = linked;
    longer.frames += 2;
    assert!(
        longer
            .export_until(&src, &p, &dir.join("fail.mov"), |_| {}, || false)
            .is_err()
    );
    assert!(!dir.join("fail.mov").exists());
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn animated_files_cancel_without_publishing_or_leaving_temporary_files() {
    let dir = std::env::temp_dir().join(format!("hg-cancel-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let src = Source::new(8, 8, 8, 8, &[55, 55, 55, 255].repeat(64));
    for format in [Format::Gif, Format::Webp] {
        let t = halfgrain::motion::Timeline {
            format,
            frames: 3,
            ..Default::default()
        };
        let path = format.destination(&dir.join("movie"));
        let frame = std::cell::Cell::new(0);
        let err = t
            .export_until(
                &src,
                &Params::default(),
                &path,
                |i| frame.set(i),
                || frame.get() == 2,
            )
            .unwrap_err();
        assert_eq!(err.to_string(), "Export cancelled");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let wrong = dir.join("wrong.png");
        assert!(
            t.export_until(&src, &Params::default(), &wrong, |_| panic!(), || false)
                .is_err()
        );
        assert!(!wrong.exists());
    }
    fs::remove_dir(dir).unwrap();
}

#[test]
fn animated_images() {
    use image::AnimationDecoder;
    let mut t = halfgrain::motion::Timeline {
        frames: 6,
        ..Default::default()
    };
    let src = Source::new(64, 48, 64, 48, &[80, 90, 100, 255].repeat(64 * 48));
    let p = Params {
        output: Output::Source,
        ..Default::default()
    };
    for format in [Format::Gif, Format::Webp] {
        t.format = format;
        let ext = format.extension().unwrap();
        let path = std::env::temp_dir().join(format!("hg-anim-{}.{ext}", std::process::id()));
        t.export_until(&src, &p, &path, |_| {}, || false).unwrap();
        let r = std::io::BufReader::new(fs::File::open(&path).unwrap());
        let frames = if ext == "gif" {
            image::codecs::gif::GifDecoder::new(r)
                .unwrap()
                .into_frames()
        } else {
            image::codecs::webp::WebPDecoder::new(r)
                .unwrap()
                .into_frames()
        };
        assert_eq!(frames.collect_frames().unwrap().len(), 6);
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn render_formats_name_their_files() {
    use halfgrain::motion::Format;
    use std::path::Path;
    assert_eq!(
        Format::Mp4.destination(Path::new("/a/Film")),
        Path::new("/a/Film.mp4")
    );
    assert_eq!(
        Format::ProRes.destination(Path::new("/a/Film.mp4")),
        Path::new("/a/Film.mov")
    );
    assert_eq!(
        Format::Frames.destination(Path::new("/a/Frames.png")),
        Path::new("/a/Frames")
    );
    assert_eq!(halfgrain::motion::Timeline::default().format, Format::Mp4);
}

#[test]
fn indexed_svg_keeps_single_ink_and_source_opacity() {
    let src = Source::new(
        4,
        1,
        4,
        1,
        &[0, 0, 0, 0, 0, 0, 0, 85, 0, 0, 0, 170, 0, 0, 0, 255],
    );
    let p = Params {
        mode: Mode::Indexed,
        palette: Some(vec![Swatch::new([0; 3]), Swatch::new([255; 3])]),
        ..Default::default()
    };
    let f = RenderRequest::production(&src, &p, Output::Source)
        .render()
        .unwrap();
    for black in [false, true] {
        let svg = halfgrain::vector::svg(&f, &p, black);
        assert!(svg.contains("fill=\"#000000\""));
        assert!(svg.contains("M1 0h3v1h-3z"));
        assert!(svg.contains("fill-opacity=\"0.333333\""));
        assert!(svg.contains("fill-opacity=\"0.666667\""));
        assert!(!svg.contains("<rect"));
    }
}

#[test]
fn native_sequence_preserves_partial_cells_and_alpha() {
    use halfgrain::motion::Timeline;
    let bytes: Vec<_> = (0..10).flat_map(|n| [0, 0, 0, (n % 5) * 60]).collect();
    let src = Source::new(5, 2, 5, 2, &bytes);
    let p = Params {
        size: 2.,
        output: Output::Native(2),
        ..Default::default()
    };
    let t = Timeline {
        format: Format::Frames,
        frames: 2,
        ..Default::default()
    };
    let raster = t.raster(&src, &p).unwrap();
    assert_eq!(raster.output(&src, &p), Output::Native(2));
    let changed = Params {
        size: 3.,
        ..p.clone()
    };
    assert_eq!(
        raster.output(&src, &changed),
        Output::Custom {
            width: 6,
            height: 2
        }
    );
    let dir = std::env::temp_dir().join(format!("hg-native-{}", std::process::id()));
    t.export_until(&src, &p, &dir, |_| {}, || false).unwrap();
    let expected = RenderRequest::production(&src, &p, p.output)
        .render()
        .unwrap();
    for file in fs::read_dir(&dir).unwrap() {
        let pixels = image::open(file.unwrap().path())
            .unwrap()
            .into_rgba8()
            .into_raw();
        assert_eq!(
            pixels,
            expected
                .px
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<_>>()
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn strict_parameters_and_effect_identity() {
    use halfgrain::engine::effects::{EffectKind, Field};
    use halfgrain::motion::{Property, Timeline, Track};
    assert!(serde_json::from_str::<Params>(r#"{"constrast":1}"#).is_err());
    let stack = vec![serde_json::json!({}); MAX_EFFECTS + 1];
    assert!(serde_json::from_value::<Params>(serde_json::json!({"effects":stack})).is_err());
    let p =
        serde_json::from_str::<Params>(r#"{"effects":[{"id":4294967295},{"id":4294967295},{}]}"#)
            .unwrap()
            .sanitised();
    let ids: std::collections::HashSet<_> = p.effects.iter().map(|e| e.id).collect();
    assert_eq!(ids.len(), 3);
    assert!(!ids.contains(&0));
    assert!(
        serde_json::from_str::<Track>(r#"{"property":{"effect":{"id":1,"field":"amount"}}}"#)
            .is_err()
    );
    let t = Timeline {
        tracks: vec![Track::new(Property::Effect {
            id: 1,
            kind: EffectKind::Glow,
            field: Field::Amount,
        })],
        ..Default::default()
    };
    assert_ne!(t.next_effect_id(&[]), 1);
}

#[test]
fn blur_does_not_import_hidden_colour() {
    let mut bytes = [255, 255, 255, 255].repeat(1600);
    bytes[..4].copy_from_slice(&[0, 0, 0, 0]);
    let src = Source::new(1600, 1, 1600, 1, &bytes);
    for linear_filters in [true, false] {
        let p = Params {
            blur: 100.,
            linear_filters,
            ..Default::default()
        };
        let f = RenderRequest::production(&src, &p, Output::Source)
            .render()
            .unwrap();
        assert_eq!(f.px[0], 0);
        assert_eq!(f.px[1], u32::MAX);
    }
}

#[test]
fn animation_publication_preserves_a_destination_created_during_render() {
    let dir = std::env::temp_dir().join(format!("hg-late-export-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let src = Source::new(8, 8, 8, 8, &[55, 55, 55, 255].repeat(64));
    for format in [Format::Gif, Format::Webp, Format::Frames] {
        let timeline = halfgrain::motion::Timeline {
            format,
            frames: 3,
            ..Default::default()
        };
        let path = format.destination(&dir.join("output"));
        let conflict = if format == Format::Frames {
            path.join("000002.png")
        } else {
            path.clone()
        };
        let result = timeline.export_until(
            &src,
            &Params::default(),
            &path,
            |frame| {
                if frame == 2 {
                    fs::write(&conflict, b"other writer").unwrap();
                }
            },
            || false,
        );
        assert!(result.is_err());
        assert_eq!(fs::read(&conflict).unwrap(), b"other writer");
        fs::remove_file(conflict).unwrap();
        if format == Format::Frames {
            fs::remove_dir(path).unwrap();
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }
    fs::remove_dir(dir).unwrap();
}
