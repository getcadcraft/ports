//! JS-oracle tests for `cc_m3d::pictureframe_two` against picture-frame-two.js of ModelCraft 0.17.0 under Node: `layoutSolid` over 200 option sets
//! (one, side by side with tabs, turn buttons and hangers, the hinged pair, and every refusal with its `why`), then `standAt`, `openedRight` and
//! `massOf` on the hinged shells, and `standRange`, `standAt` and `massOf` on five pairs of closed slabs.
//! The booleans are stand-ins that both sides share (`cut(a, b)` = a followed by b, `join` = the lists one after the other); the real
//! booleans are the caller's (manifold-3d is not run under Node here).
//! Oracle: `MC_APP=<ModelCraft 0.17.0 app folder> node o_pf2.mjs data/pictureframe_two_oracle.json`.

mod m4common;
use cc_m3d::error::Res;
use cc_m3d::gridbin::BoolOps;
use cc_m3d::pictureframe::{Extra, FrameOpts, HangSpot, TabSpot, prism};
use cc_m3d::pictureframe_two::*;
use m4common::same;
use serde_json::{Value, json};

type Tri = [[f64; 3]; 3];

struct Stand;
impl BoolOps for Stand {
    fn join(&mut self, parts: &[Vec<Tri>]) -> Res<Vec<Tri>> {
        Ok(parts.iter().flatten().copied().collect())
    }
    fn cut(&mut self, keep: &[Tri], cutters: &[Tri]) -> Res<Vec<Tri>> {
        Ok(keep.iter().chain(cutters).copied().collect())
    }
}
fn oracle() -> Value {
    serde_json::from_str(include_str!("data/pictureframe_two_oracle.json")).expect("oracle")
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
fn summary(t: &[Tri]) -> Value {
    let (mut sm, mut w, mut k) = (0.0, 0.0, 0usize);
    for tri in t {
        for p in tri {
            for c in p {
                sm += c;
                w += c * ((k % 13) + 1) as f64;
                k += 1;
            }
        }
    }
    json!({"n": t.len(), "s": sm, "w": w, "first": t.first(), "last": t.last()})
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
fn layouts_over_the_option_sets() {
    let o = oracle();
    let rows = list(&o["results"]);
    assert_eq!(rows.len(), 200);
    let (mut oks, mut errs, mut hinges, mut stood, mut sides_with_buttons) = (0, 0, 0, 0, 0);
    for (i, row) in rows.iter().enumerate() {
        let to = opts(&row["o"]);
        let at = format!("case {i} {}", row["o"]);
        let got = layout_solid(&to, Some(&mut Stand));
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
        same(&summary(&r.tris), &w["tris"], &format!("{at}: triangles"));
        let ws = &w["spots"];
        same(&spots_value(&r.spots.tabs), &or_empty(&ws["tabs"]), &format!("{at}: tabs"));
        same(&spots_value(&r.spots.buttons), &or_empty(&ws["buttons"]), &format!("{at}: buttons"));
        same(&json!(r.spots.hangs.iter().map(hang_value).collect::<Vec<_>>()), &or_empty(&ws["hangs"]), &format!("{at}: hangs"));
        same(&r.spots.hang.as_ref().map_or(Value::Null, hang_value), &ws["hang"], &format!("{at}: hang"));
        assert_eq!(r.rings.geom.kind, w["geom"]["kind"].as_str().unwrap_or(""), "{at}: kind");
        if let Some((a, b)) = &r.shells {
            hinges += 1;
            same(&json!({"a": summary(a), "b": summary(b)}), &w["shells"], &format!("{at}: shells"));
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
                same(&summary(&opened_right(b, h.axis_z, deg)), &c["r"], &format!("{at}: openedRight {deg}"));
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

#[test]
fn standing_on_closed_slabs_and_constants() {
    let o = oracle();
    let c = &o["consts"];
    assert_eq!(LAYOUTS, ["one", "side", "hinge"]);
    for (v, k) in [
        (HINGE.r, "R"),
        (HINGE.pin_r, "pinR"),
        (HINGE.min_n, "minN"),
        (HINGE.max_n, "maxN"),
        (HINGE.n, "n"),
        (HINGE.play, "play"),
        (HINGE.play_min, "playMin"),
        (HINGE.play_max, "playMax"),
        (HINGE.min_w, "minW"),
        (HINGE.share, "share"),
    ] {
        same(&json!(v), &c["HINGE"][k], k);
    }
    same(&json!(STAND_TIP), &c["STAND_TIP"], "STAND_TIP");
    for w in list(&c["widths"]) {
        let mut t = TwoOpts::default();
        t.frame.lip = f(&w[0], "lip");
        t.middle_w = w[0]["middleW"].as_f64().unwrap_or(f64::NAN);
        same(&json!(middle_width(&t)), &w[1], &format!("middleWidth {w}"));
    }
    let bx = |b: &Value| {
        let n = |i: usize| b[i].as_f64().unwrap_or(0.0);
        prism(&[[n(0), n(1)], [n(3), n(1)], [n(3), n(4)], [n(0), n(4)]], n(2), n(5))
    };
    let mut ran = 0;
    for r in list(&o["stands"]) {
        let (a, b, az) = (bx(&r["pa"]), bx(&r["pb"]), f(&r, "az"));
        let (ma, mb) = (mass_of(&a), mass_of(&b));
        same(&json!({"a": {"volume": ma.0, "at": ma.1}, "b": {"volume": mb.0, "at": mb.1}}), &r["mass"], "mass");
        same(&run_value(stand_range(&a, &b, az)), &r["range"], &format!("range {}", r["pa"]));
        ran += usize::from(!r["range"].is_null());
        for q in list(&r["at"]) {
            same(&stand_value(&stand_at(&a, &b, az, f(&q, "w"))), &q["r"], &format!("at {}", q["w"]));
        }
    }
    assert!(ran >= 2, "{ran}");
}
