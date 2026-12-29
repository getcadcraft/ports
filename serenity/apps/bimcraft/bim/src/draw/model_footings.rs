//! model-footings.js, the rules and numbers (no model, no writer): the defaults, where piles stand under a cap, the size of a cap,
//! the corners of a footing on the plan and which footing holds a point.
//!
//! Not here: `readFootings`, `readPiles`, `planAt`, `writeFooting`, `writePile`, `lowerColumnsOnto`, the `place*`, `change*` and
//! `remove*` operations and `columnsOntoFootings`; they stand on struct-types.js (`setTyping`, `sizeText`, `typeFor`, profiles),
//! model-columns.js and `model-ops.js`' `op`, none of which is in the tree (see the ledger).

use crate::draw::m;

pub const FOOTING_PSET: &str = "CadCraft_Footing";
pub const PILE_PSET: &str = "CadCraft_Pile";
pub const FOOTING_KINDS: [&str; 2] = ["pad", "pilecap"];
pub const PILE_KINDS: [&str; 2] = ["bored", "driven"];
pub const PILE_COUNTS: [i64; 8] = [0, 1, 2, 3, 4, 5, 6, 9];

/// `FOOTING_DEFAULTS`
#[derive(Clone, Debug, PartialEq)]
pub struct FootingDefaults {
    pub kind: &'static str,
    pub width: f64,
    pub length: f64,
    pub thickness: f64,
    pub angle: f64,
    pub top: f64,
    pub piles: i64,
    pub pile_dia: f64,
    pub pile_length: f64,
    pub pile_spacing: f64,
    pub pile_kind: &'static str,
}
pub const FOOTING_DEFAULTS: FootingDefaults = FootingDefaults {
    kind: "pad",
    width: 1200.0,
    length: 1200.0,
    thickness: 400.0,
    angle: 0.0,
    top: -300.0,
    piles: 4,
    pile_dia: 450.0,
    pile_length: 9000.0,
    pile_spacing: 1350.0,
    pile_kind: "bored",
};
/// `PILE_DEFAULTS`
#[derive(Clone, Debug, PartialEq)]
pub struct PileDefaults {
    pub diameter: f64,
    pub length: f64,
    pub top: f64,
    pub kind: &'static str,
}
pub const PILE_DEFAULTS: PileDefaults = PileDefaults { diameter: 450.0, length: 9000.0, top: -300.0, kind: "bored" };

/// `pileLayout(n, s)`: where n piles stand under a cap, from its centre (s = centre to centre)
pub fn pile_layout(n: f64, s: f64) -> Vec<[f64; 2]> {
    let h = s / 2.0;
    let r3 = 3f64.sqrt();
    // switch (n): only these whole numbers match (strict equality)
    if n == 1.0 {
        vec![[0.0, 0.0]]
    } else if n == 2.0 {
        vec![[-h, 0.0], [h, 0.0]]
    } else if n == 3.0 {
        vec![[0.0, s / r3], [-h, -s / (2.0 * r3)], [h, -s / (2.0 * r3)]]
    } else if n == 4.0 {
        vec![[-h, -h], [h, -h], [h, h], [-h, h]]
    } else if n == 5.0 {
        let q = s / std::f64::consts::SQRT_2;
        vec![[-q, -q], [q, -q], [q, q], [-q, q], [0.0, 0.0]]
    } else if n == 6.0 {
        vec![[-s, -h], [0.0, -h], [s, -h], [-s, h], [0.0, h], [s, h]]
    } else if n == 9.0 {
        let mut out = Vec::new();
        for y in [-s, 0.0, s] {
            for x in [-s, 0.0, s] {
                out.push([x, y]);
            }
        }
        out
    } else {
        Vec::new()
    }
}

/// `capSize(n, s, dia, edge)`: a cap that covers its piles with `edge` (150 mm) of concrete round them → (width, length)
pub fn cap_size(n: f64, s: f64, dia: f64, edge: f64) -> (f64, f64) {
    let pts = pile_layout(n, s);
    if pts.is_empty() {
        return (FOOTING_DEFAULTS.width, FOOTING_DEFAULTS.length);
    }
    let xs = pts.iter().map(|p| p[0]);
    let ys = pts.iter().map(|p| p[1]);
    (m::max_of(xs.clone()) - m::min_of(xs) + dia + 2.0 * edge, m::max_of(ys.clone()) - m::min_of(ys) + dia + 2.0 * edge)
}

