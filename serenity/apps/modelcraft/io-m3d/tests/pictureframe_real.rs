//! picture-frame-solid.js (0.17.0) with the real booleans: `frameSolid` over 255 option sets (tabs, keyholes, turn buttons, deep, twin, hostile), the
//! turn buttons' solids and `splitFrame` on 47 of the frames, with print-solid.js `booleanTris` on manifold-3d 3.5.4 under node
//! (tests/data/pictureframe_real_oracle.json):  MC_APP=<modelcraft-0.17.0>/app node o_pfs2.mjs out.json <manifold-3d>/manifold.js
//! The triangles are compared as counts, signed volume, area, the set of distinct corners (count and sums) and the box, to 1e-6 (the kernel's meshes are f32).
//! The tests in cc-m3d (tests/pictureframe_solid.rs) check the same module with stand-in booleans.

use cc_io_m3d::gridbin_bool::BooleanTris;
use cc_m3d::pictureframe::*;
use serde_json::{Value, json};

type Tri = [[f64; 3]; 3];

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/pictureframe_real_oracle.json")).unwrap_or(Value::Null)
}
fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(f64::NAN)
}
fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn opts(o: &Value) -> (FrameOpts, Extra) {
    let fo = FrameOpts {
        pic_w: f(o, "picW"),
        pic_h: f(o, "picH"),
        mould_w: f(o, "mouldW"),
        mould_h: f(o, "mouldH"),
        glass_t: f(o, "glassT"),
        mat_t: f(o, "matT"),
        back_t: f(o, "backT"),
        lip: f(o, "lip"),
        clear: f(o, "clear"),
        max_overhang: f(o, "maxOverhang"),
        profile: s(o, "profile"),
        edge: s(o, "edge"),
        outline: s(o, "outline"),
        corner_r: f(o, "cornerR"),
        n: o["n"].as_u64().unwrap_or(12) as usize,
        tabs: o["tabs"].as_f64().unwrap_or(0.0),
        hang: o["hang"].as_bool().unwrap_or(false),
    };
    let x = Extra {
        deep: o["deep"].as_bool().unwrap_or(false),
        edge_size: o["edgeSize"].as_f64(),
        twin: o["twin"].as_bool().unwrap_or(false),
        hangers: o["hangers"].as_str().map(str::to_string),
        buttons: o["buttons"].as_bool().unwrap_or(false),
        play: o["play"].as_f64(),
        split: false,
    };
    (fo, x)
}
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * (1.0 + a.abs().max(b.abs()))
}
/// The oracle's `digest(tris)`.
fn digest(t: &[Tri]) -> Value {
    let (mut vol, mut area) = (0.0, 0.0);
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut seen = std::collections::BTreeMap::<[i64; 3], [f64; 3]>::new();
    for [a, b, c] in t {
        vol += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        area += (u[1] * v[2] - u[2] * v[1]).hypot(u[2] * v[0] - u[0] * v[2]).hypot(u[0] * v[1] - u[1] * v[0]) / 2.0;
        for p in [a, b, c] {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
            // JS: Math.round(x * 1e6) (half up), the same key
            seen.insert([0, 1, 2].map(|k| (p[k] * 1e6 + 0.5).floor() as i64), *p);
        }
    }
    let us: Vec<f64> = (0..3).map(|k| seen.values().map(|p| p[k]).sum()).collect();
    json!({"tris": t.len(), "vol": vol, "area": area, "uv": seen.len(), "us": us, "lo": lo, "hi": hi})
}
fn same(got: &Value, want: &Value, at: &str) {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            assert!(close(a, b), "{at}: {a} vs {b}");
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{at}: length");
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                same(x, y, &format!("{at}[{i}]"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            for (k, y) in b {
                match a.get(k) {
                    Some(x) => same(x, y, &format!("{at}.{k}")),
                    None => assert!(y.is_null(), "{at}: missing {k}"),
                }
            }
        }
        (Value::Null, Value::Number(n)) => panic!("{at}: null vs {n}"),
        (x, y) => assert_eq!(x, y, "{at}"),
    }
}
fn spots_value(sp: &[TabSpot]) -> Value {
    json!(sp.iter().map(|b| json!({"x": b.x, "y": b.y, "nx": b.nx, "ny": b.ny})).collect::<Vec<_>>())
}
fn hang_value(h: &HangSpot) -> Value {
    json!({"x": h.x, "y": h.y, "dia": h.dia, "slot": h.slot})
}

