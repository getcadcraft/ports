//! feature-templates.js (0.17.0, s-3311): a corridor template applied along ONE line — a feature line, an alignment, an offset
//! alignment or a curve return. The record's cleaner ([`clean_feature_template_17`]: `noEnd`, `every`, `keys`, `ctl` = point controls
//! by station, [`clean_ranges`]), the `just` distance the rig keeps beside a point control, and what `installFeatureTemplates` adds to
//! the Project: [`Project::ref_points`], [`Project::ft_applied`], [`Project::feature_template_rig`] (the line as an alignment and
//! design profile and the assembly that puts the template on its sides, with `ranges`), [`Project::feature_template_items_on`],
//! [`Project::feature_template_deps`] and [`Project::feature_template_lines`]. The 0.16 module this replaces is gone.

use crate::alignment::{Alignment, Pi, build_alignment};
use crate::corridor::{Assembly, default_assembly};
use crate::featureline::{flatten_feature, read_feature};
use crate::geo::P3;
use crate::i18n::t;
use crate::js::{self, J, arr, fin, hypot, number};
use crate::profile::{Profile, Pvi, build_profile};
use crate::project::{Project, js_stringify};
use crate::tin::Surface;
use serde_json::{Map, Value, json};
use std::sync::Arc;

pub const MAX_FT: usize = 400;
/// The stub template (a 0.001:1 daylight) used on the side a single-side template leaves alone.
pub const STUB_ID: &str = "_stub";

pub const MAX_KEYS: usize = 200;
pub const MAX_RANGES: usize = 40;
const SIDES: [&str; 3] = ["both", "L", "R"];

/// `num(v, lo, hi)` for a value that must already be a number.
fn num(v: Option<&Value>, lo: f64, hi: f64) -> Option<f64> {
    let x = v.and_then(Value::as_f64).filter(|x| x.is_finite())?;
    (x >= lo && x <= hi).then_some(x)
}
/// `/^(p1|p2|…)\d{1,16}$/.test(String(v))` for the prefixes given (longest first where one is a prefix of another).
fn ref_id(v: Option<&Value>, prefixes: &[&str]) -> bool {
    let s = match v {
        None => "undefined".to_string(),
        Some(x) => js::to_js_string(x),
    };
    prefixes.iter().any(|p| s.strip_prefix(p).is_some_and(|d| (1..=16).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit())))
}
/// `just(units)`: how far just outside a point control a station is put (past the tolerance that merges two stations).
pub fn just(units: &str) -> f64 {
    if units == "m" { 0.02 } else { 0.05 }
}

/// `cleanRanges(list)`: the point controls of a feature template, cleaned (at most [`MAX_RANGES`]).
pub fn clean_ranges(list: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let src_list: Vec<&Value> = match list {
        Some(Value::Array(a)) => a.iter().take(MAX_RANGES * 2).collect(),
        _ => Vec::new(),
    };
    for r in src_list {
        if !r.is_object() {
            continue;
        }
        let code_s = r.get("code").map_or_else(|| "undefined".to_string(), js::to_js_string);
        let cb = code_s.as_bytes();
        let code_ok = !cb.is_empty()
            && cb.len() <= 16
            && cb[0].is_ascii_uppercase()
            && cb[1..].iter().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_');
        let (Some(from), Some(to)) = (num(r.get("from"), -1e9, 1e9), num(r.get("to"), -1e9, 1e9)) else { continue };
        if !code_ok || r["to"].as_f64().unwrap_or(f64::NAN) < r["from"].as_f64().unwrap_or(f64::NAN) {
            continue;
        }
        let src = ref_id(r.get("src"), &["oa", "rt", "a", "f"]).then(|| js::string_of(r.get("src")));
        let off = num(r.get("off"), 0.0, 1e5);
        let off2 = num(r.get("off2"), 0.0, 1e5);
        if src.is_none() && off.is_none() {
            continue;
        }
        let mut m = Map::new();
        m.insert("code".into(), r["code"].clone());
        m.insert("from".into(), json!(from));
        m.insert("to".into(), json!(to));
        match src {
            Some(s) => {
                m.insert("src".into(), json!(s));
                if r.get("z") == Some(&Value::Bool(true)) {
                    m.insert("z".into(), json!(true));
                }
            }
            None => {
                m.insert("off".into(), json!(off));
                if let Some(o2) = off2 {
                    m.insert("off2".into(), json!(o2));
                }
            }
        }
        out.push(Value::Object(m));
        if out.len() >= MAX_RANGES {
            break;
        }
    }
    out
}

