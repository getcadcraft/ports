//! cvt2d/cdr.js (0.17.0): CorelDRAW 9 (.cdr, a RIFF "CDR9" file) drawn as curves, rectangles and ellipses with solid or averaged-gradient
//! fills and outlines. The chunk tree (also the zlib-compressed "cmpr" form, whose size fields index a table of sizes), the object
//! records (`loda`), the fills (`fild`), the outlines (`outl`) and the transforms (`trfd`) are read as the JS reads them.
//!
//!   [`read_cdr`] bytes → [`CdrResult`] `{ svg, notes, stats, empty }`, or the JS's error text
//!
//! Differences: the JS inflates through the platform's `DecompressionStream`, whose errors have an empty message (so does the error
//! here) except "Trailing junk found after the end of the compressed stream"; when a stream is cut short the platform has given out
//! a block-sized part of the text, this reader gives all it could decode, and a block of more than 128 MiB is as "too large" as the
//! JS's 512 MiB (an out-of-memory guard for hostile input).

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]
#![allow(clippy::too_many_lines, clippy::indexing_slicing)]

use crate::cvt_svg::{Attrs, Canvas};
use cc_cad::js;
use std::collections::HashMap;

const MAX_BLOCK: usize = 128 * 1024 * 1024;

/// `stats`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CdrStats {
    pub pages: u64,
    pub layers: u64,
    pub curves: u64,
    pub rects: u64,
    pub ellipses: u64,
    pub skipped: u64,
    pub gradients: u64,
}

/// `{ svg, notes, stats, empty }`.
#[derive(Debug, Clone)]
pub struct CdrResult {
    pub svg: String,
    pub notes: Vec<String>,
    pub stats: CdrStats,
    pub empty: bool,
}

/// `b[o]` (`undefined` reads as 0 in the JS's bit arithmetic).
fn byte(b: &[u8], o: usize) -> u32 {
    u32::from(b.get(o).copied().unwrap_or(0))
}
/// `u32(b, o)`.
pub fn u32le(b: &[u8], o: usize) -> u32 {
    byte(b, o) | (byte(b, o.wrapping_add(1)) << 8) | (byte(b, o.wrapping_add(2)) << 16) | (byte(b, o.wrapping_add(3)) << 24)
}
/// `i32(b, o)`.
pub fn i32le(b: &[u8], o: usize) -> i32 {
    u32le(b, o) as i32
}
/// `f64(b, o)`: 0 when the eight bytes are not there (the JS throws; callers check the length first).
fn f64le(b: &[u8], o: usize) -> f64 {
    let mut a = [0u8; 8];
    for (i, x) in a.iter_mut().enumerate() {
        *x = b.get(o.wrapping_add(i)).copied().unwrap_or(0);
    }
    f64::from_le_bytes(a)
}
/// `tag(b, o)`: four Latin-1 characters.
pub fn tag(b: &[u8], o: usize) -> String {
    (0..4).map(|i| char::from(u8::try_from(byte(b, o.wrapping_add(i))).unwrap_or(0))).collect()
}
/// `hex(r, g, b)`.
pub fn hex(r: u32, g: u32, b: u32) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// `zlibInflate(data, want)`: a zlib stream inflated; bytes after its end, or a stream that fails, are an error unless `want` bytes
/// were out by then.
pub fn zlib_inflate(data: &[u8], want: u32) -> Result<Vec<u8>, String> {
    use miniz_oxide::inflate::TINFLStatus;
    use miniz_oxide::inflate::core::{DecompressorOxide, decompress, inflate_flags};
    let mut st = DecompressorOxide::new();
    let mut out: Vec<u8> = vec![0; 64 * 1024];
    let (mut pin, mut pout) = (0usize, 0usize);
    let mut err: Option<String> = None;
    loop {
        let input = data.get(pin..).unwrap_or(&[]);
        let flags = inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF | inflate_flags::TINFL_FLAG_PARSE_ZLIB_HEADER;
        let (status, ui, uo) = decompress(&mut st, input, &mut out, pout, flags);
        pin = pin.saturating_add(ui);
        pout = pout.saturating_add(uo);
        if pout > MAX_BLOCK {
            err = Some("CDR block too large".to_string());
            break;
        }
        match status {
            TINFLStatus::Done => {
                if pin < data.len() {
                    err = Some("Trailing junk found after the end of the compressed stream".to_string());
                }
                break;
            }
            TINFLStatus::HasMoreOutput => {
                let grow = out.len().saturating_mul(2).min(MAX_BLOCK.saturating_add(1));
                if grow <= out.len() {
                    err = Some("CDR block too large".to_string());
                    break;
                }
                out.resize(grow, 0);
            }
            _ => {
                err = Some(String::new());
                break;
            }
        }
    }
    out.truncate(pout);
    match err {
        Some(e) if !(want > 0 && out.len() >= want as usize) => Err(e),
        _ => Ok(out),
    }
}

