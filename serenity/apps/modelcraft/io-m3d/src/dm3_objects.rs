//! `io/3dm/objects.js` (cc-3dm): the records inside a `.3dm` file's tables: geometry objects, their attributes, layers,
//! materials and block definitions. Every record is an "openNURBS class": a chunk holding the class's UUID, then a data
//! chunk the class reads. Geometry records keep the file's numbers as they are (file units, openNURBS knot vectors without
//! the two end knots, rational control points in homogeneous form x·w, y·w, z·w, w); `dm3_geom` evaluates them.
//!
//! A class this reader does not know comes back as [`Obj::Unknown`], one it knows but does not read as [`Obj::Plain`], one
//! whose version it does not read as [`Obj::Unread`]; nothing is guessed.

use crate::dm3_archive::{Archive, Limits, R, Reader, ThreeDmError, damaged, tc, too_big};

/// Class UUIDs → record names (`CLASSES`).
pub const CLASSES: &[(&str, &str)] = &[
    ("4ED7D4E4-E947-11D3-BFE5-0010830122F0", "mesh"),
    ("4ED7D4DD-E947-11D3-BFE5-0010830122F0", "nurbsCurve"),
    ("4ED7D4DB-E947-11D3-BFE5-0010830122F0", "lineCurve"),
    ("4ED7D4E6-E947-11D3-BFE5-0010830122F0", "polylineCurve"),
    ("CF33BE2A-09B4-11D4-BFFB-0010830122F0", "arcCurve"),
    ("4ED7D4E0-E947-11D3-BFE5-0010830122F0", "polyCurve"),
    ("4ED7D4D9-E947-11D3-BFE5-0010830122F0", "curveProxy"),
    ("4ED7D4D8-E947-11D3-BFE5-0010830122F0", "curveOnSurface"),
    ("4ED7D4DE-E947-11D3-BFE5-0010830122F0", "nurbsSurface"),
    ("4ED7D4DF-E947-11D3-BFE5-0010830122F0", "planeSurface"),
    ("DBC5A584-CE3F-4170-98A8-497069CA5C36", "clippingPlane"),
    ("A16220D3-163B-11D4-8000-0010830122F0", "revSurface"),
    ("C4CD5359-446D-4690-9FF5-29059732472B", "sumSurface"),
    ("4ED7D4E2-E947-11D3-BFE5-0010830122F0", "surfaceProxy"),
    ("00C61749-D430-4ECC-83A8-29130A20CF9C", "offsetSurface"),
    ("60B5DBC5-E660-11D3-BFE4-0010830122F0", "brep"),
    ("36F53175-72B8-4D47-BF1F-B4E6FC24F4B9", "extrusion"),
    ("F9CFB638-B9D4-4340-87E3-C56E7865D96A", "instanceRef"),
    ("26F8BFF6-2618-417F-A158-153D64A94989", "instanceDefinition"),
    ("95809813-E985-11D3-BFE5-0010830122F0", "layer"),
    ("60B5DBBC-E660-11D3-BFE4-0010830122F0", "material"),
    ("C3101A1D-F157-11D3-BFE7-0010830122F0", "point"),
    ("2488F347-F8FA-11D3-BFEC-0010830122F0", "pointCloud"),
    ("F09BA4D9-455B-42C3-BA3B-E6CCACEF853B", "subd"),
    ("74198302-CDF4-4F95-9609-6D684F22AB37", "textDot"),
    ("0559733B-5332-49D1-A936-0532AC76ADE5", "hatch"),
    ("57376349-62A9-4A16-B411-A46BCD544790", "text"),
    ("945BF594-6FF9-4F5C-BFC0-B3AF528F29D2", "leader"),
    ("E550882B-F44D-4154-A1EF-6E50CBBBF543", "dimension"),
    ("D417786B-F6CD-4F12-9E1F-063F414DBEB6", "dimension"),
    ("FC749C2F-4C00-41FD-9840-26D94F047AD3", "dimension"),
    ("03124828-4C9B-4D28-9A82-664DDDE7A14F", "dimension"),
    ("D46767BA-7E8F-4D9D-9A92-66050219A5B9", "dimension"),
    ("85A08513-F383-11D3-BFE7-0010830122F0", "light"),
    ("C8C66EFA-B3CB-4E00-9440-2AD66203379E", "detail"),
    ("4ED7D4E5-E947-11D3-BFE5-0010830122F0", "pointGrid"),
    ("D379E6D8-7C31-4407-A913-E3B7040D034A", "morphControl"),
    // Rhino's own class ids for the same records
    ("F06FC243-A32A-4608-9DD8-A7D2C4CE2A36", "brep"),
    ("2D4CFEDB-3E2A-11D4-800E-0010830122F0", "brep"),
    ("0705FDEF-3E2A-11D4-800E-0010830122F0", "brep"),
    ("5EAF1119-0B51-11D4-BFFE-0010830122F0", "nurbsCurve"),
    ("76A709D5-1550-11D4-8000-0010830122F0", "nurbsCurve"),
    ("4760C817-0BE3-11D4-BFFE-0010830122F0", "nurbsSurface"),
    ("FA4FD4B5-1613-11D4-8000-0010830122F0", "nurbsSurface"),
    ("EF638317-154B-11D4-8000-0010830122F0", "polyCurve"),
    ("0A8401B6-4D34-4B99-8615-1B4E723DC4E5", "revSurface"),
    ("665F6331-2A66-4CCE-81D0-B5EEBD9B5417", "sumSurface"),
];
const NIL: &str = "00000000-0000-0000-0000-000000000000";
const RENDER_MESH: &str = "F5E3BAA9-A7A2-49FD-B8A1-66EB274A5F91";
const USER_STRINGS: &str = "CE28DE29-F4C5-4FAA-A50A-C3A6849B6329";
const V5_EXTRUSION_MESH: &str = "A8130A3E-E4F3-4CB0-BB8A-F10A473912D0";

/// What the readers are given: the archive (version, openNURBS version), the nesting depth and the caps.
#[derive(Clone, Copy, Debug)]
pub struct Ctx<'a> {
    pub ar: &'a Archive<'a>,
    pub depth: usize,
    pub limits: Limits,
}

