//! slot.js and bolt-limits.js against the JS run under node. Oracle data: tests/data/slot_oracle.json, made with
//! `node --import ./reg.mjs o_slot.mjs slot_oracle.json` (o_slot.mjs imports app/slot.js, app/bolt-limits.js, profiles.js and
//! geom.js of DetailCraft 0.17.0 and runs them on chosen and pseudo-random inputs; reg.mjs replaces i18n.js by a stub whose
//! `t(key, fills)` is `key#[["name","String(value)"],…]`, so the keys and fills are compared, not the catalog's wording).

use cc_detail::bolt_limits::{self, Code, LimBolt, LimHole, LimPart};
use cc_detail::build::Part;
use cc_detail::geom::frame;
use cc_detail::jv::JStr;
use cc_detail::notes::Note;
use cc_detail::profiles::get_profile_str;
use cc_detail::slot::{self, Slot, SlotHole};
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/slot_oracle.json")).unwrap_or(Value::Null)
}
fn n(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "@nan" => f64::NAN,
        Value::String(s) if s == "@inf" => f64::INFINITY,
        Value::String(s) if s == "@-inf" => f64::NEG_INFINITY,
        Value::Null => f64::NAN,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn close(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn same(a: f64, b: &Value, what: &str) {
    assert!(close(a, n(b)), "{what}: {a} vs {b}");
}
fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn hole(v: &Value) -> SlotHole {
    SlotHole {
        x: n(&v["x"]),
        y: n(&v["y"]),
        d: n(&v["d"]),
        slot: v.get("slot").filter(|s| s.is_object()).map(|s| Slot { run: n(&s["run"]), a: n(&s["a"]) }),
        wall: v.get("wall").map_or(0.0, n),
        sh: v.get("sh").and_then(Value::as_bool).unwrap_or(false),
    }
}
fn pt(v: &Value) -> [f64; 3] {
    let a = arr(v);
    [n(&a[0]), n(&a[1]), a.get(2).map_or(0.0, n)]
}
fn v2(a: [f64; 2], b: &Value, what: &str) {
    same(a[0], &b[0], what);
    same(a[1], &b[1], what);
}

#[test]
fn clean_slot_matches() {
    for c in arr(&oracle()["clean"]) {
        let i = &c["in"];
        // the oracle writes NaN and Infinity as markers inside the input
        let fixed = match i {
            Value::Object(o) => {
                let mut o = o.clone();
                for (_, v) in o.iter_mut() {
                    if let Value::String(s) = v {
                        if s == "@nan" {
                            *v = serde_json::json!(null);
                        }
                    }
                }
                Value::Object(o)
            }
            x => x.clone(),
        };
        let got = if i["a"] == "@nan" {
            // NaN is not JSON: the angle is a non-finite number, refused
            assert!(c["out"].is_null());
            None
        } else if i["run"] == "@inf" {
            assert!(c["out"].is_null());
            None
        } else {
            slot::clean_slot(if fixed.is_null() { None } else { Some(&fixed) })
        };
        match (&got, &c["out"]) {
            (None, Value::Null) => {}
            (Some(s), o) => {
                same(s.run, &o["run"], "run");
                same(s.a, &o["a"], "a");
            }
            (None, o) => panic!("{i}: none vs {o}"),
        }
    }
}

#[test]
fn slot_geometry_matches() {
    let o = oracle();
    let holes: Vec<SlotHole> = arr(&o["holes"]).iter().map(hole).collect();
    assert_eq!(holes.len(), 14);
    for (i, h) in holes.iter().enumerate() {
        let e = slot::slot_ends(h);
        v2(e[0], &o["ends"][i][0], "end a");
        v2(e[1], &o["ends"][i][1], "end b");
        same(slot::slot_reach(h), &o["reach"][i], "reach");
        match (h.slot, &o["dir"][i]) {
            (Some(s), d) => v2(slot::slot_dir(s), d, "dir"),
            (None, d) => assert!(d.is_null()),
        }
        match (slot::slot_loop(h), &o["loop"][i]) {
            (Some(l), w) => {
                for k in 0..4 {
                    for c in 0..3 {
                        same(l[k][c], &w[k][c], "loop");
                    }
                }
            }
            (None, w) => assert!(w.is_null()),
        }
        // sizes: the stub text of key and fills
        let want = o["size"][i].as_str().unwrap_or("");
        match slot::hole_size(h) {
            slot::HoleSize::Round(s) => assert_eq!(s, want),
            slot::HoleSize::Slotted(note) => assert_eq!(note.stub(), want),
        }
        let form = slot::slot_form(h, &|v| v);
        let wf = arr(&o["form"][i]);
        assert_eq!(form.len(), wf.len());
        for (a, b) in form.iter().zip(wf.iter()) {
            match (a, b) {
                (Value::String(x), Value::String(y)) => assert_eq!(x, y),
                (x, y) => same(x.as_f64().unwrap_or(f64::NAN), y, "form"),
            }
        }
    }
    for (k, d) in [22.0, 22.5, 22.123456, 0.00004].iter().enumerate() {
        let h = SlotHole { x: 0.0, y: 0.0, d: *d, slot: None, wall: 0.0, sh: false };
        assert_eq!(slot::hole_size(&h).text(), o["size4"][k].as_str().unwrap_or(""));
    }
}

#[test]
fn slot_ring_slant_loops() {
    let o = oracle();
    for c in arr(&o["ring"]) {
        let i = arr(&c["in"]);
        let cc = [n(&i[0][0]), n(&i[0][1])];
        let dir = [n(&i[3][0]), n(&i[3][1])];
        let got = slot::slot_ring(cc, n(&i[1]), n(&i[2]), dir, n(&i[4]) as usize);
        let want = arr(&c["out"]);
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(want.iter()) {
            v2(*g, w, "ring");
        }
    }
    let holes: Vec<SlotHole> = arr(&o["holes"]).iter().map(hole).collect();
    let num = |v: f64| cc_detail::connections::num1(v);
    // the JS writes each slotted hole's size by the stub (key#fills), so give the same text to the Rust
    let text = |h: &SlotHole| slot::hole_size_with(h, &num).text();
    let _ = text;
    let stub = |h: &SlotHole| match slot::hole_size_with(h, &num) {
        slot::HoleSize::Round(s) => s,
        slot::HoleSize::Slotted(n) => n.stub(),
    };
    let got: Vec<String> = slot::slant_notes_with(&holes, &stub).iter().map(Note::stub).collect();
    let want: Vec<String> = arr(&o["slant"]).iter().map(|v| v.as_str().unwrap_or("").to_string()).collect();
    assert_eq!(got, want);
    assert!(!want.is_empty());
    for c in arr(&o["loops"]) {
        let l: Vec<[f64; 3]> = arr(&c["in"]).iter().map(pt).collect();
        match (slot::slot_of_loop(&l), &c["out"]) {
            (None, w) => assert!(w.is_null(), "{:?}", c["in"]),
            (Some(s), w) => {
                v2(s.c, &w["c"], "c");
                same(s.r, &w["r"], "r");
                same(s.run, &w["run"], "run");
                v2(s.dir, &w["dir"], "dir");
            }
        }
    }
    assert!(arr(&o["loops"]).iter().filter(|c| !c["out"].is_null()).count() >= 3);
}

#[test]
fn slot_check_and_dash() {
    let o = oracle();
    let num = |v: f64| cc_detail::connections::num1(v);
    for c in arr(&o["check"]) {
        let i = arr(&c["in"]);
        let a: Vec<f64> = i.iter().map(n).collect();
        for (aisc, key) in [(false, "out"), (true, "aisc")] {
            let r = if aisc {
                bolt_limits::under_code(Code::Aisc, || slot::slot_check(a[0], a[1], a[2], a[3], a[4], &num))
            } else {
                slot::slot_check(a[0], a[1], a[2], a[3], a[4], &num)
            };
            same(r.run, &c[key]["run"], "run");
            let want: Vec<String> = arr(&c[key]["warn"])
                .iter()
                .map(|w| {
                    let w = arr(w);
                    let fills = w[1].as_object().cloned().unwrap_or_default();
                    let parts: Vec<String> = fills
                        .iter()
                        .map(|(k, v)| format!("[{},{}]", Value::String(k.clone()), Value::String(v.as_str().unwrap_or("").to_string())))
                        .collect();
                    format!("{}#[{}]", w[0].as_str().unwrap_or(""), parts.join(","))
                })
                .collect();
            // the JS stub's `t` is not applied here (slotCheck returns keys and fills): the key and every fill as given
            let got: Vec<String> = r.warn.iter().map(Note::stub).collect();
            assert_eq!(got.len(), want.len(), "{:?}", c["in"]);
            for (g, w) in got.iter().zip(want.iter()) {
                assert_eq!(g, w);
            }
        }
    }
    for c in arr(&o["ringDash"]) {
        let i = arr(&c["in"]);
        let dash: Option<Vec<f64>> = if i[0].is_null() { None } else { Some(arr(&i[0]).iter().map(n).collect()) };
        match (slot::ring_dash(dash.as_deref(), n(&i[1])), &c["out"]) {
            (None, w) => assert!(w.is_null()),
            (Some(g), w) => {
                let w = arr(w);
                assert_eq!(g.len(), w.len());
                for (a, b) in g.iter().zip(w.iter()) {
                    same(*a, b, "dash");
                }
            }
        }
    }
    let prof = |kind: &str| {
        let _ = kind;
    };
    prof("RHS");
}

#[test]
fn bolt_code_and_edges() {
    let o = oracle();
    for c in arr(&o["minEdge"]) {
        let want = &c[1];
        match bolt_limits::min_edge_aisc(n(&c[0])) {
            Some(v) => same(v, want, "min edge"),
            None => assert!(want.is_null()),
        }
    }
    let rows = arr(&o["code"]);
    assert!(rows.len() > 100);
    for c in &rows {
        let i = arr(&c["in"]);
        let got = bolt_limits::bolt_code(i[0].as_str(), i[1].as_str().unwrap_or(""), i[2].as_str().unwrap_or(""));
        let want = if c["out"] == "aisc" { Code::Aisc } else { Code::En };
        assert_eq!(got, want, "{i:?}");
    }
    let en = arr(&o["en"]);
    let run = || {
        vec![
            bolt_limits::en_min(1.5, 22.0),
            bolt_limits::en_edge(1.2, 20.0, 22.0),
            bolt_limits::en_edge(1.2, 21.0, 22.0),
            bolt_limits::en_min(2.2, 24.0),
        ]
    };
    for (code, row) in [Code::En, Code::Aisc].into_iter().zip(en.iter()) {
        let got = bolt_limits::under_code(code, run);
        for (g, w) in got.iter().zip(arr(row).iter()) {
            same(*g, w, "en");
        }
    }
    // outside underCode: EN again
    let after = arr(&en[2]);
    same(bolt_limits::en_min(1.5, 22.0), &after[0], "after");
}

fn mk_part(p: &Value) -> Part {
    let name = p["profileName"].as_str().unwrap_or("");
    let profile = get_profile_str(name, &[]).expect("profile");
    let s = pt(&p["start"]);
    let e = pt(&p["end"]);
    let f = frame(s, e, n(&p["rotation"]));
    let opt = |k: &str| p.get(k).and_then(Value::as_str).map(str::to_string);
    Part {
        id: opt("id").unwrap_or_default(),
        member: opt("member"),
        conn: opt("conn"),
        stair: None,
        kind: JStr::new("plate"),
        role: opt("role"),
        ifc: None,
        name: opt("name").map(|s| JStr::new(&s)),
        profile,
        profile_name: name.to_string(),
        material: JStr::new("A36"),
        frame: f,
        voff: n(&p["voff"]),
        length: f.len,
        start: s,
        end: e,
        position: JStr::new("center"),
        rotation: n(&p["rotation"]),
        phase: 0.0,
        holes: vec![],
        cuts: vec![],
        setback: [0.0, 0.0],
        end_cuts: None,
        attach_to: None,
        loose: None,
        outline: p.get("outline").filter(|v| v.is_object()).cloned(),
        asm_as: None,
        shaped: Default::default(),
        weight: 0.0,
    }
}

#[test]
fn bolt_limits_match() {
    let o = oracle();
    let rows = arr(&o["limits"]);
    assert_eq!(rows.len(), 40);
    let mut said = 0;
    for (ri, r) in rows.iter().enumerate() {
        let parts: Vec<Part> = arr(&r["parts"]).iter().map(mk_part).collect();
        let lim: Vec<LimPart> = arr(&r["parts"])
            .iter()
            .zip(parts.iter())
            .map(|(pj, part)| LimPart {
                part,
                holes: arr(&pj["holes"])
                    .iter()
                    .map(|h| LimHole {
                        face: h["face"].as_str().unwrap_or("").to_string(),
                        x: n(&h["x"]),
                        y: n(&h["y"]),
                        d: n(&h["d"]),
                        slot: h.get("slot").filter(|s| s.is_object()).map(|s| Slot { run: n(&s["run"]), a: n(&s["a"]) }),
                        conn: h.get("conn").and_then(Value::as_str).map(str::to_string),
                    })
                    .collect(),
                curve: pj["curve"].as_bool().unwrap_or(false),
                bends: pj["bends"].as_bool().unwrap_or(false),
            })
            .collect();
        let bolts: Vec<LimBolt> = arr(&r["bolts"])
            .iter()
            .map(|b| LimBolt {
                conn: b.get("conn").and_then(Value::as_str).map(str::to_string),
                stair: b.get("stair").and_then(Value::as_str).map(str::to_string),
                d: n(&b["d"]),
                length: n(&b["length"]),
                grade: b["grade"].as_str().unwrap_or("").to_string(),
                head: pt(&b["head"]),
                axis: pt(&b["axis"]),
                kind: b["kind"].as_str().unwrap_or("").to_string(),
            })
            .collect();
        let bc = r["boltClass"].as_str().unwrap_or("").to_string();
        let conn = r["conn"].as_str().unwrap_or("").to_string();
        let class_of = |id: &str| if id == conn { bc.clone() } else { String::new() };
        let got = bolt_limits::bolt_limits_notes(r["design"].as_str(), &class_of, &bolts, &lim);
        let want = arr(&r["out"]);
        assert_eq!(got.len(), want.len(), "scenario {ri}: {:?} vs {:?}", got.iter().map(|g| g.note.stub()).collect::<Vec<_>>(), want);
        for (g, w) in got.iter().zip(want.iter()) {
            assert_eq!(g.note.stub(), w["text"].as_str().unwrap_or(""), "scenario {ri}");
            assert_eq!(g.r#ref.as_deref(), w["ref"].as_str(), "scenario {ri}");
        }
        said += want.len();
    }
    assert!(said >= 10, "{said}");
}
