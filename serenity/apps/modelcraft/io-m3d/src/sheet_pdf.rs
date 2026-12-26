//! io/sheet-pdf.js: sheets as one vector PDF, a page for each at its true size. Lines stay lines with their pen widths,
//! text is text in an embedded font (selectable and searchable), pictures of shaded views are images. Our own writer.
//! The font side is `report/pdf-font.js` ([`crate::pdf_font`]).
//!
//! The JavaScript is async (`image` and `deflate` may be); here they are plain closures.

use std::collections::HashMap;

use cc_m3d::js;

use crate::formats_small::parse_int16;
use crate::pdf_font::{FontUse, PdfParts, Ttf, font_objects};
use crate::sheet_export::{Cmd, Item, Page};

const PT: f64 = 72.0 / 25.4;

/// `f(v)`: `String(Math.round(v * 1000) / 1000 || 0)`.
fn f(v: f64) -> String {
    let r = js::round(v * 1000.0) / 1000.0;
    js::num_str(if r.is_nan() || r == 0.0 { 0.0 } else { r })
}
/// `rgb(hex)`: '#rrggbb' → "r g b" in 0–1.
fn rgb(hex: &str) -> String {
    let u: Vec<u16> = hex.encode_utf16().collect();
    [1usize, 3, 5]
        .iter()
        .map(|k| {
            let part = String::from_utf16_lossy(u.get(*k..(*k + 2).min(u.len())).unwrap_or(&[]));
            f(parse_int16(&part) / 255.0)
        })
        .collect::<Vec<_>>()
        .join(" ")
}
/// `enc(s)`: each character's first UTF-16 unit, low byte.
fn enc(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| {
            let mut b = [0u16; 2];
            let u = c.encode_utf16(&mut b);
            (u[0] & 0xff) as u8
        })
        .collect()
}
fn truthy(s: Option<&String>) -> bool {
    s.is_some_and(|s| !s.is_empty())
}

/// A picture of a page: `w` × `h` pixels of 8-bit RGB.
#[derive(Clone, Debug)]
pub struct PdfImage {
    pub w: f64,
    pub h: f64,
    pub rgb: Vec<u8>,
}

/// What `sheetsPdf` returns: the file and how many characters the font lacked.
#[derive(Clone, Debug)]
pub struct SheetsPdf {
    pub bytes: Vec<u8>,
    pub missing: usize,
}

