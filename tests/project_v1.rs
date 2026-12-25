use halfgrain::{
    engine::RenderRequest,
    files,
    params::{Algorithm, Output},
    project::{Project, Revision},
};
use std::{fs, path::Path};

const EMBEDDED: &str = "tests/fixtures/v1-embedded.halfgrain";
const LINKED: &str = "tests/fixtures/v1-linked.halfgrain";

fn sandbox(name: &str, test: impl FnOnce(&Path)) {
    let dir = std::env::temp_dir().join(format!("halfgrain-{name}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    test(&dir);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn version_one_preserves_treatments_and_pixels() {
    sandbox("compat", |dir| {
        let original = Project::open(Path::new(EMBEDDED), None).unwrap();
        let media = dir.join("moved.png");
        fs::write(&media, &original.source.bytes).unwrap();
        let linked = Project::open(Path::new(LINKED), Some(&media)).unwrap();
        assert_eq!(linked.source.path, Some(media.canonicalize().unwrap()));
        assert_eq!(linked.session, original.session);
        assert_eq!(linked.source.bytes, original.source.bytes);
        let s = &original.session;
        assert_eq!(original.source.name, "Étude.png");
        assert_eq!(s.snapshots[0].name, "Genève");
        assert_eq!(s.params.effects[0].id, 7);
        assert_eq!(s.params.palette.as_ref().unwrap().len(), 3);
        let mut restored = s.params.clone();
        s.patterns[&Algorithm::ThresholdMap].restore(&mut restored);
        assert_eq!(restored.screen, s.snapshots[0].params.screen);
        assert!(restored.screen.is_some());
        let picture = files::open_bytes(&original.source.bytes).unwrap();
        for (params, expected) in [
            (&s.params, 168795658),
            (&s.snapshots[0].params, 3614963445),
            (&s.timeline.sample(&s.params, 5), 1814870240),
        ] {
            let frame = RenderRequest::production(&picture.source, params, Output::Source)
                .render()
                .unwrap();
            let mut hash = crc32fast::Hasher::new();
            for pixel in frame.px {
                hash.update(&pixel.to_le_bytes());
            }
            assert_eq!(hash.finalize(), expected);
        }
        for (project, link, name) in [(&original, false, "embedded"), (&linked, true, "linked")] {
            let path = dir.join(format!("{name}.halfgrain"));
            project.save(&path, link, false).unwrap();
            let reopened = Project::open(&path, None).unwrap();
            assert_eq!(reopened.session, *s);
            assert_eq!(reopened.source.bytes, original.source.bytes);
            assert_eq!(reopened.source.path, project.source.path);
        }
    });
}

#[test]
fn invalid_settings_and_stale_saves_leave_the_original_intact() {
    sandbox("conflict", |dir| {
        let mut project = Project::open(Path::new(EMBEDDED), None).unwrap();
        let path = dir.join("work.halfgrain");
        project.session.params.angle = 13.123456789012345;
        let first = project.save_checked(&path, false, None).unwrap();
        assert_eq!(Revision::read(&path).unwrap(), Some(first));
        assert_eq!(Project::open(&path, None).unwrap().session, project.session);
        let before = fs::read(&path).unwrap();
        project.session.params.angle = f64::NAN;
        assert!(project.save_checked(&path, false, Some(first)).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        project.session.params.angle = 42.;
        project.save_checked(&path, false, Some(first)).unwrap();
        let current = fs::read(&path).unwrap();
        assert!(project.save_checked(&path, false, Some(first)).is_err());
        assert_eq!(fs::read(&path).unwrap(), current);
        fs::remove_file(&path).unwrap();
        assert!(project.save_checked(&path, false, Some(first)).is_err());
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
    });
}

#[test]
fn damaged_archives_are_rejected_before_looking_up_linked_media() {
    sandbox("damaged", |dir| {
        let path = dir.join("damaged.halfgrain");
        for file in [EMBEDDED, LINKED] {
            let mut data = fs::read(file).unwrap();
            data.pop();
            fs::write(&path, &data).unwrap();
            let error = Project::open(&path, None).err().unwrap();
            assert!(error.to_string().contains("directory"), "{error}");
        }
        let mut data = fs::read(EMBEDDED).unwrap();
        let start = data
            .windows(8)
            .position(|w| w == b"\x89PNG\r\n\x1a\n")
            .unwrap();
        data[start] ^= 1;
        fs::write(&path, data).unwrap();
        assert!(
            Project::open(&path, None)
                .err()
                .unwrap()
                .to_string()
                .contains("source/original")
        );
    });
}

#[cfg(unix)]
#[test]
fn saving_does_not_replace_a_symbolic_link() {
    sandbox("symlink", |dir| {
        let path = dir.join("alias.halfgrain");
        let target = dir.join("real.halfgrain");
        fs::copy(EMBEDDED, &target).unwrap();
        std::os::unix::fs::symlink(&target, &path).unwrap();
        let project = Project::open(&path, None).unwrap();
        assert!(project.save(&path, false, true).is_err());
        assert!(path.is_symlink());
        assert_eq!(fs::read(&target).unwrap(), fs::read(EMBEDDED).unwrap());
    });
}

#[test]
fn relink_marks_only_a_changed_source_path_and_rejects_changed_pixels() {
    sandbox("relink", |dir| {
        let source = Project::open(Path::new(EMBEDDED), None).unwrap().source;
        let media = dir.join("original.png");
        fs::write(&media, &source.bytes).unwrap();
        let opened = Project::open_document(Path::new(LINKED), Some(&media)).unwrap();
        assert!(opened.relinked);

        let path = dir.join("saved.halfgrain");
        opened.project.save(&path, true, false).unwrap();
        assert!(!Project::open_document(&path, None).unwrap().relinked);
        assert!(
            !Project::open_document(&path, Some(&media))
                .unwrap()
                .relinked
        );
        let moved = dir.join("moved.png");
        fs::rename(&media, &moved).unwrap();
        let reopened = Project::open_document(&path, Some(&moved)).unwrap();
        assert!(reopened.relinked);
        assert_eq!(reopened.project.source.bytes, source.bytes);

        let mut changed = source.bytes.to_vec();
        changed[0] ^= 1;
        fs::write(&moved, changed).unwrap();
        assert!(Project::open_document(&path, Some(&moved)).is_err());
        let copy = dir.join("copy.halfgrain");
        assert!(reopened.project.save(&copy, true, false).is_err());
        assert!(!copy.exists());
    });
}

#[test]
fn seamless_loop_preserves_inactive_settings_on_reopen() {
    sandbox("loop", |dir| {
        let mut project = Project::open(Path::new(EMBEDDED), None).unwrap();
        let t = &mut project.session.timeline;
        t.frames = 240;
        t.start_frame = 12;
        t.fps = 30;
        t.animate_seed = true;
        t.smoothing = 37.;
        t.seamless = true;
        t.palette.recolour = true;
        t.mp4_quality = halfgrain::motion::Mp4Quality::Lossless;
        let path = dir.join("loop.halfgrain");
        project.save(&path, false, false).unwrap();
        let reopened = Project::open(&path, None).unwrap();
        assert!(reopened.session.timeline.looping());
        assert_eq!(reopened.session.timeline, project.session.timeline);
    });
}
