//! shapes-shelf-nametag.js (0.15 MW.751) — a name and a logo on the Name tag starter model: the parts that stand on
//! their own. A logo file is untrusted: its size, its picture size and its point count are limited.
//!
//! Ported: `sniffLogo`, `isWhite`, `tagLayout`, `darkRuns` (the dark pixels of a picture as rectangles, with
//! `toGrey` and `otsu` of raster/image.js and the PNG / JPEG signature and size readers of raster/png.js and
//! raster/jpeg.js it stands on) and the limits. Errors are the codes `"logo.<code>"` the JS throws.
//!
//! Not ported (they stand on code that is not reachable from this crate): `checkExpansion` and `svgLogo` (the SVG
//! reader `svgread.js`, in `cc-io-cad`), `imageLogo` and `readLogo` (the PNG / JPEG decoders of `raster/`), and
//! `logoCross` and `tagPieces` (cc-manifold's CrossSection and `text3d.js`; they have no JS oracle in this tree
//! because the manifold wasm is not installed here).

use cc_m3d::js::round;

pub const MAX_SVG: usize = 1024 * 1024;
pub const MAX_IMAGE: usize = 8 * 1024 * 1024;
pub const MAX_IMAGE_PIXELS: f64 = 25e6;
pub const MAX_POINTS: usize = 20000;
const TRACE_SIDE: f64 = 400.0;
const MAX_RUNS: usize = 30000;
pub const MAX_WIDTH: f64 = 0.5;
/// The plate's own size: width, height, thickness (`PLATE`).
pub const PLATE: (f64, f64, f64) = (0.09, 0.05, 0.003);
pub const MARGIN: f64 = 0.006;
pub const GAP: f64 = 0.004;

/// `err(k)`: the error text `logo.<k>`.
pub fn err(k: &str) -> String {
    format!("logo.{k}")
}

/// A decoded picture: `channels` 1 (grey) or 3 (RGB), 8 bits, interleaved.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub channels: usize,
    pub data: Vec<u8>,
}

/// `isPng(bytes)`.
pub fn is_png(b: &[u8]) -> bool {
    const SIG: [u8; 8] = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    b.len() > 24 && SIG.iter().enumerate().all(|(i, v)| b.get(i) == Some(v))
}
/// `isJpeg(bytes)`.
pub fn is_jpeg(b: &[u8]) -> bool {
    b.len() > 4 && b.first() == Some(&0xff) && b.get(1) == Some(&0xd8)
}
/// `pngSize(bytes)` → `(w, h)`.
pub fn png_size(b: &[u8]) -> Option<(u32, u32)> {
    if !is_png(b) {
        return None;
    }
    let be = |o: usize| -> Option<u32> { Some(u32::from_be_bytes([*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)?, *b.get(o + 3)?])) };
    let (w, h) = (be(16)?, be(20)?);
    if w > 0 && h > 0 { Some((w, h)) } else { None }
}
/// What `jpegSize` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct JpegSize {
    pub w: u32,
    pub h: u32,
    pub components: u32,
    pub progressive: bool,
}
/// `jpegSize(bytes)`: the first start-of-frame marker's size.
pub fn jpeg_size(b: &[u8]) -> Option<JpegSize> {
    if !is_jpeg(b) {
        return None;
    }
    let at = |i: usize| -> u32 { u32::from(b.get(i).copied().unwrap_or(0)) };
    let mut i = 2usize;
    while i + 9 < b.len() {
        if at(i) != 0xff {
            return None;
        }
        let m = at(i + 1);
        if m == 0xff {
            i += 1;
            continue;
        }
        if m == 0xd8 || (0xd0..=0xd7).contains(&m) || m == 0x01 {
            i += 2;
            continue;
        }
        let len = ((at(i + 2)) << 8) | at(i + 3);
        if (0xc0..=0xcf).contains(&m) && m != 0xc4 && m != 0xc8 && m != 0xcc {
            return Some(JpegSize {
                h: (at(i + 5) << 8) | at(i + 6),
                w: (at(i + 7) << 8) | at(i + 8),
                components: at(i + 9),
                progressive: m == 0xc2,
            });
        }
        if m == 0xda || len < 2 {
            return None;
        }
        i += 2 + len as usize;
    }
    None
}

