//! meshimport.js (0.17.0), the parts `mesh_import.rs` did not have: the PLY reader (`readPly`, MW.941), the 3MF colour and see-through
//! layer (MW.1540 / MW.1761: `resources3mf`, `prop3mf`, `propAlpha`, `objectAlpha`, `packColours`, `meshColourRuns`, `meshSeeThrough`)
//! and `ownColour` (MW.1549). `mesh_import::read_3mf` calls the resource and property helpers while it walks the file.
//!
//! One difference from the JS: a PLY property type named like an `Object.prototype` member (`constructor`, `toString`, …) is looked
//! up as a plain object key in the JS and then crashes it with a TypeError; here such a name is an unknown type, so the file is
//! refused with `mesh.err.ply_bad`.

use crate::mesh_import::{MAX_TRIS, MeshData, MeshError};
use crate::{js, jv};
use serde_json::Value;
use std::collections::HashMap;

/// As many colours as a part file keeps (`readImportStyles`).
pub const MAX_3MF_COLORS: usize = 4096;
/// The lowest see-through a body can be drawn with (bodies.js `OPACITY_MIN`).
pub const ALPHA_MIN_3MF: f64 = 0.1;
/// A part keeps at most 500 entries of body display (bodies.js `readBodyInfo`).
pub const SEE_BODIES_MAX: usize = 400;

// ---- PLY ------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum Ty {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}
impl Ty {
    fn of(name: &str) -> Option<Ty> {
        Some(match name {
            "char" | "int8" => Ty::I8,
            "uchar" | "uint8" => Ty::U8,
            "short" | "int16" => Ty::I16,
            "ushort" | "uint16" => Ty::U16,
            "int" | "int32" => Ty::I32,
            "uint" | "uint32" => Ty::U32,
            "float" | "float32" => Ty::F32,
            "double" | "float64" => Ty::F64,
            _ => return None,
        })
    }
    fn size(self) -> usize {
        match self {
            Ty::I8 | Ty::U8 => 1,
            Ty::I16 | Ty::U16 => 2,
            Ty::I32 | Ty::U32 | Ty::F32 => 4,
            Ty::F64 => 8,
        }
    }
}

struct Prop {
    list: Option<Option<Ty>>,
    ty: Option<Ty>,
    name: String,
}
struct Elem {
    name: String,
    count: f64,
    props: Vec<Prop>,
}

/// JS `\s` / `trim()` for a Latin-1 character.
fn js_ws(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}')
}
fn bad() -> MeshError {
    MeshError::key("mesh.err.ply_bad")
}

enum Src<'a> {
    Ascii { words: Vec<&'a str>, at: usize },
    Bin { b: &'a [u8], at: usize, little: bool },
}
impl Src<'_> {
    fn next(&mut self, ty: Ty) -> Result<f64, MeshError> {
        match self {
            Src::Ascii { words, at } => {
                let v = words.get(*at).map_or(f64::NAN, |w| js::str_num(w));
                *at += 1;
                if v.is_finite() { Ok(v) } else { Err(bad()) }
            }
            Src::Bin { b, at, little } => {
                let n = ty.size();
                if *at + n > b.len() {
                    return Err(bad());
                }
                let mut a = [0u8; 8];
                a[..n].copy_from_slice(&b[*at..*at + n]);
                if !*little {
                    a[..n].reverse();
                }
                *at += n;
                Ok(match ty {
                    Ty::I8 => f64::from(a[0] as i8),
                    Ty::U8 => f64::from(a[0]),
                    Ty::I16 => f64::from(i16::from_le_bytes([a[0], a[1]])),
                    Ty::U16 => f64::from(u16::from_le_bytes([a[0], a[1]])),
                    Ty::I32 => f64::from(i32::from_le_bytes([a[0], a[1], a[2], a[3]])),
                    Ty::U32 => f64::from(u32::from_le_bytes([a[0], a[1], a[2], a[3]])),
                    Ty::F32 => f64::from(f32::from_le_bytes([a[0], a[1], a[2], a[3]])),
                    Ty::F64 => f64::from_le_bytes(a),
                })
            }
        }
    }
}

