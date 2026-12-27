// Older projects wrote "tracks" even when empty and stored all macros in percent.
// Keep that distinction at the file boundary, including recovery and preferences.
use super::{
    Clip, Ease, Format, Macro, MovieIdentity, Mp4Quality, PaletteTrack, Property, Repeat, Timeline,
    TimingMap, TransitionTrack,
};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Parameter {
    property: Property,
    #[serde(default)]
    ease: Ease,
    #[serde(default)]
    repeat: Repeat,
    #[serde(default)]
    keys: BTreeMap<usize, f64>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct StoredTimeline {
    clip: Option<Clip>,
    movie_identity: Option<MovieIdentity>,
    #[serde(default = "default_frames")]
    frames: usize,
    start_frame: usize,
    #[serde(default = "default_fps")]
    fps: usize,
    animate_seed: bool,
    seamless: bool,
    smoothing: f64,
    format: Format,
    mp4_quality: Mp4Quality,
    tracks: Option<Vec<Parameter>>,
    macros: Vec<Macro>,
    timing: TimingMap,
    palette: PaletteTrack,
    transitions: TransitionTrack,
}

fn default_frames() -> usize {
    Timeline::default().frames
}

fn default_fps() -> usize {
    Timeline::default().fps
}

impl TryFrom<StoredTimeline> for Timeline {
    type Error = &'static str;

    fn try_from(mut data: StoredTimeline) -> Result<Self, Self::Error> {
        if let Some(parameters) = data.tracks {
            for control in &mut data.macros {
                if control.single_property().is_some() {
                    if !(0.0..=100.).contains(&control.value)
                        || control.keys.values().any(|v| !(0.0..=100.).contains(v))
                    {
                        return Err("Invalid macro percentage");
                    }
                    control.use_native_values();
                }
            }
            for p in parameters {
                let mut control = Macro::parameter(p.property);
                control.name = format!("Macro {}", data.macros.len() + 1);
                control.ease = p.ease;
                control.repeat = p.repeat;
                control.keys = p.keys;
                data.macros.push(control);
            }
        }
        Ok(Self {
            clip: data.clip,
            movie_identity: data.movie_identity,
            frames: data.frames,
            start_frame: data.start_frame,
            fps: data.fps,
            animate_seed: data.animate_seed,
            seamless: data.seamless,
            smoothing: data.smoothing,
            format: data.format,
            mp4_quality: data.mp4_quality,
            macros: data.macros,
            timing: data.timing,
            palette: data.palette,
            transitions: data.transitions,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{params::Params, project::Project};
    use std::path::Path;

    #[test]
    fn old_angle_keys_reopen_as_one_native_macro_and_save_only_once() {
        let project =
            Project::open(Path::new("tests/fixtures/v3-embedded.halfgrain"), None).unwrap();
        let t = &project.session.timeline;
        assert_eq!(t.macros.len(), 1);
        assert_eq!(t.macros[0].single_property(), Some(Property::Angle));
        assert_eq!(t.macros[0].keys, [(0, 0.), (11, 90.)].into());
        assert_eq!(t.macros[0].ease, Ease::InOut);
        let data = serde_json::to_value(t).unwrap();
        assert!(data.get("tracks").is_none());
        assert_eq!(data["macros"][0]["keys"]["11"], 90.);
        assert_eq!(*t, serde_json::from_value(data).unwrap());
        assert_eq!(
            serde_json::from_str::<Timeline>("{}").unwrap(),
            Timeline::default()
        );
        assert!(serde_json::from_str::<Timeline>(r#"{"trackz":[]}"#).is_err());
    }

    #[test]
    fn old_percentage_macros_and_parameter_keys_can_coexist() {
        let t: Timeline = serde_json::from_str(
            r#"{
            "tracks":[{"property":"hue","keys":{"2":-125.5,"12":146},"repeat":"PingPong"}],
            "macros":[{"name":"Shrink","value":25,"field":50,
                "targets":[{"property":"size","from":13,"to":3}],
                "keys":{"2":0,"12":100},"ease":"Linear","repeat":"Once"}]
        }"#,
        )
        .unwrap();
        t.validate().unwrap();
        let p = Params::default();
        assert_eq!(t.macros[0].value, 10.5);
        assert_eq!(t.macro_value(0, 7), 8.);
        assert_eq!(t.sample_with_field(&p, 7, 1.).size, 3.);
        assert_eq!(t.macro_value(1, 22), -125.5);
        assert_eq!(
            t,
            serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap()
        );
    }
}