/// `sniffLogo(bytes)`: `"png"`, `"jpeg"`, `"svg"` or none.
pub fn sniff_logo(bytes: &[u8]) -> Option<&'static str> {
    if is_png(bytes) {
        return Some("png");
    }
    if is_jpeg(bytes) {
        return Some("jpeg");
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).into_owned();
    let t = head.trim_start_matches('\u{feff}');
    let t = t.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if !t.starts_with('<') {
        return None;
    }
    let low = head.to_ascii_lowercase();
    // /<(?:[\w.-]+:)?svg[\s>]|<!DOCTYPE\s+svg|<\?xml/i
    let mut found = low.contains("<?xml");
    let b = low.as_bytes();
    let mut i = 0;
    while !found && i < b.len() {
        if b[i] == b'<' {
            let mut j = i + 1;
            // an optional namespace prefix [\w.-]+:
            let mut k = j;
            while k < b.len() && (b[k].is_ascii_alphanumeric() || b[k] == b'_' || b[k] == b'.' || b[k] == b'-') {
                k += 1;
            }
            if k > j && b.get(k) == Some(&b':') {
                j = k + 1;
            }
            if low[j..].starts_with("svg") && b.get(j + 3).is_some_and(|c| c.is_ascii_whitespace() || *c == b'>') {
                found = true;
            }
            if low[i..].starts_with("<!doctype") {
                let r = &low[i + 9..];
                let rt = r.trim_start();
                if rt.len() < r.len() && rt.starts_with("svg") {
                    found = true;
                }
            }
        }
        i += 1;
    }
    if found { Some("svg") } else { None }
}

/// `isWhite(c)`: a `#rrggbb` fill that is white enough to cut out of what lies under it.
pub fn is_white(c: &str) -> bool {
    // parseInt(c.slice(1), 16): the leading hex digits (NaN → 0 in the shifts); more than eight digits do not occur
    let digits: String = c.chars().skip(1).take_while(|ch| ch.is_ascii_hexdigit()).take(8).collect();
    let n = u32::from_str_radix(&digits, 16).unwrap_or(0);
    0.299 * f64::from(n >> 16) + 0.587 * f64::from((n >> 8) & 255) + 0.114 * f64::from(n & 255) > 240.0
}

/// The size of a box `(w, h)` (`nameBox`, `logoBox`).
pub type BoxWH = (f64, f64);
/// What `tagLayout` returns: the plate and where the lower-left corners go.
#[derive(Clone, Debug, PartialEq)]
pub struct TagLayout {
    pub w: f64,
    pub h: f64,
    pub name: [f64; 2],
    pub logo: [f64; 2],
}
/// `tagLayout(nameBox, logoBox, side)`.
pub fn tag_layout(name: Option<BoxWH>, logo: Option<BoxWH>, side: &str) -> TagLayout {
    let n = name.unwrap_or((0.0, 0.0));
    let l = logo.unwrap_or((0.0, 0.0));
    let both = name.is_some() && logo.is_some();
    let above = both && side == "above";
    let cw = if above { n.0.max(l.0) } else { n.0 + l.0 + if both { GAP } else { 0.0 } };
    let ch = if above { n.1 + l.1 + GAP } else { n.1.max(l.1) };
    let w = PLATE.0.max(cw + 2.0 * MARGIN);
    let h = PLATE.1.max(ch + 2.0 * MARGIN);
    if above {
        return TagLayout { w, h, name: [-n.0 / 2.0, -ch / 2.0], logo: [-l.0 / 2.0, ch / 2.0 - l.1] };
    }
    let logo_left = both && side != "right";
    let x = -cw / 2.0;
    TagLayout {
        w,
        h,
        name: [if logo_left { x + l.0 + GAP } else { x }, -n.1 / 2.0],
        logo: [if both && !logo_left { x + n.0 + GAP } else { x }, -l.1 / 2.0],
    }
}