/// A chunk of the tree: `{ id, type?, payload?, kids? }`.
#[derive(Debug, Default)]
pub struct Chunk<'a> {
    pub id: String,
    pub ty: String,
    pub payload: &'a [u8],
    pub is_list: bool,
    pub kids: Vec<Chunk<'a>>,
}

/// `parseChunks(d, o, end, tab, depth)`.
pub fn parse_chunks<'a>(d: &'a [u8], mut o: usize, end: usize, tab: Option<&[u32]>, depth: usize) -> Vec<Chunk<'a>> {
    let mut out = Vec::new();
    while o.saturating_add(8) <= end {
        let id = tag(d, o);
        let mut n = u32le(d, o.saturating_add(4)) as usize;
        if let Some(t) = tab {
            match t.get(n) {
                Some(&v) => n = v as usize,
                None => break,
            }
        }
        let stop = o.saturating_add(8).saturating_add(n);
        if tab.is_none() && stop > end.saturating_add(1) {
            break;
        }
        if id == "LIST" || id == "RIFF" {
            let ty = tag(d, o.saturating_add(8));
            let kids = if depth > 12 { Vec::new() } else { parse_chunks(d, o.saturating_add(12), stop.min(end), tab, depth + 1) };
            out.push(Chunk { id, ty, payload: &[], is_list: true, kids });
        } else {
            let from = o.saturating_add(8).min(d.len());
            let payload = d.get(from..stop.min(d.len()).max(from)).unwrap_or(&[]);
            out.push(Chunk { id, ty: String::new(), payload, is_list: false, kids: Vec::new() });
        }
        o = stop.saturating_add(n & 1);
    }
    out
}
fn kids_of<'a, 'b>(c: &'b [Chunk<'a>], id: &str) -> Vec<&'b Chunk<'a>> {
    c.iter().filter(|k| k.id == id).collect()
}
fn lists_of<'a, 'b>(c: &'b [Chunk<'a>], ty: &str) -> Vec<&'b Chunk<'a>> {
    c.iter().filter(|k| k.id == "LIST" && k.ty == ty).collect()
}

/// `loda(p)`: `{ kind, args }`; the arguments by their type word.
pub struct Loda<'a> {
    pub kind: u32,
    pub args: HashMap<u32, &'a [u8]>,
}
/// `loda(p)`.
pub fn loda(p: &[u8]) -> Option<Loda<'_>> {
    if p.len() < 20 {
        return None;
    }
    let nargs = u32le(p, 4) as usize;
    let (oa, ta, kind) = (u32le(p, 8) as usize, u32le(p, 12) as usize, u32le(p, 16));
    if nargs > 64 || oa + nargs * 4 > p.len() || ta + nargs * 4 > p.len() {
        return None;
    }
    let offs: Vec<usize> = (0..nargs).map(|i| u32le(p, oa + i * 4) as usize).collect();
    let types: Vec<u32> = (0..nargs).map(|i| u32le(p, ta + i * 4)).collect();
    let mut args = HashMap::new();
    for i in 0..nargs {
        let o = offs[i];
        let end = offs.iter().copied().filter(|&x| x > o).fold(p.len(), usize::min);
        let from = o.min(p.len());
        args.insert(types[i], p.get(from..end.max(from)).unwrap_or(&[]));
    }
    Some(Loda { kind, args })
}

#[derive(Clone)]
enum Fill {
    None,
    Solid(String),
    Grad(String),
}

fn read_fills(doc: &Chunk<'_>) -> HashMap<u32, Fill> {
    let mut fills = HashMap::new();
    for filt in lists_of(&doc.kids, "filt") {
        for filc in lists_of(&filt.kids, "filc") {
            for f in kids_of(&filc.kids, "fild") {
                let p = f.payload;
                if p.len() < 8 {
                    continue;
                }
                let (id, kind) = (u32le(p, 0), u32le(p, 4));
                if kind == 1 && p.len() >= 19 {
                    fills.insert(id, Fill::Solid(hex(byte(p, 18), byte(p, 17), byte(p, 16))));
                } else if kind == 2 && p.len() >= 88 {
                    let n = u32le(p, 52).min(16) as usize;
                    let (mut r, mut g, mut b, mut k) = (0u32, 0u32, 0u32, 0u32);
                    let mut i = 0;
                    while i < n && 56 + i * 16 + 12 <= p.len() {
                        let o = 56 + i * 16 + 8;
                        b += byte(p, o);
                        g += byte(p, o + 1);
                        r += byte(p, o + 2);
                        k += 1;
                        i += 1;
                    }
                    if k > 0 {
                        let avg = |s: u32| js::round(f64::from(s) / f64::from(k)) as u32;
                        fills.insert(id, Fill::Grad(hex(avg(r), avg(g), avg(b))));
                    }
                } else {
                    fills.insert(id, Fill::None);
                }
            }
        }
    }
    fills
}

