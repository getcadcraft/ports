//! connectors.js, asm-connectors.js, asm-origin.js, asm-face-middle.js, topo-refs.js and the mate frame of assembly.js (0.17.0)
//! against the JS: `tests/asm_mate_oracle.mjs` ran them under node on chosen builds and joint ends (hostile ones too),
//! `node tests/asm_mate_oracle.mjs <partcraft-0.17.0>/app > tests/data/asm_mate_oracle.json`; every case is replayed.

mod common;

use cc_part::vec::{Frame, V3};
use cc_part::{asm_connectors as ac, asm_face_middle as fm, asm_mate, asm_origin as ao, connectors as con, jv, topo_refs as tr};
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/asm_mate_oracle.json");

fn p3(v: Option<&Value>) -> V3 {
    let a = jv::arr(v);
    let n = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}
fn ring_json(r: Option<ao::Ring>) -> Value {
    r.map_or(Value::Null, |r| json!({"c": jv::pt3(r.c), "d": jv::pt3(r.d), "R": jv::num(r.r)}))
}
fn cframe(f: &con::CFrame) -> Value {
    f.to_json()
}
fn opt<T>(r: Result<Option<T>, String>, f: impl Fn(T) -> Value) -> Result<Value, String> {
    r.map(|o| o.map_or(Value::Null, f))
}

