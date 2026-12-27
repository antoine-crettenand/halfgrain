use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

pub(super) struct Library<T> {
    entries: BTreeMap<String, T>,
    unread: BTreeMap<String, Value>,
    damaged: Option<String>,
}

impl<T> Default for Library<T> {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
            unread: BTreeMap::new(),
            damaged: None,
        }
    }
}

impl<T> Deref for Library<T> {
    type Target = BTreeMap<String, T>;
    fn deref(&self) -> &Self::Target {
        &self.entries
    }
}
impl<T> DerefMut for Library<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.entries
    }
}

impl<T> Library<T> {
    pub(super) fn damaged(&self) -> bool {
        self.damaged.is_some()
    }

    pub(super) fn name_taken(&self, name: &str) -> bool {
        self.entries.contains_key(name) || self.unread.contains_key(name)
    }
}

impl<T: Serialize + DeserializeOwned> Library<T> {
    pub(super) fn read(text: &str) -> Self {
        let Ok(all) = serde_json::from_str::<BTreeMap<String, Value>>(text) else {
            return Self {
                damaged: Some(text.to_owned()),
                ..Self::default()
            };
        };
        let mut library = Self::default();
        for (name, value) in all {
            match T::deserialize(&value) {
                Ok(entry) => drop(library.entries.insert(name, entry)),
                Err(_) => drop(library.unread.insert(name, value)),
            }
        }
        library
    }

    pub(super) fn write(&self) -> serde_json::Result<String> {
        let mut all = self.unread.clone();
        for (name, entry) in &self.entries {
            all.insert(name.clone(), serde_json::to_value(entry)?);
        }
        serde_json::to_string(&all)
    }

    pub(super) fn save(&mut self, storage: &mut dyn eframe::Storage, key: &str) {
        if preserve(storage, key, &mut self.damaged)
            && let Ok(text) = self.write()
        {
            storage.set_string(key, text);
        }
    }
}

// Storage has no error return. Verify the backup before replacing its source.
pub(super) fn preserve(
    storage: &mut dyn eframe::Storage,
    key: &str,
    damaged: &mut Option<String>,
) -> bool {
    let Some(raw) = damaged.as_deref() else {
        return true;
    };
    let mut backup = format!("{key}_unreadable");
    for n in 2.. {
        match storage.get_string(&backup) {
            Some(previous) if previous == raw => break,
            Some(_) => backup = format!("{key}_unreadable_{n}"),
            None => {
                storage.set_string(&backup, raw.to_owned());
                if storage.get_string(&backup).as_deref() != Some(raw) {
                    return false;
                }
                break;
            }
        }
    }
    *damaged = None;
    true
}

pub(super) fn unique_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_owned();
    }
    let mut i = 2;
    loop {
        let name = format!("{base} {i}");
        if !taken(&name) {
            return name;
        }
        i += 1;
    }
}
