use super::{Clip, Timeline};
use crate::{engine, files::Result};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{OnceLock, mpsc},
    time::Duration,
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
    identity: Option<MovieIdentity>,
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
    let origin = match identity {
        Some(id) => id.origin_us as f64 / 1e6,
        None => ffprobe_timing(path, &|| false)?.origin,
    };
    let mut cmd = video_input(path, fps, first, size, count, input, origin);
    if poster {
        cmd.args(["-c:v", "png", "-f", "image2pipe", "pipe:1"]);
    } else {
        cmd.args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"]);
    }
    Ok(cmd)
}

#[derive(Debug, PartialEq)]
struct Timing {
    rate: f64,
    seconds: f64,
    width: u32,
    height: u32,
    origin: f64,
}

fn parse_timing(bytes: &[u8]) -> Result<Timing> {
    let values = std::str::from_utf8(bytes)?
        .split_whitespace()
        .map(str::parse::<f64>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let [rate, seconds, width, height, origin] = values[..] else {
        return Err("No readable video timing".into());
    };
    if !values.iter().all(|n| n.is_finite())
        || rate <= 0.
        || seconds <= 0.
        || width < 1.
        || height < 1.
        || origin < 0.
    {
        return Err("Invalid video timing".into());
    }
    Ok(Timing {
        rate,
        seconds,
        width: width.round() as u32,
        height: height.round() as u32,
        origin,
    })
}

fn probe(mut cmd: Command, path: &Path, cancelled: &dyn Fn() -> bool) -> Result<Vec<u8>> {
    let mut child = Process(cmd.arg(path).stdout(Stdio::piped()).spawn()?);
    let mut stdout = child.0.stdout.take().unwrap();
    let data = Pipe::new(move |()| {
        let mut data = Vec::new();
        stdout.read_to_end(&mut data)?;
        Ok(data)
    })
    .run((), cancelled)?;
    if !child.finish(cancelled)? {
        return Err("Cannot read movie details. Check the codec or relink the video.".into());
    }
    Ok(data)
}

// Cheap change detection for linked media, not a guarantee of byte identity.
// Sample the middle and end too, so movies with a shared poster can be distinguished.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovieIdentity {
    bytes: u64,
    modified_ns: Option<u64>,
    samples: u32,
    width: u32,
    height: u32,
    origin_us: u64,
    pub fps: usize,
    pub frames: usize,
}

const CHANGED: &str = "Linked movie changed. Use Timeline → Advanced → Relink video…";
const MISSING: &str = "Movie missing. Use Timeline → Advanced → Relink video…";

fn fingerprint(path: &Path) -> Result<(u64, Option<u64>, u32)> {
    let mut file = std::fs::File::open(path).map_err(|_| MISSING)?;
    let meta = file.metadata()?;
    let modified = meta.modified().ok().and_then(|mtime| {
        mtime
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos()
            .try_into()
            .ok()
    });
    let mut hash = crc32fast::Hasher::new();
    let mut buf = [0; 4096];
    let last = meta.len().saturating_sub(buf.len() as u64);
    for offset in [0, last / 2, last] {
        file.seek(SeekFrom::Start(offset))?;
        let n = meta.len().min(buf.len() as u64) as usize;
        file.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
    }
    Ok((meta.len(), modified, hash.finalize()))
}

impl MovieIdentity {
    pub fn inspect(path: &Path) -> Result<Self> {
        Self::inspect_until(path, &|| false)
    }

