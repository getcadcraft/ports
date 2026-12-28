//! What a model says about its walls and the joins between them, BimCraft 0.17: model-walls.js `readWalls` (the tool-made walls with
//! their bulge, justification, switched-off joins, thicknesses at the ends, stacked steps, design option, hosted tie and the join
//! records), `readJoinRecords` and `syncJoins`; walls/joins.js `deriveJoins`, `reconcile`, `joinsIndex`; design-option-read.js
//! `rawSets`, `joinGroups`, `rivalWalls`; wall-stack.js `wholeStacks`; wall-host-read.js `readHostTie`.
//!
//! `read_model_walls` does not set the dependent pieces of a row that live in other files (see the ledger): everything that
//! `readWalls` puts on a row is here.

use std::collections::{HashMap, HashSet};

use cc_io_ifc::model::{Id, id_key};
use serde_json::{Map, Value as J};

use crate::api::R;
use crate::draw::levels::{name_or, read_levels};
use crate::draw::m::{self, V2};
use crate::draw::wall_assemblies::{AsmRecord, clean_show_as, clean_show_on, read_assembly_records};
use crate::draw::wall_outlines::{EndStyle, Off, WallSpec, chord_for, join_key, parse_style_token, stack_twins, step_groups};
use crate::draw::wall_taper::{CleanTaper, RawNum, clean_taper, mean_thickness};
use crate::draw::walls::{WALL_PSET, Wall, ps_num, wall_height};
use crate::draw::writer::W;
use crate::wapi::{JV, P};

pub const JOIN_NAME: &str = "CadCraft join";
pub const HALF_PSET: &str = "CadCraft_HalfWall";
pub const MEMBER_PSET: &str = "CadCraft_DesignOption";
pub const SETS_PSET: &str = "CadCraft_DesignOptions";
pub const HOST_PSET: &str = "CadCraft_FinishWall";
pub const STACK_PSET: &str = "CadCraft_WallStack";
pub const JUSTIFICATIONS: [&str; 8] = ["center", "exterior", "interior", "coreExterior", "coreInterior", "coreCenter", "left", "right"];

// ---------------------------------------------------------------------------------------------------------- join records

/// Where on a wall a join is: 'start' | 'end' | 'mid'.
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub guid: String,
    pub pos: &'static str,
}
/// A join record: `{ key, kind, a, b }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Join {
    pub key: String,
    pub kind: &'static str,
    pub a: End,
    pub b: End,
}
/// A stored join record (`readJoinRecords`).
#[derive(Clone, Debug, PartialEq)]
pub struct Stored {
    pub rel_id: Id,
    pub join: Join,
    pub style: &'static str,
    pub through: Option<String>,
}

fn cmp16(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}
/// `kindOf(p, q)`: L (end + end), T (end + mid), X (mid + mid)
pub fn kind_of(p: &str, q: &str) -> &'static str {
    if p == "mid" && q == "mid" {
        "X"
    } else if p == "mid" || q == "mid" {
        "T"
    } else {
        "L"
    }
}
/// `posOf(end)`
pub fn pos_of(end_b: bool) -> &'static str {
    if end_b { "end" } else { "start" }
}
fn key_of(a: &End, b: &End) -> String {
    join_key(&a.guid, a.pos, &b.guid, b.pos)
}
fn record(a: End, b: End) -> Join {
    let (x, y) = (format!("{}:{}", a.guid, a.pos), format!("{}:{}", b.guid, b.pos));
    let (a, b) = if cmp16(&x, &y) != std::cmp::Ordering::Greater { (a, b) } else { (b, a) };
    Join { key: key_of(&a, &b), kind: kind_of(a.pos, b.pos), a, b }
}

fn pos_name(v: &JV) -> Option<&'static str> {
    // enumOf: String(val(v) ?? '').replace(/\./g, '').toUpperCase()
    let s = match v.val() {
        P::Null | P::Undef => String::new(),
        p => p.string(),
    };
    match s.replace('.', "").to_uppercase().as_str() {
        "ATSTART" => Some("start"),
        "ATEND" => Some("end"),
        "ATPATH" => Some("mid"),
        _ => None,
    }
}

