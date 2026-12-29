//! model-footings.js, the rules and numbers (no model, no writer): the defaults, where piles stand under a cap, the size of a cap,
//! the corners of a footing on the plan and which footing holds a point.
//!
//! `lowerColumnsOnto` and `columnsOntoFootings` stand on model_columns.rs (FP21.303). The operations stand on struct-types.js (`setTyping`, `sizeText`, `typeFor`, profiles),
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

// ------------------------------------------------------------------------------------------------------------ writing footings and piles
use crate::api::JsErr;
use crate::draw::struct_types::{set_typing, size_text};
use crate::draw::writer::{QRow, round_d, round6, row};
use crate::jsv::{get, num, sstr};
use crate::wapi::JV;

fn refuse<T>(key: &str) -> R<T> {
    Err(JsErr(key.to_string()))
}
/// What a footing is written from (lengths in mm, angle in degrees).
#[derive(Clone, Debug, PartialEq)]
pub struct FootingW {
    pub id: Option<Id>,
    pub guid: Option<String>,
    pub storey: Id,
    pub kind: String,
    pub at: [f64; 2],
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub width: f64,
    pub length: f64,
    pub thickness: f64,
    pub angle: f64,
    pub top: f64,
    pub piles: f64,
    pub pile_dia: f64,
    pub pile_length: f64,
    pub pile_spacing: f64,
    pub pile_kind: String,
}
impl FootingW {
    /// the record as read, to be written again
    pub fn of(r: &FootingRec) -> FootingW {
        FootingW {
            id: Some(r.id),
            guid: Some(r.guid.clone()),
            storey: r.storey.unwrap_or(0.0),
            kind: r.kind.clone(),
            at: r.at,
            a: r.a,
            b: r.b,
            width: r.width,
            length: r.length,
            thickness: r.thickness,
            angle: r.angle,
            top: r.top,
            piles: r.piles as f64,
            pile_dia: r.pile_dia,
            pile_length: r.pile_length,
            pile_spacing: r.pile_spacing,
            pile_kind: r.pile_kind.clone(),
        }
    }
    /// `{ ...f, ...ch }`: the changed values over the record
    pub fn changed(mut self, ch: &J) -> FootingW {
        let p2 = |v: &J| [num(v.get(0)), num(v.get(1))];
        for (k, v) in ch.as_object().into_iter().flatten() {
            match k.as_str() {
                "width" => self.width = num(Some(v)),
                "length" => self.length = num(Some(v)),
                "thickness" => self.thickness = num(Some(v)),
                "angle" => self.angle = num(Some(v)),
                "top" => self.top = num(Some(v)),
                "piles" => self.piles = num(Some(v)),
                "pileDia" => self.pile_dia = num(Some(v)),
                "pileLength" => self.pile_length = num(Some(v)),
                "pileSpacing" => self.pile_spacing = num(Some(v)),
                "pileKind" => self.pile_kind = sstr(Some(v)),
                "kind" => self.kind = sstr(Some(v)),
                "at" => self.at = p2(v),
                "a" => self.a = p2(v),
                "b" => self.b = p2(v),
                _ => {}
            }
        }
        self
    }
}
/// What a pile is written from.
#[derive(Clone, Debug, PartialEq)]
pub struct PileW {
    pub id: Option<Id>,
    pub guid: Option<String>,
    pub storey: Id,
    pub at: [f64; 2],
    pub diameter: f64,
    pub length: f64,
    pub top: f64,
    pub kind: String,
    pub cap: String,
    pub index: f64,
}
impl PileW {
    pub fn of(r: &PileRec) -> PileW {
        PileW {
            id: Some(r.id),
            guid: Some(r.guid.clone()),
            storey: r.storey.unwrap_or(0.0),
            at: r.at,
            diameter: r.diameter,
            length: r.length,
            top: r.top,
            kind: r.kind.clone(),
            cap: r.cap.clone(),
            index: r.index as f64,
        }
    }
    pub fn changed(mut self, ch: &J) -> PileW {
        for (k, v) in ch.as_object().into_iter().flatten() {
            match k.as_str() {
                "diameter" => self.diameter = num(Some(v)),
                "length" => self.length = num(Some(v)),
                "top" => self.top = num(Some(v)),
                "kind" => self.kind = sstr(Some(v)),
                "at" => self.at = [num(v.get(0)), num(v.get(1))],
                _ => {}
            }
        }
        self
    }
}
fn concrete(w: &mut W<'_>) -> R<Id> {
    w.surface_style(&crate::draw::tr::t0("res.style.concrete"), [0.72, 0.72, 0.7], 0.0)
}
fn placement_of(w: &mut W<'_>, id: Id) -> R<Option<Id>> {
    Ok(w.must(id)?.a("ObjectPlacement").href())
}
/// `writePile(w, p)`
pub fn write_pile(w: &mut W<'_>, p: &PileW) -> R<Id> {
    if !(p.diameter >= 50.0) || !(p.length >= 300.0) {
        return refuse("struct.err.pile.size");
    }
    let st = placement_of(w, p.storey)?;
    let driven = p.kind == "driven";
    let id = match p.id {
        None => {
            let g = match p.guid.as_deref().filter(|g| !g.is_empty()) {
                Some(g) => JV::s(g),
                None => w.guid(),
            };
            let (oh, n) = (w.owner_history(), w.l("Pile"));
            let lp = w.place_at(st, p.at[0], p.at[1], 0.0, 0.0)?;
            let (pre, con) = (
                if w.v4 { if driven { "DRIVEN" } else { "BORED" } } else { "NOTDEFINED" },
                if driven { "PRECAST_CONCRETE" } else { "CAST_IN_PLACE" },
            );
            let id = w.make("IFCPILE", vec![g, oh, n, JV::Null, JV::Null, JV::H(lp), JV::Null, JV::Null, JV::e(pre), JV::e(con)])?;
            w.contain(id, p.storey)?;
            id
        }
        Some(id) => {
            if let Some(lp) = placement_of(w, id)? {
                w.move_placement(lp, p.at[0], p.at[1], 0.0, 0.0)?;
            }
            id
        }
    };
    let pt = w.point2(0.0, 0.0)?;
    let ax = w.make("IFCAXIS2PLACEMENT2D", vec![JV::H(pt), JV::Null])?;
    let radius = round6(w.u(p.diameter / 2.0));
    let prof = w.make("IFCCIRCLEPROFILEDEF", vec![JV::s("AREA"), JV::Null, JV::H(ax), JV::Num(radius)])?;
    let item = w.extrude(prof, p.top - p.length, p.length)?;
    let style = concrete(w)?;
    w.style_item(item, style)?;
    let rep = w.rep("body", "Body", "SweptSolid", &[item])?;
    w.set_shape(id, &[rep])?;
    let name = format!("{} pile D{}", if driven { "Driven" } else { "Bored" }, size_text(w, p.diameter));
    set_typing(w, id, "IFCPILETYPE", if driven { "DRIVEN" } else { "BORED" }, &name, "concrete")?;
    let area = std::f64::consts::PI * (p.diameter / 2.0).powi(2);
    w.upsert_pset(
        id,
        "Pset_PileCommon",
        &[row("Reference", "IFCIDENTIFIER", P::s(&name)), row("LoadBearing", "IFCBOOLEAN", P::Bool(true))],
    )?;
    let q = |n: &str, k: &'static str, v: f64| -> QRow { (n.to_string(), k, v) };
    w.upsert_qto(
        id,
        "Qto_PileBaseQuantities",
        &[
            q("Length", "length", p.length),
            q("CrossSectionArea", "area", area),
            q("OuterSurfaceArea", "area", std::f64::consts::PI * p.diameter * p.length),
            q("GrossVolume", "volume", area * p.length),
            q("NetVolume", "volume", area * p.length),
        ],
    )?;
    let u = |w: &W<'_>, mm: f64| P::Num(round6(w.u(mm)));
    let rows = vec![
        row("Diameter", "IFCLENGTHMEASURE", u(w, p.diameter)),
        row("Length", "IFCLENGTHMEASURE", u(w, p.length)),
        row("Top", "IFCLENGTHMEASURE", u(w, p.top)),
        row("Kind", "IFCLABEL", P::s(if driven { "driven" } else { "bored" })),
        row("Cap", "IFCLABEL", P::s(&p.cap)),
        row("Index", "IFCINTEGER", P::Num(if p.index.is_nan() || p.index == 0.0 { 0.0 } else { p.index })),
    ];
    w.upsert_pset(id, PILE_PSET, &rows)?;
    Ok(id)
}
fn walls_u(w: &W<'_>, mm: f64) -> P {
    P::Num(round6(w.u(mm)))
}
/// `writeFooting(w, f, all)`: a footing's placement, shape, type, sets and (a pile cap's) piles. `all` = readPiles of the model.
pub fn write_footing(w: &mut W<'_>, f: &FootingW, all: Option<&[PileRec]>) -> R<Id> {
    if f.kind == "strip" {
        return write_strip(w, f);
    }
    if !(f.width >= 100.0) || !(f.length >= 100.0) || !(f.thickness >= 50.0) {
        return refuse("struct.err.ft.size");
    }
    let cap = f.kind == "pilecap";
    let st = placement_of(w, f.storey)?;
    let guid = match f.guid.as_deref().filter(|g| !g.is_empty()) {
        Some(g) => g.to_string(),
        None => w.guid().val_str().unwrap_or_default(),
    };
    let pre = if cap { "PILE_CAP" } else { "PAD_FOOTING" };
    let id = match f.id {
        None => {
            let (oh, n) = (w.owner_history(), w.l(if cap { "Pile cap" } else { "Pad footing" }));
            let lp = w.place_at(st, f.at[0], f.at[1], 0.0, f.angle)?;
            let id = w.make("IFCFOOTING", vec![JV::s(&guid), oh, n, JV::Null, JV::Null, JV::H(lp), JV::Null, JV::Null, JV::e(pre)])?;
            w.contain(id, f.storey)?;
            id
        }
        Some(id) => {
            let mut l = w.touch(id)?;
            let was = l.a("Name").val_str().unwrap_or_default();
            if l.a("PredefinedType").val_str().as_deref() != Some(pre) {
                l.set("PredefinedType", JV::e(pre));
                if was == "Pile cap" || was == "Pad footing" {
                    l.set("Name", w.l(if cap { "Pile cap" } else { "Pad footing" }));
                }
                w.write(&mut l)?;
            }
            if let Some(lp) = placement_of(w, id)? {
                w.move_placement(lp, f.at[0], f.at[1], 0.0, f.angle)?;
            }
            id
        }
    };
    let (hw, hl) = (f.width / 2.0, f.length / 2.0);
    let item = w.boxx(-hw, -hl, f.top - f.thickness, hw, hl, f.top)?;
    let style = concrete(w)?;
    w.style_item(item, style)?;
    let rep = w.rep("body", "Body", "SweptSolid", &[item])?;
    w.set_shape(id, &[rep])?;
    let name = format!(
        "{} {} x {} x {}",
        if cap { "Pile cap" } else { "Pad footing" },
        size_text(w, f.width),
        size_text(w, f.length),
        size_text(w, f.thickness)
    );
    set_typing(w, id, "IFCFOOTINGTYPE", pre, &name, "concrete")?;
    let area = f.width * f.length;
    w.upsert_pset(
        id,
        "Pset_FootingCommon",
        &[row("Reference", "IFCIDENTIFIER", P::s(&name)), row("LoadBearing", "IFCBOOLEAN", P::Bool(true))],
    )?;
    let q = |n: &str, k: &'static str, v: f64| -> QRow { (n.to_string(), k, v) };
    w.upsert_qto(
        id,
        "Qto_FootingBaseQuantities",
        &[
            q("Length", "length", f.length),
            q("Width", "length", f.width),
            q("Height", "length", f.thickness),
            q("CrossSectionArea", "area", area),
            q("GrossVolume", "volume", area * f.thickness),
            q("NetVolume", "volume", area * f.thickness),
        ],
    )?;
    let n = if cap && PILE_COUNTS.iter().any(|c| *c as f64 == f.piles) { f.piles } else { 0.0 };
    let orz = |v: f64| if v.is_nan() { 0.0 } else { v };
    let rows = vec![
        row("Kind", "IFCLABEL", P::s(if cap { "pilecap" } else { "pad" })),
        row("Width", "IFCLENGTHMEASURE", walls_u(w, f.width)),
        row("Length", "IFCLENGTHMEASURE", walls_u(w, f.length)),
        row("Thickness", "IFCLENGTHMEASURE", walls_u(w, f.thickness)),
        row("Angle", "IFCREAL", P::Num(round_d(orz(f.angle), 6))),
        row("Top", "IFCLENGTHMEASURE", walls_u(w, f.top)),
        row("Piles", "IFCINTEGER", P::Num(n)),
        row("PileDiameter", "IFCLENGTHMEASURE", walls_u(w, orz(f.pile_dia))),
        row("PileLength", "IFCLENGTHMEASURE", walls_u(w, orz(f.pile_length))),
        row("PileSpacing", "IFCLENGTHMEASURE", walls_u(w, orz(f.pile_spacing))),
        row("PileKind", "IFCLABEL", P::s(if f.pile_kind == "driven" { "driven" } else { "bored" })),
    ];
    w.upsert_pset(id, FOOTING_PSET, &rows)?;
    // the cap's own piles: kept in order, made or dropped to match the count
    let have: Vec<PileRec> = match all {
        Some(a) => a.to_vec(),
        None if f.id.is_some() => read_piles(w, None)?,
        None => Vec::new(),
    };
    let mut mine: Vec<PileRec> = have.into_iter().filter(|p| p.cap == guid).collect();
    mine.sort_by(|a, b| a.index.cmp(&b.index));
    let spacing = if f.pile_spacing.is_nan() || f.pile_spacing == 0.0 { FOOTING_DEFAULTS.pile_spacing } else { f.pile_spacing };
    let pts = pile_layout(n, spacing);
    for (i, qp) in pts.iter().enumerate() {
        let r = turn(*qp, f.angle);
        write_pile(
            w,
            &PileW {
                id: mine.get(i).map(|p| p.id),
                guid: None,
                storey: f.storey,
                at: [f.at[0] + r[0], f.at[1] + r[1]],
                diameter: f.pile_dia,
                length: f.pile_length,
                top: f.top - f.thickness,
                kind: f.pile_kind.clone(),
                cap: guid.clone(),
                index: (i + 1) as f64,
            },
        )?;
    }
    if mine.len() > pts.len() {
        let gone: Vec<Id> = mine[pts.len()..].iter().map(|p| p.id).collect();
        w.drop_product(&gone)?;
    }
    Ok(id)
}
/// `stripBody(w, id, f, poly)`: a strip footing's body (its outline as built) and quantities
fn strip_body(w: &mut W<'_>, id: Id, f: &FootingW, poly: &[[f64; 2]]) -> R<()> {
    let r = strip_rect(f.a, f.b);
    let local: Vec<[f64; 2]> = poly.iter().map(|p| turn([p[0] - r.at[0], p[1] - r.at[1]], -r.angle)).collect();
    let prof = w.profile(&local, None)?;
    let item = w.extrude(prof, f.top - f.thickness, f.thickness)?;
    let style = concrete(w)?;
    w.style_item(item, style)?;
    let rep = w.rep("body", "Body", "SweptSolid", &[item])?;
    w.set_shape(id, &[rep])?;
    let v = poly_area(poly) * f.thickness;
    let q = |n: &str, k: &'static str, v: f64| -> QRow { (n.to_string(), k, v) };
    w.upsert_qto(
        id,
        "Qto_FootingBaseQuantities",
        &[
            q("Length", "length", r.length),
            q("Width", "length", f.width),
            q("Height", "length", f.thickness),
            q("CrossSectionArea", "area", f.width * f.thickness),
            q("GrossVolume", "volume", v),
            q("NetVolume", "volume", v),
        ],
    )?;
    Ok(())
}
/// `writeStrip(w, f)`: a strip footing from its line a → b (call `regen_strips` afterwards so the corners are cut)
fn write_strip(w: &mut W<'_>, f: &FootingW) -> R<Id> {
    if !(f.width >= 100.0) || !(f.thickness >= 50.0) {
        return refuse("struct.err.ft.size");
    }
    let r = strip_rect(f.a, f.b);
    if !(r.length >= f.width - 0.5) {
        return refuse("struct.err.strip.short");
    }
    let st = placement_of(w, f.storey)?;
    let id = match f.id {
        None => {
            let g = match f.guid.as_deref().filter(|g| !g.is_empty()) {
                Some(g) => g.to_string(),
                None => w.guid().val_str().unwrap_or_default(),
            };
            let (oh, n) = (w.owner_history(), w.l("Strip footing"));
            let lp = w.place_at(st, r.at[0], r.at[1], 0.0, r.angle)?;
            let id =
                w.make("IFCFOOTING", vec![JV::s(&g), oh, n, JV::Null, JV::Null, JV::H(lp), JV::Null, JV::Null, JV::e("STRIP_FOOTING")])?;
            w.contain(id, f.storey)?;
            id
        }
        Some(id) => {
            if let Some(lp) = placement_of(w, id)? {
                w.move_placement(lp, r.at[0], r.at[1], 0.0, r.angle)?;
            }
            id
        }
    };
    let poly = footing_poly(&Footing { at: r.at, width: f.width, length: r.length, angle: r.angle, top: f.top });
    strip_body(w, id, f, &poly)?;
    let name = format!("Strip footing {} x {}", size_text(w, f.width), size_text(w, f.thickness));
    set_typing(w, id, "IFCFOOTINGTYPE", "STRIP_FOOTING", &name, "concrete")?;
    w.upsert_pset(
        id,
        "Pset_FootingCommon",
        &[row("Reference", "IFCIDENTIFIER", P::s(&name)), row("LoadBearing", "IFCBOOLEAN", P::Bool(true))],
    )?;
    let rows = vec![
        row("Kind", "IFCLABEL", P::s("strip")),
        row("AX", "IFCLENGTHMEASURE", walls_u(w, f.a[0])),
        row("AY", "IFCLENGTHMEASURE", walls_u(w, f.a[1])),
        row("BX", "IFCLENGTHMEASURE", walls_u(w, f.b[0])),
        row("BY", "IFCLENGTHMEASURE", walls_u(w, f.b[1])),
        row("Width", "IFCLENGTHMEASURE", walls_u(w, f.width)),
        row("Thickness", "IFCLENGTHMEASURE", walls_u(w, f.thickness)),
        row("Top", "IFCLENGTHMEASURE", walls_u(w, f.top)),
    ];
    w.upsert_pset(id, FOOTING_PSET, &rows)?;
    Ok(id)
}
/// `regenStrips(w, storey)`: the level's strips made again with their corners and T ends as they are now
pub fn regen_strips(w: &mut W<'_>, storey: Id) -> R<()> {
    for f in read_footings(w, Some(storey))? {
        if f.kind == "strip"
            && let Some(o) = &f.outline
        {
            strip_body(w, f.id, &FootingW::of(&f), o)?;
        }
    }
    Ok(())
}
/// What the placing and changing operations give: the first id, all ids and, for the placing ones, GlobalId → id.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct FootOut {
    pub id: Option<Id>,
    pub ids: Vec<Id>,
    pub made: Vec<(String, Id)>,
}
impl FootOut {
    pub fn to_json(&self) -> J {
        json!({ "id": self.id, "ids": self.ids, "made": self.made.iter().map(|(g, i)| json!([g, i])).collect::<Vec<_>>() })
    }
}
/// A hook run after a footing change with the level (the host's follower: ground-followers, column bases)
pub type Follower<'a> = Option<&'a mut dyn FnMut(&mut W<'_>, Id) -> R<()>>;
fn level_of(w: &mut W<'_>, guid: &str) -> R<Id> {
    match w.by_guid(guid)? {
        Some(s) => Ok(s),
        None => refuse("model.err.nolevel"),
    }
}
fn pts_of_spec(spec: &J, key: &str) -> Vec<[f64; 2]> {
    spec.get(key).and_then(J::as_array).map(|a| a.iter().map(|p| [num(p.get(0)), num(p.get(1))]).collect()).unwrap_or_default()
}
fn spec_num(spec: &J, k: &str, d: f64) -> f64 {
    match get(spec, k) {
        Some(v) => num(Some(v)),
        None => d,
    }
}
/// `placeStrips(spec)`: spec = { storey, segs: [{ a, b }], width, thickness, top }
pub fn place_strips(w: &mut W<'_>, spec: &J, follower: Follower<'_>) -> R<FootOut> {
    let (width, thickness, top) =
        (spec_num(spec, "width", STRIP_WIDTH), spec_num(spec, "thickness", STRIP_THICKNESS), spec_num(spec, "top", STRIP_TOP));
    let st = level_of(w, &sstr(get(spec, "storey")))?;
    let mut out = FootOut::default();
    for g in spec.get("segs").and_then(J::as_array).map(Vec::as_slice).unwrap_or(&[]) {
        let guid = w.guid().val_str().unwrap_or_default();
        let (a, b) = (
            [num(g.get("a").and_then(|p| p.get(0))), num(g.get("a").and_then(|p| p.get(1)))],
            [num(g.get("b").and_then(|p| p.get(0))), num(g.get("b").and_then(|p| p.get(1)))],
        );
        let f = FootingW {
            id: None,
            guid: Some(guid.clone()),
            storey: st,
            kind: "strip".into(),
            at: [0.0; 2],
            a,
            b,
            width,
            length: 0.0,
            thickness,
            angle: 0.0,
            top,
            piles: 0.0,
            pile_dia: 0.0,
            pile_length: 0.0,
            pile_spacing: 0.0,
            pile_kind: "bored".into(),
        };
        let id = write_strip(w, &f)?;
        out.made.push((guid, id));
        out.ids.push(id);
    }
    regen_strips(w, st)?;
    if let Some(f) = follower {
        f(w, st)?;
    }
    out.id = out.ids.first().copied();
    Ok(out)
}
/// `placeFootings(spec)` without `lowerColumns` (columns stand on model-columns.js, which this crate does not hold): spec = { storey, points, kind, width, … }
pub fn place_footings(w: &mut W<'_>, spec: &J, follower: Follower<'_>) -> R<FootOut> {
    let d = &FOOTING_DEFAULTS;
    let kind = match get(spec, "kind") {
        Some(k) => sstr(Some(k)),
        None => d.kind.to_string(),
    };
    let pile_kind = match get(spec, "pileKind") {
        Some(k) => sstr(Some(k)),
        None => d.pile_kind.to_string(),
    };
    let st = level_of(w, &sstr(get(spec, "storey")))?;
    let mut out = FootOut::default();
    let mut foots: Vec<Footing> = Vec::new();
    for p in pts_of_spec(spec, "points") {
        let guid = w.guid().val_str().unwrap_or_default();
        let f = FootingW {
            id: None,
            guid: Some(guid.clone()),
            storey: st,
            kind: kind.clone(),
            at: p,
            a: [0.0; 2],
            b: [0.0; 2],
            width: spec_num(spec, "width", d.width),
            length: spec_num(spec, "length", d.length),
            thickness: spec_num(spec, "thickness", d.thickness),
            angle: spec_num(spec, "angle", d.angle),
            top: spec_num(spec, "top", d.top),
            piles: spec_num(spec, "piles", d.piles as f64),
            pile_dia: spec_num(spec, "pileDia", d.pile_dia),
            pile_length: spec_num(spec, "pileLength", d.pile_length),
            pile_spacing: spec_num(spec, "pileSpacing", d.pile_spacing),
            pile_kind: pile_kind.clone(),
        };
        let id = write_footing(w, &f, Some(&[]))?;
        out.made.push((guid, id));
        out.ids.push(id);
        foots.push(Footing { at: p, width: f.width, length: f.length, angle: f.angle, top: f.top });
    }
    if crate::jsv::truthy(get(spec, "lowerColumns")) {
        lower_columns_onto(w, st, &foots, &[])?;
    }
    if let Some(f) = follower {
        f(w, st)?;
    }
    out.id = out.ids.first().copied();
    Ok(out)
}
/// `lowerColumnsOnto(w, storey, foots, piles)`: columns of the level standing over one of `foots` (or a lone pile of `piles`) get their base on that top → n changed
pub fn lower_columns_onto(w: &mut W<'_>, storey: Id, foots: &[Footing], piles: &[PileRec]) -> R<usize> {
    let mut n = 0;
    for c in crate::draw::model_columns::read_columns(w, Some(storey))? {
        let top = match footing_at(foots, c.at) {
            Some(f) => Some(f.top),
            None => piles
                .iter()
                .find(|x| x.cap.is_empty() && cc_io_ifc::jsmath::hypot2(x.at[0] - c.at[0], x.at[1] - c.at[1]) <= x.diameter / 2.0 + 0.5)
                .map(|p| p.top),
        };
        let Some(top) = top else { continue };
        let have = if c.base_offset.is_nan() { 0.0 } else { c.base_offset };
        if (have - top).abs() < 0.5 {
            continue;
        }
        let mut c2 = c.clone();
        c2.base_offset = top;
        crate::draw::model_columns::remake_column(w, &c2)?;
        n += 1;
    }
    Ok(n)
}
/// `columnsOntoFootings(storeyGuid)` inside an open writer: every column of the level standing over a footing or a pile gets its base on that top → n
pub fn columns_onto_footings_in(w: &mut W<'_>, storey_guid: &str) -> R<usize> {
    let st = level_of(w, storey_guid)?;
    let foots: Vec<Footing> = read_footings(w, Some(st))?
        .iter()
        .map(|f| Footing { at: f.at, width: f.width, length: f.length, angle: f.angle, top: f.top })
        .collect();
    let piles = read_piles(w, Some(st))?;
    let n = lower_columns_onto(w, st, &foots, &piles)?;
    if n == 0 {
        return refuse("struct.err.ft.nocolumn");
    }
    Ok(n)
}
/// `changeFooting(guid, ch)`
pub fn change_footing(w: &mut W<'_>, guid: &str, ch: &J, follower: Follower<'_>) -> R<FootOut> {
    let Some(cur) = read_footings(w, None)?.into_iter().find(|x| x.guid == guid) else { return refuse("model.err.gone") };
    let id = write_footing(w, &FootingW::of(&cur).changed(ch), None)?;
    if cur.kind == "strip"
        && let Some(s) = cur.storey
    {
        regen_strips(w, s)?;
    }
    if let (Some(f), Some(s)) = (follower, cur.storey) {
        f(w, s)?;
    }
    Ok(FootOut { id: Some(id), ids: vec![id], made: vec![] })
}
/// `removeFootings(guids)`: the footings, their piles, and the strips' corners made again
pub fn remove_footings(w: &mut W<'_>, guids: &[String], mut follower: Follower<'_>) -> R<FootOut> {
    let list: Vec<FootingRec> = read_footings(w, None)?.into_iter().filter(|x| guids.contains(&x.guid)).collect();
    let piles: Vec<PileRec> = read_piles(w, None)?.into_iter().filter(|p| guids.contains(&p.cap)).collect();
    if !list.is_empty() {
        let mut ids: Vec<Id> = list.iter().map(|x| x.id).collect();
        ids.extend(piles.iter().map(|p| p.id));
        w.drop_product(&ids)?;
    }
    let mut seen: Vec<Id> = Vec::new();
    for s in list.iter().filter_map(|x| x.storey) {
        if !seen.iter().any(|v| cc_io_ifc::model::id_key(*v) == cc_io_ifc::model::id_key(s)) {
            seen.push(s);
        }
    }
    for s in seen {
        regen_strips(w, s)?;
        if let Some(f) = follower.as_mut() {
            f(w, s)?;
        }
    }
    Ok(FootOut::default())
}
/// `placePiles(spec)`: spec = { storey, points, diameter, length, top, kind }
pub fn place_piles(w: &mut W<'_>, spec: &J) -> R<FootOut> {
    let d = &PILE_DEFAULTS;
    let st = level_of(w, &sstr(get(spec, "storey")))?;
    let kind = match get(spec, "kind") {
        Some(k) => sstr(Some(k)),
        None => d.kind.to_string(),
    };
    let mut out = FootOut::default();
    for p in pts_of_spec(spec, "points") {
        let guid = w.guid().val_str().unwrap_or_default();
        let id = write_pile(
            w,
            &PileW {
                id: None,
                guid: Some(guid.clone()),
                storey: st,
                at: p,
                diameter: spec_num(spec, "diameter", d.diameter),
                length: spec_num(spec, "length", d.length),
                top: spec_num(spec, "top", d.top),
                kind: kind.clone(),
                cap: String::new(),
                index: 0.0,
            },
        )?;
        out.made.push((guid, id));
        out.ids.push(id);
    }
    out.id = out.ids.first().copied();
    Ok(out)
}
/// `changePile(guid, ch)`
pub fn change_pile(w: &mut W<'_>, guid: &str, ch: &J) -> R<FootOut> {
    let Some(cur) = read_piles(w, None)?.into_iter().find(|x| x.guid == guid) else { return refuse("model.err.gone") };
    let id = write_pile(w, &PileW::of(&cur).changed(ch))?;
    Ok(FootOut { id: Some(id), ids: vec![id], made: vec![] })
}
/// `removePiles(guids)`
pub fn remove_piles(w: &mut W<'_>, guids: &[String]) -> R<FootOut> {
    let list: Vec<Id> = read_piles(w, None)?.into_iter().filter(|x| guids.contains(&x.guid)).map(|x| x.id).collect();
    if !list.is_empty() {
        w.drop_product(&list)?;
    }
    Ok(FootOut::default())
}
