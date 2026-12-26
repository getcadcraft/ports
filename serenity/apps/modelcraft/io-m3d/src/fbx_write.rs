//! io/fbx-write.js (cc-fbx): meshes, materials and a node tree as an FBX binary file, version 7.4 (7400), 0.13 ORS5.2.
//! Pure logic, 64-bit doubles everywhere, arrays uncompressed, the same byte layout and the same rules as the
//! JavaScript: axes (`up` → `outUp`, the similarity A and A·M·A⁻¹ for node matrices), units (`UnitScaleFactor`), names as
//! binary files write them (`name\0\x01Class`), Mesh / Null models with Lcl Translation / Rotation / Scaling taken from the
//! node matrix (a shear is baked into the vertices of a leaf node, counted in `sheared` for any other), one Geometry per
//! mesh id, normals / UVs / colours by polygon vertex, materials by polygon, Phong materials with a scene-linear
//! DiffuseColor, and one Texture + Video per picture and UV set.
//!
//! Where the JavaScript takes numbers that are not whole (mesh `positions` whose length is not a multiple of three) it
//! reads the missing numbers as NaN; here a position list is cut to whole vertices first.

use std::collections::HashMap;

use cc_m3d::js;
use cc_m3d::jsmath::JsMath;
use cc_m3d::vec::M4;

pub const VERSION: i32 = 7400;
const MAGIC: &[u8] = b"Kaydara FBX Binary  \0";
const NUL13: usize = 13;
const IDENT: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// Why a scene cannot be written (the JavaScript throws `Error('fbx-write: …')`).
#[derive(Clone, Debug, PartialEq)]
pub struct FbxWriteError(pub String);

impl std::fmt::Display for FbxWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for FbxWriteError {}

// ---------------------------------------------------------------------------------------------------- scene

#[derive(Clone, Debug, Default)]
pub struct WTexture {
    /// `DiffuseColor`, `NormalMap` or `AmbientColor`
    pub slot: String,
    pub image: String,
    pub uv_set: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct WMaterial {
    pub id: String,
    pub name: String,
    /// r, g, b in 0 to 1, as shown (sRGB); none = 0.8 grey
    pub color: Option<Vec<f64>>,
    pub opacity: Option<f64>,
    pub textures: Vec<WTexture>,
}

#[derive(Clone, Debug, Default)]
pub struct WImage {
    pub id: String,
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct WMesh {
    pub id: String,
    pub name: String,
    pub positions: Vec<f64>,
    pub indices: Vec<i32>,
    pub normals: Option<Vec<f64>>,
    pub uvs: Option<Vec<f64>>,
    pub uvs2: Option<Vec<f64>>,
    pub colors: Option<Vec<f64>>,
    pub tri_material: Option<Vec<i32>>,
}

#[derive(Clone, Debug, Default)]
pub struct WNode {
    pub name: String,
    /// index of another node, or -1
    pub parent: i64,
    pub matrix: Option<Vec<f64>>,
    pub mesh: Option<String>,
    pub materials: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct WScene {
    pub name: String,
    /// `Z` or anything else (Y)
    pub up: String,
    /// the unit's name and its length in centimetres
    pub unit: Option<(String, f64)>,
    pub materials: Vec<WMaterial>,
    pub images: Vec<WImage>,
    pub meshes: Vec<WMesh>,
    pub nodes: Vec<WNode>,
}

/// A UTC time as a `Date` gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FbxDate {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
    pub ms: i32,
}

impl FbxDate {
    /// The time from milliseconds since 1970-01-01T00:00:00Z.
    pub fn from_unix_ms(ms: i64) -> FbxDate {
        let days = ms.div_euclid(86_400_000);
        let rem = ms.rem_euclid(86_400_000);
        // civil from days (Howard Hinnant)
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = if m <= 2 { y + 1 } else { y };
        FbxDate {
            year: y as i32,
            month: m as i32,
            day: d as i32,
            hour: (rem / 3_600_000) as i32,
            minute: (rem / 60_000 % 60) as i32,
            second: (rem / 1000 % 60) as i32,
            ms: (rem % 1000) as i32,
        }
    }
    fn now() -> FbxDate {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        FbxDate::from_unix_ms(ms)
    }
}

#[derive(Clone, Debug, Default)]
pub struct WOpts {
    /// `Z`, else Y
    pub out_up: String,
    pub date: Option<FbxDate>,
    pub creator: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WReport {
    pub meshes: f64,
    pub triangles: f64,
    pub vertices: f64,
    pub nodes: f64,
    pub materials: f64,
    pub sheared: f64,
    pub baked: f64,
    pub mirrored: f64,
    pub textures: f64,
    pub units: String,
    pub unit_scale_factor: f64,
    pub up: String,
    pub source_up: String,
    pub version: i32,
}

// ---------------------------------------------------------------------------------------------------- bytes

enum P {
    I(i32),
    D(f64),
    L(i64),
    S(String),
    C(bool),
    R(Vec<u8>),
    /// `i` array
    Ia(Vec<i32>),
    /// `d` array
    Da(Vec<f64>),
}

#[derive(Default)]
struct Sink {
    buf: Vec<u8>,
}

impl Sink {
    fn pos(&self) -> usize {
        self.buf.len()
    }
    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn bytes(&mut self, a: &[u8]) {
        self.buf.extend_from_slice(a);
    }
    fn zeros(&mut self, n: usize) {
        self.buf.resize(self.buf.len() + n, 0);
    }
    fn patch(&mut self, at: usize, v: u32) {
        if let Some(s) = self.buf.get_mut(at..at + 4) {
            s.copy_from_slice(&v.to_le_bytes());
        }
    }
    fn prop(&mut self, p: &P) {
        match p {
            P::I(v) => {
                self.u8(b'I');
                self.bytes(&v.to_le_bytes());
            }
            P::D(v) => {
                self.u8(b'D');
                self.bytes(&v.to_le_bytes());
            }
            P::L(v) => {
                self.u8(b'L');
                self.bytes(&v.to_le_bytes());
            }
            P::C(v) => {
                self.u8(b'C');
                self.u8(u8::from(*v));
            }
            P::S(v) => {
                self.u8(b'S');
                self.u32(v.len() as u32);
                self.bytes(v.as_bytes());
            }
            P::R(v) => {
                self.u8(b'R');
                self.u32(v.len() as u32);
                self.bytes(v);
            }
            P::Ia(v) => {
                self.u8(b'i');
                self.u32(v.len() as u32);
                self.u32(0);
                self.u32((v.len() * 4) as u32);
                for x in v {
                    self.bytes(&x.to_le_bytes());
                }
            }
            P::Da(v) => {
                self.u8(b'd');
                self.u32(v.len() as u32);
                self.u32(0);
                self.u32((v.len() * 8) as u32);
                for x in v {
                    self.bytes(&x.to_le_bytes());
                }
            }
        }
    }
    /// One node record (version 7400: three u32 fields). `kids` writes the nested records; a node with any gets the
    /// 13-byte null record.
    fn node(&mut self, name: &str, props: &[P], kids: Option<&mut dyn FnMut(&mut Sink)>) {
        let start = self.pos();
        self.u32(0);
        self.u32(props.len() as u32);
        self.u32(0);
        self.u8(name.len() as u8);
        self.bytes(name.as_bytes());
        let p0 = self.pos();
        for p in props {
            self.prop(p);
        }
        let plen = self.pos() - p0;
        if let Some(k) = kids {
            let before = self.pos();
            k(self);
            if self.pos() > before {
                self.zeros(NUL13);
            }
        }
        let end = self.pos() as u32;
        self.patch(start, end);
        self.patch(start + 8, plen as u32);
    }
    fn leaf(&mut self, name: &str, props: &[P]) {
        self.node(name, props, None);
    }
    fn branch(&mut self, name: &str, props: &[P], mut f: impl FnMut(&mut Sink)) {
        self.node(name, props, Some(&mut f));
    }
}

fn s(v: &str) -> P {
    P::S(v.to_string())
}

// ---------------------------------------------------------------------------------------------------- maths

fn mmul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
        }
    }
    o
}

