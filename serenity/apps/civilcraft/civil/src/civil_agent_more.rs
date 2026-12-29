//! civil-agent.js (0.17.0), the parts beyond the five tools `civil_agent.rs` runs: the whole tool list as 0.17.0 defines it
//! ([`civil_tools`], definitions generated from the JS into `civil_agent_tools.json`), the run of `parcels_list`,
//! `surface_volume`, `profile_sample` and `points_add` (`moreTools`), and `civilRollback` (previews of the edit tools).
//!
//! Not here: the runs of `landxml_export` (stands on `landXmlOf` and the 0.17 `writeLandXml`, whose Rust writer is the 0.5 one),
//! `usd_export` (stands on usd-civilcraft.js), `project_save` and `dwg_export` (the app's own Save and DWG export: the host).

use serde_json::{Value, json};

use crate::geo::P3;
use crate::js::{self, arr, numf, truthy};
use crate::points::Pt;
use crate::project::{Project, Step};

/// `r6(v)`.
fn r6(v: Option<f64>) -> Value {
    match v {
        Some(v) if v.is_finite() => js::jnum(js::round(v * 1e6) / 1e6),
        _ => Value::Null,
    }
}
fn r6v(v: Option<&Value>) -> Value {
    match v {
        Some(Value::Number(n)) => r6(n.as_f64()),
        _ => Value::Null,
    }
}

/// `civilTools(app)` definitions as the JS lists them: the five tools, then `moreTools`. `has_select` (`app.select`) keeps
/// `points_select`; `has_save_project` (`app.saveProject`) adds `project_save`; `has_export_dwg` (`app.exportDwg`) adds `dwg_export`.
pub fn civil_tools(has_select: bool, has_save_project: bool, has_export_dwg: bool) -> Value {
    let all: Value = serde_json::from_str(include_str!("civil_agent_tools.json")).unwrap_or(Value::Null);
    let keep = |n: &str| match n {
        "points_select" => has_select,
        "project_save" => has_save_project,
        "dwg_export" => has_export_dwg,
        _ => true,
    };
    Value::Array(arr(Some(&all)).iter().filter(|d| keep(d.get("name").and_then(Value::as_str).unwrap_or(""))).cloned().collect())
}

/// What `civilRollback(app).begin()` takes: how deep the undo stack is, and the redo stack as it was.
#[derive(Clone, Debug)]
pub struct RollbackToken {
    pub depth: usize,
    pub redo: Vec<Step>,
}
/// `civilRollback(app).begin()`.
pub fn rollback_begin(p: &Project) -> RollbackToken {
    RollbackToken { depth: p.undo_stack.len(), redo: p.redo_stack.clone() }
}
/// `civilRollback(app).rollback(token)`: undo what a preview did (at most 50 steps), and put the redo stack back.
pub fn rollback(p: &mut Project, tok: &RollbackToken) {
    let mut n = 0;
    while p.undo_stack.len() > tok.depth && n < 50 {
        n += 1;
        p.undo();
    }
    p.redo_stack.clear();
    p.redo_stack.extend(tok.redo.iter().cloned());
}

fn shape(v: &Value, u: &crate::units::Unit) -> serde_json::Map<String, Value> {
    let g = |k: &str| numf(v.get(k));
    let mut m = serde_json::Map::new();
    m.insert("cut".into(), r6(Some(g("cut") / u.vol_per)));
    m.insert("fill".into(), r6(Some(g("fill") / u.vol_per)));
    m.insert("net".into(), r6(Some((g("fill") - g("cut")) / u.vol_per)));
    m.insert("unit".into(), json!(u.vol));
    m.insert("area".into(), r6(Some(g("area"))));
    m.insert("cell".into(), r6(Some(g("cell"))));
    m.insert("cells".into(), js::jnum(g("cells")));
    m
}
fn region_of(v: &Value) -> Vec<P3> {
    arr(Some(v)).iter().map(|q| P3 { x: numf(q.get("x")), y: numf(q.get("y")), z: 0.0 }).collect()
}

/// Run one of `moreTools`' tools that works on the project alone (None = not one of them).
pub fn run_more(name: &str, p: &mut Project, a: &Value) -> Option<Result<Value, String>> {
    Some(match name {
        "parcels_list" => Ok(parcels_list(p, a)),
        "surface_volume" => surface_volume(p, a),
        "profile_sample" => profile_sample(p, a),
        "points_add" => points_add(p, a),
        _ => return None,
    })
}

