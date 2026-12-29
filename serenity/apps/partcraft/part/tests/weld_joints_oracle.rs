//! weld-joints.js and weld-sheets.js (0.17.0): everything `tests/weld_joints_oracle.mjs` saved in `tests/data/weld_joints_oracle.json`
//! (joints of every kind, spans, spots, seams, projection welds, openings, studs, picked stretches, the plain topology of the beads,
//! the sheets' overlaps and shaped ends) is worked out again here from the same bodies and compared (floats to 1e-9).

mod common;

use cc_part::vec::V3;
use cc_part::weld_joints as W;
use cc_part::weld_sheets as WS;
use cc_part::{js, jv};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::rc::Rc;

fn n(x: f64) -> Value {
    jv::num(x)
}
fn p3(a: V3) -> Value {
    json!([n(a[0]), n(a[1]), n(a[2])])
}
fn num(v: Option<&Value>) -> f64 {
    jv::as_num(v).unwrap_or(f64::NAN)
}
fn v3(v: Option<&Value>) -> V3 {
    let a = jv::arr(v);
    [num(a.first()), num(a.get(1)), num(a.get(2))]
}
fn text(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").to_string()
}
fn flag(v: Option<&Value>) -> bool {
    v.and_then(Value::as_bool).unwrap_or(false)
}

fn tri(v: &Value) -> [V3; 3] {
    let a = jv::arr(Some(v));
    [v3(a.first()), v3(a.get(1)), v3(a.get(2))]
}

fn face_of(f: &Value) -> W::Face {
    let tris: Vec<[V3; 3]> = jv::arr(f.get("tris")).iter().map(tri).collect();
    let edges: Vec<[V3; 2]> = jv::arr(f.get("edges"))
        .iter()
        .map(|e| {
            let a = jv::arr(Some(e));
            [v3(a.first()), v3(a.get(1))]
        })
        .collect();
    let mut face = W::Face::new(&text(f.get("name")), v3(f.get("n")), v3(f.get("o")), tris, edges, flag(f.get("flat")));
    if let Some(r) = f.get("round") {
        face.round = Some(W::Round {
            o: v3(r.get("o")),
            d: v3(r.get("d")),
            r: num(r.get("r")),
            out: flag(r.get("out")),
            circles: jv::arr(r.get("circles")).iter().map(|c| v3(Some(c))).collect(),
            lines: jv::arr(r.get("lines")).iter().map(|c| v3(Some(c))).collect(),
            mid: v3(r.get("mid")),
            area: num(r.get("area")),
            plain: flag(r.get("plain")),
        });
    }
    for c in jv::arr(f.get("curves")) {
        let arc = c.get("type").and_then(Value::as_str) == Some("arc");
        face.curves.push(W::Curve {
            arc,
            a: v3(c.get("a")),
            b: v3(c.get("b")),
            c: v3(c.get("c")),
            r: num(c.get("r")),
            sweep: num(c.get("sweep")),
        });
    }
    if let Some(b) = f.get("ball") {
        face.ball = Some((v3(b.get("c")), num(b.get("r"))));
    }
    face
}

fn body_of(b: &Value) -> Rc<W::Body> {
    let faces: Vec<W::Face> = jv::arr(b.get("faces")).iter().map(face_of).collect();
    let tris: Vec<[V3; 3]> = faces.iter().flat_map(|f| f.tris.iter().copied()).collect();
    Rc::new(W::Body::new(&text(b.get("id")), tris, faces))
}

fn round_json(r: &W::RoundLap) -> Value {
    json!({"o": p3(r.o), "d": p3(r.d), "x": p3(r.x), "y": p3(r.y), "rIn": n(r.r_in), "rOut": n(r.r_out), "rc": n(r.rc), "u0": n(r.u0), "u1": n(r.u1),
        "th0": n(r.th0), "span": n(r.span), "full": r.full, "edge": r.edge, "inner": r.inner, "outer": r.outer})
}

