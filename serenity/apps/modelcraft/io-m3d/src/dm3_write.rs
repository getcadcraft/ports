//! `io/3dm/write.js` (cc-3dm, MW.948): a `.3dm` file (archive version 50, opened by version 5 and later) from plain exact
//! geometry: B-reps with trims, NURBS curves and surfaces, meshes, layers and object names and colours. The chunk and record
//! layouts are the ones `dm3_objects` reads, written the other way round. Every number is 64-bit except a mesh's vertex
//! list (32-bit, as the format's plain mesh record holds it). Millimetres.
//!
//! The JavaScript throws `Error('3dm.number')` for a number that is not finite and `Error('3dm.type')` for an object type it
//! does not write; here those are the `Err` strings.

/// `VERSION`
pub const VERSION: u32 = 50;
/// The layout revision the records follow (a date, as the format numbers its writers).
const LAYOUT: u32 = 201_004_095;
const UNSET: f64 = -1.23432101234321e+308;

mod tcs {
    pub const CRC: u32 = 0x8000;
    pub const COMMENT: u32 = 0x0000_0001;
    pub const END: u32 = 0x0000_7fff;
    pub const ANON: u32 = 0x4000_8000;
    pub const PROPERTIES: u32 = 0x1000_0014;
    pub const SETTINGS: u32 = 0x1000_0015;
    pub const BITMAP: u32 = 0x1000_0016;
    pub const MAPPING: u32 = 0x1000_0025;
    pub const MATERIAL: u32 = 0x1000_0010;
    pub const LINETYPE: u32 = 0x1000_0023;
    pub const LAYER: u32 = 0x1000_0011;
    pub const GROUP: u32 = 0x1000_0018;
    pub const FONT: u32 = 0x1000_0019;
    pub const DIMSTYLE: u32 = 0x1000_0020;
    pub const LIGHT: u32 = 0x1000_0012;
    pub const HATCH: u32 = 0x1000_0022;
    pub const IDEF: u32 = 0x1000_0021;
    pub const OBJECT: u32 = 0x1000_0013;
    pub const HISTORY: u32 = 0x1000_0026;
    pub const ENDOFTABLE: u32 = 0xffff_ffff;
    pub const USER_TABLE: u32 = 0x1000_0017;
    pub const USER_TABLE_UUID: u32 = 0x2000_8080;
    pub const USER_TABLE_HEADER: u32 = 0x2000_8082;
    pub const USER_RECORD: u32 = 0x2000_0081;
    pub const USERDATA: u32 = 0x0002_7ffd;
    pub const USERDATA_HEADER: u32 = 0x0002_fff9;
    pub const ATTRIBUTES_USERDATA: u32 = 0x0200_0073;
    pub const LAYER_RECORD: u32 = 0x2000_8050;
    pub const OBJECT_RECORD: u32 = 0x2000_8070;
    pub const UNITS: u32 = 0x2000_8031;
    pub const APPLICATION: u32 = 0x2000_8024;
    pub const ONVERSION: u32 = 0xa000_0026;
    pub const RECORD_TYPE: u32 = 0x8200_0071;
    pub const ATTRIBUTES: u32 = 0x0200_8072;
    pub const RECORD_END: u32 = 0x8200_007f;
    pub const CLASS: u32 = 0x0002_7ffa;
    pub const CLASS_UUID: u32 = 0x0002_fffb;
    pub const CLASS_DATA: u32 = 0x0002_fffc;
    pub const CLASS_END: u32 = 0x8002_7fff;
}

const C_NURBS_CURVE: &str = "4ED7D4DD-E947-11D3-BFE5-0010830122F0";
const C_LINE_CURVE: &str = "4ED7D4DB-E947-11D3-BFE5-0010830122F0";
const C_ARC_CURVE: &str = "CF33BE2A-09B4-11D4-BFFB-0010830122F0";
const C_NURBS_SURFACE: &str = "4ED7D4DE-E947-11D3-BFE5-0010830122F0";
const C_PLANE_SURFACE: &str = "4ED7D4DF-E947-11D3-BFE5-0010830122F0";
const C_REV_SURFACE: &str = "A16220D3-163B-11D4-8000-0010830122F0";
const C_BREP: &str = "60B5DBC5-E660-11D3-BFE4-0010830122F0";
const C_MESH: &str = "4ED7D4E4-E947-11D3-BFE5-0010830122F0";
const C_LAYER: &str = "95809813-E985-11D3-BFE5-0010830122F0";

type W<T> = Result<T, String>;

fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    for n in 0..256u32 {
        let mut c = n;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        t[n as usize] = c;
    }
    t
}

struct Open {
    crc: bool,
    sum: u32,
}

/// Bytes with chunks: a chunk's length is patched when it closes; its CRC covers the bytes written into it directly (not its
/// sub-chunks).
struct Out {
    buf: Vec<u8>,
    open: Vec<Open>,
    table: [u32; 256],
}

