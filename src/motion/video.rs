use super::{Command, Path, Result, Stdio, tool};
use std::{path::PathBuf, sync::OnceLock};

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

pub(super) fn check_import(path: &Path) -> Result<()> {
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

pub(super) fn input(
    path: &Path,
    fps: usize,
    first: usize,
    size: Option<(usize, usize)>,
    count: usize,
    poster: bool,
) -> Result<Command> {
    check_import(path)?;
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
    let mut cmd = super::video_input(path, fps, first, size, count);
    if poster {
        cmd.args(["-c:v", "png", "-f", "image2pipe", "pipe:1"]);
    } else {
        cmd.args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"]);
    }
    Ok(cmd)
}

pub(super) fn timing(mut cmd: Command, path: &Path) -> Result<(f64, f64)> {
    let output = cmd.arg("probe").arg(path).output()?;
    if !output.status.success() {
        return Err(
            "macOS cannot read this video. Check the codec or install FFmpeg and ffprobe.".into(),
        );
    }
    let text = std::str::from_utf8(&output.stdout)?;
    let mut values = text.split_whitespace().map(str::parse::<f64>);
    match (values.next(), values.next()) {
        (Some(Ok(rate)), Some(Ok(seconds)))
            if rate.is_finite() && rate > 0. && seconds.is_finite() && seconds > 0. =>
        {
            Ok((rate, seconds))
        }
        _ => Err("No readable video timing".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