/// A footing as the plan rules take it: where it is, its two sides and how it is turned (degrees).
#[derive(Clone, Debug, PartialEq)]
pub struct Footing {
    pub at: [f64; 2],
    pub width: f64,
    pub length: f64,
    pub angle: f64,
    pub top: f64,
}

fn turn(p: [f64; 2], deg: f64) -> [f64; 2] {
    // `(deg || 0)`: NaN and 0 are 0
    let deg = if deg.is_nan() { 0.0 } else { deg };
    let a = deg * std::f64::consts::PI / 180.0;
    let (c, s) = (m::cos(a), m::sin(a));
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}
/// `footingPoly(f)`: the four corners on the plan
pub fn footing_poly(f: &Footing) -> Vec<[f64; 2]> {
    let (hw, hl) = (f.width / 2.0, f.length / 2.0);
    [[-hw, -hl], [hw, -hl], [hw, hl], [-hw, hl]]
        .iter()
        .map(|p| {
            let q = turn(*p, f.angle);
            [f.at[0] + q[0], f.at[1] + q[1]]
        })
        .collect()
}
fn inside(f: &Footing, p: [f64; 2]) -> bool {
    let q = turn([p[0] - f.at[0], p[1] - f.at[1]], -f.angle);
    q[0].abs() <= f.width / 2.0 + 0.5 && q[1].abs() <= f.length / 2.0 + 0.5
}
/// `footingAt(list, p)`: the first footing whose rectangle holds p
pub fn footing_at<'a>(list: &'a [Footing], p: [f64; 2]) -> Option<&'a Footing> {
    list.iter().find(|f| inside(f, p))
}

/// MW.1183: `STRIP_DEFAULTS`
pub const STRIP_WIDTH: f64 = 600.0;
pub const STRIP_THICKNESS: f64 = 300.0;
pub const STRIP_TOP: f64 = -600.0;

/// What a strip also answers as a rectangle: its middle, length along the line and turn (its length runs along its Y).
#[derive(Clone, Debug, PartialEq)]
pub struct StripRect {
    pub at: [f64; 2],
    pub length: f64,
    pub angle: f64,
}
/// `stripRect(a, b)`
pub fn strip_rect(a: [f64; 2], b: [f64; 2]) -> StripRect {
    let d2r = std::f64::consts::PI / 180.0;
    StripRect {
        at: [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
        length: m::hypot(b[0] - a[0], b[1] - a[1]),
        angle: m::atan2(b[1] - a[1], b[0] - a[0]) / d2r - 90.0,
    }
}
/// A strip footing drawn along its own line.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub guid: String,
    pub storey: u64,
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub width: f64,
    pub top: f64,
}
/// `stripOutlines(strips)`: the plan outlines of strips as they are built: those of one level with one top meet like walls (a mitred
/// corner where two end on a point, a strip ending on another's side stops at its face). → guid → polygon, in the JS Map's order
pub fn strip_outlines(strips: &[Strip]) -> Vec<(String, Vec<[f64; 2]>)> {
    use crate::draw::wall_outlines::{WallSpec, wall_outlines};
    let mut groups: Vec<(String, Vec<&Strip>)> = Vec::new();
    for f in strips {
        let k = format!("{}|{}", f.storey, crate::js::num_str(m::round(f.top)));
        match groups.iter_mut().find(|g| g.0 == k) {
            Some(g) => g.1.push(f),
            None => groups.push((k, vec![f])),
        }
    }
    let mut out: Vec<(String, Vec<[f64; 2]>)> = Vec::new();
    for (_, g) in &groups {
        let specs: Vec<WallSpec> = g
            .iter()
            .map(|f| WallSpec { key: f.guid.clone(), a: f.a, b: f.b, t: f.width, bulge: 0.0, off: None, ts: None, te: None, fix: None })
            .collect();
        let polys = wall_outlines(&specs, 1.0, None);
        for f in g {
            let poly = match polys.get(&f.guid) {
                Some(Some(o)) => o.poly.clone(),
                _ => {
                    let r = strip_rect(f.a, f.b);
                    footing_poly(&Footing { at: r.at, width: f.width, length: r.length, angle: r.angle, top: f.top })
                }
            };
            match out.iter_mut().find(|o| o.0 == f.guid) {
                Some(o) => o.1 = poly,
                None => out.push((f.guid.clone(), poly)),
            }
        }
    }
    out
}
/// `polyArea(p)`: the area of a polygon, however it turns
pub fn poly_area(p: &[[f64; 2]]) -> f64 {
    let n = p.len();
    p.iter()
        .enumerate()
        .fold(0.0, |s, (i, q)| {
            let r = p[(i + 1) % n];
            s + q[0] * r[1] - r[0] * q[1]
        })
        .abs()
        / 2.0
}

