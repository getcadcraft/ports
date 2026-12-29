//! sitelink-civil.js (0.17.0): CivilCraft's side of the site link to BimCraft: the link record kept in the project file, BimCraft's
//! outlines read back in project units, a change from BimCraft turned into project units, and the pad or parcel made from an outline.
//!
//! Not here: the package side (`groundObject`, `wallObjects`, `roadObjects`, `lotObjects`, `objectsOf`, `packageFromProject`): it
//! writes the cc-sitelink package (`sitelink.js`: mesh encoding, object hashes, `makePackage`), which has no copy in this crate, and
//! reads the graded pads, the corridor model and the parking layout through the project. The units here are 'm' or 'ft'.

use crate::geo::P3;
use crate::js;
use crate::project::Project;
use serde_json::{Map, Value, json};

/// `isLinkId(s)`: 8 to 64 of A-Z a-z 0-9 _ -.
pub fn is_link_id(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str)
        .is_some_and(|s| (8..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
}
/// `isObjectId(s)`: ground, site, or kind:name.
pub fn is_object_id(s: &str) -> bool {
    if s.len() > 140 {
        return false;
    }
    if s == "ground" || s == "site" {
        return true;
    }
    let Some((kind, rest)) = s.split_once(':') else { return false };
    ["wall", "road", "kerb", "lot", "fence", "bldg", "region"].contains(&kind)
        && (1..=120).contains(&rest.len())
        && rest.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$' | b'.' | b':' | b'-'))
}
fn fin(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}
fn txt(v: Option<&Value>, n: usize) -> String {
    js::slice16(&js::strip_controls(&js::string_or_empty(v), " "), n)
}

/// `cleanSiteLink(raw)`: the project file's `siteLink` (untrusted).
pub fn clean_site_link(raw: &Value) -> Option<Value> {
    if !raw.is_object() || !is_link_id(raw.get("link")) {
        return None;
    }
    let o = raw.get("origin");
    let origin = match (o.and_then(|o| fin(o.get("x"))), o.and_then(|o| fin(o.get("y"))), o.and_then(|o| fin(o.get("z")))) {
        (Some(x), Some(y), Some(z)) => json!({ "x": x, "y": y, "z": z }),
        _ => json!({ "x": 0, "y": 0, "z": 0 }),
    };
    Some(json!({ "link": raw["link"], "origin": origin, "bim": { "name": txt(raw.get("bim").and_then(|b| b.get("name")), 120) } }))
}

/// `chooseOrigin(project)`: the ground's lower-left corner and mean level, in whole project units (`pts` = the surface's points,
/// none when there is no surface).
pub fn choose_origin(pts: Option<&[P3]>) -> (f64, f64, f64) {
    let Some(pts) = pts else { return (0.0, 0.0, 0.0) };
    let (mut x0, mut y0, mut zs) = (f64::INFINITY, f64::INFINITY, 0.0);
    for p in pts {
        x0 = js::min(x0, p.x);
        y0 = js::min(y0, p.y);
        zs += p.z;
    }
    let z = if pts.is_empty() { 0.0 } else { js::round(zs / pts.len() as f64) };
    (x0.floor(), y0.floor(), z)
}

fn unit_k(u: &str) -> Option<f64> {
    match u {
        "m" => Some(1.0),
        "ft" => Some(0.3048),
        _ => None,
    }
}
/// `kTo(from, to)`: the factor from one package unit to another (NaN for a unit that is not one).
pub fn k_to(from: &str, to: &str) -> f64 {
    match (unit_k(from), unit_k(to)) {
        (Some(a), Some(b)) => a / b,
        _ => f64::NAN,
    }
}
fn nz(v: Option<&Value>) -> f64 {
    js::number(v)
}

/// `refsFromPackage(pkg, projectUnits)`: BimCraft's package → reference outlines in project units and absolute project coordinates.
pub fn refs_from_package(pkg: &Value, project_units: &str) -> Vec<Value> {
    let f = k_to(pkg.get("units").and_then(Value::as_str).unwrap_or(""), if project_units == "m" { "m" } else { "ft" });
    let o = pkg.get("origin").cloned().unwrap_or(Value::Null);
    let mut out = Vec::new();
    for obj in js::arr(pkg.get("objects")) {
        let kind = obj.get("kind").and_then(Value::as_str).unwrap_or("");
        if !["bldg", "site", "region"].contains(&kind) {
            continue;
        }
        let d = obj.get("data").cloned().unwrap_or(Value::Null);
        let name = [d.get("name"), obj.get("name"), obj.get("id")]
            .into_iter()
            .flatten()
            .find(|v| js::truthy(Some(v)))
            .cloned()
            .unwrap_or(Value::Null);
        let ring: Vec<Value> = js::arr(d.get("ring"))
            .iter()
            .map(|p| json!({ "x": js::jnum(nz(o.get("x")) + nz(p.get(0)) * f), "y": js::jnum(nz(o.get("y")) + nz(p.get(1)) * f) }))
            .collect();
        let kind_of = if js::truthy(d.get("kind")) { d["kind"].clone() } else { json!("") };
        out.push(json!({
            "id": obj.get("id"), "kind": kind, "name": name, "ring": ring,
            "z": if kind == "bldg" { js::jnum(nz(o.get("z")) + nz(d.get("z")) * f) } else { Value::Null },
            "kindOf": kind_of, "depth": js::jnum(js::number_or0(d.get("depth")) * f), "hash": obj.get("hash"),
        }));
    }
    out
}

/// `changeToProject(change, link, projectUnits)`: a change from BimCraft (package units, relative to the link's origin) → project
/// units and absolute coordinates.
pub fn change_to_project(change: &Value, link: &Value, project_units: &str) -> Value {
    let u = if project_units == "m" { "m" } else { "ft" };
    let from = link.get("units").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(u);
    let f = k_to(from, u);
    let o = link.get("origin").cloned().unwrap_or(Value::Null);
    let mut set = Map::new();
    for (k, v) in change.get("set").and_then(Value::as_object).into_iter().flatten() {
        let nv = match k.as_str() {
            "boundary" => Value::Array(
                js::arr(Some(v))
                    .iter()
                    .map(|p| json!([js::jnum(nz(o.get("x")) + nz(p.get(0)) * f), js::jnum(nz(o.get("y")) + nz(p.get(1)) * f)]))
                    .collect(),
            ),
            "topA" | "topB" => js::jnum(nz(o.get("z")) + nz(Some(v)) * f),
            "thickness" | "stallW" | "stallL" | "aisleW" => js::jnum(nz(Some(v)) * f),
            _ => v.clone(),
        };
        set.insert(k.clone(), nv);
    }
    let mut out = change.as_object().cloned().unwrap_or_default();
    out.insert("set".into(), Value::Object(set));
    out.insert("units".into(), json!(u));
    Value::Object(out)
}

/// `applyIncoming(project, changes, link, apply)`: each change through `apply(change in project units) → { ok, problems }` (the lot
/// editor's applyChange); an `Err` is what the JS catches: its code or message goes back as the problem. → the replies that go back
/// in the next package.
pub fn apply_incoming(
    project_units: &str,
    changes: &[Value],
    link: &Value,
    apply: &mut dyn FnMut(&Value) -> Result<Value, String>,
) -> Vec<Value> {
    changes
        .iter()
        .map(|ch| {
            let r = match apply(&change_to_project(ch, link, project_units)) {
                Ok(r) => r,
                Err(e) => json!({ "ok": false, "problems": [e] }),
            };
            let problems = if js::truthy(r.get("problems")) { r["problems"].clone() } else { json!([]) };
            json!({ "id": ch.get("id"), "ok": js::truthy(r.get("ok")), "problems": problems })
        })
        .collect()
}

/// `padFromRef(project, ref)`: a pad outline from a BimCraft building / site outline (one undo step). `ground(x, y)` is the existing
/// ground's level, used when the outline has no level of its own. → the pad's id.
pub fn pad_from_ref(project: &mut Project, r: &Value, ground: &dyn Fn(f64, f64) -> Option<f64>) -> String {
    let id = project.next_id("p");
    let n = js::arr(project.state.get("pads")).len() + 1;
    let first = js::arr(r.get("ring")).first().cloned().unwrap_or(Value::Null);
    let z = fin(r.get("z")).or_else(|| ground(nz(first.get("x")), nz(first.get("y")))).unwrap_or(0.0);
    let name = if js::truthy(r.get("name")) { r["name"].clone() } else { json!(format!("Pad {n}")) };
    let pts: Vec<Value> = js::arr(r.get("ring")).iter().map(|p| json!({ "x": p.get("x"), "y": p.get("y") })).collect();
    let pad = json!({ "id": id, "name": name, "pts": pts, "z": js::str_to_number(&js::to_fixed(z, 1)), "cut": 2, "fill": 3 });
    project.change("Pad from the site link", &mut |st| {
        if let Some(a) = st.get_mut("pads").and_then(Value::as_array_mut) {
            a.push(pad.clone());
        }
    });
    id
}
/// `parcelFromRef(project, ref)`: a parcel from a BimCraft site outline (one undo step). → the parcel's id.
pub fn parcel_from_ref(project: &mut Project, r: &Value) -> String {
    let id = project.next_id("r");
    let name = if js::truthy(r.get("name")) { r["name"].clone() } else { json!("Site") };
    let pts: Vec<Value> = js::arr(r.get("ring")).iter().map(|p| json!({ "x": p.get("x"), "y": p.get("y") })).collect();
    let parcel = json!({ "id": id, "name": name, "pts": pts });
    project.change("Parcel from the site link", &mut |st| {
        if !js::truthy(st.get("parcels")) {
            st["parcels"] = json!([]);
        }
        if let Some(a) = st.get_mut("parcels").and_then(Value::as_array_mut) {
            a.push(parcel.clone());
        }
    });
    id
}

/// `cleanSiteRefs(list, units)`: the project file's `siteRefs` (untrusted): BimCraft's outlines kept with the project.
pub fn clean_site_refs(list: &Value) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for r in js::arr(Some(list)).iter().take(200) {
        let id = js::string_of(r.get("id"));
        let kind = r.get("kind").and_then(Value::as_str).unwrap_or("");
        if !r.is_object() || !is_object_id(&id) || out.iter().any(|o| o["id"] == r["id"]) || !["bldg", "site", "region"].contains(&kind) {
            continue;
        }
        let ring: Vec<Value> = js::arr(r.get("ring"))
            .iter()
            .take(4000)
            .filter_map(|p| Some(json!({ "x": fin(p.get("x"))?, "y": fin(p.get("y"))? })))
            .collect();
        if ring.len() < 3 {
            continue;
        }
        out.push(json!({ "id": r["id"], "kind": kind, "name": txt(r.get("name"), 120), "ring": ring, "z": fin(r.get("z")).map_or(Value::Null, |z| json!(z)),
            "kindOf": txt(r.get("kindOf"), 30), "depth": fin(r.get("depth")).unwrap_or(0.0), "hash": txt(r.get("hash"), 32) }));
    }
    out
}