/// `readPly(bytes)`: a PLY file, text or binary of either byte order: the vertex x, y, z and the faces' corner lists (a polygon is fanned).
pub fn read_ply(bytes: &[u8]) -> Result<MeshData, MeshError> {
    let head_b = &bytes[..bytes.len().min(65536)];
    // /(^|\n)end_header[ \t]*\r?\n/ : the leftmost match
    let mut end: Option<(usize, usize)> = None; // (index of the match, its length)
    'scan: for i in 0..head_b.len() {
        let cands = [if i == 0 { Some(0) } else { None }, if head_b[i] == b'\n' { Some(i + 1) } else { None }];
        for s in cands.into_iter().flatten() {
            if !head_b[s..].starts_with(b"end_header") {
                continue;
            }
            let mut j = s + 10;
            while j < head_b.len() && (head_b[j] == b' ' || head_b[j] == b'\t') {
                j += 1;
            }
            if head_b.get(j) == Some(&b'\r') {
                j += 1;
            }
            if head_b.get(j) == Some(&b'\n') {
                end = Some((i, j + 1 - i));
                break 'scan;
            }
        }
    }
    let starts_ply = head_b.starts_with(b"ply\n") || head_b.starts_with(b"ply\r\n");
    let Some((eidx, elen)) = end.filter(|_| starts_ply) else { return Err(bad()) };
    let head: String = head_b[..eidx].iter().map(|&c| c as char).collect();
    let mut format: Option<String> = None;
    let mut elements: Vec<Elem> = Vec::new();
    for line in head.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let w: Vec<&str> = line.trim_matches(js_ws).split(js_ws).filter(|s| !s.is_empty()).collect();
        let w0 = w.first().copied().unwrap_or("");
        let at = |k: usize| w.get(k).copied();
        if w0 == "format" {
            format = at(1).map(str::to_string);
        } else if w0 == "element" {
            elements.push(Elem {
                name: at(1).unwrap_or("undefined").to_string(),
                count: at(2).map_or(f64::NAN, js::str_num),
                props: Vec::new(),
            });
        } else if w0 == "property"
            && let Some(e) = elements.last_mut()
        {
            if at(1) == Some("list") {
                e.props.push(Prop {
                    list: Some(at(2).and_then(Ty::of)),
                    ty: at(3).and_then(Ty::of),
                    name: at(4).unwrap_or("undefined").to_string(),
                });
            } else {
                e.props.push(Prop { list: None, ty: at(1).and_then(Ty::of), name: at(2).unwrap_or("undefined").to_string() });
            }
        }
    }
    let fmt = format.as_deref();
    if !matches!(fmt, Some("ascii" | "binary_little_endian" | "binary_big_endian")) {
        return Err(bad());
    }
    for e in &elements {
        if !js::is_integer(e.count)
            || e.count < 0.0
            || e.count > bytes.len() as f64
            || e.props.is_empty()
            || e.props.iter().any(|p| p.ty.is_none() || matches!(p.list, Some(None)))
        {
            return Err(bad());
        }
    }
    let start = eidx + elen;
    let text: String;
    let mut src = if fmt == Some("ascii") {
        text = bytes[start..].iter().map(|&c| c as char).collect();
        Src::Ascii { words: text.split(js_ws).filter(|s| !s.is_empty()).collect(), at: 0 }
    } else {
        Src::Bin { b: bytes, at: start, little: fmt == Some("binary_little_endian") }
    };
    let mut pos: Vec<f64> = Vec::new();
    let mut idx: Vec<f64> = Vec::new();
    for e in &elements {
        for _ in 0..(e.count as usize) {
            let mut at: HashMap<&str, f64> = HashMap::new();
            let mut corners: Option<Vec<f64>> = None;
            for p in &e.props {
                let Some(ty) = p.ty else { return Err(bad()) };
                if let Some(Some(lt)) = p.list {
                    let n = src.next(lt)?;
                    if !(n >= 0.0 && n <= 1000.0) {
                        return Err(bad());
                    }
                    let mut list = Vec::with_capacity(n as usize);
                    for _ in 0..(n as usize) {
                        list.push(src.next(ty)?);
                    }
                    if p.name == "vertex_indices" || p.name == "vertex_index" {
                        corners = Some(list);
                    }
                } else {
                    at.insert(p.name.as_str(), src.next(ty)?);
                }
            }
            if e.name == "vertex" {
                let g = |k: &str| at.get(k).copied().unwrap_or(f64::NAN);
                let (x, y, z) = (g("x"), g("y"), g("z"));
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    return Err(bad());
                }
                pos.extend_from_slice(&[x, y, z]);
            } else if e.name == "face"
                && let Some(c) = corners
            {
                let mut k = 1;
                while k + 1 < c.len() {
                    idx.extend_from_slice(&[c[0], c[k], c[k + 1]]);
                    k += 1;
                }
                if idx.len() / 3 > MAX_TRIS {
                    return Err(MeshError::at("mesh.err.too_many", "max", MAX_TRIS as f64));
                }
            }
        }
    }
    if idx.is_empty() {
        return Err(MeshError::key("mesh.err.empty"));
    }
    let nv = (pos.len() / 3) as f64;
    if idx.iter().any(|&v| !js::is_integer(v) || v < 0.0 || v >= nv) {
        return Err(bad());
    }
    Ok(MeshData { positions: pos, indices: idx.iter().map(|&v| v as u32).collect(), ..MeshData::default() })
}

