//! Binary STL: io.js `exportSTL`. Z up (the printing convention) and millimetres (×1000), because slicers read STL
//! as millimetres. Edges without faces are not written (they have no surface).

#[allow(unused_imports)]
use cc_m3d::Model;
use cc_m3d::vec::{IDENT, mul};

use crate::util::flat_tris;

/// f64 → f32 as `DataView.setFloat32` does (round to nearest, ties to even; out of range → ±Infinity).
#[inline]
pub fn f32_of(x: f64) -> f32 {
    // the IEEE conversion, exactly what ToFloat32 is
    #[allow(clippy::cast_possible_truncation)]
    let v = x as f32;
    v
}

/// `exportSTL(model)` → the bytes.
pub fn export_stl(model: &Model) -> Vec<u8> {
    let tris = flat_tris(model, "root", &IDENT);
    let cap = tris.len().checked_mul(50).and_then(|n| n.checked_add(84)).unwrap_or(84);
    let mut out = Vec::with_capacity(cap);
    let mut head = [0u8; 80];
    let h = b"ModelCraft STL, millimeters";
    for (d, s) in head.iter_mut().zip(h.iter()) {
        *d = *s;
    }
    out.extend_from_slice(&head);
    out.extend_from_slice(&u32::try_from(tris.len()).unwrap_or(u32::MAX).to_le_bytes());
    for t in &tris {
        for v in [t.n, mul(t.p[0], 1000.0), mul(t.p[1], 1000.0), mul(t.p[2], 1000.0)] {
            for x in v {
                out.extend_from_slice(&f32_of(x).to_le_bytes());
            }
        }
        out.extend_from_slice(&[0, 0]);
    }
    out
}

// ------------------------------------------------------------------------------------------------- read (0.16)

use std::collections::{BTreeSet, HashMap};

use cc_m3d::js;
use cc_m3d::mesh_paint::paint_from_linear;
use cc_m3d::mesh_ws::Mesh;
use serde_json::{Map, Value};

use crate::i18n::{err, err_with, t};
use crate::meshimp::{mark_sharp, srgb_to_lin};
use crate::num::number;
use crate::obj::Imported;
use crate::util::{skip, slice16};
use crate::{Error, Res};

/// Most triangles a file may hold (`MAX_TRIS`).
const MAX_TRIS: usize = 20_000_000;

/// What `readStl` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Stl {
    pub ascii: bool,
    pub name: String,
    pub triangles: usize,
    /// 9 numbers a triangle
    pub positions: Vec<f32>,
    /// linear RGB a triangle (−1: none)
    pub colors: Option<Vec<f32>>,
    /// `viscam` or `magics`
    pub convention: Option<&'static str>,
}

fn bad(why_key: &str) -> Error {
    err_with("stl.bad", &[("why", &t(why_key, &[]))])
}

/// `readStl(bytes)`: binary when the size matches the count exactly (many binary files start with "solid" too), else ASCII.
pub fn read_stl(b: &[u8]) -> Res<Stl> {
    if b.len() < 15 {
        return Err(bad("stl.why.short"));
    }
    let n: Option<u64> = (b.len() >= 84).then(|| u64::from(u32::from_le_bytes([b[80], b[81], b[82], b[83]])));
    let starts_solid = b.get(..5).is_some_and(|h| h.eq_ignore_ascii_case(b"solid"));
    let blen = b.len() as u64;
    if let Some(n) = n {
        if 84 + n * 50 == blen {
            return read_binary(b, n);
        }
    }
    if starts_solid {
        return read_ascii(b);
    }
    if let Some(n) = n {
        if 84 + n * 50 > blen {
            return Err(bad("stl.why.short"));
        }
        return read_binary(b, n);
    }
    Err(err("stl.not_stl"))
}

