use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

pub(super) struct Library<T> {
    entries: BTreeMap<String, T>,
    unread: BTreeMap<String, Value>,
}

impl<T> Default for Library<T> {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
            unread: BTreeMap::new(),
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

impl<T: Serialize + DeserializeOwned> Library<T> {
    pub(super) fn read(text: &str) -> Self {
        let all: BTreeMap<String, Value> = serde_json::from_str(text).unwrap_or_default();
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
}