/// `readJoinRecords(w)`: our join records
pub fn read_join_records(w: &mut W<'_>) -> R<Vec<Stored>> {
    let mut out = Vec::new();
    let mut guid_of: HashMap<u64, Option<String>> = HashMap::new();
    for rel_id in w.ids("IFCRELCONNECTSPATHELEMENTS") {
        let r = w.must(rel_id)?;
        let name = r.a("Name").text_or_empty();
        if !name.starts_with(JOIN_NAME) {
            continue;
        }
        let mut g = |h: &JV| -> R<Option<String>> {
            let Some(id) = h.href().filter(|v| *v != 0.0 && !v.is_nan()) else { return Ok(None) };
            if let Some(v) = guid_of.get(&id_key(id)) {
                return Ok(v.clone());
            }
            let v = w.line(id)?.map(|l| l.a("GlobalId").text_or_empty()).filter(|s| !s.is_empty());
            guid_of.insert(id_key(id), v.clone());
            Ok(v)
        };
        let (ga, gb) = (g(r.a("RelatingElement"))?, g(r.a("RelatedElement"))?);
        let (pa, pb) = (pos_name(r.a("RelatingConnectionType")), pos_name(r.a("RelatedConnectionType")));
        let (Some(ga), Some(gb), Some(pa), Some(pb)) = (ga, gb, pa, pb) else { continue };
        let a = End { guid: ga, pos: pa };
        let b = End { guid: gb, pos: pb };
        let (style, through) = parse_style_token(name.get(JOIN_NAME.len()..).unwrap_or(""));
        let through_guid = if style == "mitre" { None } else { Some(if through == 2 { b.guid.clone() } else { a.guid.clone() }) };
        out.push(Stored { rel_id, join: Join { key: key_of(&a, &b), kind: kind_of(pa, pb), a, b }, style, through: through_guid });
    }
    Ok(out)
}

/// A wall as `deriveJoins` takes it: the ends switched off count
#[derive(Clone, Debug)]
pub struct JoinWall {
    pub guid: String,
    pub a: V2,
    pub b: V2,
    pub t: f64,
    pub bulge: f64,
    pub off_a: bool,
    pub off_b: bool,
}
const JOIN_TOL: f64 = 1.0;

/// `deriveJoins(walls, { tol })`: the records the walls' geometry and their per-end switches ask for
pub fn derive_joins(walls: &[JoinWall], tol: f64) -> Vec<Join> {
    let mut out: Vec<Join> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut add = |a: End, b: End| {
        let r = record(a, b);
        if seen.insert(r.key.clone()) {
            out.push(r);
        }
    };
    let off = |w: &JoinWall, b: bool| if b { w.off_b } else { w.off_a };
    let pt = |w: &JoinWall, b: bool| if b { w.b } else { w.a };
    let straight = |w: &JoinWall| w.bulge == 0.0 || w.bulge.is_nan();
    for i in 0..walls.len() {
        for j in (i + 1)..walls.len() {
            let (Some(w1), Some(w2)) = (walls.get(i), walls.get(j)) else { continue };
            for e1 in [false, true] {
                for e2 in [false, true] {
                    if off(w1, e1) || off(w2, e2) {
                        continue;
                    }
                    if m::dist(pt(w1, e1), pt(w2, e2)) <= tol {
                        add(End { guid: w1.guid.clone(), pos: pos_of(e1) }, End { guid: w2.guid.clone(), pos: pos_of(e2) });
                    }
                }
            }
            for (x, h) in [(w1, w2), (w2, w1)] {
                if !straight(h) {
                    continue;
                }
                let l = m::dist(h.a, h.b);
                if !(l > 0.0) {
                    continue;
                }
                let u = [(h.b[0] - h.a[0]) / l, (h.b[1] - h.a[1]) / l];
                for e in [false, true] {
                    if off(x, e) {
                        continue;
                    }
                    let p = pt(x, e);
                    let rel = [p[0] - h.a[0], p[1] - h.a[1]];
                    let s = m::dot(rel, u);
                    let half = if h.t != 0.0 && !h.t.is_nan() { h.t } else { 0.0 } / 2.0;
                    if s > tol && s < l - tol && m::cross(u, rel).abs() <= half + tol {
                        add(End { guid: x.guid.clone(), pos: pos_of(e) }, End { guid: h.guid.clone(), pos: "mid" });
                    }
                }
            }
            if straight(w1) && straight(w2) {
                let (l1, l2) = (m::dist(w1.a, w1.b), m::dist(w2.a, w2.b));
                if !(l1 > 0.0 && l2 > 0.0) {
                    continue;
                }
                let u1 = [(w1.b[0] - w1.a[0]) / l1, (w1.b[1] - w1.a[1]) / l1];
                let u2 = [(w2.b[0] - w2.a[0]) / l2, (w2.b[1] - w2.a[1]) / l2];
                let c = m::cross(u1, u2);
                if c.abs() < 1e-6 {
                    continue;
                }
                let d = [w2.a[0] - w1.a[0], w2.a[1] - w1.a[1]];
                let s = m::cross(d, u2) / c;
                let t = m::cross(d, u1) / c;
                if s > tol && s < l1 - tol && t > tol && t < l2 - tol {
                    add(End { guid: w1.guid.clone(), pos: "mid" }, End { guid: w2.guid.clone(), pos: "mid" });
                }
            }
        }
    }
    out
}

/// `reconcile(derived, stored)` → (add, remove) (the indexes into `derived` and `stored`)
pub fn reconcile(derived: &[Join], stored: &[Stored]) -> (Vec<usize>, Vec<usize>) {
    let want: HashSet<&str> = derived.iter().map(|r| r.key.as_str()).collect();
    let have: HashSet<&str> = stored.iter().map(|r| r.join.key.as_str()).collect();
    (
        derived.iter().enumerate().filter(|(_, r)| !have.contains(r.key.as_str())).map(|(i, _)| i).collect(),
        stored.iter().enumerate().filter(|(_, r)| !want.contains(r.join.key.as_str())).map(|(i, _)| i).collect(),
    )
}

