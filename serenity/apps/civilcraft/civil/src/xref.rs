//! xref.js — external references between project files (0.16 FX.981). A file can reference surfaces and alignments of another
//! project file: they are read in place (a copy kept up to date from the source), can be snapped to, used as a corridor's alignment,
//! as the ground, as a volume surface and merged into a finish grade; they follow the source: [`check_sources`] says which changed,
//! [`refresh_file`] reads them again in ONE undo step. A "container" file holds only references ([`container_info`]).
//! It builds on corridor-objects.rs, ref_bundle.rs and extra_surfaces.rs: the same `ref` marks.

use crate::corridor_objects as co;
use crate::i18n::t17 as t;
use crate::js::{arr, string_of};
use crate::project::{Project, js_stringify};
use crate::ref_bundle::empty_file;
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::HashMap;

pub const MAX_FILES: usize = 40;

/// The fingerprint's mixing (`mix` of `tinSig` / `groundSig`): the sizes, then every corner and every face.
pub(crate) fn mix_tin(h: &mut u32, pts: &[Value], faces: &[Value]) {
    let mut mix = |v: f64| {
        let x = crate::js::round(v * 1e6);
        let lo = crate::js::int32(x) as i32;
        *h = ((*h as i32 ^ lo).wrapping_mul(16_777_619)) as u32;
        let hi = crate::js::int32((x / 4_294_967_296.0).floor()) as i32;
        *h = ((*h as i32 ^ hi).wrapping_mul(16_777_619)) as u32;
    };
    let num = |v: Option<&Value>| crate::js::numf(v);
    mix(pts.len() as f64);
    mix(faces.len() as f64);
    for q in pts {
        mix(num(q.get("x")));
        mix(num(q.get("y")));
        mix(num(q.get("z")));
    }
    for f in faces {
        let f = arr(Some(f));
        mix(num(f.first()));
        mix(num(f.get(1)));
        mix(num(f.get(2)));
    }
}

/// `tinSig(pts, faces)`: a fingerprint of a surface's triangles (sizes and corner values).
pub fn tin_sig(pts: &[Value], faces: &[Value]) -> String {
    let mut h: u32 = 2_166_136_261;
    mix_tin(&mut h, pts, faces);
    format!("{h:x}")
}

/// `surfacesOf(source)`: what a file offers: its ground, its extra surfaces, and its finish grade (the proposed surface its pads and
/// corridors make): `[{ name, pts, faces, role, kind: 'ground'|'extra'|'finish' }]`.
pub fn surfaces_of(source: &mut Project) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for mut g in co::ground_of_project(source) {
        let kind = if g.get("role").and_then(Value::as_str) == Some("ground") { "ground" } else { "extra" };
        g["kind"] = json!(kind);
        out.push(g);
    }
    let graded = source.graded();
    if let Some(s) = graded.surface.as_ref() {
        let (pts, faces) = s.to_faces();
        if pts.len() >= 3 && !faces.is_empty() {
            let base = match source.state.get("name") {
                Some(n) if crate::js::truthy(Some(n)) => crate::js::to_js_string(n),
                _ => t("xref.finish.base", &[]),
            };
            out.push(json!({
                "name": format!("{} — {}", crate::js::slice16(&base, 80), t("xref.finish", &[])),
                "pts": pts.iter().map(|p| json!({ "x": p.x, "y": p.y, "z": p.z })).collect::<Vec<_>>(),
                "faces": faces.iter().map(|f| json!([f[0], f[1], f[2]])).collect::<Vec<_>>(),
                "role": "extra", "kind": "finish" }));
        }
    }
    out
}

/// `listSource(source)`: `{ units, surfaces: [{ name, kind, nPts, nTris }], alignments: [{ id, name, pis, corridors }] }`.
pub fn list_source(source: &mut Project) -> Value {
    let surfaces: Vec<Value> = surfaces_of(source)
        .iter()
        .map(|g| json!({ "name": g.get("name"), "kind": g.get("kind"), "nPts": arr(g.get("pts")).len(), "nTris": arr(g.get("faces")).len() }))
        .collect();
    let s = &source.state;
    let cos = co::corridor_objects(s);
    let alignments: Vec<Value> = co::alignments_of(s)
        .iter()
        .map(|a| {
            let n = cos.iter().filter(|c| c.get("alignment") == a.get("id")).count();
            json!({ "id": a.get("id"), "name": a.get("name"), "pis": a.get("pis"), "corridors": n })
        })
        .collect();
    json!({ "units": s.get("units"), "surfaces": surfaces, "alignments": alignments })
}