// ---- 3MF colours ------------------------------------------------------------------------------------------------------

/// What a triangle's property comes to: a palette index >= 0, or why it has no colour.
pub const NO_PROP: i32 = -1;
pub const BAD_PROP: i32 = -2;
pub const TEX_PROP: i32 = -3;
pub const MIX_PROP: i32 = -4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResKind {
    Colour,
    Tex,
    Mix,
}
/// One property resource: `{ kind, list: ['#rrggbb' | null], alpha: [0…1] }`.
#[derive(Clone, Debug)]
pub struct Res {
    pub kind: ResKind,
    pub list: Vec<Option<String>>,
    pub alpha: Vec<f64>,
}
/// One model part's property resources by id.
pub type Resources = HashMap<String, Res>;

fn hex_tail(s: &str, n: usize) -> Option<&str> {
    // ^\s*#([0-9a-fA-F]{6})([0-9a-fA-F]{2})?\s*$ with n hex digits after '#'
    let t = s.trim_matches(js_ws_u);
    let h = t.strip_prefix('#')?;
    (h.len() == n && h.bytes().all(|c| c.is_ascii_hexdigit())).then_some(h)
}
/// JS whitespace (a full Unicode `\s`).
fn js_ws_u(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n'
            | '\u{b}'
            | '\u{c}'
            | '\r'
            | ' '
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    ) || ('\u{2000}'..='\u{200a}').contains(&c)
}
/// `colour3mf(s)`: '#RRGGBB' or '#RRGGBBAA' (the alpha is dropped) → '#rrggbb', else None.
pub fn colour_3mf(s: Option<&str>) -> Option<String> {
    let s = s.unwrap_or("");
    let h = hex_tail(s, 6).or_else(|| hex_tail(s, 8))?;
    Some(format!("#{}", h[..6].to_ascii_lowercase()))
}
/// `alpha3mf(s)`: the alpha of '#RRGGBBAA' as 0…1; 1 when the text has none.
pub fn alpha_3mf(s: Option<&str>) -> f64 {
    match hex_tail(s.unwrap_or(""), 8) {
        Some(h) => f64::from(u8::from_str_radix(&h[6..8], 16).unwrap_or(255)) / 255.0,
        None => 1.0,
    }
}

const NAMES: [&str; 7] = ["basematerials", "colorgroup", "texture2dgroup", "compositematerials", "multiproperties", "base", "color"];

/// One RES_TAG match at `i` (a '<'): (close, name, tail start, tail end, end of the match).
fn res_tag(xml: &str, i: usize) -> Option<(bool, &'static str, usize, usize, usize)> {
    let b = xml.as_bytes();
    let mut j = i + 1;
    let close = b.get(j) == Some(&b'/');
    if close {
        j += 1;
    }
    let is_nc = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'.' || c == b'-';
    let mut starts: Vec<usize> = Vec::new();
    let mut run = 0;
    while b.get(j + run).copied().is_some_and(is_nc) {
        run += 1;
    }
    if (1..=64).contains(&run) && b.get(j + run) == Some(&b':') {
        starts.push(j + run + 1);
    }
    starts.push(j);
    for ns in starts {
        for name in NAMES {
            if !xml[ns..].starts_with(name) {
                continue;
            }
            let p0 = ns + name.len();
            let ok = xml[p0..].chars().next().is_some_and(|c| c == '/' || c == '>' || js_ws_u(c));
            if !ok {
                continue;
            }
            let mut p = p0;
            loop {
                match b.get(p) {
                    None | Some(b'<') => break,
                    Some(b'>') => return Some((close, name, p0, p, p + 1)),
                    Some(&q) if q == b'"' || q == b'\'' => {
                        let mut k = p + 1;
                        while k < b.len() && b[k] != q && b[k] != b'<' {
                            k += 1;
                        }
                        if b.get(k) == Some(&q) {
                            p = k + 1;
                        } else {
                            break;
                        }
                    }
                    Some(_) => p += 1,
                }
            }
        }
    }
    None
}