impl Out {
    fn new() -> Self {
        Out { buf: Vec::with_capacity(1 << 16), open: Vec::new(), table: crc_table() }
    }
    /// bytes from `from` to here belong to the open chunk's CRC
    fn own(&mut self, from: usize) {
        let Some(c) = self.open.last_mut() else { return };
        if !c.crc {
            return;
        }
        let mut x = c.sum;
        for i in from..self.buf.len() {
            x = self.table[((x ^ u32::from(self.buf[i])) & 0xff) as usize] ^ (x >> 8);
        }
        c.sum = x;
    }
    fn bytes(&mut self, a: &[u8]) {
        let at = self.buf.len();
        self.buf.extend_from_slice(a);
        self.own(at);
    }
    fn u8(&mut self, v: i64) {
        self.bytes(&[v as u8]);
    }
    fn bool(&mut self, v: bool) {
        self.u8(i64::from(v));
    }
    fn u16(&mut self, v: i64) {
        self.bytes(&(v as u16).to_le_bytes());
    }
    fn i16(&mut self, v: i64) {
        self.bytes(&(v as i16).to_le_bytes());
    }
    fn i32(&mut self, v: i64) {
        self.bytes(&(v as i32).to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f64) {
        self.bytes(&(v as f32).to_le_bytes());
    }
    fn f64(&mut self, v: f64) -> W<()> {
        if !v.is_finite() {
            return Err("3dm.number".into());
        }
        self.bytes(&v.to_le_bytes());
        Ok(())
    }
    fn f64s(&mut self, a: &[f64]) -> W<()> {
        for v in a {
            self.f64(*v)?;
        }
        Ok(())
    }
    fn point(&mut self, p: &[f64]) -> W<()> {
        self.f64(p.first().copied().unwrap_or(f64::NAN))?;
        self.f64(p.get(1).copied().unwrap_or(f64::NAN))?;
        self.f64(if p.len() > 2 { p[2] } else { 0.0 })
    }
    fn interval(&mut self, t: &[f64; 2]) -> W<()> {
        self.f64(t[0])?;
        self.f64(t[1])
    }
    /// "not set": readers work it out from the geometry
    fn empty_box(&mut self) -> W<()> {
        self.f64s(&[1.0, 0.0, 0.0, -1.0, 0.0, 0.0])
    }
    fn uuid(&mut self, s: &str) {
        let h: String = s.chars().filter(|c| *c != '-').collect();
        let part = |a: usize, b: usize| u32::from_str_radix(h.get(a..b).unwrap_or("0"), 16).unwrap_or(0);
        self.u32(part(0, 8));
        self.u16(i64::from(part(8, 12)));
        self.u16(i64::from(part(12, 16)));
        let mut i = 16;
        while i < 32 {
            self.u8(i64::from(part(i, i + 2)));
            i += 2;
        }
    }
    fn wstring(&mut self, s: &str) {
        let u: Vec<u16> = s.encode_utf16().collect();
        if u.is_empty() {
            self.u32(0);
            return;
        }
        self.u32(u.len() as u32 + 1);
        for c in u {
            self.u16(i64::from(c));
        }
        self.u16(0);
    }
    fn u64(&mut self, v: u64) {
        self.u32((v % 4_294_967_296) as u32);
        self.u32((v / 4_294_967_296) as u32);
    }
    /// A chunk of typecode `tc` around what `body` writes.
    fn chunk(&mut self, tc: u32, body: impl FnOnce(&mut Out) -> W<()>) -> W<()> {
        // the header is not part of the parent's CRC
        let keep = self.open.last().map(|p| p.crc);
        if let Some(p) = self.open.last_mut() {
            p.crc = false;
        }
        self.u32(tc);
        let at = self.buf.len();
        self.u64(0);
        self.open.push(Open { crc: tc & tcs::CRC != 0, sum: 0xffff_ffff });
        let r = body(self);
        let c = self.open.pop();
        r?;
        if let Some(c) = c {
            if c.crc {
                self.u32(c.sum ^ 0xffff_ffff);
            }
        }
        let len = (self.buf.len() - at - 8) as u64;
        self.buf[at..at + 4].copy_from_slice(&((len % 4_294_967_296) as u32).to_le_bytes());
        self.buf[at + 4..at + 8].copy_from_slice(&((len / 4_294_967_296) as u32).to_le_bytes());
        if let (Some(p), Some(k)) = (self.open.last_mut(), keep) {
            p.crc = k;
        }
        Ok(())
    }
    fn short(&mut self, tc: u32, v: u64) {
        let keep = self.open.last().map(|p| p.crc);
        if let Some(p) = self.open.last_mut() {
            p.crc = false;
        }
        self.u32(tc);
        self.u64(v);
        if let (Some(p), Some(k)) = (self.open.last_mut(), keep) {
            p.crc = k;
        }
    }
}

const USER_STRINGS: &str = "CE28DE29-F4C5-4FAA-A50A-C3A6849B6329";
const DOCUMENT_STRINGS: &str = "06F3218E-F5EC-4F6C-B74C-14583F0ED7BC";
/// The application id the format's own user string list is saved under.
const USER_STRINGS_APP: &str = "17B3ECDA-17BA-4E45-9E67-A2B8D9BE520D";

/// Where a user text entry belongs: the object's attributes or its geometry (`on`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextOn {
    Attributes,
    Geometry,
}

/// A user text entry `{ key, value, on? }`.
#[derive(Clone, Debug)]
pub struct WText {
    pub key: String,
    pub value: String,
    /// `None`: the attributes
    pub on: Option<TextOn>,
}