fn parcels_list(p: &Project, a: &Value) -> Value {
    let u = p.state.get("units").cloned().unwrap_or(Value::Null);
    let units = js::string_or_empty(Some(&u));
    let want = a.get("name").filter(|v| truthy(Some(v))).map(|v| js::lower(&js::to_js_string(v)));
    let list: Vec<&Value> = arr(p.state.get("parcels"))
        .iter()
        .filter(|x| want.as_ref().is_none_or(|w| js::lower(&js::string_of(x.get("name"))).contains(w.as_str())))
        .collect();
    let legal = a.get("legal").is_some_and(|v| truthy(Some(v)));
    let parcels: Vec<Value> = list
        .iter()
        .map(|x| {
            let parcel = crate::parcels::read_parcel(x);
            let area = crate::parcels::parcel_area(&parcel.pts);
            let corners: Vec<Value> = parcel
                .pts
                .iter()
                .map(|q| {
                    let mut m = serde_json::Map::new();
                    m.insert("x".into(), r6(Some(q.x)));
                    m.insert("y".into(), r6(Some(q.y)));
                    if let Some(b) = q.bulge() {
                        m.insert("b".into(), r6(Some(b)));
                    }
                    Value::Object(m)
                })
                .collect();
            let mut m = serde_json::Map::new();
            m.insert("id".into(), x.get("id").cloned().unwrap_or(Value::Null));
            m.insert("name".into(), x.get("name").cloned().unwrap_or(Value::Null));
            m.insert("corners".into(), Value::Array(corners));
            m.insert("area".into(), r6(Some(area)));
            m.insert("areaText".into(), json!(crate::parcels::area_words(area, &units)));
            m.insert("perimeter".into(), r6(Some(crate::parcels::perimeter(&parcel.pts))));
            if legal {
                m.insert("legal".into(), json!(crate::parcels::legal_description(&parcel, &units, None)));
            }
            Value::Object(m)
        })
        .collect();
    json!({ "units": u, "total": list.len(), "parcels": parcels })
}

fn surface_volume(p: &mut Project, a: &Value) -> Result<Value, String> {
    let eg = p.eg();
    let Some(es) = eg.surface.as_ref() else { return Err("The site has no existing-ground surface (no points with elevations).".into()) };
    let u = crate::units::unit_of(&js::string_or_empty(p.state.get("units")));
    let cell = a.get("cell").map_or(f64::NAN, |v| numf(Some(v)));
    let region: Option<Vec<Vec<P3>>> = a.get("region").filter(|v| truthy(Some(v))).map(|r| vec![region_of(r)]);
    let max_cells = 4e6;
    if let Some(d) = a.get("datum") {
        let datum = numf(Some(d));
        let v = crate::grading::grid_volume_over(
            es,
            es.bounds(),
            &|x, y| es.z_at(x, y).map(|_| datum),
            cell,
            region.as_deref(),
            None,
            None,
            max_cells,
        );
        let mut m = serde_json::Map::new();
        m.insert("between".into(), json!(format!("existing ground and elevation {}", js::to_js_string(d))));
        m.extend(shape(&crate::js::J::j(&v), u));
        return Ok(Value::Object(m));
    }
    let g = p.graded();
    let Some(gs) = g.surface.as_ref() else {
        return Err(
            "The site has no graded surface yet (no pads, corridors or design feature lines): give a datum to measure against a level."
                .into(),
        );
    };
    if let Some(r) = &region {
        let v = crate::grading::grid_volume(es, gs, cell, Some(r), None, max_cells);
        let mut m = serde_json::Map::new();
        m.insert("between".into(), json!("existing ground and graded surface"));
        m.extend(shape(&crate::js::J::j(&v), u));
        return Ok(Value::Object(m));
    }
    drop(g);
    drop(eg);
    let Some(v) = p.volumes(cell) else { return Err("Nothing is graded inside daylight lines yet.".into()) };
    let mut m = serde_json::Map::new();
    m.insert("between".into(), json!("existing ground and graded surface"));
    m.extend(shape(&v, u));
    let items: Vec<Value> = arr(v.get("items"))
        .iter()
        .map(|it| {
            let mut o = serde_json::Map::new();
            o.insert("id".into(), it.get("id").cloned().unwrap_or(Value::Null));
            o.insert("name".into(), it.get("name").cloned().unwrap_or(Value::Null));
            o.extend(shape(it, u));
            Value::Object(o)
        })
        .collect();
    m.insert("items".into(), Value::Array(items));
    Ok(Value::Object(m))
}

