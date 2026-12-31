//! swsketch.js `loadSwSketch` (CadCraft 0.17.0): one sketch of a SolidWorks export (checked by [`crate::swsketch_read`]) opened as the drawing:
//! its segments and points as objects, its relations and dimensions as constraints, its global variables and equations as parameters, then
//! one solve. The drawing is replaced, as opening a file does (nothing to undo).
//!
//! The JavaScript's words come from the catalog (`swsketch.load.*`, `param.*`); the notes here are the same catalog texts.

use std::sync::Arc;

use cc_cad::Doc;
use cc_cad::constraint::{Con, Ref};
use cc_cad::expr;
use cc_cad::i18n::Catalog;
use cc_gcons::gcons::{MakeOpts, dim_prefix, is_dim, make_constraint, next_name, params_of, target_key};
use cc_gcons::paramsdoc::solve_all;
use serde_json::{Map, Value, json};

use crate::swsketch_read::{SwError, ang, read_sw_export};

/// What opening a sketch said.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub sketch: String,
    pub notes: Vec<String>,
    /// objects drawn
    pub read: usize,
    /// constraints made
    pub constraints: usize,
}

/// A reference: the index of the object in the order drawn, and the part of it.
#[derive(Clone, Debug)]
struct R {
    i: usize,
    k: &'static str,
}

struct Plan {
    typ: String,
    refs: Vec<Option<(u64, String)>>,
    value: Option<f64>,
    name: Option<String>,
}

fn text(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str)
}
fn n(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}

/// `s.slice(0, n)` in UTF-16 units.
fn slice16(s: &str, n: usize) -> String {
    cc_cad::js::slice16(s, n)
}

/// `name.replace(/@.*$/, '')`.
fn before_at(s: &str) -> String {
    let end = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    for (i, c) in s.char_indices() {
        if c == '@' && !s.get(i..).is_some_and(|rest| rest.chars().any(end)) {
            return s.get(..i).unwrap_or(s).to_string();
        }
    }
    s.to_string()
}

/// `str.replace(/\bFROM\(/gi, 'TO(')` for a name of letters.
fn replace_call(s: &str, from: &str, to: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let pat: Vec<char> = from.chars().chain(std::iter::once('(')).collect();
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        let end = i.saturating_add(pat.len());
        let hit = chars.get(i..end).is_some_and(|w| w.iter().zip(&pat).all(|(a, b)| a.to_ascii_lowercase() == *b))
            && !i.checked_sub(1).and_then(|p| chars.get(p)).is_some_and(|c| word(*c));
        if hit {
            out.push_str(to);
            out.push('(');
            i = end;
        } else if let Some(c) = chars.get(i) {
            out.push(*c);
            i = i.saturating_add(1);
        } else {
            break;
        }
    }
    out
}

/// `nameProblem(name, params)`: why a name cannot be a parameter, or None.
fn name_problem(tr: &Catalog, name: &str, vars: &[Value]) -> Option<String> {
    if !expr::name_ok(name) {
        return Some(tr.t("param.name_starts_letter_has", &[]));
    }
    if expr::reserved(name) || expr::reserved(&name.to_lowercase()) {
        return Some(tr.t("param.function_constant_unit_name", &[("name", name.into())]));
    }
    if matches!(name, "__proto__" | "constructor" | "prototype") {
        return Some(tr.t("param.is_reserved", &[("name", name.into())]));
    }
    if vars.iter().any(|v| v.get("name").and_then(Value::as_str) == Some(name)) {
        return Some(tr.t("param.there_already_parameter_called", &[("name", name.into())]));
    }
    None
}

/// `swToOurs(txt)`: a SolidWorks expression in ours, and the first name it could not map.
fn sw_to_ours(txt: &str, dim_names: &[(String, String)], sk_name: &str) -> (String, Option<String>) {
    let lookup = |k: &str| dim_names.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone());
    let mut unknown: Option<String> = None;
    let chars: Vec<char> = txt.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while let Some(&c) = chars.get(i) {
        if c == '"' {
            let rest = chars.get(i.saturating_add(1)..).unwrap_or(&[]);
            if let Some(close) = rest.iter().position(|x| *x == '"') {
                let inner: String = rest.iter().take(close).collect();
                let len = inner.encode_utf16().count();
                if (1..=120).contains(&len) {
                    let short = before_at(&inner);
                    let r = if let Some(o) = lookup(&inner) {
                        o
                    } else if inner.contains('@') {
                        if inner.ends_with(&format!("@{sk_name}"))
                            && let Some(o) = lookup(&short)
                        {
                            o
                        } else {
                            unknown = unknown.or(Some(inner.clone()));
                            "0".to_string()
                        }
                    } else if expr::name_ok(&inner) {
                        inner.clone()
                    } else {
                        unknown = unknown.or(Some(inner.clone()));
                        "0".to_string()
                    };
                    out.push_str(&r);
                    i = i.saturating_add(close).saturating_add(2);
                    continue;
                }
            }
        }
        out.push(c);
        i = i.saturating_add(1);
    }
    let out = replace_call(&out, "sqr", "sqrt");
    let out = replace_call(&out, "sgn", "sign");
    let out = replace_call(&out, "atn", "atan");
    (out, unknown)
}