// ------------------------------------------------------------------------------------------------------------ the footings in the file
use cc_io_ifc::model::Id;
use serde_json::{Value as J, json};

use crate::api::R;
use crate::draw::writer::W;
use crate::jsv::jnum;
use crate::wapi::P;

/// One footing as `readFootings` gives it (lengths in mm).
#[derive(Clone, Debug, PartialEq)]
pub struct FootingRec {
    pub id: Id,
    pub guid: String,
    pub storey: Option<Id>,
    pub kind: String,
    pub at: [f64; 2],
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub width: f64,
    pub length: f64,
    pub thickness: f64,
    pub angle: f64,
    pub top: f64,
    pub piles: i64,
    pub pile_dia: f64,
    pub pile_length: f64,
    pub pile_spacing: f64,
    pub pile_kind: String,
    pub type_name: String,
    pub outline: Option<Vec<[f64; 2]>>,
}
impl FootingRec {
    pub fn to_json(&self) -> J {
        let p2 = |q: [f64; 2]| json!([jnum(q[0]), jnum(q[1])]);
        let mut o = json!({ "guid": self.guid, "kind": self.kind, "at": p2(self.at), "width": jnum(self.width), "length": jnum(self.length),
            "thickness": jnum(self.thickness), "angle": jnum(self.angle), "top": jnum(self.top), "piles": self.piles, "pileDia": jnum(self.pile_dia),
            "pileLength": jnum(self.pile_length), "pileSpacing": jnum(self.pile_spacing), "pileKind": self.pile_kind, "typeName": self.type_name,
            "storey": self.storey.map(|s| s.to_string()) });
        if self.kind == "strip" {
            o["a"] = p2(self.a);
            o["b"] = p2(self.b);
        }
        if let Some(po) = &self.outline {
            o["outline"] = J::Array(po.iter().map(|q| p2(*q)).collect());
        }
        o
    }
}
/// One pile as `readPiles` gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct PileRec {
    pub id: Id,
    pub guid: String,
    pub storey: Option<Id>,
    pub at: [f64; 2],
    pub diameter: f64,
    pub length: f64,
    pub top: f64,
    pub kind: String,
    pub cap: String,
    pub index: i64,
    pub type_name: String,
}
impl PileRec {
    pub fn to_json(&self) -> J {
        json!({ "guid": self.guid, "storey": self.storey.map(|s| s.to_string()), "at": [jnum(self.at[0]), jnum(self.at[1])], "diameter": jnum(self.diameter),
            "length": jnum(self.length), "top": jnum(self.top), "kind": self.kind, "cap": self.cap, "index": self.index, "typeName": self.type_name })
    }
}
/// `planAt(w, id, st)`: where an element's placement stands in its level's plan
fn plan_at(w: &mut W<'_>, id: Id, st: Option<Id>) -> R<[f64; 2]> {
    let lp = w.must(id)?.a("ObjectPlacement").href();
    let slp = match st {
        Some(s) => w.must(s)?.a("ObjectPlacement").href(),
        None => None,
    };
    match (slp, lp) {
        (Some(sp), Some(p)) => {
            let m = w.rel_matrix(sp, p)?;
            Ok([m[12], m[13]])
        }
        _ => Ok([0.0, 0.0]),
    }
}
fn reference(w: &mut W<'_>, id: Id, set: &str) -> R<String> {
    Ok(match w.read_pset(id, set)?.and_then(|p| p.get("Reference").cloned()) {
        Some(p) if p.truthy() => p.string(),
        _ => String::new(),
    })
}
fn unit(ps: &std::collections::HashMap<String, P>, k: &str, mm: f64) -> f64 {
    let n = ps.get(k).map_or(f64::NAN, P::number);
    (if n.is_nan() || n == 0.0 { 0.0 } else { n }) * mm
}
fn same_storey(want: Option<Id>, st: Option<Id>) -> bool {
    match want {
        None => true,
        Some(w) => st.is_some_and(|s| cc_io_ifc::model::id_key(s) == cc_io_ifc::model::id_key(w)),
    }
}
/// `readFootings(w, storey)`: the footings of the file (all, or one level's) with their strips' outlines
pub fn read_footings(w: &mut W<'_>, storey: Option<Id>) -> R<Vec<FootingRec>> {
    let so = w.storey_of()?;
    let mm = w.unit_mm;
    let mut out: Vec<FootingRec> = Vec::new();
    for id in w.ids("IFCFOOTING") {
        let Some(ps) = w.read_pset(id, FOOTING_PSET)? else { continue };
        let st = so.get(&cc_io_ifc::model::id_key(id)).copied();
        if !same_storey(storey, st) {
            continue;
        }
        let guid = w.must(id)?.a("GlobalId").val_str().unwrap_or_default();
        let type_name = reference(w, id, "Pset_FootingCommon")?;
        let kind_is = |k: &str| ps.get("Kind").is_some_and(|p| p.string() == k);
        if kind_is("strip") {
            let a = [unit(&ps, "AX", mm), unit(&ps, "AY", mm)];
            let b = [unit(&ps, "BX", mm), unit(&ps, "BY", mm)];
            let r = strip_rect(a, b);
            out.push(FootingRec {
                id,
                guid,
                storey: st,
                kind: "strip".into(),
                at: r.at,
                a,
                b,
                width: unit(&ps, "Width", mm),
                length: r.length,
                thickness: unit(&ps, "Thickness", mm),
                angle: r.angle,
                top: unit(&ps, "Top", mm),
                piles: 0,
                pile_dia: 0.0,
                pile_length: 0.0,
                pile_spacing: 0.0,
                pile_kind: "bored".into(),
                type_name,
                outline: None,
            });
            continue;
        }
        let at = plan_at(w, id, st)?;
        let num0 = |k: &str| {
            let n = ps.get(k).map_or(f64::NAN, P::number);
            if n.is_nan() || n == 0.0 { 0.0 } else { n }
        };
        out.push(FootingRec {
            id,
            guid,
            storey: st,
            kind: if kind_is("pilecap") { "pilecap" } else { "pad" }.into(),
            at,
            a: [0.0; 2],
            b: [0.0; 2],
            width: unit(&ps, "Width", mm),
            length: unit(&ps, "Length", mm),
            thickness: unit(&ps, "Thickness", mm),
            angle: num0("Angle"),
            top: unit(&ps, "Top", mm),
            piles: m::round(num0("Piles")) as i64,
            pile_dia: unit(&ps, "PileDiameter", mm),
            pile_length: unit(&ps, "PileLength", mm),
            pile_spacing: unit(&ps, "PileSpacing", mm),
            pile_kind: if ps.get("PileKind").is_some_and(|p| p.string() == "driven") { "driven" } else { "bored" }.into(),
            type_name,
            outline: None,
        });
    }
    let strips: Vec<Strip> = out
        .iter()
        .filter(|f| f.kind == "strip")
        .map(|f| Strip {
            guid: f.guid.clone(),
            storey: f.storey.map_or(u64::MAX, cc_io_ifc::model::id_key),
            a: f.a,
            b: f.b,
            width: f.width,
            top: f.top,
        })
        .collect();
    if !strips.is_empty() {
        let polys = strip_outlines(&strips);
        for f in out.iter_mut().filter(|f| f.kind == "strip") {
            f.outline = polys.iter().find(|p| p.0 == f.guid).map(|p| p.1.clone());
        }
    }
    Ok(out)
}
/// `readPiles(w, storey)`
pub fn read_piles(w: &mut W<'_>, storey: Option<Id>) -> R<Vec<PileRec>> {
    let so = w.storey_of()?;
    let mm = w.unit_mm;
    let mut out = Vec::new();
    for id in w.ids("IFCPILE") {
        let Some(ps) = w.read_pset(id, PILE_PSET)? else { continue };
        let st = so.get(&cc_io_ifc::model::id_key(id)).copied();
        if !same_storey(storey, st) {
            continue;
        }
        let at = plan_at(w, id, st)?;
        let idx = ps.get("Index").map_or(f64::NAN, P::number);
        out.push(PileRec {
            id,
            guid: w.must(id)?.a("GlobalId").val_str().unwrap_or_default(),
            storey: st,
            at,
            diameter: unit(&ps, "Diameter", mm),
            length: unit(&ps, "Length", mm),
            top: unit(&ps, "Top", mm),
            kind: if ps.get("Kind").is_some_and(|p| p.string() == "driven") { "driven" } else { "bored" }.into(),
            cap: match ps.get("Cap") {
                Some(p) if p.truthy() => p.string(),
                _ => String::new(),
            },
            index: if idx.is_nan() { 0 } else { m::round(idx) as i64 },
            type_name: reference(w, id, "Pset_PileCommon")?,
        });
    }
    Ok(out)
}
