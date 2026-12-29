//! render-bim.js (BimCraft 0.17.0), what the 3D view's lights are made from, without the viewer: `bimSite` (the site's place on
//! the earth and the true north), `psetValues`, `fixturesOf` (every light fixture of a model with its own `CadCraft_Light` set
//! and its wattage), `bimLamps` and `stripLampsOf` (the lamps a model gives the render; the viewer's own questions — is this
//! layer shown, is this element shown, where is it — are the [`LampView`] a caller supplies), and `bimIes` (the measured light
//! webs the project carries). `lampOp`'s rows are in `render_bim_pure.rs` (`lamp_rows`); the scene, meshes, door and planting
//! staging (`bimScene`, `sceneNow`, `bimDoorScene`, `stagedPlants`, `paintedGroups`, `bimColors`, `meshesOf`, `solidCount`,
//! `withElems`) build three.js geometry and are the viewer's.

use std::collections::{HashMap, HashSet};

use cc_io_ifc::jsmath::{hypot2, max, min};
use cc_io_ifc::model::{Id, id_key};
use serde_json::{Value as J, json};

use crate::api::R;
use crate::coves_shape::kelvin_rgb;
use crate::js::{num_str, round, slice16, str_num};
use crate::wapi::{Api, Line, P};

pub const LAMP_PSET: &str = "CadCraft_Light";
const KINDS: [&str; 3] = ["point", "spot", "area"];

/// The site: latitude and longitude in degrees, and the plan direction of true north (unit length).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    pub lat: f64,
    pub lon: f64,
    pub north: [f64; 2],
}

/// ifc-geo.js `compound(v)`: degrees, minutes, seconds, millionths of a second → degrees; None for no list.
fn compound(l: &Line, name: &str) -> Option<f64> {
    let crate::wapi::JV::L(items) = l.a(name) else { return None };
    if items.is_empty() {
        return None;
    }
    let a: Vec<f64> = items
        .iter()
        .map(|x| {
            let n = x.val().number();
            if n == 0.0 || n.is_nan() { 0.0 } else { n }
        })
        .collect();
    let at = |i: usize| a.get(i).copied().unwrap_or(0.0);
    Some(at(0) + at(1) / 60.0 + (at(2) + at(3) / 1e6) / 3600.0)
}

/// `bimSite(api, mid)`: the first IfcSite's latitude and longitude and the context's true north; None where the file has no site
/// or its place is out of range (or anything in the way throws).
pub fn bim_site(api: &Api) -> Option<Site> {
    bim_site_try(api).ok().flatten()
}
fn bim_site_try(api: &Api) -> R<Option<Site>> {
    let Some(site_id) = api.ids("IFCSITE", false).first().copied() else { return Ok(None) };
    let s = api.must(site_id)?;
    let (Some(lat), Some(lon)) = (compound(&s, "RefLatitude"), compound(&s, "RefLongitude")) else { return Ok(None) };
    if lat.abs() > 90.0 || lon.abs() > 180.0 {
        return Ok(None);
    }
    let mut north = [0.0, 1.0];
    for id in api.ids("IFCGEOMETRICREPRESENTATIONCONTEXT", false) {
        let c = api.must(id)?;
        let Some(d) = c.a("TrueNorth").href() else { continue };
        let Some(dl) = api.line(d)? else { continue };
        let crate::wapi::JV::L(items) = dl.a("DirectionRatios") else { continue };
        let r: Vec<f64> = items.iter().map(|x| x.val().number()).collect();
        if let (Some(a), Some(b)) = (r.first(), r.get(1))
            && hypot2(*a, *b) > 1e-9
        {
            let l = hypot2(*a, *b);
            north = [a / l, b / l];
            break;
        }
    }
    Ok(Some(Site { lat, lon, north }))
}

/// The values of a property set: its properties' names → their nominal values (a later one of the same name wins).
pub type PsetVals = HashMap<String, P>;

/// `psetValues(api, mid, rels, id, name)`: the first set of `name` among the definitions `rels` lists for `id`.
pub fn pset_values(api: &Api, rels: &HashMap<u64, Vec<Id>>, id: Id, name: &str) -> R<Option<PsetVals>> {
    for d in rels.get(&id_key(id)).map(Vec::as_slice).unwrap_or_default() {
        let Some(ps) = api.line(*d)? else { continue };
        if ps.a("Name").val_str().as_deref() != Some(name) {
            continue;
        }
        let mut out = PsetVals::new();
        for h in ps.a("HasProperties").hrefs() {
            if let Some(p) = api.line(h)?
                && p.a("Name").truthy()
            {
                out.insert(p.a("Name").val().string(), p.a("NominalValue").val());
            }
        }
        return Ok(Some(out));
    }
    Ok(None)
}
fn pv<'a>(v: &'a PsetVals, k: &str) -> &'a P {
    v.get(k).unwrap_or(&P::Undef)
}

