use crate::{
    files::{self, Result},
    params::{Algorithm, Params, ScreenMap, Shape},
};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub name: String,
    pub created: u64,
    pub params: Params,
}

/// Only pattern controls travel with a remembered look. Source, inks, effects
/// and output stay on the active document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternSettings {
    pub variant: Algorithm,
    size: f64,
    pixel: f64,
    #[serde(default)]
    cell_sampling: bool,
    angle: f64,
    depth: f64,
    bleed: f64,
    serpentine: bool,
    round_dots: bool,
    shape: Shape,
    glyph_chars: String,
    glyph_text: String,
    screen: Option<ScreenMap>,
}

impl PatternSettings {
    pub fn capture(p: &Params) -> Self {
        Self {
            variant: p.algorithm,
            size: p.size,
            pixel: p.pixel,
            cell_sampling: p.cell_sampling,
            angle: p.angle,
            depth: p.depth,
            bleed: p.bleed,
            serpentine: p.serpentine,
            round_dots: p.round_dots,
            shape: p.shape.clone(),
            glyph_chars: p.glyph_chars.clone(),
            glyph_text: p.glyph_text.clone(),
            screen: p.screen.clone(),
        }
    }
    pub fn restore(&self, p: &mut Params) {
        p.size = self.size;
        p.pixel = self.pixel;
        p.cell_sampling = self.cell_sampling;
        p.angle = self.angle;
        p.depth = self.depth;
        p.bleed = self.bleed;
        p.serpentine = self.serpentine;
        p.round_dots = self.round_dots;
        p.shape.clone_from(&self.shape);
        p.glyph_chars.clone_from(&self.glyph_chars);
        p.glyph_text.clone_from(&self.glyph_text);
        p.screen.clone_from(&self.screen);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Session {
    pub pattern_choices: std::collections::HashMap<Algorithm, Algorithm>,
    pub patterns: std::collections::HashMap<Algorithm, PatternSettings>,
    pub timeline: crate::motion::Timeline,
    pub params: Params,
    pub snapshots: Vec<Snapshot>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    name: String,
    link: Option<PathBuf>,
    source_crc: u32,
    session: Session,
}

#[derive(Clone)]
pub struct SourceFile {
    pub name: String,
    pub path: Option<PathBuf>,
    pub bytes: Arc<[u8]>,
}

pub struct Project {
    pub source: SourceFile,
    pub session: Session,
}
const VERSION: u32 = 1;

impl Manifest {
    fn decode(data: &[u8]) -> Result<Self> {
        #[derive(Deserialize)]
        struct Version {
            version: u32,
        }

        let Version { version } = serde_json::from_slice(data)?;
        if version != VERSION {
            return Err(format!("Unsupported Halfgrain project version {version}. This build reads version {VERSION}.").into());
        }
        let manifest: Self = serde_json::from_slice(data)
            .map_err(|e| format!("Invalid Halfgrain project settings: {e}"))?;
        validate_name(&manifest.name)?;
        manifest.session.timeline.validate()?;
        Ok(manifest)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Revision {
    modified: std::time::SystemTime,
    size: u64,
    #[cfg(unix)]
    identity: (u64, u64),
}

impl Revision {
    fn from_metadata(meta: std::fs::Metadata) -> Result<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            modified: meta.modified()?,
            size: meta.len(),
            #[cfg(unix)]
            identity: (meta.dev(), meta.ino()),
        })
    }

    pub fn read(path: &Path) -> Result<Option<Self>> {
        match std::fs::symlink_metadata(path) {
            Ok(meta) => Ok(Some(Self::from_metadata(meta)?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn check(path: &Path, expected: Option<Self>) -> Result<()> {
        if Self::read(path)? != expected {
            return Err("Project changed on disk. Use Save As to keep both versions.".into());
        }
        Ok(())
    }
}

const MAX_MANIFEST: usize = 16 << 20;
const MAX_SOURCE: usize = 3_500_000_000;
fn header(name: &str, size: u32, check: u32) -> Vec<u8> {
    let mut h = b"PK\x03\x04\x14\0\0\0\0\0\0\0\x21\0".to_vec();
    for word in [check, size, size, name.len() as u32] {
        h.extend(word.to_le_bytes());
    }
    h.extend(name.as_bytes());
    h
}
fn directory(headers: &[Vec<u8>]) -> Vec<u8> {
    let mut central = vec![];
    let mut offset = 0u32;
    for h in headers {
        central.extend(b"PK\x01\x02\x14\0");
        central.extend(&h[4..30]);
        central.extend([0; 10]);
        central.extend(offset.to_le_bytes());
        central.extend(&h[30..]);
        offset += h.len() as u32 + u32::from_le_bytes(h[18..22].try_into().unwrap());
    }
    let count = headers.len() as u16;
    let size = central.len() as u32;
    central.extend(b"PK\x05\x06\0\0\0\0");
    central.extend(count.to_le_bytes().repeat(2));
    central.extend(size.to_le_bytes());
    central.extend(offset.to_le_bytes());
    central.extend([0, 0]);
    central
}
fn entry(
    reader: &mut impl Read,
    name: &str,
    max: usize,
    headers: &mut Vec<Vec<u8>>,
) -> Result<Vec<u8>> {
    let mut h = vec![0; 30 + name.len()];
    reader.read_exact(&mut h)?;
    let word = |n: usize| u32::from_le_bytes(h[n..n + 4].try_into().unwrap());
    let size = word(18);
    if size as usize > max || h != header(name, size, word(14)) {
        return Err("Invalid or unsupported Halfgrain archive".into());
    }
    let mut data = Vec::new();
    reader.take(size.into()).read_to_end(&mut data)?;
    if data.len() != size as usize || crc32fast::hash(&data) != word(14) {
        return Err(format!("Damaged project entry {name}").into());
    }
    headers.push(h);
    Ok(data)
}
fn validate_name(name: &str) -> Result<()> {
    if name.is_empty() || name.contains(['/', '\\', '\0']) || matches!(name, "." | "..") {
        return Err("Invalid project source name".into());
    }
    Ok(())
}

fn matches_source(path: &Path, bytes: &[u8]) -> Result<bool> {
    let mut file = std::fs::File::open(path)?;
    if file.metadata()?.len() != bytes.len() as u64 {
        return Ok(false);
    }
    let mut buffer = [0; 65536];
    for chunk in bytes.chunks(buffer.len()) {
        file.read_exact(&mut buffer[..chunk.len()])?;
        if &buffer[..chunk.len()] != chunk {
            return Ok(false);
        }
    }
    Ok(file.read(&mut buffer[..1])? == 0)
}

impl SourceFile {
    fn check_destination(&self, path: &Path, overwrite: bool) -> Result<()> {
        if let Some(input) = &self.path
            && files::destination_key(input)? == files::destination_key(path)?
        {
            return Err(format!("Cannot replace the project source: {}", path.display()).into());
        }
        if path.is_symlink() {
            return Err("Cannot replace a symbolic link. Use Save As.".into());
        }
        if path.try_exists()? && (!overwrite || !path.is_file()) {
            return Err(format!("Destination already exists: {}", path.display()).into());
        }
        Ok(())
    }
}
impl Project {
    pub fn save(&self, path: &Path, linked: bool, overwrite: bool) -> Result<()> {
        let expected = if overwrite {
            Revision::read(path)?
        } else {
            None
        };
        self.save_checked(path, linked, expected).map(|_| ())
    }

    pub fn save_checked(
        &self,
        path: &Path,
        linked: bool,
        expected: Option<Revision>,
    ) -> Result<Revision> {
        Revision::check(path, expected)?;
        let overwrite = expected.is_some();
        self.session.timeline.validate()?;
        let src = &self.source;
        validate_name(&src.name)?;
        let link = if linked {
            Some(
                src.path
                    .as_ref()
                    .ok_or("No external source to link")?
                    .canonicalize()?,
            )
        } else {
            None
        };
        src.check_destination(path, overwrite)?;
        if src.bytes.len() > MAX_SOURCE {
            return Err("Project source exceeds 3.5 GB".into());
        }
        let crc = crc32fast::hash(&src.bytes);
        if let Some(file) = &link
            && !matches_source(file, &src.bytes)?
        {
            return Err("Source changed. Save an embedded copy instead.".into());
        }
        let manifest = serde_json::to_vec_pretty(&Manifest {
            version: VERSION,
            name: src.name.clone(),
            link,
            source_crc: crc,
            session: self.session.clone(),
        })?;
        if manifest.len() > MAX_MANIFEST {
            return Err("Project settings exceed 16 MB".into());
        }
        if Manifest::decode(&manifest)?.session != self.session {
            return Err("Project settings cannot be saved without losing changes".into());
        }
        let pending = files::stage(path, |w| {
            let mut headers = vec![header(
                "manifest.json",
                manifest.len() as u32,
                crc32fast::hash(&manifest),
            )];
            w.write_all(&headers[0])?;
            w.write_all(&manifest)?;
            if !linked {
                let h = header("source/original", src.bytes.len() as u32, crc);
                w.write_all(&h)?;
                w.write_all(&src.bytes)?;
                headers.push(h);
            }
            w.write_all(&directory(&headers))?;
            Ok(())
        })?;
        let revision = Revision::from_metadata(pending.metadata()?)?;
        if overwrite {
            Revision::check(path, expected)?;
            src.check_destination(path, overwrite)?;
            pending.replace()?;
        } else {
            files::publish(vec![pending])?;
        }
        Ok(revision)
    }
    pub fn open(path: &Path, relink: Option<&Path>) -> Result<Self> {
        Self::open_with_revision(path, relink).map(|(project, _)| project)
    }

    pub fn open_with_revision(path: &Path, relink: Option<&Path>) -> Result<(Self, Revision)> {
        let file = std::fs::File::open(path)?;
        let revision = Revision::from_metadata(file.metadata()?)?;
        let mut f = std::io::BufReader::new(file);
        let mut headers = vec![];
        let mut m = Manifest::decode(&entry(&mut f, "manifest.json", MAX_MANIFEST, &mut headers)?)?;
        let embedded = if m.link.is_none() {
            Some(entry(&mut f, "source/original", MAX_SOURCE, &mut headers)?)
        } else {
            None
        };
        let expected = directory(&headers);
        let mut footer = vec![];
        f.by_ref()
            .take(expected.len() as u64 + 1)
            .read_to_end(&mut footer)?;
        if footer != expected {
            return Err("Incomplete project directory".into());
        }
        if revision != Revision::from_metadata(f.get_ref().metadata()?)? {
            return Err("Project changed while opening. Reopen the project.".into());
        }
        let bytes = if let Some(link) = &mut m.link {
            if let Some(replacement) = relink {
                *link = replacement.canonicalize()?;
            }
            if !link.is_absolute() || !link.is_file() {
                return Err("Linked source missing. Use Relink project…".into());
            }
            if link.metadata()?.len() > MAX_SOURCE as u64 {
                return Err("Linked source exceeds 3.5 GB".into());
            }
            let mut bytes = Vec::new();
            std::fs::File::open(link)?
                .take(MAX_SOURCE as u64 + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() > MAX_SOURCE {
                return Err("Linked source exceeds 3.5 GB".into());
            }
            bytes
        } else {
            embedded.ok_or("Missing embedded source")?
        };
        if crc32fast::hash(&bytes) != m.source_crc {
            return Err("Source differs from the saved original. Use Relink project…".into());
        }
        m.session.params = m.session.params.sanitised();
        for snap in &mut m.session.snapshots {
            snap.params = std::mem::take(&mut snap.params).sanitised();
        }
        Ok((
            Self {
                source: SourceFile {
                    name: m.name,
                    path: m.link,
                    bytes: bytes.into(),
                },
                session: m.session,
            },
            revision,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn future_versions_are_identified_before_parsing_their_settings() {
        let error =
            Manifest::decode(br#"{"version":2,"new_field":true,"session":"different format"}"#)
                .err()
                .unwrap();
        assert!(
            error
                .to_string()
                .contains("Unsupported Halfgrain project version 2")
        );
    }
}
