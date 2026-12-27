use halfgrain::engine::temporal::{MotionKind, Temporal};
use halfgrain::engine::{Quality, RenderContext, RenderRequest, Source};
use halfgrain::motion::Timeline;
use halfgrain::params::{Algorithm, Mode, Output, Params};
use std::sync::Arc;

#[test]
fn current_combines_opposing_prints_and_preserves_the_loop_in_preview_and_export() {
    let (w, h) = (128, 64);
    let src = Arc::new(Source::new(w, h, w, h, &[128, 128, 128, 255].repeat(w * h)));
    let base = Params {
        mode: Mode::Tonal,
        algorithm: Algorithm::Stochastic,
        output: Output::Source,
        temporal: Temporal {
            kind: MotionKind::Current,
            angle: 0.,
            amount: 80.,
            speed: 0.5,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut timeline = Timeline {
        seamless: true,
        frames: 48,
        fps: 24,
        ..Default::default()
    };
    timeline.timing.gradient([0.499, 0.], [0.501, 0.], 2.);
    timeline.timing.phase = 0.;
    let render = |p: &Params| {
        RenderRequest::production(&src, p, p.output)
            .render()
            .unwrap()
            .px
    };
    let first = render(&timeline.sample(&base, 0));
    assert!(first == render(&base));
    assert!(first == render(&timeline.sample(&base, timeline.frames)));

    let mut preview = RenderContext::default();
    // The painted side leads by a quarter-cycle minus three frames.
    timeline.timing.phase = 90.;
    timeline.timing.delay = 3;
    let mut plain = timeline.clone();
    plain.timing.enabled = false;
    let mut reversed = base.clone();
    reversed.temporal.speed *= -1.;
    for frame in [47, 0, 21, 47] {
        let p = timeline.sample(&base, frame);
        let actual = render(&p);
        let shown = preview
            .render(RenderRequest::preview(&src, &p, Quality::Full, 1024))
            .unwrap();
        assert!(actual == shown.px);
        let left = render(&plain.sample(&base, frame));
        let right = render(&plain.sample(&reversed, frame + 9));
        assert!(left != right);
        for (i, &colour) in actual.iter().enumerate() {
            assert_eq!(colour, if i % w < w / 2 { left[i] } else { right[i] });
        }
    }
}
