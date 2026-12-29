//! snap.js (0.17.0): `snapTargets`, `nearestSnap`, `snapSegments`, `alignmentSnaps`, `segmentSnap`, `translate`, `rotate`,
//! `bearingBetween`, `setTangent` and `copyOf` against the module run under Node. Expected values are the JavaScript's own:
//!   node.sh snap_oracle.mjs > tests/data/snap_oracle.json
//! Vertex objects are named by their path in the state (see the module's header); the alignment lists are compared whole for
//! the first skip and by length for the others (file size).

mod oracle_util;
use cc_civil::alignment::{Pi, build_alignment};
use cc_civil::geo::P2;
use cc_civil::js::jnum;
use cc_civil::snap::{self as sn, AlignSnaps, Seg, SnapItem, Target};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/snap_oracle.json")).expect("oracle")
}
fn zj(z: Option<f64>, o: &mut Value) {
    if let Some(z) = z {
        o["z"] = jnum(z);
    }
}
fn pt_j(p: (f64, f64, Option<f64>)) -> Value {
    let mut o = json!({"x": jnum(p.0), "y": jnum(p.1)});
    zj(p.2, &mut o);
    o
}
fn seg_j(s: &Seg) -> Value {
    json!({"a": pt_j(s.a), "b": pt_j(s.b), "kind": s.kind, "al": s.al, "noMid": s.no_mid})
}
fn target_j(t: &Target) -> Value {
    let mut o = json!({"x": jnum(t.x), "y": jnum(t.y), "kind": t.kind, "ref": t.reference});
    zj(t.z, &mut o);
    o
}
fn pis_of(v: &Value) -> Vec<Pi> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|p| Pi {
                    x: p["x"].as_f64().unwrap_or(0.0),
                    y: p["y"].as_f64().unwrap_or(0.0),
                    r: p["r"].as_f64().unwrap_or(0.0),
                    ls1: p["ls1"].as_f64().unwrap_or(0.0),
                    ls2: p["ls2"].as_f64().unwrap_or(0.0),
                    ..Default::default()
                })
                .collect()
        })
        .unwrap_or_default()
}

#[allow(clippy::type_complexity)]
fn built(o: &Value) -> Vec<(Value, String, Vec<(f64, f64)>, cc_civil::alignment::Alignment)> {
    o["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|it| {
            let pis = pis_of(&it["pis"]);
            let al = build_alignment(&pis, 0.0);
            assert_eq!(al.ok(), it["ok"].as_bool().unwrap_or(false), "alignment {} ok", it["id"]);
            (it["id"].clone(), it["path"].as_str().unwrap_or("").to_string(), pis.iter().map(|p| (p.x, p.y)).collect(), al)
        })
        .collect()
}

#[test]
fn targets_segments_and_alignment_snaps() {
    let o = oracle();
    let state = &o["state"];
    let items = built(&o);
    for c in o["cases"].as_array().expect("cases") {
        let skip = c["skip"].as_str();
        let name = format!("skip {skip:?}");
        let snap_items: Vec<SnapItem<'_>> =
            items.iter().map(|(id, path, pis, al)| SnapItem { id: id.clone(), pis_path: path.clone(), pis: pis.clone(), al }).collect();
        let t = sn::snap_targets(state, skip, None);
        assert_same(&c["targets"], &Value::Array(t.iter().map(target_j).collect()), &format!("{name}: targets"));
        let g = sn::snap_segments(state, skip, None);
        assert_same(&c["segs"], &Value::Array(g.iter().map(seg_j).collect()), &format!("{name}: segments"));
        if c["withAl"].as_bool() != Some(true) {
            continue;
        }
        let al = sn::alignment_snaps(&snap_items, skip);
        let ta = sn::snap_targets(state, skip, Some(&al));
        let ga = sn::snap_segments(state, skip, Some(&al));
        if c["full"].as_bool() == Some(true) {
            let ends: Vec<Value> = al.ends.iter().map(|e| json!({"x": jnum(e.x), "y": jnum(e.y), "id": e.id})).collect();
            assert_same(
                &c["snaps"],
                &json!({"segs": al.segs.iter().map(seg_j).collect::<Vec<_>>(), "ends": ends}),
                &format!("{name}: alignmentSnaps"),
            );
            assert_same(&c["targetsAl"], &Value::Array(ta.iter().map(target_j).collect()), &format!("{name}: targets with alignments"));
            assert_same(&c["segsAl"], &Value::Array(ga.iter().map(seg_j).collect()), &format!("{name}: segments with alignments"));
        } else {
            assert_eq!(c["snaps"]["segsLen"].as_u64(), Some(al.segs.len() as u64), "{name}: chords");
            assert_eq!(c["snaps"]["endsLen"].as_u64(), Some(al.ends.len() as u64), "{name}: joints");
            assert_eq!(c["targetsAl"]["len"].as_u64(), Some(ta.len() as u64), "{name}: targets with alignments");
            assert_eq!(c["segsAl"]["len"].as_u64(), Some(ga.len() as u64), "{name}: segments with alignments");
        }
    }
}