type Rows = [[f64; 3]; 3];

/// `axisRows(up, outUp)`: the axis change as 3x3 rows.
pub fn axis_rows(up: &str, out_up: &str) -> [[f64; 3]; 3] {
    if up == out_up {
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    } else if up == "Z" {
        [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]]
    } else {
        [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]]
    }
}

fn mat4(a: &Rows) -> M4 {
    [a[0][0], a[1][0], a[2][0], 0.0, a[0][1], a[1][1], a[2][1], 0.0, a[0][2], a[1][2], a[2][2], 0.0, 0.0, 0.0, 0.0, 1.0]
}

fn inv4_rot(a: &Rows) -> M4 {
    [a[0][0], a[0][1], a[0][2], 0.0, a[1][0], a[1][1], a[1][2], 0.0, a[2][0], a[2][1], a[2][2], 0.0, 0.0, 0.0, 0.0, 1.0]
}

/// What `decompose(m)` returns: translation, rotation in degrees (XYZ), scale, and whether it composes back to `m`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trs {
    pub t: [f64; 3],
    pub r: [f64; 3],
    pub s: [f64; 3],
    pub exact: bool,
}

/// `decompose(m)`: matrix → { t, r (degrees, XYZ), s, exact } with M = T · R(z)·R(y)·R(x) · S (column-major).
pub fn decompose(m: &M4) -> Trs {
    let t = [m[12], m[13], m[14]];
    let c = [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]];
    let l = c.map(|v| js::hypot3(v[0], v[1], v[2]));
    let det = c[0][0] * (c[1][1] * c[2][2] - c[1][2] * c[2][1]) - c[0][1] * (c[1][0] * c[2][2] - c[1][2] * c[2][0])
        + c[0][2] * (c[1][0] * c[2][1] - c[1][1] * c[2][0]);
    let mut sc = l;
    if det < 0.0 {
        sc[0] = -sc[0];
    }
    let mut col = [[0.0; 3]; 3];
    for i in 0..3 {
        col[i] = if l[i] > 0.0 {
            [c[i][0] / sc[i], c[i][1] / sc[i], c[i][2] / sc[i]]
        } else {
            [f64::from(u8::from(i == 0)), f64::from(u8::from(i == 1)), f64::from(u8::from(i == 2))]
        };
    }
    let r = |i: usize, j: usize| col[j][i];
    let sy = -r(2, 0);
    let b = js::max(-1.0, js::min(1.0, sy)).jasin();
    let (a, g);
    if sy.abs() < 1.0 - 1e-12 {
        a = r(2, 1).jatan2(r(2, 2));
        g = r(1, 0).jatan2(r(0, 0));
    } else {
        a = (-r(1, 2)).jatan2(r(1, 1));
        g = 0.0;
    }
    let r2d = 180.0 / std::f64::consts::PI;
    let mut out = Trs { t, r: [a * r2d, b * r2d, g * r2d], s: sc, exact: false };
    let back = compose(&out);
    let mx = m.iter().fold(f64::NEG_INFINITY, |acc, v| js::max(acc, v.abs()));
    let tol = 1e-9 * (1.0 + mx);
    out.exact =
        back.iter().zip(m.iter()).all(|(v, w)| (v - w).abs() <= tol) && m[3].abs() + m[7].abs() + m[11].abs() + (m[15] - 1.0).abs() < 1e-12;
    out
}

