use eframe::egui::{ColorImage, Context};
use halfgrain::engine::{self, Coverage, Quality, RenderContext, RenderRequest, Source};
use halfgrain::files::{self, ExportKind, Picture, Result};
use halfgrain::motion;
use halfgrain::params::{Algorithm, Mode, Params, Rgb, Swatch};
use halfgrain::project::{Project, Revision, Session, SourceFile};
use rayon::prelude::*;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Weak};
use std::thread;
use std::time::{Duration, Instant};

pub(super) struct OpenedDocument {
    pub(super) book: Box<super::projects::Book>,
    pub(super) name: String,
    pub(super) proxy: Arc<Source>,
    pub(super) source: Arc<Source>,
    pub(super) view: ColorImage,
    pub(super) thumb: Arc<Source>,
    pub(super) icon: ColorImage,
}
pub(super) struct PreviewResult {
    pub(super) video: Option<VideoFrame>,
    pub(super) id: u64,
    pub(super) image: ColorImage,
    pub(super) cover: (usize, usize),
    pub(super) palette: Option<Vec<Swatch>>,
    pub(super) coverage: Vec<Coverage>,
    pub(super) quality: Quality,
    pub(super) elapsed: Duration,
}
pub(super) enum Event {
    VideoImport(super::timeline::Import),
    Poster(u64, Result<ColorImage>),
    SaveFailed(u64, String),
    Saved(u64, PathBuf, Box<Session>, bool, Revision),
    Snapshot(u64, u64, bool, ColorImage),

    Opened(OpenedDocument),
    Preview(PreviewResult),
    Failed {
        id: u64,
        error: String,
    },
    StyleTile(Weak<()>, String, ColorImage, Vec<Rgb>),
    Tile {
        token: Weak<()>,
        id: u64,
        algorithm: Algorithm,
        image: ColorImage,
    },
    Palette(u64, Vec<Swatch>),
    SequencePalette(Weak<()>, std::result::Result<Vec<Swatch>, String>),
    Message(String),
    ExportDone(String),
}

#[derive(Clone, PartialEq)]
pub(super) struct VideoRequest {
    pub(super) path: PathBuf,
    pub(super) fps: usize,
    pub(super) frame: usize,
    pub(super) end: usize,
}
pub(super) struct VideoFrame {
    pub(super) source: Arc<Source>,
    pub(super) image: ColorImage,
}
struct Stream {
    request: VideoRequest,
    size: (usize, usize),
    reader: motion::VideoReader,
    bytes: Vec<u8>,
    source: Arc<Source>,
}
fn decode(stream: &mut Option<Stream>, job: &mut PreviewJob) -> Result<Option<VideoFrame>> {
    let Some(req) = &job.video else {
        *stream = None;
        return Ok(None);
    };
    let (w, h) = job.source.size();
    let side = job.quality.side().unwrap_or(w.max(h)).min(w.max(h));
    let dim = |n: usize| ((n as f64 * side as f64 / w.max(h) as f64).round() as usize).max(1);
    let size = (dim(w), dim(h));
    let reuse = stream.as_ref().is_some_and(|s| {
        s.request.path == req.path
            && s.request.fps == req.fps
            && s.request.end == req.end
            && s.size == size
            && s.source.size() == (w, h)
            && (s.request.frame == req.frame || s.request.frame + 1 == req.frame)
    });
    if !reuse {
        *stream = None;
        let reader = motion::VideoReader::open_preview(
            &req.path,
            size,
            req.fps,
            req.frame,
            req.end - req.frame,
        )?;
        *stream = Some(Stream {
            request: req.clone(),
            size,
            reader,
            bytes: vec![],
            source: job.source.clone(),
        });
    }
    let s = stream.as_mut().unwrap();
    if s.bytes.is_empty() || s.request.frame != req.frame {
        if let Err(e) = s.reader.read(&mut s.bytes) {
            *stream = None;
            return Err(e);
        }
        s.request.frame = req.frame;
        s.source = Arc::new(Source::new(w, h, size.0, size.1, &s.bytes));
    }
    job.source = s.source.clone();
    Ok(Some(VideoFrame {
        source: s.source.clone(),
        image: ColorImage::new(
            [size.0, size.1],
            s.bytes
                .par_chunks_exact(4)
                .with_min_len(32768)
                .map(|p| eframe::egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]))
                .collect(),
        ),
    }))
}