#[test]
fn segment_snap_and_nearest() {
    let o = oracle();
    let items = built(&o);
    let snap_items: Vec<SnapItem<'_>> =
        items.iter().map(|(id, path, pis, al)| SnapItem { id: id.clone(), pis_path: path.clone(), pis: pis.clone(), al }).collect();
    let al: AlignSnaps = sn::alignment_snaps(&snap_items, None);
    let segs = sn::snap_segments(&o["state"], None, Some(&al));
    assert_same(&o["segList"], &Value::Array(segs.iter().map(seg_j).collect()), "segment list");
    let hit = |h: Option<sn::SnapHit>| {
        h.map_or(Value::Null, |h| json!({"x": jnum(h.x), "y": jnum(h.y), "z": h.z.map_or(Value::Null, jnum), "kind": h.kind, "src": h.src}))
    };
    let mut k = 0;
    let fr: Vec<Option<(f64, f64)>> = o["froms"]
        .as_array()
        .expect("froms")
        .iter()
        .map(|f| f.as_array().and_then(|a| Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))))
        .collect();
    for w in o["ws"].as_array().expect("ws") {
        let w = (w[0].as_f64().unwrap_or(0.0), w[1].as_f64().unwrap_or(0.0));
        for tol in [0.001, 2.0, 8.0, 60.0] {
            for f in &fr {
                assert_same(
                    &o["snap"][k],
                    &hit(sn::segment_snap(&segs, Some(w), tol, *f)),
                    &format!("segmentSnap #{k} w {w:?} tol {tol} from {f:?}"),
                );
                k += 1;
            }
        }
    }
    let e = &o["snapEdge"];
    assert_same(&e[0], &hit(sn::segment_snap(&segs, None, 5.0, None)), "no point");
    assert_same(&e[1], &hit(sn::segment_snap(&segs, Some((10.0, 10.0)), 0.0, None)), "tol 0");
    assert_same(&e[2], &hit(sn::segment_snap(&segs, Some((10.0, 10.0)), -1.0, None)), "tol -1");
    assert_same(&e[3], &hit(sn::segment_snap(&segs, Some((10.0, 10.0)), f64::NAN, None)), "tol NaN");
    assert_same(&e[4], &hit(sn::segment_snap(&[], Some((10.0, 10.0)), 5.0, None)), "no segments");
    let zero = [Seg { a: (1.0, 1.0, None), b: (1.0, 1.0, None), kind: "x".into(), al: None, no_mid: false }];
    assert_same(&e[5], &hit(sn::segment_snap(&zero, Some((1.0, 1.0)), 5.0, None)), "zero-length segment");
    assert_same(&e[6], &hit(sn::segment_snap(&segs, Some((35.0, 30.0)), 5.0, Some((35.0, 10.0)))), "from");
    // nearestSnap
    let targets = sn::snap_targets(&o["state"], None, None);
    let scale = |x: f64, y: f64| (x * 2.0 + 5.0, y * -2.0 + 7.0);
    let mut k = 0;
    for s in o["nearestIn"]["s"].as_array().expect("s") {
        for px in [0.0, 1.0, 10.0, 50.0, 10.0] {
            let got = sn::nearest_snap(&targets, &scale, (s[0].as_f64().unwrap_or(0.0), s[1].as_f64().unwrap_or(0.0)), px);
            assert_same(&o["nearest"][k], &got.map_or(Value::Null, |i| json!(i)), &format!("nearestSnap #{k}"));
            k += 1;
        }
    }
}

#[test]
fn moving_things() {
    let o = oracle();
    let base =
        || -> Vec<Value> { vec![json!({"x": 1, "y": 2, "b": 0.3, "k": "keep"}), json!({"x": -4, "y": 7.5}), json!({"x": "a", "y": 1})] };
    let mut p = base();
    sn::translate(&mut p, 10.0, -3.0);
    // a coordinate that is text is left alone (the JS joins text; see the header)
    let mut want = o["translate"].clone();
    want[2] = base()[2].clone();
    assert_same(&want, &Value::Array(p), "translate");
    for (i, a) in [0.0, std::f64::consts::PI / 2.0, 1.234, -2.5, 1e9].iter().enumerate() {
        let mut p = base();
        sn::rotate(&mut p, 1.0, 1.0, *a);
        let mut want = o["rotate"][i].clone();
        want[2] = base()[2].clone();
        assert_same(&want, &Value::Array(p), &format!("rotate {a}"));
    }
    for (i, (a, b)) in
        [((0.0, 0.0), (1.0, 0.0)), ((0.0, 0.0), (0.0, 1.0)), ((0.0, 0.0), (-1.0, -1.0)), ((3.0, 3.0), (3.0, 3.0)), ((1.0, 2.0), (4.0, 6.0))]
            .iter()
            .enumerate()
    {
        let got = sn::bearing_between(P2 { x: a.0, y: a.1 }, P2 { x: b.0, y: b.1 });
        assert_same(&o["bearing"][i], &jnum(got), "bearingBetween");
    }
    for t in o["tangent"].as_array().expect("tangent") {
        let mut p = vec![json!({"x": 0, "y": 0}), json!({"x": 30, "y": 40}), json!({"x": 100, "y": 100}), json!({"x": 100, "y": 100})];
        let k = t["k"].as_f64().unwrap_or(f64::NAN);
        let dir = match &t["dir"] {
            Value::String(s) if s == "$NaN" => f64::NAN,
            Value::String(s) if s == "$Inf" => f64::INFINITY,
            v => v.as_f64().unwrap_or(f64::NAN),
        };
        // `Number.isInteger('1')` is false: a text index is not an integer (the typed index here is a number)
        if t["k"].is_string() {
            assert_eq!(t["r"], false);
            continue;
        }
        let r = sn::set_tangent(&mut p, k, dir);
        assert_eq!(t["r"].as_bool(), Some(r), "setTangent {k} {dir}");
        assert_same(&t["p"], &Value::Array(p), &format!("setTangent {k} {dir} points"));
    }
    let args = [("id2", "copy", 5.0, -5.0), ("id3", "c3", 0.5, 0.25), ("a", "b", 1.0, 1.0), ("a", "b", 1.0, 1.0)];
    for (i, (id, name, dx, dy)) in args.iter().enumerate() {
        assert_same(&o["copy"][i], &sn::copy_of(&o["copyIn"][i], id, name, *dx, *dy), &format!("copyOf {i}"));
    }
}