    fn inspect_until(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<Self> {
        let (bytes, modified_ns, samples) = fingerprint(path)?;
        check_import(path)?;
        let timing = if let Some(mut cmd) = native() {
            cmd.arg("probe");
            parse_timing(&probe(cmd, path, cancelled)?)?
        } else {
            ffprobe_timing(path, cancelled)?
        };
        let fps = timing.rate.round().clamp(1., 120.) as usize;
        let frames = (timing.seconds * fps as f64).round() as usize;
        if frames < 2 {
            return Err("Video is shorter than two timeline frames".into());
        }
        Ok(Self {
            bytes,
            modified_ns,
            samples,
            width: timing.width,
            height: timing.height,
            origin_us: (timing.origin * 1e6).round() as u64,
            fps,
            frames: frames.min(1_000_000_000),
        })
    }

    pub(super) fn fits(self, clip: &Clip) -> bool {
        self.fps == clip.fps
            && self.frames >= clip.end
            && self.frames <= 1_000_000_000
            && self.width > 0
            && self.height > 0
            && self.bytes > 0
    }

    pub fn check_file(self, path: &Path) -> Result<()> {
        if fingerprint(path)? != (self.bytes, self.modified_ns, self.samples) {
            return Err(CHANGED.into());
        }
        Ok(())
    }

    pub fn check_timeline(self, saved: Option<Self>, fps: usize, end: usize) -> Result<()> {
        if saved.is_some_and(|id| id != self) {
            return Err(CHANGED.into());
        }
        if end > (self.frames as f64 * fps as f64 / self.fps as f64).round() as usize {
            return Err("Movie is shorter than the timeline. Relink the original video.".into());
        }
        Ok(())
    }

    pub fn check_relink(self, clip: &Clip, saved: Option<Self>) -> Result<()> {
        if !self.fits(clip) {
            return Err("Movie rate or length does not match the saved video range.".into());
        }
        // Copying a file can change its modification date.
        if let Some(mut old) = saved {
            old.modified_ns = self.modified_ns;
            if old != self {
                return Err(
                    "This movie does not match the saved source. Choose the original movie.".into(),
                );
            }
        }
        Ok(())
    }

    pub(super) fn origin(self) -> f64 {
        self.origin_us as f64 / 1e6
    }
}

impl Timeline {
    pub(super) fn movie_for_export(
        &self,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<MovieIdentity>> {
        let Some(clip) = &self.clip else {
            return Ok(None);
        };
        let current = MovieIdentity::inspect_until(&clip.path, cancelled)?;
        current.check_timeline(
            self.movie_identity,
            self.fps,
            clip.start(self.fps) + self.frames,
        )?;
        Ok(Some(current))
    }
}

pub struct VideoReader {
    child: Process,
    frames: Option<Pipe<Vec<u8>, Vec<u8>>>,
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
        Self::open_linked(path, size, fps, first, count, None)
    }

    pub(super) fn open_linked(
        path: &Path,
        size: (usize, usize),
        fps: usize,
        first: usize,
        count: usize,
        identity: Option<MovieIdentity>,
    ) -> Result<Self> {
        Self::start(path, size, fps, first, count, Input::Frames, identity)
    }

    pub fn open_preview(
        path: &Path,
        size: (usize, usize),
        fps: usize,
        first: usize,
        count: usize,
    ) -> Result<Self> {
        Self::open_preview_linked(path, size, fps, first, count, None)
    }

    pub fn open_preview_linked(
        path: &Path,
        size: (usize, usize),
        fps: usize,
        first: usize,
        count: usize,
        identity: Option<MovieIdentity>,
    ) -> Result<Self> {
        if let Some(id) = identity {
            id.check_file(path)?;
        }
        Self::start(path, size, fps, first, count, Input::Preview, identity)
    }