/// `resources3mf(xml)`: one model part's property resources.
pub fn resources_3mf(xml: &str) -> Resources {
    let mut store: Vec<Res> = Vec::new();
    let mut out: HashMap<String, usize> = HashMap::new();
    let mut open: Option<(&'static str, usize)> = None;
    let b = xml.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let Some((close, name, ts, te, end)) = res_tag(xml, i) else {
            i += 1;
            continue;
        };
        i = end;
        let tail = &xml[ts..te];
        if name == "base" || name == "color" {
            if !close
                && let Some((on, ri)) = open
                && on == (if name == "base" { "basematerials" } else { "colorgroup" })
            {
                let a = crate::mesh_import::attrs(tail);
                let text = crate::mesh_import::attr(&a, if name == "base" { "displaycolor" } else { "color" });
                store[ri].list.push(colour_3mf(text));
                store[ri].alpha.push(alpha_3mf(text));
            }
            continue;
        }
        if close {
            open = None;
            continue;
        }
        let a = crate::mesh_import::attrs(tail);
        let kind = match name {
            "basematerials" | "colorgroup" => ResKind::Colour,
            "texture2dgroup" => ResKind::Tex,
            _ => ResKind::Mix,
        };
        store.push(Res { kind, list: Vec::new(), alpha: Vec::new() });
        let ri = store.len() - 1;
        if let Some(id) = crate::mesh_import::attr(&a, "id") {
            out.insert(id.to_string(), ri);
        }
        open = if tail.ends_with('/') { None } else { Some((name, ri)) };
    }
    out.into_iter().map(|(k, v)| (k, store[v].clone())).collect()
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

/// `prop3mf(res, pid, ix, code)`: the colour of a resource id and entry name, as a code; `code` gives a colour text its index in the file's one palette.
pub fn prop_3mf(res: &Resources, pid: Option<&str>, ix: Option<&str>, code: &mut dyn FnMut(&str) -> i32) -> i32 {
    let (Some(pid), Some(ix)) = (pid, ix) else { return NO_PROP };
    let Some(r) = res.get(pid) else { return BAD_PROP };
    if r.kind != ResKind::Colour {
        return if r.kind == ResKind::Tex { TEX_PROP } else { MIX_PROP };
    }
    if !all_digits(ix) || js::str_num(ix) >= r.list.len() as f64 {
        return BAD_PROP;
    }
    match &r.list[js::str_num(ix) as usize] {
        Some(c) => code(c),
        None => BAD_PROP,
    }
}

/// `propAlpha(res, pid, ix)`: the alpha of the colour a resource id and entry name (1 when it names none).
pub fn prop_alpha(res: &Resources, pid: Option<&str>, ix: Option<&str>) -> f64 {
    let r = pid.and_then(|p| res.get(p));
    let ix = ix.unwrap_or("");
    match r {
        Some(r) if r.kind == ResKind::Colour && all_digits(ix) && js::str_num(ix) < r.alpha.len() as f64 => {
            r.alpha[js::str_num(ix) as usize]
        }
        _ => 1.0,
    }
}

/// One object's see-through (`objectAlpha`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjAlpha {
    pub alpha: f64,
    pub floored: bool,
    pub mixed: bool,
}
/// `objectAlpha(vs, ts, ta)`: from the alpha of each triangle (`ta`) and their areas: the alpha that covers most of the area, rounded to a
/// hundredth and raised to the floor.
pub fn object_alpha(vs: &[f64], ts: &[u32], ta: &[f64]) -> ObjAlpha {
    let mut area: Vec<(f64, f64)> = Vec::new();
    for t in 0..ta.len() {
        let a = ts[t * 3] as usize * 3;
        let b = ts[t * 3 + 1] as usize * 3;
        let c = ts[t * 3 + 2] as usize * 3;
        let (ux, uy, uz) = (vs[b] - vs[a], vs[b + 1] - vs[a + 1], vs[b + 2] - vs[a + 2]);
        let (vx, vy, vz) = (vs[c] - vs[a], vs[c + 1] - vs[a + 1], vs[c + 2] - vs[a + 2]);
        let k = js::round(ta[t] * 100.0) / 100.0;
        let h = js::hypot3(uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
        match area.iter_mut().find(|(kk, _)| *kk == k) {
            Some(e) => e.1 += h,
            None => area.push((k, h)),
        }
    }
    let (mut best, mut most) = (1.0, -1.0);
    for &(k, v) in &area {
        if v > most {
            best = k;
            most = v;
        }
    }
    ObjAlpha { alpha: js::max(ALPHA_MIN_3MF, best), floored: best < ALPHA_MIN_3MF, mixed: area.len() > 1 }
}

/// A read file's colours: the palette and each triangle's palette index (-1 = none).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Colours {
    pub p: Vec<String>,
    pub t: Vec<i32>,
}
/// One placed object's see-through (`{ tris, alpha }`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeeObj {
    pub tris: usize,
    pub alpha: f64,
}
/// `packColours` result.
#[derive(Clone, Debug, PartialEq)]
pub struct Packed {
    pub p: Vec<String>,
    pub t: Vec<i32>,
    pub painted: usize,
    pub dropped: usize,
}
/// `packColours(all, t, max)`: the file's palette cut to `max` (the most used stay) and unused entries left out; `t` is rewritten.
pub fn pack_colours(all: &[String], mut t: Vec<i32>, max: usize) -> Packed {
    let mut n = vec![0usize; all.len()];
    for &c in &t {
        if c >= 0 {
            n[c as usize] += 1;
        }
    }
    let mut used: Vec<usize> = (0..all.len()).filter(|&i| n[i] > 0).collect();
    let dropped = if used.len() > max { used.len() - (max - 1) } else { 0 };
    if dropped > 0 {
        used.sort_by(|&a, &b| n[b].cmp(&n[a]).then(a.cmp(&b)));
        used.truncate(max - 1);
        used.sort_unstable();
    }
    let mut map = vec![-1i32; all.len()];
    for (k, &i) in used.iter().enumerate() {
        map[i] = k as i32;
    }
    let mut painted = 0;
    for v in t.iter_mut() {
        *v = if *v >= 0 { map[*v as usize] } else { -1 };
        if *v >= 0 {
            painted += 1;
        }
    }
    Packed { p: used.iter().map(|&i| all[i].clone()).collect(), t, painted, dropped }
}