/// `refItem(g, file, now)`.
pub fn ref_item(g: &Value, file: &str, now: &str) -> Value {
    let (pts, faces) = (arr(g.get("pts")), arr(g.get("faces")));
    json!({ "name": g.get("name"), "pts": g.get("pts"), "faces": g.get("faces"),
        "ref": { "file": file, "name": g.get("name"), "at": now, "role": g.get("role"), "sig": tin_sig(pts, faces) } })
}

fn now_of(opts: &Value) -> String {
    match opts.get("now") {
        Some(n) if crate::js::truthy(Some(n)) => crate::js::to_js_string(n),
        _ => crate::issues::iso_string(cc_clock::now_ms()),
    }
}
fn next_gen(seq: &Cell<f64>) -> impl Fn(&str) -> String + '_ {
    move |prefix: &str| {
        let s = seq.get();
        seq.set(s + 1.0);
        format!("{prefix}{}", crate::js::num_to_string(s))
    }
}
fn includes(list: Option<&Value>, s: &str) -> bool {
    arr(list).iter().any(|v| v.as_str() == Some(s))
}

/// `referenceFile(p, source, file, { surfaces: [name] | '*', alignments: [id] | '*', corridor, adoptUnits, now })`: ONE undo step;
/// `{ ok, why?, surfaces: n, alignments: [id], skipped: [name], unitsAdopted }`.
pub fn reference_file(p: &mut Project, source: &mut Project, file: &str, opts: &Value) -> Value {
    let now = now_of(opts);
    let other = source.state.clone();
    let f: String = crate::js::slice16(file, 200);
    if f.is_empty() {
        return json!({ "ok": false, "why": "nofile" });
    }
    if other.get("units") != p.state.get("units") && !empty_file(p) {
        return json!({ "ok": false, "why": "units", "units": other.get("units") });
    }
    let have: Vec<String> = arr(p.state.get("alignments"))
        .iter()
        .filter(|a| a.get("ref").and_then(|r| r.get("file")).and_then(Value::as_str) == Some(f.as_str()))
        .map(|a| string_of(a.get("ref").and_then(|r| r.get("name"))))
        .collect();
    let all_al = opts.get("alignments").and_then(Value::as_str) == Some("*");
    let alist: Vec<Value> =
        co::alignments_of(&other).into_iter().filter(|a| all_al || includes(opts.get("alignments"), &string_of(a.get("id")))).collect();
    let offered = surfaces_of(source);
    let all_sf = opts.get("surfaces").and_then(Value::as_str) == Some("*");
    let want: Vec<Value> =
        offered.iter().filter(|g| all_sf || includes(opts.get("surfaces"), &string_of(g.get("name")))).cloned().collect();
    let asked: Vec<Value> = match opts.get("surfaces") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let skipped: Vec<Value> = asked.iter().filter(|n| !offered.iter().any(|g| g.get("name") == Some(*n))).cloned().collect();
    let fresh: Vec<Value> = alist.iter().filter(|a| !have.contains(&string_of(a.get("name")))).cloned().collect();
    if want.is_empty() && fresh.is_empty() {
        return json!({ "ok": false, "why": if alist.is_empty() { "nothing" } else { "already" }, "skipped": skipped });
    }
    let adopt = crate::js::truthy(opts.get("adoptUnits")) && empty_file(p) && other.get("units") != p.state.get("units");
    let mut ids: Vec<String> = Vec::new();
    // the surfaces of this file already referenced and not asked for again stay: only the asked-for names are replaced
    let keep: Vec<Value> = arr(p.state.get("surfaces"))
        .iter()
        .filter(|m| m.get("ref").and_then(|r| r.get("file")).and_then(Value::as_str) == Some(f.as_str()))
        .filter(|m| !want.iter().any(|g| g.get("name") == m.get("name")))
        .filter_map(|m| {
            let tin = p.xtins.get(m.get("id")?.as_str()?)?;
            Some(json!({ "name": m.get("name"), "pts": tin.get("pts"), "faces": tin.get("faces"), "ref": m.get("ref") }))
        })
        .collect();
    let items: Vec<Value> = keep.into_iter().chain(want.iter().map(|g| ref_item(g, &f, &now))).collect();
    let seq = Cell::new(crate::js::number(p.state.get("seq")));
    let corridor = crate::js::truthy(opts.get("corridor"));
    let ground = !want.is_empty();
    {
        let mut run = |st: &mut Value| {
            if adopt && let Some(u) = other.get("units") {
                st["units"] = u.clone();
            }
            for a in &fresh {
                let aid = string_of(a.get("id"));
                let o = json!({ "corridor": corridor, "ground": ground });
                if let Some(id) = co::reference_alignment(st, &other, &aid, &f, &next_gen(&seq), &now, &o) {
                    ids.push(id);
                }
            }
            st["seq"] = crate::js::jnum(seq.get());
        };
        let label = t("xref.undo.add", &[]);
        if !items.is_empty() {
            p.replace_ref_surfaces(&label, &f, &items, Some(&mut run));
        } else {
            p.change_with(&label, &mut run, true);
        }
    }
    json!({ "ok": true, "surfaces": want.len(), "alignments": ids, "skipped": skipped, "unitsAdopted": if adopt { other.get("units").cloned().unwrap_or(Value::Null) } else { Value::Null } })
}