    fn start(
        path: &Path,
        size: (usize, usize),
        fps: usize,
        first: usize,
        count: usize,
        purpose: Input,
        identity: Option<MovieIdentity>,
    ) -> Result<Self> {
        let (width, height) = size;
        if !path.is_file() {
            return Err(MISSING.into());
        }
        if width == 0
            || height == 0
            || width > engine::MAX_PIXELS / height
            || !(1..=120).contains(&fps)
            || count == 0
        {
            return Err("Invalid video dimensions or timing".into());
        }
        let mut cmd = input(path, fps, first, Some(size), count, purpose, identity)?;
        let child = cmd
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot start video decoder: {e}"))?;
        Ok(Self {
            child: Process(child),
            frames: None,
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

    pub(super) fn read_until(
        &mut self,
        bytes: &mut Vec<u8>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<()> {
        bytes.resize(self.size.0 * self.size.1 * 4, 0);
        let frames = self.frames.get_or_insert_with(|| {
            let mut stdout = self.child.0.stdout.take().unwrap();
            Pipe::new(move |mut bytes: Vec<u8>| {
                stdout.read_exact(&mut bytes).map_err(|error| {
                    std::io::Error::new(error.kind(), "Video ended early or failed to decode. Check the frame count and video file.")
                })?;
                Ok(bytes)
            })
        });
        *bytes = frames.run(std::mem::take(bytes), cancelled)?;
        Ok(())
    }

    pub(super) fn finish(&mut self, cancelled: &dyn Fn() -> bool) -> Result<()> {
        if !self.child.finish(cancelled)? {
            return Err("Video decode failed".into());
        }
        Ok(())
    }
}

pub fn video_timing(path: &Path) -> Result<(usize, usize)> {
    let identity = MovieIdentity::inspect(path)?;
    Ok((identity.fps, identity.frames))
}

fn ffprobe_timing(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<Timing> {
    let mut cmd = tool("ffprobe");
    cmd.args([
        "-v", "error", "-select_streams", "V:0", "-show_entries",
        "stream=avg_frame_rate,r_frame_rate,duration,nb_frames,width,height,start_time:format=duration,start_time",
        "-of", "json",
    ]);
    let data: serde_json::Value = serde_json::from_slice(&probe(cmd, path, cancelled)?)?;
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
    let start = |v: &serde_json::Value| {
        v["start_time"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or_default()
    };
    let origin = (start(track) - start(&data["format"])).max(0.);
    let seconds = num(&track["duration"])
        .or_else(|| num(&track["nb_frames"]).map(|n| n / rate))
        .or_else(|| num(&data["format"]["duration"]).map(|d| d - origin))
        .ok_or("Unknown video duration")?;
    let dimension = |name: &str| {
        track[name]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .filter(|n| *n > 0)
            .ok_or("Unknown movie dimensions")
    };
    Ok(Timing {
        rate,
        seconds,
        width: dimension("width")?,
        height: dimension("height")?,
        origin,
    })
}

fn video_input(
    path: &Path,
    fps: usize,
    first: usize,
    size: Option<(usize, usize)>,
    count: usize,
    input: Input,
    origin: f64,
) -> Command {
    let mut cmd = ffmpeg();
    if matches!(input, Input::Preview) {
        // Frame threading queues decoded pictures before the first one can be displayed.
        cmd.args(["-threads:v", "2"]);
    }
    let seek = (first / fps).saturating_sub(1);
    if seek > 0 || origin > 0. {
        cmd.args(["-ss", &format!("{:.9}", origin + seek as f64)]);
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
    linked_poster(clip, thumbnail, None)
}

pub fn linked_poster(
    clip: &Clip,
    thumbnail: bool,
    identity: Option<MovieIdentity>,
) -> Result<Vec<u8>> {
    if let Some(id) = identity {
        id.check_file(&clip.path)?;
    }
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
        identity,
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
// One I/O worker per child, with at most one frame in flight. The caller
// retains Process and the cancellation callback, which need not be Send.
// Returning early drops Process, killing and reaping the child even if its
// pipe is blocked. Dropping the sender also releases an idle worker.
pub(super) struct Pipe<I, O> {
    tasks: mpsc::Sender<I>,
    done: mpsc::Receiver<std::io::Result<O>>,
}
impl<I: Send + 'static, O: Send + 'static> Pipe<I, O> {
    pub(super) fn new(mut op: impl FnMut(I) -> std::io::Result<O> + Send + 'static) -> Self {
        let (tasks, receive) = mpsc::channel();
        let (send, done) = mpsc::channel();
        std::thread::spawn(move || {
            for task in receive {
                if send.send(op(task)).is_err() {
                    break;
                }
            }
        });
        Self { tasks, done }
    }

    pub(super) fn run(&self, task: I, cancelled: &dyn Fn() -> bool) -> Result<O> {
        self.tasks.send(task).map_err(|_| "Movie pipe closed")?;
        loop {
            let response = self.done.recv_timeout(Duration::from_millis(25));
            if cancelled() {
                return Err("Export cancelled".into());
            }
            match response {
                Ok(result) => return Ok(result?),
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err("Movie pipe closed".into()),
                Err(mpsc::RecvTimeoutError::Timeout) => (),
            }
        }
    }
}

pub(super) struct Process(pub(super) Child);
impl Process {
    pub(super) fn finish(&mut self, cancelled: &dyn Fn() -> bool) -> Result<bool> {
        loop {
            if cancelled() {
                return Err("Export cancelled".into());
            }
            if let Some(status) = self.0.try_wait()? {
                return Ok(status.success());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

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
        assert_eq!(
            parse_timing(b"  29.97  0.041 96 64 0.5\n").unwrap(),
            Timing {
                rate: 29.97,
                seconds: 0.041,
                width: 96,
                height: 64,
                origin: 0.5
            }
        );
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
            "24 2 0 64 0",
            "24 2 96 64 NaN",
            "24 2 96 64 -1",
        ] {
            assert!(parse_timing(sample.as_bytes()).is_err(), "{sample}");
        }
        assert!(parse_timing(&[255]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn stalled_children_cancel_and_leave_the_destination_intact() {
        use std::{fs, io::Write, time::Instant};
        let dir = std::env::temp_dir().join(format!("hg-pipes-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let dest = dir.join("out.mov");
        fs::write(&dest, b"existing").unwrap();
        for script in [
            "printf x; exec sleep 15",       // decoder stops midway through a frame
            "exec sleep 15",                 // encoder never reads its input
            "cat >/dev/null; exec sleep 15", // accepts EOF but never exits
        ] {
            let start = Instant::now();
            let cancel = || start.elapsed() >= Duration::from_millis(100);
            let mut pid = None;
            let result = crate::files::stage_movie(&dest, |path| {
                fs::write(path, b"partial")?;
                let mut child = Process(
                    Command::new("sh")
                        .args(["-c", script])
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .spawn()?,
                );
                pid = Some(child.0.id());
                if script.starts_with("printf") {
                    let mut reader = VideoReader {
                        child,
                        frames: None,
                        size: (16, 16),
                    };
                    reader.read_until(&mut Vec::new(), &cancel)?;
                } else {
                    let mut stdin = child.0.stdin.take().unwrap();
                    if script.starts_with("exec") {
                        Pipe::new(move |()| stdin.write_all(&vec![0; 4 * 1024 * 1024]))
                            .run((), &cancel)?;
                    } else {
                        drop(stdin);
                    }
                    child.finish(&cancel)?;
                }
                Ok(())
            });
            assert_eq!(result.err().unwrap().to_string(), "Export cancelled");
            assert!(start.elapsed() < Duration::from_secs(3), "{script}");
            assert!(
                !Command::new("kill")
                    .args(["-0", &pid.unwrap().to_string()])
                    .stderr(Stdio::null())
                    .status()
                    .unwrap()
                    .success()
            );
            assert_eq!(fs::read(&dest).unwrap(), b"existing");
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        }
        let mut slow = Process(
            Command::new("sh")
                .args(["-c", "sleep 0.2; cat >/dev/null"])
                .stdin(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut stdin = slow.0.stdin.take().unwrap();
        Pipe::new(move |()| stdin.write_all(&vec![0; 4 * 1024 * 1024]))
            .run((), &|| false)
            .unwrap();
        assert!(slow.finish(&|| false).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cancellation_beats_a_broken_pipe() {
        let pipe = Pipe::new(|()| Err::<(), _>(std::io::ErrorKind::BrokenPipe.into()));
        assert_eq!(
            pipe.run((), &|| true).unwrap_err().to_string(),
            "Export cancelled"
        );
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