#[test]
fn frame_solid_and_split_with_real_booleans() {
    let o = oracle();
    let rows = list(&o["results"]);
    assert_eq!(rows.len(), 255);
    let (mut oks, mut errs, mut splits, mut cut_frames) = (0, 0, 0, 0);
    for (i, row) in rows.iter().enumerate() {
        let (fo, x) = opts(&row["o"]);
        let at = format!("case {i} {}", row["o"]);
        let got = frame_solid_with(&fo, &x, Some(&mut BooleanTris));
        if let Some(e) = row.get("err") {
            let Err(err) = got else { panic!("{at}: JS refused ({e}), Rust built a frame") };
            let code = e["code"].as_str().unwrap_or("");
            assert!(err.to_string().starts_with(&format!("{code}:")), "{at}: {err} vs {e}");
            errs += 1;
            continue;
        }
        let fr = got.unwrap_or_else(|e| panic!("{at}: Rust refused: {e}"));
        let w = &row["ok"];
        let st = &fr.stats;
        let stats = json!({
            "width": st.width, "depth": st.depth, "height": st.height, "triangles": st.triangles, "volume": st.volume, "flattened": st.flattened,
            "overhang": st.overhang, "bridge": st.bridge, "rabbetDepth": st.rabbet_depth, "rabbetW": st.rabbet_w, "rabbetH": st.rabbet_h,
            "windowW": st.window_w, "windowH": st.window_h, "backW": st.back_w, "mesh": st.mesh, "buttons": st.buttons, "buttonsLeft": st.buttons_left,
            "buttonsNarrow": st.buttons_narrow,
        });
        same(&stats, &w["stats"], &format!("{at}: stats"));
        same(&digest(&fr.tris), &w["tris"], &format!("{at}: triangles"));
        let ws = &w["spots"];
        let sp = &fr.spots;
        same(&spots_value(&sp.tabs), &if ws["tabs"].is_null() { json!([]) } else { ws["tabs"].clone() }, &format!("{at}: tabs"));
        same(
            &spots_value(&sp.buttons),
            &if ws["buttons"].is_null() { json!([]) } else { ws["buttons"].clone() },
            &format!("{at}: buttons"),
        );
        same(
            &json!(sp.hangs.iter().map(hang_value).collect::<Vec<_>>()),
            &if ws["hangs"].is_null() { json!([]) } else { ws["hangs"].clone() },
            &format!("{at}: hangs"),
        );
        if fo.tabs > 0.0 || x.buttons || fo.hang || x.hangers.is_some() {
            cut_frames += 1;
        }
        if let Some(sw) = w.get("split").filter(|v| v.is_array()) {
            let pieces = split_frame(&fr, &mut BooleanTris, Some(12.0)).unwrap_or_else(|e| panic!("{at}: split refused: {e}"));
            let want = list(sw);
            assert_eq!(pieces.len(), want.len(), "{at}: pieces");
            for (p, wp) in pieces.iter().zip(&want) {
                same(
                    &json!({"index": p.index, "dx": p.dx, "dy": p.dy, "stats": {"triangles": p.stats.triangles, "volume": p.stats.volume}, "tris": digest(&p.tris)}),
                    wp,
                    &format!("{at}: piece"),
                );
            }
            splits += 1;
        }
        oks += 1;
    }
    assert_eq!((oks, errs), (141, 114));
    assert!(splits >= 40 && cut_frames >= 60, "{splits} splits, {cut_frames} frames with cuts");
}

#[test]
fn button_solids_with_real_booleans() {
    let o = oracle();
    let spot = |v: &Value| TabSpot { x: f(v, "x"), y: f(v, "y"), nx: f(v, "nx"), ny: f(v, "ny") };
    let rows = list(&o["helpers"]["solids"]);
    assert_eq!(rows.len(), 15);
    for r in rows {
        let m = button_solids(&spot(&r["b"]), f(&r, "play"), &mut BooleanTris).unwrap_or_else(|e| panic!("{r}: {e}"));
        for (name, t) in [("pocket", &m.pocket), ("pin", &m.pin), ("head", &m.head), ("bar", &m.bar)] {
            same(&digest(t), &r[name], name);
        }
    }
}
