//! sweeps-model.js (BimCraft 0.17.0): profiles and swept trims in the IFC file. A sweep is one IfcCovering along a wall's foot or top, a
//! room's outline, a path, a floor's edge or a roof's eave or rake; its body is the closed mesh `arch_sweeps::sweep_mesh` makes of a
//! profile (`arch_profiles`) along the pieces its hosts give. Plan millimetres in the storey's axes.
//!
//! Not here, because the modules they stand on are not in this crate: the sections of beams and columns that are drawn profiles
//! (model-beams.js, model-columns.js). A caller that has them passes `members` (the elements that use a profile) and an `after` step
//! (`syncBeams`, `syncColumns`, `syncRailings`, `syncProfileRoofs`) to `save_profiles`.
//! The JavaScript's error parameters (`fill`) are not kept: an error is its catalog key.

use std::collections::{HashMap, HashSet};

use cc_io_ifc::model::{Id, id_key};
use serde_json::{Value as J, json};

use crate::api::{JsErr, R, type_err};
use crate::arch_profiles::{
    PROFILES_FORMAT, Profile, clean_profile, clean_profiles, profile_bounds, profile_to_json, starting_profiles, validate_profile,
};
use crate::arch_sweeps::{
    Opening as SOpening, Run, Segment, SweepMesh, SweepWall, chain_segments, cut_run, gaps_for, loop_run, sweep_mesh, wall_face,
};
use crate::coves_shape::{COVE_PROFILE_ID, STRIP_PROFILE_ID, Strip, clean_strip, strip_color, strip_lamps};
use crate::draw::levels::{Level, read_levels};
use crate::draw::openings::{Opening, read_openings};
use crate::draw::roof::{RoofSet, edge_kinds, roof_defaults, roof_geometry};
use crate::draw::roof_outline::{LoopOut, RoofIn, roof_outline};
use crate::draw::rooms::loop_at;
use crate::draw::slabs::{Derived, StoreyLoops, read_derived, storey_loops};
use crate::draw::tr::t;
use crate::draw::wall_model::{ModelWall, read_model_walls};
use crate::draw::writer::{QRow, Row, W, round_d, round6, row};
use crate::jsv::{get, num, sstr, truthy};
use crate::model_floors::{DrawnFloor, read_drawn_floors};
use crate::wapi::{JV, P};

pub const SWEEP_PSET: &str = "CadCraft_Sweep";
pub const PROFILES_PSET: &str = "CadCraft_Profiles";
pub const SWEEP_QTO: &str = "CadCraft_SweepQuantities";
pub const STRIP_PSET: &str = "CadCraft_Strip";
pub const TRIMS_VIEW_PSET: &str = "CadCraft_ViewTrims";
pub const MODES: [&str; 5] = ["walls", "room", "path", "floor", "roof"];

fn refuse<T>(key: &str) -> R<T> {
    Err(JsErr(key.to_string()))
}
/// `hash(s)`: FNV-1a over the UTF-16 units, then base 36 with the length
pub fn hash(s: &str) -> String {
    let mut h: u32 = 2_166_136_261;
    let mut n = 0usize;
    for u in s.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(16_777_619);
        n += 1;
    }
    format!("{}{}", base36(u64::from(h)), base36(n as u64))
}
fn base36(mut v: u64) -> String {
    if v == 0 {
        return "0".into();
    }
    let mut d = Vec::new();
    while v > 0 {
        d.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(v % 36) as usize]);
        v /= 36;
    }
    d.reverse();
    String::from_utf8(d).unwrap_or_default()
}
/// `bool(v)`: true, or the text `T`, `.T.`, `true` in any case
pub fn bool_of(v: Option<&P>) -> bool {
    match v {
        Some(P::Bool(b)) => *b,
        None | Some(P::Undef | P::Null) => false,
        Some(p) => matches!(p.string().to_lowercase().as_str(), "t" | ".t." | ".t" | "t." | "true"),
    }
}
fn project(w: &W<'_>) -> Option<Id> {
    w.ids("IFCPROJECT").first().copied()
}