fn s_sum(s: &W::Stretch) -> Value {
    let mut o = json!({"kind": s.kind.as_str(), "q": p3(s.q), "e": p3(s.e), "t0": n(s.t0), "t1": n(s.t1)});
    let m = o.as_object_mut();
    let Some(m) = m else { return Value::Null };
    let mut put = |m: &mut serde_json::Map<String, Value>, k: &str, v: Value| {
        m.insert(k.to_string(), v);
    };
    match s.kind {
        W::Kind::Fillet => {
            put(m, "u", p3(s.u));
            put(m, "v", p3(s.v));
            put(m, "du", n(s.du));
            put(m, "dv", n(s.dv));
        }
        W::Kind::Edge => {
            put(m, "n", p3(s.n));
            put(m, "m", p3(s.m));
            put(m, "gap", n(s.gap));
        }
        W::Kind::Lap => {
            put(m, "n", p3(s.n));
            put(m, "inward", p3(s.inward));
            put(m, "gap", n(s.gap));
            put(m, "fa", s.fa.as_ref().map_or(Value::Null, |f| json!(f.name)));
            put(m, "fb", s.fb.as_ref().map_or(Value::Null, |f| json!(f.name)));
            put(m, "place", s.place.map_or(Value::Null, p3));
            put(m, "round", s.round.as_ref().map_or(Value::Null, round_json));
            if s.round.is_some() {
                // a stretch of a round lap has no line of its own
                for k in ["q", "e", "n"] {
                    m.remove(k);
                }
            }
        }
        W::Kind::FlareBevel => {
            put(m, "n", p3(s.n));
            put(m, "side", p3(s.side));
            put(m, "r", n(s.r));
            put(m, "gap", n(s.gap));
            put(m, "fill", n(s.fill));
            put(m, "cut", json!(s.cut));
            put(m, "top", n(s.top));
        }
        W::Kind::FlareV => {
            put(m, "u", p3(s.u));
            put(m, "side", p3(s.side));
            put(m, "r1", n(s.r1));
            put(m, "r2", n(s.r2));
            put(m, "gap", n(s.gap));
            put(m, "fill", n(s.fill));
            put(m, "cut", json!(s.cut));
        }
    }
    o
}

fn j_sum(j: &W::Joint) -> Value {
    json!({"key": j.key, "kind": j.kind.as_str(), "round": j.round, "bodies": j.bodies, "faces": j.faces,
        "pair": j.pair.as_ref().map_or(Value::Null, |p| json!(p)), "length": n(j.length), "stretches": j.stretches.iter().map(s_sum).collect::<Vec<_>>()})
}

fn w_sum(w: &W::ProjWeld) -> Value {
    let ends = w.ends.as_ref().map_or(Value::Null, |e| {
        let one =
            |x: &W::End| json!({"body": x.body.id, "face": x.face.as_ref().map_or(Value::Null, |f| json!(f.name)), "depth": n(x.depth)});
        json!({"lo": one(&e.lo), "hi": one(&e.hi)})
    });
    json!({"o": p3(w.o), "x": p3(w.x), "n": p3(w.n), "h": n(w.h), "at": p3(w.at), "key": w.key,
        "gap": if w.ends.is_some() { n(w.gap) } else { Value::Null }, "ends": ends})
}

fn names(kind: &str, i: usize) -> String {
    format!("{kind}:{i}")
}

fn topo_sum(t: &WS::Topo) -> Value {
    let j = t.json();
    let sum = t.vertices.iter().fold([0.0; 3], |s, v| [s[0] + v[0], s[1] + v[1], s[2] + v[2]]);
    let fnames: Vec<&str> = t.faces.iter().map(|f| f.name.as_str()).collect();
    let mut nm: Vec<Value> = fnames.iter().take(3).map(|s| json!(s)).collect();
    nm.extend(fnames.iter().skip(fnames.len().saturating_sub(3)).map(|s| json!(s)));
    let first = |k: &str| j.get(k).and_then(|a| a.as_array()).and_then(|a| a.first()).cloned().unwrap_or(Value::Null);
    let last = |k: &str| j.get(k).and_then(|a| a.as_array()).and_then(|a| a.last()).cloned().unwrap_or(Value::Null);
    json!({"nv": t.vertices.len(), "ne": t.edges.len(), "nf": t.faces.len(), "vsum": p3(sum), "v0": first("vertices"), "vl": last("vertices"),
        "f0": first("faces"), "fl": last("faces"), "e0": first("edges"), "el": last("edges"), "names": nm, "box": j["box"].clone()})
}

