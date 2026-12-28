//! dyn-eval.js (CadCraft 0.17.0): a dynamic block's parameters and actions run on a reference's values, the part that does not read
//! DWG bits. The model (`readDynModel`: `{ nodes, params: Map(node → P), acts: [A] }`) is held as JSON objects exactly as the
//! JavaScript builds them (see the header of dyn-eval.js for the fields of every parameter and action kind); the DWG reader that
//! fills it is in cc-io-cad (`dyn_eval_read.rs`).
//!
//! - [`model_spec`] → [`Spec`]: the actions in the shared engine's terms (vars, acts, flips).
//! - [`values_of`] / [`ref_values_for`] / [`array_counts`] / [`lookup_values`]: the engine's values for a reference and back.
//! - [`fit_distance`], [`value_groups`] / [`new_value_groups`]: value sets and the XRECORD groups of a reference's values.
//!
//! `evalDyn` hands the spec's actions to paramblock.js `applyActs`; see [`eval_dyn`].

use std::collections::HashMap;

use cc_cad::entity::{Obj, num as jnum};
use cc_cad::js;
use serde_json::Value;

use crate::dimrebuild::to_precision;
use crate::jsmath::JsMath;

fn fin(v: Option<&Value>) -> bool {
    js::finite(v).is_some()
}
fn f(v: Option<&Value>) -> f64 {
    js::to_number_opt(v)
}
fn nf(o: &Obj, k: &str) -> f64 {
    f(o.get(k))
}
fn s_of(o: &Obj, k: &str) -> String {
    o.get(k).map(js::to_js_string).unwrap_or_default()
}

/// `cl(v)`: a value below 1e-12 in size is 0.
pub fn cl(v: f64) -> f64 {
    if v.abs() < 1e-12 { 0.0 } else { v }
}
/// `num(v)`: the number as an expression term: 15 significant digits, a negative one in brackets.
pub fn num_term(v: f64) -> String {
    let t = js::num_to_string(to_precision(cl(v), 15));
    if t.starts_with('-') { format!("({t})") } else { t }
}
/// `deg360(rad)`: the angle in degrees, 0 to 360.
pub fn deg360(rad: f64) -> f64 {
    let d = rad * 180.0 / std::f64::consts::PI;
    ((d % 360.0) + 360.0) % 360.0
}

/// Which action kinds the model reads (the rest stay as saved).
pub const READ_KINDS: [&str; 7] = ["stretch", "move", "scale", "flip", "rotate", "array", "polarstretch"];

/// A model: parameters in the order they were read (`Map(node → P)`), actions in file order.
#[derive(Clone, Debug, Default)]
pub struct DynModel {
    pub params: Vec<Obj>,
    pub acts: Vec<Obj>,
}

impl DynModel {
    /// The model from the JS shape `{ params: [[node, P]…] or [P…], acts }`.
    pub fn from_value(v: &Value) -> DynModel {
        let list = |k: &str| -> Vec<Obj> {
            v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_object().cloned()).collect()).unwrap_or_default()
        };
        DynModel { params: list("params"), acts: list("acts") }
    }
    /// `model.params.get(node)`.
    pub fn param(&self, node: f64) -> Option<&Obj> {
        self.params.iter().rev().find(|p| nf(p, "node") == node)
    }
}

/// What `modelSpec` returns.
#[derive(Clone, Debug, Default)]
pub struct Spec {
    pub vars: Vec<Obj>,
    pub acts: Vec<Obj>,
    pub flips: Vec<Obj>,
    pub order: Vec<f64>,
}

impl Spec {
    pub fn to_value(&self) -> Value {
        let l = |v: &[Obj]| Value::Array(v.iter().map(|o| Value::Object(o.clone())).collect());
        let mut m = Obj::new();
        m.insert("vars".into(), l(&self.vars));
        m.insert("acts".into(), l(&self.acts));
        m.insert("flips".into(), l(&self.flips));
        m.insert("order".into(), Value::Array(self.order.iter().map(|x| jnum(*x)).collect()));
        Value::Object(m)
    }
}

fn pt_of(o: Option<&Value>) -> (f64, f64) {
    let p = o.and_then(Value::as_object);
    (p.map_or(f64::NAN, |p| nf(p, "x")), p.map_or(f64::NAN, |p| nf(p, "y")))
}
fn arr_nums(o: &Obj, k: &str) -> Vec<f64> {
    o.get(k).and_then(Value::as_array).map(|a| a.iter().map(|x| f(Some(x))).collect()).unwrap_or_default()
}
fn put(m: &mut Obj, k: &str, v: Value) {
    m.insert(k.to_string(), v);
}
fn var(name: String, def: f64, param: f64, role: &str, label: Value) -> Obj {
    let mut m = Obj::new();
    put(&mut m, "name", Value::from(name));
    put(&mut m, "def", jnum(def));
    put(&mut m, "param", jnum(param));
    put(&mut m, "role", Value::from(role));
    put(&mut m, "label", label);
    m
}
fn val_set_keys(m: &mut Obj, min: f64, max: f64, inc: f64, list: &[f64]) {
    if max > min {
        put(m, "min", jnum(min));
        put(m, "max", jnum(max));
    }
    if inc > 0.0 {
        put(m, "step", jnum(inc));
    }
    if !list.is_empty() {
        put(m, "list", Value::Array(list.iter().map(|x| jnum(*x)).collect()));
    }
}
fn sin_cos(x: f64) -> (f64, f64) {
    if !(x.abs() <= 1e5) {
        return (f64::NAN, f64::NAN);
    }
    (x.jsin(), x.jcos())
}
fn tobj(pairs: Vec<(&str, Value)>) -> Obj {
    let mut m = Obj::new();
    for (k, v) in pairs {
        put(&mut m, k, v);
    }
    m
}
fn sv(s: String) -> Value {
    Value::from(s)
}

