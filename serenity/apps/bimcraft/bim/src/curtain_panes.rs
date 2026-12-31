//! curtain-panes.js (BimCraft 0.17.0, MW.1634): a type for each pane of a curtain system. No DOM. A system may hold its own types
//! (`PaneTypes`: `[{ id, name, kind 'glass' | 'solid' | 'own', thickness (mm; 0 = the system's pane thickness), material }]`) and a list saying
//! which pane takes which (`Panes`: `[{ at: [u, v], type: a type id | 'empty' }]`). 'glass' and 'solid' are ready made. A pane without an
//! entry is the system's ordinary glass pane.
//!
//! `clean_pane_types` and `clean_pane_list` read untrusted text or a list; `all_types`, `glazed`, `panel_types` (which type each pane of a
//! layout takes) follow the JavaScript; `pane_at` and `rect_of` are the two helpers of curtain-infill.js they stand on. `glassPlates` reads the
//! IFC file and is in `curtain_panes_model.rs`.

use serde_json::{Map, Value as J};

use crate::js;
use crate::jsv::{self, jnum, jobj, jstr};

pub const PANE_TYPES_MAX: usize = 40;
pub const PANES_MAX: usize = 2000;
pub const PANE_THICK_MAX: f64 = 500.0;
/// The ObjectType of a solid pane's IfcPlate.
pub const SOLID_MARK: &str = "SOLID_PANEL";

/// `READY_TYPES`: the two types every system has.
pub fn ready_types() -> Vec<J> {
    ["glass", "solid"]
        .iter()
        .map(|k| {
            jobj(vec![
                ("id", jstr(k)),
                ("name", jstr("")),
                ("kind", jstr(k)),
                ("thickness", jnum(0.0)),
                ("material", jstr("")),
                ("ready", J::Bool(true)),
            ])
        })
        .collect()
}

/// `/^p[0-9]{1,4}$/`.
fn is_id(s: &str) -> bool {
    s.strip_prefix('p').is_some_and(|r| (1..=4).contains(&r.len()) && r.bytes().all(|c| c.is_ascii_digit()))
}

/// `listOf(value)`: a list, or the list in a text (nothing when it is too long or not JSON).
fn list_of(value: &J) -> Vec<J> {
    match value {
        J::String(s) => {
            if js::len16(s) > 400_000 {
                return Vec::new();
            }
            match jsv::parse(s) {
                Some(J::Array(a)) => a,
                _ => Vec::new(),
            }
        }
        J::Array(a) => a.clone(),
        _ => Vec::new(),
    }
}

/// `cleanPaneTypes(value)`: untrusted text or list to bounded types, unknown things dropped.
pub fn clean_pane_types(value: &J) -> Vec<J> {
    let mut out: Vec<J> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for e in list_of(value) {
        if out.len() >= PANE_TYPES_MAX {
            break;
        }
        let Some(J::String(id)) = jsv::get(&e, "id") else {
            continue;
        };
        if !is_id(id) || seen.contains(id) {
            continue;
        }
        let name = match jsv::get(&e, "name") {
            Some(J::String(n)) => js::slice16(js::trim(n), 60),
            _ => String::new(),
        };
        if name.is_empty() {
            continue;
        }
        seen.push(id.clone());
        let t = jsv::num(jsv::get(&e, "thickness"));
        let kind = match jsv::get(&e, "kind") {
            Some(J::String(k)) if k == "glass" || k == "own" => k.clone(),
            _ => "solid".to_string(),
        };
        let material = match jsv::get(&e, "material") {
            Some(J::String(m)) => js::slice16(js::trim(m), 100),
            _ => String::new(),
        };
        out.push(jobj(vec![
            ("id", jstr(id)),
            ("name", jstr(&name)),
            ("kind", jstr(&kind)),
            ("thickness", jnum(if t.is_finite() && t > 0.0 { js::min(PANE_THICK_MAX, t) } else { 0.0 })),
            ("material", jstr(&material)),
        ]));
    }
    out
}

/// `cleanPaneList(value)`: untrusted text or list to the entries `{ at: [u, v], type }`.
pub fn clean_pane_list(value: &J) -> Vec<J> {
    let mut out: Vec<J> = Vec::new();
    for e in list_of(value) {
        if out.len() >= PANES_MAX {
            break;
        }
        let (Some(J::Array(at)), Some(J::String(ty))) = (jsv::get(&e, "at"), jsv::get(&e, "type")) else {
            continue;
        };
        let pt = [at.first(), at.get(1)];
        let ok = pt.iter().all(|v| matches!(v, Some(J::Number(n)) if n.as_f64().is_some_and(|x| x.is_finite() && x.abs() < 1e7)));
        if !ok {
            continue;
        }
        if ty != "empty" && ty != "solid" && ty != "glass" && !is_id(ty) {
            continue;
        }
        out.push(jobj(vec![
            ("at", J::Array(vec![pt[0].cloned().unwrap_or(J::Null), pt[1].cloned().unwrap_or(J::Null)])),
            ("type", jstr(ty)),
        ]));
    }
    out
}

/// `allTypes(own)`: the two ready types, then the system's own.
pub fn all_types(own: &[J]) -> Vec<J> {
    let mut v = ready_types();
    v.extend(own.iter().cloned());
    v
}