/// `cleanFeatureTemplate(o, draft)` of 0.17: a record or `None` (untrusted: the project file). A `draft` may have no template yet.
pub fn clean_feature_template_17(o: Option<&Value>, draft: bool) -> Option<Value> {
    let o = o.filter(|v| v.is_object())?;
    let no_tpl = draft && matches!(o.get("tpl"), None | Some(Value::Null)) || draft && o.get("tpl") == Some(&json!(""));
    let tpl_ok = match o.get("tpl") {
        Some(Value::String(s)) => !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        _ => false,
    };
    if !ref_id(o.get("line"), &["oa", "rt", "a", "f"]) || (!no_tpl && !tpl_ok) {
        return None;
    }
    let mut out = Map::new();
    out.insert("id".into(), if ref_id(o.get("id"), &["ft"]) { json!(js::string_of(o.get("id"))) } else { Value::Null });
    let raw = match o.get("name") {
        None | Some(Value::Null) => String::new(),
        Some(v) => js::to_js_string(v),
    };
    let c: String = raw.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let name = js::slice16(js::trim(&c), 120);
    out.insert("name".into(), json!(if name.is_empty() { t("ft.name.default", &[]) } else { name }));
    out.insert("line".into(), json!(js::string_of(o.get("line"))));
    if !no_tpl {
        out.insert("tpl".into(), o["tpl"].clone());
    }
    let side = o.get("side").and_then(Value::as_str).filter(|s| SIDES.contains(s)).unwrap_or("both");
    out.insert("side".into(), json!(side));
    out.insert("on".into(), json!(o.get("on") != Some(&Value::Bool(false))));
    for (ks, lo, hi) in [(["from", "to"], -1e9, 1e9), (["cut", "fill"], 0.01, 100.0)] {
        for k in ks {
            let x = number(o.get(k));
            if x.is_finite() && x >= lo && x <= hi && !matches!(o.get(k), Some(Value::Null)) && o.get(k) != Some(&json!("")) {
                out.insert(k.into(), json!(x));
            }
        }
    }
    if o.get("noEnd") == Some(&Value::Bool(true)) {
        out.insert("noEnd".into(), json!(true));
    }
    if let Some(v) = num(o.get("every"), 0.01, 1e5) {
        out.insert("every".into(), json!(v));
    }
    let mut keys: Vec<f64> = Vec::new();
    if let Some(Value::Array(a)) = o.get("keys") {
        for v in a.iter().take(MAX_KEYS) {
            if let Some(x) = num(Some(v), -1e9, 1e9) {
                if !keys.contains(&x) {
                    keys.push(x);
                }
            }
        }
    }
    js::sort_by(&mut keys, |a, b| a - b);
    if !keys.is_empty() {
        out.insert("keys".into(), json!(keys));
    }
    let ctl = clean_ranges(o.get("ctl"));
    if !ctl.is_empty() {
        out.insert("ctl".into(), Value::Array(ctl));
    }
    Some(Value::Object(out))
}

/// The stub template (a 0.001:1 daylight) used on the side a single-side template leaves alone.
pub fn stub_template() -> Value {
    crate::templates::clean_template(
        Some(&json!({
            "id": STUB_ID, "name": "stub", "kind": "end",
            "params": [{ "key": "c", "value": 0.001, "kind": "ratio" }],
            "points": [{ "code": "DL", "from": "0", "kind": "daylight", "cut": "c", "fill": "c", "top": true }],
            "components": []
        })),
        "ft",
    )
    .unwrap_or(Value::Null)
}

/// The feature template's alignment, profile and assembly (feature-templates.js `featureTemplateRig`).
#[derive(Clone)]
pub struct Rig {
    pub ok: bool,
    pub problems: Vec<String>,
    pub al: Option<Arc<Alignment>>,
    pub prof: Option<Arc<Profile>>,
    pub asm: Option<Assembly>,
    pub length: f64,
    pub line: Value,
}
impl Rig {
    pub fn j(&self) -> Value {
        json!({
            "ok": self.ok, "problems": self.problems, "length": js::jnum(self.length),
            "line": self.line,
            "al": self.al.as_ref().map(|a| a.j()).unwrap_or(Value::Null),
        })
    }
    fn bad(msg: String) -> Rig {
        Rig { ok: false, problems: vec![msg], al: None, prof: None, asm: None, length: 0.0, line: Value::Null }
    }
}