fn read_binary(b: &[u8], n: u64) -> Res<Stl> {
    if n > MAX_TRIS as u64 {
        return Err(err("stl.too_big"));
    }
    let n = n as usize;
    let head: Vec<char> = b[..80].iter().map(|c| char::from(*c)).collect();
    let hs: String = head.iter().collect();
    // `head.indexOf('COLOR=')` in UTF-16 units: every char here is one unit
    let ci = hs.find("COLOR=").map(|i| hs[..i].chars().count());
    let magics = ci.is_some_and(|ci| ci + 10 <= 80);
    let part: Option<[f64; 3]> = match (magics, ci) {
        (true, Some(ci)) => Some([6, 7, 8].map(|k| srgb_to_lin(f64::from(b[ci + k]) / 255.0))),
        _ => None,
    };
    let mut positions = vec![0.0f32; n * 9];
    let mut colors = vec![0.0f32; n * 3];
    let mut any = false;
    for i in 0..n {
        let o = 84 + i * 50;
        for k in 0..9 {
            let p = o + 12 + k * 4;
            let v = f32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]);
            if !(f64::from(v).abs() < 1e9) {
                return Err(bad("stl.why.number"));
            }
            positions[i * 9 + k] = v;
        }
        let a = u32::from(u16::from_le_bytes([b[o + 48], b[o + 49]]));
        let rgb: Option<[u32; 3]> = if magics {
            if a & 0x8000 == 0 { Some([a & 31, (a >> 5) & 31, (a >> 10) & 31]) } else { None }
        } else if a & 0x8000 != 0 {
            Some([(a >> 10) & 31, (a >> 5) & 31, a & 31])
        } else {
            None
        };
        if let Some(rgb) = rgb {
            any = true;
            for k in 0..3 {
                colors[i * 3 + k] = srgb_to_lin(f64::from(rgb[k]) / 31.0) as f32;
            }
        } else if let Some(p) = part {
            any = true;
            for k in 0..3 {
                colors[i * 3 + k] = p[k] as f32;
            }
        } else {
            for k in 0..3 {
                colors[i * 3 + k] = -1.0;
            }
        }
    }
    // head.replace(/\0.*$/s, '').replace(/^solid\s*/i, '').replace(/COLOR=.{4}/s, '').replace(/MATERIAL=.{12}/s, '').trim().slice(0, 80)
    let mut h: Vec<char> = head;
    if let Some(z) = h.iter().position(|c| *c == '\0') {
        h.truncate(z);
    }
    if h.len() >= 5 && h[..5].iter().collect::<String>().eq_ignore_ascii_case("solid") {
        let mut i = 5;
        while i < h.len() && js::is_ws(h[i]) {
            i += 1;
        }
        h.drain(..i);
    }
    for (pat, tail) in [("COLOR=", 4usize), ("MATERIAL=", 12)] {
        let pc: Vec<char> = pat.chars().collect();
        if let Some(i) = h.windows(pc.len()).position(|w| w == pc.as_slice()) {
            if i + pc.len() + tail <= h.len() {
                h.drain(i..i + pc.len() + tail);
            }
        }
    }
    let s: String = h.iter().collect();
    let name = slice16(js::trim(&s), 80);
    Ok(Stl {
        ascii: false,
        name,
        triangles: n,
        positions,
        colors: any.then_some(colors),
        convention: if any { Some(if magics { "magics" } else { "viscam" }) } else { None },
    })
}

fn read_ascii(b: &[u8]) -> Res<Stl> {
    let text = String::from_utf8_lossy(b);
    let text: &str = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
    // /^solid[ \t]*([^\r\n]*)/i
    let name = match text.get(..5) {
        Some(h) if h.eq_ignore_ascii_case("solid") => {
            let rest = text[5..].trim_start_matches([' ', '\t']);
            let line = rest.split(['\r', '\n']).next().unwrap_or("");
            slice16(js::trim(line), 80)
        }
        _ => String::new(),
    };
    let mut pos: Vec<f32> = Vec::new();
    let lower: Vec<char> = text.chars().collect();
    let is_ws = |c: char| js::is_ws(c);
    let n = lower.len();
    let matches_vertex =
        |i: usize| -> bool { n >= i + 6 && lower[i..i + 6].iter().zip("vertex".chars()).all(|(a, b)| a.to_ascii_lowercase() == b) };
    let mut i = 0usize;
    while i + 6 <= n {
        if !matches_vertex(i) {
            i += 1;
            continue;
        }
        // vertex\s+(\S+)\s+(\S+)\s+(\S+)
        let mut p = i + 6;
        let mut toks: Vec<(usize, usize)> = Vec::new();
        let mut ok = true;
        for _ in 0..3 {
            let w0 = p;
            while p < n && is_ws(lower[p]) {
                p += 1;
            }
            if p == w0 {
                ok = false;
                break;
            }
            let s0 = p;
            while p < n && !is_ws(lower[p]) {
                p += 1;
            }
            if p == s0 {
                ok = false;
                break;
            }
            toks.push((s0, p));
        }
        if !ok {
            i += 1;
            continue;
        }
        let v: Vec<f64> = toks.iter().map(|(a, e)| number(&lower[*a..*e].iter().collect::<String>())).collect();
        if !v.iter().all(|x| x.abs() < 1e9) {
            return Err(bad("stl.why.number"));
        }
        for x in v {
            pos.push(x as f32);
        }
        if pos.len() > MAX_TRIS * 9 {
            return Err(err("stl.too_big"));
        }
        i = p;
    }
    if pos.is_empty() || pos.len() % 9 != 0 {
        return Err(bad("stl.why.short"));
    }
    Ok(Stl { ascii: true, name, triangles: pos.len() / 9, positions: pos, colors: None, convention: None })
}

/// `UNIT[unit] ?? 0.001`.
fn unit_scale(unit: &str) -> f64 {
    match unit {
        "mm" => 0.001,
        "cm" => 0.01,
        "m" => 1.0,
        "in" => 0.0254,
        "ft" => 0.3048,
        _ => 0.001,
    }
}

