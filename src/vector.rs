use crate::engine::{RenderedFrame, unpack};
use crate::params::{Mode, Params};
use std::collections::BTreeMap;
use std::fmt::Write;

fn hex(c: u32) -> String {
    let [r, g, b] = unpack(c);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn paths(w: usize, h: usize, value: impl Fn(usize) -> Option<u32>) -> BTreeMap<u32, String> {
    let mut result = BTreeMap::new();
    let mut open: BTreeMap<(u32, usize, usize), usize> = BTreeMap::new();
    let close = |d: &mut String, (x0, x1): (usize, usize), y0: usize, y1: usize| {
        let _ = write!(d, "M{x0} {y0}h{}v{}h-{}z", x1 - x0, y1 - y0, x1 - x0);
    };
    for y in 0..=h {
        let mut runs = Vec::new();
        if y < h {
            let mut x = 0;
            while x < w {
                if let Some(c) = value(y * w + x) {
                    let start = x;
                    x += 1;
                    while x < w && value(y * w + x) == Some(c) {
                        x += 1;
                    }
                    runs.push((c, start, x));
                } else {
                    x += 1;
                }
            }
        }
        let mut next = BTreeMap::new();
        for run in runs {
            let first = open.remove(&run).unwrap_or(y);
            next.insert(run, first);
        }
        for (run, first) in std::mem::replace(&mut open, next) {
            close(result.entry(run.0).or_default(), (run.1, run.2), first, y);
        }
    }
    result
}

fn path(w: usize, h: usize, inked: impl Fn(usize) -> bool) -> String {
    paths(w, h, |i| inked(i).then_some(0))
        .remove(&0)
        .unwrap_or_default()
}

fn layer(out: &mut String, label: &str, fill: &str, blend: bool, d: String) {
    if d.is_empty() {
        return;
    }
    let style = if blend {
        " style=\"mix-blend-mode:multiply\""
    } else {
        ""
    };
    let _ = writeln!(
        out,
        "<g inkscape:groupmode=\"layer\" inkscape:label=\"{label}\" fill=\"{fill}\"{style}><path d=\"{d}\"/></g>"
    );
}

fn plate_layers(out: &mut String, f: &RenderedFrame, masks: &[u8], mixes: &[u32; 16]) {
    let (w, h) = (f.width, f.height);
    let paper = if f.is_overprint() {
        mixes[0]
    } else {
        crate::engine::pack([255., 253., 248.])
    };
    if paper != 0 {
        let _ = writeln!(
            out,
            r#"<rect width="{w}" height="{h}" fill="{}"/>"#,
            hex(paper)
        );
    }
    for (k, &name) in f.plate_labels().iter().enumerate() {
        let d = path(w, h, |i| f.px[i] >> 24 != 0 && masks[i] & (1 << k) != 0);
        let ink = if f.is_overprint() {
            mixes[1 << k]
        } else {
            crate::engine::pack(crate::engine::CMYK_INK[k])
        };
        let mut label = name.to_owned();
        label[..1].make_ascii_uppercase();
        layer(out, &label, &hex(ink), true, d);
    }
}

fn alpha_mask(out: &mut String, f: &RenderedFrame, black: bool) -> bool {
    let (w, h) = (f.width, f.height);
    let masked = if f.masks.is_some() && !black {
        f.px.iter().any(|v| v >> 24 != 255)
    } else {
        f.px.iter().any(|v| (1..255).contains(&(v >> 24)))
    };
    if !masked {
        return false;
    }
    let _ = writeln!(
        out,
        r#"<defs><mask id="alpha" maskUnits="userSpaceOnUse" x="0" y="0" width="{w}" height="{h}" fill="white">"#
    );
    for (alpha, d) in paths(w, h, |i| {
        let a = f.px[i] >> 24;
        (a > 0).then_some(a)
    }) {
        let _ = writeln!(
            out,
            r#"<path fill-opacity="{:.6}" d="{d}"/>"#,
            alpha as f64 / 255.
        );
    }
    out.push_str("</mask></defs>\n<g mask=\"url(#alpha)\">\n");
    true
}

fn black_ink(f: &RenderedFrame, p: &Params) -> String {
    let bg = crate::engine::pack(p.background.map(f64::from)) & 0xffffff;
    path(f.width, f.height, |i| {
        f.px[i] >> 24 != 0
            && match &f.masks {
                Some(m) => m[i] != 0,
                None => p.mode != Mode::Tonal || p.knockout || (f.px[i] & 0xffffff) != bg,
            }
    })
}

pub fn svg(f: &RenderedFrame, p: &Params, black: bool) -> String {
    let (w, h) = (f.width, f.height);
    let mut out = String::new();
    let _ = write!(
        out,
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" ",
            "xmlns:inkscape=\"http://www.inkscape.org/namespaces/inkscape\" ",
            "width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\" ",
            "shape-rendering=\"crispEdges\">\n"
        ),
        w, h, w, h
    );
    let masked = alpha_mask(&mut out, f, black);
    if black {
        layer(&mut out, "Ink", "#000000", false, black_ink(f, p));
    } else if let (Some(masks), Some(mixes)) = (&f.masks, &f.cmyk) {
        plate_layers(&mut out, f, masks, mixes);
    } else {
        for (c, d) in paths(w, h, |i| (f.px[i] >> 24 != 0).then_some(f.px[i] & 0xffffff)) {
            let colour = hex(c);
            layer(&mut out, &format!("Ink {colour}"), &colour, false, d);
        }
    }
    if masked {
        out.push_str("</g>\n");
    }
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_cover_exactly_the_inked_pixels() {
        let (w, h) = (7, 5);
        let ink: Vec<bool> = (0..w * h)
            .map(|i| (i * 7 + i / 3) % 5 < 2 || i / w == 2)
            .collect();
        let d = path(w, h, |i| ink[i]);
        let mut covered = vec![0; w * h];
        for part in d.split('M').filter(|s| !s.is_empty()) {
            let n: Vec<i64> = part
                .trim_end_matches('z')
                .split([' ', 'h', 'v'])
                .filter(|s| !s.is_empty())
                .map(|s| s.parse().unwrap())
                .collect();
            let (x, y, rw, rh) = (n[0], n[1], n[2], n[3]);
            for yy in y..y + rh {
                for xx in x..x + rw {
                    covered[yy as usize * w + xx as usize] += 1;
                }
            }
        }
        for i in 0..w * h {
            assert_eq!(covered[i], usize::from(ink[i]), "pixel {i}");
        }
    }
}
