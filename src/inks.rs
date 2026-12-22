use crate::{
    files::{self, Result},
    params::{Rgb, hex, parse_hex},
};
use std::{io::Write, path::Path};
fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

pub fn load(path: &Path) -> Result<Vec<Rgb>> {
    if path.metadata()?.len() > 8_000_000 {
        return Err("Palette exceeds 8 MB".into());
    }
    let data = std::fs::read(path)?;
    let colours: Vec<Rgb> = match extension(path).as_str() {
        "json" => serde_json::from_slice(&data)?,
        "ase" => read_ase(&data)?,
        "png" => read_png(&data)?,
        "gpl" | "pal" => read_rgb_rows(std::str::from_utf8(&data)?),
        _ => read_hex(std::str::from_utf8(&data)?)?,
    };
    validate(&colours)?;
    Ok(colours)
}

fn read_png(data: &[u8]) -> Result<Vec<Rgb>> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(256);
    limits.max_image_height = Some(256);
    reader.limits(limits);
    let img = reader.decode()?.into_rgb8();
    let mut colours: Vec<_> = img
        .rows()
        .next()
        .ok_or("Empty palette")?
        .map(|p| p.0)
        .collect();
    if img.height() > 1 {
        colours.dedup();
    }
    Ok(colours)
}

fn read_rgb_rows(text: &str) -> Vec<Rgb> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace().map(str::parse::<u8>);
            Some([
                parts.next()?.ok()?,
                parts.next()?.ok()?,
                parts.next()?.ok()?,
            ])
        })
        .collect()
}

fn read_hex(text: &str) -> Result<Vec<Rgb>> {
    Ok(text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .map(|s| parse_hex(s).ok_or("Invalid hex colour"))
        .collect::<std::result::Result<_, _>>()?)
}

fn validate(colours: &[Rgb]) -> Result<()> {
    if !(1..=256).contains(&colours.len()) {
        return Err("Expected 1–256 colours".into());
    }
    Ok(())
}

pub fn save(path: &Path, colours: &[Rgb]) -> Result<()> {
    validate(colours)?;
    let format = extension(path);
    let file = files::stage(path, |w| {
        match format.as_str() {
            "json" => serde_json::to_writer(w, colours)?,
            "png" => write_png(w, colours)?,
            "ase" => write_ase(w, colours)?,
            "pal" | "gpl" => write_rgb_rows(w, colours, &format)?,
            "hex" | "txt" => {
                for &c in colours {
                    writeln!(w, "{}", hex(c))?;
                }
            }
            _ => return Err("Choose .ase, .gpl, .pal, .hex, .json or .png".into()),
        }
        Ok(())
    })?;
    files::publish(vec![file])?;
    Ok(())
}

fn write_png(w: impl Write, colours: &[Rgb]) -> Result<()> {
    let mut e = png::Encoder::new(w, colours.len() as u32, 1);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let mut writer = e.write_header()?;
    writer.write_image_data(colours.as_flattened())?;
    writer.finish()?;
    Ok(())
}

fn write_ase(mut w: impl Write, colours: &[Rgb]) -> Result<()> {
    w.write_all(b"ASEF\0\x01\0\0")?;
    w.write_all(&(colours.len() as u32).to_be_bytes())?;
    for &rgb in colours {
        let mut block = 8u16.to_be_bytes().to_vec();
        for c in format!("#{}\0", hex(rgb)).encode_utf16() {
            block.extend(c.to_be_bytes());
        }
        block.extend(b"RGB ");
        for c in rgb {
            block.extend((c as f32 / 255.).to_be_bytes());
        }
        block.extend(2u16.to_be_bytes());
        w.write_all(&1u16.to_be_bytes())?;
        w.write_all(&(block.len() as u32).to_be_bytes())?;
        w.write_all(&block)?;
    }
    Ok(())
}

fn write_rgb_rows(mut w: impl Write, colours: &[Rgb], format: &str) -> Result<()> {
    if format == "pal" {
        writeln!(w, "JASC-PAL\n0100\n{}", colours.len())?;
    } else {
        writeln!(w, "GIMP Palette\nName: Halfgrain\n#")?;
    }
    for [r, g, b] in colours {
        writeln!(w, "{r} {g} {b}")?;
    }
    Ok(())
}

fn read_ase(data: &[u8]) -> Result<Vec<Rgb>> {
    use std::io::Read;
    fn word<const N: usize>(s: &mut &[u8]) -> Result<[u8; N]> {
        let mut b = [0; N];
        s.read_exact(&mut b)?;
        Ok(b)
    }
    let mut s = data;
    if word::<8>(&mut s)? != *b"ASEF\0\x01\0\0" {
        return Err("Unsupported ASE header".into());
    }
    let mut out = vec![];
    for _ in 0..u32::from_be_bytes(word(&mut s)?) {
        let kind = u16::from_be_bytes(word(&mut s)?);
        let len = u32::from_be_bytes(word(&mut s)?) as usize;
        let (mut block, rest) = s.split_at_checked(len).ok_or("Truncated ASE block")?;
        s = rest;
        if kind != 1 {
            continue;
        }
        let n = u16::from_be_bytes(word(&mut block)?) as usize;
        block = block.get(n * 2..).ok_or("Truncated ASE name")?;
        if &word::<4>(&mut block)? != b"RGB " {
            return Err("Only RGB ASE swatches are supported".into());
        }
        let mut rgb = [0; 3];
        for v in &mut rgb {
            *v = (f32::from_be_bytes(word(&mut block)?) * 255.).round() as u8;
        }
        out.push(rgb);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_strips_preserve_repeats_and_charts_collapse_runs_with_limits() {
        let path = std::env::temp_dir().join(format!("hg-strip-{}.png", std::process::id()));
        let write = |w, h| {
            image::RgbImage::from_fn(w, h, |x, y| {
                image::Rgb([if x < 2 { 1 } else { 2 }, y as u8, 3])
            })
            .save(&path)
            .unwrap()
        };
        write(3, 1);
        assert_eq!(load(&path).unwrap(), [[1, 0, 3], [1, 0, 3], [2, 0, 3]]);
        write(3, 2);
        assert_eq!(load(&path).unwrap(), [[1, 0, 3], [2, 0, 3]]);
        write(257, 2);
        assert!(load(&path).is_err());
        write(1, 257);
        assert!(load(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
