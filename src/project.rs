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

impl SourceFile {
    fn check_destination(&self, path: &Path, overwrite: bool) -> Result<()> {
        if let Some(input) = &self.path
            && files::destination_key(input)? == files::destination_key(path)?
        {
            return Err(format!("Cannot replace the project source: {}", path.display()).into());
        }
        if path.try_exists()? && (!overwrite || !path.is_file()) {
            return Err(format!("Destination already exists: {}", path.display()).into());
        }
        Ok(())
    }
}
impl Project {
    pub fn save(&self, path: &Path, linked: bool, overwrite: bool) -> Result<()> {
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
            && crc32fast::hash(&std::fs::read(file)?) != crc
        {
            return Err("Source changed. Save an embedded copy instead.".into());
        }
        let manifest = serde_json::to_vec_pretty(&Manifest {
            version: 1,
            name: src.name.clone(),
            link,
            source_crc: crc,
            session: self.session.clone(),
        })?;
        if manifest.len() > MAX_MANIFEST {
            return Err("Project settings exceed 16 MB".into());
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
        if overwrite {
            src.check_destination(path, overwrite)?;
            pending.replace()?;
        } else {
            files::publish(vec![pending])?;
        }
        Ok(())
    }
    pub fn open(path: &Path, relink: Option<&Path>) -> Result<Self> {
        let mut f = std::io::BufReader::new(std::fs::File::open(path)?);
        let mut headers = vec![];
        let mut m: Manifest =
            serde_json::from_slice(&entry(&mut f, "manifest.json", MAX_MANIFEST, &mut headers)?)?;
        validate_name(&m.name)?;
        if m.version != 1 {
            return Err(format!("Unsupported Halfgrain project version {}", m.version).into());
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
            std::fs::read(link)?
        } else {
            entry(&mut f, "source/original", MAX_SOURCE, &mut headers)?
        };
        let expected = directory(&headers);
        let mut footer = vec![];
        f.take(expected.len() as u64 + 1).read_to_end(&mut footer)?;
        if footer != expected {
            return Err("Incomplete project directory".into());
        }
        if crc32fast::hash(&bytes) != m.source_crc {
            return Err("Source differs from the saved original. Use Relink project…".into());
        }
        m.session.timeline.validate()?;
        m.session.params = m.session.params.sanitised();
        for snap in &mut m.session.snapshots {
            snap.params = std::mem::take(&mut snap.params).sanitised();
        }
        Ok(Self {
            source: SourceFile {
                name: m.name,
                path: m.link,
                bytes: bytes.into(),
            },
            session: m.session,
        })
    }
}