/// Definitions (property sets) of every object a `IfcRelDefinesByProperties` lists, optionally only for `only`.
fn definitions(api: &Api, only: Option<&HashSet<u64>>) -> R<HashMap<u64, Vec<Id>>> {
    let mut rels: HashMap<u64, Vec<Id>> = HashMap::new();
    for rid in api.ids("IFCRELDEFINESBYPROPERTIES", false) {
        let Some(r) = api.line(rid)? else { continue };
        let Some(d) = r.a("RelatingPropertyDefinition").href().filter(|d| *d != 0.0) else { continue };
        for h in r.a("RelatedObjects").hrefs() {
            if only.is_none_or(|s| s.contains(&id_key(h))) {
                rels.entry(id_key(h)).or_default().push(d);
            }
        }
    }
    Ok(rels)
}

/// One light fixture: `{ name, own (CadCraft_Light | null), watts }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Fixture {
    pub id: Id,
    pub name: String,
    pub own: Option<PsetVals>,
    pub watts: Option<f64>,
}

/// `fixturesOf(api, mid)`: every light fixture of the model, in the order the JavaScript's Map holds them (the fixtures first, then
/// elements typed as a light fixture type).
pub fn fixtures_of(api: &Api) -> R<Vec<Fixture>> {
    let rels = definitions(api, None)?;
    let mut types: HashMap<u64, Option<Id>> = HashMap::new();
    let fixture_types: HashSet<u64> = api.ids("IFCLIGHTFIXTURETYPE", false).into_iter().map(id_key).collect();
    let mut typed: Vec<Id> = Vec::new();
    for rid in api.ids("IFCRELDEFINESBYTYPE", false) {
        let Some(r) = api.line(rid)? else { continue };
        let ty = r.a("RelatingType").href();
        for h in r.a("RelatedObjects").hrefs() {
            types.insert(id_key(h), ty);
            if ty.is_some_and(|t| fixture_types.contains(&id_key(t))) {
                typed.push(h);
            }
        }
    }
    let mut seen: HashSet<u64> = HashSet::new();
    let mut order: Vec<Id> = Vec::new();
    for id in api.ids("IFCLIGHTFIXTURE", false).into_iter().chain(typed) {
        if seen.insert(id_key(id)) {
            order.push(id);
        }
    }
    let mut out = Vec::new();
    for id in order {
        let Some(e) = api.line(id)? else { continue };
        let mut watts: Option<f64> = None;
        let tl = match types.get(&id_key(id)).copied().flatten() {
            Some(ty) => api.line(ty)?,
            None => None,
        };
        if let Some(tl) = tl {
            for h in tl.a("HasPropertySets").hrefs() {
                let ps = api.line(h)?;
                if ps.as_ref().and_then(|p| p.a("Name").val_str()).as_deref() != Some("Pset_LightFixtureTypeCommon") {
                    continue;
                }
                if let Some(ps) = ps {
                    for q in ps.a("HasProperties").hrefs() {
                        let p = api.line(q)?;
                        if p.as_ref().and_then(|p| p.a("Name").val_str()).as_deref() == Some("TotalWattage")
                            && let Some(p) = p
                        {
                            watts = Some(p.a("NominalValue").val().number());
                        }
                    }
                }
            }
        }
        if let Some(w2) = pset_values(api, &rels, id, "Pset_LightFixtureTypeCommon")? {
            let n = pv(&w2, "TotalWattage").number();
            if n.is_finite() {
                watts = Some(n);
            }
        }
        let name = {
            let a = e.a("Name").text_or_empty();
            if !a.is_empty() {
                a
            } else {
                let b = e.a("ObjectType").text_or_empty();
                if b.is_empty() { format!("#{}", num_str(id)) } else { b }
            }
        };
        out.push(Fixture { id, name, own: pset_values(api, &rels, id, LAMP_PSET)?, watts: watts.filter(|w| w.is_finite() && *w > 0.0) });
    }
    Ok(out)
}

/// A box in the viewer's space (metres, Y up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
}
/// What `bimLamps` asks of the viewer.
pub trait LampView {
    /// The layer of model `mi` is there and its group is visible.
    fn layer_shown(&self, mi: u32) -> bool;
    /// `!viewer.vis || viewer.vis.state(key) === SOLID`
    fn solid(&self, key: f64) -> bool;
    /// `viewer.keyBounds([key])`
    fn key_bounds(&self, key: f64) -> Option<Bounds>;
}
/// A model of the view: its place in the viewer, its file and its key base.
pub struct LampModel<'a> {
    pub mi: u32,
    pub api: &'a mut Api,
    pub key_base: f64,
}