/// `pairs(list)`: key and value pairs that can be written: a key is needed, the value may be empty.
fn pairs(list: &[WText]) -> Vec<&WText> {
    list.iter().filter(|t| !t.key.is_empty()).collect()
}

/// `userStrings(o, list)`: a user data item holding key and value strings: its header (ids, copy count, transform,
/// versions), then the list.
fn user_strings(o: &mut Out, list: &[&WText]) -> W<()> {
    o.chunk(tcs::USERDATA, |o| {
        o.u8(0x22);
        o.chunk(tcs::USERDATA_HEADER, |o| {
            o.uuid(USER_STRINGS);
            o.uuid(USER_STRINGS);
            o.i32(1);
            o.f64s(&[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0])?;
            o.uuid(USER_STRINGS_APP);
            o.bool(false);
            o.i32(i64::from(VERSION));
            o.i32(i64::from(LAYOUT));
            Ok(())
        })?;
        o.chunk(tcs::ANON, |o| {
            o.chunk(tcs::ANON, |o| {
                o.i32(1);
                o.i32(0);
                o.i32(list.len() as i64);
                for t in list {
                    o.chunk(tcs::ANON, |o| {
                        o.i32(1);
                        o.i32(0);
                        o.wstring(&t.key);
                        o.wstring(&t.value);
                        Ok(())
                    })?;
                }
                Ok(())
            })
        })
    })
}

/// One class record: its id, its data, the closing mark; `user_text` is the record's own user strings.
fn record(o: &mut Out, cls: &str, data: impl FnOnce(&mut Out) -> W<()>, user_text: &[WText]) -> W<()> {
    o.chunk(tcs::CLASS, |o| {
        o.chunk(tcs::CLASS_UUID, |o| {
            o.uuid(cls);
            Ok(())
        })?;
        o.chunk(tcs::CLASS_DATA, data)?;
        let list = pairs(user_text);
        if !list.is_empty() {
            user_strings(o, &list)?;
        }
        o.short(tcs::CLASS_END, 0);
        Ok(())
    })
}

// ---------------------------------------------------------------------------------------------------- input

/// A curve: `{ kind: 'line' | 'arc' | 'nurbs', ... }`. A curve in a face's (u, v) has 2 numbers a point (`dim: 2` on lines).
#[derive(Clone, Debug)]
pub enum WCurve {
    Line {
        a: Vec<f64>,
        b: Vec<f64>,
        t: [f64; 2],
        dim: i64,
    },
    /// angles in radians, the parameter is the angle
    Arc {
        o: [f64; 3],
        x: [f64; 3],
        y: [f64; 3],
        r: f64,
        t: [f64; 2],
    },
    /// `knots` full and clamped; `w` weights or none
    Nurbs {
        deg: usize,
        knots: Vec<f64>,
        cvs: Vec<Vec<f64>>,
        w: Option<Vec<f64>>,
    },
}

/// A surface: `{ kind: 'plane' | 'rev' | 'nurbs', ... }`.
#[derive(Clone, Debug)]
pub enum WSurface {
    /// point = o + u x + v y
    Plane {
        o: [f64; 3],
        x: [f64; 3],
        y: [f64; 3],
        u: [f64; 2],
        v: [f64; 2],
    },
    /// the profile turned about (o, z), u = angle from x
    Rev {
        o: [f64; 3],
        z: [f64; 3],
        x: [f64; 3],
        angle: [f64; 2],
        profile: WCurve,
    },
    Nurbs {
        deg_u: usize,
        deg_v: usize,
        knots_u: Vec<f64>,
        knots_v: Vec<f64>,
        cvs: Vec<Vec<Vec<f64>>>,
        w: Option<Vec<Vec<f64>>>,
    },
}

#[derive(Clone, Debug)]
pub struct WVertex {
    pub p: [f64; 3],
    pub tol: f64,
}
#[derive(Clone, Debug)]
pub struct WEdge {
    pub curve: WCurve,
    pub vi: [usize; 2],
    pub tol: f64,
}
/// `{ curve (in (u, v), running the way the loop goes), edge (index, -1 for a point of the surface), vertices: [start, end],
/// rev (against the edge's direction), iso (0 … 6), tol }`
#[derive(Clone, Debug)]
pub struct WTrim {
    pub curve: WCurve,
    pub edge: i64,
    pub vertices: [i64; 2],
    pub rev: bool,
    pub iso: i64,
    pub tol: f64,
}
#[derive(Clone, Debug)]
pub struct WLoop {
    pub outer: bool,
    pub trims: Vec<WTrim>,
}
#[derive(Clone, Debug)]
pub struct WFace {
    pub surface: usize,
    /// the face's normal is against the surface's
    pub rev: bool,
    pub loops: Vec<WLoop>,
}
#[derive(Clone, Debug)]
pub struct WBrep {
    pub vertices: Vec<WVertex>,
    pub edges: Vec<WEdge>,
    pub surfaces: Vec<WSurface>,
    pub faces: Vec<WFace>,
}

/// What an object is.
#[derive(Clone, Debug)]
pub enum WBody {
    Brep(WBrep),
    Curve(WCurve),
    Surface(WSurface),
    /// `positions` (x y z …), `indices` (triangles), `normals` (one per vertex)
    Mesh {
        positions: Vec<f64>,
        indices: Vec<u32>,
        normals: Option<Vec<f64>>,
    },
    /// a type the writer does not know (`3dm.type`)
    Other,
}

