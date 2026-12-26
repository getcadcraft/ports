//! The small pure helpers of four 0.16 importers/exporters, ported with their JavaScript names:
//! abc.js (`half`, `axisAngle`, `metaParse`), fbx-import.js (`axisMatrix`, `mapSlot`, `Ry`), fbx-export.js (`hex3`),
//! gltf-write.js (`aim`) and ifc-graft.js (`CLASSES`, `TAG_WORDS`, `classInfo`, `tagMode`, `classWord`). 64-bit.

use cc_m3d::js;
use cc_m3d::jsmath::JsMath;
use cc_m3d::vec::{IDENT, M4, P3, cross, norm};

/// `half(h)` of abc.js: a 16-bit float.
pub fn half(h: i32) -> f64 {
    let s = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let e = (h >> 10) & 31;
    let m = f64::from(h & 1023);
    if e == 0 {
        s * m * 2f64.powi(-24)
    } else if e == 31 {
        if m != 0.0 { f64::NAN } else { s * f64::INFINITY }
    } else {
        s * (1.0 + m / 1024.0) * 2f64.powi(e - 15)
    }
}

/// `axisAngle(axis, deg)` of abc.js: a right-handed turn of `deg` about the axis, column-major.
pub fn axis_angle(axis: P3, deg: f64) -> M4 {
    let l = js::hypot3(axis[0], axis[1], axis[2]);
    if !(l > 0.0) {
        return IDENT;
    }
    let (x, y, z) = (axis[0] / l, axis[1] / l, axis[2] / l);
    let a = (deg * std::f64::consts::PI) / 180.0;
    let (c, s) = (a.jcos(), a.jsin());
    let k = 1.0 - c;
    [
        c + x * x * k,
        y * x * k + z * s,
        z * x * k - y * s,
        0.0,
        x * y * k - z * s,
        c + y * y * k,
        z * y * k + x * s,
        0.0,
        x * z * k + y * s,
        y * z * k - x * s,
        c + z * z * k,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ]
}

/// `metaParse(s)` of abc.js: "a=1;b=2" → pairs (a later key replaces an earlier one in its place).
pub fn meta_parse(s: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for kv in s.split(';') {
        let Some(i) = kv.find('=') else { continue };
        if i == 0 {
            continue;
        }
        let (k, v) = (&kv[..i], &kv[i + 1..]);
        match out.iter_mut().find(|(a, _)| a == k) {
            Some(e) => e.1 = v.to_string(),
            None => out.push((k.to_string(), v.to_string())),
        }
    }
    out
}

/// The file's axes of an FBX: which axis is up, front and coord (0 to 2, or none), their signs, and the unit (cm per unit).
#[derive(Clone, Copy, Debug)]
pub struct FbxAxes {
    pub up: f64,
    pub up_sign: f64,
    pub front: f64,
    pub front_sign: f64,
    pub coord: f64,
    pub coord_sign: f64,
    pub unit: f64,
}

/// `axisMatrix(s)` of fbx-import.js: the file's axes and unit → ModelCraft (Z up, metres).
pub fn axis_matrix(s: &FbxAxes) -> M4 {
    let e = |i: f64, sign: f64| -> P3 {
        let mut v = [0.0; 3];
        if i == 0.0 || i == 1.0 || i == 2.0 {
            v[i as usize] = if sign < 0.0 { -1.0 } else { 1.0 };
        }
        v
    };
    let x = e(s.coord, s.coord_sign);
    let y = e(s.front, s.front_sign).map(|v| -v);
    let z = e(s.up, s.up_sign);
    let k = (if s.unit > 0.0 && s.unit.is_finite() { s.unit } else { 1.0 }) * 0.01;
    let mut m = IDENT;
    for j in 0..3 {
        m[j * 4] = x[j] * k;
        m[j * 4 + 1] = y[j] * k;
        m[j * 4 + 2] = z[j] * k;
    }
    let det = m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2]) + m[8] * (m[1] * m[6] - m[5] * m[2]);
    if det.abs() < 1e-12 {
        return [k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, 1.0];
    }
    m
}

/// `mapSlot(prop)` of fbx-import.js: `normal`, `occlusion` or none, from the property name of a texture link.
pub fn map_slot(prop: &str) -> Option<&'static str> {
    let lower = prop.to_ascii_lowercase();
    let bare = lower.strip_prefix("maya|").unwrap_or(&lower);
    let ok = |name: &str, whole: bool| [&lower[..], bare].iter().any(|s| if whole { *s == name } else { s.starts_with(name) });
    if ok("normalmap", true) || ok("normalcamera", true) {
        Some("normal")
    } else if ok("ambientcolor", false) || ok("ambientocclusion", false) || ok("occlusion", false) {
        Some("occlusion")
    } else {
        None
    }
}

/// `Ry(a)` of fbx-import.js: a turn about Y by `a` degrees.
pub fn ry(a: f64) -> M4 {
    let r = a * (std::f64::consts::PI / 180.0);
    let (c, s) = (r.jcos(), r.jsin());
    [c, 0.0, -s, 0.0, 0.0, 1.0, 0.0, 0.0, s, 0.0, c, 0.0, 0.0, 0.0, 0.0, 1.0]
}

