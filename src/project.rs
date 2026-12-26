use crate::{
    files::{self, Result},
    params::{Algorithm, Group, Params, ScreenMap, Shape},
};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variation {
    pub name: String,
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
    pub(crate) screen: Option<ScreenMap>,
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
        // No `..` here, so a new pattern control has to be restored as well as captured.
        let Self {
            variant: _,
            size,
            pixel,
            cell_sampling,
            angle,
            depth,
            bleed,
            serpentine,
            round_dots,
            shape,
            glyph_chars,
            glyph_text,
            screen,
        } = self;
        p.size = *size;
        p.pixel = *pixel;
        p.cell_sampling = *cell_sampling;
        p.angle = *angle;
        p.depth = *depth;
        p.bleed = *bleed;
        p.serpentine = *serpentine;
        p.round_dots = *round_dots;
        p.shape.clone_from(shape);
        p.glyph_chars.clone_from(glyph_chars);
        p.glyph_text.clone_from(glyph_text);
        p.screen.clone_from(screen);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PatternParameter {
    Size,
    Pixel,
    Angle,
    Depth,
    Bleed,
}

impl PatternParameter {
    pub fn applies(self, a: Algorithm) -> bool {
        match self {
            Self::Size => a.is_fine() && a != Algorithm::BeamModulation,
            Self::Pixel => true,
            Self::Angle => a.has_angle(),
            Self::Depth => matches!(a.group(), Group::Modulation | Group::Beam),
            Self::Bleed => {
                !matches!(
                    a,
                    Algorithm::LineWarp | Algorithm::BeamModulation | Algorithm::Text
                ) && !matches!(a.group(), Group::Glyph | Group::Screens)
            }
        }
    }

    pub fn value(self, p: &mut Params) -> &mut f64 {
        match self {
            Self::Size => &mut p.size,
            Self::Pixel if p.algorithm.is_fine() => &mut p.pixel,
            Self::Pixel => &mut p.size,
            Self::Angle => &mut p.angle,
            Self::Depth => &mut p.depth,
            Self::Bleed => &mut p.bleed,
        }
    }
}

mod screens;

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(try_from = "screens::StoredSession")]
pub struct Session {
    pub pattern_locks: std::collections::HashMap<PatternParameter, f64>,
    pub pattern_choices: std::collections::HashMap<Algorithm, Algorithm>,
    pub patterns: std::collections::HashMap<Algorithm, PatternSettings>,
    pub timeline: crate::motion::Timeline,
    pub params: Params,
    pub variations: Vec<Variation>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest<S = Session> {
    version: u32,
    name: String,
    link: Option<PathBuf>,
    source_crc: u32,
    session: S,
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
pub struct OpenedProject {
    pub project: Project,
    pub revision: Revision,
    pub relinked: bool,
}

const VERSION: u32 = 3;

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
    fn resolve_link(&self, linked: bool) -> Result<Option<PathBuf>> {
        if self.bytes.len() > MAX_SOURCE {
            return Err("Project source exceeds 3.5 GB".into());
        }
        if !linked {
            return Ok(None);
        }
        let path = self
            .path
            .as_ref()
            .ok_or("No external source to link")?
            .canonicalize()?;
        if !matches_source(&path, &self.bytes)? {
            return Err("Source changed. Save an embedded copy instead.".into());
        }
        Ok(Some(path))
    }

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
        self.session.timeline.validate()?;
        validate_name(&self.source.name)?;
        self.source.check_destination(path, expected.is_some())?;
        let link = self.source.resolve_link(linked)?;
        let crc = crc32fast::hash(&self.source.bytes);
        let manifest = self.encode_manifest(link, crc)?;
        let pending = files::stage(path, |w| {
            write_archive(
                w,
                &manifest,
                (!linked).then_some((&self.source.bytes[..], crc)),
            )
        })?;
        self.publish(path, expected, pending)
    }

    fn encode_manifest(&self, link: Option<PathBuf>, crc: u32) -> Result<Vec<u8>> {
        let manifest = serde_json::to_vec(&Manifest {
            version: VERSION,
            name: self.source.name.clone(),
            link,
            source_crc: crc,
            session: &self.session,
        })?;
        if manifest.len() > MAX_MANIFEST {
            return Err("Project settings exceed 16 MB".into());
        }
        if Manifest::decode(&manifest)?.session != self.session {
            return Err("Project settings cannot be saved without losing changes".into());
        }
        Ok(manifest)
    }

    fn publish(
        &self,
        path: &Path,
        expected: Option<Revision>,
        pending: files::Pending,
    ) -> Result<Revision> {
        let revision = Revision::from_metadata(pending.metadata()?)?;
        if expected.is_some() {
            Revision::check(path, expected)?;
            self.source.check_destination(path, true)?;
            pending.replace()?;
        } else {
            files::publish(vec![pending])?;
        }
        Ok(revision)
    }

