use super::Clip;
use crate::{engine, files::Result};
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::OnceLock,
};

enum Backend {
    Ffmpeg,
    Native(PathBuf),
    EncoderOnly,
    Missing,
}

fn executable(name: &str) -> bool {
    tool(name)
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn helper(exe: &Path) -> Option<PathBuf> {
    let contents = exe.parent()?.parent()?;
    if !contents.ends_with("Contents") || !exe.parent()?.ends_with("MacOS") {
        return None;
    }
    Some(contents.join("Helpers/HalfgrainVideo"))
}

fn backend() -> &'static Backend {
    static BACKEND: OnceLock<Backend> = OnceLock::new();
    BACKEND.get_or_init(|| {
        let native = std::env::current_exe()
            .ok()
            .and_then(|p| helper(&p))
            .filter(|p| p.is_file());
        let force_native =
            cfg!(debug_assertions) && std::env::var_os("HALFGRAIN_TEST_NATIVE").is_some();
        let encoder = !force_native && executable("ffmpeg");
        if encoder && executable("ffprobe") {
            Backend::Ffmpeg
        } else if let Some(path) = native {
            Backend::Native(path)
        } else if encoder {
            Backend::EncoderOnly
        } else {
            Backend::Missing
        }
    })
}

pub(super) fn native() -> Option<Command> {
    match backend() {
        Backend::Native(path) => Some(Command::new(path)),
        _ => None,
    }
}

pub fn movie_export_available() -> bool {
    !matches!(backend(), Backend::Missing)
}

pub fn lossless_mp4_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        tool("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-encoders"])
            .output()
            .is_ok_and(|out| {
                out.status.success()
                    && String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .any(|line| line.split_whitespace().nth(1) == Some("libx264rgb"))
            })
    })
}

fn check_import(path: &Path) -> Result<()> {
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match backend() {
        Backend::Missing => Err("Open the macOS app bundle or install FFmpeg and ffprobe.".into()),
        Backend::EncoderOnly => Err("Video input requires ffprobe alongside FFmpeg.".into()),
        Backend::Native(_) if !matches!(extension.as_str(), "mov" | "mp4" | "m4v") =>
            Err("Use MOV, MP4 or M4V with macOS video, or install FFmpeg and ffprobe for additional formats.".into()),
        _ => Ok(()),
    }
}

#[derive(Clone, Copy)]
enum Input {
    Poster,
    Frames,
    Preview,
}

fn input(
    path: &Path,
    fps: usize,
    first: usize,
    size: Option<(usize, usize)>,
    count: usize,
    input: Input,
) -> Result<Command> {
    check_import(path)?;
    let poster = matches!(input, Input::Poster);
    if let Some(mut cmd) = native() {
        cmd.arg(if poster { "poster" } else { "read" })
            .arg(path)
            .args([fps.to_string(), first.to_string(), count.to_string()]);
        if let Some((w, h)) = size {
            cmd.args([w.to_string(), h.to_string()]);
        } else {
            cmd.args(["auto", "auto"]);
        }
        return Ok(cmd);
    }
    let mut cmd = video_input(path, fps, first, size, count, input);
    if poster {
        cmd.args(["-c:v", "png", "-f", "image2pipe", "pipe:1"]);
    } else {
        cmd.args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"]);
    }
    Ok(cmd)
}

fn timing(mut cmd: Command, path: &Path) -> Result<(f64, f64)> {
    let output = cmd.arg("probe").arg(path).output()?;
    if !output.status.success() {
        return Err(
            "macOS cannot read this video. Check the codec or install FFmpeg and ffprobe.".into(),
        );
    }
    parse_timing(&output.stdout)
}

fn parse_timing(bytes: &[u8]) -> Result<(f64, f64)> {
    let text = std::str::from_utf8(bytes)?;
    let mut values = text.split_whitespace().map(str::parse::<f64>);
    match (values.next(), values.next(), values.next()) {
        (Some(Ok(rate)), Some(Ok(seconds)), None)
            if rate.is_finite() && rate > 0. && seconds.is_finite() && seconds > 0. =>
        {
            Ok((rate, seconds))
        }
        _ => Err("No readable video timing".into()),
    }
}

pub struct VideoReader {
    child: Process,
    size: (usize, usize),
}

impl VideoReader {
    pub fn open(
        path: &Path,
        size: (usize, usize),
        fps: usize,
        first: usize,
        count: usize,
    ) -> Result<Self> {
        Self::start(path, size, fps, first, count, Input::Frames)
    }

    pub fn open_preview(
        path: &Path,
        size: (usize, usize),
        fps: usize,
        first: usize,
        count: usize,
    ) -> Result<Self> {
        Self::start(path, size, fps, first, count, Input::Preview)
    }

    fn start(
        path: &Path,
        size: (usize, usize),
        fps: usize,
        first: usize,
        count: usize,
        purpose: Input,
    ) -> Result<Self> {
        let (width, height) = size;
        if !path.is_file() {
            return Err("Video file missing. Reattach it in Timeline.".into());
        }
        if width == 0
            || height == 0
            || width > engine::MAX_PIXELS / height
            || !(1..=120).contains(&fps)
            || count == 0
        {
            return Err("Invalid video dimensions or timing".into());
        }
        let mut cmd = input(path, fps, first, Some(size), count, purpose)?;
        let child = cmd
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot start video decoder: {e}"))?;
        Ok(Self {
            child: Process(child),
            size,
        })
    }