/// The model in the shared engine's terms. `handle_index`: entity handle → file index of the definition's objects.
pub fn model_spec(model: &DynModel, handle_index: &HashMap<String, i64>) -> Spec {
    let mut vars: Vec<Obj> = Vec::new();
    let mut acts: Vec<Obj> = Vec::new();
    let mut flips: Vec<Obj> = Vec::new();
    let keys_of = |sel: &[String]| -> Vec<Value> {
        let mut out: Vec<i64> = Vec::new();
        for h in sel {
            if let Some(i) = handle_index.get(h)
                && !out.contains(i)
            {
                out.push(*i);
            }
        }
        out.into_iter().map(Value::from).collect()
    };
    for p in &model.params {
        let node = nf(p, "node");
        let label = p.get("name").cloned().unwrap_or(Value::Null);
        let kind = s_of(p, "kind");
        let n = js::num_to_string(node);
        match kind.as_str() {
            "linear" => {
                let mut d = var(format!("D{n}"), nf(p, "L0"), node, "D", label.clone());
                val_set_keys(&mut d, nf(p, "min"), nf(p, "max"), nf(p, "inc"), &arr_nums(p, "list"));
                vars.push(d);
                vars.push(var(format!("S{n}"), 0.0, node, "S", label));
            }
            "point" => {
                let pos = p.get("pos").and_then(Value::as_object).cloned().unwrap_or_default();
                vars.push(var(format!("X{n}"), nf(&pos, "x"), node, "X", label.clone()));
                vars.push(var(format!("Y{n}"), nf(&pos, "y"), node, "Y", label));
            }
            "flip" => vars.push(var(format!("F{n}"), 0.0, node, "F", label)),
            "rotation" => vars.push(var(format!("A{n}"), nf(p, "A0"), node, "A", label)),
            "xy" => {
                let (p1, p2) = (pt_of(p.get("p1")), pt_of(p.get("p2")));
                let pick = |k: &str| match p.get(k) {
                    Some(v) if js::truthy(Some(v)) => v.clone(),
                    _ => label.clone(),
                };
                vars.push(var(format!("XD{n}"), (p2.0 - p1.0).abs(), node, "XD", pick("xLabel")));
                vars.push(var(format!("YD{n}"), (p2.1 - p1.1).abs(), node, "YD", pick("yLabel")));
                vars.push(var(format!("XS{n}"), 0.0, node, "XS", label.clone()));
                vars.push(var(format!("YS{n}"), 0.0, node, "YS", label));
            }
            "polar" => {
                let dset = p.get("dset").and_then(Value::as_object).cloned().unwrap_or_default();
                let pick = |k: &str| match p.get(k) {
                    Some(v) if js::truthy(Some(v)) => v.clone(),
                    _ => label.clone(),
                };
                let mut d = var(format!("PD{n}"), nf(p, "D0"), node, "PD", pick("dLabel"));
                val_set_keys(&mut d, nf(&dset, "min"), nf(&dset, "max"), nf(&dset, "inc"), &arr_nums(&dset, "list"));
                vars.push(d);
                vars.push(var(format!("PA{n}"), nf(p, "A0"), node, "PA", pick("aLabel")));
            }
            _ => {}
        }
    }
    let mut acts0: Vec<&Obj> = model.acts.iter().filter(|a| READ_KINDS.contains(&s_of(a, "kind").as_str())).collect();
    acts0.sort_by(|a, b| nf(a, "node").partial_cmp(&nf(b, "node")).unwrap_or(std::cmp::Ordering::Equal));
    for a in acts0 {
        let kind = s_of(a, "kind");
        let anode = nf(a, "node");
        let params: Vec<&Obj> = arr_nums(a, "params").iter().filter_map(|n| model.param(*n)).collect();
        let find = |k: &str| params.iter().find(|p| s_of(p, "kind") == k).copied();
        let sel: Vec<String> = a.get("sel").and_then(Value::as_array).map(|x| x.iter().map(js::to_js_string).collect()).unwrap_or_default();
        let keys = keys_of(&sel);
        let lin = find("linear");
        let pt = find("point");
        let nstr = |p: &Obj| js::num_to_string(nf(p, "node"));
        match kind.as_str() {
            "stretch" if lin.is_some() => {
                let lin = lin.unwrap_or(&Obj::new()).clone();
                let ln = nstr(&lin);
                let ex = if s_of(a, "prop") == "Base" { format!("S{ln}") } else { format!("(S{ln}+D{ln}-{})", num_term(nf(&lin, "L0"))) };
                let (sn, cs) = sin_cos(nf(a, "angle"));
                let u = lin.get("u").and_then(Value::as_object).cloned().unwrap_or_default();
                let mult = nf(a, "mult");
                let cx = mult * (nf(&u, "x") * cs - nf(&u, "y") * sn);
                let cy = mult * (nf(&u, "x") * sn + nf(&u, "y") * cs);
                let fr = arr_nums(a, "frame");
                let g = |i: usize| fr.get(i).copied().unwrap_or(f64::NAN);
                acts.push(tobj(vec![
                    ("t", Value::from("stretch")),
                    ("keys", Value::Array(keys)),
                    ("x0", sv(num_term(g(0)))),
                    ("y0", sv(num_term(g(1)))),
                    ("x1", sv(num_term(g(2)))),
                    ("y1", sv(num_term(g(3)))),
                    ("dx", sv(format!("{ex}*{}", num_term(cx)))),
                    ("dy", sv(format!("{ex}*{}", num_term(cy)))),
                    ("node", jnum(anode)),
                ]));
            }
            "move" if pt.is_some() => {
                let pt = pt.unwrap_or(&Obj::new()).clone();
                let pn = nstr(&pt);
                let pos = pt.get("pos").and_then(Value::as_object).cloned().unwrap_or_default();
                acts.push(tobj(vec![
                    ("t", Value::from("move")),
                    ("keys", Value::Array(keys)),
                    ("dx", sv(format!("X{pn}-{}", num_term(nf(&pos, "x"))))),
                    ("dy", sv(format!("Y{pn}-{}", num_term(nf(&pos, "y"))))),
                    ("node", jnum(anode)),
                ]));
            }
            "scale" if lin.is_some() => {
                let lin = lin.unwrap_or(&Obj::new()).clone();
                let base = find("basepoint");
                let c = base.and_then(|b| b.get("pos")).and_then(Value::as_object).cloned();
                let (cx, cy) = c.map_or((0.0, 0.0), |c| (nf(&c, "x"), nf(&c, "y")));
                acts.push(tobj(vec![
                    ("t", Value::from("scale")),
                    ("keys", Value::Array(keys)),
                    ("s", sv(format!("D{}/{}", nstr(&lin), num_term(nf(&lin, "L0"))))),
                    ("cx", sv(num_term(cx))),
                    ("cy", sv(num_term(cy))),
                    ("node", jnum(anode)),
                ]));
            }
            "rotate" => {
                if let Some(rp) = find("rotation") {
                    let p1 = pt_of(rp.get("p1"));
                    acts.push(tobj(vec![
                        ("t", Value::from("rotate")),
                        ("keys", Value::Array(keys)),
                        ("a", sv(format!("A{}-{}", nstr(rp), num_term(nf(rp, "A0"))))),
                        ("cx", sv(num_term(p1.0))),
                        ("cy", sv(num_term(p1.1))),
                        ("node", jnum(anode)),
                    ]));
                }
            }
            "array" => {
                if let Some(xp) = find("xy") {
                    let nm = nstr(xp);
                    let sgn = |v: &str, s: &str| format!("(if({v}<0,-1,1)*{s})");
                    let (col_d, row_d) = (nf(a, "colD"), nf(a, "rowD"));
                    acts.push(tobj(vec![
                        ("t", Value::from("move")),
                        ("keys", Value::Array(keys.clone())),
                        ("dx", sv(format!("XS{nm}"))),
                        ("dy", sv(format!("YS{nm}"))),
                        ("node", jnum(anode)),
                    ]));
                    acts.push(tobj(vec![
                        ("t", Value::from("array")),
                        ("keys", Value::Array(keys)),
                        ("n", sv(format!("max(1,floor(abs(XD{nm})/{}))", num_term(col_d)))),
                        ("dx", sv(sgn(&format!("XD{nm}"), &num_term(nf(xp, "sx") * col_d)))),
                        ("dy", sv("0".into())),
                        ("rows", sv(format!("max(1,floor(abs(YD{nm})/{}))", num_term(row_d)))),
                        ("rdx", sv("0".into())),
                        ("rdy", sv(sgn(&format!("YD{nm}"), &num_term(nf(xp, "sy") * row_d)))),
                        ("node", jnum(anode)),
                    ]));
                }
            }
            "polarstretch" => {
                if let Some(pp) = find("polar")
                    && s_of(a, "prop") == "Base"
                    && nf(a, "mult") == 1.0
                    && nf(a, "angle") == 0.0
                {
                    let (p1, p2) = (pt_of(pp.get("p1")), pt_of(pp.get("p2")));
                    let d0 = nf(pp, "D0");
                    let u = ((p1.0 - p2.0) / d0, (p1.1 - p2.1) / d0);
                    let strs = |k: &str| -> Vec<String> {
                        a.get(k).and_then(Value::as_array).map(|x| x.iter().map(js::to_js_string).collect()).unwrap_or_default()
                    };
                    let (sel_all, sel_s) = (strs("selAll"), strs("sel"));
                    let all: Vec<String> = sel_all.iter().chain(sel_s.iter()).cloned().collect();
                    let keys_all = keys_of(&all);
                    let keys_stretch = keys_of(&sel_s);
                    let pn = nstr(pp);
                    let fr = arr_nums(a, "frame");
                    let g = |i: usize| fr.get(i).copied().unwrap_or(f64::NAN);
                    if !keys_stretch.is_empty() {
                        acts.push(tobj(vec![
                            ("t", Value::from("stretch")),
                            ("keys", Value::Array(keys_stretch)),
                            ("x0", sv(num_term(g(0)))),
                            ("y0", sv(num_term(g(1)))),
                            ("x1", sv(num_term(g(2)))),
                            ("y1", sv(num_term(g(3)))),
                            ("dx", sv(format!("(PD{pn}-{})*{}", num_term(d0), num_term(u.0)))),
                            ("dy", sv(format!("(PD{pn}-{})*{}", num_term(d0), num_term(u.1)))),
                            ("node", jnum(anode)),
                        ]));
                    }
                    acts.push(tobj(vec![
                        ("t", Value::from("rotate")),
                        ("keys", Value::Array(keys_all)),
                        ("a", sv(format!("PA{pn}-{}", num_term(nf(pp, "A0"))))),
                        ("cx", sv(num_term(p2.0))),
                        ("cy", sv(num_term(p2.1))),
                        ("node", jnum(anode)),
                    ]));
                }
            }
            "flip" => {
                if let Some(fp) = find("flip") {
                    let (p1, p2) = (pt_of(fp.get("p1")), pt_of(fp.get("p2")));
                    flips.push(tobj(vec![
                        ("t", Value::from("mirror")),
                        ("keys", Value::Array(keys)),
                        ("x0", sv(num_term(p1.0))),
                        ("y0", sv(num_term(p1.1))),
                        ("x1", sv(num_term(p2.0))),
                        ("y1", sv(num_term(p2.1))),
                        ("when", sv(format!("F{}", nstr(fp)))),
                        ("node", jnum(anode)),
                        ("param", fp.get("node").cloned().unwrap_or(Value::Null)),
                        ("sel", a.get("sel").cloned().unwrap_or(Value::Null)),
                    ]));
                }
            }
            _ => {}
        }
    }
    let order = flips.iter().map(|x| nf(x, "param")).collect();
    let mut all_acts = acts;
    all_acts.extend(flips.iter().cloned());
    Spec { vars, acts: all_acts, flips, order }
}