/// `sheetsPdf(pages, { font, image, deflate, title })`.
pub fn sheets_pdf(
    pages: &[Page],
    font: &Ttf,
    image: &mut dyn FnMut(&str) -> Option<PdfImage>,
    deflate: Option<&dyn Fn(&[u8]) -> Vec<u8>>,
    title: &str,
) -> Result<SheetsPdf, String> {
    let mut used = FontUse::new(font);
    let mut images: HashMap<String, (String, Option<PdfImage>)> = HashMap::new();
    let mut image_order: Vec<String> = Vec::new();
    let mut alphas: Vec<(String, String)> = Vec::new();
    let mut missing = 0usize;
    for p in pages {
        for it in &p.items {
            if let Item::Image { href, .. } = it
                && !images.contains_key(href)
            {
                let name = format!("I{}", images.len());
                images.insert(href.clone(), (name, image(href)));
                image_order.push(href.clone());
            }
        }
    }
    let mut contents: Vec<Vec<u8>> = Vec::new();
    for page in pages {
        let h_page = page.h;
        let x = |v: f64| f(v * PT);
        let y = |v: f64| f((h_page - v) * PT);
        let mut out: Vec<String> = vec!["1 j".into()];
        let mut clip: Option<String> = None;
        let mut clip_to = |out: &mut Vec<String>, c: Option<&[f64; 4]>, clip: &mut Option<String>| {
            let key = c.map(|c| c.iter().map(|v| f(*v)).collect::<Vec<_>>().join(" "));
            if key == *clip {
                return;
            }
            if clip.is_some() {
                out.push("Q".into());
            }
            if let (Some(_), Some(c)) = (&key, c) {
                out.push(format!("q {} {} {} {} re W n", x(c[0]), y(c[1] + c[3]), f(c[2] * PT), f(c[3] * PT)));
            }
            *clip = key;
        };
        let mut state = String::new();
        for it in &page.items {
            let before = clip.clone();
            let it_clip = match it {
                Item::Path { clip, .. } | Item::Text { clip, .. } | Item::Image { clip, .. } => clip.as_ref(),
            };
            clip_to(&mut out, it_clip, &mut clip);
            if clip != before {
                state.clear();
            }
            match it {
                Item::Image { x: ix, y: iy, w, h, href, .. } => {
                    if let Some((name, Some(_))) = images.get(href) {
                        out.push(format!("q {} 0 0 {} {} {} cm /{} Do Q", f(w * PT), f(h * PT), x(*ix), y(iy + h), name));
                    }
                }
                Item::Text { x: tx, y: ty, size, anchor, angle, fit, text, fill, .. } => {
                    let t = used.encode(text);
                    missing += t.missing;
                    let natural = (t.width / 1000.0) * size;
                    let tz = match fit {
                        Some(fv) if *fv != 0.0 && !fv.is_nan() && natural > 0.0 => fv / natural,
                        _ => 1.0,
                    };
                    let wide = natural * tz;
                    let back = if anchor == "middle" {
                        wide / 2.0
                    } else if anchor == "end" {
                        wide
                    } else {
                        0.0
                    };
                    let r = (angle * std::f64::consts::PI) / 180.0;
                    let (c, s) = (crate::jsx::cos(r), crate::jsx::sin(r));
                    let ops = t.ops.clone().filter(|o| !o.is_empty()).unwrap_or_else(|| format!("<{}> Tj", t.hex));
                    out.push(format!(
                        "{} rg BT /F1 {} Tf {} Tz {} {} {} {} {} {} Tm {} ET",
                        rgb(fill),
                        f(size * PT),
                        f(tz * 100.0),
                        f(c),
                        f(-s),
                        f(s),
                        f(c),
                        x(tx - back * c),
                        y(ty - back * s),
                        ops
                    ));
                    state.clear();
                }
                Item::Path { cmds, fill, stroke, width, dash, cap, opacity, .. } => {
                    let mut pen = String::new();
                    if truthy(stroke.as_ref()) {
                        let d = dash.as_ref().map(|d| d.iter().map(|v| f(v * PT)).collect::<Vec<_>>().join(" ")).unwrap_or_default();
                        pen.push_str(&format!(
                            "{} RG {} w [{}] 0 d {} J ",
                            rgb(stroke.as_deref().unwrap_or("")),
                            f(width * PT),
                            d,
                            if cap == "round" { 1 } else { 0 }
                        ));
                    }
                    if truthy(fill.as_ref()) {
                        pen.push_str(&format!("{} rg", rgb(fill.as_deref().unwrap_or(""))));
                    }
                    if pen != state {
                        out.push(pen.clone());
                        state = pen;
                    }
                    let through = truthy(fill.as_ref()) && *opacity < 1.0;
                    if through {
                        let a = f(*opacity);
                        let idx = match alphas.iter().position(|(k, _)| *k == a) {
                            Some(i) => i,
                            None => {
                                let n = format!("A{}", alphas.len());
                                alphas.push((a, n));
                                alphas.len() - 1
                            }
                        };
                        out.push(format!("q /{} gs", alphas[idx].1));
                    }
                    for c in cmds {
                        out.push(match c {
                            Cmd::M(a, b) => format!("{} {} m", x(*a), y(*b)),
                            Cmd::L(a, b) => format!("{} {} l", x(*a), y(*b)),
                            Cmd::C(v) => format!("{} {} {} {} {} {} c", x(v[0]), y(v[1]), x(v[2]), y(v[3]), x(v[4]), y(v[5])),
                            Cmd::Z => "h".into(),
                        });
                    }
                    let fi = truthy(fill.as_ref());
                    out.push(if fi && truthy(stroke.as_ref()) {
                        "B*".into()
                    } else if fi {
                        "f*".into()
                    } else {
                        "S".into()
                    });
                    if through {
                        out.push("Q".into());
                    }
                }
            }
        }
        clip_to(&mut out, None, &mut clip);
        contents.push(enc(&out.join("\n")));
    }

    // objects: 1 catalog, 2 pages, 3 resources, 4 info, 5..9 the font, then pictures, then two for each page
    let mut objects: HashMap<usize, Vec<Vec<u8>>> = HashMap::new();
    let mut next = 5usize;
    let fonts = font_objects(&mut used, next, deflate)?;
    for o in &fonts.objects {
        objects.insert(
            o.n,
            match &o.parts {
                PdfParts::Text(s) => vec![enc(s)],
                PdfParts::Stream { head, data, tail } => vec![enc(head), data.clone(), enc(tail)],
            },
        );
    }
    next += fonts.objects.len();
    let stream = |dict: &str, bytes: &[u8]| -> Vec<Vec<u8>> {
        let data = match deflate {
            Some(d) => d(bytes),
            None => bytes.to_vec(),
        };
        let head = format!("<< {dict}/Length {}{} >>\nstream\n", data.len(), if deflate.is_some() { " /Filter /FlateDecode" } else { "" });
        vec![enc(&head), data, enc("\nendstream")]
    };
    let mut xobjects: Vec<String> = Vec::new();
    for href in &image_order {
        let Some((name, Some(im))) = images.get(href) else { continue };
        objects.insert(
            next,
            stream(
                &format!(
                    "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 ",
                    js::num_str(im.w),
                    js::num_str(im.h)
                ),
                &im.rgb,
            ),
        );
        xobjects.push(format!("/{} {} 0 R", name, next));
        next += 1;
    }
    let mut kids: Vec<String> = Vec::new();
    for (i, pg) in pages.iter().enumerate() {
        let page = next;
        let body = next + 1;
        next += 2;
        kids.push(format!("{page} 0 R"));
        objects.insert(
            page,
            vec![enc(&format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources 3 0 R /Contents {body} 0 R >>",
                f(pg.w * PT),
                f(pg.h * PT)
            ))],
        );
        objects.insert(body, stream("", &contents[i]));
    }
    objects.insert(1, vec![enc("<< /Type /Catalog /Pages 2 0 R >>")]);
    objects.insert(2, vec![enc(&format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), kids.len()))]);
    let mut res = String::from("<< /Font << /F1 5 0 R >>");
    if !xobjects.is_empty() {
        res.push_str(&format!(" /XObject << {} >>", xobjects.join(" ")));
    }
    if !alphas.is_empty() {
        res.push_str(&format!(
            " /ExtGState << {} >>",
            alphas.iter().map(|(a, n)| format!("/{n} << /ca {a} >>")).collect::<Vec<_>>().join(" ")
        ));
    }
    res.push_str(" >>");
    objects.insert(3, vec![enc(&res)]);
    let hex: String = title.chars().map(|c| c as u32).filter(|c| *c < 0x10000).map(|c| format!("{c:04x}")).collect();
    objects.insert(4, vec![enc(&format!("<< /Title <FEFF{hex}> >>"))]);

    let mut bytes: Vec<u8> = Vec::new();
    let mut offsets = vec![0usize; next];
    bytes.extend_from_slice(&enc("%PDF-1.5\n%\u{e2}\u{e3}\u{cf}\u{d3}\n"));
    for n in 1..next {
        offsets[n] = bytes.len();
        bytes.extend_from_slice(&enc(&format!("{n} 0 obj\n")));
        for part in objects.get(&n).map(Vec::as_slice).unwrap_or(&[]) {
            bytes.extend_from_slice(part);
        }
        bytes.extend_from_slice(&enc("\nendobj\n"));
    }
    let xref = bytes.len();
    bytes.extend_from_slice(&enc(&format!("xref\n0 {next}\n0000000000 65535 f \n")));
    for n in 1..next {
        bytes.extend_from_slice(&enc(&format!("{:010} 00000 n \n", offsets[n])));
    }
    bytes.extend_from_slice(&enc(&format!("trailer\n<< /Size {next} /Root 1 0 R /Info 4 0 R >>\nstartxref\n{xref}\n%%EOF\n")));
    Ok(SheetsPdf { bytes, missing })
}