/// `parseInt(s, 16)`.
pub(crate) fn parse_int16(s: &str) -> f64 {
    let t = s.trim_start_matches(js::is_ws);
    let (neg, r) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let r = r.strip_prefix("0x").or_else(|| r.strip_prefix("0X")).unwrap_or(r);
    let n = r.bytes().take_while(u8::is_ascii_hexdigit).count();
    if n == 0 {
        return f64::NAN;
    }
    let v = u64::from_str_radix(&r[..n], 16).map_or(f64::INFINITY, |x| x as f64);
    if neg { -v } else { v }
}

/// `hex3(h)` of fbx-export.js: `#rrggbb` → r, g, b in 0 to 1 (grey 0.8 when it is not a number).
pub fn hex3(h: &str) -> [f64; 3] {
    let t: String = h.chars().skip(1).take(6).collect();
    let n = parse_int16(&t);
    if !n.is_finite() {
        return [0.8, 0.8, 0.8];
    }
    let n = n as i32;
    [f64::from((n >> 16) & 255) / 255.0, f64::from((n >> 8) & 255) / 255.0, f64::from(n & 255) / 255.0]
}

/// `aim(p, dir)` of gltf-write.js: a node matrix at `p` whose −Z looks along `dir` and whose +Y is as near world up (+Z) as it can be.
pub fn aim(p: P3, dir: P3) -> M4 {
    let f = norm(dir);
    let up = if f[2].abs() > 0.999 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let r = norm(cross(f, up));
    let u = cross(r, f);
    let m = [r[0], r[1], r[2], 0.0, u[0], u[1], u[2], 0.0, -f[0], -f[1], -f[2], 0.0, p[0], p[1], p[2], 1.0];
    m.map(|v| if v.abs() < 1e-15 { 0.0 } else { v })
}

/// `CLASSES` of ifc-graft.js: IFC class → (tag word, ModelCraft building class).
pub const CLASSES: [(&str, &str, Option<&str>); 28] = [
    ("IfcWall", "wall", Some("wall")),
    ("IfcWallStandardCase", "wall", Some("wall")),
    ("IfcWallElementedCase", "wall", Some("wall")),
    ("IfcCurtainWall", "curtain", None),
    ("IfcSlab", "slab", Some("slab")),
    ("IfcSlabStandardCase", "slab", Some("slab")),
    ("IfcRoof", "roof", Some("roof")),
    ("IfcDoor", "door", Some("door")),
    ("IfcDoorStandardCase", "door", Some("door")),
    ("IfcWindow", "window", Some("window")),
    ("IfcWindowStandardCase", "window", Some("window")),
    ("IfcColumn", "column", Some("column")),
    ("IfcBeam", "beam", Some("beam")),
    ("IfcStair", "stair", Some("stair")),
    ("IfcStairFlight", "stair", Some("stair")),
    ("IfcRamp", "ramp", Some("ramp")),
    ("IfcRampFlight", "ramp", Some("ramp")),
    ("IfcRailing", "railing", Some("railing")),
    ("IfcCovering", "covering", Some("covering")),
    ("IfcFurniture", "furniture", Some("furniture")),
    ("IfcFurnishingElement", "furniture", Some("furniture")),
    ("IfcFooting", "footing", Some("footing")),
    ("IfcPile", "footing", Some("footing")),
    ("IfcPlate", "framing", None),
    ("IfcMember", "framing", None),
    ("IfcGeographicElement", "site", None),
    ("IfcSite", "site", None),
    ("IfcBuildingElementProxy", "other", None),
];

/// `TAG_WORDS`: the distinct tag words, in the order of `CLASSES`.
pub fn tag_words() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for (_, w, _) in CLASSES.iter() {
        if !out.contains(w) {
            out.push(w);
        }
    }
    out
}

/// `classInfo(cls)`: (tag word, building class) of an IFC class, or none.
pub fn class_info(cls: &str) -> Option<(&'static str, Option<&'static str>)> {
    CLASSES.iter().find(|(c, _, _)| *c == cls).map(|(_, w, b)| (*w, *b))
}

/// `TAG_MODES`.
pub const TAG_MODES: [&str; 3] = ["class", "layer", "none"];
/// `tagMode(v)`: a known mode, else `class`.
pub fn tag_mode(v: &str) -> &'static str {
    TAG_MODES.iter().find(|m| **m == v).copied().unwrap_or("class")
}

/// `classWord(cls, t)`: the tag name for a class: its word in the person's language, or the class without its `Ifc`.
pub fn class_word(cls: &str, t: &dyn Fn(&str) -> String) -> String {
    match class_info(cls) {
        Some((w, _)) => t(&format!("ifc.in.tag.{w}")),
        None => cls.strip_prefix("Ifc").unwrap_or(cls).to_string(),
    }
}