/// `toGrey(img)`: grey values (a grey picture as it is).
pub fn to_grey(img: &Image) -> Vec<u8> {
    if img.channels == 1 {
        return img.data.clone();
    }
    let n = img.w * img.h;
    (0..n)
        .map(|i| {
            let o = i * 3;
            let g = |k: usize| u32::from(img.data.get(o + k).copied().unwrap_or(0));
            ((g(0) * 77 + g(1) * 151 + g(2) * 28) >> 8) as u8
        })
        .collect()
}

/// `otsu(grey)`: the level at or under which a pixel is ink.
pub fn otsu(data: &[u8]) -> i32 {
    let mut hist = [0.0f64; 256];
    for d in data {
        hist[*d as usize] += 1.0;
    }
    let total = data.len() as f64;
    let mut sum = 0.0;
    for (t, h) in hist.iter().enumerate() {
        sum += t as f64 * h;
    }
    let (mut w_b, mut sum_b, mut best, mut level) = (0.0f64, 0.0f64, 0.0f64, 127i32);
    for (t, h) in hist.iter().enumerate() {
        w_b += h;
        if w_b == 0.0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0.0 {
            break;
        }
        sum_b += t as f64 * h;
        let (m_b, m_f) = (sum_b / w_b, (sum - sum_b) / w_f);
        let between = w_b * w_f * (m_b - m_f) * (m_b - m_f);
        if between > best {
            best = between;
            level = t as i32;
        }
    }
    level
}

/// One rectangle of dark pixels, corners lower-left first, counter-clockwise (y up).
pub type Rect = [[f64; 2]; 4];

/// The dark pixels of a picture as rectangles (y up): equal runs of rows that follow each other are one rectangle
/// (`darkRuns`). `Err("logo.detail")` past 30000 runs.
pub fn dark_runs(img: &Image) -> Result<Vec<Rect>, String> {
    let f = 1usize.max((img.w.max(img.h) as f64 / TRACE_SIDE).ceil() as usize);
    let g = to_grey(img);
    let (w, h) = (img.w.div_ceil(f), img.h.div_ceil(f));
    let mut data = vec![0u8; w * h];
    let (mut lo, mut hi) = (255i32, 0i32);
    for y in 0..h {
        for x in 0..w {
            let (mut s, mut n) = (0.0f64, 0.0f64);
            for j in (y * f)..img.h.min((y + 1) * f) {
                for i in (x * f)..img.w.min((x + 1) * f) {
                    s += f64::from(g.get(j * img.w + i).copied().unwrap_or(0));
                    n += 1.0;
                }
            }
            let v = round(s / n) as i32;
            data[y * w + x] = v.clamp(0, 255) as u8;
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    let level = if hi - lo < 16 { if hi < 128 { 255 } else { -1 } } else { otsu(&data) };
    let mut rects: Vec<Rect> = Vec::new();
    // open runs in insertion order: (x0, x1, y0)
    let mut open: Vec<(usize, usize, usize)> = Vec::new();
    for y in 0..=h {
        let mut next: Vec<(usize, usize, usize)> = Vec::new();
        let mut x = 0usize;
        while y < h && x < w {
            if i32::from(data[y * w + x]) > level {
                x += 1;
                continue;
            }
            let mut e = x + 1;
            while e < w && i32::from(data[y * w + e]) <= level {
                e += 1;
            }
            let prev = open.iter().position(|r| r.0 == x && r.1 == e);
            match prev {
                Some(p) => {
                    let r = open.remove(p);
                    next.push(r);
                }
                None => next.push((x, e, y)),
            }
            x = e;
        }
        for r in &open {
            let hh = h as f64;
            rects.push([
                [r.0 as f64, hh - y as f64],
                [r.1 as f64, hh - y as f64],
                [r.1 as f64, hh - r.2 as f64],
                [r.0 as f64, hh - r.2 as f64],
            ]);
        }
        if rects.len() + next.len() > MAX_RUNS {
            return Err(err("detail"));
        }
        open = next;
    }
    Ok(rects)
}