/// `refsOf(p)`: `[{ file, at, alignments: [{ id, name, corridor }], surfaces: [{ id, name, role, nPts, nTris }] }]` grouped by source file.
pub fn refs_of(p: &Project) -> Vec<Value> {
    let mut by: Vec<(String, String, Vec<Value>, Vec<Value>)> = Vec::new();
    let mut slot = |file: String, at: Option<&Value>, by: &mut Vec<(String, String, Vec<Value>, Vec<Value>)>| -> usize {
        let i = match by.iter().position(|e| e.0 == file) {
            Some(i) => i,
            None => {
                by.push((
                    file,
                    at.filter(|a| crate::js::truthy(Some(*a))).map(crate::js::to_js_string).unwrap_or_default(),
                    Vec::new(),
                    Vec::new(),
                ));
                by.len() - 1
            }
        };
        if let Some(a) = at.filter(|a| crate::js::truthy(Some(*a))) {
            let a = crate::js::to_js_string(a);
            if a > by[i].1 {
                by[i].1 = a;
            }
        }
        i
    };
    for a in arr(p.state.get("alignments")) {
        let Some(r) = a.get("ref").filter(|r| crate::js::truthy(Some(*r))) else { continue };
        let file = match r.get("file") {
            Some(f) if crate::js::truthy(Some(f)) => crate::js::to_js_string(f),
            _ => String::new(),
        };
        let i = slot(file, r.get("at"), &mut by);
        by[i].2.push(json!({ "id": a.get("id"), "name": a.get("name"), "corridor": crate::js::truthy(r.get("corridor")) }));
    }
    for m in p.extra_list() {
        let Some(r) = m.get("ref").filter(|r| crate::js::truthy(Some(*r))) else { continue };
        let file = match r.get("file") {
            Some(f) if crate::js::truthy(Some(f)) => crate::js::to_js_string(f),
            _ => String::new(),
        };
        let i = slot(file, r.get("at"), &mut by);
        by[i].3.push(
            json!({ "id": m.get("id"), "name": m.get("name"), "role": r.get("role"), "nPts": m.get("nPts"), "nTris": m.get("nTris") }),
        );
    }
    by.into_iter().take(MAX_FILES).map(|(file, at, al, sf)| json!({ "file": file, "at": at, "alignments": al, "surfaces": sf })).collect()
}

fn strip_ids(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.iter().filter(|(k, _)| k.as_str() != "id").map(|(k, x)| (k.clone(), strip_ids(x))).collect()),
        Value::Array(a) => Value::Array(a.iter().map(strip_ids).collect()),
        other => other.clone(),
    }
}
/// `corrSig(a)`: the corridors of an alignment without their ids (a copy gets ids of its own).
pub fn corr_sig(a: &Value) -> String {
    let corridors = match a.get("corridors") {
        Some(c) if crate::js::truthy(Some(c)) => c.clone(),
        _ => json!([]),
    };
    js_stringify(&strip_ids(&json!([a.get("corridor").cloned().unwrap_or(Value::Null), corridors])))
}