fn read_outlines(doc: &Chunk<'_>) -> HashMap<u32, (u32, String)> {
    let mut o = HashMap::new();
    for ot in lists_of(&doc.kids, "otlt") {
        for f in kids_of(&ot.kids, "outl") {
            let p = f.payload;
            if p.len() < 88 {
                continue;
            }
            o.insert(u32le(p, 0), (u32le(p, 12), hex(byte(p, 86), byte(p, 85), byte(p, 84))));
        }
    }
    o
}

type M = [f64; 6];
fn xf(m: &M, x: f64, y: f64) -> [f64; 2] {
    [m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5]]
}
fn ns(x: f64) -> String {
    js::num_to_string(x)
}
fn pair(p: [f64; 2]) -> String {
    format!("{} {}", ns(p[0]), ns(p[1]))
}

/// `curvePath(g, m)`: the path text and whether any sub-path was closed.
pub fn curve_path(g: &[u8], m: &M) -> Option<(String, bool)> {
    let n = (byte(g, 0) | (byte(g, 1) << 8)) as usize;
    if n == 0 || 4 + n * 9 > g.len() {
        return None;
    }
    let pts: Vec<[f64; 2]> = (0..n).map(|i| [f64::from(i32le(g, 4 + i * 8)), f64::from(i32le(g, 8 + i * 8))]).collect();
    let mut d = String::new();
    let mut ctrl: Vec<[f64; 2]> = Vec::new();
    let mut filled = false;
    for (i, q) in pts.iter().enumerate() {
        let t = byte(g, 4 + n * 8 + i);
        let k = t & 0xc0;
        let p = xf(m, q[0], q[1]);
        if k == 0 {
            d.push('M');
            d.push_str(&pair(p));
            ctrl.clear();
        } else if k == 0x40 {
            d.push('L');
            d.push_str(&pair(p));
            ctrl.clear();
        } else if k == 0xc0 {
            ctrl.push(p);
        } else {
            match (ctrl.first(), ctrl.get(1)) {
                (Some(a), Some(b)) => d.push_str(&format!("C{} {} {}", pair(*a), pair(*b), pair(p))),
                _ => {
                    d.push('L');
                    d.push_str(&pair(p));
                }
            }
            ctrl.clear();
        }
        if t & 0x08 != 0 {
            d.push('Z');
            filled = true;
        }
    }
    Some((d, filled))
}

const K: f64 = 0.552_284_749_8;

/// `ellipsePath(w, h, m)`.
pub fn ellipse_path(w: f64, h: f64, m: &M) -> String {
    let (a, b) = (w / 2.0, h / 2.0);
    let (cx, cy) = (a, b);
    let t = |x: f64, y: f64| pair(xf(m, x, y));
    format!(
        "M{}C{} {} {}C{} {} {}C{} {} {}C{} {} {}Z",
        t(cx + a, cy),
        t(cx + a, cy + K * b),
        t(cx + K * a, cy + b),
        t(cx, cy + b),
        t(cx - K * a, cy + b),
        t(cx - a, cy + K * b),
        t(cx - a, cy),
        t(cx - a, cy - K * b),
        t(cx - K * a, cy - b),
        t(cx, cy - b),
        t(cx + K * a, cy - b),
        t(cx + a, cy - K * b),
        t(cx + a, cy)
    )
}

/// `rectPath(w, h, r, m)`.
pub fn rect_path(w: f64, h: f64, r: &[f64], m: &M) -> String {
    let t = |x: f64, y: f64| pair(xf(m, x, y));
    let rr = js::min(js::min(js::max_of(r.iter().copied().chain(std::iter::once(0.0))), w / 2.0), h / 2.0);
    if rr.is_nan() || rr <= 0.0 {
        return format!("M{}L{}L{}L{}Z", t(0.0, 0.0), t(w, 0.0), t(w, h), t(0.0, h));
    }
    let k = K * rr;
    format!(
        "M{}L{}C{} {} {}L{}C{} {} {}L{}C{} {} {}L{}C{} {} {}Z",
        t(rr, 0.0),
        t(w - rr, 0.0),
        t(w - rr + k, 0.0),
        t(w, rr - k),
        t(w, rr),
        t(w, h - rr),
        t(w, h - rr + k),
        t(w - rr + k, h),
        t(w - rr, h),
        t(rr, h),
        t(rr - k, h),
        t(0.0, h - rr + k),
        t(0.0, h - rr),
        t(0.0, rr),
        t(0.0, rr - k),
        t(rr - k, 0.0),
        t(rr, 0.0)
    )
}

