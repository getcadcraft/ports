//! purlin.js of DetailCraft 0.17.0 against the JS run under node: `buildPurlinCleat` (the plate, holes, bolts, weld, notes and info of a cleat for a
//! tube or a channel over a beam: level and sloped, either side, through one wall or both, slotted, refused cases) and `purlinCrossings` for the same
//! members. Oracle data: tests/data/purlin_cleat_017_oracle.json, made with
//! `DC_APP=<DetailCraft 0.17.0 app folder> node --import ./reg.mjs o_purlin.mjs purlin_cleat_017_oracle.json` (reg.mjs replaces the app's i18n
//! module by an echo of the key and its fills, `key#[["name","value"]]`). Numbers to 1e-9. The Rust `t` fills a catalog text where the older catalogs have
//! the key (the 0.17 catalog is not consulted by `t`): a note is compared as the key when the catalog lacks it, and otherwise as the catalog text's
//! start with every fill of the JS in it.

mod common;
use cc_detail::conn_build::build_purlin_cleat;
use cc_detail::connections::{Draft, Drafts, Made};
use cc_detail::geom::{frame, voff_for};
use cc_detail::profiles::get_profile_str;
use cc_detail::state::{Conn, Mem};
use common::deq;
use serde_json::{Value, json};

fn drafts(members: &[Value]) -> Drafts {
    let mut d = Drafts::default();
    for m in members {
        let mem = Mem::from_value(m);
        let profile = get_profile_str(&mem.profile, &[]).expect("profile");
        let f = frame(mem.start, mem.end, mem.rotation);
        let voff = voff_for(&mem.position, profile.depth);
        d.insert(Draft {
            m: mem,
            profile,
            frame: f,
            voff,
            setback: [0.0, 0.0],
            plane: [None, None],
            bevels: [None, None],
            cuts: Vec::new(),
        });
    }
    d
}
fn made_json(m: &Made) -> Value {
    json!({
        "plates": m.plates.iter().map(|p| json!({ "key": p.key, "role": p.role, "profileName": p.profile_name, "material": p.material, "start": p.start, "end": p.end, "rotation": p.rotation, "attachTo": p.attach_to })).collect::<Vec<_>>(),
        "holes": m.holes.iter().map(|h| {
            let mut o = json!({ "target": h.target, "world": h.world, "face": h.face, "d": h.d });
            if let Some((run, dir)) = h.slot { o["slot"] = json!({ "run": run, "dir": dir }); }
            if let Some(w) = h.wall { o["wall"] = json!(w); }
            o
        }).collect::<Vec<_>>(),
        "bolts": m.bolts.iter().map(|b| json!({ "conn": b.conn, "d": b.d, "length": b.length, "grip": b.grip, "grade": b.grade, "head": b.head, "axis": b.axis, "kind": b.kind })).collect::<Vec<_>>(),
        "welds": m.welds.iter().map(|w| json!({ "conn": w.conn, "kind": w.kind, "size": w.size, "between": w.between, "length": w.length, "where": w.r#where })).collect::<Vec<_>>(),
        "info": m.info,
    })
}
/// A note as the JS told it (`key#[["name","value"],…]`) against the Rust text: the key itself when the catalogs lack it, else the catalog text's
/// start and each fill of the JS in it.
fn same_note(rust: &str, told: &str) -> bool {
    let (key, fills) = match told.split_once('#') {
        Some((k, f)) => (k, serde_json::from_str::<Vec<Vec<String>>>(f).unwrap_or_default()),
        None => (told, Vec::new()),
    };
    let catalog = cc_detail::i18n::t(key, &[]);
    if catalog == key {
        return rust == key;
    }
    rust.starts_with(catalog.split('{').next().unwrap_or("")) && fills.iter().all(|f| f.get(1).is_some_and(|v| rust.contains(v.as_str())))
}

#[test]
fn purlin_cleats_as_the_js_builds_them() {
    let all: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/purlin_cleat_017_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(all.len(), 24);
    let (mut built, mut refused, mut walled, mut slotted) = (0, 0, 0, 0);
    for c in &all {
        let name = c["name"].as_str().unwrap_or("");
        let members: Vec<Value> = c["members"].as_array().cloned().unwrap_or_default();
        let ds = drafts(&members);
        let conn = Conn::from_json(
            &json!({ "id": c["conn"]["id"], "type": "purlin", "support": c["conn"]["support"], "purlin": c["conn"]["purlin"], "params": c["conn"]["params"] }),
        );
        let purlin = c["conn"]["purlin"].as_str().unwrap_or("");
        let made = build_purlin_cleat(&conn, purlin, &ds);
        let want = &c["made"];
        let want_problems: Vec<&str> =
            want["problems"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        assert_eq!(made.problems.len(), want_problems.len(), "{name}: {:?} vs {want_problems:?}", made.problems);
        for (g, w) in made.problems.iter().zip(&want_problems) {
            assert!(same_note(g, w), "{name}: {g} vs {w}");
        }
        if want["plates"].is_null() {
            assert!(!made.built, "{name}: refused");
            refused += 1;
            continue;
        }
        assert!(made.built, "{name}: built");
        built += 1;
        let got = made_json(&made);
        let mut w = want.clone();
        if let Some(o) = w.as_object_mut() {
            o.remove("problems");
            o.remove("setbacks");
        }
        // the plate's `position` is always the middle
        if let Some(ps) = w["plates"].as_array_mut() {
            for p in ps {
                if let Some(o) = p.as_object_mut() {
                    o.remove("position");
                }
            }
        }
        deq(&got, &w, name);
        walled += made.holes.iter().filter(|h| h.wall.is_some()).count();
        slotted += made.holes.iter().filter(|h| h.slot.is_some()).count();
    }
    assert!(built >= 14 && refused >= 5 && walled > 0 && slotted > 0, "{built} {refused} {walled} {slotted}");
}

#[test]
fn purlin_crossings_as_the_js_finds_them() {
    let all: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/purlin_cleat_017_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    for c in &all {
        let name = c["name"].as_str().unwrap_or("");
        let ms: Vec<Mem> = c["members"].as_array().map(|a| a.iter().map(Mem::from_value).collect()).unwrap_or_default();
        let got = cc_detail::purlin::purlin_crossings(&ms, &[], None);
        let want = c["crossings"].as_array().cloned().unwrap_or_default();
        assert_eq!(got.len(), want.len(), "{name}");
        for (g, w) in got.iter().zip(&want) {
            assert_eq!(
                (g.purlin.as_str(), g.support.as_str()),
                (w["purlin"].as_str().unwrap_or(""), w["support"].as_str().unwrap_or("")),
                "{name}"
            );
            assert!((g.gap - w["gap"].as_f64().unwrap_or(f64::NAN)).abs() < 1e-9, "{name}");
        }
    }
}