/// `checkSources(p, sources)`: does the source still match what was read? `sources` = file name → source project.
/// `[{ file, found, items: [{ kind, name, state: 'same'|'changed'|'missing' }] }]`.
pub fn check_sources(p: &Project, sources: &mut HashMap<String, Project>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for g in refs_of(p) {
        let file = string_of(g.get("file"));
        let Some(source) = sources.get_mut(&file) else {
            out.push(json!({ "file": file, "found": false, "items": [] }));
            continue;
        };
        let offered: Vec<Value> = surfaces_of(source);
        let mut items: Vec<Value> = Vec::new();
        for s in arr(g.get("surfaces")) {
            let name = string_of(s.get("name"));
            let m = arr(p.state.get("surfaces")).iter().find(|x| x.get("id") == s.get("id"));
            let Some(src) = offered.iter().find(|x| string_of(x.get("name")) == name) else {
                items.push(json!({ "kind": "surface", "name": s.get("name"), "state": "missing" }));
                continue;
            };
            let was = m.and_then(|m| m.get("ref")).and_then(|r| r.get("sig")).filter(|w| crate::js::truthy(Some(*w)));
            let tin = s.get("id").and_then(Value::as_str).and_then(|id| p.xtins.get(id));
            let now = tin_sig(arr(src.get("pts")), arr(src.get("faces")));
            let same = match was {
                Some(w) => crate::js::to_js_string(w) == now,
                None => tin.is_some_and(|t| tin_sig(arr(t.get("pts")), arr(t.get("faces"))) == now),
            };
            items.push(json!({ "kind": "surface", "name": s.get("name"), "state": if same { "same" } else { "changed" } }));
        }
        for a in arr(g.get("alignments")) {
            let mine = arr(p.state.get("alignments")).iter().find(|x| x.get("id") == a.get("id"));
            let src = mine.and_then(|m| co::source_of(m, &source.state));
            let (Some(mine), Some(src)) = (mine, src) else {
                items.push(json!({ "kind": "alignment", "name": a.get("name"), "state": "missing" }));
                continue;
            };
            let mut bare = mine.clone();
            if let Some(o) = bare.as_object_mut() {
                o.remove("ref");
            }
            let corridor = crate::js::truthy(mine.get("ref").and_then(|r| r.get("corridor")));
            let same = co::ordered_geometry(&bare) == co::ordered_geometry(&src) && (!corridor || corr_sig(mine) == corr_sig(&src));
            items.push(json!({ "kind": "alignment", "name": a.get("name"), "state": if same { "same" } else { "changed" } }));
        }
        out.push(json!({ "file": file, "found": true, "items": items }));
    }
    out
}

fn refs_sig(p: &Project, f: &str) -> String {
    let al: Vec<String> = arr(p.state.get("alignments"))
        .iter()
        .filter(|a| a.get("ref").and_then(|r| r.get("file")).and_then(Value::as_str) == Some(f))
        .map(co::ordered_geometry)
        .collect();
    let sf: Vec<String> = p
        .extra_list()
        .iter()
        .filter(|m| m.get("ref").and_then(|r| r.get("file")).and_then(Value::as_str) == Some(f))
        .map(|m| {
            let tin = m.get("id").and_then(Value::as_str).and_then(|id| p.xtins.get(id));
            format!("{}:{}", string_of(m.get("name")), tin.map_or(String::new(), |t| tin_sig(arr(t.get("pts")), arr(t.get("faces")))))
        })
        .collect();
    format!("{}#{}", al.join("|"), sf.join("|"))
}