/// One user-text entry (`{ key, value }`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UText {
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug)]
pub struct NurbsCurve {
    pub dim: usize,
    pub rat: bool,
    pub order: usize,
    pub n: usize,
    pub knots: Vec<f64>,
    pub cvs: Vec<f64>,
}
#[derive(Clone, Debug)]
pub struct LineCurve {
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub t: [f64; 2],
    pub dim: i32,
}
#[derive(Clone, Debug)]
pub struct PolylineCurve {
    pub pts: Vec<[f64; 3]>,
    pub t: Vec<f64>,
    pub dim: i32,
}
#[derive(Clone, Debug)]
pub struct ArcCurve {
    pub plane: crate::dm3_archive::Plane,
    pub radius: f64,
    pub angle: [f64; 2],
    pub t: [f64; 2],
    pub dim: i32,
}
#[derive(Clone, Debug)]
pub struct PolyCurve {
    pub segs: Vec<Obj>,
    pub t: Vec<f64>,
}
#[derive(Clone, Debug)]
pub struct NurbsSurface {
    pub dim: usize,
    pub rat: bool,
    pub order: [usize; 2],
    pub n: [usize; 2],
    pub knots: [Vec<f64>; 2],
    pub cvs: Vec<f64>,
}
#[derive(Clone, Debug)]
pub struct PlaneSurface {
    pub plane: crate::dm3_archive::Plane,
    pub domain: [[f64; 2]; 2],
    pub extents: [[f64; 2]; 2],
}
#[derive(Clone, Debug)]
pub struct RevSurface {
    pub axis: [[f64; 3]; 2],
    pub angle: [f64; 2],
    pub t: [f64; 2],
    pub transposed: bool,
    pub curve: Option<Box<Obj>>,
}
#[derive(Clone, Debug)]
pub struct SumSurface {
    pub base: [f64; 3],
    pub curves: [Option<Box<Obj>>; 2],
}

/// A mesh record. `v`, `n`, `t` are widened from the file's floats (or the double-precision points when the file has them).
#[derive(Clone, Debug)]
pub struct MeshRec {
    pub nv: usize,
    pub nf: usize,
    pub v: Vec<f64>,
    pub n: Option<Vec<f64>>,
    pub t: Option<Vec<f64>>,
    pub c: Option<Vec<u8>>,
    pub f: Vec<i32>,
    pub closed: bool,
}

#[derive(Clone, Debug)]
pub struct BrepEdge {
    pub c3i: i32,
    pub rev: bool,
    pub proxy: [f64; 2],
    pub vi: [i32; 2],
    pub domain: [f64; 2],
}
#[derive(Clone, Debug)]
pub struct BrepTrim {
    pub c2i: i32,
    pub proxy: [f64; 2],
    pub ei: i32,
    pub vi: [i32; 2],
    pub rev3d: bool,
    pub kind: i32,
    pub iso: i32,
    pub li: i32,
    pub domain: [f64; 2],
    pub rev: bool,
}
#[derive(Clone, Debug)]
pub struct BrepLoop {
    pub ti: Vec<i32>,
    pub kind: i32,
    pub fi: i32,
}
#[derive(Clone, Debug)]
pub struct BrepFace {
    pub li: Vec<i32>,
    pub si: i32,
    pub rev: bool,
    pub mesh: Option<MeshRec>,
    pub color: Option<[u8; 4]>,
}
#[derive(Clone, Debug)]
pub struct Brep {
    pub c2: Vec<Option<Obj>>,
    pub c3: Vec<Option<Obj>>,
    pub s: Vec<Option<Obj>>,
    pub v: Vec<[f64; 3]>,
    pub e: Vec<BrepEdge>,
    pub t: Vec<BrepTrim>,
    pub l: Vec<BrepLoop>,
    pub f: Vec<BrepFace>,
    pub bbox: [[f64; 3]; 2],
}
#[derive(Clone, Debug)]
pub struct Extrusion {
    pub profile: Option<Box<Obj>>,
    pub count: i32,
    pub path: [[f64; 3]; 2],
    pub t: [f64; 2],
    pub up: [f64; 3],
    pub cap: [bool; 2],
    pub mitered: bool,
    pub transposed: bool,
    pub mesh: Option<MeshRec>,
    pub old_caps: bool,
}
#[derive(Clone, Debug)]
pub struct Layer {
    pub index: i32,
    pub name: String,
    pub color: [u8; 4],
    pub visible: bool,
    pub locked: bool,
    pub material: i32,
    pub id: Option<String>,
    pub parent: Option<String>,
    /// "Parent::Child" (set by the reader once all layers are known)
    pub path: String,
    /// false when a parent layer is hidden
    pub shown_by_parent: Option<bool>,
}
#[derive(Clone, Debug)]
pub struct Material {
    pub id: Option<String>,
    pub index: i32,
    pub name: String,
    pub diffuse: Option<[u8; 4]>,
    pub transparency: f64,
}
#[derive(Clone, Debug)]
pub struct InstanceDef {
    pub id: Option<String>,
    pub name: String,
    pub objects: Vec<String>,
    pub linked: bool,
    pub embedded: bool,
}

/// A record `{ cls, ... }`.
#[derive(Clone, Debug)]
pub enum Obj {
    /// `{ cls: 'unknown', uuid }`
    Unknown(String),
    /// `{ cls }`: a class we know but have no reader for
    Plain(&'static str),
    /// `{ cls, unread: true }`: a version we do not read
    Unread(String),
    Mesh(Box<MeshRec>),
    NurbsCurve(NurbsCurve),
    LineCurve(LineCurve),
    PolylineCurve(PolylineCurve),
    ArcCurve(ArcCurve),
    PolyCurve(PolyCurve),
    NurbsSurface(NurbsSurface),
    PlaneSurface(PlaneSurface),
    RevSurface(RevSurface),
    SumSurface(SumSurface),
    Brep(Box<Brep>),
    Extrusion(Box<Extrusion>),
    Point([f64; 3]),
    PointCloud(i32),
    InstanceRef {
        idef: String,
        xform: Vec<f64>,
    },
    Layer(Layer),
    Material(Material),
    InstanceDefinition(InstanceDef),
}

impl Obj {
    /// the record's `cls`
    pub fn cls(&self) -> &str {
        match self {
            Obj::Unknown(_) => "unknown",
            Obj::Plain(c) => c,
            Obj::Unread(c) => c,
            Obj::Mesh(_) => "mesh",
            Obj::NurbsCurve(_) => "nurbsCurve",
            Obj::LineCurve(_) => "lineCurve",
            Obj::PolylineCurve(_) => "polylineCurve",
            Obj::ArcCurve(_) => "arcCurve",
            Obj::PolyCurve(_) => "polyCurve",
            Obj::NurbsSurface(_) => "nurbsSurface",
            Obj::PlaneSurface(_) => "planeSurface",
            Obj::RevSurface(_) => "revSurface",
            Obj::SumSurface(_) => "sumSurface",
            Obj::Brep(_) => "brep",
            Obj::Extrusion(_) => "extrusion",
            Obj::Point(_) => "point",
            Obj::PointCloud(_) => "pointCloud",
            Obj::InstanceRef { .. } => "instanceRef",
            Obj::Layer(_) => "layer",
            Obj::Material(_) => "material",
            Obj::InstanceDefinition(_) => "instanceDefinition",
        }
    }
    /// `unread`
    pub fn unread(&self) -> bool {
        matches!(self, Obj::Unread(_))
    }
}

/// An object as `readObject` returns it: the record and the user text kept after its data.
#[derive(Clone, Debug)]
pub struct Rec {
    pub obj: Obj,
    pub user_text: Vec<UText>,
}

const CURVES: &[&str] = &["nurbsCurve", "lineCurve", "polylineCurve", "arcCurve", "polyCurve", "curveProxy", "curveOnSurface"];
/// `SURFACES`
pub const SURFACES: &[&str] =
    &["nurbsSurface", "planeSurface", "clippingPlane", "revSurface", "sumSurface", "surfaceProxy", "offsetSurface", "extrusion"];

fn class_of(uuid: &str) -> Option<&'static str> {
    CLASSES.iter().find(|(u, _)| *u == uuid).map(|(_, c)| *c)
}