/// One lamp of the render.
#[derive(Clone, Debug, PartialEq)]
pub struct Lamp {
    pub key: f64,
    pub name: String,
    pub kind: String,
    pub lumens: f64,
    pub on: bool,
    pub p: [f64; 3],
    pub dir: [f64; 3],
    pub color: String,
    pub angle: f64,
    pub size: [f64; 2],
}
impl Lamp {
    pub fn json(&self) -> J {
        json!({"key": self.key, "name": self.name, "kind": self.kind, "lumens": self.lumens, "on": self.on, "p": self.p, "dir": self.dir,
               "color": self.color, "angle": self.angle, "size": self.size})
    }
}

fn hex_ok(p: &P) -> Option<String> {
    let s = p.as_str()?;
    let b = s.as_bytes();
    (b.len() == 7 && b[0] == b'#' && s[1..].bytes().all(|c| c.is_ascii_hexdigit())).then(|| s.to_ascii_lowercase())
}
fn clamp_num(x: &P, lo: f64, hi: f64, d: f64) -> f64 {
    let v = x.number();
    if v.is_finite() { min(hi, max(lo, v)) } else { d }
}

/// The lamp a fixture gives, from the box the viewer has for it.
fn fixture_lamp(key: f64, f: &Fixture, bb: &Bounds) -> Lamp {
    let empty = PsetVals::new();
    let o = f.own.as_ref().unwrap_or(&empty);
    let kind_s = pv(o, "Kind").string().to_lowercase();
    let kind = if KINDS.contains(&kind_s.as_str()) { kind_s } else { "point".to_string() };
    let lumens = round(clamp_num(pv(o, "Lumens"), 1.0, 200_000.0, f.watts.map_or(800.0, |w| w * 80.0)));
    let w = max(0.05, bb.max[0] - bb.min[0]);
    let d = max(0.05, bb.max[2] - bb.min[2]);
    // MW.1346: a lamp whose source sits off the middle of the fixture says where: "east north up" in mm from the middle
    let off_s = {
        let v = pv(o, "Offset");
        if v.truthy() { v.string() } else { String::new() }
    };
    let off: Vec<f64> = off_s.split(' ').map(str_num).collect();
    let at = (off.len() == 3 && off.iter().all(|x| x.is_finite())).then_some(off);
    let ies = pv(o, "Ies");
    let mid = |i: usize| (bb.min[i] + bb.max[i]) / 2.0;
    let p = match &at {
        Some(a) => [mid(0) + a[0] / 1000.0, mid(1) + a[2] / 1000.0, mid(2) - a[1] / 1000.0],
        None => [mid(0), bb.min[1] - if kind == "area" { 0.005 } else { 0.03 }, mid(2)],
    };
    Lamp {
        key,
        name: if ies.truthy() { slice16(&ies.string(), 80) } else { f.name.clone() },
        lumens,
        on: pv(o, "On") != &P::Bool(false) && pv(o, "On").string().to_lowercase() != "false",
        p,
        dir: [0.0, -1.0, 0.0],
        color: hex_ok(pv(o, "Color")).unwrap_or_else(|| "#ffe7c4".into()),
        angle: round(clamp_num(pv(o, "Angle"), 5.0, 170.0, 60.0)),
        size: if kind == "area" { [min(w, 20.0), min(d, 20.0)] } else { [0.06, 0.06] },
        kind,
    }
}

