//! thumbnail.js (0.17.0): the preview picture a saved drawing carries, the part without the page: the picture's size
//! ([`fit_size`]), a Windows DIB ([`dib_from_rgba`]: what a DWG image code 2 and a DXF THUMBNAILIMAGE hold) and a PNG with
//! stored deflate blocks ([`png_from_rgba`]: DWG R2013 and later, code 6), [`preview_of`], the DXF section ([`dxf_thumbnail_lines`],
//! [`add_thumbnail_to_dxf`], [`read_dxf_thumbnail`]) and the DWG preview section ([`read_dwg_preview`]), [`to_image`] and
//! [`preview_of_file`]. Not here: `thumbnail-ui.js` (the canvas grab).
//!
//! Where the JS throws (a negative picture size, a DataView read past the end of a file) these return None.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::indexing_slicing
)]

use crate::zip::crc32;
use cc_cad::js;

/// `fitSize(w, h, max = 256)`: the picture's size: the view's shape, the long side at most `max`.
pub fn fit_size(w: f64, h: f64, max: f64) -> (f64, f64) {
    if !(w > 0.0) || !(h > 0.0) {
        return (0.0, 0.0);
    }
    let k = js::min(1.0, max / js::max(w, h));
    (js::max(1.0, js::round(w * k)), js::max(1.0, js::round(h * k)))
}

fn u32w(v: i64) -> u32 {
    (v & 0xffff_ffff) as u32
}

/// `dibFromRGBA(rgba, w, h)`: a Windows DIB (BITMAPINFOHEADER and 24-bit rows, bottom-up, no file header). `rgba` shorter than
/// `w * h * 4` reads as zeros (the JS's undefined stores 0). None where the JS throws (a negative array length) or the picture
/// would be over 1 GiB.
pub fn dib_from_rgba(rgba: &[u8], w: i32, h: i32) -> Option<Vec<u8>> {
    let row = i64::from(w.wrapping_mul(3).wrapping_add(3) & !3);
    let size = row * i64::from(h);
    let total = 40 + size;
    if !(40..=(1 << 30)).contains(&total) {
        return None;
    }
    let mut out = vec![0u8; total as usize];
    out[0..4].copy_from_slice(&40u32.to_le_bytes());
    out[4..8].copy_from_slice(&w.to_le_bytes());
    out[8..12].copy_from_slice(&h.to_le_bytes());
    out[12..14].copy_from_slice(&1u16.to_le_bytes());
    out[14..16].copy_from_slice(&24u16.to_le_bytes());
    out[20..24].copy_from_slice(&u32w(size).to_le_bytes());
    out[24..28].copy_from_slice(&2835i32.to_le_bytes());
    out[28..32].copy_from_slice(&2835i32.to_le_bytes());
    let at = |i: i64| -> u8 { usize::try_from(i).ok().and_then(|i| rgba.get(i)).copied().unwrap_or(0) };
    for y in 0..i64::from(h.max(0)) {
        let src = (i64::from(h) - 1 - y) * i64::from(w) * 4;
        let mut o = 40 + y * row;
        for x in 0..i64::from(w.max(0)) {
            let i = src + x * 4;
            out[o as usize] = at(i + 2);
            out[o as usize + 1] = at(i + 1);
            out[o as usize + 2] = at(i);
            o += 3;
        }
    }
    Some(out)
}

fn adler32(b: &[u8]) -> u32 {
    let (mut a, mut c) = (1u32, 0u32);
    for &x in b {
        a = (a + u32::from(x)) % 65521;
        c = (c + a) % 65521;
    }
    (c << 16) | a
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut c = Vec::with_capacity(12 + data.len());
    c.extend_from_slice(&(data.len() as u32).to_be_bytes());
    c.extend_from_slice(kind);
    c.extend_from_slice(data);
    let crc = crc32(&c[4..]);
    c.extend_from_slice(&crc.to_be_bytes());
    c
}