/// `curveOf(o)`: the record when it is a curve class.
fn curve_of(o: Option<Rec>) -> Option<Obj> {
    o.map(|r| r.obj).filter(|o| CURVES.contains(&o.cls()))
}

fn lay(tcs: &str) -> [(&'static str, String); 1] {
    [("tc", tcs.to_string())]
}

fn is_too_big(e: &ThreeDmError) -> bool {
    e.code == "too_big"
}

fn items_over(n: i64, ctx: &Ctx) -> bool {
    n < 0 || (n as f64) > ctx.limits.items
}

/// One openNURBS class from `r` (the reader stands at its class chunk); `None` for a nil object.
pub fn read_object(r: &mut Reader<'_>, ctx: &Ctx) -> R<Option<Rec>> {
    let c = r.expect(tc::CLASS)?;
    let mut body = r.sub(&c);
    let u = body.expect(tc::CLASS_UUID)?;
    let mut ur = body.sub(&u);
    let uuid = ur.uuid()?;
    if uuid == NIL {
        return Ok(None);
    }
    let Some(cls) = class_of(&uuid) else {
        return Ok(Some(Rec { obj: Obj::Unknown(uuid), user_text: Vec::new() }));
    };
    let dc = body.expect(tc::CLASS_DATA)?;
    let mut d = body.sub(&dc);
    if ctx.depth > ctx.limits.depth {
        return Err(too_big("ccdm.too_big.count", &[("n", ctx.depth.to_string())]));
    }
    if !has_reader(cls) {
        return Ok(Some(Rec { obj: Obj::Plain(static_cls(cls)), user_text: Vec::new() }));
    }
    let inner = Ctx { depth: ctx.depth + 1, ..*ctx };
    let mut out = match cls {
        "mesh" => mesh(&mut d, &inner)?,
        "nurbsCurve" => nurbs_curve(&mut d)?,
        "lineCurve" => line_curve(&mut d)?,
        "polylineCurve" => polyline_curve(&mut d)?,
        "arcCurve" => arc_curve(&mut d)?,
        "polyCurve" => poly_curve(&mut d, &inner)?,
        "nurbsSurface" => nurbs_surface(&mut d)?,
        "planeSurface" => plane_surface(&mut d)?,
        "revSurface" => rev_surface(&mut d, &inner)?,
        "sumSurface" => sum_surface(&mut d, &inner)?,
        "brep" => brep(&mut d, &inner)?,
        "extrusion" => extrusion(&mut d, &inner)?,
        "point" => point(&mut d)?,
        "pointCloud" => point_cloud(&mut d)?,
        "instanceRef" => instance_ref(&mut d)?,
        "layer" => layer(&mut d, &inner)?,
        "material" => material(&mut d, &inner)?,
        "instanceDefinition" => instance_definition(&mut d, &inner)?,
        _ => Obj::Plain(static_cls(cls)),
    };
    let after_data = body.pos;
    // version 5 files keep an extrusion's render mesh as user data after the class data
    if let Obj::Extrusion(e) = &mut out {
        if e.mesh.is_none() {
            if let Ok(m) = v5_extrusion_mesh(&mut body, &inner) {
                e.mesh = m;
            }
        }
    }
    let mut user_text = Vec::new();
    if !out.unread() {
        // the user string list kept as user data after the class data, when the object has one
        body.pos = after_data;
        user_text = read_user_text(&mut body);
    }
    Ok(Some(Rec { obj: out, user_text }))
}

fn static_cls(c: &str) -> &'static str {
    CLASSES.iter().find(|(_, k)| *k == c).map(|(_, k)| *k).unwrap_or("unknown")
}

/// The user strings in the user data chunks the reader `body` stands in front of: `[{ key, value }]` in file order. A chunk
/// of another class, or one that will not read, is skipped.
pub fn read_user_text(body: &mut Reader<'_>) -> Vec<UText> {
    let mut list = Vec::new();
    let _: R<()> = (|| {
        while !body.at_end() {
            let c = body.chunk()?;
            if c.tc == tc::CLASS_END {
                break;
            }
            if c.short {
                continue;
            }
            let mut u = body.sub(&c);
            if c.tc != tc::CLASS_USERDATA {
                continue;
            }
            if let Ok(Some(got)) = user_strings_in(&mut u) {
                list.extend(got);
            }
        }
        Ok(())
    })();
    list
}

fn user_strings_in(u: &mut Reader<'_>) -> R<Option<Vec<UText>>> {
    let (major, _) = u.versioned()?;
    let cls;
    if major == 2 {
        let h = u.expect(tc::CLASS_USERDATA_HEADER)?;
        cls = u.sub(&h).uuid()?;
    } else if major == 1 {
        cls = u.uuid()?;
        u.uuid()?;
        u.i32()?;
        u.xform()?;
    } else {
        return Ok(None);
    }
    if cls != USER_STRINGS {
        return Ok(None);
    }
    let oc = u.expect(tc::ANONYMOUS)?;
    let mut outer = u.sub(&oc);
    let (mut r, vm, _) = outer.versioned_chunk(tc::ANONYMOUS)?;
    if vm != 1 {
        return Ok(None);
    }
    let n = r.i32()?;
    r.count(i64::from(n), 8)?;
    let mut got = Vec::new();
    for _ in 0..n {
        let (mut q, major, _) = r.versioned_chunk(tc::ANONYMOUS)?;
        if major != 1 {
            return Err(damaged("ccdm.damaged.layout", &lay("user text")));
        }
        got.push(UText { key: q.wstring()?, value: q.wstring()? });
    }
    Ok(Some(got))
}

/// The user data chunks after a class's data: the version 5 render mesh of an extrusion, when there is one.
fn v5_extrusion_mesh(body: &mut Reader<'_>, ctx: &Ctx) -> R<Option<MeshRec>> {
    while !body.at_end() {
        let c = body.chunk()?;
        if c.tc == tc::CLASS_END {
            break;
        }
        if c.short {
            continue;
        }
        let mut u = body.sub(&c);
        if c.tc != tc::CLASS_USERDATA {
            continue;
        }
        let (major, _) = u.versioned()?;
        let cls;
        if major == 2 {
            let h = u.expect(tc::CLASS_USERDATA_HEADER)?;
            cls = u.sub(&h).uuid()?;
        } else if major == 1 {
            cls = u.uuid()?;
            u.uuid()?;
            u.i32()?;
            u.xform()?;
        } else {
            continue;
        }
        if cls != V5_EXTRUSION_MESH {
            continue;
        }
        let a = u.expect(tc::ANONYMOUS)?;
        let mut ar = u.sub(&a);
        let m = read_object(&mut ar, ctx)?;
        return Ok(match m {
            Some(Rec { obj: Obj::Mesh(m), .. }) => Some(*m),
            _ => None,
        });
    }
    Ok(None)
}