/// The colour runs of one body (`meshColourRuns`): `{ solids: [{ name: '', tris }], fcol: { p, r } }`.
#[derive(Clone, Debug, PartialEq)]
pub struct ColourRuns {
    pub tris: usize,
    pub p: Vec<String>,
    pub r: Vec<i64>,
}
/// `meshColourRuns(colours, fixed)`: the colours of a read file laid onto the repaired mesh. `nt`: its triangles; `from`: `fixed.from`
/// (the file's triangle each came from, -1 for one the repair made).
pub fn mesh_colour_runs(colours: Option<&Colours>, nt: usize, from: Option<&[i32]>) -> Option<ColourRuns> {
    let colours = colours?;
    if from.is_none() && colours.t.len() != nt {
        return None;
    }
    let mut pal: Vec<String> = Vec::new();
    let mut ix: HashMap<i32, i64> = HashMap::new();
    let mut r: Vec<i64> = Vec::new();
    let (mut any, mut last, mut run) = (false, -2i64, 0i64);
    for t in 0..nt {
        let at: i64 = match from {
            Some(f) => f.get(t).map_or(-1, |&v| i64::from(v)),
            None => t as i64,
        };
        let c: i32 = if at >= 0 { colours.t.get(at as usize).copied().unwrap_or(-1) } else { -1 };
        let mut k = -1i64;
        if c >= 0 {
            k = match ix.get(&c) {
                Some(&k) => k,
                None => {
                    let k = pal.len() as i64;
                    ix.insert(c, k);
                    pal.push(colours.p[c as usize].clone());
                    k
                }
            };
            any = true;
        }
        if k == last {
            run += 1;
        } else {
            if run > 0 {
                r.push(run);
                r.push(last);
            }
            last = k;
            run = 1;
        }
    }
    if run > 0 {
        r.push(run);
        r.push(last);
    }
    (any && pal.len() <= MAX_3MF_COLORS).then_some(ColourRuns { tris: nt, p: pal, r })
}