/// `/^(a|oa|rt)\d/.test(id)`.
fn is_ref_line(id: &str) -> bool {
    ["a", "oa", "rt"].iter().any(|p| id.strip_prefix(p).and_then(|r| r.chars().next()).is_some_and(|c| c.is_ascii_digit()))
}

impl Project {
    /// `p.refPoints(id)`: the 3D points of a line a point control follows: a feature line, an alignment, an offset alignment or a
    /// curve return (empty = gone).
    pub fn ref_points(&mut self, id: &str) -> Vec<P3> {
        let feature_like = id.strip_prefix('f').and_then(|r| r.chars().next()).is_some_and(|c| c.is_ascii_digit());
        if feature_like {
            let Some(fv) = arr(self.state.get("features")).iter().find(|x| x.get("id").and_then(Value::as_str) == Some(id)) else {
                return Vec::new();
            };
            let mut f = read_feature(fv);
            if f.closed {
                f.closed = false;
                if let Some(p0) = f.pts.first().copied() {
                    f.pts.push(p0);
                    f.bulges.push(0.0);
                }
            }
            return flatten_feature(&f).iter().map(|q| P3 { x: q.x, y: q.y, z: q.z }).collect();
        }
        self.line_as_feature(id).map(|f| crate::geo::read_p3s(f.get("pts"))).unwrap_or_default()
    }
    /// `p.ftApplied()`: the feature templates the model works from (drafts left out, pending changes not yet in).
    pub fn ft_applied(&self) -> Vec<Value> {
        crate::apply_draft::applied(arr(self.state.get("featureTemplates")))
    }
    /// `p.featureTemplateRig(ft)`: the line as an alignment and design profile, and the assembly that puts the template on its sides.
    pub fn feature_template_rig(&mut self, ft: &Value) -> Rig {
        let line_id = js::string_of(ft.get("line"));
        let reference = if is_ref_line(&line_id) { self.line_ref(&line_id, false) } else { None };
        let is_ref = reference.is_some();
        let f = if is_ref {
            Some(json!({ "pts": [], "closed": false }))
        } else {
            arr(self.state.get("features")).iter().find(|x| x.get("id").and_then(Value::as_str) == Some(line_id.as_str())).cloned()
        };
        let tpl_id = js::string_of(ft.get("tpl"));
        let tpl = arr(self.state.get("templates")).iter().find(|x| x.get("id").and_then(Value::as_str) == Some(tpl_id.as_str())).cloned();
        let srcs: Vec<String> =
            arr(ft.get("ctl")).iter().filter(|r| js::truthy(r.get("src"))).map(|r| js::string_of(r.get("src"))).collect();
        let deps = js_stringify(&json!([
            ft,
            if is_ref || !srcs.is_empty() { Value::String(self.ix_deps()) } else { json!(0) },
            if is_ref { json!(0) } else { f.as_ref().map_or(Value::Null, |f| json!([f.get("pts"), f.get("closed"), f.get("stroke")])) },
            if srcs.is_empty() {
                json!(0)
            } else {
                Value::Array(
                    arr(self.state.get("features"))
                        .iter()
                        .filter(|x| x.get("id").and_then(Value::as_str).is_some_and(|i| srcs.iter().any(|s| s == i)))
                        .map(|x| json!([x.get("pts"), x.get("closed")]))
                        .collect(),
                )
            },
            tpl,
            self.state.get("units")
        ]));
        let rig = self.memo(&format!("ftrig:{}", js::string_of(ft.get("id"))), deps, |p| {
            p.build_rig(ft, reference.as_ref(), f.as_ref(), tpl.as_ref())
        });
        (*rig).clone()
    }
    fn build_rig(
        &mut self,
        ft: &Value,
        reference: Option<&crate::intersection_project::LineRef>,
        f: Option<&Value>,
        tpl: Option<&Value>,
    ) -> Rig {
        let units = self.state.get("units").and_then(Value::as_str).unwrap_or("").to_string();
        let is_ref = reference.is_some();
        let bad = |k: &str| Rig::bad(t(k, &[]));
        let Some(fv) = f else { return bad("ft.err.line") };
        let feat = read_feature(fv);
        if (!is_ref && feat.pts.len() < 2) || (is_ref && !reference.is_some_and(|r| r.ok)) {
            return bad("ft.err.line");
        }
        let kind = tpl.and_then(|t| t.get("kind")).and_then(Value::as_str);
        let Some(tpl) = tpl.filter(|_| matches!(kind, Some("pavement" | "site" | "end"))) else { return bad("ft.err.tpl") };
        if is_ref && !reference.and_then(|r| r.profile.as_ref()).is_some_and(|p| p.ok()) {
            return bad("ft.err.z");
        }
        let p = if is_ref { Vec::new() } else { flatten_feature(&feat) };
        let mut sta: Vec<f64> = vec![if is_ref { reference.map_or(0.0, |r| r.start) } else { 0.0 }];
        for i in 1..p.len() {
            let prev = sta.last().copied().unwrap_or(0.0);
            sta.push(prev + hypot(p[i].x - p[i - 1].x, p[i].y - p[i - 1].y));
        }
        let pis: Vec<Pi> = p
            .iter()
            .enumerate()
            .filter(|(i, _)| *i == 0 || sta[*i] - sta[*i - 1] > 1e-9)
            .map(|(_, q)| Pi { x: q.x, y: q.y, r: 0.0, ..Default::default() })
            .collect();
        let mut pvis: Vec<Pvi> = Vec::new();
        for (i, q) in p.iter().enumerate() {
            if q.z.is_finite() && pvis.last().is_none_or(|last| sta[i] - last.sta > 1e-6) {
                pvis.push(Pvi { sta: sta[i], z: q.z, l: None, k: None, r: 0.0 });
            }
        }
        if !is_ref && pvis.len() < 2 {
            return bad("ft.err.z");
        }
        let (al, prof): (Arc<Alignment>, Arc<Profile>) = match reference {
            Some(r) if is_ref => match (r.al.clone(), r.profile.clone()) {
                (Some(a), Some(p)) => (a, p),
                _ => return bad("ft.err.line"),
            },
            _ => (Arc::new(build_alignment(&pis, 0.0)), Arc::new(build_profile(&pvis))),
        };
        if !al.ok() {
            return bad("corr.err.al");
        }
        if !prof.ok() {
            return bad("corr.err.prof");
        }
        let m = units == "m";
        let def = default_assembly(&units);
        // sections come at the line's own stroking interval and at every vertex of the line; never more than ~4000 along a line
        let own = match fin(ft.get("every")).filter(|v| *v != 0.0) {
            Some(e) => e,
            None if is_ref => reference.map_or(0.0, |r| r.stroke),
            None => feat.stroke.filter(|s| *s > 0.0).unwrap_or(0.0),
        };
        let length = if is_ref { al.length } else { sta.last().copied().unwrap_or(0.0) };
        let station_step =
            js::max(if own != 0.0 && !own.is_nan() { own } else { crate::featureline::stroke_default(&units) }, length / 4000.0);
        // key stations, and both ends of each point control (with one just outside, so the change there is as built), are sections of their own
        let nudge = just(&units);
        let ranges: Vec<Value> = arr(ft.get("ctl"))
            .iter()
            .map(|r| {
                if js::truthy(r.get("src")) {
                    let line = self.ref_points(&js::string_of(r.get("src")));
                    let mut o = r.as_object().cloned().unwrap_or_default();
                    o.insert(
                        "line".into(),
                        Value::Array(line.iter().map(|q| json!({ "x": js::jnum(q.x), "y": js::jnum(q.y), "z": js::jnum(q.z) })).collect()),
                    );
                    Value::Object(o)
                } else {
                    r.clone()
                }
            })
            .collect();
        let mut extra: Vec<f64> = if is_ref {
            al.elements.iter().skip(1).map(|e| e.sta()).collect()
        } else {
            p.iter().enumerate().filter(|(i, q)| *i > 0 && *i + 1 < p.len() && q.v >= 0).map(|(i, _)| sta[i]).collect()
        };
        extra.extend(arr(ft.get("keys")).iter().map(|k| js::number(Some(k))));
        for r in &ranges {
            let (a, b) = (js::number(r.get("from")), js::number(r.get("to")));
            extra.extend([a - nudge, a, b, b + nudge]);
        }
        let no_end = ft.get("noEnd").is_some_and(|v| js::truthy(Some(v)));
        let side = |on: bool| -> Value {
            let mut o = if !on {
                json!({ "uses": [], "end": { "tpl": STUB_ID } })
            } else if kind == Some("end") {
                json!({ "uses": [], "end": { "tpl": tpl_id_of(tpl) } })
            } else {
                json!({ "uses": [{ "tpl": tpl_id_of(tpl) }], "end": null })
            };
            if on && no_end {
                o["noEnd"] = json!(true);
            }
            o
        };
        let side_ft = ft.get("side").and_then(Value::as_str).unwrap_or("both");
        let mut templates = std::collections::HashMap::new();
        templates.insert(tpl_id_of(tpl), tpl.clone());
        templates.insert(STUB_ID.to_string(), stub_template());
        let (def_cut, def_fill) = (def.cut, def.fill);
        let mut asm = def;
        asm.cut = fin(ft.get("cut")).filter(|c| *c != 0.0).unwrap_or(def_cut);
        asm.fill = fin(ft.get("fill")).filter(|c| *c != 0.0).unwrap_or(def_fill);
        asm.step = if m { 3.0 } else { 10.0 };
        asm.station_step = Some(station_step);
        asm.extra_stations = extra;
        asm.ranges = ranges;
        asm.regions = vec![json!({ "from": 0.0, "L": side(side_ft != "R"), "R": side(side_ft != "L") })];
        asm.templates = templates;
        asm.from = fin(ft.get("from"));
        asm.to = fin(ft.get("to"));
        Rig { ok: true, problems: Vec::new(), al: Some(al), prof: Some(prof), asm: Some(asm), length, line: fv.clone() }
    }
    /// `p.featureTemplateDeps()`: for the project's memo keys.
    pub fn feature_template_deps(&self) -> String {
        let list = self.ft_applied();
        if list.is_empty() {
            return String::new();
        }
        let ids: Vec<String> = list
            .iter()
            .flat_map(|x| {
                std::iter::once(js::string_of(x.get("line")))
                    .chain(arr(x.get("ctl")).iter().map(|r| js::string_of(r.get("src"))))
                    .collect::<Vec<_>>()
            })
            .collect();
        let tp: Vec<String> = list.iter().map(|x| js::string_of(x.get("tpl"))).collect();
        let feats: Vec<Value> = arr(self.state.get("features"))
            .iter()
            .filter(|f| f.get("id").and_then(Value::as_str).is_some_and(|id| ids.iter().any(|x| x == id)))
            .map(|f| json!([f.get("id"), f.get("pts"), f.get("closed"), f.get("stroke")]))
            .collect();
        let tpls: Vec<Value> = arr(self.state.get("templates"))
            .iter()
            .filter(|x| x.get("id").and_then(Value::as_str).is_some_and(|id| tp.iter().any(|x| x == id)))
            .cloned()
            .collect();
        let ref_like = |s: &str| {
            s.strip_prefix("a").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())) || s.starts_with("oa") || s.starts_with("rt")
        };
        let uses_ix = list.iter().any(|x| {
            ref_like(&js::string_of(x.get("line")))
                || arr(x.get("ctl")).iter().any(|r| {
                    r.get("src").and_then(Value::as_str).is_some_and(|s| s.starts_with('a') || s.starts_with("oa") || s.starts_with("rt"))
                })
        });
        js_stringify(&json!(["ft", list, feats, tpls, self.state.get("units")])) + &if uses_ix { self.ix_deps() } else { String::new() }
    }
    /// `p.featureTemplateLines(ft)`: the design lines a template makes, worked against the existing ground: the codes' lines along the
    /// line (for a feature group).
    pub fn feature_template_lines(&mut self, ft: &Value) -> Vec<Value> {
        let deps = format!("{}|{}", self.surface_deps(), self.feature_template_deps());
        let r = self.feature_template_rig(ft);
        let eg = self.eg();
        let name = js::string_or_empty(ft.get("name"));
        let lines = self.memo(&format!("ftlines:{}", js::string_of(ft.get("id"))), deps, |_| lines_of(&r, eg.surface.as_ref(), &name));
        (*lines).clone()
    }
}
fn tpl_id_of(tpl: &Value) -> String {
    js::string_of(tpl.get("id"))
}
fn lines_of(r: &Rig, surface: Option<&Surface>, name: &str) -> Vec<Value> {
    let (Some(al), Some(prof), Some(asm)) = (r.al.as_ref(), r.prof.as_ref(), r.asm.as_ref()) else { return Vec::new() };
    let Some(eg) = surface else { return Vec::new() };
    if !r.ok {
        return Vec::new();
    }
    let out = crate::corridor::corridor_patch(eg, Some(al), Some(prof), asm);
    out.patch
        .breaklines
        .iter()
        .filter(|b| b.pts.len() >= 2)
        .map(|b| {
            let nm = if b.name.is_empty() { name.to_string() } else { b.name.clone() };
            json!({ "name": nm, "pts": b.pts.iter().map(|p| json!({ "x": p.x, "y": p.y, "z": p.z })).collect::<Vec<_>>() })
        })
        .collect()
}