fn probe(path: PathBuf, target: Option<u64>) -> Result<Event> {
    let path = path.canonicalize()?;
    let (fps, frames) = motion::video_timing(&path)?;
    Ok(Event::VideoImport(super::timeline::Import::new(
        path, target, fps, frames,
    )))
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct PlaybackFrame {
    pub document: u64,
    pub start: usize,
    pub frame: usize,
    pub smoothing: f64,
}

pub(super) struct PreviewJob {
    pub(super) adjusted: bool,
    pub(super) video: Option<VideoRequest>,
    pub(super) id: u64,
    pub(super) source: Arc<Source>,
    pub(super) proxy: Arc<Source>,
    pub(super) params: Params,
    pub(super) image_drag: Option<Arc<Params>>,
    pub(super) quality: Quality,
    pub(super) steady: Option<PlaybackFrame>,
}

#[derive(Default)]
struct Playback {
    memory: engine::Memory,
    next: Option<(PlaybackFrame, Quality)>,
}

impl Playback {
    fn follow(&mut self, job: &PreviewJob) -> Option<(f64, &mut engine::Memory)> {
        let Some(current) = job
            .steady
            .filter(|f| f.smoothing > 0. || job.params.effects.iter().any(|e| e.persistent()))
        else {
            self.next = None;
            self.memory.clear();
            return None;
        };
        if current.frame == current.start || self.next != Some((current, job.quality)) {
            self.memory.clear();
        }
        self.next = Some((
            PlaybackFrame {
                frame: current.frame + 1,
                ..current
            },
            job.quality,
        ));
        Some((current.smoothing, &mut self.memory))
    }
}

type Work = Box<dyn FnOnce(&dyn Fn(Event)) + Send>;

pub(super) struct Worker {
    jobs: Sender<Work>,
    previews: Sender<PreviewJob>,
    drags: Sender<PreviewJob>,
}

fn to_image(px: &[u32], w: usize, h: usize) -> ColorImage {
    let pixels = px
        .par_iter()
        .with_min_len(32768)
        .map(|v| {
            let [r, g, b, a] = v.to_le_bytes();
            eframe::egui::Color32::from_rgba_unmultiplied(r, g, b, a)
        })
        .collect();
    ColorImage::new([w, h], pixels)
}

impl Worker {
    pub(super) fn new(ctx: Context) -> (Self, Receiver<Event>) {
        let (events, inbox) = channel();
        let previews = Self::previewer(&ctx, &events);
        let drags = Self::previewer(&ctx, &events);
        let (jobs, queue) = channel::<Work>();
        let queue = Arc::new(std::sync::Mutex::new(queue));
        for _ in 0..3 {
            let (queue, events, ctx) = (queue.clone(), events.clone(), ctx.clone());
            thread::spawn(move || {
                loop {
                    let job = queue.lock().unwrap().recv();
                    let Ok(job) = job else { break };
                    job(&|e| {
                        let _ = events.send(e);
                        ctx.request_repaint();
                    });
                }
            });
        }
        (
            Self {
                jobs,
                previews,
                drags,
            },
            inbox,
        )
    }

    fn previewer(ctx: &Context, events: &Sender<Event>) -> Sender<PreviewJob> {
        let (previews, jobs) = channel::<PreviewJob>();
        let (out, repaint) = (events.clone(), ctx.clone());
        thread::spawn(move || {
            let mut cache = RenderContext::default();
            let mut playback = Playback::default();
            let mut stream = None;
            loop {
                let mut job = match jobs.recv_timeout(Duration::from_secs(4)) {
                    Ok(j) => j,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        stream = None;
                        continue;
                    }
                    Err(_) => break,
                };
                while let Ok(newer) = jobs.try_recv() {
                    job = newer;
                }
                let side = repaint.input(|i| i.max_texture_side);
                let (video, (r, elapsed)) = match decode(&mut stream, &mut job).and_then(|video| {
                    let steady = playback.follow(&job);
                    let start = Instant::now();
                    if video.is_none() {
                        cache.set_proxy(&job.source, &job.proxy);
                    }
                    if let Some(start) = &job.image_drag
                        && job.params.mode == Mode::Indexed
                        && job.params.palette.is_none()
                    {
                        job.params.palette =
                            Some(cache.drag_palette(&job.source, start, &job.params));
                    }
                    let mut request =
                        RenderRequest::preview(&job.source, &job.params, job.quality, side);
                    if let Some((amount, memory)) = steady {
                        request = request.temporal(amount, memory);
                    }
                    let result = if job.adjusted {
                        cache.preview_adjusted(request)
                    } else {
                        cache.render(request)
                    };
                    result.map(|r| (video, (r, start.elapsed())))
                }) {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = out.send(Event::Failed {
                            id: job.id,
                            error: e.to_string(),
                        });
                        repaint.request_repaint();
                        continue;
                    }
                };
                let image = to_image(&r.px, r.width, r.height);
                if out
                    .send(Event::Preview(PreviewResult {
                        video,
                        id: job.id,
                        image,
                        cover: r.cover,
                        palette: r.palette,
                        coverage: r.coverage,
                        quality: job.quality,
                        elapsed,
                    }))
                    .is_err()
                {
                    return;
                }
                repaint.request_repaint();
            }
        });
        previews
    }

    pub(super) fn preview(&self, job: PreviewJob, dragging: bool) {
        let lane = if dragging {
            &self.drags
        } else {
            &self.previews
        };
        let _ = lane.send(job);
    }

    pub(super) fn spawn(&self, work: impl FnOnce(&dyn Fn(Event)) + Send + 'static) {
        let _ = self.jobs.send(Box::new(work));
    }

    pub(super) fn open(&self, files: Vec<PathBuf>) {
        self.load(files, None)
    }
    pub(super) fn load(&self, files: Vec<PathBuf>, relink: Option<PathBuf>) {
        self.spawn(move |send| {
            for path in files {
                let read = || -> Result<Event> {
                    if path
                        .extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("halfgrain"))
                    {
                        let opened = Project::open_document(&path, relink.as_deref())?;
                        let project = opened.project;
                        let picture = files::open_bytes(&project.source.bytes)?;
                        let mut book = super::projects::Book::new(
                            project.source,
                            Some((path.clone(), project.session, opened.revision)),
                        );
                        book.relinked = opened.relinked;
                        return Ok(open_book(book, picture));
                    }
                    if path.extension().is_some_and(|ext| {
                        super::VIDEO_TYPES
                            .iter()
                            .any(|v| ext.eq_ignore_ascii_case(v))
                    }) {
                        return probe(path.clone(), None);
                    }
                    let bytes = std::fs::read(&path)?;
                    let picture = files::open_bytes(&bytes)?;
                    Ok(open_book(
                        super::projects::Book::new(
                            SourceFile {
                                name: files::stem(&path),
                                path: Some(path.clone()),
                                bytes: bytes.into(),
                            },
                            None,
                        ),
                        picture,
                    ))
                };
                send(read().unwrap_or_else(|e| Event::Message(format!("{}: {e}", path.display()))));
            }
        });
    }
    pub(super) fn probe(&self, path: PathBuf, id: u64) {
        self.spawn(move |send| {
            send(probe(path, Some(id)).unwrap_or_else(|e| Event::Message(e.to_string())))
        })
    }
    pub(super) fn poster(&self, clip: motion::Clip, id: u64) {
        self.spawn(move |send| {
            let read = || -> Result<ColorImage> {
                let img = image::load_from_memory(&motion::poster(&clip, true)?)?.into_rgba8();
                Ok(ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    img.as_raw(),
                ))
            };
            send(Event::Poster(id, read()));
        });
    }
    pub(super) fn open_movie(&self, timeline: motion::Timeline) {
        self.spawn(move |send| {
            let read = || -> Result<Event> {
                let clip = timeline.clip.as_ref().unwrap();
                let bytes = motion::poster(clip, false)?;
                let picture = files::open_bytes(&bytes)?;
                let mut book = super::projects::Book::new(
                    SourceFile {
                        name: files::stem(&clip.path),
                        path: None,
                        bytes: bytes.into(),
                    },
                    None,
                );
                book.timeline = timeline;
                Ok(open_book(book, picture))
            };
            send(read().unwrap_or_else(|e| Event::Message(e.to_string())));
        });
    }
    pub(super) fn open_bytes(&self, name: String, bytes: Arc<[u8]>) {
        self.spawn(move |send| {
            send(match files::open_bytes(&bytes) {
                Ok(p) => open_book(
                    super::projects::Book::new(
                        SourceFile {
                            name,
                            path: None,
                            bytes,
                        },
                        None,
                    ),
                    p,
                ),
                Err(e) => Event::Message(format!("Could not open {name}: {e}")),
            })
        });
    }
    pub(super) fn snapshots(
        &self,
        id: u64,
        source: Arc<Source>,
        jobs: Vec<(u64, Params)>,
        large: bool,
    ) {
        self.spawn(move |send| {
            let mut cache = RenderContext::default();
            for (key, p) in jobs {
                match cache.render(RenderRequest::preview(
                    &source,
                    &p,
                    Quality::Standard,
                    if large { 2048 } else { 144 },
                )) {
                    Ok(r) => {
                        let mut image = to_image(&r.px, r.width, r.height);
                        if !large {
                            image = super::fit_texture(image, 144);
                        }
                        send(Event::Snapshot(id, key, large, image));
                    }
                    Err(e) => send(Event::Message(format!("Snapshot unavailable: {e}"))),
                }
            }
        })
    }
    pub(super) fn tiles(&self, id: u64, source: Arc<Source>, token: Weak<()>, jobs: Vec<Params>) {
        let jobs = jobs.into_iter().map(|p| (p.algorithm, p)).collect();
        self.render_tiles(
            move || source,
            token,
            jobs,
            move |token, algorithm, image, _, _| Event::Tile {
                token,
                id,
                algorithm,
                image,
            },
        );
    }

    pub(super) fn render_tiles<K: Send + 'static>(
        &self,
        source: impl FnOnce() -> Arc<Source> + Send + 'static,
        token: Weak<()>,
        jobs: Vec<(K, Params)>,
        event: impl Fn(Weak<()>, K, ColorImage, &Params, &engine::RenderedFrame) -> Event
        + Send
        + 'static,
    ) {
        self.spawn(move |send| {
            if token.strong_count() == 0 {
                return;
            }
            let source = source();
            let mut cache = RenderContext::default();
            for (key, p) in jobs {
                if token.strong_count() == 0 {
                    break;
                }
                let Ok(r) = cache.render(RenderRequest::preview(
                    &source,
                    &p,
                    Quality::Standard,
                    usize::MAX,
                )) else {
                    continue;
                };
                send(event(
                    token.clone(),
                    key,
                    to_image(&r.px, r.width, r.height),
                    &p,
                    &r,
                ));
            }
        });
    }

    pub(super) fn sequence_palette(
        &self,
        token: Weak<()>,
        timeline: motion::Timeline,
        source: Arc<Source>,
        params: Params,
    ) {
        self.spawn(move |send| {
            if token.strong_count() == 0 {
                return;
            }
            let inks = match timeline
                .sequence_palette_until(&source, &params, || token.strong_count() == 0)
            {
                Ok(Some(inks)) => Ok(inks),
                Ok(None) => Err("No automatic palette".into()),
                Err(e) => Err(e.to_string()),
            };
            send(Event::SequencePalette(token, inks));
        });
    }

    pub(super) fn palette_from(&self, file: PathBuf, n: usize, id: u64) {
        self.spawn(move |send| {
            send(match files::open(&file) {
                Ok(p) => {
                    let plain = Params {
                        mode: Mode::Rgb,
                        sharpen: 0.0,
                        ..Params::default()
                    };
                    let colours: Vec<Rgb> = engine::extract_palette(&p.source, &plain, n);
                    Event::Palette(id, colours.into_iter().map(Swatch::new).collect())
                }
                Err(e) => Event::Message(format!("Could not read {}: {e}", file.display())),
            });
        });
    }

    pub(super) fn export(&self, jobs: Vec<(Arc<Source>, ExportKind, Params)>) {
        self.spawn(move |send| {
            let total = jobs.len();
            let result = files::export_batch(&jobs, |i| {
                if total > 1 {
                    send(Event::Message(format!("Exporting {i} of {total}…")));
                }
            });
            let text = match result {
                Err(e) => format!("Export failed: {e}"),
                Ok(_) if total > 1 => format!("Saved {total} pictures"),
                Ok(paths) => match &jobs[0].1 {
                    ExportKind::Layers { dir, .. } => {
                        format!("Saved {} ink layers in {}", paths.len(), dir.display())
                    }
                    ExportKind::Image(path) | ExportKind::Vector { path, .. } => {
                        format!("Saved {}", path.display())
                    }
                },
            };
            send(Event::ExportDone(text));
        });
    }
}