// ----------------------------------------------------------------------------------------------------- curves

fn nurbs_curve(d: &mut Reader<'_>) -> R<Obj> {
    let (major, _) = d.versioned()?;
    if major != 1 {
        return Ok(Obj::Unread("nurbsCurve".into()));
    }
    let dim = d.i32()?;
    let rat = d.i32()? != 0;
    let order = d.i32()?;
    let n = d.i32()?;
    d.i32()?;
    d.i32()?;
    d.f64s(6)?;
    if !(1..=3).contains(&dim) || !(2..=32).contains(&order) || n < order {
        return Err(damaged("ccdm.damaged.layout", &lay("nurbs curve")));
    }
    let kc = d.i32()?;
    if i64::from(kc) != i64::from(order) + i64::from(n) - 2 {
        return Err(damaged("ccdm.damaged.count", &[]));
    }
    let kn = d.count(i64::from(kc), 8)?;
    let knots = d.f64s(kn as i64)?;
    let cvn = d.i32()?;
    let width = dim as i64 + i64::from(rat);
    let total = i64::from(n) * width;
    let cvs = if cvn > 0 {
        let c = d.count(total, 8)?;
        d.f64s(c as i64)?
    } else {
        vec![0.0; total as usize]
    };
    Ok(Obj::NurbsCurve(NurbsCurve { dim: dim as usize, rat, order: order as usize, n: n as usize, knots, cvs }))
}

fn line_curve(d: &mut Reader<'_>) -> R<Obj> {
    d.versioned()?;
    let a = d.point()?;
    let b = d.point()?;
    let t = d.interval()?;
    let dim = d.i32()?;
    Ok(Obj::LineCurve(LineCurve { a, b, t, dim }))
}

fn polyline_curve(d: &mut Reader<'_>) -> R<Obj> {
    d.versioned()?;
    let n = d.i32()?;
    let mut pts = Vec::new();
    if n > 0 {
        d.count(i64::from(n), 24)?;
        for _ in 0..n {
            pts.push(d.point()?);
        }
    }
    let t = d.double_array()?;
    let dim = d.i32()?;
    Ok(Obj::PolylineCurve(PolylineCurve { pts, t, dim }))
}

fn arc_curve(d: &mut Reader<'_>) -> R<Obj> {
    let (major, _) = d.versioned()?;
    if major != 1 {
        return Ok(Obj::Unread("arcCurve".into()));
    }
    let plane = d.plane()?;
    let radius = d.f64()?;
    d.f64s(9)?;
    let angle = d.interval()?;
    let t = d.interval()?;
    let dim = d.i32()?;
    Ok(Obj::ArcCurve(ArcCurve { plane, radius, angle, t, dim }))
}

fn poly_curve(d: &mut Reader<'_>, ctx: &Ctx) -> R<Obj> {
    d.versioned()?;
    let n = d.i32()?;
    d.i32()?;
    d.i32()?;
    d.f64s(6)?;
    let t = d.double_array()?;
    if items_over(i64::from(n), ctx) {
        return Err(damaged("ccdm.damaged.count", &[]));
    }
    let mut segs = Vec::new();
    for _ in 0..n {
        let o = curve_of(read_object(d, ctx)?);
        match o {
            Some(o) => segs.push(o),
            None => return Err(damaged("ccdm.damaged.layout", &lay("poly curve"))),
        }
    }
    if t.len() as i64 != i64::from(n) + 1 {
        return Err(damaged("ccdm.damaged.count", &[]));
    }
    Ok(Obj::PolyCurve(PolyCurve { segs, t }))
}

// --------------------------------------------------------------------------------------------------- surfaces

fn nurbs_surface(d: &mut Reader<'_>) -> R<Obj> {
    let (major, _) = d.versioned()?;
    if major != 1 {
        return Ok(Obj::Unread("nurbsSurface".into()));
    }
    let dim = d.i32()?;
    let rat = d.i32()? != 0;
    let order = [d.i32()?, d.i32()?];
    let n = [d.i32()?, d.i32()?];
    d.i32()?;
    d.i32()?;
    d.f64s(6)?;
    let ok = (1..=3).contains(&dim)
        && order[0] >= 2
        && order[1] >= 2
        && order[0] <= 32
        && order[1] <= 32
        && n[0] >= order[0]
        && n[1] >= order[1];
    if !ok {
        return Err(damaged("ccdm.damaged.layout", &lay("nurbs surface")));
    }
    let k0 = d.i32()?;
    if i64::from(k0) != i64::from(order[0]) + i64::from(n[0]) - 2 {
        return Err(damaged("ccdm.damaged.count", &[]));
    }
    let c0 = d.count(i64::from(k0), 8)?;
    let knots0 = d.f64s(c0 as i64)?;
    let k1 = d.i32()?;
    if i64::from(k1) != i64::from(order[1]) + i64::from(n[1]) - 2 {
        return Err(damaged("ccdm.damaged.count", &[]));
    }
    let c1 = d.count(i64::from(k1), 8)?;
    let knots1 = d.f64s(c1 as i64)?;
    let cvn = d.i32()?;
    if i64::from(cvn) != i64::from(n[0]) * i64::from(n[1]) {
        return Err(damaged("ccdm.damaged.count", &[]));
    }
    let size = dim as i64 + i64::from(rat);
    let cc = d.count(i64::from(cvn) * size, 8)?;
    let cvs = d.f64s(cc as i64)?;
    Ok(Obj::NurbsSurface(NurbsSurface {
        dim: dim as usize,
        rat,
        order: [order[0] as usize, order[1] as usize],
        n: [n[0] as usize, n[1] as usize],
        knots: [knots0, knots1],
        cvs,
    }))
}

fn plane_surface(d: &mut Reader<'_>) -> R<Obj> {
    let (_, minor) = d.versioned()?;
    let plane = d.plane()?;
    let domain = [d.interval()?, d.interval()?];
    let extents = if minor >= 1 { [d.interval()?, d.interval()?] } else { domain };
    Ok(Obj::PlaneSurface(PlaneSurface { plane, domain, extents }))
}

fn rev_surface(d: &mut Reader<'_>, ctx: &Ctx) -> R<Obj> {
    let (major, _) = d.versioned()?;
    if major != 1 && major != 2 {
        return Ok(Obj::Unread("revSurface".into()));
    }
    let axis = [d.point()?, d.point()?];
    let angle = d.interval()?;
    let t = if major == 2 { d.interval()? } else { angle };
    d.f64s(6)?;
    let transposed = d.i32()? != 0;
    let has = d.u8()?;
    let curve = if has != 0 { curve_of(read_object(d, ctx)?).map(Box::new) } else { None };
    Ok(Obj::RevSurface(RevSurface { axis, angle, t, transposed, curve }))
}