fn profile_sample(p: &mut Project, a: &Value) -> Result<Value, String> {
    let r = crate::civil_agent::find_al(p, a.get("alignment"))?;
    let al = p.alignment(&r);
    let rname = js::string_of(r.get("name"));
    if !al.ok() {
        let why = al.errors.first().cloned().unwrap_or_else(|| "it needs at least two PIs".into());
        return Err(format!("Alignment \"{rname}\" cannot be built: {why}."));
    }
    let eg = p.eg();
    let g = p.graded();
    let prof = if arr(r.get("pvis")).len() >= 2 { Some(p.design_profile(&r)) } else { None };
    let Some(es) = eg.surface.as_ref() else { return Err("The site has no existing-ground surface to sample.".into()) };
    let step = a.get("step").map_or(f64::NAN, |v| numf(Some(v)));
    let from = a.get("from").map(|v| numf(Some(v)));
    let to = a.get("to").map(|v| numf(Some(v)));
    let mut rows: Vec<crate::profile::StaZ> = crate::profile::sample_surface(Some(es), &al, step)
        .into_iter()
        .filter(|q| from.is_none_or(|f| q.sta >= f - 1e-9) && to.is_none_or(|t| q.sta <= t + 1e-9))
        .collect();
    let truncated = rows.len() > 2000;
    rows.truncate(2000);
    let units = js::string_or_empty(p.state.get("units"));
    let out: Vec<Value> = rows
        .iter()
        .map(|q| {
            let pt = al.point_at(q.sta);
            let mut m = serde_json::Map::new();
            m.insert("station".into(), r6(Some(q.sta)));
            m.insert("stationText".into(), json!(crate::units::format_station(q.sta, &units, None)));
            m.insert("ground".into(), r6(q.z));
            if let Some(pr) = prof.as_ref().filter(|pr| pr.ok()) {
                m.insert("design".into(), r6(pr.elevation_at(q.sta)));
            }
            if let Some(gs) = g.surface.as_ref() {
                m.insert("graded".into(), r6(pt.as_ref().and_then(|pt| gs.z_at(pt.x, pt.y))));
            }
            Value::Object(m)
        })
        .collect();
    Ok(
        json!({ "alignment": r.get("name").cloned().unwrap_or(Value::Null), "start": r6(Some(al.start)), "end": r6(Some(al.end)), "units": p.state.get("units").cloned().unwrap_or(Value::Null), "truncated": truncated, "rows": out }),
    )
}

fn points_add(p: &mut Project, a: &Value) -> Result<Value, String> {
    let mut used: std::collections::HashSet<String> = p.points.iter().map(|q| q.n.clone()).collect();
    let mut next = p.points.iter().map(|q| js::str_to_number(&q.n)).filter(|n| js::is_integer(*n)).fold(0.0_f64, f64::max) + 1.0;
    let mut add: Vec<Pt> = Vec::new();
    for q in arr(a.get("points")) {
        let n = match q.get("n") {
            Some(v) => js::trim(&js::to_js_string(v)).to_string(),
            None => {
                while used.contains(&js::num_to_string(next)) {
                    next += 1.0;
                }
                let s = js::num_to_string(next);
                next += 1.0;
                s
            }
        };
        if used.contains(&n) {
            return Err(format!("Point number {n} is already used. Nothing was added."));
        }
        used.insert(n.clone());
        let (x, y) = (numf(q.get("x")), numf(q.get("y")));
        let z = q.get("z").filter(|v| !v.is_null());
        if x.abs() > 1e9 || y.abs() > 1e9 || z.is_some_and(|z| numf(Some(z)).abs() > 1e6) {
            return Err(format!("Point {n} is too far out to be a coordinate. Nothing was added."));
        }
        let d = js::string_or_empty(q.get("d").filter(|v| truthy(Some(v))))
            .chars()
            .map(|c| if (c as u32) < 0x20 { ' ' } else { c })
            .collect::<String>();
        add.push(Pt { n, x, y, z: z.map(|z| numf(Some(z))), d, blk: None });
    }
    let names: Vec<Value> = add.iter().map(|q| json!(q.n)).collect();
    p.edit_points("Assistant: add points", &mut |mut pts, _| {
        pts.extend(add.iter().cloned());
        Some(pts)
    });
    Ok(json!({ "added": names, "total": p.points.len(), "undo": "Assistant: add points" }))
}