fn weld_topo_json(t: &W::WeldTopo) -> Value {
    match t {
        W::WeldTopo::Plain(p) => p.json(),
        W::WeldTopo::Shaped(s) => json!({"topo": topo_sum(s)}),
    }
}

fn size_of(shape: &'static str) -> W::ProjSize<'static> {
    match shape {
        "round" => W::ProjSize { shape: "round", diameter: 4.0, ring_width: 1.0, length: 0.0, width: 0.0, turn: 0.0, into: 60.0 },
        "ring" => W::ProjSize { shape: "ring", diameter: 6.0, ring_width: 1.5, length: 0.0, width: 0.0, turn: 0.0, into: 100.0 },
        _ => W::ProjSize { shape: "oval", diameter: 0.0, ring_width: 0.0, length: 8.0, width: 3.0, turn: 30.0, into: 50.0 },
    }
}

fn proj_out(r: &W::ProjOut, shape: &str, size: &W::ProjSize) -> Value {
    json!({"size": shape, "welds": r.welds.iter().map(w_sum).collect::<Vec<_>>(), "off": n(r.off), "bent": n(r.bent), "crowded": n(r.crowded),
        "blocked": n(r.blocked), "deep": r.deep, "capped": r.capped,
        "topos": r.welds.iter().map(|w| weld_topo_json(&W::projection_weld_topo(w, size, &names))).collect::<Vec<_>>()})
}

fn spec_arr(v: &[W::PrismSpec]) -> Value {
    Value::Array(v.iter().map(W::PrismSpec::json).collect())
}

fn run_case(case: &Value) -> Value {
    let bodies: Vec<Rc<W::Body>> = jv::arr(case.get("bodies")).iter().map(body_of).collect();
    let o = case.get("opts").cloned().unwrap_or(Value::Null);
    let flow = case.get("flow").cloned().unwrap_or(Value::Null);
    let mut opts = W::JointOpts::default();
    if let Some(x) = jv::as_num(o.get("gap")) {
        opts.gap = x;
    }
    if let Some(x) = jv::as_num(o.get("leg")) {
        opts.leg = x;
    }
    if let Some(x) = jv::as_num(o.get("width")) {
        opts.width = x;
    }
    if let Some(x) = jv::as_num(o.get("height")) {
        opts.height = x;
    }
    if let Some(x) = jv::as_num(o.get("fill")) {
        opts.fill = x;
    }
    opts.laps = flag(o.get("laps"));
    opts.round = flag(o.get("round"));
    opts.flares = flag(o.get("flares"));
    let cov: Vec<Rc<W::Body>> = match flow.get("covers") {
        Some(c) => jv::arr(Some(c)).iter().filter_map(|i| jv::as_num(Some(i)).and_then(|i| bodies.get(i as usize).cloned())).collect(),
        None => bodies.clone(),
    };
    let (joints, capped) = W::find_joints(&bodies, &cov, &opts);
    let by_id: W::ById = bodies.iter().map(|b| (b.id.clone(), b.clone())).collect();
    let mut out = serde_json::Map::new();
    out.insert("joints".into(), Value::Array(joints.iter().map(j_sum).collect()));
    out.insert("capped".into(), json!(capped));
    out.insert(
        "pairs".into(),
        Value::Array(W::pair_sides(&joints, &bodies).iter().map(|p| json!([p.key, {"origin": n(p.origin), "side": p.side}])).collect()),
    );
    let size = W::BeadSize { leg: 4.0, width: 6.0, height: 2.0 };
    let mut beads = Vec::new();
    for j in &joints {
        for s in &j.stretches {
            let l = s.t1 - s.t0;
            match s.kind {
                W::Kind::Fillet => {
                    for passes in [1usize, 3] {
                        for p in 1..=passes {
                            beads.push(W::bead_topo(s, 0.0, l, &size, p, passes));
                        }
                    }
                }
                W::Kind::Edge => beads.push(W::bead_topo(s, l * 0.1, l * 0.9, &size, 1, 1)),
                W::Kind::FlareBevel | W::Kind::FlareV => {
                    beads.push(W::flare_topo(s, 0.0, l));
                    beads.push(W::flare_topo(s, l * 0.25, l * 0.75));
                }
                W::Kind::Lap => {}
            }
        }
    }
    out.insert("beads".into(), spec_arr(&beads));
    let ovl = W::overlaps(&joints);
    out.insert(
        "overlaps".into(),
        Value::Array(ovl.iter().map(|o| json!({"key": o.key, "bodies": o.bodies, "faces": o.faces, "round": o.round, "joints": o.joints.iter().map(|j| j.key.clone()).collect::<Vec<_>>()})).collect()),
    );
    let mut spots = Vec::new();
    let mut seams = Vec::new();
    let mut placed_spots: Vec<W::Spot> = Vec::new();
    let mut placed_seams: Vec<W::SeamPlaced> = Vec::new();
    for j in &joints {
        if j.kind != W::Kind::Lap {
            continue;
        }
        if !j.round {
            for (by, pitch, count) in [("pitch", 6.0, 1.0), ("count", f64::NAN, 3.0)] {
                let r =
                    W::place_spots(j, &by_id, &W::SpotSize { diameter: 3.0, inset: 2.0, by, pitch, count }, &cov, &mut placed_spots, 500);
                let sp = |s: &W::Spot| json!({"o": p3(s.o), "n": p3(s.n), "h": n(s.h), "at": p3(s.at)});
                spots.push(json!({"key": j.key, "by": by, "spots": r.spots.iter().map(sp).collect::<Vec<_>>(), "off": n(r.off), "crowded": n(r.crowded),
                    "blocked": n(r.blocked), "deep": r.deep, "capped": r.capped,
                    "topo": r.spots.first().map_or(Value::Null, |s| W::spot_topo(s, 3.0).json())}));
            }
        }
        for (show, into) in [("through", 50.0), ("nugget", 40.0)] {
            let r = W::seam_spans(j, &by_id, 3.0, 2.0, &cov, &mut placed_seams, 500);
            let run = |x: &W::SeamRun| {
                let mut m = json!({"s": x.s.as_ref().map_or(Value::Null, s_sum), "round": x.round.as_ref().map_or(Value::Null, |r| round_json(&r.f)),
                    "from": n(x.from), "to": n(x.to), "ta": n(x.ta), "tb": n(x.tb), "gap": n(x.gap)});
                if let (Some(r), Some(mm)) = (&x.round, m.as_object_mut()) {
                    mm.insert("ua".into(), n(r.ua));
                    mm.insert("ub".into(), n(r.ub));
                    mm.insert("th0".into(), n(r.th0));
                    mm.insert("span".into(), n(r.span));
                }
                m
            };
            let sh = W::SeamShow { width: 3.0, inset: 2.0, show, into };
            seams.push(json!({"key": j.key, "show": show, "off": n(r.off), "blocked": n(r.blocked), "crowded": n(r.crowded), "deep": r.deep, "capped": r.capped,
                "runs": r.runs.iter().map(run).collect::<Vec<_>>(),
                "topos": r.runs.iter().map(|x| W::seam_topo(x, &sh).map_or(Value::Null, |s| s.json())).collect::<Vec<_>>()}));
        }
    }
    out.insert("spots".into(), Value::Array(spots));
    out.insert("seams".into(), Value::Array(seams));
    let frame_of = |nrm: V3| W::Frame { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], n: nrm };
    if flow.get("points").is_some() {
        let pts: Vec<V3> = jv::arr(flow.get("points")).iter().map(|p| v3(Some(p))).collect();
        let mut proj = Vec::new();
        for shape in ["round", "ring", "oval"] {
            let size = size_of(shape);
            let r = W::place_projections(&pts, &ovl, &by_id, &size, &frame_of([0.0, 0.0, 1.0]), opts.gap, &cov, &mut Vec::new(), 500);
            proj.push(proj_out(&r, shape, &size));
        }
        out.insert("proj".into(), Value::Array(proj));
    }
    if flag(flow.get("sheet")) {
        let skip: HashSet<String> = if flag(flow.get("noSkip")) { HashSet::new() } else { ovl.iter().map(|o| o.key.clone()).collect() };
        let so = WS::sheet_overlaps(&bodies, opts.gap, &skip, 200);
        out.insert(
            "sheetOverlaps".into(),
            Value::Array(so.iter().map(|o| json!({"key": o.key, "bodies": o.bodies, "faces": o.faces})).collect()),
        );
        let way = if flow.get("way").is_some() { v3(flow.get("way")) } else { [0.0, 0.0, 1.0] };
        let pts_v = if flow.get("sheetPoints").is_some() { flow.get("sheetPoints") } else { flow.get("points") };
        let pts: Vec<V3> = jv::arr(pts_v).iter().map(|p| v3(Some(p))).collect();
        let mut proj = Vec::new();
        for shape in ["round", "ring", "oval"] {
            let size = size_of(shape);
            let r = W::place_projections(&pts, &so, &by_id, &size, &frame_of(way), opts.gap, &cov, &mut Vec::new(), 500);
            proj.push(proj_out(&r, shape, &size));
        }
        out.insert("sheetProj".into(), Value::Array(proj));
        let mut feet = Vec::new();
        for b in &bodies {
            for f in &b.faces {
                let Some(t) = f.tris.first() else { continue };
                let c = cc_part::vec::mul(cc_part::vec::add(cc_part::vec::add(t[0], t[1]), t[2]), 1.0 / 3.0);
                if let Some(ft) = WS::foot_on(f, cc_part::vec::add(c, [0.3, 0.2, 0.1])) {
                    feet.push(json!({"body": b.id, "face": f.name, "p": p3(ft.p), "n": p3(ft.n)}));
                }
            }
        }
        out.insert("feet".into(), Value::Array(feet));
    }
    if let Some(picks) = flow.get("picks") {
        let mut v = Vec::new();
        for pk in jv::arr(Some(picks)) {
            let a = jv::arr(Some(pk));
            let r = W::picked_stretches(&bodies, v3(a.first()), v3(a.get(1)), opts.gap, opts.leg);
            v.push(r.map_or(
                Value::Null,
                |r| json!({"kind": r.kind.as_str(), "bodies": r.bodies, "stretches": r.stretches.iter().map(s_sum).collect::<Vec<_>>()}),
            ));
        }
        out.insert("picks".into(), Value::Array(v));
    }
    if flag(flow.get("openings")) {
        let (list, capped) = W::find_openings(&bodies, opts.gap, &cov, W::WELD_MAX_JOINTS);
        let one = |o: &W::Opening| {
            let mut m = json!({"key": o.key, "kind": if o.slot { "slot" } else { "plug" }, "bodies": o.bodies, "c": p3(o.c), "up": p3(o.up), "full": n(o.full), "gap": n(o.gap), "blocked": o.blocked});
            if let Some(mm) = m.as_object_mut() {
                if let Some(x) = o.x {
                    mm.insert("x".into(), p3(x));
                    mm.insert("length".into(), n(o.length));
                    mm.insert("width".into(), n(o.width));
                } else {
                    mm.insert("diameter".into(), n(o.diameter));
                }
            }
            m
        };
        out.insert(
            "openings".into(),
            json!({"capped": capped, "list": list.iter().map(one).collect::<Vec<_>>(),
                "topos": list.iter().map(|o| json!([W::opening_topo(o, 0.0).json(), W::opening_topo(o, 1.0).json()])).collect::<Vec<_>>()}),
        );
    }
    if let Some(st) = flow.get("studs") {
        let pts: Vec<(String, V3)> = jv::arr(Some(st)).iter().map(|s| (text(s.get("id")), v3(s.get("p")))).collect();
        let r = W::stud_places(&bodies, &pts, 4.0, 8.0);
        out.insert(
            "studs".into(),
            json!({"at": r.at.iter().map(|s| json!({"id": s.id, "p": p3(s.p), "n": p3(s.n), "body": s.body})).collect::<Vec<_>>(), "off": n(r.off), "blocked": n(r.blocked),
                "topos": r.at.iter().map(|s| W::stud_topo(s, 4.0, 8.0).json()).collect::<Vec<_>>()}),
        );
    }
    Value::Object(out)
}

