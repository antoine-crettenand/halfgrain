use super::{Algorithm, Params, PatternParameter, PatternSettings, ScreenMap, Session, Variation};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// A project and each recovery session own their screen samples. Look parameters
// remain independent even when an edited variation and its keys share a map.
#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct StoredSession {
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pattern_locks: HashMap<PatternParameter, f64>,
    pattern_choices: HashMap<Algorithm, Algorithm>,
    patterns: HashMap<Algorithm, PatternSettings>,
    timeline: crate::motion::Timeline,
    params: Params,
    variations: Vec<Variation>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    screens: Vec<ScreenMap>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    screen_ids: Vec<Option<usize>>,
}

impl Session {
    // The slot order is part of the format. Never rely on HashMap iteration order.
    fn screen_slots(&mut self) -> impl Iterator<Item = &mut Option<ScreenMap>> {
        let mut patterns: Vec<_> = self.patterns.iter_mut().collect();
        patterns.sort_unstable_by_key(|(key, _)| key.id());
        let looks = Self::looks(&mut self.params, &mut self.variations, &mut self.timeline);
        patterns
            .into_iter()
            .map(|(_, p)| &mut p.screen)
            .chain(looks.flat_map(|p| p.screen_slots()))
    }
}

impl Serialize for Session {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut session = self.clone();
        let mut index = HashMap::new();
        let mut screen_ids = Vec::new();
        for slot in session.screen_slots() {
            screen_ids.push(slot.take().map(|map| {
                let next = index.len();
                *index.entry(map).or_insert(next)
            }));
        }
        let mut maps: Vec<_> = index.into_iter().collect();
        maps.sort_unstable_by_key(|(_, id)| *id);
        if maps.is_empty() {
            screen_ids.clear();
        }
        let Session {
            pattern_locks,
            pattern_choices,
            patterns,
            timeline,
            params,
            variations,
        } = session;
        let stored = StoredSession {
            pattern_locks,
            pattern_choices,
            patterns,
            timeline,
            params,
            variations,
            screens: maps.into_iter().map(|(map, _)| map).collect(),
            screen_ids,
        };
        stored.check_screens().map_err(serde::ser::Error::custom)?;
        stored.serialize(serializer)
    }
}

impl StoredSession {
    // Limit expansion before cloning any samples. Apply the same check to autosave
    // so an oversized edit cannot replace a readable recovery draft.
    fn check_screens(&self) -> Result<(), &'static str> {
        if self.screens.iter().any(|map| !map.valid()) {
            return Err("Invalid custom screen");
        }
        let mut remaining = 64usize << 20;
        for &id in self.screen_ids.iter().flatten() {
            let map = self.screens.get(id).ok_or("Unknown custom screen")?;
            remaining = remaining
                .checked_sub(map.samples.len())
                .ok_or("Expanded screens exceed 64 MB")?;
        }
        Ok(())
    }
}

impl TryFrom<StoredSession> for Session {
    type Error = &'static str;

    fn try_from(data: StoredSession) -> Result<Self, Self::Error> {
        data.check_screens()?;
        let mut session = Session {
            pattern_locks: data.pattern_locks,
            pattern_choices: data.pattern_choices,
            patterns: data.patterns,
            timeline: data.timeline,
            params: data.params,
            variations: data.variations,
        };
        if data.screen_ids.is_empty() && data.screens.is_empty() {
            return Ok(session);
        }
        let mut ids = data.screen_ids.into_iter();
        for slot in session.screen_slots() {
            if slot.is_some() {
                return Err("Ambiguous custom screen");
            }
            if let Some(id) = ids.next().ok_or("Missing custom screen reference")? {
                *slot = Some(data.screens[id].clone());
            }
        }
        if ids.next().is_some() {
            return Err("Unexpected custom screen reference");
        }
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::Mode;

    fn screen(sample: u8) -> ScreenMap {
        ScreenMap {
            width: 1,
            height: 1,
            samples: vec![sample],
        }
    }

    #[test]
    fn stored_looks_keep_distinct_screens_even_in_inactive_passes() {
        let mut session = Session::default();
        let p = &mut session.params;
        p.mode = Mode::Overprint;
        p.algorithm = Algorithm::ThresholdMap;
        p.screen = Some(screen(1));
        let mut other = p.clone();
        other.screen = Some(screen(2));
        p.set_pattern_for(1, false, &other);
        other.screen = Some(screen(3));
        p.set_pattern_for(0, true, &other);
        session
            .patterns
            .insert(Algorithm::ThresholdMap, PatternSettings::capture(p));
        session
            .patterns
            .insert(Algorithm::Circle, PatternSettings::capture(&other));
        session.variations.push(Variation {
            name: "First".into(),
            params: p.clone(),
        });
        session
            .timeline
            .transitions
            .keys
            .insert(17, session.variations[0].clone());

        let data = serde_json::to_value(&session).unwrap();
        assert_eq!(data["screens"].as_array().unwrap().len(), 3);
        assert_eq!(serde_json::from_value::<Session>(data).unwrap(), session);
        let text = serde_json::to_string(&session).unwrap();
        assert_eq!(serde_json::from_str::<Session>(&text).unwrap(), session);
    }

    #[test]
    fn malformed_screen_tables_are_rejected_before_expansion() {
        let mut valid = serde_json::json!({"screens": [screen(1)], "screen_ids": [0]});
        assert!(serde_json::from_value::<Session>(valid.clone()).is_ok());
        for ids in [vec![], vec![1], vec![0, 0]] {
            let mut bad = valid.clone();
            bad["screen_ids"] = serde_json::json!(ids);
            assert!(serde_json::from_value::<Session>(bad).is_err());
        }
        valid["screens"][0]["height"] = serde_json::json!(257);
        assert!(serde_json::from_value::<Session>(valid).is_err());
        let oversized = StoredSession {
            screens: vec![ScreenMap {
                width: 256,
                height: 256,
                samples: vec![0; 65536],
            }],
            screen_ids: vec![Some(0); 1025],
            ..Default::default()
        };
        assert_eq!(
            Session::try_from(oversized).unwrap_err(),
            "Expanded screens exceed 64 MB"
        );
    }
}