fn sum_surface(d: &mut Reader<'_>, ctx: &Ctx) -> R<Obj> {
    let (major, _) = d.versioned()?;
    if major != 1 {
        return Ok(Obj::Unread("sumSurface".into()));
    }
    let base = d.point()?;
    d.f64s(6)?;
    let c0 = curve_of(read_object(d, ctx)?).map(Box::new);
    let c1 = curve_of(read_object(d, ctx)?).map(Box::new);
    Ok(Obj::SumSurface(SumSurface { base, curves: [c0, c1] }))
}

// ------------------------------------------------------------------------------------------------------ meshes

fn f32s_of(bytes: Option<Vec<u8>>, n: usize) -> Option<Vec<f64>> {
    let b = bytes?;
    let mut a = vec![0.0f32; n];
    for (i, x) in a.iter_mut().enumerate() {
        if let Some(c) = b.get(i * 4..i * 4 + 4) {
            *x = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        }
    }
    Some(a.into_iter().map(f64::from).collect())
}
fn f64s_of(bytes: Option<Vec<u8>>, n: usize) -> Option<Vec<f64>> {
    let b = bytes?;
    let mut a = vec![0.0f64; n];
    for (i, x) in a.iter_mut().enumerate() {
        if let Some(c) = b.get(i * 8..i * 8 + 8) {
            *x = f64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        }
    }
    Some(a)
}
fn arr_f32(d: &mut Reader<'_>, per: usize) -> R<Option<Vec<f64>>> {
    let n = d.i32()?;
    if n <= 0 {
        return Ok(None);
    }
    d.count(i64::from(n), 4 * per as i64)?;
    let mut a = Vec::with_capacity(n as usize * per);
    for _ in 0..n as usize * per {
        a.push(f64::from(d.f32()?));
    }
    Ok(Some(a))
}

fn mesh(d: &mut Reader<'_>, ctx: &Ctx) -> R<Obj> {
    let (major, minor) = d.versioned()?;
    if major != 1 && major != 3 {
        return Ok(Obj::Unread("mesh".into()));
    }
    let nv = d.i32()?;
    let nf = d.i32()?;
    if items_over(i64::from(nv), ctx) || items_over(i64::from(nf), ctx) {
        return Err(damaged("ccdm.damaged.count", &[]));
    }
    let (nv, nf) = (nv as usize, nf as usize);
    d.f64s(10)?;
    for _ in 0..16 {
        d.f32()?;
    }
    let closed = d.i32()?;
    if d.u8()? != 0 {
        d.skip_chunk()?;
    }
    for _ in 0..4 {
        if d.u8()? != 0 {
            d.skip_chunk()?;
        }
    }
    let size = d.i32()?;
    if size != 1 && size != 2 && size != 4 && nf != 0 {
        return Err(damaged("ccdm.damaged.layout", &lay("mesh faces")));
    }
    d.count(nf as i64, 4 * i64::from(size))?;
    let mut f = Vec::with_capacity(nf * 4);
    for _ in 0..nf * 4 {
        f.push(match size {
            1 => i32::from(d.u8()?),
            2 => i32::from(d.u16()?),
            _ => d.i32()?,
        });
    }
    #[allow(clippy::type_complexity)]
    let (mut v, mut n, mut t, mut c): (Option<Vec<f64>>, Option<Vec<f64>>, Option<Vec<f64>>, Option<Vec<u8>>) = (None, None, None, None);
    if major == 1 {
        v = arr_f32(d, 3)?;
        n = arr_f32(d, 3)?;
        t = arr_f32(d, 2)?;
        let nk = d.i32()?;
        if nk > 0 {
            let cnt = d.count(i64::from(nk) * 2, 8)?;
            d.f64s(cnt as i64)?;
        }
        let nc = d.i32()?;
        if nc > 0 {
            let cnt = d.count(i64::from(nc), 4)?;
            let b = d.ar.bytes.get(d.pos..d.pos + cnt * 4).map(<[u8]>::to_vec).unwrap_or_default();
            c = Some(b);
            d.pos += cnt * 4;
        }
    } else if nv > 0 {
        v = f32s_of(d.compressed(Some(nv as f64 * 12.0))?, nv * 3);
        n = f32s_of(d.compressed(Some(nv as f64 * 12.0))?, nv * 3);
        t = f32s_of(d.compressed(Some(nv as f64 * 8.0))?, nv * 2);
        d.compressed(Some(nv as f64 * 16.0))?;
        c = d.compressed(Some(nv as f64 * 4.0))?;
    }
    let v = match v {
        Some(v) if v.len() == nv * 3 => v,
        _ => {
            if nv != 0 {
                return Err(damaged("ccdm.damaged.layout", &lay("mesh points")));
            }
            Vec::new()
        }
    };
    if n.as_ref().is_some_and(|x| x.len() != nv * 3) {
        n = None;
    }
    if t.as_ref().is_some_and(|x| x.len() != nv * 2) {
        t = None;
    }
    if c.as_ref().is_some_and(|x| x.len() != nv * 4) {
        c = None;
    }
    for x in &f {
        if *x < 0 || (*x as usize) >= nv {
            return Err(damaged("ccdm.damaged.index", &[("what", "mesh corner".to_string())]));
        }
    }
    // the tail: double-precision points (version 3.7 and later) when the file has them; anything odd leaves the floats
    let dv = mesh_tail(d, ctx, major, minor, nv, &v).unwrap_or(None);
    Ok(Obj::Mesh(Box::new(MeshRec { nv, nf, v: dv.unwrap_or(v), n, t, c, f, closed: closed == 1 || closed == 2 })))
}

