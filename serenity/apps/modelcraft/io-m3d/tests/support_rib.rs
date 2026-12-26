//! JS-oracle tests for `cc_io_m3d::support_rib` (support-rib.js at modelcraft-v0.16.0, Node, with print-geom.js's
//! rays): ribLine on nine solids (open, empty, tilted, turned) in five directions/shifts, closedTris, ribProfile on
//! 42 option sets, ribSolid on 98 profile/option pairs (foot on/off, wide teeth, `every` 0, thin wall), wallTop on 20
//! synthetic spans and ribs() on 42 requests (counts, spacing, refusals not-solid / flat). The solids' triangles are
//! compared by count, sums, order-sensitive weighted sum, volume and first and last triangle.
//! Oracle: `node rib.mjs > data/support_rib_oracle.json` (run in the sandbox).

mod m4common;
use cc_io_m3d::print_geom::tri_mesh;
use cc_io_m3d::support_rib::*;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/support_rib_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn f(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn shape(o: &Value, k: &str) -> Vec<Tri> {
    list(&o["shapes"][k]).iter().map(|t| [0, 1, 2].map(|i| [f(&t[i][0]), f(&t[i][1]), f(&t[i][2])])).collect()
}
fn nn(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { json!("NaN") }
}
fn line_json(l: &Line) -> Value {
    json!({"o": l.o.iter().map(|x| nn(*x)).collect::<Vec<_>>(), "u": l.u.iter().map(|x| nn(*x)).collect::<Vec<_>>(), "from": nn(l.from), "to": nn(l.to)})
}
fn tsum(t: &[Tri]) -> Value {
    let (mut s, mut w, mut k, mut v) = ([0.0f64; 3], 0.0f64, 0.0f64, 0.0f64);
    for tr in t {
        for p in tr {
            for i in 0..3 {
                s[i] += p[i];
            }
            k += 1.0;
            w += k * (p[0] + 2.0 * p[1] + 3.0 * p[2]);
        }
        let (a, b, c) = (tr[0], tr[1], tr[2]);
        v += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
    }
    let tj = |x: Option<&Tri>| x.map_or(Value::Null, |t| json!(t.iter().map(|p| p.to_vec()).collect::<Vec<_>>()));
    json!({"n": t.len(), "sum": s.to_vec(), "w": w, "vol": v, "first": tj(t.first()), "last": tj(t.last())})
}
fn stats_json(s: &RibStats) -> Value {
    json!({"length": s.length, "height": s.height, "volume": s.volume, "teeth": s.teeth, "spans": s.spans})
}
fn prof_opts(o: &Value) -> ProfileOpts {
    let mut p = ProfileOpts::default();
    if let Some(x) = o["step"].as_f64() {
        p.step = x;
    }
    if let Some(x) = o["gap"].as_f64() {
        p.gap = x;
    }
    p.bed_z = o["bedZ"].as_f64();
    if let Some(x) = o["foot"]["height"].as_f64() {
        p.foot_height = x;
    }
    if let Some(x) = o["minLen"].as_f64() {
        p.min_len = x;
    }
    p
}
fn solid_opts(o: &Value) -> SolidOpts {
    let mut s = SolidOpts::default();
    for (k, slot) in [("thickness", &mut s.thickness), ("gap", &mut s.gap)] {
        if let Some(x) = o[k].as_f64() {
            *slot = x;
        }
    }
    for (v, slot) in [
        (&o["tooth"]["width"], &mut s.tooth_width),
        (&o["tooth"]["every"], &mut s.tooth_every),
        (&o["foot"]["width"], &mut s.foot_width),
        (&o["foot"]["height"], &mut s.foot_height),
    ] {
        if let Some(x) = v.as_f64() {
            *slot = x;
        }
    }
    s
}

#[test]
fn lines_and_closed() {
    let o = oracle(ORACLE);
    for r in list(&o["lines"]) {
        let t = shape(&o, r[0].as_str().unwrap_or(""));
        let got = line_json(&rib_line(&t, r[1].as_str().unwrap_or(""), f(&r[2])));
        same(&got, &r[3], &format!("ribLine {} {} {}", r[0], r[1], r[2]));
    }
    for r in list(&o["closed"]) {
        assert_eq!(json!(closed_tris(&shape(&o, r[0].as_str().unwrap_or("")))), r[1], "closed {}", r[0]);
    }
}

#[test]
fn profiles_and_solids() {
    let o = oracle(ORACLE);
    let mut by_key: Vec<(String, Profile)> = Vec::new();
    for r in list(&o["profile"]) {
        let t = shape(&o, r[0].as_str().unwrap_or(""));
        let tm = tri_mesh(&mesh_of(&t));
        let line = rib_line(&t, r[1].as_str().unwrap_or(""), f(&r[2]));
        let prof = rib_profile(&tm, &line, &prof_opts(&r[3]));
        let got = json!({"line": line_json(&prof.line), "bedZ": prof.bed_z, "step": prof.step, "spans": prof.spans.iter().map(|s| json!({"s": s.s, "z": s.z})).collect::<Vec<_>>()});
        same(&got, &r[4], &format!("ribProfile {} {} {} {}", r[0], r[1], r[2], r[3]));
        by_key.push((format!("{}|{}|{}|{}", r[0], r[1], f(&r[2]), r[3]), prof));
    }
    let mut n = 0;
    for r in list(&o["solid"]) {
        let key = format!("{}|{}|{}|{}", r[0], r[1], f(&r[2]), r[3]);
        let Some((_, prof)) = by_key.iter().find(|(k, _)| *k == key) else { panic!("no profile for {key}") };
        let got = match rib_solid(prof, &solid_opts(&r[4])) {
            Ok((t, st)) => json!({"ok": true, "tris": tsum(&t), "stats": stats_json(&st)}),
            Err(c) => json!({"ok": false, "code": c}),
        };
        same(&got, &r[5], &format!("ribSolid {key} {}", r[4]));
        n += 1;
    }
    assert_eq!(n, 98);
}

#[test]
fn wall_tops_and_ribs() {
    let o = oracle(ORACLE);
    for r in list(&o["wall"]) {
        let sp = Span { s: list(&r[0]["s"]).iter().map(f).collect(), z: list(&r[0]["z"]).iter().map(f).collect() };
        let wt = wall_top(&sp, f(&r[1]), f(&r[2]), f(&r[3]), 0.01);
        let got = json!({"top": wt.top.iter().map(|p| p.to_vec()).collect::<Vec<_>>(), "teeth": wt.teeth, "from": wt.from, "to": wt.to});
        same(&got, &r[4], &format!("wallTop {} {} {} {}", r[0], r[1], r[2], r[3]));
    }
    for r in list(&o["ribs"]) {
        let t = shape(&o, r[0].as_str().unwrap_or(""));
        let p = &r[1];
        let mut ro = RibsOpts::default();
        if let Some(x) = p["direction"].as_str() {
            ro.direction = x.to_string();
        }
        for (k, slot) in [("shift", &mut ro.shift), ("count", &mut ro.count), ("spacing", &mut ro.spacing), ("step", &mut ro.step)] {
            if let Some(x) = p[k].as_f64() {
                *slot = x;
            }
        }
        ro.bed_z = p["bedZ"].as_f64();
        ro.solid = solid_opts(p);
        let got = match ribs(&t, &ro) {
            Ok((rs, tot)) => {
                json!({"ok": true, "ribs": rs.iter().map(|x| json!({"tris": tsum(&x.tris), "stats": stats_json(&x.stats), "line": line_json(&x.line)})).collect::<Vec<_>>(),
                "stats": {"length": tot.length, "height": tot.height, "volume": tot.volume, "teeth": tot.teeth, "spans": tot.spans, "ribs": tot.ribs}})
            }
            Err(c) => json!({"ok": false, "code": c}),
        };
        same(&got, &r[2], &format!("ribs {} {p}", r[0]));
    }
}