fn ivs(v: &[W::Iv]) -> Value {
    Value::Array(v.iter().map(|a| json!([n(a[0]), n(a[1])])).collect())
}

#[test]
fn weld_joints_and_sheets_match_the_js() {
    let text_json = include_str!("data/weld_joints_oracle.json");
    let all: Value = serde_json::from_str(text_json).expect("oracle JSON");
    let mut bad: Vec<String> = Vec::new();
    let cases = jv::arr(all.get("cases"));
    assert!(cases.len() >= 25, "oracle cases: {}", cases.len());
    for case in cases {
        let name = text(case.get("name"));
        let got = common::plain(&run_case(case));
        let want = case.get("expected").cloned().unwrap_or(Value::Null);
        common::close(&got, &want, &name, &mut bad);
    }
    // the plain functions
    let plain = all.get("plain").cloned().unwrap_or(Value::Null);
    for t in jv::arr(plain.get("tacks")) {
        let a = jv::arr(t.get("args"));
        let g = W::tack_spans(num(a.first()), num(a.get(1)), num(a.get(2)), num(a.get(3)) as usize);
        common::close(&common::plain(&ivs(&g)), t.get("out").unwrap_or(&Value::Null), "tacks", &mut bad);
    }
    for t in jv::arr(plain.get("stitch")) {
        let a: Vec<f64> = jv::arr(t.get("args")).iter().map(|x| num(Some(x))).collect();
        let g = W::stitch_spans(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7] as usize);
        common::close(&common::plain(&ivs(&g)), t.get("out").unwrap_or(&Value::Null), "stitch", &mut bad);
    }
    for t in jv::arr(plain.get("spots")) {
        let o = t.get("o").cloned().unwrap_or(Value::Null);
        let by = text(o.get("by"));
        let sp = W::SpotSpec {
            diameter: num(o.get("diameter")),
            by: &by,
            pitch: if o.get("pitch").is_some() { num(o.get("pitch")) } else { f64::NAN },
            count: if o.get("count").is_some() { num(o.get("count")) } else { 1.0 },
            ends: if o.get("ends").is_some() { num(o.get("ends")) } else { 0.0 },
        };
        let l = num(t.get("L"));
        for (most, key) in [(500usize, "out"), (2usize, "few")] {
            let g = W::spot_spans(l, &sp, most);
            let got = json!({"at": g.at.iter().map(|x| n(*x)).collect::<Vec<_>>(), "crowded": n(g.crowded)});
            common::close(&common::plain(&got), t.get(key).unwrap_or(&Value::Null), &format!("spots {key}"), &mut bad);
        }
    }
    let keys = plain.get("keys").cloned().unwrap_or(Value::Null);
    if W::joint_key("fillet", "a", "f1", "b", "f2") != text(keys.get("jointKey")) {
        bad.push("jointKey".into());
    }
    let consts = [
        W::WELD_MAX_JOINTS as f64,
        W::WELD_MAX_BEADS as f64,
        W::WELD_MAX_FACES as f64,
        W::WELD_MAX_BODIES as f64,
        W::WELD_FLARE_MIN,
        W::WELD_SPOT_MAX_DEPTH,
        W::WELD_SEAM_MAX_LINES as f64,
    ];
    for (i, c) in consts.iter().enumerate() {
        if (num(jv::arr(keys.get("consts")).get(i)) - c).abs() > 0.0 {
            bad.push(format!("const {i}"));
        }
    }
    let lim = keys.get("consts").and_then(|c| jv::arr(Some(c)).get(7).cloned()).unwrap_or(Value::Null);
    if num(lim.get("diameter").and_then(|d| d.get(1))) != W::WELD_STUD_DIAMETER[1]
        || num(lim.get("length").and_then(|d| d.get(1))) != W::WELD_STUD_LENGTH[1]
    {
        bad.push("stud limits".into());
    }
    let ok = W::overlap_key(&W::Joint {
        key: String::new(),
        kind: W::Kind::Lap,
        round: false,
        bodies: ["a".into(), "b".into()],
        faces: ["x".into(), "y".into()],
        stretches: Vec::new(),
        length: 0.0,
        pair: None,
    });
    if ok != text(plain.get("overlapKey")) {
        bad.push("overlapKey".into());
    }
    let _ = js::num_str(1.0);
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(25).collect::<Vec<_>>());
}