/// `pngFromRGBA(rgba, w, h)`: a PNG (stored deflate blocks, no compression: small pictures). None where the JS throws.
pub fn png_from_rgba(rgba: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let rawlen = (u64::from(w) * 3 + 1).checked_mul(u64::from(h))?;
    if rawlen > (1 << 30) {
        return None;
    }
    let at = |i: u64| -> u8 { usize::try_from(i).ok().and_then(|i| rgba.get(i)).copied().unwrap_or(0) };
    let mut raw = Vec::with_capacity(rawlen as usize);
    for y in 0..u64::from(h) {
        raw.push(0);
        for x in 0..u64::from(w) {
            let i = (y * u64::from(w) + x) * 4;
            raw.extend_from_slice(&[at(i), at(i + 1), at(i + 2)]);
        }
    }
    let mut z: Vec<u8> = vec![0x78, 0x01];
    let mut s = 0usize;
    loop {
        let n = (raw.len() - s).min(65535);
        let last = s + n >= raw.len();
        z.push(u8::from(last));
        z.extend_from_slice(&(n as u16).to_le_bytes());
        z.extend_from_slice(&(!(n as u16)).to_le_bytes());
        z.extend_from_slice(&raw[s..s + n]);
        if last {
            break;
        }
        s += 65535;
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    out.extend(chunk(b"IHDR", &ihdr));
    out.extend(chunk(b"IDAT", &z));
    out.extend(chunk(b"IEND", &[]));
    Some(out)
}

/// `previewOf(rgba, w, h)`'s `{ bmp, png, w, h }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub bmp: Vec<u8>,
    pub png: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

/// `previewOf(rgba, w, h)`: both pictures, for `doc.previewImage`.
pub fn preview_of(rgba: &[u8], w: u32, h: u32) -> Option<Preview> {
    Some(Preview { bmp: dib_from_rgba(rgba, i32::try_from(w).ok()?, i32::try_from(h).ok()?)?, png: png_from_rgba(rgba, w, h)?, w, h })
}

// ---- DXF ----

/// `dxfThumbnailLines(dib)`: "0 SECTION / 2 THUMBNAILIMAGE / 90 size / 310 hex ... / 0 ENDSEC".
pub fn dxf_thumbnail_lines(dib: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = ["  0", "SECTION", "  2", "THUMBNAILIMAGE", " 90"].iter().map(|s| (*s).to_string()).collect();
    out.push(dib.len().to_string());
    for c in dib.chunks(128) {
        out.push("310".into());
        out.push(c.iter().map(|b| format!("{b:02X}")).collect());
    }
    out.push("  0".into());
    out.push("ENDSEC".into());
    out
}

/// `addThumbnailToDxf(text, dib)`: the section before the final EOF (a DXF 2000 or later; one already there is replaced).
pub fn add_thumbnail_to_dxf(text: &str, dib: &[u8]) -> String {
    if dib.is_empty() {
        return text.to_string();
    }
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split(nl).map(str::to_string).collect();
    let t = |i: usize, s: &str| lines.get(i).is_some_and(|l| js::trim(l) == s);
    let mut i = 0;
    while i + 3 < lines.len() {
        if t(i, "0") && t(i + 1, "SECTION") && t(i + 2, "2") && t(i + 3, "THUMBNAILIMAGE") {
            let mut j = i + 4;
            while j + 1 < lines.len() && !(t(j, "0") && t(j + 1, "ENDSEC")) {
                j += 2;
            }
            let end = (j + 2).min(lines.len());
            lines.drain(i..end);
            break;
        }
        i += 2;
    }
    let eof = (0..lines.len().saturating_sub(1)).rev().find(|&i| js::trim(&lines[i]) == "0" && js::trim(&lines[i + 1]) == "EOF");
    let Some(eof) = eof else { return text.to_string() };
    let ins = dxf_thumbnail_lines(dib);
    lines.splice(eof..eof, ins);
    lines.join(nl)
}

/// `parseInt(s, radix)` (NaN where it reads no digit).
pub fn parse_int(s: &str, radix: u32) -> f64 {
    let t = js::trim_start(s);
    let (neg, mut r) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    if radix == 16 {
        if let Some(x) = r.strip_prefix("0x").or_else(|| r.strip_prefix("0X")) {
            r = x;
        }
    }
    let mut v = 0.0f64;
    let mut any = false;
    for c in r.chars() {
        match c.to_digit(radix) {
            Some(d) => {
                v = v * f64::from(radix) + f64::from(d);
                any = true;
            }
            None => break,
        }
    }
    if !any {
        f64::NAN
    } else if neg {
        -v
    } else {
        v
    }
}

/// `String.prototype.split(/\r?\n/)`.
fn split_lines(text: &str) -> Vec<&str> {
    text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect()
}

/// `readDxfThumbnail(text)`: the DIB of a THUMBNAILIMAGE section.
pub fn read_dxf_thumbnail(text: &str) -> Option<Vec<u8>> {
    let lines = split_lines(text);
    let t = |i: usize, s: &str| lines.get(i).is_some_and(|l| js::trim(l) == s);
    let mut i = 0;
    while i + 3 < lines.len() {
        if t(i, "0") && t(i + 1, "SECTION") && t(i + 2, "2") && t(i + 3, "THUMBNAILIMAGE") {
            let (mut size, mut h): (f64, Vec<u16>) = (0.0, Vec::new());
            let mut j = i + 4;
            while j + 1 < lines.len() {
                let code = js::trim(lines[j]);
                if code == "0" {
                    break;
                }
                if code == "90" {
                    let v = parse_int(lines[j + 1], 10);
                    size = if v.is_nan() { 0.0 } else { v };
                } else if code == "310" {
                    h.extend(js::trim(lines[j + 1]).encode_utf16());
                }
                j += 2;
            }
            let out: Vec<u8> = (0..h.len() >> 1)
                .map(|k| {
                    let pair = String::from_utf16_lossy(&h[k * 2..k * 2 + 2]);
                    let v = parse_int(&pair, 16);
                    if v.is_nan() { 0 } else { (v as i64 & 255) as u8 }
                })
                .collect();
            if size != 0.0 && out.len() as f64 >= size {
                let n = size as i64;
                return if n < 0 { Some(out[..(out.len() as i64 + n).max(0) as usize].to_vec()) } else { Some(out[..n as usize].to_vec()) };
            }
            return if out.is_empty() { None } else { Some(out) };
        }
        i += 2;
    }
    None
}

// ---- DWG ----

const SENTINEL: [u8; 16] = [0x1F, 0x25, 0x6D, 0x07, 0xD4, 0x36, 0x28, 0x28, 0x9D, 0x57, 0xCA, 0x3F, 0x9D, 0x44, 0x10, 0x2B];

/// `{ kind: 'bmp' | 'png' | 'wmf', bytes }`.
#[derive(Clone, Debug, PartialEq)]
pub struct DwgPreview {
    pub kind: &'static str,
    pub bytes: Vec<u8>,
}

fn rd32(b: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(p..p.checked_add(4)?)?.try_into().ok()?))
}