#[derive(Clone, Debug)]
pub struct WObject {
    pub name: Option<String>,
    /// layer index (one that is out of range is written as layer 0)
    pub layer: i64,
    pub color: Option<[u8; 3]>,
    pub hidden: bool,
    pub user_text: Vec<WText>,
    pub body: WBody,
}

#[derive(Clone, Debug)]
pub struct WLayer {
    pub name: String,
    /// `None`: written black with the id group 0003, so reading it back gives none
    pub color: Option<[u8; 3]>,
    /// the index of the parent layer
    pub parent: Option<usize>,
    pub hidden: bool,
}

/// `write3dm({ application, tolerance, layers, objects })`
#[derive(Clone, Debug)]
pub struct Write3dm {
    pub application: String,
    pub tolerance: f64,
    pub layers: Vec<WLayer>,
    pub objects: Vec<WObject>,
    /// the document's user text
    pub user_text: Vec<WText>,
}

impl Default for Write3dm {
    fn default() -> Self {
        Write3dm { application: "CadCraft".into(), tolerance: 0.001, layers: Vec::new(), objects: Vec::new(), user_text: Vec::new() }
    }
}

// ------------------------------------------------------------------------------------------------------ curves

/// the format drops the two end knots
fn knots_out(o: &mut Out, knots: &[f64]) -> W<()> {
    o.i32(knots.len() as i64 - 2);
    for k in knots.iter().take(knots.len().saturating_sub(1)).skip(1) {
        o.f64(*k)?;
    }
    Ok(())
}

fn cross(x: &[f64; 3], y: &[f64; 3]) -> [f64; 3] {
    [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]]
}

fn plane(o: &mut Out, origin: &[f64; 3], x: &[f64; 3], y: &[f64; 3], z: &[f64; 3]) -> W<()> {
    o.point(origin)?;
    o.point(x)?;
    o.point(y)?;
    o.point(z)?;
    o.f64(z[0])?;
    o.f64(z[1])?;
    o.f64(z[2])?;
    o.f64(-(z[0] * origin[0] + z[1] * origin[1] + z[2] * origin[2]))
}

/// `curve(o, c)`
fn curve(o: &mut Out, c: &WCurve, ut: &[WText]) -> W<()> {
    match c {
        WCurve::Line { a, b, t, dim } => record(
            o,
            C_LINE_CURVE,
            |o| {
                o.u8(0x10);
                o.point(a)?;
                o.point(b)?;
                o.interval(t)?;
                o.i32(if *dim == 2 { 2 } else { 3 });
                Ok(())
            },
            ut,
        ),
        WCurve::Arc { o: org, x, y, r, t } => record(
            o,
            C_ARC_CURVE,
            |o| {
                let z = cross(x, y);
                let at = |a: f64| -> [f64; 3] { [0, 1, 2].map(|k| org[k] + r * (x[k] * a.cos() + y[k] * a.sin())) };
                o.u8(0x10);
                plane(o, org, x, y, &z)?;
                o.f64(*r)?;
                o.point(&at(0.0))?;
                o.point(&at(std::f64::consts::PI / 2.0))?;
                o.point(&at(std::f64::consts::PI))?;
                o.interval(t)?;
                o.interval(t)?;
                o.i32(3);
                Ok(())
            },
            ut,
        ),
        WCurve::Nurbs { deg, knots, cvs, w } => record(
            o,
            C_NURBS_CURVE,
            |o| {
                let n = cvs.len();
                let dim = cvs.first().map(Vec::len).ok_or_else(|| "3dm.number".to_string())?;
                let rat = w.is_some();
                o.u8(0x10);
                o.i32(dim as i64);
                o.i32(i64::from(rat));
                o.i32(*deg as i64 + 1);
                o.i32(n as i64);
                o.i32(0);
                o.i32(0);
                o.empty_box()?;
                knots_out(o, knots)?;
                o.i32(n as i64);
                for i in 0..n {
                    let wi = w.as_ref().map_or(1.0, |w| w.get(i).copied().unwrap_or(f64::NAN));
                    for k in 0..dim {
                        o.f64(cvs[i].get(k).copied().unwrap_or(f64::NAN) * wi)?;
                    }
                    if rat {
                        o.f64(wi)?;
                    }
                }
                Ok(())
            },
            ut,
        ),
    }
}

// ---------------------------------------------------------------------------------------------------- surfaces

