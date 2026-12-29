//! cutters-model.js, the reading half that needs no solid geometry: the cutting solids in the file (`readCutters`), the building masses,
//! the elements a cutter can be made from, the frames a cutter and its host stand in. What cuts, keeps or adds a volume
//! (`syncCutters`, `deduct`, `wrapMass`, …) stands on the mesh and boolean code of ifc/geo-bool.js and ifc/geo-mesh.js, which this crate
//! does not hold (see the ledger).

use cc_io_ifc::model::Id;
use serde_json::{Value as J, json};

use crate::api::R;
use crate::draw::cutters_model::frame_of;
use crate::draw::writer::{W, inv4j, scale_t};
use crate::jsv::jnum;
use crate::util::mul4;
use crate::wapi::P;

pub const CUTTER_PSET: &str = "CadCraft_Cutter";
pub const CUTTER_OPEN_PSET: &str = "CadCraft_CutterOpening";
pub const CUTTER_MASS_PSET: &str = "CadCraft_CutterMass";
pub const DEDUCT_PSET: &str = "CadCraft_CutterDeduct";
pub const MODES: [&str; 3] = ["cut", "keep", "add"];
pub const SHAPES: [&str; 4] = ["box", "cylinder", "outline", "solid"];
pub const SOURCE_CLASSES: [&str; 3] = ["IFCBUILDINGELEMENTPROXY", "IFCFURNITURE", "IFCFURNISHINGELEMENT"];
const MASS_PSET: &str = "CadCraft_SiteMass";