fn open_book(
    book: super::projects::Book,
    Picture {
        source,
        proxy,
        view,
    }: Picture,
) -> Event {
    const SIDE: u32 = 84;
    let (w, h) = view.dimensions();
    let side = w.min(h);
    let square =
        image::imageops::crop_imm(&view, (w - side) / 2, (h - side) / 2, side, side).to_image();
    let small = image::imageops::resize(&square, SIDE, SIDE, image::imageops::FilterType::Triangle);
    let n = SIDE as usize;
    Event::Opened(OpenedDocument {
        name: book.source.name.clone(),
        book: Box::new(book),
        view: ColorImage::from_rgba_unmultiplied([w as usize, h as usize], view.as_raw()),
        icon: ColorImage::from_rgba_unmultiplied([n, n], small.as_raw()),
        thumb: Arc::new(Source::new(n, n, n, n, small.as_raw())),
        source,
        proxy,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phosphor_starts_clean_at_trim_and_persists_inside_the_range() {
        use engine::effects::{Effect, EffectKind};
        let timeline = motion::Timeline {
            start_frame: 12,
            ..Default::default()
        };
        let mut playback = Playback::default();
        let mut show = |document, frame, level| {
            let source = Arc::new(Source::new(
                8,
                8,
                8,
                8,
                &[level, level, level, 255].repeat(64),
            ));
            let job = PreviewJob {
                source: source.clone(),
                proxy: source.clone(),
                quality: Quality::Full,
                steady: Some(PlaybackFrame {
                    document,
                    frame,
                    start: timeline.start_frame,
                    smoothing: 0.,
                }),
                adjusted: false,
                video: None,
                id: frame as u64,
                image_drag: None,
                params: Params {
                    effects: vec![Effect {
                        angle: 50.,
                        ..Effect::new(EffectKind::Phosphor)
                    }],
                    ..Default::default()
                },
            };
            let (amount, memory) = playback.follow(&job).unwrap();
            RenderRequest::preview(&source, &job.params, job.quality, 512)
                .temporal(amount, memory)
                .render()
                .unwrap()
                .px[9]
                & 255
        };
        let first = timeline.start_frame;
        assert_eq!(show(1, first, 0), 0);
        assert_eq!(show(1, first - 1, 255), 255);
        assert_eq!(show(1, first, 0), 0);
        assert_eq!(show(1, first + 1, 255), 255);
        assert_eq!(show(1, first + 2, 0), 128);
        assert_eq!(show(2, first + 3, 0), 0);
    }

    #[test]
    fn worker_exports_the_batch_and_returns_the_requested_sequence_inks() {
        let (worker, events) = Worker::new(Context::default());
        let receive = || events.recv_timeout(Duration::from_secs(10)).unwrap();
        let src = Arc::new(Source::new(2, 1, 2, 1, &[0, 0, 0, 255, 255, 255, 255, 255]));
        let token = Arc::new(());
        let p = Params {
            mode: Mode::Indexed,
            colours: 2,
            output: halfgrain::params::Output::Source,
            ..Default::default()
        };
        worker.sequence_palette(
            Arc::downgrade(&token),
            motion::Timeline::default(),
            src.clone(),
            p.clone(),
        );
        let Event::SequencePalette(id, Ok(inks)) = receive() else {
            panic!("missing sequence palette")
        };
        assert!(id.ptr_eq(&Arc::downgrade(&token)));
        assert_eq!(inks.len(), 2);
        let dir = std::env::temp_dir().join(format!("hg-worker-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let jobs = || {
            (0..2)
                .map(|i| {
                    (
                        src.clone(),
                        ExportKind::Image(dir.join(format!("{i}.png"))),
                        p.clone(),
                    )
                })
                .collect()
        };
        worker.export(jobs());
        let done = || loop {
            if let Event::ExportDone(status) = receive() {
                break status;
            }
        };
        assert_eq!(done(), "Saved 2 pictures");
        for i in 0..2 {
            assert_eq!(
                image::image_dimensions(dir.join(format!("{i}.png"))).unwrap(),
                (2, 1)
            );
        }
        worker.palette_from(dir.join("0.png"), 2, 47);
        let Event::Palette(47, colours) = receive() else {
            panic!("missing palette")
        };
        assert_eq!(colours.len(), 2);
        worker.palette_from(dir.join("missing.png"), 2, 48);
        assert!(matches!(receive(),Event::Message(m) if m.contains("Could not read")));
        worker.export(jobs());
        assert!(done().starts_with("Export failed"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod animation_bench;
