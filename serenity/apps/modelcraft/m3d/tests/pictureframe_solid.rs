//! JS-oracle tests for `cc_m3d::pictureframe` against picture-frame-solid.js of ModelCraft 0.17.0 under Node: `frameSolid` over 255 option sets
//! (every outline, tabs, one or two keyholes, turn buttons with their play, a deeper rabbet, the twin width limit, and the refusals), the places
//! `buttonSpots` picks again with a plan and for a split frame, `buttonsFit`, `barOutline`, `buttonSolids`, `prism` and `cylinder`.
//! The booleans are stand-ins that both sides share (`cut(a, b)` = a followed by b, `join` = the lists one after the other), so every cutter's
//! triangles show in the result and the order of the cuts is kept; the real booleans are the caller's (manifold-3d is not run under Node here).
//! Oracle: `MC_APP=<ModelCraft 0.17.0 app folder> node o_pfs.mjs data/pictureframe_solid_oracle.json`.

mod m4common;
use cc_m3d::error::Res;
use cc_m3d::gridbin::BoolOps;
use cc_m3d::pictureframe::*;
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
    serde_json::from_str(include_str!("data/pictureframe_solid_oracle.json")).expect("oracle")
}
fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(f64::NAN)
}
fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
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
/// The oracle's `sum(tris)`: count, sum of coordinates, weighted sum, first and last triangle.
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
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

#[test]
fn frame_solid_over_the_option_sets() {
    let o = oracle();
    let rows = list(&o["results"]);
    assert_eq!(rows.len(), 255);
    let (mut oks, mut errs, mut with_buttons, mut two) = (0, 0, 0, 0);
    for (i, row) in rows.iter().enumerate() {
        let (fo, x) = opts(&row["o"]);
        let at = format!("case {i} {}", row["o"]);
        let got = frame_solid_with(&fo, &x, Some(&mut Stand));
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
        same(&summary(&fr.tris), &w["tris"], &format!("{at}: triangles"));
        // the places: absent in the oracle = empty here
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
        same(&sp.hang.as_ref().map_or(Value::Null, hang_value), &ws["hang"], &format!("{at}: hang"));
        // the rings
        let g = &fr.rings.geom;
        let wg = &w["geom"];
        assert_eq!(g.kind, wg["kind"].as_str().unwrap_or(""), "{at}");
        same(&json!([g.a, g.b]), &json!([wg["a"], wg["b"]]), &format!("{at}: geom"));
        if g.kind == "rounded" {
            same(&json!(g.r), &wg["R"], &format!("{at}: R"));
        }
        if g.kind == "arch" {
            same(&json!(g.yc), &wg["yc"], &format!("{at}: yc"));
        }
        let sc = &fr.rings.sec;
        same(&json!({"pts": sc.pts, "depth": sc.depth, "sr": sc.sr, "z0": sc.z0}), &w["sec"], &format!("{at}: section"));
        assert_eq!(fr.rings.outer.len() as i64, w["outer"].as_i64().unwrap_or(-1), "{at}: outer");
        // the button places again, with a plan and for a split frame
        for run in list(&w["spotsAgain"]) {
            let plan = run["plan"].as_array().map(|a| {
                let n = |i: usize| a.get(i).and_then(Value::as_u64).unwrap_or(0) as usize;
                [n(0), n(1), n(2), n(3)]
            });
            let split = run["split"].as_bool().unwrap_or(false);
            let play = x.play.unwrap_or(0.3);
            let r = button_spots(g, &fo, split, sc, play, &sp.hangs, plan);
            same(&json!({"spots": spots_value(&r.spots), "left": r.left}), &run["r"], &format!("{at}: buttonSpots {run}"));
        }
        with_buttons += usize::from(st.buttons > 0);
        two += usize::from(sp.hangs.len() == 2);
        oks += 1;
    }
    assert_eq!((oks, errs), (141, 114));
    assert!(with_buttons >= 50 && two >= 15, "{with_buttons} {two}");
}

#[test]
fn buttons_prisms_and_cylinders() {
    let o = oracle();
    let h = &o["helpers"];
    for r in list(&h["fit"]) {
        let (fo, _) = opts(
            &json!({"picW": 100, "picH": 100, "mouldW": r[0]["mouldW"], "mouldH": 10, "glassT": 2, "matT": 0, "backT": 3, "lip": r[0]["lip"], "clear": r[0]["clear"], "maxOverhang": 45,
            "profile": "flat", "edge": "square", "outline": "rect", "cornerR": 10}),
        );
        assert_eq!(buttons_fit(&fo), r[1].as_bool().unwrap_or(false), "{r}");
    }
    let b = &h["BUTTON"];
    for (v, k) in [
        (BUTTON.w, "w"),
        (BUTTON.len, "len"),
        (BUTTON.t, "t"),
        (BUTTON.pin_r, "pinR"),
        (BUTTON.head_t, "headT"),
        (BUTTON.head_over, "headOver"),
        (BUTTON.wall, "wall"),
        (BUTTON.play_min, "playMin"),
        (BUTTON.play_max, "playMax"),
    ] {
        same(&json!(v), &b[k], k);
    }
    let spot = |v: &Value| TabSpot { x: f(v, "x"), y: f(v, "y"), nx: f(v, "nx"), ny: f(v, "ny") };
    for r in list(&h["bars"]) {
        let b = spot(&r["b"]);
        same(&json!(bar_outline(&b, false)), &r["bar0"], "bar 0");
        same(&json!(bar_outline(&b, true)), &r["bar1"], "bar 1");
    }
    for r in list(&h["solids"]) {
        let m = button_solids(&spot(&r["b"]), f(&r, "play"), &mut Stand).expect("solids");
        for (name, t) in [("pocket", &m.pocket), ("pin", &m.pin), ("head", &m.head), ("bar", &m.bar)] {
            same(&summary(t), &r[name], &format!("solids {name} {}", r["play"]));
        }
    }
    for r in list(&h["prisms"]) {
        let p: Vec<[f64; 2]> = list(&r["p"]).iter().map(|q| [q[0].as_f64().unwrap_or(0.0), q[1].as_f64().unwrap_or(0.0)]).collect();
        same(&summary(&prism(&p, f(&r, "a"), f(&r, "b"))), &r["r"], "prism");
    }
    for r in list(&h["cyls"]) {
        let p = |k: &str| [r[k][0].as_f64().unwrap_or(0.0), r[k][1].as_f64().unwrap_or(0.0), r[k][2].as_f64().unwrap_or(0.0)];
        let seg = r["seg"].as_u64().unwrap_or(16) as usize;
        same(&summary(&cylinder(p("a"), p("b"), f(&r, "r"), seg)), &r["r2"], "cylinder");
    }
}