// ------------------------------------------------------------------------------------------------------------ profiles
/// `readProfiles(w)`: the profiles written in the file
pub fn read_profiles(w: &mut W<'_>) -> R<Vec<Profile>> {
    let Some(p) = project(w) else { return Ok(Vec::new()) };
    let Some(ps) = w.read_pset(p, PROFILES_PSET)? else { return Ok(Vec::new()) };
    let Some(P::Str(text)) = ps.get("Profiles") else { return Ok(Vec::new()) };
    let Ok(doc) = serde_json::from_str::<J>(&text.lossy()) else { return Ok(Vec::new()) };
    Ok(clean_profiles(&doc).0.profiles)
}
/// A profile offered, and whether it is one of the starters.
#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    pub profile: Profile,
    pub builtin: bool,
}
impl Offered {
    pub fn to_json(&self) -> J {
        let mut j = profile_to_json(&self.profile);
        if self.builtin
            && let Some(m) = j.as_object_mut()
        {
            m.insert("builtin".into(), J::Bool(true));
        }
        j
    }
}
/// `allProfiles(w)`: the starters (those not changed) and the file's own
pub fn all_profiles(w: &mut W<'_>) -> R<Vec<Offered>> {
    let own = read_profiles(w)?;
    let have: HashSet<String> = own.iter().map(|p| p.id.clone()).collect();
    let mut out: Vec<Offered> =
        starting_profiles().into_iter().filter(|p| !have.contains(&p.id)).map(|p| Offered { profile: p, builtin: true }).collect();
    out.extend(own.into_iter().map(|p| Offered { profile: p, builtin: false }));
    Ok(out)
}
/// A beam, column or rail that uses a drawn profile.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub kind: String,
    pub guid: String,
    pub profile_id: String,
    pub name: String,
}
fn name_of(w: &W<'_>, id: Id) -> String {
    w.line(id).ok().flatten().and_then(|l| l.a("Name").val_str()).unwrap_or_default()
}
/// `memberUsers(w)` (MW.624): beams, columns and railings whose section is a drawn profile (a reader that fails leaves its kind out)
pub fn member_users(w: &mut W<'_>) -> Vec<Member> {
    let mut out = Vec::new();
    if let Ok(list) = crate::draw::model_beam_ops::read_beams(w, None) {
        for b in list.iter().filter(|b| b.shape == "profile" && !b.profile_id.is_empty()) {
            if let (Some(id), Some(g)) = (b.id, &b.guid) {
                out.push(Member { kind: "beam".into(), guid: g.clone(), profile_id: b.profile_id.clone(), name: name_of(w, id) });
            }
        }
    }
    if let Ok(list) = crate::draw::model_columns::read_columns(w, None) {
        for c in list.iter().filter(|c| c.shape == "profile" && !c.profile_id.is_empty()) {
            if let (Some(id), Some(g)) = (c.id, &c.guid) {
                out.push(Member { kind: "column".into(), guid: g.clone(), profile_id: c.profile_id.clone(), name: name_of(w, id) });
            }
        }
    }
    if let Ok(list) = crate::draw::resops::read_railings(w) {
        for r in list {
            let pid = match w.read_pset(r.id, crate::draw::resops::RAIL_PSET) {
                Ok(Some(ps)) => ps.get("ProfileId").filter(|p| p.truthy()).map(P::string).unwrap_or_default(),
                _ => String::new(),
            };
            if !pid.is_empty() {
                out.push(Member { kind: "railing".into(), guid: r.guid.clone(), profile_id: pid, name: name_of(w, r.id) });
            }
        }
    }
    out
}
/// `usersOf(w, profileId)`: the elements that use one profile, by name
pub fn users_of(w: &mut W<'_>, profile_id: &str, members: &[Member]) -> R<Vec<String>> {
    let mut out = Vec::new();
    for s in read_sweeps(w, None)? {
        if s.profile_id == profile_id {
            let nm = s
                .profile
                .as_ref()
                .map_or_else(|| s.profile_id.clone(), |p| if p.name.is_empty() { s.profile_id.clone() } else { p.name.clone() });
            out.push(t("sweep.used.sweep", &[("name", &nm)]));
        }
    }
    for m in members {
        out.push(if m.name.is_empty() { t(&format!("sweep.used.{}", m.kind), &[]) } else { m.name.clone() });
    }
    Ok(out)
}
/// `saveProfilesOp(list)` inside a running writer; `members` are the beams, columns and rails that use a drawn profile and `after`
/// brings them up to date (syncBeams, syncColumns, syncRailings, syncProfileRoofs) when the caller has them
pub fn save_profiles(w: &mut W<'_>, list: &J, members: &[Member], after: &mut dyn FnMut(&mut W<'_>) -> R<()>) -> R<(Id, Vec<Id>)> {
    let (doc, errors) = clean_profiles(&json!({ "profiles": list }));
    if let Some(e) = errors.first() {
        return Err(JsErr(format!("sweep.err.{}", e.code)));
    }
    let starters: HashMap<String, String> =
        starting_profiles().iter().map(|p| (p.id.clone(), crate::jsv::stringify(&profile_to_json(p)))).collect();
    let keep: Vec<Profile> = doc
        .profiles
        .into_iter()
        .filter(|p| {
            let again = clean_profile(&profile_to_json(p)).map(|q| crate::jsv::stringify(&profile_to_json(&q)));
            !(starters.contains_key(&p.id) && again.is_some_and(|a| starters.get(&p.id) == Some(&a)))
        })
        .collect();
    let Some(pr) = project(w) else { return refuse("sweep.err.noproject") };
    let mut now: HashSet<String> = keep.iter().map(|p| p.id.clone()).collect();
    now.extend(starting_profiles().into_iter().map(|p| p.id));
    now.insert(COVE_PROFILE_ID.to_string());
    now.insert(STRIP_PROFILE_ID.to_string());
    let mut used: Vec<String> = read_sweeps(w, None)?.into_iter().map(|s| s.profile_id).collect();
    used.extend(members.iter().map(|m| m.profile_id.clone()));
    if used.iter().any(|id| !id.is_empty() && !now.contains(id)) {
        return refuse("sweep.err.usedby");
    }
    let text = crate::jsv::stringify(
        &json!({ "format": PROFILES_FORMAT, "version": 1, "profiles": keep.iter().map(profile_to_json).collect::<Vec<_>>() }),
    );
    w.upsert_pset(
        pr,
        PROFILES_PSET,
        &[row("Profiles", "IFCTEXT", P::s(&text)), row("Format", "IFCLABEL", P::s(&format!("{PROFILES_FORMAT} 1")))],
    )?;
    sync_sweeps(w)?;
    after(w)?;
    Ok((pr, vec![pr]))
}
/// `trimsShown(w, key)`: a plan view's own setting, on unless the file says off
pub fn trims_shown(w: &mut W<'_>, key: &str) -> bool {
    let Some(p) = project(w) else { return true };
    if key.is_empty() {
        return true;
    }
    match w.read_pset(p, TRIMS_VIEW_PSET) {
        Ok(Some(ps)) => !matches!(ps.get(key), Some(P::Str(s)) if s.lossy() == "off"),
        _ => true,
    }
}
/// `setTrimsShown(key, on)`
pub fn set_trims_shown(w: &mut W<'_>, key: &str, on: bool) -> R<(Id, Vec<Id>)> {
    let Some(pr) = project(w).filter(|_| !key.is_empty()) else { return refuse("model.err.pens.view") };
    w.upsert_pset(pr, TRIMS_VIEW_PSET, &[row(key, "IFCLABEL", P::s(if on { "on" } else { "off" }))])?;
    Ok((pr, Vec::new()))
}