/// One side of a join: `{ other, pos, otherPos, kind, key }` and, for a join with a style, `style` and `through`.
#[derive(Clone, Debug, PartialEq)]
pub struct JoinRef {
    pub other: String,
    pub pos: &'static str,
    pub other_pos: &'static str,
    pub kind: &'static str,
    pub key: String,
    pub style: Option<&'static str>,
    pub through: Option<bool>,
}
/// `joinsIndex(records)`: guid → the wall's joins (the wall's side first), in the order of the records
pub fn joins_index(records: &[&Join]) -> HashMap<String, Vec<JoinRef>> {
    let mut idx: HashMap<String, Vec<JoinRef>> = HashMap::new();
    let mk = |me: &End, other: &End, r: &Join| JoinRef {
        other: other.guid.clone(),
        pos: me.pos,
        other_pos: other.pos,
        kind: r.kind,
        key: r.key.clone(),
        style: None,
        through: None,
    };
    for r in records {
        idx.entry(r.a.guid.clone()).or_default().push(mk(&r.a, &r.b, r));
        idx.entry(r.b.guid.clone()).or_default().push(mk(&r.b, &r.a, r));
    }
    idx
}

// ------------------------------------------------------------------------------------------------------ design options

/// `String(v)` of a JSON value
fn js_string(v: &J) -> String {
    match v {
        J::Null => "null".into(),
        J::Bool(b) => b.to_string(),
        J::Number(n) => crate::js::num_str(n.as_f64().unwrap_or(f64::NAN)),
        J::String(s) => s.clone(),
        J::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { js_string(x) }).collect::<Vec<_>>().join(","),
        J::Object(_) => "[object Object]".into(),
    }
}
/// design-option-read.js `clean(s)`
fn clean_name(s: &str) -> String {
    let c: String = s.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let mut out = String::new();
    let mut ws = false;
    for ch in c.chars() {
        if ch.is_whitespace() || ch == '\u{feff}' {
            ws = true;
        } else {
            if ws && !out.is_empty() {
                out.push(' ');
            }
            ws = false;
            out.push(ch);
        }
    }
    crate::js::slice16(&out, 60)
}
/// A design-option set: its options and the primary one.
#[derive(Clone, Debug, PartialEq)]
pub struct OptSet {
    pub options: Vec<String>,
    pub primary: String,
}
/// `rawSets(w)`: the project's option sets by name
pub fn raw_sets(w: &mut W<'_>) -> R<HashMap<String, OptSet>> {
    let mut out = HashMap::new();
    let Some(pj) = w.ids("IFCPROJECT").first().copied() else { return Ok(out) };
    let Some(ps) = w.read_pset(pj, SETS_PSET)? else { return Ok(out) };
    for (name, v) in &ps {
        if !v.truthy() {
            continue;
        }
        let Ok(j) = serde_json::from_str::<J>(&v.string()) else { continue };
        let J::Object(o) = &j else { continue };
        let mut options: Vec<String> = Vec::new();
        if let Some(J::Array(a)) = o.get("options") {
            for x in a {
                let c = clean_name(&js_string(&if x.is_null() { J::String(String::new()) } else { x.clone() }));
                if !c.is_empty() && !options.contains(&c) {
                    options.push(c);
                }
            }
        }
        let Some(first) = options.first().cloned() else { continue };
        let primary = match o.get("primary") {
            Some(J::String(p)) if options.contains(p) => p.clone(),
            _ => first,
        };
        out.insert(name.clone(), OptSet { options, primary });
    }
    Ok(out)
}
/// `rivalWalls(a, b)`: two options of one set
pub fn rival_walls(a: &ModelWall, b: &ModelWall) -> bool {
    match (&a.opt, &b.opt) {
        (Some(x), Some(y)) => x.0 == y.0 && x.1 != y.1,
        _ => false,
    }
}
/// One group of walls that are joined among themselves: its members and everything they may meet.
pub struct Group<'a> {
    pub members: Vec<&'a ModelWall>,
    pub around: Vec<&'a ModelWall>,
}
/// `joinGroups(w, walls)`: None when no two walls are rivals
pub fn join_groups<'a>(w: &mut W<'_>, walls: &'a [ModelWall]) -> R<Option<Vec<Group<'a>>>> {
    let mut seen: HashMap<&str, &str> = HashMap::new();
    let mut rivals = false;
    for x in walls {
        if let Some((s, o)) = &x.opt {
            let first = *seen.entry(s.as_str()).or_insert(o.as_str());
            if first != o.as_str() {
                rivals = true;
            }
        }
    }
    if !rivals {
        return Ok(None);
    }
    let sets = raw_sets(w)?;
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<&ModelWall>> = HashMap::new();
    for x in walls {
        let k = match &x.opt {
            Some((s, o)) if sets.contains_key(s) => format!("{s}\u{0}{o}"),
            _ => String::new(),
        };
        if !groups.contains_key(&k) {
            order.push(k.clone());
        }
        groups.entry(k).or_default().push(x);
    }
    let main: Vec<&ModelWall> = walls
        .iter()
        .filter(|x| match &x.opt {
            None => true,
            Some((s, o)) => sets.get(s).is_none_or(|st| &st.primary == o),
        })
        .collect();
    let mut out = Vec::new();
    for k in order {
        let members = groups.remove(&k).unwrap_or_default();
        let around = match (k.is_empty(), members.first()) {
            (false, Some(first)) => walls.iter().filter(|x| !rival_walls(first, x)).collect(),
            _ => main.clone(),
        };
        out.push(Group { members, around });
    }
    Ok(Some(out))
}