    pub fn read(&mut self, bytes: &mut Vec<u8>) -> Result<()> {
        bytes.resize(self.size.0 * self.size.1 * 4, 0);
        self.child
            .0
            .stdout
            .as_mut()
            .unwrap()
            .read_exact(bytes)
            .map_err(
                |_| "Video ended early or failed to decode. Check the frame count and video file.",
            )?;
        Ok(())
    }

    pub(super) fn finish(&mut self) -> Result<()> {
        if !self.child.0.wait()?.success() {
            return Err("Video decode failed".into());
        }
        Ok(())
    }
}

pub fn video_timing(path: &Path) -> Result<(usize, usize)> {
    check_import(path)?;
    let (rate, seconds) = if let Some(cmd) = native() {
        timing(cmd, path)?
    } else {
        ffprobe_timing(path)?
    };
    let fps = rate.round().clamp(1., 120.) as usize;
    let frames = (seconds * fps as f64).round() as usize;
    if frames < 2 {
        return Err("Video is shorter than two timeline frames".into());
    }
    Ok((fps, frames.min(1_000_000_000)))
}

fn ffprobe_timing(path: &Path) -> Result<(f64, f64)> {
    let info = tool("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "V:0",
            "-show_entries",
            "stream=avg_frame_rate,r_frame_rate,duration,nb_frames:format=duration",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("Cannot start ffprobe: {e}"))?;
    if !info.status.success() {
        return Err("Cannot read the selected video".into());
    }
    let data: serde_json::Value = serde_json::from_slice(&info.stdout)?;
    let track = &data["streams"][0];
    let rate = ["avg_frame_rate", "r_frame_rate"]
        .into_iter()
        .find_map(|field| {
            let (n, d) = track[field].as_str()?.split_once('/')?;
            let r = n.parse::<f64>().ok()? / d.parse::<f64>().ok()?;
            (r.is_finite() && r > 0.).then_some(r)
        })
        .ok_or("No readable video stream")?;
    let num = |v: &serde_json::Value| {
        v.as_str()?
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && *x > 0.)
    };
    let seconds = num(&track["duration"])
        .or_else(|| num(&track["nb_frames"]).map(|n| n / rate))
        .or_else(|| num(&data["format"]["duration"]))
        .ok_or("Unknown video duration")?;
    Ok((rate, seconds))
}

fn video_input(
    path: &Path,
    fps: usize,
    first: usize,
    size: Option<(usize, usize)>,
    count: usize,
    input: Input,
) -> Command {
    let mut cmd = ffmpeg();
    if matches!(input, Input::Preview) {
        // Frame threading queues decoded pictures before the first one can be displayed.
        cmd.args(["-threads:v", "2"]);
    }
    let seek = (first / fps).saturating_sub(1);
    if seek > 0 {
        cmd.args(["-ss", &seek.to_string()]);
    }
    let mut filter =
        format!("setpts=PTS+{seek}/TB,fps={fps},trim=start_pts={first},setpts=PTS-STARTPTS");
    if let Some((width, height)) = size {
        filter.push_str(&format!(
            ",scale={width}:{height}:force_original_aspect_ratio=decrease"
        ));
        filter.push_str(&format!(",pad={width}:{height}:(ow-iw)/2:(oh-ih)/2"));
    }
    cmd.arg("-i").arg(path).args([
        "-map",
        "0:V:0",
        "-an",
        "-vf",
        &filter,
        "-frames:v",
        &count.to_string(),
    ]);
    cmd
}

pub fn poster(clip: &Clip, thumbnail: bool) -> Result<Vec<u8>> {
    if clip.fps == 0 {
        return Err("Invalid video rate".into());
    }
    let mut cmd = input(
        &clip.path,
        clip.fps,
        clip.first,
        thumbnail.then_some((640, 360)),
        1,
        Input::Poster,
    )?;
    let output = cmd
        .output()
        .map_err(|e| format!("Cannot start video decoder: {e}"))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err("Cannot decode first video frame".into());
    }
    Ok(output.stdout)
}

fn tool(name: &str) -> Command {
    for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
        let path = Path::new(dir).join(name);
        if path.is_file() {
            return Command::new(path);
        }
    }
    Command::new(name)
}
pub(super) fn ffmpeg() -> Command {
    let mut cmd = tool("ffmpeg");
    cmd.args(["-nostdin", "-loglevel", "error"]);
    cmd
}
pub(super) struct Process(pub(super) Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_timing_accepts_fractional_rates_and_rejects_invalid_output() {
        assert_eq!(parse_timing(b"  29.97  0.041\n").unwrap(), (29.97, 0.041));
        for sample in [
            "",
            "24",
            "bad 1",
            "25 bad",
            "NaN 1",
            "24 inf",
            "0 1",
            "-1 2",
            "30 0",
            "24 -3",
            "24 2 extra",
        ] {
            assert!(parse_timing(sample.as_bytes()).is_err(), "{sample}");
        }
        assert!(parse_timing(&[255]).is_err());
    }

    #[test]
    fn native_helper_is_relative_to_the_app_bundle() {
        assert_eq!(
            helper(Path::new(
                "/Volumes/Work space/Halfgrain.app/Contents/MacOS/Halfgrain"
            ))
            .unwrap(),
            Path::new("/Volumes/Work space/Halfgrain.app/Contents/Helpers/HalfgrainVideo")
        );
        assert!(helper(Path::new("/tmp/target/release/halfgrain")).is_none());
    }
}