/// `refreshFile(p, source, file, { now })`: ONE undo step; names no longer in the source stay as they were.
/// `{ ok, why?, changed, alignments: n, surfaces: n, missing: [name] }`.
pub fn refresh_file(p: &mut Project, source: &mut Project, file: &str, opts: &Value) -> Value {
    let now = now_of(opts);
    let other = source.state.clone();
    let f = file.to_string();
    let aligns: Vec<Value> = arr(p.state.get("alignments"))
        .iter()
        .filter(|a| a.get("ref").and_then(|r| r.get("file")).and_then(Value::as_str) == Some(f.as_str()))
        .cloned()
        .collect();
    let mine: Vec<Value> = p
        .extra_list()
        .into_iter()
        .filter(|m| m.get("ref").and_then(|r| r.get("file")).and_then(Value::as_str) == Some(f.as_str()))
        .collect();
    if aligns.is_empty() && mine.is_empty() {
        return json!({ "ok": false, "why": "none" });
    }
    let offered = surfaces_of(source);
    let mut missing: Vec<String> = Vec::new();
    let mut items: Vec<Value> = Vec::new();
    for m in &mine {
        let name = string_of(m.get("name"));
        let tin = m.get("id").and_then(Value::as_str).and_then(|id| p.xtins.get(id));
        match offered.iter().find(|x| string_of(x.get("name")) == name) {
            None => {
                missing.push(name);
                if let Some(t) = tin {
                    items.push(json!({ "name": m.get("name"), "pts": t.get("pts"), "faces": t.get("faces"), "ref": m.get("ref") }));
                }
            }
            Some(src) => items.push(ref_item(src, &f, &now)),
        }
    }
    let before = refs_sig(p, &f);
    let mut n_al = 0usize;
    let seq = Cell::new(crate::js::number(p.state.get("seq")));
    {
        let mut run = |st: &mut Value| {
            for a in &aligns {
                let aid = string_of(a.get("id"));
                let r = co::reload_reference(st, &aid, &other, &now, Some(&next_gen(&seq)));
                if r.get("ok").and_then(Value::as_bool) == Some(true) {
                    n_al += 1;
                } else {
                    missing.push(string_of(a.get("ref").and_then(|r| r.get("name"))));
                }
            }
            st["seq"] = crate::js::jnum(seq.get());
        };
        let label = t("xref.undo.refresh", &[]);
        if !items.is_empty() {
            p.replace_ref_surfaces(&label, &f, &items, Some(&mut run));
        } else {
            p.change_with(&label, &mut run, true);
        }
    }
    let lost = missing.iter().filter(|n| mine.iter().any(|m| string_of(m.get("name")) == **n)).count();
    json!({ "ok": true, "changed": before != refs_sig(p, &f), "alignments": n_al, "surfaces": items.len() as i64 - lost as i64, "missing": missing })
}

/// `unreference(p, file)`: the file's references taken out (one undo step) → the number removed.
pub fn unreference(p: &mut Project, file: &str) -> usize {
    let f = file.to_string();
    let ids: Vec<String> = arr(p.state.get("alignments"))
        .iter()
        .filter(|a| a.get("ref").and_then(|r| r.get("file")).and_then(Value::as_str) == Some(f.as_str()))
        .map(|a| string_of(a.get("id")))
        .collect();
    let sids =
        p.extra_list().iter().filter(|m| m.get("ref").and_then(|r| r.get("file")).and_then(Value::as_str) == Some(f.as_str())).count();
    if ids.is_empty() && sids == 0 {
        return 0;
    }
    let n = ids.len() + sids;
    let mut run = |st: &mut Value| {
        if let Some(a) = st.get_mut("alignments").and_then(Value::as_array_mut) {
            a.retain(|x| !ids.contains(&string_of(x.get("id"))));
        }
    };
    p.replace_ref_surfaces(&t("xref.undo.remove", &[]), &f, &[], Some(&mut run));
    n
}

/// `emptyFileIgnoringRefs(p)`: a file with nothing of its own (the references do not count).
pub fn empty_file_ignoring_refs(p: &Project) -> bool {
    let s = &p.state;
    let surface = s.get("surface");
    let has = |v: Option<&Value>| v.is_some_and(|x| crate::js::truthy(Some(x)));
    p.points.is_empty()
        && !has(surface.and_then(|x| x.get("tin")))
        && !p.extra_list().iter().any(|m| !has(m.get("ref")))
        && !arr(s.get("alignments")).iter().any(|a| !has(a.get("ref")))
        && arr(s.get("pads")).is_empty()
        && arr(s.get("features")).is_empty()
        && arr(s.get("parcels")).is_empty()
        && !has(s.get("network"))
        && arr(surface.and_then(|x| x.get("breaklines"))).is_empty()
}

/// `containerInfo(p)`: `{ container, files, own }`; a container has references and nothing of its own.
pub fn container_info(p: &Project) -> Value {
    let refs = refs_of(p);
    let own = !empty_file_ignoring_refs(p);
    json!({ "container": !refs.is_empty() && !own, "files": refs.len(), "own": own })
}