    pub fn open(path: &Path, relink: Option<&Path>) -> Result<Self> {
        Self::open_document(path, relink).map(|opened| opened.project)
    }

    pub fn open_document(path: &Path, relink: Option<&Path>) -> Result<OpenedProject> {
        let Archive {
            mut manifest,
            embedded,
            revision,
        } = read_archive(path)?;
        let (bytes, relinked) = manifest.resolve_source(embedded, relink)?;
        Ok(OpenedProject {
            project: Self {
                source: SourceFile {
                    name: manifest.name,
                    path: manifest.link,
                    bytes: bytes.into(),
                },
                session: manifest.session.restored(),
            },
            revision,
            relinked,
        })
    }
}

impl Session {
    fn looks<'a>(
        params: &'a mut Params,
        variations: &'a mut [Variation],
        timeline: &'a mut crate::motion::Timeline,
    ) -> impl Iterator<Item = &'a mut Params> {
        std::iter::once(params).chain(
            variations
                .iter_mut()
                .chain(timeline.transitions.keys.values_mut())
                .map(|v| &mut v.params),
        )
    }

    pub fn looks_mut(&mut self) -> impl Iterator<Item = &mut Params> {
        Self::looks(&mut self.params, &mut self.variations, &mut self.timeline)
    }

    fn restored(mut self) -> Self {
        for p in self.looks_mut() {
            *p = std::mem::take(p).sanitised();
        }
        self
    }
}

impl Manifest {
    fn resolve_source(
        &mut self,
        embedded: Option<Vec<u8>>,
        relink: Option<&Path>,
    ) -> Result<(Vec<u8>, bool)> {
        let mut relinked = false;
        let bytes = if let Some(link) = &mut self.link {
            if let Some(replacement) = relink {
                let replacement = replacement.canonicalize()?;
                relinked = *link != replacement;
                *link = replacement;
            }
            read_link(link)?
        } else {
            embedded.ok_or("Missing embedded source")?
        };
        if crc32fast::hash(&bytes) != self.source_crc {
            return Err("Source differs from the saved original. Use Relink project…".into());
        }
        Ok((bytes, relinked))
    }
}

fn read_link(link: &Path) -> Result<Vec<u8>> {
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
    Ok(bytes)
}

struct Archive {
    manifest: Manifest,
    embedded: Option<Vec<u8>>,
    revision: Revision,
}

fn read_archive(path: &Path) -> Result<Archive> {
    let file = std::fs::File::open(path)?;
    let revision = Revision::from_metadata(file.metadata()?)?;
    let mut f = std::io::BufReader::new(file);
    let (manifest, embedded) = read_entries(&mut f)?;
    if revision != Revision::from_metadata(f.get_ref().metadata()?)? {
        return Err("Project changed while opening. Reopen the project.".into());
    }
    Ok(Archive {
        manifest,
        embedded,
        revision,
    })
}

fn read_entries(f: &mut impl Read) -> Result<(Manifest, Option<Vec<u8>>)> {
    let mut headers = vec![];
    let manifest = Manifest::decode(&entry(f, "manifest.json", MAX_MANIFEST, &mut headers)?)?;
    let embedded = if manifest.link.is_none() {
        Some(entry(f, "source/original", MAX_SOURCE, &mut headers)?)
    } else {
        None
    };
    check_directory(f, &headers)?;
    Ok((manifest, embedded))
}

fn check_directory(f: &mut impl Read, headers: &[Vec<u8>]) -> Result<()> {
    let expected = directory(headers);
    let mut footer = vec![];
    f.take(expected.len() as u64 + 1).read_to_end(&mut footer)?;
    if footer != expected {
        return Err("Incomplete project directory".into());
    }
    Ok(())
}

fn write_archive(
    w: &mut impl Write,
    manifest: &[u8],
    embedded: Option<(&[u8], u32)>,
) -> Result<()> {
    let mut headers = vec![header(
        "manifest.json",
        manifest.len() as u32,
        crc32fast::hash(manifest),
    )];
    w.write_all(&headers[0])?;
    w.write_all(manifest)?;
    if let Some((bytes, crc)) = embedded {
        let h = header("source/original", bytes.len() as u32, crc);
        w.write_all(&h)?;
        w.write_all(bytes)?;
        headers.push(h);
    }
    w.write_all(&directory(&headers))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_versions_are_identified_before_parsing_their_settings() {
        for version in [VERSION - 1, VERSION + 1] {
            let input = format!(r#"{{"version":{version},"session":"different format"}}"#);
            let error = Manifest::decode(input.as_bytes()).err().unwrap();
            assert!(
                error
                    .to_string()
                    .contains(&format!("Unsupported Halfgrain project version {version}"))
            );
        }
    }
}