fn surface(o: &mut Out, s: &WSurface, ut: &[WText]) -> W<()> {
    match s {
        WSurface::Plane { o: org, x, y, u, v } => record(
            o,
            C_PLANE_SURFACE,
            |o| {
                let z = cross(x, y);
                o.u8(0x11);
                plane(o, org, x, y, &z)?;
                o.interval(u)?;
                o.interval(v)?;
                o.interval(u)?;
                o.interval(v)
            },
            ut,
        ),
        WSurface::Rev { o: org, z, angle, profile, .. } => record(
            o,
            C_REV_SURFACE,
            |o| {
                o.u8(0x20);
                o.point(org)?;
                o.point(&[org[0] + z[0], org[1] + z[1], org[2] + z[2]])?;
                o.interval(angle)?;
                o.interval(angle)?;
                o.empty_box()?;
                o.i32(0);
                o.u8(1);
                curve(o, profile, &[])
            },
            ut,
        ),
        WSurface::Nurbs { deg_u, deg_v, knots_u, knots_v, cvs, w } => record(
            o,
            C_NURBS_SURFACE,
            |o| {
                let nu = cvs.len();
                let nv = cvs.first().map(Vec::len).ok_or_else(|| "3dm.number".to_string())?;
                let rat = w.is_some();
                o.u8(0x10);
                o.i32(3);
                o.i32(i64::from(rat));
                o.i32(*deg_u as i64 + 1);
                o.i32(*deg_v as i64 + 1);
                o.i32(nu as i64);
                o.i32(nv as i64);
                o.i32(0);
                o.i32(0);
                o.empty_box()?;
                knots_out(o, knots_u)?;
                knots_out(o, knots_v)?;
                o.i32((nu * nv) as i64);
                for i in 0..nu {
                    for j in 0..nv {
                        let wi = w.as_ref().map_or(1.0, |w| w.get(i).and_then(|r| r.get(j)).copied().unwrap_or(f64::NAN));
                        for k in 0..3 {
                            o.f64(cvs[i][j].get(k).copied().unwrap_or(f64::NAN) * wi)?;
                        }
                        if rat {
                            o.f64(wi)?;
                        }
                    }
                }
                Ok(())
            },
            ut,
        ),
    }
}

// ------------------------------------------------------------------------------------------------------- B-rep

fn int_array(o: &mut Out, a: &[usize]) {
    o.i32(a.len() as i64);
    for v in a {
        o.i32(*v as i64);
    }
}

/// `list(o, minor, items, item, after)`
fn list<T>(
    o: &mut Out,
    minor: i64,
    items: &[T],
    mut item: impl FnMut(&mut Out, &T, usize) -> W<()>,
    after: impl FnOnce(&mut Out),
) -> W<()> {
    o.chunk(tcs::ANON, |o| {
        o.u8(0x10 | minor);
        o.i32(items.len() as i64);
        for (i, x) in items.iter().enumerate() {
            item(o, x, i)?;
        }
        after(o);
        Ok(())
    })
}

fn domain_of(c: &WCurve) -> [f64; 2] {
    match c {
        WCurve::Nurbs { deg, knots, .. } => {
            let g = |i: i64| if i < 0 { f64::NAN } else { knots.get(i as usize).copied().unwrap_or(f64::NAN) };
            [g(*deg as i64), g(knots.len() as i64 - 1 - *deg as i64)]
        }
        WCurve::Line { t, .. } | WCurve::Arc { t, .. } => *t,
    }
}

struct FlatTrim<'a> {
    t: &'a WTrim,
    c2i: usize,
    li: usize,
}

