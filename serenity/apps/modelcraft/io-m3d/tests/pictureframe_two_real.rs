//! picture-frame-two.js (0.17.0) with the real booleans: `layoutSolid` over 200 option sets (one frame, side by side, the hinged pair with its shells,
//! every refusal) and `standAt`, `openedRight` and `massOf` on the hinged shells, with print-solid.js `booleanTris` on manifold-3d 3.5.4 under node
//! (tests/data/pictureframe_two_real_oracle.json):  MC_APP=<modelcraft-0.17.0>/app node o_pf2b.mjs out.json <manifold-3d>/manifold.js
//! Triangles are compared as counts, signed volume, area, distinct corners and the box, to 1e-6. The cc-m3d test (tests/pictureframe_two.rs) has stand-in booleans.

use cc_io_m3d::gridbin_bool::BooleanTris;
use cc_m3d::pictureframe::{Extra, FrameOpts, HangSpot, TabSpot};
use cc_m3d::pictureframe_two::*;
use serde_json::{Value, json};

type Tri = [[f64; 3]; 3];

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/pictureframe_two_real_oracle.json")).unwrap_or(Value::Null)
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
fn opts(o: &Value) -> TwoOpts {
    TwoOpts {
        frame: FrameOpts {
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
        },
        extra: Extra {
            deep: false,
            edge_size: None,
            twin: false,
            hangers: o["hangers"].as_str().map(str::to_string),
            buttons: o["buttons"].as_bool().unwrap_or(false),
            play: o["play"].as_f64(),
            split: o["split"].as_bool().unwrap_or(false),
        },
        layout: o["layout"].as_str().map(str::to_string),
        middle_w: o["middleW"].as_f64().unwrap_or(f64::NAN),
        hinge_play: o["hingePlay"].as_f64(),
        knuckles: o["knuckles"].as_f64(),
        hinge_l: o["hingeL"].as_f64().unwrap_or(f64::NAN),
    }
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
fn or_empty(v: &Value) -> Value {
    if v.is_null() { json!([]) } else { v.clone() }
}
fn stand_value(a: &StandAt) -> Value {
    json!({"com": a.com, "footprint": a.footprint, "height": a.height, "margin": a.margin, "depth": a.depth, "stands": a.stands})
}
fn run_value(r: Option<Run>) -> Value {
    r.map_or(Value::Null, |r| json!({"from": r.from, "to": r.to}))
}

#[test]
fn layouts_with_real_booleans() {
    let o = oracle();
    let rows = list(&o["results"]);
    assert_eq!(rows.len(), 200);
    let (mut oks, mut errs, mut hinges, mut stood, mut sides_with_buttons) = (0, 0, 0, 0, 0);
    for (i, row) in rows.iter().enumerate() {
        let to = opts(&row["o"]);
        let at = format!("case {i} {}", row["o"]);
        let got = layout_solid(&to, Some(&mut BooleanTris));
        if let Some(e) = row.get("err") {
            let Err(err) = got else { panic!("{at}: JS refused ({e}), Rust built a frame") };
            let c = e["code"].as_str().unwrap_or("");
            let want = if c == "layout" { format!("layout: {}:", e["why"].as_str().unwrap_or("")) } else { format!("{c}:") };
            assert!(err.to_string().starts_with(&want), "{at}: {err} vs {e}");
            errs += 1;
            continue;
        }
        let r = got.unwrap_or_else(|e| panic!("{at}: Rust refused: {e}"));
        let w = &row["ok"];
        let st = &r.stats.frame;
        let mut stats = json!({
            "width": st.width, "depth": st.depth, "height": st.height, "triangles": st.triangles, "volume": st.volume, "flattened": st.flattened,
            "overhang": st.overhang, "bridge": st.bridge, "rabbetDepth": st.rabbet_depth, "rabbetW": st.rabbet_w, "rabbetH": st.rabbet_h,
            "windowW": st.window_w, "windowH": st.window_h, "backW": st.back_w, "mesh": st.mesh, "buttons": st.buttons, "buttonsLeft": st.buttons_left,
            "buttonsNarrow": st.buttons_narrow,
        });
        if let (Some(m), Some(obj)) = (r.stats.middle_w, stats.as_object_mut()) {
            obj.insert("middleW".into(), json!(m));
        }
        same(&stats, &w["stats"], &format!("{at}: stats"));
        same(&digest(&r.tris), &w["tris"], &format!("{at}: triangles"));
        let ws = &w["spots"];
        same(&spots_value(&r.spots.tabs), &or_empty(&ws["tabs"]), &format!("{at}: tabs"));
        same(&spots_value(&r.spots.buttons), &or_empty(&ws["buttons"]), &format!("{at}: buttons"));
        same(&json!(r.spots.hangs.iter().map(hang_value).collect::<Vec<_>>()), &or_empty(&ws["hangs"]), &format!("{at}: hangs"));
        same(&r.spots.hang.as_ref().map_or(Value::Null, hang_value), &ws["hang"], &format!("{at}: hang"));
        assert_eq!(r.rings.geom.kind, w["geom"]["kind"].as_str().unwrap_or(""), "{at}: kind");
        if let Some((a, b)) = &r.shells {
            hinges += 1;
            same(&json!({"a": digest(a), "b": digest(b)}), &w["shells"], &format!("{at}: shells"));
            let h = r.hinge.as_ref().expect("hinge");
            same(
                &json!({"axisZ": h.axis_z, "half": h.half, "R": h.r, "pinR": h.pin_r, "play": h.play, "n": h.n, "L": h.l, "w": h.w}),
                &w["hinge"],
                &format!("{at}: hinge"),
            );
            same(&run_value(r.stand), &w["stand"], &format!("{at}: stand"));
            stood += usize::from(r.stand.is_some());
            for c in list(&w["at"]) {
                let deg = f(&c, "w");
                same(&stand_value(&stand_at(a, b, h.axis_z, deg)), &c["r"], &format!("{at}: standAt {deg}"));
            }
            for c in list(&w["opened"]) {
                let deg = f(&c, "w");
                same(&digest(&opened_right(b, h.axis_z, deg)), &c["r"], &format!("{at}: openedRight {deg}"));
            }
            let (ma, mb) = (mass_of(a), mass_of(b));
            same(&json!({"a": {"volume": ma.0, "at": ma.1}, "b": {"volume": mb.0, "at": mb.1}}), &w["mass"], &format!("{at}: mass"));
        } else {
            assert!(w["shells"].is_null() && w["stand"] == json!("@undef"), "{at}: no shells");
        }
        sides_with_buttons += usize::from(to.layout.as_deref() == Some("side") && st.buttons > 0);
        oks += 1;
    }
    assert_eq!((oks, errs), (104, 96));
    assert!(hinges >= 30 && stood >= 5 && sides_with_buttons >= 6, "{hinges} {stood} {sides_with_buttons}");
}