#[test]
fn mate_frames_origins_and_connectors_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let builds = &root["builds"];
    let part = &root["part"];
    let build_of = |a: &Value, key: &str| -> Option<Value> {
        let name = jv::s(a, key);
        if name == "none" { None } else { builds.get(name).cloned() }
    };
    let tbl = tr::tables(builds.get("exact"));
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let a = &c["args"];
        let b = build_of(a, "build");
        let bref = b.as_ref();
        let face = a.get("face").and_then(Value::as_i64).unwrap_or(-1);
        let fidx = usize::try_from(face).ok();
        let got: Result<Value, String> = match op {
            "tables" => Ok(tr::tables(bref.filter(|x| x.get("faces").is_some()))),
            "find.face" => Ok(tr::find("face", &tbl, &a["ref"])),
            "find.edge" => Ok(tr::find("edge", &tbl, &a["ref"])),
            "find.vertex" => Ok(tr::find("vertex", &tbl, &a["ref"])),
            "cleanRef.face" => Ok(tr::clean_ref("face", a.get("raw"))),
            "cleanRef.edge" => Ok(tr::clean_ref("edge", a.get("raw"))),
            "cleanRef.vertex" => Ok(tr::clean_ref("vertex", a.get("raw"))),
            "refOf.face" => tr::ref_of("face", &a["rec"]),
            "refOf.edge" => tr::ref_of("edge", &a["rec"]),
            "refOf.vertex" => tr::ref_of("vertex", &a["rec"]),
            "refOf.bad" => tr::ref_of("torus", &a["rec"]),
            "placement" => con::placement(&a["p"]).map(|(o, z)| json!({"o": jv::pt3(o), "z": jv::pt3(z)})),
            "frame" => con::frame(&a["c"]).map(|f| cframe(&f)),
            "snapKindFirst" => Ok(Value::String(con::snap_kind_first(a.get("a")))),
            "resolve" => con::resolve(&a["c"], a.get("live").filter(|l| !l.is_null())),
            "frameOf" => con::frame_of(&a["c"]).map(|f| cframe(&f)),
            "nextId" => Ok(Value::String(con::next_id(&a["part"]))),
            "placeFromRef" => {
                let t2 = if a.get("empty").is_some() { tr::tables(None) } else { tbl.clone() };
                opt(con::place_from_ref(&t2, &a["ref"]), |(place, on)| json!({"place": place, "on": on}))
            }
            "liveConnector" => ac::live_connector(&a["c"], bref),
            "connectorFrame" => ac::connector_frame(&a["c"], bref).map(|f| cframe(&f)),
            "connectorMate" => ac::connector_mate(&a["end"], bref, part).map(|m| jv::nums(&m)),
            "connectorEnd" => {
                let asm = &a["asm"];
                opt(ac::connector_end(asm, jv::s(a, "inst"), jv::s(a, "id"), builds.get("exact")), |v| v)
            }
            "suggestedKind" => Ok(ac::suggested_kind(&a["asm"], jv::arr(a.get("ends"))).map_or(Value::Null, Value::String)),
            "usesConnectorJoints" => Ok(Value::Bool(ac::uses_connector_joints(&a["asm"]))),
            "matchConnector" => {
                let np = json!({"connectors": [{"id": "c1", "name": "Pin"}, {"id": "c7", "name": "Pin"}, {"id": "c8", "name": "Other"}, {"id": "c9", "name": "Solo"}]});
                Ok(ac::match_connector(part, &np, &a["end"]).cloned().unwrap_or(Value::Null))
            }
            "ringAt" => Ok(ring_json(ao::ring_at(bref, a.get("origin").filter(|o| !o.is_null())))),
            "originPoint" => opt(ao::origin_point(bref, a.get("origin")), |p| jv::pt3(p)),
            "originRecord" => Ok(ao::origin_record(bref, a.get("origin").filter(|o| !o.is_null())).unwrap_or(Value::Null)),
            "ringTurn" => Ok(jv::num(fidx.map_or(0.0, |i| ao::ring_turn(bref, i)))),
            "ringCandidate" => Ok(fidx.and_then(|i| ao::ring_candidate(bref, i)).unwrap_or(Value::Null)),
            "originCandidates" => fidx.map_or(Ok(Value::Array(vec![])), |i| ao::origin_candidates(bref, i).map(Value::Array)),
            "ringOfFace" => Ok(ring_json(ao::ring_of_face(a.get("rec").filter(|r| !r.is_null())))),
            "rimPoints" => {
                Ok(Value::Array(ao::rim_points(&a["edge"], a["n"].as_u64().unwrap_or(64) as usize).into_iter().map(jv::pt3).collect()))
            }
            "snapOrigin.cands" => Ok(jv::unum(a["n"].as_u64().unwrap_or(0) as usize)),
            "snapOrigin" => {
                let cands = jv::arr(a.get("cands"));
                let screen = |p: V3| if p[2] > 100.0 { None } else { Some([p[0] * 10.0, p[1] * 10.0]) };
                let r = ao::snap_origin(
                    cands,
                    &screen,
                    a["x"].as_f64().unwrap_or(0.0),
                    a["y"].as_f64().unwrap_or(0.0),
                    a["reach"].as_f64().unwrap_or(10.0),
                );
                Ok(r.map_or(Value::Null, jv::unum))
            }
            "originEnd" => Ok(ao::origin_end(jv::s(a, "inst"), &a["c"])),
            "refForName" => Ok(ao::brep_ref_for_name(jv::s(a, "n"))),
            "refName" => Ok(if a["r"].is_null() { None } else { ao::brep_ref_name(&a["r"]) }.map_or(Value::Null, Value::String)),
            "readOrigin" => Ok(ao::read_origin(a.get("raw")).unwrap_or(Value::Null)),
            "usesOrigins" => Ok(Value::Bool(ao::uses_origins(&a["asm"]))),
            "usesRingOrigins" => Ok(Value::Bool(ao::uses_ring_origins(&a["asm"]))),
            "faceIslands" | "faceMiddle" => {
                let fr = Frame::from_json(&a["frame"]);
                let bb = builds.get(jv::s(a, "build"));
                if op == "faceIslands" {
                    Ok(Value::Array(
                        fm::face_islands(bb, &a["end"], &fr).iter().map(|i| json!({"c": jv::pt3(i.c), "area": jv::num(i.area)})).collect(),
                    ))
                } else {
                    Ok(fm::face_middle(bb, &a["end"], &fr).map_or(Value::Null, jv::pt3))
                }
            }
            "mateFrame" => asm_mate::mate_frame(&a["end"], bref, part).map(|m| jv::nums(&m)),
            other => Err(format!("unknown op {other}")),
        };
        // faceIslands args name the build by key even for 'bare'/'none'
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(20).collect::<Vec<_>>());
    eprintln!("asm_mate: {} cases, {missing} messages with a catalog key the Rust lacks", cases.len());
}