fn brep(o: &mut Out, b: &WBrep) -> W<()> {
    // flatten: trims and loops are numbered over the whole body; an edge lists its trims, a vertex its edges
    let mut c2: Vec<&WCurve> = Vec::new();
    let mut tt: Vec<FlatTrim> = Vec::new();
    let mut ll: Vec<(Vec<usize>, i64, usize)> = Vec::new();
    let mut ff: Vec<(Vec<usize>, usize, bool)> = Vec::new();
    let mut edge_trims: Vec<Vec<usize>> = vec![Vec::new(); b.edges.len()];
    for (fi, f) in b.faces.iter().enumerate() {
        let mut li = Vec::new();
        for lp in &f.loops {
            let mut ti = Vec::new();
            for t in &lp.trims {
                let i = tt.len();
                tt.push(FlatTrim { t, c2i: c2.len(), li: ll.len() });
                c2.push(&t.curve);
                if t.edge >= 0 {
                    edge_trims.get_mut(t.edge as usize).ok_or_else(|| "3dm.type".to_string())?.push(i);
                }
                ti.push(i);
            }
            li.push(ll.len());
            ll.push((ti, if lp.outer { 1 } else { 2 }, fi));
        }
        ff.push((li, f.surface, f.rev));
    }
    let mut vertex_edges: Vec<Vec<usize>> = vec![Vec::new(); b.vertices.len()];
    for (i, e) in b.edges.iter().enumerate() {
        vertex_edges.get_mut(e.vi[0]).ok_or_else(|| "3dm.type".to_string())?.push(i);
        vertex_edges.get_mut(e.vi[1]).ok_or_else(|| "3dm.type".to_string())?.push(i);
    }
    let trim_type = |i: usize| -> i64 {
        let t = tt[i].t;
        if t.edge < 0 {
            4
        } else {
            let et = &edge_trims[t.edge as usize];
            if et.len() == 1 {
                1
            } else if et.iter().any(|j| *j != i && tt[*j].li == tt[i].li) {
                3
            } else {
                2
            }
        }
    };
    fn array<T>(o: &mut Out, items: &[T], write: impl Fn(&mut Out, &T) -> W<()>) -> W<()> {
        o.chunk(tcs::ANON, |o| {
            o.u8(0x10);
            o.i32(items.len() as i64);
            for x in items {
                o.i32(1);
                write(o, x)?;
            }
            Ok(())
        })
    }

    o.u8(0x32);
    array(o, &c2, |o, c| curve(o, c, &[]))?;
    let edge_curves: Vec<&WCurve> = b.edges.iter().map(|e| &e.curve).collect();
    array(o, &edge_curves, |o, c| curve(o, c, &[]))?;
    array(o, &b.surfaces, |o, s| surface(o, s, &[]))?;
    list(
        o,
        0,
        &b.vertices,
        |o, v, i| {
            o.i32(i as i64);
            o.point(&v.p)?;
            int_array(o, &vertex_edges[i]);
            o.f64(v.tol)
        },
        |_| {},
    )?;
    list(
        o,
        0,
        &b.edges,
        |o, e, i| {
            let d = domain_of(&e.curve);
            o.i32(i as i64);
            o.i32(i as i64);
            o.i32(0);
            o.interval(&d)?;
            o.i32(e.vi[0] as i64);
            o.i32(e.vi[1] as i64);
            int_array(o, &edge_trims[i]);
            o.f64(e.tol)?;
            o.interval(&d)
        },
        |_| {},
    )?;
    list(
        o,
        0,
        &tt,
        |o, ft, i| {
            let t = ft.t;
            let d = domain_of(&t.curve);
            o.i32(i as i64);
            o.i32(ft.c2i as i64);
            o.interval(&d)?;
            o.i32(if t.edge < 0 { -1 } else { t.edge });
            o.i32(t.vertices[0]);
            o.i32(t.vertices[1]);
            o.i32(i64::from(t.rev));
            o.i32(trim_type(i));
            o.i32(t.iso);
            o.i32(ft.li as i64);
            o.f64(t.tol)?;
            o.f64(t.tol)?;
            o.interval(&d)?;
            for _ in 0..8 {
                o.u8(0);
            }
            for _ in 0..24 {
                o.u8(0);
            }
            o.f64(UNSET)?;
            o.f64(UNSET)
        },
        |_| {},
    )?;
    list(
        o,
        0,
        &ll,
        |o, l, i| {
            o.i32(i as i64);
            int_array(o, &l.0);
            o.i32(l.1);
            o.i32(l.2 as i64);
            Ok(())
        },
        |_| {},
    )?;
    let nf = ff.len();
    list(
        o,
        1,
        &ff,
        |o, f, i| {
            o.i32(i as i64);
            int_array(o, &f.0);
            o.i32(f.1 as i64);
            o.i32(i64::from(f.2));
            o.i32(0);
            Ok(())
        },
        |o| {
            for _ in 0..nf * 16 {
                o.u8(0);
            }
        },
    )?;
    o.empty_box()?;
    for _ in 0..2 {
        o.chunk(tcs::ANON, |o| {
            for _ in 0..nf {
                o.u8(0);
            }
            Ok(())
        })?; // no saved render or analysis meshes
    }
    o.i32(0); // whether the body is closed: the reading program works it out
    Ok(())
}

// -------------------------------------------------------------------------------------------------------- mesh

fn crc32(table: &[u32; 256], bytes: &[u8]) -> u32 {
    let mut x = 0xffff_ffffu32;
    for b in bytes {
        x = table[((x ^ u32::from(*b)) & 0xff) as usize] ^ (x >> 8);
    }
    x ^ 0xffff_ffff
}

/// `normalsOf(m, nv)`: the caller's vertex normals as the file's plain mesh record holds them (32-bit), or none.
fn normals_of(normals: Option<&[f64]>, nv: usize) -> Option<Vec<u8>> {
    let n = normals?;
    if nv == 0 || n.len() != nv * 3 {
        return None;
    }
    let mut out = Vec::with_capacity(nv * 12);
    for x in n {
        // `N[i] || 0`
        let v = if *x == 0.0 || x.is_nan() { 0.0 } else { *x };
        out.extend_from_slice(&(v as f32).to_le_bytes());
    }
    Some(out)
}

fn mesh(o: &mut Out, positions: &[f64], indices: &[u32], normals: Option<&[f64]>, ut: &[WText]) -> W<()> {
    let nv = positions.len() / 3;
    let nf = indices.len() / 3;
    let size = if nv < 256 {
        1
    } else if nv < 65536 {
        2
    } else {
        4
    };
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut vb: Vec<u8> = Vec::with_capacity(nv * 12);
    for (i, p) in positions.iter().enumerate().take(nv * 3) {
        if !p.is_finite() {
            return Err("3dm.number".into());
        }
        vb.extend_from_slice(&(*p as f32).to_le_bytes());
        let v = f64::from(*p as f32);
        if v < lo[i % 3] {
            lo[i % 3] = v;
        }
        if v > hi[i % 3] {
            hi[i % 3] = v;
        }
    }
    let table = crc_table();
    let stored = |o: &mut Out, bytes: Option<&[u8]>| {
        o.u32(bytes.map_or(0, |b| b.len() as u32));
        if let Some(b) = bytes {
            o.u32(crc32(&table, b));
            o.u8(0);
            o.bytes(b);
        }
    };
    record(
        o,
        C_MESH,
        |o| {
            o.u8(0x30);
            o.i32(nv as i64);
            o.i32(nf as i64);
            for _ in 0..10 {
                o.f64(UNSET)?;
            }
            for v in lo.iter().chain(hi.iter()) {
                o.f32(*v);
            }
            for v in [1.0, 1.0, 1.0, -1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0] {
                o.f32(v); // normal and texture boxes: not set
            }
            o.i32(-1); // closed or not: not worked out
            o.u8(0); // no meshing settings
            for _ in 0..4 {
                o.u8(0);
            }
            o.i32(size);
            let put = |o: &mut Out, v: u32| match size {
                1 => o.u8(i64::from(v)),
                2 => o.u16(i64::from(v)),
                _ => o.i32(i64::from(v)),
            };
            for i in 0..nf {
                let g = |k: usize| indices.get(i * 3 + k).copied().unwrap_or(0);
                put(o, g(0));
                put(o, g(1));
                put(o, g(2));
                put(o, g(2)); // a triangle repeats its third corner
            }
            stored(o, if nv != 0 { Some(&vb) } else { None });
            stored(o, normals_of(normals, nv).as_deref());
            for _ in 0..3 {
                stored(o, None); // texture points, curvatures, colors
            }
            Ok(())
        },
        ut,
    )
}