/// `loadSwSketch(doc, exp, sketchName)`: the named sketch (else the first) of the export as the drawing.
pub fn load_sw_sketch(doc: &mut Doc, exp: &Value, sketch_name: &str, tr: &Catalog) -> Result<Loaded, SwError> {
    let r = read_sw_export(exp)?;
    let sk = r.sketches.iter().find(|s| s.name == sketch_name).or_else(|| r.sketches.first()).ok_or_else(|| {
        read_sw_export(&Value::Null).err().unwrap_or_else(|| SwError { key: "swsketch.export_has_no_sketches".into(), fills: Vec::new() })
    })?;
    let mut notes: Vec<String> = Vec::new();
    if r.sketches.len() > 1 {
        notes.push(tr.t("swsketch.load.several", &[("n", r.sketches.len().to_string()), ("name", sk.name.clone())]));
    }
    if sk.plane.as_ref().is_some_and(|p| cc_cad::js::truthy(Some(p))) {
        notes.push(tr.t("swsketch.load.plane", &[]));
    }
    if sk.suppressed {
        notes.push(tr.t("swsketch.load.suppressed", &[("name", sk.name.clone())]));
    }
    let point = |id: &str| sk.points.iter().find(|p| text(p.get("id")) == Some(id));
    let mut ents: Vec<Value> = Vec::new();
    let mut ref_point: Vec<(String, R)> = Vec::new();
    let mut ref_seg: Vec<(String, R)> = Vec::new();
    let mut extra: Vec<(R, R)> = Vec::new();
    let mut use_point = |pid: &str, r: R, ref_point: &mut Vec<(String, R)>| {
        if let Some((_, first)) = ref_point.iter().find(|(k, _)| k == pid) {
            extra.push((first.clone(), r));
        } else {
            ref_point.push((pid.to_string(), r));
        }
    };
    let layer_of = |v: &Value| if cc_cad::js::truthy(v.get("construction")) { "CONSTRUCTION" } else { "0" };
    for s in &sk.segments {
        let i = ents.len();
        let id = text(s.get("id")).unwrap_or("").to_string();
        match text(s.get("type")) {
            Some("line") => {
                let (a, b) = (point(text(s.get("a")).unwrap_or("")), point(text(s.get("b")).unwrap_or("")));
                let (Some(a), Some(b)) = (a, b) else { continue };
                ents.push(json!({ "type": "line", "layer": layer_of(s), "x1": a["x"], "y1": a["y"], "x2": b["x"], "y2": b["y"] }));
                ref_seg.push((id, R { i, k: "L" }));
                use_point(text(s.get("a")).unwrap_or(""), R { i, k: "p1" }, &mut ref_point);
                use_point(text(s.get("b")).unwrap_or(""), R { i, k: "p2" }, &mut ref_point);
            }
            Some("arc") => {
                let (c, st, en) =
                    (point(text(s.get("c")).unwrap_or("")), point(text(s.get("s")).unwrap_or("")), point(text(s.get("e")).unwrap_or("")));
                let (Some(c), Some(st), Some(en)) = (c, st, en) else { continue };
                let (cx, cy) = (n(c.get("x")), n(c.get("y")));
                let (sx, sy, ex, ey) = (n(st.get("x")), n(st.get("y")), n(en.get("x")), n(en.get("y")));
                ents.push(json!({ "type": "arc", "layer": layer_of(s), "cx": cx, "cy": cy, "r": cc_cad::js::hypot(sx - cx, sy - cy), "a0": ang(sy - cy, sx - cx), "a1": ang(ey - cy, ex - cx) }));
                ref_seg.push((id, R { i, k: "R" }));
                use_point(text(s.get("c")).unwrap_or(""), R { i, k: "c" }, &mut ref_point);
                use_point(text(s.get("s")).unwrap_or(""), R { i, k: "s" }, &mut ref_point);
                use_point(text(s.get("e")).unwrap_or(""), R { i, k: "e" }, &mut ref_point);
            }
            _ => {
                let Some(c) = point(text(s.get("c")).unwrap_or("")) else { continue };
                ents.push(json!({ "type": "circle", "layer": layer_of(s), "cx": c["x"], "cy": c["y"], "r": s["r"] }));
                ref_seg.push((id, R { i, k: "R" }));
                use_point(text(s.get("c")).unwrap_or(""), R { i, k: "c" }, &mut ref_point);
            }
        }
    }
    for p in &sk.points {
        let id = text(p.get("id")).unwrap_or("").to_string();
        if !ref_point.iter().any(|(k, _)| *k == id) {
            ref_point.push((id, R { i: ents.len(), k: "p" }));
            ents.push(json!({ "type": "point", "layer": layer_of(p), "x": p["x"], "y": p["y"] }));
        }
    }
    let refs_o = |v: &Value| v.get("refs").and_then(Value::as_array).is_some_and(|a| a.iter().any(|x| x.as_str() == Some("O")));
    let uses_origin = sk.relations.iter().chain(sk.dimensions.iter()).any(refs_o);
    if uses_origin {
        ref_point.push(("O".to_string(), R { i: ents.len(), k: "p" }));
        ents.push(json!({ "type": "point", "layer": "CONSTRUCTION", "x": 0, "y": 0 }));
    }
    let layers =
        if ents.iter().any(|e| e["layer"] == "CONSTRUCTION") { vec![json!({ "name": "CONSTRUCTION", "color": 8 })] } else { Vec::new() };
    let read = ents.len();
    let exp_name = text(exp.get("name")).filter(|s| !s.is_empty()).unwrap_or("export");
    doc.load(&json!({ "entities": ents, "layers": layers, "meta": {
        "name": sk.name, "units": "millimeters", "source": format!("{exp_name}.json"),
        "format": tr.t("swsketch.load.format", &[("name", sk.name.clone())]) } }));
    let ids: Vec<u64> = doc.model().filter_map(|e| e.id).collect();
    let to_ref = |x: &R| ids.get(x.i).map(|e| (*e, x.k.to_string()));
    let ref_for = |id: &str| ref_point.iter().chain(ref_seg.iter()).find(|(k, _)| k == id).map(|(_, r)| r.clone());
    let kinds_of = |id: &str| ref_for(id);

    let mut plan: Vec<Plan> = Vec::new();
    for (a, b) in &extra {
        plan.push(Plan { typ: "coincident".into(), refs: vec![to_ref(b), to_ref(a)], value: None, name: None });
    }
    if uses_origin && let Some(o) = ref_for("O") {
        plan.push(Plan { typ: "fix".into(), refs: vec![to_ref(&o)], value: None, name: None });
    }
    let mut lost = 0usize;
    let mut lost_kinds: Vec<String> = Vec::new();
    let mut lose = |k: String, lost: &mut usize| {
        *lost = lost.saturating_add(1);
        if !lost_kinds.contains(&k) {
            lost_kinds.push(k);
        }
    };
    const KNOWN: [&str; 11] = [
        "horizontal",
        "vertical",
        "coincident",
        "parallel",
        "perpendicular",
        "tangent",
        "equal",
        "concentric",
        "fix",
        "collinear",
        "symmetric",
    ];
    for rl in &sk.relations {
        let ids_in: Vec<&str> =
            rl.get("refs").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        let mut refs: Vec<Option<R>> = ids_in.iter().map(|x| kinds_of(x)).collect();
        let typ = text(rl.get("type")).unwrap_or("").to_string();
        if typ == "midpoint" {
            let (p, l) = (refs.first().cloned().flatten(), refs.get(1).cloned().flatten());
            if let (Some(p), Some(l)) = (p, l)
                && l.k == "L"
            {
                plan.push(Plan {
                    typ: "coincident".into(),
                    refs: vec![to_ref(&p), to_ref(&R { i: l.i, k: "mid" })],
                    value: None,
                    name: None,
                });
                continue;
            }
            lose(typ, &mut lost);
            continue;
        }
        if !KNOWN.contains(&typ.as_str()) {
            lose(slice16(&typ, 30), &mut lost);
            continue;
        }
        if typ == "fix"
            && refs.len() == 1
            && let Some(Some(r0)) = refs.first_mut()
            && r0.k != "p"
            && !["p1", "p2", "c", "s", "e"].contains(&r0.k)
        {
            r0.k = "*";
        }
        let k_of = |refs: &[Option<R>], i: usize| refs.get(i).and_then(|r| r.as_ref()).map(|r| r.k);
        if typ == "tangent" && refs.len() == 2 && k_of(&refs, 0) == Some("R") && k_of(&refs, 1) == Some("L") {
            refs.reverse();
        }
        if typ == "coincident" && refs.len() == 2 && matches!(k_of(&refs, 0), Some("L" | "R")) {
            refs.reverse();
        }
        plan.push(Plan { typ, refs: refs.iter().map(|r| r.as_ref().and_then(to_ref)).collect(), value: None, name: None });
    }
    // dimensions
    let mut dim_names: Vec<(String, String)> = Vec::new();
    let mut taken: Vec<String> = Vec::new();
    let params0 = params_of(doc);
    for d in &sk.dimensions {
        let ids_in: Vec<&str> =
            d.get("refs").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        let refs: Vec<Option<R>> = ids_in.iter().map(|x| kinds_of(x)).collect();
        let dtype = text(d.get("type")).unwrap_or("");
        let typ = match dtype {
            "distance" => Some("dist"),
            "hdistance" => Some("hdist"),
            "vdistance" => Some("vdist"),
            "radius" => Some("radius"),
            "diameter" => Some("diameter"),
            "angle" => Some("angle"),
            _ => None,
        };
        let Some(typ) = typ.filter(|_| refs.iter().all(Option::is_some)) else {
            lose(tr.t("swsketch.load.lost_dim", &[("type", slice16(dtype, 20))]), &mut lost);
            continue;
        };
        let mut rr: Vec<R> = refs.into_iter().flatten().collect();
        if matches!(typ, "dist" | "hdist" | "vdist")
            && rr.len() == 1
            && let Some(r0) = rr.first().cloned()
            && r0.k == "L"
        {
            rr = vec![R { i: r0.i, k: "p1" }, R { i: r0.i, k: "p2" }];
        }
        if typ == "dist" && rr.len() == 2 && rr.first().is_some_and(|r| r.k == "L") && rr.get(1).is_some_and(|r| r.k != "L") {
            rr.reverse();
        }
        let given = text(d.get("name"));
        let mut name =
            given.filter(|g| expr::name_ok(g) && !expr::reserved(&g.to_lowercase()) && !taken.iter().any(|t| t == g)).map(str::to_string);
        if name.is_none() {
            name = Some(next_name(&params0, dim_prefix(typ), &taken));
        }
        let name = name.unwrap_or_default();
        taken.push(name.clone());
        if let Some(g) = given {
            dim_names.push((g.to_string(), name.clone()));
        }
        if let Some(full) = text(d.get("full")) {
            dim_names.push((full.to_string(), name.clone()));
        }
        plan.push(Plan {
            typ: typ.into(),
            refs: rr.iter().map(to_ref).collect(),
            value: d.get("value").and_then(Value::as_f64),
            name: Some(name),
        });
    }
    if lost > 0 {
        notes.push(tr.t("swsketch.load.lost", &[("n", lost.to_string()), ("kinds", lost_kinds.join(", "))]));
    }

    // build the constraints against the geometry (not undoable: this is opening a file)
    let mut cs: Vec<Con> = Vec::new();
    let mut vars: Vec<Value> = Vec::new();
    let mut links: Vec<Value> = Vec::new();
    let mut refused = 0usize;
    doc.solving = true;
    for p in &plan {
        if p.refs.iter().any(Option::is_none) {
            refused = refused.saturating_add(1);
            continue;
        }
        let refs: Vec<Ref> = p.refs.iter().flatten().map(|(e, k)| Ref { e: *e, k: k.clone() }).collect();
        let save = std::mem::replace(&mut doc.constraints, Arc::new(cs.clone()));
        let made = make_constraint(doc, tr, &p.typ, &refs, &MakeOpts { name: p.name.clone(), model: true, ..MakeOpts::default() });
        doc.constraints = save;
        let Ok(mut c) = made else {
            refused = refused.saturating_add(1);
            continue;
        };
        if is_dim(&c) {
            if let Some(v) = p.value.filter(|v| v.is_finite() && *v > 0.0) {
                c.set("value", json!(v));
            }
            let nm = c.name().unwrap_or("").to_string();
            vars.push(json!({ "name": nm, "expr": expr::format_number(cc_cad::js::round(c.value_num() * 1e9) / 1e9) }));
            links.push(json!({ "target": target_key(&c), "expr": nm }));
        }
        cs.push(c);
    }
    doc.solving = false;
    if refused > 0 {
        notes.push(tr.t("swsketch.load.refused", &[("n", refused.to_string())]));
    }

    // global variables, then equations on this sketch's dimensions
    let empty = Vec::new();
    let globals = exp.get("globals").and_then(Value::as_array).unwrap_or(&empty);
    let equations = exp.get("equations").and_then(Value::as_array).unwrap_or(&empty);
    let mut lost_eq = 0usize;
    for g in globals {
        let (Some(name), Some(src)) = (text(g.get("name")), text(g.get("expr"))) else {
            lost_eq = lost_eq.saturating_add(1);
            continue;
        };
        if let Some(why) = name_problem(tr, name, &vars) {
            lost_eq = lost_eq.saturating_add(1);
            notes.push(tr.t("swsketch.load.global_name", &[("name", slice16(name, 40)), ("why", why)]));
            continue;
        }
        let (s, unknown) = sw_to_ours(src, &dim_names, &sk.name);
        if unknown.is_some() || expr::parse(&s, None).is_err() {
            lost_eq = lost_eq.saturating_add(1);
            notes.push(match unknown {
                Some(u) => tr.t("swsketch.load.global_unknown", &[("name", name.into()), ("ref", u)]),
                None => tr.t("swsketch.load.global_unread", &[("name", name.into())]),
            });
            continue;
        }
        vars.push(json!({ "name": name, "expr": s, "note": "From SolidWorks" }));
    }
    for q in equations {
        let (Some(lhs0), Some(rhs)) = (text(q.get("lhs")), text(q.get("rhs"))) else {
            lost_eq = lost_eq.saturating_add(1);
            continue;
        };
        let lhs = lhs0.strip_prefix('"').unwrap_or(lhs0);
        let lhs = lhs.strip_suffix('"').unwrap_or(lhs);
        let find = |k: &str| dim_names.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone());
        let ours = find(lhs).or_else(|| if lhs.ends_with(&format!("@{}", sk.name)) { find(&before_at(lhs)) } else { None });
        let Some(ours) = ours else {
            if !globals.iter().any(|g| text(g.get("name")) == Some(lhs)) {
                lost_eq = lost_eq.saturating_add(1);
            }
            continue;
        };
        let (s, unknown) = sw_to_ours(rhs, &dim_names, &sk.name);
        let at = vars.iter().position(|v| text(v.get("name")) == Some(ours.as_str()));
        match at {
            Some(at) if unknown.is_none() && expr::parse(&s, None).is_ok() => {
                if let Some(o) = vars.get_mut(at).and_then(Value::as_object_mut) {
                    o.insert("expr".into(), Value::String(s));
                }
            }
            _ => {
                lost_eq = lost_eq.saturating_add(1);
                notes.push(tr.t("swsketch.load.eq_unread", &[("lhs", lhs.to_string()), ("name", ours)]));
            }
        }
    }
    if lost_eq > 0 {
        notes.push(tr.t("swsketch.load.lost_eq", &[("n", lost_eq.to_string())]));
    }
    let count = cs.len();
    doc.constraints = Arc::new(cs);
    let mut params = Map::new();
    params.insert("vars".into(), Value::Array(vars));
    params.insert("links".into(), Value::Array(links));
    doc.params = Value::Object(params);
    // resolve: equations drive the dimensions, the sketch solves (it should already agree)
    match solve_all(doc, tr, "OPEN") {
        Ok(s) if s.ok => {}
        Ok(s) => notes.push(tr.t("swsketch.load.unsolved", &[("why", s.error)])),
        Err(e) => notes.push(tr.t("swsketch.load.unsolved", &[("why", e.to_string())])),
    }
    doc.undo_stack.clear();
    doc.redo_stack.clear();
    doc.mark_saved();
    Ok(Loaded { sketch: sk.name.clone(), notes, read, constraints: count })
}

/// The message of a [`SwError`] in the catalog's words (`t(key, fills)`; a fill that is a message is rendered first).
pub fn message(e: &SwError, tr: &Catalog) -> String {
    let fills: Vec<(String, String)> = e
        .fills
        .iter()
        .map(|(k, f)| {
            (
                k.clone(),
                match f {
                    crate::swsketch_read::Fill::Text(s) => s.clone(),
                    crate::swsketch_read::Fill::Msg(m) => message(m, tr),
                },
            )
        })
        .collect();
    let vars: Vec<(&str, String)> = fills.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    tr.t(&e.key, &vars)
}