/// `compose({ t, r, s })`: the matrix the way a reader composes it (rotation order XYZ: X first).
pub fn compose(p: &Trs) -> M4 {
    let (t, r, s) = (p.t, p.r, p.s);
    let d = std::f64::consts::PI / 180.0;
    let (ca, sa) = ((r[0] * d).jcos(), (r[0] * d).jsin());
    let (cb, sb) = ((r[1] * d).jcos(), (r[1] * d).jsin());
    let (cg, sg) = ((r[2] * d).jcos(), (r[2] * d).jsin());
    let rr = [
        [cg * cb, cg * sb * sa - sg * ca, cg * sb * ca + sg * sa],
        [sg * cb, sg * sb * sa + cg * ca, sg * sb * ca - cg * sa],
        [-sb, cb * sa, cb * ca],
    ];
    [
        rr[0][0] * s[0],
        rr[1][0] * s[0],
        rr[2][0] * s[0],
        0.0,
        rr[0][1] * s[1],
        rr[1][1] * s[1],
        rr[2][1] * s[1],
        0.0,
        rr[0][2] * s[2],
        rr[1][2] * s[2],
        rr[2][2] * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

/// `toLinear(c)`.
pub fn to_linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).jpow(2.4) }
}

/// `clean(s, d)`: control characters → spaces, trimmed, at most 200 UTF-16 units; empty → the default → `Object`.
pub fn clean(sv: &str, d: Option<&str>) -> String {
    let cleaned: String = sv.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let cut = js::slice16(js::trim(&cleaned), 200);
    if !cut.is_empty() { cut } else { d.filter(|x| !x.is_empty()).unwrap_or("Object").to_string() }
}

/// `cls(name, kind)`: `name\0\x01Kind`.
pub fn cls(name: &str, kind: &str) -> String {
    format!("{}\u{0}\u{1}{}", clean(name, Some(kind)), kind)
}

/// `UNIT_CM` of fbx-write.js.
pub fn unit_cm(key: &str) -> Option<f64> {
    Some(match key {
        "um" => 0.0001,
        "mm" => 0.1,
        "cm" => 1.0,
        "m" => 100.0,
        "km" => 100_000.0,
        "in" | "ft-in" => 2.54,
        "ft" => 30.48,
        "yd" => 91.44,
        "mi" => 160_934.4,
        "mil" => 0.00254,
        _ => return None,
    })
}

/// `unitOf(key)`: the unit's name and its length in centimetres (metres for an unknown key).
pub fn unit_of(key: &str) -> (String, f64) {
    match unit_cm(key) {
        Some(cm) => ((if key == "ft-in" { "in" } else { key }).to_string(), cm),
        None => ("m".to_string(), 100.0),
    }
}

// ---------------------------------------------------------------------------------------------------- the file

struct Geom {
    gid: i64,
    mesh: usize,
    pos: Vec<f64>,
    nor: Option<Vec<f64>>,
}

struct Local {
    d: Trs,
    bake: Option<M4>,
}

struct Tex {
    tid: i64,
    vid: i64,
    image: usize,
    uv_set: String,
}

fn valid_matrix(m: &Option<Vec<f64>>) -> Option<M4> {
    let v = m.as_ref()?;
    if v.len() != 16 || !v.iter().all(|x| x.is_finite()) {
        return None;
    }
    let mut o = [0.0; 16];
    o.copy_from_slice(v);
    Some(o)
}