/// A reflection line.
#[derive(Clone, Copy, Debug)]
pub struct Line4 {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// `mirrorPt(p, f)`: the point reflected in the line.
pub fn mirror_pt(p: (f64, f64), fl: Line4) -> (f64, f64) {
    let (dx, dy) = (fl.x1 - fl.x0, fl.y1 - fl.y0);
    let l2 = dx * dx + dy * dy;
    let a = (dx * dx - dy * dy) / l2;
    let b = 2.0 * dx * dy / l2;
    (fl.x0 + a * (p.0 - fl.x0) + b * (p.1 - fl.y0), fl.y0 + b * (p.0 - fl.x0) - a * (p.1 - fl.y0))
}
/// `flipLine(f)`: a flip action's line as numbers (its terms are text).
pub fn flip_line(fl: &Obj) -> Line4 {
    Line4 { x0: nf(fl, "x0"), y0: nf(fl, "y0"), x1: nf(fl, "x1"), y1: nf(fl, "y1") }
}

fn sel_has(fl: &Obj, handle: &Value) -> bool {
    let h = js::to_js_string(handle);
    fl.get("sel").and_then(Value::as_array).is_some_and(|a| a.iter().any(|x| x.as_str() == Some(h.as_str()) || js::to_js_string(x) == h))
}

/// The engine's variable values for a reference's values (as insert.dyn.values holds them: ends as saved, after the flips).
pub fn values_of(model: &DynModel, spec: &Spec, ref_values: &[Value]) -> HashMap<String, f64> {
    let mut out: HashMap<String, f64> = spec.vars.iter().map(|v| (s_of(v, "name"), nf(v, "def"))).collect();
    let mut by_node: HashMap<String, &Value> = HashMap::new();
    for v in ref_values {
        by_node.insert(js::to_js_string(v.get("node").unwrap_or(&Value::Null)), v);
    }
    for v in &spec.vars {
        if s_of(v, "role") == "F"
            && let Some(rv) = by_node.get(&js::num_to_string(nf(v, "param")))
            && let Some(fl) = rv.get("flipped")
        {
            out.insert(s_of(v, "name"), if js::truthy(Some(fl)) { 1.0 } else { 0.0 });
        }
    }
    let flips_on: Vec<&Obj> =
        spec.flips.iter().filter(|fl| out.get(&format!("F{}", js::num_to_string(nf(fl, "param")))) == Some(&1.0)).collect();
    let turned = |node: f64, p: (f64, f64)| -> (f64, f64) {
        let mut q = p;
        let handle = model.param(node).and_then(|m| m.get("handle")).cloned().unwrap_or(Value::Null);
        for fl in flips_on.iter().rev() {
            if sel_has(fl, &handle) {
                q = mirror_pt(q, flip_line(fl));
            }
        }
        q
    };
    for p in &model.params {
        let node = nf(p, "node");
        let n = js::num_to_string(node);
        let Some(rv) = by_node.get(&n) else { continue };
        let kind = s_of(p, "kind");
        let has = |k: &str| js::truthy(rv.get(k));
        let p1 = pt_of(p.get("p1"));
        match kind.as_str() {
            "linear" if has("p1") && has("p2") => {
                let a = turned(node, pt_of(rv.get("p1")));
                let b = turned(node, pt_of(rv.get("p2")));
                let u = p.get("u").and_then(Value::as_object).cloned().unwrap_or_default();
                let (ux, uy) = (nf(&u, "x"), nf(&u, "y"));
                out.insert(format!("S{n}"), (a.0 - p1.0) * ux + (a.1 - p1.1) * uy);
                out.insert(format!("D{n}"), (b.0 - a.0) * ux + (b.1 - a.1) * uy);
            }
            "point" if has("point") => {
                let q = turned(node, pt_of(rv.get("point")));
                out.insert(format!("X{n}"), q.0);
                out.insert(format!("Y{n}"), q.1);
            }
            "rotation" if has("p1") && has("p2") => {
                let (a, b) = (pt_of(rv.get("p1")), pt_of(rv.get("p2")));
                out.insert(format!("A{n}"), deg360((b.1 - a.1).jatan2(b.0 - a.0)));
            }
            "xy" if has("p1") && has("p2") => {
                let (a, b) = (pt_of(rv.get("p1")), pt_of(rv.get("p2")));
                out.insert(format!("XD{n}"), nf(p, "sx") * (b.0 - a.0));
                out.insert(format!("YD{n}"), nf(p, "sy") * (b.1 - a.1));
                out.insert(format!("XS{n}"), a.0 - p1.0);
                out.insert(format!("YS{n}"), a.1 - p1.1);
            }
            "polar" if has("p1") && has("p2") => {
                let (a, b) = (pt_of(rv.get("p1")), pt_of(rv.get("p2")));
                out.insert(format!("PD{n}"), js::hypot(b.0 - a.0, b.1 - a.1));
                out.insert(format!("PA{n}"), deg360((b.1 - a.1).jatan2(b.0 - a.0)));
            }
            _ => {}
        }
    }
    out
}

/// One array action's columns and rows.
#[derive(Clone, Debug, PartialEq)]
pub struct ArrayCount {
    pub node: f64,
    pub cols: f64,
    pub rows: f64,
}

/// How many columns (X) and rows (Y) each array action makes for these values: the distance over the spacing, rounded down, at least 1.
pub fn array_counts(model: &DynModel, vals: &HashMap<String, f64>) -> Vec<ArrayCount> {
    let cnt = |d: f64, sp: f64| js::max(1.0, (d.abs() / sp + 1e-9).floor());
    let mut out = Vec::new();
    for a in &model.acts {
        if s_of(a, "kind") != "array" || !js::truthy(a.get("colD")) {
            continue;
        }
        let ps: Vec<&Obj> = arr_nums(a, "params").iter().filter_map(|n| model.param(*n)).collect();
        let Some(xp) = ps.iter().find(|p| s_of(p, "kind") == "xy") else { continue };
        let n = js::num_to_string(nf(xp, "node"));
        let (xd, yd) = (vals.get(&format!("XD{n}")), vals.get(&format!("YD{n}")));
        if let (Some(xd), Some(yd)) = (xd, yd)
            && xd.is_finite()
            && yd.is_finite()
        {
            out.push(ArrayCount { node: nf(xp, "node"), cols: cnt(*xd, nf(a, "colD")), rows: cnt(*yd, nf(a, "rowD")) });
        }
    }
    out
}

/// The text each lookup parameter shows for these values (parameter node → text). A column that holds numbers is an input (the
/// linear parameter's distance, the point parameter's X or Y); a text column is an output: the text of the row whose inputs all
/// equal the current values, else the column's own label.
pub fn lookup_values(model: &DynModel, vals: &HashMap<String, f64>) -> Vec<(f64, String)> {
    let mut out: Vec<(f64, String)> = Vec::new();
    let eq = |a: f64, b: f64| (a - b).abs() <= 1e-6 * js::max_of([1.0, a.abs(), b.abs()]);
    for a in &model.acts {
        if s_of(a, "kind") != "lookup" {
            continue;
        }
        let Some(t) = a.get("table").and_then(Value::as_object) else { continue };
        let rows = nf(t, "rows") as usize;
        let cols: Vec<Obj> =
            t.get("cols").and_then(Value::as_array).map(|c| c.iter().filter_map(|x| x.as_object().cloned()).collect()).unwrap_or_default();
        let cells: Vec<String> =
            t.get("cells").and_then(Value::as_array).map(|c| c.iter().map(js::to_js_string).collect()).unwrap_or_default();
        let nc = cols.len();
        // None = a text column (undefined); Some(None) = an input that has no value now (null)
        let mut cur: Vec<Option<Option<f64>>> = Vec::new();
        for c in &cols {
            if js::truthy(c.get("text")) {
                cur.push(None);
                continue;
            }
            let p = model.param(nf(c, "node"));
            let prop = s_of(c, "prop");
            let v = p.and_then(|p| {
                let n = js::num_to_string(nf(p, "node"));
                let kind = s_of(p, "kind");
                let key = if prop == "UpdatedDistance" && kind == "linear" {
                    Some(format!("D{n}"))
                } else if prop == "UpdatedX" && kind == "point" {
                    Some(format!("X{n}"))
                } else if prop == "UpdatedY" && kind == "point" {
                    Some(format!("Y{n}"))
                } else {
                    None
                };
                key.and_then(|k| vals.get(&k).copied())
            });
            cur.push(Some(v.filter(|x| x.is_finite())));
        }
        if cur.iter().any(|v| matches!(v, Some(None))) {
            continue;
        }
        let mut hit: Option<usize> = None;
        for r in 0..rows {
            if hit.is_some() {
                break;
            }
            let ok = cols.iter().enumerate().all(|(i, c)| {
                js::truthy(c.get("text")) || {
                    let cell = cells.get(r * nc + i).map_or(f64::NAN, |s| js::str_to_number(s));
                    match cur.get(i) {
                        Some(Some(Some(v))) => eq(cell, *v),
                        _ => false,
                    }
                }
            });
            if ok {
                hit = Some(r);
            }
        }
        for (i, c) in cols.iter().enumerate() {
            if js::truthy(c.get("text")) && model.param(nf(c, "node")).is_some_and(|p| s_of(p, "kind") == "lookup") {
                let text = match hit {
                    Some(h) => cells.get(h * nc + i).cloned().unwrap_or_default(),
                    None => s_of(c, "label"),
                };
                let node = nf(c, "node");
                if let Some(e) = out.iter_mut().find(|e| e.0 == node) {
                    e.1 = text;
                } else {
                    out.push((node, text));
                }
            }
        }
    }
    out
}

fn merge(base: &Obj, upd: Vec<(&str, Value)>) -> Obj {
    let mut m = base.clone();
    for (k, v) in upd {
        m.insert(k.to_string(), v);
    }
    m
}
fn merge_pt(base: Option<&Value>, x: f64, y: f64) -> Value {
    let mut m = base.and_then(Value::as_object).cloned().unwrap_or_default();
    m.insert("x".into(), jnum(x));
    m.insert("y".into(), jnum(y));
    Value::Object(m)
}
fn zpt(x: f64, y: f64) -> Value {
    Value::Object(tobj(vec![("x", jnum(x)), ("y", jnum(y)), ("z", Value::from(0))]))
}

/// The reference's values (insert.dyn.values) for engine values: ends and points after the flips, flip lines turned by the others.
pub fn ref_values_for(model: &DynModel, spec: &Spec, vals: &HashMap<String, f64>, old: &[Value]) -> Vec<Value> {
    let flips_on: Vec<&Obj> =
        spec.flips.iter().filter(|fl| vals.get(&format!("F{}", js::num_to_string(nf(fl, "param")))) == Some(&1.0)).collect();
    let turn = |node: f64, p: (f64, f64)| -> (f64, f64) {
        let handle = model.param(node).and_then(|m| m.get("handle")).cloned().unwrap_or(Value::Null);
        let mut q = p;
        for fl in &flips_on {
            if sel_has(fl, &handle) {
                q = mirror_pt(q, flip_line(fl));
            }
        }
        q
    };
    let mut old_by: HashMap<String, &Value> = HashMap::new();
    for v in old {
        old_by.insert(js::to_js_string(v.get("node").unwrap_or(&Value::Null)), v);
    }
    let lk = lookup_values(model, vals);
    let mut out: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let get = |k: &str| vals.get(k).copied().unwrap_or(f64::NAN);
    for p in &model.params {
        let node = nf(p, "node");
        let n = js::num_to_string(node);
        let kind = s_of(p, "kind");
        let p1 = pt_of(p.get("p1"));
        let p2 = pt_of(p.get("p2"));
        let default_prev = || -> Option<Obj> {
            match kind.as_str() {
                "linear" => Some(tobj(vec![
                    ("node", jnum(node)),
                    ("kind", Value::from("linear")),
                    ("p1", zpt(p1.0, p1.1)),
                    ("p2", zpt(p2.0, p2.1)),
                    ("distance", jnum(nf(p, "L0"))),
                ])),
                "point" => {
                    let pos = pt_of(p.get("pos"));
                    Some(tobj(vec![("node", jnum(node)), ("kind", Value::from("point")), ("point", zpt(pos.0, pos.1))]))
                }
                "flip" => Some(tobj(vec![
                    ("node", jnum(node)),
                    ("kind", Value::from("flip")),
                    ("p1", zpt(p1.0, p1.1)),
                    ("p2", zpt(p2.0, p2.1)),
                    ("flipped", Value::Bool(false)),
                ])),
                "rotation" => {
                    let r = pt_of(p.get("ref"));
                    Some(tobj(vec![
                        ("node", jnum(node)),
                        ("kind", Value::from("rotation")),
                        ("p1", zpt(p1.0, p1.1)),
                        ("p2", zpt(p2.0, p2.1)),
                        ("p3", zpt(0.0, 0.0)),
                        ("ref", zpt(r.0, r.1)),
                    ]))
                }
                "xy" => Some(tobj(vec![
                    ("node", jnum(node)),
                    ("kind", Value::from("xy")),
                    ("p1", zpt(p1.0, p1.1)),
                    ("p2", zpt(p2.0, p2.1)),
                    ("p3", zpt(0.0, 0.0)),
                ])),
                _ => None,
            }
        };
        let prev: Obj = match old_by.get(&n) {
            Some(v) if js::truthy(Some(v)) => v.as_object().cloned().unwrap_or_default(),
            _ => match default_prev() {
                Some(d) => d,
                None => continue,
            },
        };
        seen.push(n.clone());
        match kind.as_str() {
            "linear" => {
                let (s, d) = (get(&format!("S{n}")), get(&format!("D{n}")));
                let u = p.get("u").and_then(Value::as_object).cloned().unwrap_or_default();
                let (ux, uy) = (nf(&u, "x"), nf(&u, "y"));
                let a = turn(node, (p1.0 + s * ux, p1.1 + s * uy));
                let b = turn(node, (p1.0 + (s + d) * ux, p1.1 + (s + d) * uy));
                out.push(Value::Object(merge(
                    &prev,
                    vec![
                        ("p1", merge_pt(prev.get("p1"), a.0, a.1)),
                        ("p2", merge_pt(prev.get("p2"), b.0, b.1)),
                        ("distance", jnum(js::hypot(b.0 - a.0, b.1 - a.1))),
                    ],
                )));
            }
            "point" => {
                let q = turn(node, (get(&format!("X{n}")), get(&format!("Y{n}"))));
                out.push(Value::Object(merge(&prev, vec![("point", merge_pt(prev.get("point"), q.0, q.1))])));
            }
            "rotation" => {
                let a = get(&format!("A{n}")) * std::f64::consts::PI / 180.0;
                let l = if js::truthy(prev.get("p2")) && js::truthy(prev.get("p1")) {
                    let (q1, q2) = (pt_of(prev.get("p1")), pt_of(prev.get("p2")));
                    js::hypot(q2.0 - q1.0, q2.1 - q1.1)
                } else {
                    nf(p, "L0")
                };
                let q1 = pt_of(prev.get("p1"));
                out.push(Value::Object(merge(
                    &prev,
                    vec![
                        ("p2", merge_pt(prev.get("p2"), q1.0 + l * a.jcos(), q1.1 + l * a.jsin())),
                        ("angle", jnum(a)),
                        ("distance", jnum(l)),
                    ],
                )));
            }
            "xy" => {
                let bx = p1.0 + get(&format!("XS{n}"));
                let by = p1.1 + get(&format!("YS{n}"));
                let ex = bx + nf(p, "sx") * get(&format!("XD{n}"));
                let ey = by + nf(p, "sy") * get(&format!("YD{n}"));
                out.push(Value::Object(merge(
                    &prev,
                    vec![
                        ("p1", merge_pt(prev.get("p1"), bx, by)),
                        ("p2", merge_pt(prev.get("p2"), ex, ey)),
                        ("distance", jnum(js::hypot(ex - bx, ey - by))),
                        ("angle", jnum((ey - by).jatan2(ex - bx))),
                    ],
                )));
            }
            "polar" => {
                let d = get(&format!("PD{n}"));
                let a = get(&format!("PA{n}")) * std::f64::consts::PI / 180.0;
                let e = pt_of(prev.get("p2"));
                let nb = (e.0 - d * a.jcos(), e.1 - d * a.jsin());
                let q1 = pt_of(prev.get("p1"));
                let mut upd: Vec<(&str, Value)> = vec![("p1", merge_pt(prev.get("p1"), nb.0, nb.1))];
                if js::truthy(prev.get("ref")) {
                    let r = pt_of(prev.get("ref"));
                    upd.push(("ref", merge_pt(prev.get("ref"), r.0 + (nb.0 - q1.0), r.1 + (nb.1 - q1.1))));
                }
                upd.push(("distance", jnum(d)));
                upd.push(("angle", jnum(a)));
                out.push(Value::Object(merge(&prev, upd)));
            }
            "lookup" => {
                let mut upd: Vec<(&str, Value)> = Vec::new();
                if let Some((_, s)) = lk.iter().find(|e| e.0 == node) {
                    upd.push(("string", Value::from(s.clone())));
                }
                out.push(Value::Object(merge(&prev, upd)));
            }
            "flip" => {
                let (mut a, mut b) = (p1, p2);
                let handle = p.get("handle").cloned().unwrap_or(Value::Null);
                for fl in &flips_on {
                    if nf(fl, "param") != node && sel_has(fl, &handle) {
                        a = mirror_pt(a, flip_line(fl));
                        b = mirror_pt(b, flip_line(fl));
                    }
                }
                out.push(Value::Object(merge(
                    &prev,
                    vec![
                        ("p1", merge_pt(prev.get("p1"), a.0, a.1)),
                        ("p2", merge_pt(prev.get("p2"), b.0, b.1)),
                        ("flipped", Value::Bool(vals.get(&format!("F{n}")) == Some(&1.0))),
                    ],
                )));
            }
            _ => out.push(Value::Object(prev)),
        }
    }
    for v in old {
        let n = js::to_js_string(v.get("node").unwrap_or(&Value::Null));
        if !seen.contains(&n) {
            out.push(v.clone());
        }
    }
    out
}

/// Whether a value fits the parameter's value set: the nearest allowed value (increments count from the minimum, else from 0).
pub fn fit_distance(v: f64, p: Option<&Obj>) -> f64 {
    let Some(p) = p else { return v };
    let list = arr_nums(p, "list");
    if let Some(first) = list.first() {
        return list.iter().fold(*first, |b, x| if (x - v).abs() < (b - v).abs() { *x } else { b });
    }
    let (inc, min, max) = (nf(p, "inc"), nf(p, "min"), nf(p, "max"));
    let mut x = v;
    if inc > 0.0 {
        let from = if max > min { min } else { 0.0 };
        x = from + js::round((x - from) / inc) * inc;
    }
    if max > min {
        x = js::min(max, js::max(min, x));
    }
    to_precision(x, 12)
}

fn code_of(g: &Value) -> Option<f64> {
    g.as_array().and_then(|a| a.first()).and_then(Value::as_f64)
}

/// An XRECORD's groups with a reference's values put in (the file's own groups kept: later versions start with 1071, 1071, 70, 70):
/// linear and flip records hold two points (group 10), a point record one; a flip record's first group 70 is the flipped flag.
/// → the new groups, or None when nothing differs (the record then goes back exactly as it was).
pub fn value_groups(data: &[Value], v: &Obj) -> Option<Vec<Value>> {
    let kind = s_of(v, "kind");
    let pts: Vec<Option<&Value>> = match kind.as_str() {
        "linear" | "flip" => vec![v.get("p1"), v.get("p2")],
        "point" | "lookup" => vec![v.get("point")],
        "rotation" | "polar" => vec![v.get("p1"), v.get("p2"), v.get("p3"), v.get("ref")],
        "xy" => vec![v.get("p1"), v.get("p2"), v.get("p3")],
        _ => return None,
    };
    let head = if data.len() >= 4
        && code_of(data.first()?) == Some(1071.0)
        && code_of(data.get(1)?) == Some(1071.0)
        && code_of(data.get(2)?) == Some(70.0)
        && code_of(data.get(3)?) == Some(70.0)
    {
        4
    } else {
        0
    };
    let (mut k, mut flipped, mut strd, mut changed) = (0usize, false, false, false);
    let same = |a: f64, b: f64| (a - b).abs() <= 1e-12 * js::max_of([1.0, a.abs(), b.abs()]);
    let mut out = Vec::with_capacity(data.len());
    for (i, g) in data.iter().enumerate() {
        if i < head {
            out.push(g.clone());
            continue;
        }
        let code = code_of(g);
        let g1 = g.as_array().and_then(|a| a.get(1));
        if code == Some(10.0) && g1.is_some_and(|x| x.is_object()) {
            let p = pts.get(k).copied().flatten();
            k += 1;
            let g1o = g1.and_then(Value::as_object).cloned().unwrap_or_default();
            let (px, py) = (p.and_then(|p| p.get("x")), p.and_then(|p| p.get("y")));
            let skip = match p {
                Some(p) if js::truthy(Some(p)) => !fin(px) || !fin(py) || (same(f(px), nf(&g1o, "x")) && same(f(py), nf(&g1o, "y"))),
                _ => true,
            };
            if skip {
                out.push(g.clone());
                continue;
            }
            changed = true;
            let mut m = g1o;
            m.insert("x".into(), jnum(f(px)));
            m.insert("y".into(), jnum(f(py)));
            out.push(Value::Array(vec![Value::from(10), Value::Object(m)]));
            continue;
        }
        if code == Some(1.0) && kind == "lookup" && !strd && v.get("string").is_some_and(Value::is_string) {
            strd = true;
            let s = s_of(v, "string");
            if g1.and_then(Value::as_str) != Some(s.as_str()) {
                changed = true;
            }
            out.push(Value::Array(vec![Value::from(1), Value::from(s)]));
            continue;
        }
        if code == Some(70.0) && kind == "flip" && !flipped && v.get("flipped").is_some() {
            flipped = true;
            let n = if js::truthy(v.get("flipped")) { 1.0 } else { 0.0 };
            if g1.and_then(Value::as_f64) != Some(n) {
                changed = true;
            }
            out.push(Value::Array(vec![Value::from(70), jnum(n)]));
            continue;
        }
        out.push(g.clone());
    }
    changed.then_some(out)
}

/// The groups of a new record (a reference with none of its own): the plain layout the 2007-format samples use.
pub fn new_value_groups(v: &Obj) -> Option<Vec<Value>> {
    let pp = |p: Option<&Value>| -> Value {
        let (x, y) = pt_of(p);
        Value::Array(vec![Value::from(10), Value::Object(tobj(vec![("x", jnum(x)), ("y", jnum(y)), ("z", Value::from(0))]))])
    };
    let has = |k: &str| js::truthy(v.get(k));
    match s_of(v, "kind").as_str() {
        "linear" if has("p1") && has("p2") => Some(vec![pp(v.get("p1")), pp(v.get("p2"))]),
        "point" if has("point") => Some(vec![pp(v.get("point"))]),
        "flip" if has("p1") && has("p2") => Some(vec![
            pp(v.get("p1")),
            pp(v.get("p2")),
            Value::Array(vec![Value::from(70), Value::from(i64::from(js::truthy(v.get("flipped"))))]),
        ]),
        "rotation" if has("p1") && has("p2") && has("p3") && has("ref") => {
            Some(vec![pp(v.get("p1")), pp(v.get("p2")), pp(v.get("p3")), pp(v.get("ref"))])
        }
        "xy" if has("p1") && has("p2") && has("p3") => Some(vec![pp(v.get("p1")), pp(v.get("p2")), pp(v.get("p3"))]),
        _ => None,
    }
}

/// What `evalDyn` returns: the definition's objects per file object, the attribute definitions, and the actions that could not run.
#[derive(Clone, Debug)]
pub struct EvalDyn {
    pub all: Vec<Vec<cc_cad::Entity>>,
    pub defs: Vec<cc_cad::Entity>,
    pub problems: Vec<(usize, &'static str)>,
}

/// The definition's objects with one set of values applied (paramblock.js `applyActs` through blockparams.rs, the file index of
/// every object standing in for its `bpk`). `all`: the objects per file object; `defs`: the attribute definitions, `ad` the file
/// index of each; `lock`: file indices of attribute definitions whose position is locked (they stay where they are).
pub fn eval_dyn(
    spec: &Spec,
    all: &[Vec<cc_cad::Entity>],
    defs: &[cc_cad::Entity],
    ad: &[i64],
    vals: &HashMap<String, f64>,
    lock: &[i64],
) -> EvalDyn {
    use cc_cad::blockparams::{Act, BlockParams, Eval};
    use cc_cad::entity::Geo;
    let tag = |mut p: cc_cad::Entity, fk: i64, adj: Option<usize>| {
        // the entity's own `bpk` is put back after; `_fk` / `_ad` of the JS are `bpk` / `_ad` here
        if let Some(o) = p.extra.get("bpk").cloned() {
            p.extra.insert("_obpk".into(), o);
        }
        p.extra.insert("bpk".into(), Value::from(fk));
        if let Some(j) = adj {
            p.extra.insert("_ad".into(), Value::from(j));
        }
        p
    };
    let mut parts: Vec<cc_cad::Entity> = Vec::new();
    for (i, list) in all.iter().enumerate() {
        for e in list {
            parts.push(tag(e.clone(), i as i64, None));
        }
    }
    let locked: Vec<i64> = lock.to_vec(); // an attribute definition with its position locked stays where it is
    for (j, d) in defs.iter().enumerate() {
        let fk = ad.get(j).copied().unwrap_or(-1);
        if locked.contains(&fk) {
            continue;
        }
        let mut o = d.to_obj();
        o.insert("type".into(), Value::from("text"));
        parts.push(tag(cc_cad::Entity::from_value(&Value::Object(o)), fk, Some(j)));
    }
    let mut bp = BlockParams { k: Some(1.0), ..BlockParams::default() };
    for a in &spec.acts {
        let mut vals_o = Obj::new();
        let mut keys: Option<Vec<i64>> = None;
        let mut when: Option<String> = None;
        let mut t = String::new();
        for (k, v) in a {
            match k.as_str() {
                "node" | "param" | "sel" => {}
                "t" => t = js::to_js_string(v),
                "keys" => keys = v.as_array().map(|x| x.iter().filter_map(Value::as_i64).collect()),
                "when" => when = Some(js::to_js_string(v)),
                _ => {
                    vals_o.insert(k.clone(), v.clone());
                }
            }
        }
        bp.acts.push(Act { t, keys, when, vals: vals_o, key: None, f: None, text: None });
    }
    let ev = Eval { values: vals.iter().map(|(k, v)| (k.clone(), *v)).collect(), errors: Vec::new() };
    let r = crate::blockparams::apply_acts(&bp, &parts, &ev);
    let mut out: Vec<Vec<cc_cad::Entity>> = all.iter().map(|_| Vec::new()).collect();
    let mut out_defs: Vec<cc_cad::Entity> = defs.to_vec();
    for e in r.parts {
        let fk = e.extra.get("bpk").and_then(Value::as_i64).unwrap_or(-1);
        if let Some(j) = e.extra.get("_ad").and_then(Value::as_u64).and_then(|j| usize::try_from(j).ok()) {
            if let (Geo::Text(t), Some(d)) = (&e.geo, defs.get(j)) {
                let mut o = d.to_obj();
                o.insert("x".into(), jnum(t.x));
                o.insert("y".into(), jnum(t.y));
                if t.rot.is_some() && o.contains_key("rot") {
                    o.insert("rot".into(), jnum(t.rot.unwrap_or(0.0)));
                }
                if let Some(slot) = out_defs.get_mut(j) {
                    *slot = cc_cad::Entity::from_value(&Value::Object(o));
                }
            }
            continue;
        }
        let mut c = e;
        c.extra.remove("bpk");
        if let Some(o) = c.extra.remove("_obpk") {
            c.extra.insert("bpk".into(), o);
        }
        if let Some(l) = usize::try_from(fk).ok().and_then(|i| out.get_mut(i)) {
            l.push(c);
        }
    }
    EvalDyn { all: out, defs: out_defs, problems: r.problems }
}