// ------------------------------------------------------------------------------------------------------------- the walls

/// A step of a stacked wall (`stackMark`).
#[derive(Clone, Debug, PartialEq)]
pub struct StackMark {
    pub id: String,
    pub ty: String,
    pub k: f64,
    pub n: f64,
}
/// A hosted wall's tie (`readHostTie`).
#[derive(Clone, Debug, PartialEq)]
pub struct HostTie {
    pub host: String,
    pub side: Option<i32>,
    pub gap: Option<f64>,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub dir: i32,
}
/// A half wall's settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Half {
    pub run: String,
    pub bounds: bool,
    pub cap: bool,
    pub cap_thickness: f64,
    pub cap_overhang: f64,
}
/// The row `readWalls` gives for a wall.
#[derive(Clone, Debug)]
pub struct ModelWall {
    pub base: Wall,
    pub bulge: f64,
    pub justification: &'static str,
    pub join_off: Off,
    pub show_on: Option<J>,
    pub show_as: Option<String>,
    pub mark: Option<String>,
    pub reference_issue: Option<String>,
    /// the layers of the wall's type (`wall.assembly.layers`): `None` = no type
    pub assembly_layers: Option<Vec<J>>,
    /// the wall's type as `wallType` gives it (a custom type: its recipe; a starter: key, exterior and layers)
    pub assembly: Option<J>,
    pub ts: Option<f64>,
    pub te: Option<f64>,
    pub fix: Option<&'static str>,
    pub taper_issue: Option<&'static str>,
    pub half: Option<Half>,
    pub shape: Option<[String; 4]>,
    pub opt: Option<(String, String)>,
    pub stack_mark: Option<StackMark>,
    /// the step is whole (every step of its stack is there)
    pub stack: bool,
    pub host_tie: Option<HostTie>,
    pub keynote: Option<String>,
    /// `joins` (only when the file holds join records)
    pub joins: Option<Vec<JoinRef>>,
}

impl ModelWall {
    /// The row as `wallOutlines` takes it (`spec(x, x.joinOff)` of wall-adopt.js)
    pub fn spec(&self) -> WallSpec {
        WallSpec {
            key: self.base.guid.clone(),
            a: self.base.a,
            b: self.base.b,
            t: self.base.t,
            bulge: self.bulge,
            off: Some(self.join_off.clone()),
            ts: self.ts,
            te: self.te,
            fix: self.fix.map(str::to_string),
        }
    }
    fn join_wall(&self) -> JoinWall {
        JoinWall {
            guid: self.base.guid.clone(),
            a: self.base.a,
            b: self.base.b,
            t: self.base.t,
            bulge: self.bulge,
            off_a: self.join_off.a,
            off_b: self.join_off.b,
        }
    }
}

fn p_json(p: &P) -> Option<J> {
    match p {
        P::Undef => None,
        P::Null => Some(J::Null),
        P::Bool(b) => Some(J::Bool(*b)),
        P::Num(n) => Some(crate::js::jn(*n)),
        P::Str(_) => Some(J::from(p.string())),
        _ => Some(J::Null),
    }
}
fn ps_text(ps: &HashMap<String, P>, k: &str) -> String {
    match ps.get(k) {
        Some(v) if v.truthy() => v.string(),
        _ => String::new(),
    }
}
/// `/^(\.?T\.?|true)$/i.test(String(v ?? ''))` or `v === true`
fn truthy_flag(v: Option<&P>) -> bool {
    match v {
        Some(P::Bool(true)) => true,
        None | Some(P::Null) | Some(P::Undef) => false,
        Some(p) => {
            let s = p.string().to_lowercase();
            matches!(s.as_str(), "t" | ".t" | "t." | ".t." | "true")
        }
    }
}