// ------------------------------------------------------------------------------------------------------------ reading sweeps
fn p0(v: f64) -> f64 {
    if v.is_nan() { 0.0 } else { v }
}
/// `ptsText(w, pts)`
pub fn pts_text(w: &W<'_>, pts: &[[f64; 3]]) -> String {
    pts.iter()
        .map(|p| {
            [p[0], p[1], if p[2].is_nan() { 0.0 } else { p[2] }]
                .iter()
                .map(|v| crate::js::num_str(round_d(w.u(*v), 4)))
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join(";")
}
/// `ptsFrom(w, text)`: plan points (2 or 3 numbers each) in mm
pub fn pts_from(unit_mm: f64, text: &str) -> Vec<Vec<f64>> {
    text.split(';')
        .filter(|r| !r.is_empty())
        .map(|r| r.split(',').map(|v| crate::js::str_num(v) * unit_mm).collect::<Vec<f64>>())
        .filter(|p| p.len() >= 2 && p.iter().all(|v| v.is_finite()))
        .collect()
}
/// `hostsText(hosts)`
pub fn hosts_text(hosts: &[(String, String)]) -> String {
    hosts.iter().map(|h| format!("{}:{}", h.0, if h.1 == "R" { "R" } else { "L" })).collect::<Vec<_>>().join(";")
}
/// `hostsFrom(text)`
pub fn hosts_from(text: &str) -> Vec<(String, String)> {
    text.split(';')
        .filter(|x| !x.is_empty())
        .map(|x| {
            let mut it = x.split(':');
            let guid = it.next().unwrap_or("").to_string();
            let side = it.next().unwrap_or("");
            (guid, if side == "R" { "R".to_string() } else { "L".to_string() })
        })
        .collect()
}
fn strip_from(text: &str) -> Strip {
    let t = if text.is_empty() { "{}" } else { text };
    match serde_json::from_str::<J>(t) {
        Ok(j) => clean_strip(Some(&j)),
        Err(_) => clean_strip(None),
    }
}
fn strip_json(s: &Strip) -> J {
    json!({ "on": s.on, "kelvin": crate::jsv::jnum(s.kelvin), "brightness": crate::jsv::jnum(s.brightness) })
}
/// One sweep as `readSweeps` gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sweep {
    pub id: Id,
    pub guid: String,
    pub storey: Option<Id>,
    pub mode: String,
    pub where_: String,
    pub host: String,
    pub hosts: Vec<(String, String)>,
    pub points: Vec<Vec<f64>>,
    pub closed: bool,
    pub stop: bool,
    pub up: f64,
    pub out: f64,
    pub flip: bool,
    pub material: String,
    pub profile: Option<Profile>,
    pub profile_id: String,
    pub state: String,
    pub key: String,
    pub length: f64,
    pub role: String,
    pub strip: Option<Strip>,
    pub group: String,
}
impl Sweep {
    pub fn to_json(&self) -> J {
        json!({ "guid": self.guid, "storey": self.storey, "mode": self.mode, "where": self.where_, "host": self.host,
            "hosts": self.hosts.iter().map(|h| json!({ "guid": h.0, "side": h.1 })).collect::<Vec<_>>(),
            "points": self.points.iter().map(|p| p.iter().map(|v| crate::jsv::jnum(*v)).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "closed": self.closed, "stop": self.stop, "up": crate::jsv::jnum(self.up), "out": crate::jsv::jnum(self.out), "flip": self.flip, "material": self.material,
            "profile": self.profile.as_ref().map_or(J::Null, profile_to_json), "profileId": self.profile_id, "state": self.state, "key": self.key,
            "length": crate::jsv::jnum(self.length), "role": self.role, "strip": self.strip.as_ref().map_or(J::Null, strip_json), "group": self.group })
    }
    /// the record as a spec for `clean_spec` (`{ ...rec }`)
    fn spec_json(&self) -> J {
        let mut j = self.to_json();
        if let Some(m) = j.as_object_mut() {
            m.remove("storey");
        }
        j
    }
}
fn ps_s(ps: &HashMap<String, P>, k: &str) -> String {
    match ps.get(k) {
        Some(p) if p.truthy() => p.string(),
        _ => String::new(),
    }
}
/// `readSweeps(w, storey)`
pub fn read_sweeps(w: &mut W<'_>, storey: Option<Id>) -> R<Vec<Sweep>> {
    let mut out = Vec::new();
    let mut so: Option<HashMap<u64, Id>> = None;
    for id in w.ids("IFCCOVERING") {
        let Some(ps) = w.read_pset(id, SWEEP_PSET)? else { continue };
        if !ps.get("Mode").is_some_and(P::truthy) {
            continue;
        }
        if so.is_none() {
            so = Some(w.storey_of()?);
        }
        let st = so.as_ref().and_then(|m| m.get(&id_key(id)).copied());
        if storey.is_some() && st != storey {
            continue;
        }
        let profile = match serde_json::from_str::<J>(&ps_s(&ps, "Profile")) {
            Ok(j) => clean_profile(&j),
            Err(_) => None,
        };
        let um = w.unit_mm;
        let mm = |k: &str| p0(ps.get(k).map_or(f64::NAN, P::number)) * um;
        let mode = match ps.get("Mode") {
            Some(P::Str(s)) if MODES.contains(&&*s.lossy()) => s.lossy().into_owned(),
            _ => "path".to_string(),
        };
        let role_s = ps.get("Role").map(P::string).unwrap_or_default();
        let role = if role_s == "cove" || role_s == "strip" { role_s } else { String::new() };
        let guid = w.must(id)?.a("GlobalId").val_str().unwrap_or_default();
        let pid = {
            let a = ps_s(&ps, "ProfileId");
            if a.is_empty() { profile.as_ref().map(|p| p.id.clone()).unwrap_or_default() } else { a }
        };
        out.push(Sweep {
            id,
            guid,
            storey: st,
            host: ps_s(&ps, "Hosts"),
            hosts: if mode == "walls" { hosts_from(&ps_s(&ps, "Hosts")) } else { Vec::new() },
            points: pts_from(um, &ps_s(&ps, "Points")),
            closed: bool_of(ps.get("Closed")),
            stop: bool_of(ps.get("Stop")),
            up: mm("Up"),
            out: mm("Out"),
            flip: bool_of(ps.get("Flip")),
            material: ps_s(&ps, "Material"),
            profile_id: pid,
            state: if matches!(ps.get("State"), Some(P::Str(s)) if s.lossy() == "lost") { "lost".into() } else { "ok".into() },
            key: ps_s(&ps, "ShapeKey"),
            length: mm("Length"),
            strip: if role == "strip" { Some(strip_from(&ps_s(&ps, "Strip"))) } else { None },
            role,
            group: ps_s(&ps, "Group"),
            where_: ps_s(&ps, "Where"),
            mode,
            profile,
        });
    }
    Ok(out)
}

// ------------------------------------------------------------------------------------------------------------ the hosts as runs
/// What `context(w)` keeps: the walls and, when asked for, the openings, levels, rooms, floors and roofs.
pub struct Ctx {
    pub walls: Vec<ModelWall>,
    open: Option<Vec<Opening>>,
    lv: Option<Vec<Level>>,
    derived: Option<Derived>,
    loops: HashMap<u64, StoreyLoops>,
    floors: Option<Vec<DrawnFloor>>,
}
impl Ctx {
    pub fn new(w: &mut W<'_>) -> R<Ctx> {
        Ok(Ctx { walls: read_model_walls(w, None)?, open: None, lv: None, derived: None, loops: HashMap::new(), floors: None })
    }
    fn openings(&mut self, w: &mut W<'_>) -> R<&[Opening]> {
        if self.open.is_none() {
            let base: Vec<_> = self.walls.iter().map(|m| m.base.clone()).collect();
            self.open = Some(read_openings(w, None, &base)?);
        }
        Ok(self.open.as_deref().unwrap_or_default())
    }
    fn levels(&mut self, w: &mut W<'_>) -> R<&[Level]> {
        if self.lv.is_none() {
            self.lv = Some(read_levels(w)?);
        }
        Ok(self.lv.as_deref().unwrap_or_default())
    }
    fn derived(&mut self, w: &mut W<'_>) -> R<&Derived> {
        if self.derived.is_none() {
            self.derived = Some(read_derived(w)?);
        }
        self.derived.as_ref().ok_or_else(|| type_err("derived"))
    }
    fn loops(&mut self, w: &mut W<'_>, st: Id) -> R<&StoreyLoops> {
        let k = id_key(st);
        if !self.loops.contains_key(&k) {
            self.loops.insert(k, storey_loops(w, st)?);
        }
        self.loops.get(&k).ok_or_else(|| type_err("loops"))
    }
    fn floors(&mut self, w: &mut W<'_>) -> R<&[DrawnFloor]> {
        if self.floors.is_none() {
            self.floors = Some(read_drawn_floors(w, None)?);
        }
        Ok(self.floors.as_deref().unwrap_or_default())
    }
}
fn sweep_wall(m: &ModelWall) -> SweepWall {
    SweepWall {
        guid: m.base.guid.clone(),
        a: m.base.a,
        b: m.base.b,
        t: m.base.t,
        bulge: m.bulge,
        base_offset: m.base.base_offset,
        height: m.base.height,
    }
}
fn opening_of(o: &Opening) -> SOpening {
    SOpening {
        kind: o.kind().to_string(),
        wall_guid: o.wall_guid.clone(),
        offset: o.offset,
        width: o.width,
        sill: o.sill,
        height: o.height,
    }
}
/// The cleaned request a sweep is made from (`cleanSpec`).
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub mode: String,
    pub where_: String,
    pub hosts: Vec<(String, String)>,
    pub host: String,
    pub points: Vec<[f64; 3]>,
    pub closed: bool,
    pub stop: bool,
    pub up: f64,
    pub out: f64,
    pub flip: bool,
    pub material: String,
    pub profile: Profile,
    pub role: String,
    pub strip: Option<Strip>,
    pub group: String,
}
/// What `sweepRuns` finds.
#[derive(Clone, Debug, PartialEq)]
pub struct Runs {
    pub pieces: Vec<Run>,
    pub band: [f64; 2],
    pub lost: bool,
    pub level: Option<Id>,
}
fn lost_runs(storey: Option<Id>) -> Runs {
    Runs { pieces: Vec::new(), band: [0.0, 0.0], lost: true, level: storey }
}
type Gaps<'a> = &'a dyn Fn([f64; 2], &Run) -> Vec<[[f64; 2]; 2]>;
/// `sideHosts(poly, walls)` of room-finish-walls.js: for each side of the outline, the walls along it, the longest stretch first
pub fn side_hosts(poly: &[[f64; 2]], walls: &[(String, [f64; 2], [f64; 2], f64, f64)]) -> Vec<Vec<String>> {
    use crate::draw::m::hypot;
    let sub = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
    let dot = |a: [f64; 2], b: [f64; 2]| a[0] * b[0] + a[1] * b[1];
    let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
    let unit = |a: [f64; 2]| {
        let l = hypot(a[0], a[1]);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        [a[0] / l, a[1] / l]
    };
    let parallel = (0.5 * std::f64::consts::PI / 180.0).sin();
    (0..poly.len())
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            let u = unit(sub(b, a));
            let l = hypot(b[0] - a[0], b[1] - a[1]);
            let mut out: Vec<(String, f64)> = Vec::new();
            for (guid, wa, wb, wt, bulge) in walls {
                if *bulge != 0.0 || cross(u, unit(sub(*wb, *wa))).abs() > parallel {
                    continue;
                }
                if (cross(u, sub(*wa, a)).abs() - wt / 2.0).abs() > 1.0 {
                    continue;
                }
                let mut s = [dot(sub(*wa, a), u), dot(sub(*wb, a), u)];
                s.sort_by(|x, y| crate::js::sign_ord(x - y));
                let over = l.min(s[1]) - 0.0f64.max(s[0]);
                if over > 10.0 {
                    out.push((guid.clone(), over));
                }
            }
            out.sort_by(|x, y| crate::js::sign_ord(y.1 - x.1));
            out.into_iter().map(|x| x.0).collect()
        })
        .collect()
}
fn bounds_y(p: &Profile) -> (f64, f64) {
    let b = profile_bounds(p);
    (b.y0, b.y1)
}
fn done(spec: &Spec, runs: &[Run], z: f64, gaps: Option<Gaps<'_>>, level: Option<Id>) -> Runs {
    let (y0, y1) = bounds_y(&spec.profile);
    let ins = spec.profile.insert[1];
    let band = [z + spec.up + y0 - ins, z + spec.up + y1 - ins];
    let mut pieces = Vec::new();
    for r in runs {
        let g = match (spec.stop, gaps) {
            (true, Some(f)) => f(band, r),
            _ => Vec::new(),
        };
        pieces.extend(cut_run(&Run { pts: r.pts.clone(), closed: r.closed, segs: Vec::new() }, &g, 20.0, 40.0));
    }
    Runs { pieces, band, lost: false, level }
}
/// `sweepRuns(w, rec, ctx)`: the pieces a sweep runs in (plan points with z, in its level's axes), the height band it fills and whether a host is lost
pub fn sweep_runs(w: &mut W<'_>, spec: &Spec, storey: Option<Id>, ctx: &mut Ctx) -> R<Runs> {
    let mode = spec.mode.as_str();
    if mode == "walls" {
        let mut segs: Vec<Segment> = Vec::new();
        let mut used: Vec<(&ModelWall, String)> = Vec::new();
        for h in &spec.hosts {
            let Some(wl) = ctx.walls.iter().find(|x| x.base.guid == h.0) else { return Ok(lost_runs(storey)) };
            used.push((wl, h.1.clone()));
            segs.extend(wall_face(&sweep_wall(wl), &h.1));
        }
        if segs.is_empty() {
            return Ok(lost_runs(storey));
        }
        let top = spec.where_ == "top";
        let z = if top {
            used.iter().fold(f64::NEG_INFINITY, |m, u| m.max(u.0.base.base_offset + u.0.base.height))
        } else {
            used.iter().fold(f64::INFINITY, |m, u| m.min(u.0.base.base_offset))
        };
        let runs = chain_segments(&segs, 1.05);
        let side_of: HashMap<String, String> = used.iter().map(|u| (u.0.base.guid.clone(), u.1.clone())).collect();
        let level = used.first().and_then(|u| u.0.base.storey);
        let swalls: Vec<SweepWall> = ctx.walls.iter().map(sweep_wall).collect();
        let hosts: HashSet<String> = side_of.keys().cloned().collect();
        let openings: Vec<SOpening> = ctx.openings(w)?.iter().map(opening_of).collect();
        let face_of = |g: &str| side_of.get(g).cloned();
        let gaps =
            move |band: [f64; 2], _r: &Run| gaps_for(&swalls, &openings, band[0], band[1], &face_of, &["door", "window"], Some(&hosts));
        return Ok(done(spec, &runs, z, Some(&gaps), level));
    }
    if mode == "room" {
        let Some(sp) = ctx.derived(w)?.spaces.iter().find(|s| s.guid == spec.host).cloned() else { return Ok(lost_runs(storey)) };
        let Some(sst) = sp.storey else { return Ok(lost_runs(storey)) };
        let bulge: HashMap<String, f64> = ctx.walls.iter().map(|m| (m.base.guid.clone(), m.bulge)).collect();
        let l = ctx.loops(w, sst)?.clone();
        let Some(lp) = loop_at(&l.loops.rooms, sp.seed) else { return Ok(lost_runs(storey)) };
        let poly = lp.poly.clone();
        let flat: Vec<(String, [f64; 2], [f64; 2], f64, f64)> =
            l.walls.iter().map(|x| (x.guid.clone(), x.a, x.b, x.t, bulge.get(&x.guid).copied().unwrap_or(0.0))).collect();
        let hosts = side_hosts(&poly, &flat);
        let mut seen: Vec<String> = Vec::new();
        for g in hosts.iter().flatten() {
            if !seen.contains(g) {
                seen.push(g.clone());
            }
        }
        let hw: Vec<&crate::draw::walls::Wall> = seen.iter().filter_map(|g| l.walls.iter().find(|x| &x.guid == g)).collect();
        if hw.is_empty() {
            return Ok(lost_runs(storey));
        }
        let top = spec.where_ == "top";
        let z = if top {
            hw.iter().fold(f64::NEG_INFINITY, |m, x| m.max(x.base_offset + x.height))
        } else {
            hw.iter().fold(f64::INFINITY, |m, x| m.min(x.base_offset))
        };
        let run = loop_run(&poly, z);
        let n = poly.len() as f64;
        let cx = poly.iter().fold(0.0, |s, q| s + q[0]) / n;
        let cy = poly.iter().fold(0.0, |s, q| s + q[1]) / n;
        let swalls: Vec<SweepWall> = l
            .walls
            .iter()
            .map(|x| SweepWall {
                guid: x.guid.clone(),
                a: x.a,
                b: x.b,
                t: x.t,
                bulge: bulge.get(&x.guid).copied().unwrap_or(0.0),
                base_offset: x.base_offset,
                height: x.height,
            })
            .collect();
        let hostset: HashSet<String> = hw.iter().map(|x| x.guid.clone()).collect();
        let sides: HashMap<String, String> = l
            .walls
            .iter()
            .map(|x| {
                let c = (x.b[0] - x.a[0]) * (cy - x.a[1]) - (x.b[1] - x.a[1]) * (cx - x.a[0]);
                (x.guid.clone(), if c >= 0.0 { "L".to_string() } else { "R".to_string() })
            })
            .collect();
        let face_of = |g: &str| sides.get(g).cloned();
        let openings: Vec<SOpening> = ctx.openings(w)?.iter().map(opening_of).collect();
        let gaps =
            move |band: [f64; 2], _r: &Run| gaps_for(&swalls, &openings, band[0], band[1], &face_of, &["door", "window"], Some(&hostset));
        return Ok(done(spec, &[run], z, Some(&gaps), Some(sst)));
    }
    if mode == "path" {
        if spec.points.len() < 2 {
            return Ok(lost_runs(storey));
        }
        let z0 = p0(spec.points[0][2]);
        let run = Run { pts: spec.points.iter().map(|q| [q[0], q[1], p0(q[2])]).collect(), closed: spec.closed, segs: Vec::new() };
        return Ok(done(spec, &[run], z0, None, storey));
    }
    if mode == "floor" {
        let Some(f) = ctx.floors(w)?.iter().find(|x| x.guid == spec.host).cloned() else { return Ok(lost_runs(storey)) };
        let mut ring = f.points.clone();
        let n = ring.len();
        let a = (0..n).fold(0.0, |s, i| s + (ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1]));
        if a > 0.0 {
            ring.reverse();
        }
        let z = if spec.where_ == "bottom" { f.offset - f.thickness } else { f.offset };
        let run = Run { pts: ring.iter().map(|q| [q[0], q[1], z]).collect(), closed: true, segs: Vec::new() };
        return Ok(done(spec, &[run], z, None, f.storey));
    }
    if mode == "roof" {
        let Some(r) = ctx.derived(w)?.roofs.iter().find(|x| x.guid == spec.host).cloned() else { return Ok(lost_runs(storey)) };
        let levels = ctx.levels(w)?.to_vec();
        let walls_lv = levels.iter().find(|l| l.guid.as_deref() == Some(r.walls.as_str())).cloned();
        let mine = levels.iter().find(|l| Some(l.id) == r.storey).cloned();
        let Some(walls_lv) = walls_lv else { return Ok(lost_runs(storey)) };
        let l = ctx.loops(w, walls_lv.id)?.clone();
        let rin = RoofIn { points: None, seed: r.seed, edges: r.edges.clone(), gables: r.gables.clone(), gutters: None, glazing: None };
        let Some(outline) = roof_outline(
            &rin,
            &l.loops
                .outlines
                .iter()
                .map(|o| LoopOut { poly: o.poly.clone(), holes: Vec::new(), area: o.area, perimeter: o.perimeter })
                .collect::<Vec<_>>(),
        ) else {
            return Ok(lost_runs(storey));
        };
        let lw: Vec<crate::draw::walls::Wall> = l.walls.clone();
        let top = {
            let m = lw.iter().fold(0.0f64, |m, x| m.max(x.base_offset + x.height));
            if m != 0.0 { m } else { walls_lv.height }
        };
        let rs: RoofSet = r.set();
        let kinds = edge_kinds(&outline.poly, &lw, &rs);
        let d = roof_defaults();
        let plan = match roof_geometry(
            &outline.poly,
            &kinds,
            r.thickness,
            if r.plate.is_finite() && r.plate > 0.0 { r.plate } else { top },
            if r.fascia.is_finite() { r.fascia } else { d.fascia },
            d.fascia_t,
            r.soffit,
        ) {
            Ok(p) => p,
            Err(_) => return Ok(lost_runs(storey)),
        };
        let dz = walls_lv.elevation - mine.map_or(walls_lv.elevation, |m| m.elevation);
        let want = if spec.where_ == "rake" { "rake" } else { "eave" };
        struct S {
            a: [f64; 2],
            b: [f64; 2],
            z: [f64; 2],
        }
        let mut segs: Vec<S> = Vec::new();
        for f in &plan.fascia {
            if f.kind != want {
                continue;
            }
            let out = f.n;
            let dd = [f.b[0] - f.a[0], f.b[1] - f.a[1]];
            let left_out = (-dd[1] * out[0] + dd[0] * out[1]) > 0.0;
            let (p, q) = if left_out { (f.a, f.b) } else { (f.b, f.a) };
            segs.push(S { a: [p[0], p[1]], b: [q[0], q[1]], z: [p[2] + dz, q[2] + dz] });
        }
        if segs.is_empty() {
            return Ok(lost_runs(storey));
        }
        let chain_in: Vec<Segment> =
            segs.iter().map(|s| Segment { a: s.a, b: s.b, t: 60.0, wall: None, from: 0.0, dir: 1.0, z0: 0.0, top: 0.0 }).collect();
        let runs: Vec<Run> = chain_segments(&chain_in, 1.05)
            .into_iter()
            .map(|rn| Run {
                closed: rn.closed,
                segs: Vec::new(),
                pts: rn
                    .pts
                    .iter()
                    .map(|q| {
                        let s = segs.iter().find(|x| {
                            crate::draw::m::hypot(x.a[0] - q[0], x.a[1] - q[1]) < 80.0
                                || crate::draw::m::hypot(x.b[0] - q[0], x.b[1] - q[1]) < 80.0
                        });
                        let near = match s {
                            Some(s)
                                if crate::draw::m::hypot(s.a[0] - q[0], s.a[1] - q[1])
                                    < crate::draw::m::hypot(s.b[0] - q[0], s.b[1] - q[1]) =>
                            {
                                s.z[0]
                            }
                            Some(s) => s.z[1],
                            None => 0.0,
                        };
                        [q[0], q[1], near]
                    })
                    .collect(),
            })
            .collect();
        let z = runs.first().and_then(|r| r.pts.first()).map_or(0.0, |p| p[2]);
        return Ok(done(spec, &runs, z, None, r.storey));
    }
    Ok(lost_runs(storey))
}