/// One opening (or added projection) a cutter made in a host.
#[derive(Clone, Debug, PartialEq)]
pub struct CutterOpening {
    pub id: Id,
    pub host: Option<Id>,
    pub element: String,
    pub volume: f64,
    pub area: f64,
    pub added: bool,
}
/// One cutting solid as `readCutters` gives it (lengths in mm). The solid of a "from a solid" cutter is resolved by the geometry code.
#[derive(Clone, Debug, PartialEq)]
pub struct Cutter {
    pub id: Id,
    pub guid: String,
    pub name: String,
    pub shape: String,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub diameter: f64,
    pub points: Vec<[f64; 2]>,
    pub storey: String,
    pub origin: [f64; 3],
    pub angles: [f64; 3],
    /// None = every element (`'all'`)
    pub targets: Option<Vec<String>>,
    pub openings: Vec<CutterOpening>,
    pub rel: Option<Id>,
    pub failed: Vec<String>,
    pub source: String,
    pub of_solid: String,
    pub derived: String,
    pub layer: Option<f64>,
    pub last_box: Option<Vec<f64>>,
    pub mode: String,
    pub mass_changes: Vec<(String, f64)>,
}
impl Cutter {
    pub fn to_json(&self) -> J {
        let o = |i: Id| i.to_string();
        json!({ "guid": self.guid, "name": self.name, "shape": self.shape, "width": jnum(self.width), "depth": jnum(self.depth), "height": jnum(self.height),
            "diameter": jnum(self.diameter), "points": self.points.iter().map(|q| json!([jnum(q[0]), jnum(q[1])])).collect::<Vec<_>>(), "storey": self.storey,
            "origin": self.origin.iter().map(|v| jnum(*v)).collect::<Vec<_>>(), "angles": self.angles.iter().map(|v| jnum(*v)).collect::<Vec<_>>(),
            "targets": self.targets.as_ref().map_or_else(|| json!("all"), |t| json!(t)),
            "openings": self.openings.iter().map(|x| json!({ "element": x.element, "volume": jnum(x.volume), "area": jnum(x.area), "added": x.added, "hosted": x.host.is_some(), "id": o(x.id) })).collect::<Vec<_>>(),
            "hasRel": self.rel.is_some(), "failed": self.failed, "source": self.source, "ofSolid": self.of_solid, "derived": self.derived,
            "layer": self.layer.map_or(J::Null, jnum), "lastBox": self.last_box.as_ref().map_or(J::Null, |b| json!(b.iter().map(|v| jnum(*v)).collect::<Vec<_>>())),
            "mode": self.mode, "massChanges": self.mass_changes.iter().map(|(g, d)| json!({ "guid": g, "delta": jnum(*d) })).collect::<Vec<_>>() })
    }
}
/// `num(s)`: `String(s || '').split(',').map(Number)`
fn nums(s: &str) -> Vec<f64> {
    s.split(',').map(crate::js::str_num).collect()
}
fn get_n(v: &[f64], i: usize) -> f64 {
    match v.get(i) {
        Some(x) if !x.is_nan() => *x,
        _ => 0.0,
    }
}
/// `x || 0` then `Number`: the text of a set value, empty when missing
fn field(ps: &std::collections::HashMap<String, P>, k: &str) -> String {
    match ps.get(k) {
        Some(p) if p.truthy() => p.string(),
        _ => String::new(),
    }
}
fn ptsof(s: &str) -> Vec<[f64; 2]> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split(';')
        .filter_map(|x| {
            let v: Vec<f64> = x.split(',').map(crate::js::str_num).collect();
            (v.len() == 2 && v.iter().all(|n| n.is_finite())).then(|| [v[0], v[1]])
        })
        .collect()
}
/// `readCutters(w)`
pub fn read_cutters(w: &mut W<'_>) -> R<Vec<Cutter>> {
    let mm = w.unit_mm;
    let mut out: Vec<Cutter> = Vec::new();
    for id in w.ids("IFCGROUP") {
        let Some(ps) = w.read_pset(id, CUTTER_PSET)? else { continue };
        let l = w.must(id)?;
        let o = nums(&field(&ps, "Origin"));
        let a = nums(&field(&ps, "Angles"));
        let n = |k: &str| crate::js::str_num(&field(&ps, k)) * mm;
        let shape = match ps.get("Shape").map(P::string) {
            Some(s) if SHAPES.contains(&s.as_str()) => s,
            _ => "box".to_string(),
        };
        let targets = match ps.get("Targets") {
            Some(p) if p.truthy() && p.string() != "all" => {
                Some(p.string().split(',').filter(|x| !x.is_empty()).map(str::to_string).collect())
            }
            _ => None,
        };
        let layer = match ps.get("Layer") {
            None | Some(P::Undef) => None,
            Some(p) if p.string().is_empty() => None,
            Some(p) => Some(p.number()),
        };
        let mode = match ps.get("Mode").map(P::string) {
            Some(s) if MODES.contains(&s.as_str()) => s,
            _ => "cut".to_string(),
        };
        let mass_changes = field(&ps, "Mass")
            .split(';')
            .map(|x| x.split(':').collect::<Vec<_>>())
            .filter(|x| x.len() == 2)
            .map(|x| {
                let d = crate::js::str_num(x[1]);
                (x[0].to_string(), if d.is_nan() { 0.0 } else { d })
            })
            .collect();
        let num_or0 = |k: &str| {
            let v = n(k);
            if v.is_nan() { f64::NAN } else { v }
        };
        out.push(Cutter {
            id,
            guid: l.a("GlobalId").val_str().unwrap_or_default(),
            name: l.a("Name").val_str().filter(|s| !s.is_empty()).unwrap_or_default(),
            shape,
            width: num_or0("Width"),
            depth: num_or0("Depth"),
            height: num_or0("Height"),
            diameter: num_or0("Diameter"),
            points: ptsof(&field(&ps, "Points")).into_iter().map(|q| [q[0] * mm, q[1] * mm]).collect(),
            storey: field(&ps, "Storey"),
            origin: [get_n(&o, 0) * mm, get_n(&o, 1) * mm, get_n(&o, 2) * mm],
            angles: [get_n(&a, 0), get_n(&a, 1), get_n(&a, 2)],
            targets,
            openings: Vec::new(),
            rel: None,
            failed: Vec::new(),
            source: field(&ps, "Source"),
            of_solid: field(&ps, "OfSolid"),
            derived: field(&ps, "Derived"),
            layer,
            last_box: ps.get("LastBox").filter(|p| p.truthy()).map(|p| nums(&p.string()).into_iter().map(|v| v * mm).collect()),
            mode,
            mass_changes,
        });
    }
    if out.is_empty() {
        return Ok(out);
    }
    let hosts = w.host_index()?;
    let mut proj: std::collections::HashMap<u64, Id> = std::collections::HashMap::new();
    for rid in w.ids("IFCRELPROJECTSELEMENT") {
        let r = w.must(rid)?;
        if let (Some(e), Some(f)) = (r.a("RelatingElement").href(), r.a("RelatedFeatureElement").href()) {
            proj.insert(cc_io_ifc::model::id_key(f), e);
        }
    }
    for rid in w.ids("IFCRELASSIGNSTOGROUP") {
        let r = w.must(rid)?;
        let Some(g) = r
            .a("RelatingGroup")
            .href()
            .and_then(|h| out.iter().position(|c| cc_io_ifc::model::id_key(c.id) == cc_io_ifc::model::id_key(h)))
        else {
            continue;
        };
        out[g].rel = Some(rid);
        for h in r.a("RelatedObjects").hrefs() {
            if let Some(ps) = w.read_pset(h, CUTTER_OPEN_PSET)? {
                let k = cc_io_ifc::model::id_key(h);
                let host = hosts.void_host.get(&k).copied().or_else(|| proj.get(&k).copied());
                let num = |key: &str| ps.get(key).filter(|p| p.truthy()).map_or(0.0, P::number);
                out[g].openings.push(CutterOpening {
                    id: h,
                    host,
                    element: ps.get("Element").map(P::string).unwrap_or_default(),
                    volume: num("Volume"),
                    area: num("Area"),
                    added: proj.contains_key(&k),
                });
            }
        }
    }
    for i in 0..out.len() {
        let f = w.read_pset(out[i].id, CUTTER_PSET)?.and_then(|p| p.get("Failed").cloned());
        out[i].failed = match f {
            Some(p) if p.truthy() => p.string().split(',').filter(|x| !x.is_empty()).map(str::to_string).collect(),
            _ => Vec::new(),
        };
    }
    Ok(out)
}
/// `cutterFrame(w, c)`: the cutter's frame in world millimetres
pub fn cutter_frame(w: &mut W<'_>, storey: &str, origin: [f64; 3], angles: [f64; 3]) -> R<[f64; 16]> {
    let st = match w.by_guid(storey)? {
        Some(s) => w.storey_world(s)?,
        None => return Err(crate::api::JsErr("model.err.nolevel".into())),
    };
    Ok(mul4(&st, &frame_of(origin, angles)))
}
/// `relativeFrame(w, lp, M)`: a world frame in the axes of a placement
pub fn relative_frame(w: &mut W<'_>, lp: Id, m: &[f64; 16]) -> R<[f64; 16]> {
    let hw = scale_t(&w.api.world(lp)?, w.unit_mm);
    Ok(mul4(&inv4j(&hw)?, m))
}
/// `massesOf(w)`: the building masses
pub fn masses_of(w: &mut W<'_>) -> R<Vec<(Id, String)>> {
    let mut out = Vec::new();
    for id in w.ids("IFCBUILDINGELEMENTPROXY") {
        if w.read_pset(id, MASS_PSET)?.is_some() {
            out.push((id, w.must(id)?.a("GlobalId").val_str().unwrap_or_default()));
        }
    }
    Ok(out)
}
/// `sourcesOf(w)`: the elements a cutter can be made from (id, guid, name)
pub fn sources_of(w: &mut W<'_>) -> R<Vec<(Id, String, String)>> {
    let mut out = Vec::new();
    for cls in SOURCE_CLASSES {
        for id in w.ids(cls) {
            let l = w.must(id)?;
            if l.a("Representation").href().is_some() && l.a("ObjectPlacement").href().is_some() {
                out.push((id, l.a("GlobalId").val_str().unwrap_or_default(), l.a("Name").val_str().unwrap_or_default()));
            }
        }
    }
    Ok(out)
}
/// `sourceOf(w, guid)`
pub fn source_of(w: &mut W<'_>, guid: &str) -> R<Option<(Id, String, String)>> {
    if guid.is_empty() {
        return Ok(None);
    }
    Ok(sources_of(w)?.into_iter().find(|s| s.1 == guid))
}
/// `freeSolidOf(w, guid)`: the free Solid (solids-model.js) by GlobalId, of whatever class its category gave it → (id, name)
pub fn free_solid_of(w: &mut W<'_>, guid: &str) -> R<Option<(Id, String)>> {
    let Some(id) = w.product_by_guid(guid)? else { return Ok(None) };
    if w.read_pset(id, "CadCraft_Solid")?.is_none() {
        return Ok(None);
    }
    Ok(Some((id, w.must(id)?.a("Name").val_str().unwrap_or_default())))
}
/// `anyElement(w, guid)`: an element of any class by its GlobalId (the one a derived cut belongs to), found through the types
pub fn any_element(w: &mut W<'_>, guid: &str) -> R<Option<Id>> {
    for rid in w.ids("IFCRELDEFINESBYTYPE") {
        for h in w.must(rid)?.a("RelatedObjects").hrefs() {
            if w.line(h)?.is_some_and(|l| l.a("GlobalId").val_str().as_deref() == Some(guid)) {
                return Ok(Some(h));
            }
        }
    }
    Ok(None)
}