/// `glazed(type)`: is it glass (no type = the ordinary pane: yes).
pub fn glazed(ty: Option<&J>) -> bool {
    match ty {
        None | Some(J::Null) => true,
        Some(t) => jsv::get(t, "kind") == Some(&jstr("glass")),
    }
}

fn centroid(poly: &[[f64; 2]]) -> [f64; 2] {
    let n = poly.len() as f64;
    [poly.iter().map(|p| p[0]).sum::<f64>() / n, poly.iter().map(|p| p[1]).sum::<f64>() / n]
}

fn pts(v: Option<&J>) -> Vec<[f64; 2]> {
    match v {
        Some(J::Array(a)) => a
            .iter()
            .map(|p| match p {
                J::Array(q) => [jsv::num(q.first()), jsv::num(q.get(1))],
                _ => [f64::NAN, f64::NAN],
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// `bounds(p)` of curtain-infill.js: `(u0, u1, v0, v1)`.
fn bounds(p: &[[f64; 2]]) -> (f64, f64, f64, f64) {
    let f = |g: fn(&[f64; 2]) -> f64, hi: bool| {
        p.iter().map(g).fold(if hi { f64::NEG_INFINITY } else { f64::INFINITY }, |a, b| if hi { js::max(a, b) } else { js::min(a, b) })
    };
    (f(|q| q[0], false), f(|q| q[0], true), f(|q| q[1], false), f(|q| q[1], true))
}

/// `rectOf(poly)` of curtain-infill.js: a polygon that is a rectangle square to the grid gives its bounds `(u0, u1, v0, v1)`, else None.
pub fn rect_of(poly: &[[f64; 2]]) -> Option<(f64, f64, f64, f64)> {
    if poly.len() < 3 {
        return None;
    }
    let b = bounds(poly);
    let mut a = 0.0;
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        a += p[0] * q[1] - q[0] * p[1];
    }
    let bx = (b.1 - b.0) * (b.3 - b.2);
    if bx > 0.0 && (a.abs() / 2.0 - bx).abs() <= js::max(1.0, bx * 1e-9) { Some(b) } else { None }
}

/// `paneAt(layout, at)` of curtain-infill.js: the index of the pane of the layout that holds the point, or None.
pub fn pane_at(layout: &J, at: [f64; 2]) -> Option<usize> {
    let [u, v] = at;
    let t = jsv::get(layout, "totals");
    let (u_max, v_max) = (jsv::num(jsv::get_o(t, "uMax")), jsv::num(jsv::get_o(t, "vMax")));
    let panels = match jsv::get(layout, "panels") {
        Some(J::Array(a)) => a,
        _ => return None,
    };
    panels.iter().position(|p| {
        let cell = pts(jsv::get(p, "cell"));
        let b = bounds(&cell);
        if !(u >= b.0 && (u < b.1 || (b.1 >= u_max - 1e-6 && u <= b.1)) && v >= b.2 && (v < b.3 || (b.3 >= v_max - 1e-6 && v <= b.3))) {
            return false;
        }
        // a cut cell (a gable): inside its outline, not only its bounds
        let mut inside = false;
        let n = cell.len();
        let mut j = n.wrapping_sub(1);
        for i in 0..n {
            let (a, c) = (cell[i], cell[j]);
            if (a[1] > v) != (c[1] > v) && u < (c[0] - a[0]) * (v - a[1]) / (c[1] - a[1]) + a[0] {
                inside = !inside;
            }
            j = i;
        }
        inside || rect_of(&cell).is_some()
    })
}

/// `panelTypes(c, layout, panels)`: per panel of `panels`, the type object, `{ id: 'empty', kind: 'empty' }`, or None (the ordinary pane).
/// `c` = `{ panes, paneTypes }`; `layout` is the uncut layout the entries' places are read in; `panels` may be the cut ones.
pub fn panel_types(c: &J, layout: &J, panels: &[J]) -> Vec<Option<J>> {
    let panes = match jsv::get(c, "panes") {
        Some(J::Array(a)) if !a.is_empty() => a,
        _ => return panels.iter().map(|_| None).collect(),
    };
    let own: Vec<J> = match jsv::get(c, "paneTypes") {
        Some(J::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let mut types: Map<String, J> = Map::new();
    for t in all_types(&own) {
        types.insert(jsv::sval(jsv::get(&t, "id")), t);
    }
    types.insert("empty".into(), jobj(vec![("id", jstr("empty")), ("name", jstr("")), ("kind", jstr("empty"))]));
    let mut by: Vec<(usize, J)> = Vec::new();
    for e in panes {
        let at = jsv::get(e, "at");
        let at = match at {
            Some(J::Array(a)) => [jsv::num(a.first()), jsv::num(a.get(1))],
            _ => continue,
        };
        if let Some(p) = pane_at(layout, at) {
            let ty = jsv::sval(jsv::get(e, "type"));
            if !by.iter().any(|x| x.0 == p) {
                if let Some(t) = types.get(&ty) {
                    by.push((p, t.clone()));
                }
            }
        }
    }
    panels
        .iter()
        .map(|q| {
            let g = pts(jsv::get(q, "glass"));
            let p = pane_at(layout, centroid(&g))?;
            by.iter().find(|x| x.0 == p).map(|x| x.1.clone())
        })
        .collect()
}