/// `importStl(model, stl, name, {unit})`: one welded mesh definition in a group. STL has no unit: millimetres unless told
/// (ModelCraft writes millimetres). The report is `{faces, vertices, colours, unit, skipped}`.
pub fn import_stl(model: &mut Model, stl: &Stl, name: &str, unit: &str) -> Imported {
    let s = unit_scale(unit);
    let mut skipped: Map<String, Value> = Map::new();
    let mut key_of: HashMap<[u32; 3], i32> = HashMap::new();
    let mut pts: Vec<f64> = Vec::new();
    let nt = stl.triangles;
    let mut fi: Vec<i32> = vec![0; nt * 3];
    let bits = |x: f32| if x == 0.0 { 0u32 } else { x.to_bits() };
    for c in 0..nt * 3 {
        let g = |k: usize| stl.positions.get(c * 3 + k).copied().unwrap_or(0.0);
        let key = [bits(g(0)), bits(g(1)), bits(g(2))];
        let v = *key_of.entry(key).or_insert_with(|| {
            let id = i32::try_from(pts.len() / 3).unwrap_or(i32::MAX);
            pts.push(f64::from(g(0)) * s);
            pts.push(f64::from(g(1)) * s);
            pts.push(f64::from(g(2)) * s);
            id
        });
        fi[c] = v;
    }
    // triangles with a repeated corner or no area go
    let mut keep: Vec<usize> = Vec::new();
    for f in 0..nt {
        let (a, b, c) = (fi[f * 3] as usize, fi[f * 3 + 1] as usize, fi[f * 3 + 2] as usize);
        if a == b || b == c || a == c {
            continue;
        }
        let d = |p: usize, q: usize, k: usize| pts[p * 3 + k] - pts[q * 3 + k];
        let (ux, uy, uz) = (d(b, a, 0), d(b, a, 1), d(b, a, 2));
        let (vx, vy, vz) = (d(c, a, 0), d(c, a, 1), d(c, a, 2));
        if js::hypot3(uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx) < 1e-18 {
            continue;
        }
        keep.push(f);
    }
    let degenerate = t("stl.note.degenerate", &[]);
    if keep.len() < nt {
        skipped.insert(degenerate.clone(), Value::from((nt - keep.len()) as f64));
    }
    let nm = |d: &str| {
        slice16(
            if !name.is_empty() {
                name
            } else if !stl.name.is_empty() {
                &stl.name
            } else {
                d
            },
            120,
        )
    };
    let top = model.new_def("group", Some(&nm("STL import")));
    let mut report = Map::new();
    let done = |mut report: Map<String, Value>, faces: f64, verts: f64, colours: f64, skipped: Map<String, Value>| {
        report.insert("faces".into(), Value::from(faces));
        report.insert("vertices".into(), Value::from(verts));
        report.insert("colours".into(), Value::from(colours));
        report.insert("unit".into(), Value::from(unit));
        report.insert("skipped".into(), Value::Object(skipped));
        report
    };
    if keep.is_empty() {
        return Imported { def: top, report: done(report, 0.0, 0.0, 0.0, skipped), units: None };
    }
    let fc = vec![3i32; keep.len()];
    let mut fik: Vec<i32> = Vec::with_capacity(keep.len() * 3);
    for f in &keep {
        fik.extend_from_slice(&fi[f * 3..f * 3 + 3]);
    }
    let mut mesh = Mesh::new();
    let nv = pts.len() / 3;
    let Ok(bk) = mesh.bulk(&pts, nv, &fc, &fik) else {
        return Imported { def: top, report: done(report, 0.0, 0.0, 0.0, skipped), units: None };
    };
    if bk.dropped > 0 {
        skip(&mut skipped, &degenerate, bk.dropped as f64);
    }
    let mut colours = 0.0;
    if let Some(c) = &stl.colors {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for (k, f) in keep.iter().enumerate() {
            let mf = bk.face_of.get(k).copied().unwrap_or(-1);
            let g = |i: usize| f64::from(c.get(f * 3 + i).copied().unwrap_or(-1.0));
            if mf < 0 || g(0) < 0.0 {
                continue;
            }
            let p = paint_from_linear(g(0), g(1), g(2));
            if let Ok(pi) = mesh.paint_index(&p) {
                mesh.set_face_mat(mf, pi);
            }
            seen.insert(p);
        }
        colours = seen.len() as f64;
    }
    mark_sharp(&mut mesh, None, None);
    let (faces, verts) = (mesh.face_count() as f64, mesh.vertex_count() as f64);
    let def = model.new_mesh_def(mesh, Some(&nm("STL")));
    if let Some(d) = model.def_mut(&top) {
        cc_m3d::model::place(d, &def, &IDENT);
    }
    report = done(report, faces, verts, colours, skipped);
    Imported { def: top, report, units: None }
}