const STARTERS: [(&str, &[(&str, f64)]); 11] = [
    ("ext-2x6", &[("siding", 19.05), ("osb", 12.7), ("studs", 139.7), ("gypsum", 12.7)]),
    ("ext-2x4", &[("siding", 19.05), ("osb", 12.7), ("studs", 88.9), ("gypsum", 12.7)]),
    ("brick-2x4", &[("brick", 92.075), ("air", 25.4), ("osb", 12.7), ("studs", 88.9), ("gypsum", 12.7)]),
    ("int-2x4", &[("gypsum", 12.7), ("studs", 88.9), ("gypsum", 12.7)]),
    ("int-2x6", &[("gypsum", 12.7), ("studs", 139.7), ("gypsum", 12.7)]),
    ("cmu-8", &[("cmu", 193.675)]),
    ("concrete-200", &[("concrete", 200.0)]),
    ("ext-300", &[("render", 15.0), ("insulation", 100.0), ("block", 175.0), ("plaster", 10.0)]),
    ("int-100", &[("gypsum", 12.5), ("studs", 75.0), ("gypsum", 12.5)]),
    ("generic-200", &[("generic", 200.0)]),
    ("generic-100", &[("generic", 100.0)]),
];
fn layer_json(mat: &str, t: f64, core: bool) -> J {
    let mut o = Map::new();
    o.insert("mat".into(), J::from(mat));
    o.insert("t".into(), crate::js::jn(t));
    o.insert("core".into(), J::Bool(core));
    J::Object(o)
}
/// The layers of `wallType(key, assemblies)`: a custom type's, or a starter's (at another thickness: "<starter>@<mm>")
pub fn type_layers(key: &str, custom: &[AsmRecord]) -> Option<Vec<J>> {
    if let Some(r) = custom.iter().find(|r| matches!(&r.key, P::Str(_)) && r.key.string() == key)
        && let Some(J::Object(o)) = &r.recipe
    {
        return Some(o.get("layers").and_then(J::as_array).cloned().unwrap_or_default());
    }
    let base_key = key.split('@').next().unwrap_or("");
    let (_, layers) = STARTERS.iter().find(|(k, _)| *k == base_key)?;
    let core_index = layers.iter().position(|(m, _)| ["studs", "block", "cmu", "concrete", "generic"].contains(m));
    let core = core_index.unwrap_or(0);
    let mut out: Vec<(String, f64, bool)> = layers.iter().enumerate().map(|(i, (m, t))| ((*m).to_string(), *t, i == core)).collect();
    if key.contains('@') {
        let want = crate::js::str_num(key.split('@').nth(1).unwrap_or(""));
        let total: f64 = layers.iter().fold(0.0, |s, l| s + l.1);
        let thick = m::max_of(layers.iter().map(|l| l.1));
        let rest = total - thick;
        if !(want > rest + 1.0 && want <= 2000.0) {
            return None;
        }
        let mut ci = 0usize;
        for (i, l) in layers.iter().enumerate() {
            if l.1 > layers.get(ci).map_or(f64::NEG_INFINITY, |c| c.1) {
                ci = i;
            }
        }
        if let Some(l) = out.get_mut(ci) {
            l.1 = want - rest;
        }
    }
    Some(out.iter().map(|(m, t, c)| layer_json(m, *t, *c)).collect())
}

/// The type object `wallType(key, assemblies)` gave (the layers are `layers`)
fn assembly_json(key: &str, custom: &[AsmRecord], layers: &[J]) -> J {
    if let Some(r) = custom.iter().find(|r| matches!(&r.key, P::Str(_)) && r.key.string() == key)
        && let Some(rc) = &r.recipe
    {
        return rc.clone();
    }
    let base_key = key.split('@').next().unwrap_or("");
    let exterior = !base_key.starts_with("int-") && base_key != "generic-100";
    let mut o = Map::new();
    o.insert("key".into(), J::from(key));
    o.insert("exterior".into(), J::Bool(exterior));
    o.insert("layers".into(), J::Array(layers.to_vec()));
    J::Object(o)
}

/// `wholeStacks(walls)`: the marks that make whole stacks: every step 0 … n-1 once, on one level
fn whole_stacks(walls: &[ModelWall]) -> HashSet<String> {
    let mut order: Vec<&str> = Vec::new();
    let mut by: HashMap<&str, Vec<&ModelWall>> = HashMap::new();
    for x in walls {
        if let Some(sm) = &x.stack_mark {
            if !by.contains_key(sm.id.as_str()) {
                order.push(sm.id.as_str());
            }
            by.entry(sm.id.as_str()).or_default().push(x);
        }
    }
    let mut out = HashSet::new();
    for id in order {
        let Some(list) = by.get(id) else { continue };
        let Some(first) = list.first().and_then(|x| x.stack_mark.as_ref()) else { continue };
        let n = first.n;
        if n < 2.0 || list.len() as f64 != n {
            continue;
        }
        let mut ks: Vec<f64> = Vec::new();
        for x in list {
            if let Some(sm) = &x.stack_mark
                && !ks.contains(&sm.k)
            {
                ks.push(sm.k);
            }
        }
        let st0 = list.first().and_then(|x| x.base.storey);
        let ok = ks.len() as f64 == n
            && ks.iter().all(|k| *k >= 0.0 && *k < n)
            && list.iter().all(|x| x.base.storey == st0 && x.stack_mark.as_ref().is_some_and(|s| s.n == n && s.ty == first.ty));
        if ok {
            for x in list {
                out.insert(x.base.guid.clone());
            }
        }
    }
    out
}

