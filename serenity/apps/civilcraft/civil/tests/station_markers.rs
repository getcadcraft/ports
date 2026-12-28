//! station-offset.js and point-markers.js (0.17.0) against the modules run under Node. Expected values are the JavaScript's own:
//!   node so_oracle.mjs > tests/data/station_markers_oracle.json
//! (plan points from a station and offset along a spiral alignment and back, with out-of-range and bad input; points from a
//! bearing and a distance; stations, offsets and coordinates as typed; marker cleaning, shapes for every kind, the marker of a
//! point, and points split by marker). Distances and coordinates are plain numbers here: `readLength` (unit marks and
//! arithmetic) is not in this crate, so the tests hand in a plain-number reader and the JS inputs avoid unit marks.

mod oracle_util;
use cc_civil::alignment::{Pi, build_alignment};
use cc_civil::js::jnum;
use cc_civil::point_markers as pm;
use cc_civil::station_offset as so;
use cc_civil::units::is_num_str;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/station_markers_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn plain(t: &str, _unit: &str) -> Option<f64> {
    let s = t.trim().replace(',', "");
    if s.is_empty() || !is_num_str(&s) { None } else { s.parse::<f64>().ok() }
}
fn opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, jnum)
}
fn alignment() -> cc_civil::alignment::Alignment {
    build_alignment(
        &[
            Pi { x: 0.0, y: 0.0, ..Default::default() },
            Pi { x: 500.0, y: 0.0, r: 200.0, ls1: 60.0, ls2: 40.0, ..Default::default() },
            Pi { x: 900.0, y: 300.0, ..Default::default() },
        ],
        100.0,
    )
}

#[test]
fn station_and_offset() {
    let o = oracle();
    let s = &o["so"];
    let al = alignment();
    let bad = build_alignment(&[Pi { x: 0.0, y: 0.0, ..Default::default() }], 0.0);
    assert_same(&s["al"], &json!([al.ok(), al.start, al.end, bad.ok()]), "alignment");
    let mut pa: Vec<Value> = [
        (100.0, 0.0),
        (300.0, 5.0),
        (500.0, -7.5),
        (700.0, 12.0),
        (1095.035, 0.0),
        (1095.1, 0.0),
        (99.0, 0.0),
        (250.0, f64::NAN),
        (f64::NAN, 3.0),
        (450.0, 0.0),
        (100.0, -1e6),
    ]
    .iter()
    .map(|(a, b)| so::point_at(Some(&al), *a, *b))
    .collect();
    pa.push(so::point_at(Some(&bad), 0.0, 0.0));
    pa.push(so::point_at(None, 0.0, 0.0));
    pa.push(so::point_at(None, 0.0, 0.0));
    assert_same(&s["pointAt"], &Value::Array(pa), "pointAt");
    let mut back: Vec<Value> =
        [(100.0, 5.0), (300.0, 0.0), (600.0, -100.0), (-50.0, 20.0), (2000.0, 2000.0), (500.0, 0.0), (f64::NAN, 1.0), (1.0, f64::INFINITY)]
            .iter()
            .map(|(x, y)| so::station_offset_of(Some(&al), *x, *y))
            .collect();
    back.push(so::station_offset_of(Some(&bad), 1.0, 1.0));
    back.push(so::station_offset_of(None, 1.0, 1.0));
    assert_same(&s["stationOffsetOf"], &Value::Array(back), "stationOffsetOf");
    let mut fb = Vec::new();
    for b in list(&s["in"]["bearings"]) {
        let b = b.as_str().unwrap_or("");
        let dists = [
            so::Dist::Num(100.0),
            so::Dist::Num(12.5),
            so::Dist::Num(0.0),
            so::Dist::Num(-1.0),
            so::Dist::Num(f64::NAN),
            so::Dist::Text("250".into()),
            so::Dist::Text("1,000".into()),
            so::Dist::Text("abc".into()),
            so::Dist::Text(String::new()),
            so::Dist::Missing,
            so::Dist::Missing,
        ];
        for d in &dists {
            fb.push(so::from_bearing(Some((10.0, 20.0)), b, d, "ft", &plain));
        }
    }
    fb.push(so::from_bearing(None, "N 1 E", &so::Dist::Num(5.0), "ft", &plain));
    fb.push(so::from_bearing(Some((f64::NAN, 0.0)), "N 1 E", &so::Dist::Num(5.0), "ft", &plain));
    fb.push(so::from_bearing(Some((1.0, 2.0)), "N 1 E", &so::Dist::Text("12.5".into()), "m", &plain));
    assert_same(&s["fromBearing"], &Value::Array(fb), "fromBearing");
    let mut rs = Vec::new();
    for u in ["ft", "m"] {
        for t in list(&s["in"]["sta"]) {
            rs.push(opt(so::read_station(t.as_str().unwrap_or(""), u)));
        }
    }
    assert_same(&s["readStation"], &Value::Array(rs), "readStation");
    let ro: Vec<Value> = list(&s["in"]["offs"]).iter().map(|t| opt(so::read_offset(t.as_str().unwrap_or("")))).collect();
    assert_same(&s["readOffset"], &Value::Array(ro), "readOffset");
    let rc: Vec<Value> = list(&s["in"]["coords"]).iter().map(|t| opt(so::read_coord(t.as_str().unwrap_or(""), "ft", &plain))).collect();
    assert_same(&s["readCoord"], &Value::Array(rc), "readCoord");
}

#[test]
fn markers() {
    let o = oracle();
    let m = &o["mk"];
    let kinds = list(&m["in"]["kinds"]);
    assert_same(&m["clean"], &Value::Array(kinds.iter().map(|k| pm::clean_marker(k).unwrap_or(Value::Null)).collect()), "clean");
    let mut shapes = Vec::new();
    for k in pm::KINDS.iter().chain(["zzz"].iter()) {
        for s in [1.0, 2.0, 3.7, 0.0] {
            shapes.push(pm::marker_shape(k, s).to_json());
        }
    }
    assert_same(&m["shape"], &Value::Array(shapes), "shape");
    assert_same(&m["consts"], &json!([pm::KINDS, pm::MIN_SIZE, pm::MAX_SIZE, pm::DEF_SIZE, pm::DEF_COLOR]), "consts");
    let groups = list(&m["in"]["groups"]);
    let pts = list(&m["in"]["pts"]);
    let of = pm::marker_of(&groups);
    assert_same(&m["markerOf"], &Value::Array(pts.iter().map(|p| of(p).unwrap_or(Value::Null)).collect()), "markerOf");
    let g2 = [groups[2].clone()];
    assert_same(
        &m["markerOf0"],
        &json!([pm::marker_of(&[])(&pts[0]), pm::marker_of(&[])(&pts[0]), pm::marker_of(&g2)(&pts[0])]),
        "markerOf degenerate",
    );
    let sp = |t: &[Value], g: &[Value]| match pm::split_by_marker(t, g) {
        None => Value::Null,
        Some((sets, skip)) => {
            json!({"sets": sets.iter().map(|s| json!({"marker": s.marker, "x": s.x, "y": s.y, "z": s.z})).collect::<Vec<_>>(), "skip": skip})
        }
    };
    let g12 = [groups[1].clone(), groups[0].clone()];
    let got = json!([sp(&pts, &groups), sp(&pts, &g2), Value::Null, sp(&[], &groups), sp(&pts, &[]), sp(&pts, &[]), sp(&pts, &g12)]);
    assert_same(&m["split"], &got, "split");
}
