use halfgrain::{
    engine::Source,
    motion::{Clip, Format, MovieIdentity, Timeline},
    params::{Mode, Output, Params},
};
use std::{fs, path::Path, process::Command};

fn output(cmd: &mut Command) -> Vec<u8> {
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{cmd:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

// Flash at video frame 10. Place a short click at the same asset time, even
// when one track starts later. Avoid B frames so timestamps are unambiguous.
fn fixture(path: &Path, video: f64, audio: Option<f64>) {
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-nostdin",
        "-v",
        "error",
        "-itsoffset",
        &video.to_string(),
        "-f",
        "lavfi",
        "-i",
        r"color=black:s=96x64:r=10:d=3,drawbox=color=white:t=fill:enable=eq(n\,10)",
    ]);
    if let Some(delay) = audio {
        let start = 1. + video - delay;
        cmd.args([
            "-itsoffset",
            &delay.to_string(),
            "-f",
            "lavfi",
            "-i",
            &format!(
                r"aevalsrc=if(between(t\,{start}\,{})\,0.8\,0):s=48000:d=3.5",
                start + 0.01
            ),
            "-c:a",
            "pcm_s16le",
        ]);
    }
    output(
        cmd.args(["-c:v", "libx264", "-bf", "0", "-fps_mode", "passthrough"])
            .arg(path),
    );
}

fn timeline(path: &Path, format: Format) -> Timeline {
    let identity = MovieIdentity::inspect(path).unwrap();
    assert_eq!((identity.fps, identity.frames), (10, 30));
    Timeline {
        clip: Some(Clip {
            path: path.into(),
            fps: 10,
            first: 1,
            end: 16,
        }),
        movie_identity: Some(identity),
        start_frame: 1,
        fps: 10,
        frames: 15,
        format,
        ..Default::default()
    }
}

fn render(t: &Timeline, path: &Path) -> halfgrain::files::Result<()> {
    let src = Source::new(96, 64, 96, 64, &[255; 96 * 64 * 4]);
    let params = Params {
        mode: Mode::Tonal,
        output: Output::Source,
        ..Default::default()
    };
    t.export_until(&src, &params, path, |_| {}, || false)
}

fn check_output(path: &Path, audio: bool) {
    let times = output(
        Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "frame=best_effort_timestamp_time:stream=duration",
                "-of",
                "json",
            ])
            .arg(path),
    );
    let info: serde_json::Value = serde_json::from_slice(&times).unwrap();
    let frames = info["frames"].as_array().unwrap();
    let seconds = |value: &serde_json::Value| value.as_str().unwrap().parse::<f64>().unwrap();
    assert_eq!(frames.len(), 14);
    for (n, frame) in frames.iter().enumerate() {
        assert!((seconds(&frame["best_effort_timestamp_time"]) - n as f64 / 10.).abs() < 0.001);
    }
    assert!((seconds(&info["streams"][0]["duration"]) - 1.4).abs() < 0.001);
    let gray = output(
        Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(path)
            .args([
                "-an",
                "-vf",
                "scale=1:1",
                "-pix_fmt",
                "gray",
                "-f",
                "rawvideo",
                "pipe:1",
            ]),
    );
    let bright: Vec<_> = gray
        .iter()
        .enumerate()
        .filter(|(_, v)| **v > 128)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(bright, [8], "{path:?} {gray:?}");
    let audio_track = output(
        Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "a:0",
                "-show_entries",
                "stream=index",
                "-of",
                "csv=p=0",
            ])
            .arg(path),
    );
    assert_eq!(!audio_track.is_empty(), audio);
    if audio {
        let samples = output(
            Command::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(path)
                .args([
                    "-vn",
                    "-af",
                    "aresample=async=1:first_pts=0",
                    "-ar",
                    "48000",
                    "-ac",
                    "1",
                    "-f",
                    "s16le",
                    "pipe:1",
                ]),
        );
        let click = samples
            .as_chunks::<2>()
            .0
            .iter()
            .position(|v| i16::from_le_bytes(*v).unsigned_abs() > 8000)
            .unwrap();
        assert!(
            (click as f64 / 48000. - 0.8).abs() <= 0.1,
            "{path:?} click at {click} samples"
        );
    }
}

#[test]
#[ignore = "requires FFmpeg and ffprobe to generate and measure the four fixtures"]
fn trim_preserves_flash_and_click() {
    let dir = std::env::temp_dir().join(format!("hg-timing-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for (case, video, audio) in [
        ("together", 0., Some(0.)),
        ("video-late", 0.5, Some(0.)),
        ("audio-late", 0., Some(0.5)),
        ("silent", 0., None),
    ] {
        let input = dir.join(format!("{case}-in.mov"));
        fixture(&input, video, audio);
        for format in [Format::Mp4, Format::ProRes] {
            let path = format.destination(&dir.join(case));
            render(&timeline(&input, format), &path).unwrap();
            check_output(&path, audio.is_some());
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires FFmpeg and ffprobe"]
fn moved_movie_relinks_without_accepting_a_different_movie_with_the_same_poster() {
    let dir = std::env::temp_dir().join(format!("hg-media-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let original = dir.join("original.mov");
    let copy = dir.join("copy.mov");
    fixture(&original, 0., None);
    let t = timeline(&original, Format::Frames);
    let saved: Timeline = serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap();
    assert_eq!(t, saved);
    let clip = saved.clip.as_ref().unwrap();
    fs::copy(&original, &copy).unwrap();
    let timestamp = std::time::UNIX_EPOCH + std::time::Duration::from_secs(123456);
    fs::File::options()
        .write(true)
        .open(&copy)
        .unwrap()
        .set_modified(timestamp)
        .unwrap();
    fs::remove_file(&original).unwrap();
    let dest = dir.join("frames");
    assert!(
        render(&saved, &dest)
            .unwrap_err()
            .to_string()
            .contains("missing")
    );
    let same = MovieIdentity::inspect(&copy).unwrap();
    assert_ne!(Some(same), saved.movie_identity);
    same.check_relink(clip, t.movie_identity).unwrap();
    let mut too_short = same;
    too_short.frames = clip.end - 1;
    assert!(too_short.check_relink(clip, None).is_err());
    fixture(&original, 0., Some(0.));
    let other = MovieIdentity::inspect(&original).unwrap();
    assert!(other.check_relink(clip, t.movie_identity).is_err());
    assert!(
        render(&saved, &dest)
            .unwrap_err()
            .to_string()
            .contains("changed")
    );
    assert!(!dest.exists());
    fs::remove_dir_all(dir).unwrap();
}