// ---------------------------------------------------------------------------------------------------- the file

/// A repeatable object id from its place in the file.
fn id_of(kind: u32, i: usize) -> String {
    format!("4D573934-{kind:04x}-4CC0-9D00-{:012x}", i + 1)
}

/// `write3dm(...)`: the file's bytes, or the JavaScript's error text (`3dm.number`, `3dm.type`).
pub fn write_3dm(w: &Write3dm) -> Result<Vec<u8>, String> {
    let mut o = Out::new();
    let text = |s: &str| -> Vec<u8> { s.chars().map(|c| (c as u32 & 0x7f) as u8).collect() };
    o.bytes(&text(&format!("3D Geometry File Format {:>8}", VERSION)));
    o.chunk(tcs::COMMENT, |o| {
        o.bytes(&text(&format!("Written by {}\n\u{1a}\0", w.application)));
        Ok(())
    })?;
    fn table(o: &mut Out, tc: u32, body: impl FnOnce(&mut Out) -> W<()>) -> W<()> {
        o.chunk(tc, |o| {
            body(o)?;
            o.short(tcs::ENDOFTABLE, 0);
            Ok(())
        })
    }
    table(&mut o, tcs::PROPERTIES, |o| {
        o.short(tcs::ONVERSION, u64::from(LAYOUT));
        o.chunk(tcs::APPLICATION, |o| {
            o.u8(0x10);
            o.wstring(&w.application);
            o.wstring("https://getcadcraft.com");
            o.wstring("");
            Ok(())
        })
    })?;
    table(&mut o, tcs::SETTINGS, |o| {
        o.chunk(tcs::UNITS, |o| {
            o.i32(102);
            o.i32(2); // millimeters
            o.f64(w.tolerance)?;
            o.f64(std::f64::consts::PI / 180.0)?;
            o.f64(0.01)?;
            o.i32(0);
            o.i32(3);
            o.f64(0.001)?;
            o.wstring("");
            Ok(())
        })
    })?;
    for tc in [tcs::BITMAP, tcs::MAPPING, tcs::MATERIAL, tcs::LINETYPE] {
        table(&mut o, tc, |_| Ok(()))?;
    }
    let default_layer = [WLayer { name: "Default".into(), color: None, parent: None, hidden: false }];
    let lays: &[WLayer] = if w.layers.is_empty() { &default_layer } else { &w.layers };
    let layer_id = |i: usize| id_of(if lays.get(i).is_some_and(|l| l.color.is_some()) { 4 } else { 3 }, i);
    table(&mut o, tcs::LAYER, |o| {
        for (i, l) in lays.iter().enumerate() {
            o.chunk(tcs::LAYER_RECORD, |o| {
                record(
                    o,
                    C_LAYER,
                    |o| {
                        let c = l.color.unwrap_or([0, 0, 0]);
                        let off = l.hidden;
                        o.u8(0x16);
                        o.i32(i64::from(off));
                        o.i32(i as i64);
                        o.i32(-1);
                        o.i32(-1);
                        o.i32(0); // mode: 1 = switched off
                        o.u8(i64::from(c[0]));
                        o.u8(i64::from(c[1]));
                        o.u8(i64::from(c[2]));
                        o.u8(0);
                        o.i16(0);
                        o.i16(0);
                        o.f64(0.0)?;
                        o.f64(1.0)?;
                        o.wstring(if l.name.is_empty() { "Default" } else { &l.name });
                        o.bool(!off);
                        o.i32(-1);
                        o.u32(0xffff_ffff);
                        o.f64(0.0)?;
                        o.bool(false); // print color: not set
                        let under = match l.parent {
                            Some(p) if p != i && p < lays.len() => layer_id(p),
                            _ => "00000000-0000-0000-0000-000000000000".to_string(),
                        };
                        o.uuid(&layer_id(i));
                        o.uuid(&under);
                        o.bool(true);
                        Ok(())
                    },
                    &[],
                )
            })?;
        }
        Ok(())
    })?;
    for tc in [tcs::GROUP, tcs::FONT, tcs::DIMSTYLE, tcs::LIGHT, tcs::HATCH, tcs::IDEF] {
        table(&mut o, tc, |_| Ok(()))?;
    }
    table(&mut o, tcs::OBJECT, |o| {
        for (i, x) in w.objects.iter().enumerate() {
            o.chunk(tcs::OBJECT_RECORD, |o| {
                let ty: u64 = match x.body {
                    WBody::Curve(_) => 4,
                    WBody::Surface(_) => 8,
                    WBody::Brep(_) => 0x10,
                    WBody::Mesh { .. } => 0x20,
                    WBody::Other => return Err("3dm.type".into()),
                };
                o.short(tcs::RECORD_TYPE, ty);
                let own: Vec<WText> = pairs(&x.user_text).into_iter().filter(|t| t.on == Some(TextOn::Geometry)).cloned().collect();
                match &x.body {
                    WBody::Brep(b) => record(o, C_BREP, |o| brep(o, b), &own)?,
                    WBody::Curve(c) => curve(o, c, &own)?,
                    WBody::Surface(s) => surface(o, s, &own)?,
                    WBody::Mesh { positions, indices, normals } => mesh(o, positions, indices, normals.as_deref(), &own)?,
                    WBody::Other => {}
                }
                o.chunk(tcs::ATTRIBUTES, |o| {
                    o.u8(0x20);
                    o.uuid(&id_of(2, i));
                    o.i32(if x.layer >= 0 && (x.layer as usize) < lays.len() { x.layer } else { 0 });
                    // items in rising order, only those that differ from the default
                    if let Some(n) = x.name.as_deref().filter(|n| !n.is_empty()) {
                        o.u8(1);
                        o.wstring(n);
                    }
                    if let Some(c) = x.color {
                        o.u8(6);
                        o.u8(i64::from(c[0]));
                        o.u8(i64::from(c[1]));
                        o.u8(i64::from(c[2]));
                        o.u8(0);
                    }
                    if x.hidden {
                        o.u8(11);
                        o.bool(false);
                        o.u8(12);
                        o.u8(1); // not visible; object mode 1 = hidden
                    }
                    if x.color.is_some() {
                        o.u8(13);
                        o.u8(1); // the color is the object's own
                    }
                    o.u8(0);
                    Ok(())
                })?;
                let said: Vec<&WText> = pairs(&x.user_text).into_iter().filter(|t| t.on != Some(TextOn::Geometry)).collect();
                if !said.is_empty() {
                    o.chunk(tcs::ATTRIBUTES_USERDATA, |o| {
                        user_strings(o, &said)?;
                        o.short(tcs::CLASS_END, 0);
                        Ok(())
                    })?;
                }
                o.short(tcs::RECORD_END, 0);
                Ok(())
            })?;
        }
        Ok(())
    })?;
    table(&mut o, tcs::HISTORY, |_| Ok(()))?;
    // the document's user strings: a user table of their own (a list object carrying the strings as its user data)
    let doc = pairs(&w.user_text);
    if !doc.is_empty() {
        let docs: Vec<WText> = doc.into_iter().cloned().collect();
        table(&mut o, tcs::USER_TABLE, |o| {
            o.chunk(tcs::USER_TABLE_UUID, |o| {
                o.uuid(DOCUMENT_STRINGS);
                o.chunk(tcs::USER_TABLE_HEADER, |o| {
                    o.i32(1);
                    o.i32(0);
                    o.bool(false);
                    o.i32(i64::from(VERSION));
                    o.i32(i64::from(LAYOUT));
                    Ok(())
                })
            })?;
            o.chunk(tcs::USER_RECORD, |o| {
                record(
                    o,
                    DOCUMENT_STRINGS,
                    |o| {
                        o.u8(1);
                        Ok(())
                    },
                    &docs,
                )
            })
        })?;
    }
    o.chunk(tcs::END, |o| {
        // the file's own length: this chunk's header (12 bytes) is already written
        let n = o.buf.len() as u64;
        o.u64(n + 8);
        Ok(())
    })?;
    Ok(o.buf)
}