// ------------------------------------------------------------------------------------------------------------ keys and writing
fn round_num(v: f64) -> f64 {
    crate::js::round(v * 1000.0) / 1000.0
}
/// `JSON.stringify(v, replacer)` where every number is rounded to 3 decimals
fn stringify_rounded(v: &J, out: &mut String) {
    match v {
        J::Number(n) => out.push_str(&crate::js::num_str(round_num(n.as_f64().unwrap_or(f64::NAN)))),
        J::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                stringify_rounded(x, out);
            }
            out.push(']');
        }
        J::Object(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&crate::jsv::stringify(&J::String(k.clone())));
                out.push(':');
                stringify_rounded(x, out);
            }
            out.push('}');
        }
        o => out.push_str(&crate::jsv::stringify(o)),
    }
}
/// `keyOf(rec, runs)`: a hash of what the sweep's shape depends on
pub fn key_of(spec: &Spec, runs: &Runs) -> String {
    let pieces: Vec<J> = runs
        .pieces
        .iter()
        .map(|p| {
            J::Array(
                p.pts.iter().map(|q| J::Array(q.iter().map(|v| crate::jsv::jnum(crate::js::round(v * 10.0) / 10.0)).collect())).collect(),
            )
        })
        .collect();
    let all = J::Array(vec![
        profile_to_json(&spec.profile),
        crate::jsv::jnum(spec.up),
        crate::jsv::jnum(spec.out),
        J::Bool(spec.flip),
        J::Array(pieces),
    ]);
    let mut s = String::new();
    stringify_rounded(&all, &mut s);
    hash(&s)
}
fn body_item(w: &mut W<'_>, mesh: &SweepMesh) -> R<(Id, &'static str)> {
    let xyz: Vec<[f64; 3]> = mesh.points.iter().map(|p| [round6(w.u(p[0])), round6(w.u(p[1])), round6(w.u(p[2]))]).collect();
    if w.v4 {
        let coords = JV::L(xyz.iter().map(|p| JV::L(p.iter().map(|v| JV::Num(*v)).collect())).collect());
        let list = w.make("IFCCARTESIANPOINTLIST3D", if w.x3 { vec![coords, JV::Null] } else { vec![coords] })?;
        let closed = w.t("IFCBOOLEAN", P::Bool(true));
        let tris: Vec<JV> =
            mesh.tris.iter().map(|t3| JV::L(t3.iter().map(|i| w.t("IFCPOSITIVEINTEGER", P::Num(*i as f64 + 1.0))).collect())).collect();
        let item = w.make("IFCTRIANGULATEDFACESET", vec![JV::H(list), JV::Null, closed, JV::L(tris), JV::Null])?;
        return Ok((item, "Tessellation"));
    }
    let mut points = Vec::with_capacity(xyz.len());
    for p in &xyz {
        points.push(w.point3(p[0], p[1], p[2])?);
    }
    let mut faces = Vec::with_capacity(mesh.tris.len());
    for t3 in &mesh.tris {
        let ring: Vec<JV> = t3.iter().map(|i| points.get(*i).map_or(JV::Null, |p| JV::H(*p))).collect();
        let lp = w.make("IFCPOLYLOOP", vec![JV::L(ring)])?;
        let t = w.t("IFCBOOLEAN", P::Bool(true));
        let ob = w.make("IFCFACEOUTERBOUND", vec![JV::H(lp), t])?;
        faces.push(JV::H(w.make("IFCFACE", vec![JV::L(vec![JV::H(ob)])])?));
    }
    let shell = w.make("IFCCLOSEDSHELL", vec![JV::L(faces)])?;
    Ok((w.make("IFCFACETEDBREP", vec![JV::H(shell)])?, "Brep"))
}
fn covering(w: &W<'_>, spec: &Spec) -> &'static str {
    if !w.v4 {
        "NOTDEFINED"
    } else if (spec.mode == "walls" || spec.mode == "room") && spec.where_ == "foot" {
        "SKIRTINGBOARD"
    } else {
        "MOLDING"
    }
}
fn rows(w: &W<'_>, spec: &Spec, key: &str, mesh: &SweepMesh) -> Vec<Row> {
    let hosts = if spec.mode == "walls" { hosts_text(&spec.hosts) } else { spec.host.clone() };
    let points = if spec.mode == "path" { pts_text(w, &spec.points) } else { String::new() };
    let lm = |k: &str, v: f64| row(k, "IFCLENGTHMEASURE", P::Num(round6(w.u(p0(v)))));
    vec![
        row("Mode", "IFCLABEL", P::s(&spec.mode)),
        row("Where", "IFCLABEL", P::s(&spec.where_)),
        row("Hosts", "IFCTEXT", P::s(&hosts)),
        row("Points", "IFCTEXT", P::s(&points)),
        row("Closed", "IFCBOOLEAN", P::Bool(spec.closed)),
        row("Stop", "IFCBOOLEAN", P::Bool(spec.stop)),
        lm("Up", spec.up),
        lm("Out", spec.out),
        row("Flip", "IFCBOOLEAN", P::Bool(spec.flip)),
        row("Material", "IFCLABEL", P::s(&spec.material)),
        row("Profile", "IFCTEXT", P::s(&crate::jsv::stringify(&profile_to_json(&spec.profile)))),
        row("ProfileId", "IFCIDENTIFIER", P::s(&spec.profile.id)),
        row("State", "IFCLABEL", P::s("ok")),
        row("ShapeKey", "IFCIDENTIFIER", P::s(key)),
        lm("Length", mesh.length),
        row("Role", "IFCLABEL", P::s(&spec.role)),
        row(
            "Strip",
            "IFCTEXT",
            P::s(&if spec.role == "strip" {
                crate::jsv::stringify(&strip_json(&spec.strip.clone().unwrap_or_else(|| clean_strip(None))))
            } else {
                String::new()
            }),
        ),
        row("Group", "IFCIDENTIFIER", P::s(&spec.group)),
    ]
}
/// `write(w, rec, runs, guid)`: the sweep's covering written (made when `id` is None) from its runs → its id; None when the mesh is empty
fn write(w: &mut W<'_>, spec: &Spec, id: Option<Id>, runs: &Runs, guid: &str) -> R<Option<Id>> {
    let mesh = sweep_mesh(&spec.profile, &runs.pieces, spec.up, spec.out, spec.flip);
    if mesh.tris.is_empty() {
        return Ok(None);
    }
    let id = match id {
        Some(i) => i,
        None => {
            let level = runs.level.ok_or_else(|| type_err("Cannot read properties of undefined (reading 'ObjectPlacement')"))?;
            let st = w.must(level)?;
            let lp = st.a("ObjectPlacement").href().ok_or_else(|| type_err("Cannot read properties of undefined (reading 'value')"))?;
            let g = w.gid(Some(guid));
            let name = w.l(&spec.profile.name);
            let pl = w.place_at(Some(lp), 0.0, 0.0, 0.0, 0.0)?;
            let (gj, oh) = (w.gid_jv(&g), w.owner_history());
            let ptype = JV::e(covering(w, spec));
            let nid = w.make("IFCCOVERING", vec![gj, oh, name.clone(), JV::Null, name, JV::H(pl), JV::Null, JV::Null, ptype])?;
            w.note_guid(&g, nid);
            w.contain(nid, level)?;
            let mname = if spec.material.is_empty() { t("sweep.matname", &[]) } else { spec.material.clone() };
            let m = w.material(&mname)?;
            w.associate_material(nid, m)?;
            nid
        }
    };
    let (item, ty) = body_item(w, &mesh)?;
    let strip = if spec.role == "strip" { Some(spec.strip.clone().unwrap_or_else(|| clean_strip(None))) } else { None };
    let (sname, color) = match &strip {
        Some(s) => (
            format!(
                "{} {}",
                t("sweep.strip.matname", &[]),
                if s.on { format!("{} K", crate::js::num_str(s.kelvin)) } else { "-".to_string() }
            ),
            strip_color(Some(&strip_json(s))),
        ),
        None => (if spec.material.is_empty() { t("sweep.matname", &[]) } else { spec.material.clone() }, [0.9, 0.88, 0.84]),
    };
    let st = w.surface_style(&sname, color, 0.0)?;
    w.style_item(item, st)?;
    let rep = w.rep("body", "Body", ty, &[item])?;
    w.set_shape(id, &[rep])?;
    let key = key_of(spec, runs);
    w.upsert_pset(id, SWEEP_PSET, &rows(w, spec, &key, &mesh))?;
    let q: Vec<QRow> = vec![("Length".to_string(), "length", mesh.length), ("Volume".to_string(), "volume", mesh.volume)];
    w.upsert_qto(id, SWEEP_QTO, &q)?;
    if let Some(s) = &strip {
        write_strip(w, id, &mesh, runs, s)?;
    }
    Ok(Some(id))
}
fn write_strip(w: &mut W<'_>, id: Id, mesh: &SweepMesh, runs: &Runs, strip: &Strip) -> R<()> {
    let mj = json!({ "points": mesh.points, "length": crate::jsv::jnum(mesh.length) });
    let pj = J::Array(runs.pieces.iter().map(|p| json!({ "pts": p.pts, "closed": p.closed })).collect());
    let lamps = strip_lamps(&mj, &pj, Some(&strip_json(strip)), 600.0, 12.0);
    let r4 = |w: &W<'_>, v: f64| crate::js::num_str(round_d(w.u(v), 4));
    let lamp_text = lamps
        .as_array()
        .map(|a| {
            a.iter()
                .map(|l| {
                    let p = l.get("p").and_then(J::as_array).cloned().unwrap_or_default();
                    format!(
                        "{},{}",
                        p.iter().map(|v| r4(w, v.as_f64().unwrap_or(f64::NAN))).collect::<Vec<_>>().join(","),
                        crate::js::num_str(l.get("lumens").and_then(J::as_f64).unwrap_or(f64::NAN))
                    )
                })
                .collect::<Vec<_>>()
                .join(";")
        })
        .unwrap_or_default();
    let col = |i: usize| mesh.points.iter().map(|p| p[i]).collect::<Vec<f64>>();
    let mn = |v: Vec<f64>| v.into_iter().fold(f64::INFINITY, f64::min);
    let mx = |v: Vec<f64>| v.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let bx = [mn(col(0)), mn(col(1)), mn(col(2)), mx(col(0)), mx(col(1)), mx(col(2))];
    let boxt = bx.iter().map(|v| r4(w, *v)).collect::<Vec<_>>().join(",");
    w.upsert_pset(
        id,
        STRIP_PSET,
        &[
            row("On", "IFCBOOLEAN", P::Bool(strip.on)),
            row("Kelvin", "IFCREAL", P::Num(strip.kelvin)),
            row("Brightness", "IFCREAL", P::Num(strip.brightness)),
            row("Lamps", "IFCTEXT", P::s(&lamp_text)),
            row("Box", "IFCTEXT", P::s(&boxt)),
        ],
    )?;
    Ok(())
}

// ------------------------------------------------------------------------------------------------------------ operations
fn js_string(v: Option<&J>) -> String {
    sstr(v)
}
/// `cleanSpec(spec)`
pub fn clean_spec(spec: &J) -> R<Spec> {
    let Some(profile) = clean_profile(get(spec, "profile").unwrap_or(&J::Null)) else { return refuse("sweep.err.few") };
    let v = validate_profile(&profile);
    if !v.ok {
        return Err(JsErr(format!("sweep.err.{}", v.errors.first().copied().unwrap_or("few"))));
    }
    let mode = match get(spec, "mode") {
        Some(J::String(m)) if MODES.contains(&m.as_str()) => m.clone(),
        _ => return refuse("sweep.err.mode"),
    };
    let where_ = match get(spec, "where") {
        Some(x) if truthy(Some(x)) => js_string(Some(x)),
        _ => (if mode == "roof" {
            "eave"
        } else if mode == "floor" {
            "top"
        } else {
            "foot"
        })
        .to_string(),
    };
    let hosts = match get(spec, "hosts") {
        None | Some(J::Null) => Vec::new(),
        Some(J::Array(a)) => a
            .iter()
            .map(|h| {
                if h.is_null() {
                    return Err(type_err("Cannot read properties of null (reading 'guid')"));
                }
                Ok((
                    js_string(get(h, "guid").or(Some(&J::Null)).filter(|x| !x.is_null()).or(Some(&J::String("undefined".into())))),
                    if get(h, "side").and_then(J::as_str) == Some("R") { "R".to_string() } else { "L".to_string() },
                ))
            })
            .collect::<R<Vec<_>>>()?,
        Some(x) if truthy(Some(x)) => return Err(type_err("(spec.hosts || []).map is not a function")),
        Some(_) => Vec::new(),
    };
    let points: Vec<[f64; 3]> = match get(spec, "points") {
        Some(J::Array(a)) => a
            .iter()
            .map(|q| {
                let at = |i: usize| match q {
                    J::Array(x) => num(x.get(i)),
                    _ => f64::NAN,
                };
                [at(0), at(1), p0(at(2))]
            })
            .collect(),
        _ => Vec::new(),
    };
    let nz = |k: &str| p0(num(get(spec, k)));
    let role = match get(spec, "role").and_then(J::as_str) {
        Some(r @ ("cove" | "strip")) => r.to_string(),
        _ => String::new(),
    };
    let strip = if role == "strip" { Some(clean_strip(get(spec, "strip"))) } else { None };
    Ok(Spec {
        stop: if get(spec, "stop").is_some() { truthy(get(spec, "stop")) } else { where_ == "foot" },
        mode,
        where_,
        hosts,
        host: match get(spec, "host") {
            Some(x) if truthy(Some(x)) => js_string(Some(x)),
            _ => String::new(),
        },
        points,
        closed: truthy(get(spec, "closed")),
        up: nz("up"),
        out: nz("out"),
        flip: truthy(get(spec, "flip")),
        material: match get(spec, "material") {
            Some(x) if truthy(Some(x)) => js_string(Some(x)),
            _ => String::new(),
        },
        profile,
        role,
        strip,
        group: match get(spec, "group") {
            Some(x) if truthy(Some(x)) => js_string(Some(x)),
            _ => String::new(),
        },
    })
}
/// What an operation here gives.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SweepOut {
    pub id: Option<Id>,
    pub ids: Vec<Id>,
    pub guid: Option<String>,
    pub made: bool,
}
impl SweepOut {
    pub fn to_json(&self) -> J {
        let mut o = json!({ "id": self.id, "ids": self.ids });
        if let Some(g) = &self.guid {
            o["guid"] = J::String(g.clone());
        }
        o
    }
}
/// `addSweepIn(w, spec, guid)`
pub fn add_sweep_in(w: &mut W<'_>, spec: &J, guid: Option<&str>) -> R<SweepOut> {
    let mut rec = clean_spec(spec)?;
    if rec.mode == "walls" && rec.hosts.is_empty() {
        return refuse("sweep.err.nohost");
    }
    if rec.mode == "path" && rec.points.len() < 2 {
        return refuse("sweep.err.path");
    }
    let mut storey = None;
    if rec.mode == "path" {
        let lv = match get(spec, "storey") {
            Some(s) if truthy(Some(s)) => w.by_guid(&js_string(Some(s)))?,
            _ => read_levels(w)?.first().map(|l| l.id),
        };
        let Some(lv) = lv else { return refuse("model.err.nolevel") };
        storey = Some(lv);
    }
    rec.points.shrink_to_fit();
    let mut ctx = Ctx::new(w)?;
    let runs = sweep_runs(w, &rec, storey, &mut ctx)?;
    if runs.lost || runs.pieces.is_empty() {
        return refuse("sweep.err.nohost");
    }
    let g = match guid {
        Some(g) => g.to_string(),
        None => w.guid().val_str().unwrap_or_default(),
    };
    let Some(id) = write(w, &rec, None, &runs, &g)? else { return refuse("sweep.err.nohost") };
    Ok(SweepOut { id: Some(id), ids: vec![id], guid: Some(g), made: false })
}
/// `addSweep(spec)` in a running writer
pub fn add_sweep(w: &mut W<'_>, spec: &J) -> R<SweepOut> {
    clean_spec(spec)?;
    add_sweep_in(w, spec, None)
}
/// `changeSweepIn(w, guid, ch)`
pub fn change_sweep_in(w: &mut W<'_>, guid: &str, ch: &J) -> R<SweepOut> {
    let list = read_sweeps(w, None)?;
    let Some(rec) = list.iter().find(|x| x.guid == guid) else { return refuse("sweep.err.none") };
    let mut j = rec.spec_json();
    if let (Some(m), Some(c)) = (j.as_object_mut(), ch.as_object()) {
        for (k, v) in c {
            m.insert(k.clone(), v.clone());
        }
        m.insert(
            "hosts".into(),
            if get(ch, "hosts").is_some_and(|h| truthy(Some(h))) {
                c["hosts"].clone()
            } else {
                json!(rec.hosts.iter().map(|h| json!({ "guid": h.0, "side": h.1 })).collect::<Vec<_>>())
            },
        );
        m.insert("host".into(), J::String(rec.host.clone()));
    }
    let next = clean_spec(&j)?;
    let mut ctx = Ctx::new(w)?;
    let runs = sweep_runs(w, &next, rec.storey, &mut ctx)?;
    if runs.lost || runs.pieces.is_empty() {
        return refuse("sweep.err.nohost");
    }
    write(w, &next, Some(rec.id), &runs, guid)?;
    Ok(SweepOut { id: Some(rec.id), ids: vec![rec.id], ..SweepOut::default() })
}
/// `deleteSweep(guid)`
pub fn delete_sweep(w: &mut W<'_>, guid: &str) -> R<SweepOut> {
    let list = read_sweeps(w, None)?;
    let Some(rec) = list.iter().find(|x| x.guid == guid) else { return refuse("sweep.err.none") };
    w.drop_product(&[rec.id])?;
    Ok(SweepOut { id: Some(rec.id), ..SweepOut::default() })
}
/// `syncSweeps(w)`: every sweep follows its hosts; a host that is gone leaves the sweep as it is, marked lost → how many were written
pub fn sync_sweeps(w: &mut W<'_>) -> R<usize> {
    let list = read_sweeps(w, None)?;
    if list.is_empty() {
        return Ok(0);
    }
    let own: HashMap<String, Profile> = all_profiles(w)?.into_iter().map(|o| (o.profile.id.clone(), o.profile)).collect();
    let mut ctx = Ctx::new(w)?;
    let mut n = 0;
    for s in &list {
        let Some(sp) = &s.profile else { continue };
        let profile = match own.get(&s.profile_id) {
            Some(p) => clean_profile(&profile_to_json(p)).unwrap_or_else(|| sp.clone()),
            None => sp.clone(),
        };
        let mut j = s.spec_json();
        j["profile"] = profile_to_json(&profile);
        let Ok(spec) = clean_spec(&j) else { continue };
        let runs = sweep_runs(w, &spec, s.storey, &mut ctx).ok();
        match runs {
            Some(r) if !r.lost && !r.pieces.is_empty() => {
                let key = key_of(&spec, &r);
                if key == s.key && s.state == "ok" {
                    continue;
                }
                write(w, &spec, Some(s.id), &r, &s.guid)?;
                n += 1;
            }
            _ => {
                if s.state != "lost" {
                    w.upsert_pset(s.id, SWEEP_PSET, &[row("State", "IFCLABEL", P::s("lost"))])?;
                    n += 1;
                }
            }
        }
    }
    Ok(n)
}
/// One line of the schedule: lengths per profile and material.
#[derive(Clone, Debug, PartialEq)]
pub struct SweepRow {
    pub profile: String,
    pub material: String,
    pub length: f64,
    pub count: usize,
    pub ids: Vec<Id>,
    pub lost: usize,
}
/// `sweepRows(w)`
pub fn sweep_rows(w: &mut W<'_>) -> R<Vec<SweepRow>> {
    let mut by: Vec<(String, SweepRow)> = Vec::new();
    for s in read_sweeps(w, None)? {
        let name = s
            .profile
            .as_ref()
            .map_or_else(|| s.profile_id.clone(), |p| if p.name.is_empty() { s.profile_id.clone() } else { p.name.clone() });
        let k = format!("{name}\u{0}{}", s.material);
        let at = match by.iter().position(|b| b.0 == k) {
            Some(i) => i,
            None => {
                by.push((k, SweepRow { profile: name, material: s.material.clone(), length: 0.0, count: 0, ids: Vec::new(), lost: 0 }));
                by.len() - 1
            }
        };
        let r = &mut by[at].1;
        r.length += s.length;
        r.count += 1;
        r.ids.push(s.id);
        if s.state == "lost" {
            r.lost += 1;
        }
    }
    let mut out: Vec<SweepRow> = by.into_iter().map(|b| b.1).collect();
    out.sort_by(|a, b| {
        crate::js::locale_cmp_plain(&a.profile, &b.profile).then_with(|| crate::js::locale_cmp_plain(&a.material, &b.material))
    });
    Ok(out)
}