/// `readCdr(bytes)`.
pub fn read_cdr(u: &[u8]) -> Result<CdrResult, String> {
    if u.len() < 16 || tag(u, 0) != "RIFF" {
        if byte(u, 0) == 0x50 && byte(u, 1) == 0x4b {
            return Err("This CorelDRAW file is a zip package (CorelDRAW X4 or newer); only CorelDRAW 9 RIFF files are read.".into());
        }
        return Err("Not a CorelDRAW RIFF file".into());
    }
    if !tag(u, 8).starts_with("CDR") {
        return Err(format!("Not a CorelDRAW file (RIFF type {})", tag(u, 8)));
    }
    let version = if u.len() > 20 { byte(u, 20) | (byte(u, 21) << 8) } else { 0 };
    let root = parse_chunks(u, 12, u.len(), None, 0);
    let cm = root.iter().any(|c| c.id == "LIST" && c.ty == "cmpr");
    let inflated: Vec<u8>;
    let tabv: Vec<u32>;
    let compressed_tree: Vec<Chunk<'_>>;
    let tree: &[Chunk<'_>] = if cm {
        let mut at: Option<usize> = None;
        let mut o = 12usize;
        while o.saturating_add(12) <= u.len() {
            let n = u32le(u, o + 4) as usize;
            if tag(u, o) == "LIST" && tag(u, o + 8) == "cmpr" {
                at = Some(o + 12);
                break;
            }
            o = o.saturating_add(8).saturating_add(n).saturating_add(n & 1);
        }
        let Some(at) = at else { return Err("Damaged CorelDRAW file (compressed block missing)".into()) };
        let (cs, us, cs2, us2) = (u32le(u, at) as usize, u32le(u, at + 4), u32le(u, at + 8) as usize, u32le(u, at + 12));
        let z = at + 16 + 8;
        if tag(u, at + 16) != "CPng" || z + cs >= u.len() {
            return Err("Unknown CorelDRAW compression block".into());
        }
        inflated = zlib_inflate(u.get(z..z + cs).unwrap_or(&[]), us)?;
        let hi = u.len().min(z + cs + cs2);
        let t = zlib_inflate(u.get(z + cs..hi.max(z + cs)).unwrap_or(&[]), us2)?;
        tabv = t.as_chunks::<4>().0.iter().map(|c| u32le(c, 0)).collect();
        compressed_tree = parse_chunks(&inflated, 0, inflated.len(), Some(&tabv), 0);
        &compressed_tree
    } else {
        &root
    };
    let holder: &[Chunk<'_>] = match tree {
        [one] if one.id == "RIFF" => &one.kids,
        _ => tree,
    };
    let Some(doc) = lists_of(holder, "doc ").first().copied() else { return Err("No document chunk found in this CorelDRAW file".into()) };
    let fills = read_fills(doc);
    let outs = read_outlines(doc);
    let page_w = kids_of(&doc.kids, "mcfg").first().filter(|c| c.payload.len() >= 12).map_or(0, |c| u32le(c.payload, 8));
    let mut cv = Canvas::new(0.0001);
    let mut stats = CdrStats::default();
    let mut skipped_kinds: Vec<(u32, u64)> = Vec::new();
    let mut x_off = 0.0f64;
    for page in lists_of(holder, "page") {
        let Some(gobj) = lists_of(&page.kids, "gobj").first().copied() else { continue };
        let mut any = false;
        let layrs = lists_of(&gobj.kids, "layr");
        for lj in (0..layrs.len()).rev() {
            let layr = layrs[lj];
            let li = lj + 1;
            let lg = lists_of(&layr.kids, "lgob").first().copied();
            let ld = lg.and_then(|lg| kids_of(&lg.kids, "loda").first().and_then(|c| loda(c.payload)));
            let mut name = String::new();
            if let Some(na) = ld.as_ref().and_then(|l| l.args.get(&1000)) {
                let s = encoding_rs::WINDOWS_1252.decode_without_bom_handling(na).0.into_owned();
                let s = s.split('\0').next().unwrap_or("");
                name = js::trim(s).to_string();
            }
            let objs = lists_of(&layr.kids, "obj ");
            if objs.is_empty() {
                continue;
            }
            if name.is_empty() {
                name = format!("Layer {li}");
            }
            let mut layer_used = false;
            for ob in objs {
                let olg = lists_of(&ob.kids, "lgob").first().copied();
                let od = olg.and_then(|l| kids_of(&l.kids, "loda").first().and_then(|c| loda(c.payload)));
                let Some(od) = od else { continue };
                let trfl =
                    lists_of(&ob.kids, "trfl").first().copied().or_else(|| olg.and_then(|l| lists_of(&l.kids, "trfl").first().copied()));
                let trfd = trfl.and_then(|t| kids_of(&t.kids, "trfd").first().copied());
                let mut m: M = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
                if let Some(t) = trfd.filter(|t| t.payload.len() >= 80) {
                    let p = t.payload;
                    let c: M = [f64le(p, 32), f64le(p, 40), f64le(p, 48), f64le(p, 56), f64le(p, 64), f64le(p, 72)];
                    if c.iter().all(|x| x.is_finite()) {
                        m = c;
                    }
                }
                m[2] += x_off;
                let fa = od.args.get(&0x14).copied();
                let oa = od.args.get(&0x1e).copied();
                let g = od.args.get(&0x0a).copied();
                let mut fill: Option<String> = None;
                if let Some(fa) = fa.filter(|a| a.len() >= 4) {
                    match fills.get(&u32le(fa, 0)) {
                        Some(Fill::Solid(h)) => fill = Some(h.clone()),
                        Some(Fill::Grad(h)) => {
                            fill = Some(h.clone());
                            stats.gradients += 1;
                        }
                        _ => {}
                    }
                }
                let ol = oa.filter(|a| a.len() >= 4).and_then(|a| outs.get(&u32le(a, 0)));
                let stroke = ol.filter(|o| o.0 > 0).map(|o| o.1.clone());
                let mut d: Option<String> = None;
                if let (3, Some(g)) = (od.kind, g) {
                    if let Some((p, _)) = curve_path(g, &m) {
                        d = Some(p);
                        stats.curves += 1;
                    }
                } else if let (1, Some(g)) = (od.kind, g.filter(|g| g.len() >= 8)) {
                    let r: Vec<f64> =
                        [8usize, 12, 16].iter().map(|&o| if g.len() >= o + 4 { f64::from(u32le(g, o)) } else { 0.0 }).collect();
                    d = Some(rect_path(f64::from(u32le(g, 0)), f64::from(u32le(g, 4)), &r, &m));
                    stats.rects += 1;
                } else if let (2, Some(g)) = (od.kind, g.filter(|g| g.len() >= 8)) {
                    d = Some(ellipse_path(f64::from(u32le(g, 0)), f64::from(u32le(g, 4)), &m));
                    stats.ellipses += 1;
                } else {
                    stats.skipped += 1;
                    match skipped_kinds.iter_mut().find(|e| e.0 == od.kind) {
                        Some(e) => e.1 += 1,
                        None => skipped_kinds.push((od.kind, 1)),
                    }
                    continue;
                }
                let Some(d) = d else {
                    stats.skipped += 1;
                    continue;
                };
                if fill.is_none() && stroke.is_none() {
                    continue;
                }
                cv.path(&name, &d, &Attrs { stroke, fill, rule: Some("evenodd".into()) });
                layer_used = true;
                any = true;
            }
            if layer_used {
                stats.layers += 1;
            }
        }
        if any {
            stats.pages += 1;
            x_off += (if page_w > 0 { f64::from(page_w) } else { 3_000_000.0 }) + 200_000.0;
        }
    }
    let mut notes = Vec::new();
    if stats.gradients > 0 {
        notes.push(format!("{} gradient fill(s) shown as one average color.", stats.gradients));
    }
    if stats.skipped > 0 {
        let kinds: Vec<String> = skipped_kinds.iter().map(|e| e.0.to_string()).collect();
        notes.push(format!(
            "{} object(s) of kinds not read ({}; bitmaps, text and blends are not read) skipped.",
            stats.skipped,
            kinds.join(", ")
        ));
    }
    let ver = if version > 0 { js::to_fixed(f64::from(version) / 100.0, 0) } else { "9".to_string() };
    notes.push(format!(
        "CorelDRAW {ver} file: curves, rectangles and ellipses with colors; no text, bitmaps, effects, dashes or gradient directions."
    ));
    Ok(CdrResult { svg: cv.to_svg(), notes, stats, empty: cv.empty() })
}