/// `readHostTie(w, id)`
pub fn read_host_tie(w: &mut W<'_>, id: Id) -> R<Option<HostTie>> {
    let Some(ps) = w.read_pset(id, HOST_PSET)? else { return Ok(None) };
    if !ps.get("Host").is_some_and(P::truthy) {
        return Ok(None);
    }
    let unit = w.unit_mm;
    let mm = |k: &str| -> Option<f64> {
        match ps.get(k) {
            None | Some(P::Null) | Some(P::Undef) => None,
            Some(v) if v.string().is_empty() => None,
            Some(v) => Some(v.number() * unit),
        }
    };
    let side = ps.get("HostSide").map_or(f64::NAN, P::number);
    let side = if side == 1.0 || side == -1.0 { Some(side as i32) } else { None };
    Ok(Some(HostTie {
        host: ps_text(&ps, "Host"),
        side,
        gap: mm("HostGap"),
        start: mm("HostStart"),
        end: mm("HostEnd"),
        dir: if ps.get("HostDir").map_or(f64::NAN, P::number) == -1.0 { -1 } else { 1 },
    }))
}

/// `readWalls(w, storey)`: every wall the tools made (pset CadCraft_Wall), as a row
pub fn read_model_walls(w: &mut W<'_>, storey: Option<Id>) -> R<Vec<ModelWall>> {
    let records = read_assembly_records(w, "wall")?;
    let assemblies: Vec<AsmRecord> = records.iter().filter(|r| r.issue.is_none()).cloned().collect();
    let list = w.api.ids("IFCWALL", true);
    let levels = read_levels(w)?;
    let so = w.storey_of()?;
    let mut out: Vec<ModelWall> = Vec::new();
    let mut seen = HashSet::new();
    for id in list {
        if !seen.insert(id_key(id)) {
            continue;
        }
        let Some(ps) = w.read_pset(id, WALL_PSET)? else { continue };
        let st = so.get(&id_key(id)).copied();
        if let Some(s) = storey
            && st != Some(s)
        {
            continue;
        }
        let line = w.must(id)?;
        let st_line = match st {
            Some(s) => w.line(s)?,
            None => None,
        };
        let lp = line.get("ObjectPlacement").filter(|v| v.truthy()).and_then(JV::href);
        let st_lp = st_line.as_ref().and_then(|s| s.get("ObjectPlacement")).filter(|v| v.truthy()).and_then(JV::href);
        let (Some(lp), Some(st_lp)) = (lp, st_lp) else { continue };
        let mm = w.rel_matrix(st_lp, lp)?;
        let len = ps_num(&ps, "Length") * w.unit_mm;
        let th = ps_num(&ps, "Thickness") * w.unit_mm;
        let bulge = match ps.get("Bulge") {
            None | Some(P::Null) | Some(P::Undef) => 0.0,
            Some(v) => v.number(),
        };
        let chord = chord_for(len, bulge);
        let a = [mm[12], mm[13]];
        let dir = [mm[0], mm[1]];
        let dl0 = m::hypot(dir[0], dir[1]);
        let dl = if dl0 != 0.0 && !dl0.is_nan() { dl0 } else { 1.0 };
        let b = [a[0] + dir[0] / dl * chord, a[1] + dir[1] / dl * chord];
        let jo = ps_text(&ps, "JoinOff");
        let type_key = ps_text(&ps, "TypeKey");
        let mut base = Wall {
            id,
            guid: line.a("GlobalId").val_str().unwrap_or_default(),
            storey: st,
            a,
            b,
            len,
            t: th,
            z: mm[14],
            base_offset: crate::draw::walls::ps_num0(&ps, "BaseOffset") * w.unit_mm,
            top_level: ps_text(&ps, "TopLevel"),
            top_offset: crate::draw::walls::ps_num0(&ps, "TopOffset") * w.unit_mm,
            fixed_height: crate::draw::walls::ps_num0(&ps, "Height") * w.unit_mm,
            type_key: type_key.clone(),
            type_name: name_or(line.a("ObjectType"), line.a("Name"), ""),
            ext_side: if ps.get("ExteriorSide").and_then(P::as_str).as_deref() == Some("right") { "right".into() } else { "left".into() },
            lp,
            name: line.a("Name").text_or_empty(),
            height: 0.0,
        };
        let justification = JUSTIFICATIONS
            .iter()
            .find(|j| ps.get("Justification").and_then(P::as_str).as_deref() == Some(**j))
            .copied()
            .unwrap_or("center");
        let mut reference_issue = records
            .iter()
            .find(|r| matches!(&r.key, P::Str(_)) && r.key.string() == type_key && r.issue.is_some())
            .and_then(|r| r.issue.clone());
        let assembly_layers = if reference_issue.is_some() { None } else { type_layers(&type_key, &assemblies) };
        if assembly_layers.is_none() && reference_issue.is_none() {
            reference_issue = Some("corrupt".into());
        }
        let (mut ts, mut te, mut fix, mut taper_issue) = (None, None, None, None);
        if ps.get("ThicknessStart").is_some_and(|v| !matches!(v, P::Null | P::Undef))
            || ps.get("ThicknessEnd").is_some_and(|v| !matches!(v, P::Null | P::Undef))
        {
            let c = if bulge != 0.0 && !bulge.is_nan() {
                CleanTaper::Error("wall.taper.err.arc")
            } else {
                let num = |k: &str| RawNum { nullish: false, n: ps.get(k).map_or(f64::NAN, P::number) * w.unit_mm };
                let fx = if ps.get("TaperFixed").and_then(P::as_str).as_deref() == Some("right") { "right" } else { "left" };
                clean_taper(Some((num("ThicknessStart"), num("ThicknessEnd"), Some(fx))), assembly_layers.as_deref())
            };
            match c {
                CleanTaper::Value { ts: s, te: e, fix: f } => {
                    ts = Some(s);
                    te = Some(e);
                    fix = Some(f);
                    base.t = mean_thickness(s, e);
                }
                CleanTaper::Error(k) => taper_issue = Some(k),
                CleanTaper::None => {}
            }
        }
        let lvl = levels.iter().find(|l| Some(l.id) == st);
        base.height = wall_height(&base, &levels, lvl);
        let (mut show_on, mut show_as) = (None, None);
        if ps.get("ShowOn").is_some_and(P::truthy) || ps.get("ShowAs").is_some_and(P::truthy) {
            show_on = Some(clean_show_on(ps.get("ShowOn").and_then(p_json).as_ref()));
            show_as = Some(clean_show_as(ps.get("ShowAs").and_then(p_json).as_ref()));
        }
        let tag = line.a("Tag").text_or_empty();
        let mark = if tag.is_empty() { None } else { Some(tag) };
        let half = match w.read_pset(id, HALF_PSET)? {
            Some(hw) => Some(Half {
                run: ps_text(&hw, "Run"),
                bounds: truthy_flag(hw.get("RoomBounding")),
                cap: truthy_flag(hw.get("Cap")),
                cap_thickness: {
                    let v = hw.get("CapThickness").map_or(f64::NAN, P::number);
                    (if v != 0.0 && !v.is_nan() { v } else { 0.0 }) * w.unit_mm
                },
                cap_overhang: {
                    let v = hw.get("CapOverhang").map_or(f64::NAN, P::number);
                    (if v != 0.0 && !v.is_nan() { v } else { 0.0 }) * w.unit_mm
                },
            }),
            None => None,
        };
        let shape = if ["Profile", "AttachTop", "AttachBase", "Slant"].iter().any(|k| ps.get(*k).is_some_and(P::truthy)) {
            Some([ps_text(&ps, "Profile"), ps_text(&ps, "AttachTop"), ps_text(&ps, "AttachBase"), ps_text(&ps, "Slant")])
        } else {
            None
        };
        let opt = match w.read_pset(id, MEMBER_PSET)? {
            Some(om) if om.get("Set").is_some_and(P::truthy) => Some((ps_text(&om, "Set"), ps_text(&om, "Option"))),
            _ => None,
        };
        let stack_mark = match w.read_pset(id, STACK_PSET)? {
            Some(sm) if sm.get("Stack").is_some_and(P::truthy) => {
                let n0 = |k: &str| {
                    let v = sm.get(k).map_or(f64::NAN, P::number);
                    if v != 0.0 && !v.is_nan() { v } else { 0.0 }
                };
                Some(StackMark { id: ps_text(&sm, "Stack"), ty: ps_text(&sm, "Type"), k: n0("Step"), n: n0("Steps") })
            }
            _ => None,
        };
        let host_tie = read_host_tie(w, id)?;
        let keynote = match w.read_pset(id, "CadCraft_Keynote")? {
            Some(kn) if kn.get("Key").is_some_and(P::truthy) => Some(ps_text(&kn, "Key")),
            _ => None,
        };
        out.push(ModelWall {
            base,
            bulge,
            justification,
            join_off: Off { a: jo.contains('a'), b: jo.contains('b'), ..Off::default() },
            show_on,
            show_as,
            mark,
            reference_issue,
            assembly: assembly_layers.as_ref().map(|l| assembly_json(&type_key, &assemblies, l)),
            assembly_layers,
            ts,
            te,
            fix,
            taper_issue,
            half,
            shape,
            opt,
            stack_mark,
            stack: false,
            host_tie,
            keynote,
            joins: None,
        });
    }
    if out.iter().any(|x| x.stack_mark.is_some()) {
        let whole = whole_stacks(&out);
        for x in &mut out {
            if whole.contains(&x.base.guid) {
                x.stack = true;
                x.join_off.step = x.stack_mark.as_ref().map(|s| s.k);
            }
        }
    }
    let recs = read_join_records(w)?;
    if !recs.is_empty() {
        let joins: Vec<&Join> = recs.iter().map(|r| &r.join).collect();
        let mut idx = joins_index(&joins);
        let by_key: HashMap<&str, &Stored> = recs.iter().map(|r| (r.join.key.as_str(), r)).collect();
        for x in &mut out {
            let mut list = idx.remove(&x.base.guid).unwrap_or_default();
            for j in &mut list {
                let Some(r) = by_key.get(j.key.as_str()) else { continue };
                if r.style == "mitre" {
                    continue;
                }
                j.style = Some(r.style);
                let through = r.through.as_deref() == Some(x.base.guid.as_str());
                j.through = Some(through);
                if j.kind == "L" {
                    let es = EndStyle { style: r.style.to_string(), through, other: j.other.clone() };
                    if j.pos == "start" {
                        x.join_off.st_a = Some(es);
                    } else {
                        x.join_off.st_b = Some(es);
                    }
                }
            }
            x.joins = Some(list);
        }
    }
    Ok(out)
}