/// `bimLamps(viewer, models)`: the lamps of every shown fixture and light strip, at most 200.
pub fn bim_lamps(view: &dyn LampView, models: &mut [LampModel<'_>]) -> R<Vec<Lamp>> {
    let mut out: Vec<Lamp> = Vec::new();
    for m in models.iter_mut() {
        if !view.layer_shown(m.mi) {
            continue;
        }
        for f in fixtures_of(m.api)? {
            let key = m.key_base + f.id;
            if !view.solid(key) {
                continue;
            }
            let Some(bb) = view.key_bounds(key) else { continue };
            out.push(fixture_lamp(key, &f, &bb));
            if out.len() >= 200 {
                return Ok(out);
            }
        }
        strip_lamps_of(view, m, &mut out)?;
        if out.len() >= 200 {
            out.truncate(200);
            return Ok(out);
        }
    }
    Ok(out)
}

fn off_flag(v: &P) -> bool {
    if *v == P::Bool(false) {
        return true;
    }
    let s = if matches!(v, P::Undef | P::Null) { String::new() } else { v.string() };
    let l = s.to_lowercase();
    l == "false" || l == "f" || l == ".f" || l == "f." || l == ".f."
}

/// `stripLampsOf(viewer, m, out)`: the lamps of the cove light strips (MW.878).
pub fn strip_lamps_of(view: &dyn LampView, m: &mut LampModel<'_>, out: &mut Vec<Lamp>) -> R<()> {
    let strips = m.api.ids("IFCCOVERING", false);
    if strips.is_empty() {
        return Ok(());
    }
    let only: HashSet<u64> = strips.iter().map(|s| id_key(*s)).collect();
    let rels = definitions(m.api, Some(&only))?;
    let um = m.api.length_unit_mm()? / 1000.0;
    for id in strips {
        let Some(st) = pset_values(m.api, &rels, id, "CadCraft_Strip")? else { continue };
        if !pv(&st, "Lamps").truthy() {
            continue;
        }
        let key = m.key_base + id;
        if !view.solid(key) {
            continue;
        }
        let Some(bb) = view.key_bounds(key) else { continue };
        let box_s = {
            let v = pv(&st, "Box");
            if v.truthy() { v.string() } else { String::new() }
        };
        let bx: Vec<f64> = box_s.split(',').map(str_num).collect();
        let own = pset_values(m.api, &rels, id, LAMP_PSET)?.unwrap_or_default();
        if bx.len() != 6 || bx.iter().any(|v| !v.is_finite()) {
            continue;
        }
        let on = !off_flag(pv(&st, "On")) && !off_flag(pv(&own, "On"));
        let kv = pv(&st, "Kelvin").number();
        let k = min(6500.0, max(2200.0, if kv.is_nan() || kv == 0.0 { 3000.0 } else { kv }));
        let rgb = kelvin_rgb(k);
        let color = format!("#{:02x}{:02x}{:02x}", rgb[0] as u32, rgb[1] as u32, rgb[2] as u32);
        let lamps_s = pv(&st, "Lamps").string();
        let name_base = match m.api.line(id)? {
            Some(l) => l.a("Name").text_or_empty(),
            None => String::new(),
        };
        for (i, l) in lamps_s.split(';').filter(|s| !s.is_empty()).enumerate() {
            let v: Vec<f64> = l.split(',').map(str_num).collect();
            if v.len() != 4 || v.iter().any(|x| !x.is_finite()) {
                continue;
            }
            // file (x, y, z) → viewer (x, z, -y), metres; the box's own corner is put on the covering's corner in the viewer
            let (lx, ly, lz) = ((v[0] - bx[0]) * um + bb.min[0], (v[2] - bx[2]) * um + bb.min[1] + 0.012, -(v[1] - bx[1]) * um + bb.max[2]);
            out.push(Lamp {
                key,
                name: format!("{name_base} {}", i + 1),
                kind: "point".into(),
                lumens: round(v[3]),
                on,
                p: [lx, ly, lz],
                dir: [0.0, 1.0, 0.0],
                color: color.clone(),
                angle: 120.0,
                size: [0.06, 0.06],
            });
        }
    }
    Ok(())
}

/// `bimIes(models, { cap, maxText })`: the light webs (name → `{ file, text }`) of the projects' `CadCraft_LightIes` sets.
pub fn bim_ies(apis: &[&Api], cap: usize, max_text: usize) -> R<Vec<(String, String, String)>> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    for api in apis {
        let Some(pid) = api.ids("IFCPROJECT", false).first().copied() else { continue };
        let only: HashSet<u64> = [id_key(pid)].into_iter().collect();
        let rels = definitions(api, Some(&only))?;
        let Some(v) = pset_values(api, &rels, pid, "CadCraft_LightIes")? else { continue };
        let webs_p = pv(&v, "Webs");
        let webs: Option<J> = if webs_p.truthy() { serde_json::from_str(&webs_p.string()).ok() } else { None };
        let entries: Vec<(String, J)> = match webs {
            Some(J::Object(m)) => m.into_iter().collect(),
            Some(J::Array(a)) => a.into_iter().enumerate().map(|(i, x)| (i.to_string(), x)).collect(),
            _ => vec![],
        };
        for (name, w) in entries {
            if out.len() >= cap {
                return Ok(out);
            }
            let Some(text) = w.get("text").and_then(J::as_str) else { continue };
            if text.encode_utf16().count() > max_text || !text.starts_with("IESNA") {
                continue;
            }
            let file = match w.get("file") {
                Some(f) if !matches!(f, J::Null | J::Bool(false)) && f.as_f64() != Some(0.0) && f.as_str() != Some("") => {
                    crate::load_takedown_read::js_string(f)
                }
                _ => String::new(),
            };
            let key = slice16(&name, 80);
            let item = (key.clone(), slice16(&file, 120), text.to_string());
            match out.iter_mut().find(|(k, _, _)| *k == key) {
                Some(slot) => *slot = item,
                None => out.push(item),
            }
        }
    }
    Ok(out)
}