/// `writeFbx(scene, opts)` → the file's bytes and the report.
#[allow(clippy::too_many_lines)]
pub fn write_fbx(scene: &WScene, opts: &WOpts) -> Result<(Vec<u8>, WReport), FbxWriteError> {
    let out_up = if opts.out_up == "Z" { "Z" } else { "Y" };
    let up = if scene.up == "Z" { "Z" } else { "Y" };
    let unit: (String, f64) = match &scene.unit {
        Some((n, cm)) if cm.is_finite() && *cm > 0.0 => (n.clone(), *cm),
        _ => ("m".to_string(), 100.0),
    };
    let k = 100.0 / unit.1;
    let a = axis_rows(up, out_up);
    let at = inv4_rot(&a);
    let a4 = mat4(&a);
    let date = opts.date.unwrap_or_else(FbxDate::now);
    let creator = clean(opts.creator.as_deref().unwrap_or(""), Some("cc-fbx"));
    let mut report = WReport {
        units: unit.0.clone(),
        unit_scale_factor: unit.1,
        up: out_up.to_string(),
        source_up: up.to_string(),
        version: VERSION,
        ..WReport::default()
    };

    let nodes = &scene.nodes;
    let mesh_by_id: HashMap<&str, usize> = {
        let mut m = HashMap::new();
        for (i, me) in scene.meshes.iter().enumerate() {
            m.insert(me.id.as_str(), i);
        }
        m
    };
    let mat_by_id: HashMap<&str, usize> = {
        let mut m = HashMap::new();
        for (i, me) in scene.materials.iter().enumerate() {
            m.insert(me.id.as_str(), i);
        }
        m
    };

    let mut next_id: i64 = 1_000_000;
    let mut id = || {
        let v = next_id;
        next_id += 1;
        v
    };
    let node_id: Vec<i64> = nodes.iter().map(|_| id()).collect();
    let mut used_mesh: HashMap<usize, usize> = HashMap::new();
    let mut mat_id_of: HashMap<usize, i64> = HashMap::new();
    let mut geometries: Vec<Geom> = Vec::new();

    let convert_mesh = |mesh: &WMesh, bake: Option<&M4>| -> (Vec<f64>, Option<Vec<f64>>) {
        let n = mesh.positions.len() / 3;
        let mut pos = vec![0.0; n * 3];
        for v in 0..n {
            let (mut x, mut y, mut z) = (mesh.positions[v * 3], mesh.positions[v * 3 + 1], mesh.positions[v * 3 + 2]);
            if let Some(b) = bake {
                let xx = b[0] * x + b[4] * y + b[8] * z + b[12];
                let yy = b[1] * x + b[5] * y + b[9] * z + b[13];
                let zz = b[2] * x + b[6] * y + b[10] * z + b[14];
                x = xx;
                y = yy;
                z = zz;
            }
            pos[v * 3] = a[0][0] * x + a[0][1] * y + a[0][2] * z;
            pos[v * 3 + 1] = a[1][0] * x + a[1][1] * y + a[1][2] * z;
            pos[v * 3 + 2] = a[2][0] * x + a[2][1] * y + a[2][2] * z;
            pos[v * 3] *= k;
            pos[v * 3 + 1] *= k;
            pos[v * 3 + 2] *= k;
        }
        let nor = match &mesh.normals {
            Some(nm) if nm.len() == mesh.positions.len() => {
                let mut o = vec![0.0; n * 3];
                for v in 0..n {
                    let (mut x, mut y, mut z) = (nm[v * 3], nm[v * 3 + 1], nm[v * 3 + 2]);
                    if let Some(b) = bake {
                        let xx = b[0] * x + b[4] * y + b[8] * z;
                        let yy = b[1] * x + b[5] * y + b[9] * z;
                        let zz = b[2] * x + b[6] * y + b[10] * z;
                        let l = js::or(js::hypot3(xx, yy, zz), 1.0);
                        x = xx / l;
                        y = yy / l;
                        z = zz / l;
                    }
                    o[v * 3] = a[0][0] * x + a[0][1] * y + a[0][2] * z;
                    o[v * 3 + 1] = a[1][0] * x + a[1][1] * y + a[1][2] * z;
                    o[v * 3 + 2] = a[2][0] * x + a[2][1] * y + a[2][2] * z;
                }
                Some(o)
            }
            _ => None,
        };
        (pos, nor)
    };

    // local matrices, in the file's axes and unit
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let parent_ok = |nd: &WNode, i: usize| -> Option<usize> { usize::try_from(nd.parent).ok().filter(|p| *p < nodes.len() && *p != i) };
    for (i, nd) in nodes.iter().enumerate() {
        if let Some(p) = parent_ok(nd, i) {
            children[p].push(i);
        }
    }
    let mut locals: Vec<Local> = Vec::new();
    for (i, nd) in nodes.iter().enumerate() {
        let m0 = valid_matrix(&nd.matrix).unwrap_or(IDENT);
        let mut m = mmul(&a4, &mmul(&m0, &at));
        m[12] *= k;
        m[13] *= k;
        m[14] *= k;
        let mut d = decompose(&m);
        let mut bake = None;
        if !d.exact {
            if children[i].is_empty() && nd.mesh.as_deref().is_some_and(|id| mesh_by_id.contains_key(id)) {
                bake = Some(m0);
                m = IDENT;
                d = decompose(&m);
                report.baked += 1.0;
            } else {
                report.sheared += 1.0;
            }
        }
        if d.s[0] * d.s[1] * d.s[2] < 0.0 {
            report.mirrored += 1.0;
        }
        locals.push(Local { d, bake });
    }

    // geometry
    let mut geom_of: Vec<Option<usize>> = Vec::new();
    for (i, nd) in nodes.iter().enumerate() {
        let Some(mi) = nd.mesh.as_deref().and_then(|id| mesh_by_id.get(id).copied()) else {
            geom_of.push(None);
            continue;
        };
        let mesh = &scene.meshes[mi];
        if let Some(b) = locals[i].bake.as_ref() {
            let (pos, nor) = convert_mesh(mesh, Some(b));
            geometries.push(Geom { gid: id(), mesh: mi, pos, nor });
            geom_of.push(Some(geometries.len() - 1));
            continue;
        }
        if let Some(g) = used_mesh.get(&mi) {
            geom_of.push(Some(*g));
        } else {
            let (pos, nor) = convert_mesh(mesh, None);
            geometries.push(Geom { gid: id(), mesh: mi, pos, nor });
            used_mesh.insert(mi, geometries.len() - 1);
            geom_of.push(Some(geometries.len() - 1));
        }
    }

    // materials actually used
    let mut used_mats: Vec<usize> = Vec::new();
    for nd in nodes {
        for mid in &nd.materials {
            if let Some(&mi) = mat_by_id.get(mid.as_str()) {
                if let std::collections::hash_map::Entry::Vacant(e) = mat_id_of.entry(mi) {
                    e.insert(id());
                    used_mats.push(mi);
                }
            }
        }
    }

    // pictures: one Texture + Video per (image, UV set) a used material lists
    let mut image_by_id: HashMap<&str, usize> = HashMap::new();
    for (i, im) in scene.images.iter().enumerate() {
        image_by_id.insert(im.id.as_str(), i);
    }
    let tex_key = |t: &WTexture| format!("{}|{}", t.image, t.uv_set.as_deref().unwrap_or(""));
    let mut tex_order: Vec<String> = Vec::new();
    let mut tex_of: HashMap<String, Tex> = HashMap::new();
    for &mi in &used_mats {
        for t in &scene.materials[mi].textures {
            if let Some(&ii) = image_by_id.get(t.image.as_str()) {
                let key = tex_key(t);
                if !tex_of.contains_key(&key) {
                    let (tid, vid) = (id(), id());
                    tex_of.insert(key.clone(), Tex { tid, vid, image: ii, uv_set: t.uv_set.clone().unwrap_or_default() });
                    tex_order.push(key);
                }
            }
        }
    }

    let mut sk = Sink::default();
    sk.bytes(MAGIC);
    sk.u8(0x1a);
    sk.u8(0x00);
    sk.u32(VERSION as u32);

    let (yr, mo, dd, hh, mi_, se, ms) = (date.year, date.month, date.day, date.hour, date.minute, date.second, date.ms);
    let stamp = format!("{dd:02}/{mo:02}/{yr} {hh:02}:{mi_:02}:{se:02}.{ms:03}");
    let up_idx = if out_up == "Y" { 1 } else { 2 };
    let front_idx = if out_up == "Y" { 2 } else { 1 };
    let front_sign = if out_up == "Y" { 1 } else { -1 };

    sk.branch("FBXHeaderExtension", &[], |sk| {
        sk.leaf("FBXHeaderVersion", &[P::I(1003)]);
        sk.leaf("FBXVersion", &[P::I(VERSION)]);
        sk.branch("CreationTimeStamp", &[], |sk| {
            sk.leaf("Version", &[P::I(1000)]);
            sk.leaf("Year", &[P::I(yr)]);
            sk.leaf("Month", &[P::I(mo)]);
            sk.leaf("Day", &[P::I(dd)]);
            sk.leaf("Hour", &[P::I(hh)]);
            sk.leaf("Minute", &[P::I(mi_)]);
            sk.leaf("Second", &[P::I(se)]);
            sk.leaf("Millisecond", &[P::I(ms)]);
        });
        sk.leaf("Creator", &[P::S(creator.clone())]);
    });
    sk.leaf("FileId", &[P::R(vec![0x28, 0xb3, 0x2a, 0xeb, 0xb6, 0x24, 0xcc, 0xc2, 0xbf, 0xc8, 0xb0, 0x2a, 0xa9, 0x2b, 0xfc, 0xf1])]);
    sk.leaf("CreationTime", &[P::S(stamp)]);
    sk.leaf("Creator", &[P::S(creator.clone())]);
    let unit_cm_v = unit.1;
    sk.branch("GlobalSettings", &[], |sk| {
        sk.leaf("Version", &[P::I(1000)]);
        sk.branch("Properties70", &[], |sk| {
            let pi = |sk: &mut Sink, n: &str, v: i32| sk.leaf("P", &[s(n), s("int"), s("Integer"), s(""), P::I(v)]);
            let pd = |sk: &mut Sink, n: &str, v: f64| sk.leaf("P", &[s(n), s("double"), s("Number"), s(""), P::D(v)]);
            pi(sk, "UpAxis", up_idx);
            pi(sk, "UpAxisSign", 1);
            pi(sk, "FrontAxis", front_idx);
            pi(sk, "FrontAxisSign", front_sign);
            pi(sk, "CoordAxis", 0);
            pi(sk, "CoordAxisSign", 1);
            pi(sk, "OriginalUpAxis", -1);
            pi(sk, "OriginalUpAxisSign", 1);
            pd(sk, "UnitScaleFactor", unit_cm_v);
            pd(sk, "OriginalUnitScaleFactor", unit_cm_v);
        });
    });
    let doc_id = id();
    sk.branch("Documents", &[], |sk| {
        sk.leaf("Count", &[P::I(1)]);
        sk.branch("Document", &[P::L(doc_id), s(""), s("Scene")], |sk| {
            sk.branch("Properties70", &[], |sk| {
                sk.leaf("P", &[s("SourceObject"), s("object"), s(""), s("")]);
                sk.leaf("P", &[s("ActiveAnimStackName"), s("KString"), s(""), s(""), s("")]);
            });
            sk.leaf("RootNode", &[P::L(0)]);
        });
    });
    sk.leaf("References", &[]);
    let n_tex = tex_of.len();
    sk.branch("Definitions", &[], |sk| {
        sk.leaf("Version", &[P::I(100)]);
        sk.leaf("Count", &[P::I((1 + nodes.len() + geometries.len() + used_mats.len() + 2 * n_tex) as i32)]);
        if n_tex > 0 {
            for kind in ["Texture", "Video"] {
                sk.branch("ObjectType", &[s(kind)], |sk| sk.leaf("Count", &[P::I(n_tex as i32)]));
            }
        }
        sk.branch("ObjectType", &[s("GlobalSettings")], |sk| sk.leaf("Count", &[P::I(1)]));
        if !nodes.is_empty() {
            sk.branch("ObjectType", &[s("Model")], |sk| {
                sk.leaf("Count", &[P::I(nodes.len() as i32)]);
                sk.branch("PropertyTemplate", &[s("FbxNode")], |sk| {
                    sk.branch("Properties70", &[], |sk| {
                        let v3 = |sk: &mut Sink, n: &str, v: [f64; 3]| {
                            sk.leaf("P", &[s(n), s(n), s(""), s("A"), P::D(v[0]), P::D(v[1]), P::D(v[2])]);
                        };
                        v3(sk, "Lcl Translation", [0.0, 0.0, 0.0]);
                        v3(sk, "Lcl Rotation", [0.0, 0.0, 0.0]);
                        v3(sk, "Lcl Scaling", [1.0, 1.0, 1.0]);
                        sk.leaf("P", &[s("RotationOrder"), s("enum"), s(""), s(""), P::I(0)]);
                        sk.leaf("P", &[s("Visibility"), s("Visibility"), s(""), s("A"), P::D(1.0)]);
                    });
                });
            });
        }
        if !geometries.is_empty() {
            sk.branch("ObjectType", &[s("Geometry")], |sk| sk.leaf("Count", &[P::I(geometries.len() as i32)]));
        }
        if !used_mats.is_empty() {
            sk.branch("ObjectType", &[s("Material")], |sk| {
                sk.leaf("Count", &[P::I(used_mats.len() as i32)]);
                sk.branch("PropertyTemplate", &[s("FbxSurfacePhong")], |sk| {
                    sk.branch("Properties70", &[], |sk| {
                        sk.leaf("P", &[s("ShadingModel"), s("KString"), s(""), s(""), s("Phong")]);
                        sk.leaf("P", &[s("DiffuseColor"), s("Color"), s(""), s("A"), P::D(0.8), P::D(0.8), P::D(0.8)]);
                    });
                });
            });
        }
    });

    // which geometries carry material layers: any node using them lists a material
    let geom_users_materials = |gi: usize| -> bool {
        nodes.iter().enumerate().any(|(i, nd)| {
            geom_of[i] == Some(gi) && nd.materials.iter().any(|mid| mat_by_id.get(mid.as_str()).is_some_and(|m| mat_id_of.contains_key(m)))
        })
    };

    // The geometries first (they can refuse a mesh), then the rest of Objects.
    let mut failed: Option<FbxWriteError> = None;
    let mut counters = (0.0, 0.0, 0.0);
    let mut nodes_written = 0.0;
    let mut mats_written = 0.0;
    let mut tex_written = 0.0;
    sk.branch("Objects", &[], |sk| {
        for (gi, g) in geometries.iter().enumerate() {
            if failed.is_some() {
                return;
            }
            let mesh = &scene.meshes[g.mesh];
            let tris = mesh.indices.len() / 3;
            let nv = g.pos.len() / 3;
            let mut poly: Vec<i32> = vec![0; tris * 3];
            for t in 0..tris {
                poly[t * 3] = mesh.indices[t * 3];
                poly[t * 3 + 1] = mesh.indices[t * 3 + 1];
                poly[t * 3 + 2] = !mesh.indices[t * 3 + 2];
            }
            for &v in &mesh.indices {
                if !(v >= 0 && (v as usize) < nv) {
                    failed = Some(FbxWriteError(format!("fbx-write: index {v} outside {nv} vertices in mesh {}", mesh.id)));
                    return;
                }
            }
            counters.0 += 1.0;
            counters.1 += tris as f64;
            counters.2 += nv as f64;
            let has_uv = mesh.uvs.as_ref().is_some_and(|u| u.len() == nv * 2);
            let has_uv2 = has_uv && mesh.uvs2.as_ref().is_some_and(|u| u.len() == nv * 2);
            let has_color = mesh.colors.as_ref().is_some_and(|u| u.len() == nv * 4);
            let per_tri = mesh.tri_material.as_ref().is_some_and(|m| m.len() == tris);
            let any_mat = geom_users_materials(gi);
            let idx: Vec<i32> = mesh.indices.clone();
            sk.branch("Geometry", &[P::L(g.gid), P::S(cls(&mesh.name, "Geometry")), s("Mesh")], |sk| {
                sk.leaf("Properties70", &[]);
                sk.leaf("GeometryVersion", &[P::I(124)]);
                sk.leaf("Vertices", &[P::Da(g.pos.clone())]);
                sk.leaf("PolygonVertexIndex", &[P::Ia(poly.clone())]);
                if let Some(nor) = &g.nor {
                    let mut nn = vec![0.0; tris * 9];
                    for c in 0..tris * 3 {
                        let v = mesh.indices[c] as usize;
                        nn[c * 3] = nor[v * 3];
                        nn[c * 3 + 1] = nor[v * 3 + 1];
                        nn[c * 3 + 2] = nor[v * 3 + 2];
                    }
                    sk.branch("LayerElementNormal", &[P::I(0)], |sk| {
                        sk.leaf("Version", &[P::I(101)]);
                        sk.leaf("Name", &[s("")]);
                        sk.leaf("MappingInformationType", &[s("ByPolygonVertex")]);
                        sk.leaf("ReferenceInformationType", &[s("Direct")]);
                        sk.leaf("Normals", &[P::Da(nn.clone())]);
                    });
                }
                let layer = |sk: &mut Sink, ty: &str, ord: i32, name: &str, data_name: &str, index_name: &str, data: &[f64]| {
                    sk.branch(ty, &[P::I(ord)], |sk| {
                        sk.leaf("Version", &[P::I(101)]);
                        sk.leaf("Name", &[s(name)]);
                        sk.leaf("MappingInformationType", &[s("ByPolygonVertex")]);
                        sk.leaf("ReferenceInformationType", &[s("IndexToDirect")]);
                        sk.leaf(data_name, &[P::Da(data.to_vec())]);
                        sk.leaf(index_name, &[P::Ia(idx.clone())]);
                    });
                };
                if has_uv {
                    layer(sk, "LayerElementUV", 0, "UVMap", "UV", "UVIndex", mesh.uvs.as_deref().unwrap_or(&[]));
                }
                if has_uv2 {
                    layer(sk, "LayerElementUV", 1, "LightMapUV", "UV", "UVIndex", mesh.uvs2.as_deref().unwrap_or(&[]));
                }
                if has_color {
                    layer(sk, "LayerElementColor", 0, "Col", "Colors", "ColorIndex", mesh.colors.as_deref().unwrap_or(&[]));
                }
                if any_mat {
                    sk.branch("LayerElementMaterial", &[P::I(0)], |sk| {
                        sk.leaf("Version", &[P::I(101)]);
                        sk.leaf("Name", &[s("")]);
                        sk.leaf("MappingInformationType", &[s(if per_tri { "ByPolygon" } else { "AllSame" })]);
                        sk.leaf("ReferenceInformationType", &[s("IndexToDirect")]);
                        let mats = if per_tri { mesh.tri_material.clone().unwrap_or_default() } else { vec![0] };
                        sk.leaf("Materials", &[P::Ia(mats)]);
                    });
                }
                sk.branch("Layer", &[P::I(0)], |sk| {
                    sk.leaf("Version", &[P::I(100)]);
                    let el = |sk: &mut Sink, ty: &str| {
                        sk.branch("LayerElement", &[], |sk| {
                            sk.leaf("Type", &[s(ty)]);
                            sk.leaf("TypedIndex", &[P::I(0)]);
                        });
                    };
                    if g.nor.is_some() {
                        el(sk, "LayerElementNormal");
                    }
                    if has_color {
                        el(sk, "LayerElementColor");
                    }
                    if has_uv {
                        el(sk, "LayerElementUV");
                    }
                    if any_mat {
                        el(sk, "LayerElementMaterial");
                    }
                });
                if has_uv2 {
                    sk.branch("Layer", &[P::I(1)], |sk| {
                        sk.leaf("Version", &[P::I(100)]);
                        sk.branch("LayerElement", &[], |sk| {
                            sk.leaf("Type", &[s("LayerElementUV")]);
                            sk.leaf("TypedIndex", &[P::I(1)]);
                        });
                    });
                }
            });
        }
        if failed.is_some() {
            return;
        }
        for (i, nd) in nodes.iter().enumerate() {
            let d = &locals[i].d;
            let kind = if geom_of[i].is_some() { "Mesh" } else { "Null" };
            sk.branch("Model", &[P::L(node_id[i]), P::S(cls(&nd.name, "Model")), s(kind)], |sk| {
                sk.leaf("Version", &[P::I(232)]);
                sk.branch("Properties70", &[], |sk| {
                    let v3 = |sk: &mut Sink, n: &str, v: [f64; 3]| {
                        sk.leaf("P", &[s(n), s(n), s(""), s("A"), P::D(v[0]), P::D(v[1]), P::D(v[2])]);
                    };
                    if d.t.iter().any(|x| *x != 0.0) {
                        v3(sk, "Lcl Translation", d.t);
                    }
                    if d.r.iter().any(|x| *x != 0.0) {
                        v3(sk, "Lcl Rotation", d.r);
                    }
                    if d.s.iter().any(|x| *x != 1.0) {
                        v3(sk, "Lcl Scaling", d.s);
                    }
                });
                sk.leaf("Shading", &[P::C(true)]);
                sk.leaf("Culling", &[s("CullingOff")]);
            });
            nodes_written += 1.0;
        }
        for &mi in &used_mats {
            let m = &scene.materials[mi];
            let c: Vec<f64> = match &m.color {
                Some(col) if col.len() >= 3 => {
                    col[..3].iter().map(|x| if x.is_finite() { js::min(1.0, js::max(0.0, *x)) } else { 0.8 }).collect()
                }
                _ => vec![0.8, 0.8, 0.8],
            };
            let op = match m.opacity {
                Some(o) if o.is_finite() => js::min(1.0, js::max(0.0, o)),
                _ => 1.0,
            };
            let lin: Vec<f64> = c.iter().map(|x| to_linear(*x)).collect();
            let mid = mat_id_of.get(&mi).copied().unwrap_or(0);
            sk.branch("Material", &[P::L(mid), P::S(cls(&m.name, "Material")), s("")], |sk| {
                sk.leaf("Version", &[P::I(102)]);
                sk.leaf("ShadingModel", &[s("phong")]);
                sk.leaf("MultiLayer", &[P::I(0)]);
                sk.branch("Properties70", &[], |sk| {
                    sk.leaf("P", &[s("DiffuseColor"), s("Color"), s(""), s("A"), P::D(lin[0]), P::D(lin[1]), P::D(lin[2])]);
                    sk.leaf("P", &[s("AmbientColor"), s("Color"), s(""), s("A"), P::D(0.0), P::D(0.0), P::D(0.0)]);
                    sk.leaf("P", &[s("SpecularColor"), s("Color"), s(""), s("A"), P::D(0.1), P::D(0.1), P::D(0.1)]);
                    sk.leaf("P", &[s("Shininess"), s("Number"), s(""), s("A"), P::D(20.0)]);
                    if op < 1.0 {
                        sk.leaf("P", &[s("Opacity"), s("double"), s("Number"), s(""), P::D(op)]);
                    }
                });
            });
            mats_written += 1.0;
        }
        for key in &tex_order {
            let Some(t) = tex_of.get(key) else { continue };
            let im = &scene.images[t.image];
            let file = clean(&im.name, Some("picture.png"));
            sk.branch("Video", &[P::L(t.vid), P::S(cls(&file, "Video")), s("Clip")], |sk| {
                sk.leaf("Type", &[s("Clip")]);
                sk.branch("Properties70", &[], |sk| sk.leaf("P", &[s("Path"), s("KString"), s("XRefUrl"), s(""), s(&file)]));
                sk.leaf("UseMipMap", &[P::I(0)]);
                sk.leaf("Filename", &[s(&file)]);
                sk.leaf("RelativeFilename", &[s(&file)]);
                sk.leaf("Content", &[P::R(im.bytes.clone())]);
            });
            sk.branch("Texture", &[P::L(t.tid), P::S(cls(&file, "Texture")), s("")], |sk| {
                sk.leaf("Type", &[s("TextureVideoClip")]);
                sk.leaf("Version", &[P::I(202)]);
                sk.leaf("TextureName", &[P::S(cls(&file, "Texture"))]);
                sk.branch("Properties70", &[], |sk| {
                    if !t.uv_set.is_empty() {
                        sk.leaf("P", &[s("UVSet"), s("KString"), s(""), s(""), s(&t.uv_set)]);
                    }
                });
                sk.leaf("Media", &[P::S(cls(&file, "Video"))]);
                sk.leaf("FileName", &[s(&file)]);
                sk.leaf("RelativeFilename", &[s(&file)]);
            });
            tex_written += 1.0;
        }
    });
    if let Some(e) = failed {
        return Err(e);
    }
    report.meshes = counters.0;
    report.triangles = counters.1;
    report.vertices = counters.2;
    report.nodes = nodes_written;
    report.materials = mats_written;
    report.textures = tex_written;

    sk.branch("Connections", &[], |sk| {
        for (i, nd) in nodes.iter().enumerate() {
            let parent = parent_ok(nd, i).map_or(0, |p| node_id[p]);
            sk.leaf("C", &[s("OO"), P::L(node_id[i]), P::L(parent)]);
            if let Some(g) = geom_of[i] {
                sk.leaf("C", &[s("OO"), P::L(geometries[g].gid), P::L(node_id[i])]);
            }
            for mid in &nd.materials {
                if let Some(mi) = mat_by_id.get(mid.as_str()).and_then(|m| mat_id_of.get(m)) {
                    sk.leaf("C", &[s("OO"), P::L(*mi), P::L(node_id[i])]);
                }
            }
        }
        for key in &tex_order {
            if let Some(t) = tex_of.get(key) {
                sk.leaf("C", &[s("OO"), P::L(t.vid), P::L(t.tid)]);
            }
        }
        for &mi in &used_mats {
            let m = &scene.materials[mi];
            for t in &m.textures {
                if let Some(tx) = tex_of.get(&tex_key(t)) {
                    sk.leaf("C", &[s("OP"), P::L(tx.tid), P::L(mat_id_of.get(&mi).copied().unwrap_or(0)), s(&t.slot)]);
                }
            }
        }
    });
    sk.branch("Takes", &[], |sk| sk.leaf("Current", &[s("")]));

    sk.zeros(NUL13);
    sk.bytes(&[0xfa, 0xbc, 0xab, 0x09, 0xd0, 0xc8, 0xd4, 0x66, 0xb1, 0x76, 0xfb, 0x83, 0x1c, 0xf7, 0x26, 0x7e]);
    sk.zeros(4);
    let pad = match (16 - (sk.pos() % 16)) % 16 {
        0 => 16,
        p => p,
    };
    sk.zeros(pad);
    sk.u32(VERSION as u32);
    sk.zeros(120);
    sk.bytes(&[0xf8, 0x5a, 0x8c, 0x6a, 0xde, 0xf5, 0xd9, 0x7e, 0xec, 0xe9, 0x0c, 0xe3, 0x75, 0x8f, 0x29, 0x0b]);
    Ok((sk.buf, report))
}