/// `readDwgPreview(bytes)`: the picture in a DWG's preview section (R2000 and later except R2007, whose pages are encoded:
/// None). The entries are read in order, so another program's file reads too.
pub fn read_dwg_preview(bytes: &[u8]) -> Option<DwgPreview> {
    let n = bytes.len();
    let at = (0..n).take_while(|i| i + 16 < n).find(|&i| bytes[i..i + 16] == SENTINEL)?;
    let mut p = at + 16 + 4;
    let count = *bytes.get(p)?;
    p += 1;
    if count == 0 || count > 8 {
        return None;
    }
    let mut ent: Vec<(u8, u32, u32)> = Vec::new();
    for _ in 0..count {
        let code = *bytes.get(p)?;
        ent.push((code, rd32(bytes, p + 1)?, rd32(bytes, p + 5)?));
        p += 9;
    }
    let mut q = p;
    let mut found: Option<DwgPreview> = None;
    for (code, _start, size) in ent {
        let size = size as usize;
        if q + size > n {
            return None;
        }
        let kind = match code {
            2 => Some("bmp"),
            3 => Some("wmf"),
            6 => Some("png"),
            _ => None,
        };
        if let (Some(kind), None) = (kind, &found) {
            found = Some(DwgPreview { kind, bytes: bytes[q..q + size].to_vec() });
        }
        q += size;
    }
    found
}

/// `toImage(preview)`: `(type, bytes)` of what a page can show (a DIB gets its file header).
pub fn to_image(pv: Option<&DwgPreview>) -> Option<(&'static str, Vec<u8>)> {
    let pv = pv.filter(|p| !p.bytes.is_empty())?;
    if pv.kind == "png" {
        return Some(("image/png", pv.bytes.clone()));
    }
    if pv.kind != "bmp" {
        return None;
    }
    let d = &pv.bytes;
    let hdr = rd32(d, 0)? as usize;
    if !(12..=124).contains(&hdr) {
        return None;
    }
    let bpp = u32::from(u16::from_le_bytes(d.get(14..16)?.try_into().ok()?));
    let used = if hdr >= 36 { rd32(d, 32)? } else { 0 };
    let pal = if bpp <= 8 { u64::from(if used != 0 { used } else { 1u32 << bpp }) * 4 } else { 0 };
    let mut out = vec![0u8; 14 + d.len()];
    out[0] = 0x42;
    out[1] = 0x4D;
    let total = out.len() as i64;
    out[2..6].copy_from_slice(&u32w(total).to_le_bytes());
    out[10..14].copy_from_slice(&u32w(14 + hdr as i64 + pal as i64).to_le_bytes());
    out[14..].copy_from_slice(d);
    Some(("image/bmp", out))
}

/// `previewOfFile(bytes, name)`: the picture of a file's bytes, whichever kind of drawing: DWG, or DXF text (a binary DXF: not
/// read).
pub fn preview_of_file(bytes: &[u8], name: &str) -> Option<(&'static str, Vec<u8>)> {
    if bytes.len() < 16 {
        return None;
    }
    let is_dxf = name.len() >= 4 && name.get(name.len() - 4..).is_some_and(|t| t.eq_ignore_ascii_case(".dxf"));
    if is_dxf || matches!(bytes[0], 0x20 | 0x30 | 0x0D | 0x0A) {
        let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        let text = String::from_utf8_lossy(body);
        let dib = read_dxf_thumbnail(&text)?;
        return to_image(Some(&DwgPreview { kind: "bmp", bytes: dib }));
    }
    to_image(read_dwg_preview(bytes).as_ref())
}