/// What `meshSeeThrough` gives: the (possibly reordered) triangles, how many each object has (None = the mesh stays one) and the alphas.
#[derive(Clone, Debug, PartialEq)]
pub struct SeeThrough {
    pub indices: Vec<u32>,
    pub from: Option<Vec<i32>>,
    pub sizes: Option<Vec<usize>>,
    pub alphas: Vec<f64>,
}
/// `meshSeeThrough(see, fixed, { max })`: see-through laid onto the repaired mesh (`indices`, `from` = what `repairMesh` gave).
pub fn mesh_see_through(see: &[SeeObj], indices: &[u32], from: Option<&[i32]>, max: usize) -> Option<SeeThrough> {
    if see.is_empty() || !see.iter().any(|x| x.alpha < 1.0) {
        return None;
    }
    if see.iter().all(|x| x.alpha == see[0].alpha) {
        return Some(SeeThrough { indices: indices.to_vec(), from: from.map(<[i32]>::to_vec), sizes: None, alphas: vec![see[0].alpha] });
    }
    let nt = indices.len() / 3;
    let total: usize = see.iter().map(|x| x.tris).sum();
    if see.len() > max || from.map_or(nt != total, |f| f.len() != nt) {
        return None;
    }
    let mut ob = vec![0usize; total];
    let mut t = 0;
    for (i, s) in see.iter().enumerate() {
        for _ in 0..s.tris {
            ob[t] = i;
            t += 1;
        }
    }
    let mut of = vec![-1i64; nt];
    for t in 0..nt {
        let at = from.map_or(t as i64, |f| i64::from(f[t]));
        if at >= 0 && (at as usize) < total {
            of[t] = ob[at as usize] as i64;
        }
    }
    if of.contains(&-1) {
        let mut at: HashMap<u32, i64> = HashMap::new();
        for t in 0..nt {
            if of[t] >= 0 {
                for k in 0..3 {
                    at.insert(indices[t * 3 + k], of[t]);
                }
            }
        }
        for t in 0..nt {
            if of[t] < 0 {
                of[t] = at
                    .get(&indices[t * 3])
                    .or_else(|| at.get(&indices[t * 3 + 1]))
                    .or_else(|| at.get(&indices[t * 3 + 2]))
                    .copied()
                    .unwrap_or(0);
            }
        }
    }
    let mut count = vec![0usize; see.len()];
    for t in 0..nt {
        count[of[t] as usize] += 1;
    }
    let mut next: Vec<usize> = Vec::new();
    let mut n = 0;
    for c in &count {
        next.push(n);
        n += c;
    }
    let mut out = vec![0u32; nt * 3];
    let mut fr: Option<Vec<i32>> = from.map(|_| vec![0i32; nt]);
    for t in 0..nt {
        let to = next[of[t] as usize];
        next[of[t] as usize] += 1;
        for k in 0..3 {
            out[to * 3 + k] = indices[t * 3 + k];
        }
        if let (Some(fr), Some(f)) = (fr.as_mut(), from) {
            fr[to] = f[t];
        }
    }
    let some: Vec<(usize, f64)> = count.iter().zip(see).map(|(&n, s)| (n, s.alpha)).filter(|(n, _)| *n > 0).collect();
    Some(SeeThrough { indices: out, from: fr, sizes: Some(some.iter().map(|x| x.0).collect()), alphas: some.iter().map(|x| x.1).collect() })
}

/// `ownColour(s)`: a solid's colour as hex, or None. MW.1549: the plain grey a see-through body with no colour of its own is written with is none.
pub fn own_colour(s: &Value) -> Option<String> {
    let hex = crate::mesh_import::colour_of(s.get("colour"))?;
    let alpha_lt_1 = match s.get("alpha") {
        None => false,
        Some(Value::Null) => true,
        Some(Value::Bool(b)) => !*b,
        Some(Value::String(t)) => js::str_num(t) < 1.0,
        Some(v) => jv::as_num(Some(v)).is_some_and(|x| x < 1.0),
    };
    if hex == "#c8ced6" && alpha_lt_1 { None } else { Some(hex) }
}