fn mesh_tail(d: &mut Reader<'_>, ctx: &Ctx, major: u8, minor: u8, nv: usize, v: &[f64]) -> R<Option<Vec<f64>>> {
    let mut dv = None;
    if minor >= 2 {
        d.i32()?;
    }
    if major == 3 && minor >= 3 {
        d.uuid()?;
        if nv > 0 {
            d.compressed(None)?;
        }
        if minor >= 4 && ctx.ar.on_version.get() >= 200_606_010 {
            d.skip_chunk()?;
            if minor >= 5 {
                d.u8()?;
                d.u8()?;
                d.u8()?;
                if minor >= 6 {
                    if d.bool()? {
                        d.skip_chunk()?;
                    }
                    if minor >= 7 && d.bool()? {
                        let (mut q, _, _) = d.versioned_chunk(tc::ANONYMOUS)?;
                        let n = q.u32()? as usize;
                        if n == nv && n > 0 {
                            let a = f64s_of(q.compressed(Some(n as f64 * 24.0))?, n * 3);
                            // the toolkit drops them when they disagree with the floats; so do we
                            if let Some(a) = a {
                                let mut ok = true;
                                for i in 0..n * 3 {
                                    let (ai, vi) = (a[i], v[i]);
                                    if !((ai - vi).abs() <= vi.abs() * 1e-6 + 1e-6 * f64::max(1.0, ai.abs())) {
                                        ok = false;
                                        break;
                                    }
                                }
                                if ok {
                                    dv = Some(a);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(dv)
}

// -------------------------------------------------------------------------------------------------------- breps

fn obj_array(d: &mut Reader<'_>, ctx: &Ctx, test: &dyn Fn(&Obj) -> bool) -> R<Vec<Option<Obj>>> {
    let c = d.expect(tc::ANONYMOUS)?;
    let mut r = d.sub(&c);
    let (major, _) = r.versioned()?;
    if major != 1 {
        return Err(damaged("ccdm.damaged.layout", &lay("brep list")));
    }
    let n = r.i32()?;
    if items_over(i64::from(n), ctx) {
        return Err(damaged("ccdm.damaged.count", &[]));
    }
    let mut out = Vec::new();
    for _ in 0..n {
        let flag = r.i32()?;
        if flag != 1 {
            out.push(None);
            continue;
        }
        let o = read_object(&mut r, ctx)?;
        out.push(match o {
            Some(rec) if test(&rec.obj) => Some(rec.obj),
            Some(rec) => Some(Obj::Unread(rec.obj.cls().to_string())),
            None => None,
        });
    }
    Ok(out)
}

struct Listed<'a, T> {
    out: Vec<T>,
    r: Reader<'a>,
    minor: u8,
}

fn list<'a, T>(d: &mut Reader<'a>, ctx: &Ctx, mut item: impl FnMut(&mut Reader<'a>) -> R<T>) -> R<Listed<'a, T>> {
    let c = d.expect(tc::ANONYMOUS)?;
    let mut r = d.sub(&c);
    let (major, minor) = r.versioned()?;
    if major != 1 {
        return Err(damaged("ccdm.damaged.layout", &lay("brep list")));
    }
    let n = r.i32()?;
    if items_over(i64::from(n), ctx) {
        return Err(damaged("ccdm.damaged.count", &[]));
    }
    r.count(i64::from(n), 4)?;
    let mut out = Vec::new();
    for _ in 0..n {
        out.push(item(&mut r)?);
    }
    Ok(Listed { out, r, minor })
}

fn brep(d: &mut Reader<'_>, ctx: &Ctx) -> R<Obj> {
    let (major, minor) = d.versioned()?;
    if major != 3 {
        return Ok(Obj::Unread("brep".into()));
    }
    let ar = ctx.ar;
    let newer = ar.version >= 3 && ar.on_version.get() >= 200_206_180;
    let is_curve = |o: &Obj| CURVES.contains(&o.cls());
    let is_surface = |o: &Obj| SURFACES.contains(&o.cls());
    let c2 = obj_array(d, ctx, &is_curve)?;
    let c3 = obj_array(d, ctx, &is_curve)?;
    let s = obj_array(d, ctx, &is_surface)?;
    let v = list(d, ctx, |r| {
        r.i32()?;
        let p = r.point()?;
        r.int_array()?;
        r.f64()?;
        Ok(p)
    })?
    .out;
    let e = list(d, ctx, |r| {
        r.i32()?;
        let c3i = r.i32()?;
        let rev = r.i32()? != 0;
        let proxy = r.interval()?;
        let vi = [r.i32()?, r.i32()?];
        r.int_array()?;
        r.f64()?;
        let domain = if newer { r.interval()? } else { proxy };
        Ok(BrepEdge { c3i, rev, proxy, vi, domain })
    })?
    .out;
    let t = list(d, ctx, |r| {
        r.i32()?;
        let c2i = r.i32()?;
        let proxy = r.interval()?;
        let ei = r.i32()?;
        let vi = [r.i32()?, r.i32()?];
        let rev3d = r.i32()? != 0;
        let kind = r.i32()?;
        let iso = r.i32()?;
        let li = r.i32()?;
        r.f64()?;
        r.f64()?;
        let mut domain = proxy;
        let mut rev = false;
        if newer {
            domain = r.interval()?;
            let b = r.u8()?;
            r.need(7)?;
            r.pos += 7;
            rev = b == 1;
            r.need(24)?;
            r.pos += 24;
        } else {
            r.f64s(6)?;
        }
        r.f64()?;
        r.f64()?;
        Ok(BrepTrim { c2i, proxy, ei, vi, rev3d, kind, iso, li, domain, rev })
    })?
    .out;
    let l = list(d, ctx, |r| {
        r.i32()?;
        let ti = r.int_array()?;
        let kind = r.i32()?;
        let fi = r.i32()?;
        Ok(BrepLoop { ti, kind, fi })
    })?
    .out;
    let mut fl = list(d, ctx, |r| {
        r.i32()?;
        let li = r.int_array()?;
        let si = r.i32()?;
        let rev = r.i32()? != 0;
        r.i32()?;
        Ok(BrepFace { li, si, rev, mesh: None, color: None })
    })?;
    if fl.minor >= 1 {
        // face ids and colours are extras
        let _: R<()> = (|| {
            for _ in 0..fl.out.len() {
                fl.r.uuid()?;
            }
            if fl.minor >= 2 && fl.r.bool()? {
                for i in 0..fl.out.len() {
                    let c = [fl.r.u8()?, fl.r.u8()?, fl.r.u8()?, fl.r.u8()?];
                    if !(c[0] == 0xff && c[1] == 0xff && c[2] == 0xff && c[3] == 0xff) {
                        fl.out[i].color = Some(c);
                    }
                }
            }
            Ok(())
        })();
    }
    let mut f = fl.out;
    let bbox = d.bbox()?;
    // check every index the faces, loops and trims hold
    let bad = |i: i32, n: usize| !(i >= 0 && (i as usize) < n);
    for fc in &f {
        if bad(fc.si, s.len()) {
            return Err(damaged("ccdm.damaged.index", &[("what", "surface".to_string())]));
        }
        for li in &fc.li {
            if bad(*li, l.len()) {
                return Err(damaged("ccdm.damaged.index", &[("what", "loop".to_string())]));
            }
        }
    }
    for lp in &l {
        for ti in &lp.ti {
            if bad(*ti, t.len()) {
                return Err(damaged("ccdm.damaged.index", &[("what", "trim".to_string())]));
            }
        }
    }
    for tr in &t {
        if bad(tr.c2i, c2.len()) {
            return Err(damaged("ccdm.damaged.index", &[("what", "trim curve".to_string())]));
        }
        if i64::from(tr.ei) >= e.len() as i64 {
            return Err(damaged("ccdm.damaged.index", &[("what", "edge".to_string())]));
        }
    }
    for ed in &e {
        if i64::from(ed.c3i) >= c3.len() as i64 {
            return Err(damaged("ccdm.damaged.index", &[("what", "edge curve".to_string())]));
        }
    }
    if minor >= 1 {
        // the render meshes saved with the faces (when the program saved them): our first source for curved faces
        let got: R<()> = (|| {
            let c = d.expect(tc::ANONYMOUS)?;
            let mut r = d.sub(&c);
            for fc in f.iter_mut() {
                if r.u8()? != 0 {
                    if let Some(Rec { obj: Obj::Mesh(m), .. }) = read_object(&mut r, ctx)? {
                        fc.mesh = Some(*m);
                    }
                }
            }
            Ok(())
        })();
        if let Err(e) = got {
            if is_too_big(&e) {
                return Err(e);
            }
        }
    }
    Ok(Obj::Brep(Box::new(Brep { c2, c3, s, v, e, t, l, f, bbox })))
}

// --------------------------------------------------------------------------------------------------- extrusions

fn mesh_cache(d: &mut Reader<'_>, ctx: &Ctx) -> R<Option<MeshRec>> {
    let (mut r, _, _) = d.versioned_chunk(tc::ANONYMOUS)?;
    let mut out: Vec<(String, MeshRec)> = Vec::new();
    for _ in 0..64 {
        let c = r.u8()?;
        if c != 1 {
            break;
        }
        let (mut q, _, _) = r.versioned_chunk(tc::ANONYMOUS)?;
        let id = q.uuid()?;
        if let Some(Rec { obj: Obj::Mesh(m), .. }) = read_object(&mut q, ctx)? {
            out.push((id, *m));
        }
    }
    let at = out.iter().position(|(id, _)| id == RENDER_MESH).or(if out.is_empty() { None } else { Some(0) });
    Ok(at.map(|i| out.swap_remove(i).1))
}

fn extrusion(d: &mut Reader<'_>, ctx: &Ctx) -> R<Obj> {
    let (mut r, major, minor) = d.versioned_chunk(tc::ANONYMOUS)?;
    if major != 1 {
        return Ok(Obj::Unread("extrusion".into()));
    }
    let profile = curve_of(read_object(&mut r, ctx)?).map(Box::new);
    let path = [r.point()?, r.point()?];
    let t = r.interval()?;
    let up = r.point()?;
    let have_n = [r.bool()?, r.bool()?];
    let n = [r.point()?, r.point()?];
    r.interval()?;
    let transposed = r.bool()?;
    let mut count = i32::from(profile.is_some());
    let mut cap = [false, false];
    let mut mesh = None;
    if minor >= 1 {
        count = r.i32()?;
        if minor >= 2 {
            cap = [r.bool()?, r.bool()?];
            if minor >= 3 {
                mesh = mesh_cache(&mut r, ctx).unwrap_or(None);
            }
        }
    }
    if minor < 2 {
        cap = [true, true];
    }
    let mitered = have_n.iter().enumerate().any(|(i, h)| *h && (n[i][0] != 0.0 || n[i][1] != 0.0));
    Ok(Obj::Extrusion(Box::new(Extrusion { profile, count, path, t, up, cap, mitered, transposed, mesh, old_caps: minor < 2 })))
}

// --------------------------------------------------------------------------------------------- other geometry

fn point(d: &mut Reader<'_>) -> R<Obj> {
    d.versioned()?;
    Ok(Obj::Point(d.point()?))
}
fn point_cloud(d: &mut Reader<'_>) -> R<Obj> {
    d.versioned()?;
    let n = d.i32()?;
    if n > 0 {
        d.count(i64::from(n), 24)?;
    }
    Ok(Obj::PointCloud(n.max(0)))
}
fn instance_ref(d: &mut Reader<'_>) -> R<Obj> {
    let (major, _) = d.versioned()?;
    if major != 1 {
        return Ok(Obj::Unread("instanceRef".into()));
    }
    let idef = d.uuid()?;
    let xform = d.xform()?;
    Ok(Obj::InstanceRef { idef, xform })
}

// ------------------------------------------------------------------------------------------ tables' components

#[derive(Default)]
struct Member {
    id: Option<String>,
    index: Option<i32>,
    name: Option<String>,
}

/// ON_ModelComponent's own attributes (materials from version 6): an anonymous chunk with a bit set saying what follows.
fn member_attributes(d: &mut Reader<'_>) -> R<Member> {
    let (mut r, _, _) = d.versioned_chunk(tc::ANONYMOUS)?;
    let bits = r.u32()?;
    let mut out = Member::default();
    if bits & 1 != 0 {
        out.id = Some(r.uuid()?);
    }
    if bits & 2 != 0 {
        r.uuid()?;
    }
    if bits & 4 != 0 {
        out.index = Some(r.i32()?);
    }
    if bits & 8 != 0 {
        out.name = Some(r.wstring()?);
    }
    Ok(out)
}

/// The model-component attributes chunk (block definitions from version 6): five items, each 0 / 1 + value / 2.
fn archive_attributes(d: &mut Reader<'_>) -> R<Member> {
    let (mut r, _, _) = d.versioned_chunk(tc::MODEL_ATTRIBUTES)?;
    let mut out = Member::default();
    if r.u8()? == 1 {
        r.u32()?;
        r.u32()?;
        r.u32()?;
    }
    if r.u8()? == 1 {
        out.id = Some(r.uuid()?);
    }
    if r.u8()? == 1 {
        r.u32()?;
    }
    if r.u8()? == 1 {
        out.index = Some(r.i32()?);
    }
    if r.u8()? == 1 {
        out.name = Some(r.wstring()?);
    }
    Ok(out)
}

fn layer(d: &mut Reader<'_>, ctx: &Ctx) -> R<Obj> {
    let (major, minor) = d.versioned()?;
    if major != 1 {
        return Ok(Obj::Unread("layer".into()));
    }
    let mode = d.i32()?;
    let index = d.i32()?;
    d.i32()?;
    let material = d.i32()?;
    d.i32()?;
    let color = [d.u8()?, d.u8()?, d.u8()?, d.u8()?];
    d.i16()?;
    d.i16()?;
    d.f64()?;
    d.f64()?;
    let name = d.wstring()?;
    let mut out = Layer {
        index,
        name,
        color,
        visible: mode != 1,
        locked: mode == 2,
        material,
        id: None,
        parent: None,
        path: String::new(),
        shown_by_parent: None,
    };
    if minor >= 1 {
        if !d.bool()? {
            out.visible = false;
        }
        if minor >= 2 {
            d.i32()?;
            if minor >= 3 {
                d.u32()?;
                d.f64()?;
                if minor >= 4 {
                    if d.bool()? {
                        out.locked = true;
                    }
                    if minor >= 5 {
                        out.id = Some(d.uuid()?);
                        if minor >= 6 && ctx.ar.on_version.get() > 200_505_110 {
                            out.parent = Some(d.uuid()?);
                            d.bool()?;
                        }
                    }
                }
            }
        }
    }
    if out.parent.as_deref() == Some(NIL) {
        out.parent = None;
    }
    Ok(Obj::Layer(out))
}

fn colours(r: &mut Reader<'_>) -> R<Vec<[u8; 4]>> {
    let mut c = Vec::new();
    for _ in 0..6 {
        c.push([r.u8()?, r.u8()?, r.u8()?, r.u8()?]);
    }
    Ok(c)
}

fn material(d: &mut Reader<'_>, ctx: &Ctx) -> R<Obj> {
    let ar = ctx.ar;
    if ar.version < 60 || ar.on_version.get() < 2_348_833_910 {
        let (major, _) = d.versioned()?;
        if major != 2 {
            return Ok(Obj::Unread("material".into()));
        }
        let (mut r, _, _) = d.versioned_chunk(tc::ANONYMOUS)?;
        let id = r.uuid()?;
        let index = r.i32()?;
        let name = r.wstring()?;
        r.uuid()?;
        let diffuse = colours(&mut r)?.get(1).copied();
        r.f64()?;
        r.f64()?;
        r.f64()?;
        let transparency = r.f64()?;
        return Ok(Obj::Material(Material { id: Some(id), index, name, diffuse, transparency }));
    }
    let (mut r, major, _) = d.versioned_chunk(tc::ANONYMOUS)?;
    if major != 1 {
        return Ok(Obj::Unread("material".into()));
    }
    let a = member_attributes(&mut r)?;
    r.uuid()?;
    let diffuse = colours(&mut r)?.get(1).copied();
    r.f64()?;
    r.f64()?;
    r.f64()?;
    let transparency = r.f64()?;
    Ok(Obj::Material(Material { id: a.id, index: a.index.unwrap_or(-1), name: a.name.unwrap_or_default(), diffuse, transparency }))
}

fn instance_definition(d: &mut Reader<'_>, ctx: &Ctx) -> R<Obj> {
    let ar = ctx.ar;
    let mut v6 = ar.version > 50;
    if v6 && ar.version <= 60 {
        v6 = ar.on_version.get() > 2_348_834_153 && d.peek_tc() == i64::from(tc::ANONYMOUS);
    }
    if !v6 {
        let (major, _) = d.versioned()?;
        if major != 1 {
            return Ok(Obj::Unread("instanceDefinition".into()));
        }
        let id = d.uuid()?;
        let objects = d.uuid_array()?;
        let name = d.wstring()?;
        d.wstring()?;
        d.wstring()?;
        d.wstring()?;
        d.bbox()?;
        let kind = d.u32()?;
        let path = d.wstring().unwrap_or_default();
        return Ok(Obj::InstanceDefinition(InstanceDef {
            id: Some(id),
            name,
            objects,
            linked: (kind == 2 || kind == 3) && !path.is_empty(),
            embedded: kind != 3,
        }));
    }
    let (mut r, major, _) = d.versioned_chunk(tc::ANONYMOUS)?;
    if major != 1 {
        return Ok(Obj::Unread("instanceDefinition".into()));
    }
    let a = archive_attributes(&mut r)?;
    let kind = r.u32()?;
    r.skip_chunk()?;
    r.wstring()?;
    r.wstring()?;
    r.wstring()?;
    r.bbox()?;
    let objects = if r.bool()? { r.uuid_array()? } else { Vec::new() };
    let linked = r.bool()?;
    Ok(Obj::InstanceDefinition(InstanceDef { id: a.id, name: a.name.unwrap_or_default(), objects, linked, embedded: kind != 3 }))
}

/// ON_3dmObjectAttributes (the object record's attributes chunk).
#[derive(Clone, Debug)]
pub struct Attrs {
    pub id: Option<String>,
    pub layer: i32,
    pub name: String,
    pub material: i32,
    pub color: Option<[u8; 4]>,
    pub color_source: u8,
    pub material_source: u8,
    pub visible: bool,
    pub mode: u8,
}

impl Default for Attrs {
    fn default() -> Self {
        Attrs {
            id: None,
            layer: 0,
            name: String::new(),
            material: -1,
            color: None,
            color_source: 0,
            material_source: 0,
            visible: true,
            mode: 0,
        }
    }
}

/// `readAttributes(d, ctx)`
pub fn read_attributes(d: &mut Reader<'_>, ctx: &Ctx) -> R<Attrs> {
    let ar = ctx.ar;
    let mut out = Attrs::default();
    if ar.version >= 5 && ar.on_version.get() >= 200_712_190 {
        let (major, _) = d.versioned()?;
        if major != 2 {
            return Ok(out);
        }
        out.id = Some(d.uuid()?);
        out.layer = d.i32()?;
        let mut id = d.u8()?;
        // items in rising order, each only when it differs from the default; we stop after the ones we use
        while id != 0 && id <= 17 {
            match id {
                1 => out.name = d.wstring()?,
                2 => {
                    d.wstring()?;
                }
                3 => {
                    d.i32()?;
                }
                4 => out.material = d.i32()?,
                5 => {
                    d.skip_chunk()?;
                }
                6 => out.color = Some([d.u8()?, d.u8()?, d.u8()?, d.u8()?]),
                7 => {
                    d.u32()?;
                }
                8 => {
                    d.f64()?;
                }
                9 => {
                    d.u8()?;
                }
                10 => {
                    d.i32()?;
                }
                11 => out.visible = d.bool()?,
                12 => out.mode = d.u8()?,
                13 => out.color_source = d.u8()?,
                14 | 15 | 17 => {
                    d.u8()?;
                }
                16 => out.material_source = d.u8()?,
                _ => {}
            }
            id = d.u8()?;
        }
        return Ok(out);
    }
    let (major, minor) = d.versioned()?;
    if major != 1 {
        return Ok(out);
    }
    out.id = Some(d.uuid()?);
    out.layer = d.i32()?;
    out.material = d.i32()?;
    out.color = Some([d.u8()?, d.u8()?, d.u8()?, d.u8()?]);
    d.i16()?;
    d.i16()?;
    d.f64()?;
    d.f64()?;
    d.i32()?;
    out.mode = d.u8()?;
    out.color_source = d.u8()?;
    d.u8()?;
    out.material_source = d.u8()?;
    out.name = d.wstring()?;
    d.wstring()?;
    out.visible = out.mode != 1;
    if minor >= 1 {
        d.int_array()?;
        if minor >= 2 {
            out.visible = d.bool()?;
        }
    }
    Ok(out)
}

/// `memberAttributes` / `archiveAttributes` / `instanceDefinition` etc. are reached through [`read_object`]; this tells a
/// caller whether a class name has a reader.
pub fn has_reader(cls: &str) -> bool {
    matches!(
        cls,
        "mesh"
            | "nurbsCurve"
            | "lineCurve"
            | "polylineCurve"
            | "arcCurve"
            | "polyCurve"
            | "nurbsSurface"
            | "planeSurface"
            | "revSurface"
            | "sumSurface"
            | "brep"
            | "extrusion"
            | "point"
            | "pointCloud"
            | "instanceRef"
            | "layer"
            | "material"
            | "instanceDefinition"
    )
}