/// `nestedLayers(flat)`: layers named as paths ("Parent::Child", as the reader gives them) back as a tree: every flat layer
/// with "::" in its name becomes a chain of layers. Returns the layers and `map`, where `map[i]` is where the given layer
/// `i` ended up. `flat` is each layer's name and colour.
pub fn nested_layers(flat: &[(String, Option<[u8; 3]>)]) -> (Vec<WLayer>, Vec<usize>) {
    let mut layers: Vec<WLayer> = Vec::new();
    let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut map = Vec::new();
    for (name, color) in flat {
        let full = if name.is_empty() { "Default" } else { name.as_str() };
        let names: Vec<&str> = full.split("::").filter(|n| !n.is_empty()).collect();
        let mut parent: Option<usize> = None;
        let mut path = String::new();
        let mut i = 0usize;
        for (n, part) in names.iter().enumerate() {
            path.push_str("::");
            path.push_str(part);
            i = match at.get(&path) {
                Some(k) => *k,
                None => {
                    layers.push(WLayer {
                        name: (*part).to_string(),
                        color: if n == names.len() - 1 { *color } else { None },
                        parent,
                        hidden: false,
                    });
                    at.insert(path.clone(), layers.len() - 1);
                    layers.len() - 1
                }
            };
            parent = Some(i);
        }
        map.push(i);
    }
    (layers, map)
}