/// `syncJoins(w, walls)`: make the file's joins the ones its walls ask for (one storey's walls, as `read_model_walls` gave them) →
/// (added, removed)
pub fn sync_joins(w: &mut W<'_>, walls: &[ModelWall]) -> R<(usize, usize)> {
    if walls.is_empty() {
        return Ok((0, 0));
    }
    let here: HashSet<&str> = walls.iter().map(|x| x.base.guid.as_str()).collect();
    let id_of: HashMap<&str, Id> = walls.iter().map(|x| (x.base.guid.as_str(), x.base.id)).collect();
    let stored: Vec<Stored> = read_join_records(w)?
        .into_iter()
        .filter(|r| here.contains(r.join.a.guid.as_str()) && here.contains(r.join.b.guid.as_str()))
        .collect();
    let derive = |list: &[&ModelWall]| -> Vec<Join> {
        let specs: Vec<WallSpec> = list
            .iter()
            .map(|x| WallSpec {
                key: x.base.guid.clone(),
                a: x.base.a,
                b: x.base.b,
                t: x.base.t,
                bulge: x.bulge,
                off: None,
                ts: x.ts,
                te: x.te,
                fix: x.fix.map(str::to_string),
            })
            .collect();
        let twins = stack_twins(&specs, 1.0);
        let kept: Vec<JoinWall> = list.iter().filter(|x| !twins.iter().any(|t| t.0 == x.base.guid)).map(|x| x.join_wall()).collect();
        derive_joins(&kept, JOIN_TOL)
    };
    let all: Vec<&ModelWall> = walls.iter().collect();
    let wanted: Vec<Join> = match join_groups(w, walls)? {
        Some(groups) => dedupe(groups.iter().flat_map(|g| {
            let mine: HashSet<&str> = g.members.iter().map(|x| x.base.guid.as_str()).collect();
            derive(&g.around)
                .into_iter()
                .filter(|r| mine.contains(r.a.guid.as_str()) || mine.contains(r.b.guid.as_str()))
                .collect::<Vec<_>>()
        })),
        None => match step_groups(&all, |x| x.join_off.step) {
            Some(groups) => dedupe(groups.iter().flat_map(|(members, around)| {
                let mine: HashSet<&str> = members.iter().map(|x| x.base.guid.as_str()).collect();
                derive(around)
                    .into_iter()
                    .filter(|r| mine.contains(r.a.guid.as_str()) || mine.contains(r.b.guid.as_str()))
                    .collect::<Vec<_>>()
            })),
            None => derive(&all),
        },
    };
    let (add, remove) = reconcile(&wanted, &stored);
    for &i in &remove {
        if let Some(r) = stored.get(i) {
            w.touch(r.rel_id)?;
            w.api.delete(r.rel_id);
        }
    }
    for &i in &add {
        let Some(r) = wanted.get(i) else { continue };
        let conn = |pos: &str| match pos {
            "start" => "ATSTART",
            "end" => "ATEND",
            _ => "ATPATH",
        };
        let (Some(&ia), Some(&ib)) = (id_of.get(r.a.guid.as_str()), id_of.get(r.b.guid.as_str())) else { continue };
        let g = w.guid();
        let oh = w.owner_history();
        let name = w.l(&format!("{JOIN_NAME} {}", r.kind));
        w.make(
            "IFCRELCONNECTSPATHELEMENTS",
            vec![
                g,
                oh,
                name,
                JV::Null,
                JV::Null,
                W::h(ia),
                W::h(ib),
                JV::L(Vec::new()),
                JV::L(Vec::new()),
                JV::e(conn(r.b.pos)),
                JV::e(conn(r.a.pos)),
            ],
        )?;
    }
    Ok((add.len(), remove.len()))
}
/// A `Map` keyed by `key`: the first place, the last value
fn dedupe(it: impl Iterator<Item = Join>) -> Vec<Join> {
    let mut out: Vec<Join> = Vec::new();
    for r in it {
        match out.iter_mut().find(|x| x.key == r.key) {
            Some(x) => *x = r,
            None => out.push(r),
        }
    }
    out
}
