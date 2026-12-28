//! bend.js, sheet-units.js, dim-style.js, saddle.js, curve.js, end-cut.js and edge-weld.js against the JS run under node. Oracle
//! data: tests/data/leaf_oracle.json, made with `node --import ./reg.mjs o_leaf.mjs leaf_oracle.json` (o_leaf.mjs imports those
//! modules of DetailCraft 0.17.0 and runs them on chosen, hostile and pseudo-random inputs; reg.mjs replaces i18n.js by a stub
//! whose `t(key, fills)` is `key#[["name","String(value)"],…]`). NaN and infinities are the strings "@nan", "@inf", "@-inf".

use cc_detail::geom::Frame;
use cc_detail::{bend, curve, dim_style, edge_weld, end_cut, saddle, sheet_units};
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/leaf_oracle.json")).unwrap_or(Value::Null)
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
fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn v3(v: &Value) -> [f64; 3] {
    [n(&v[0]), n(&v[1]), n(&v[2])]
}
fn v2s(a: [f64; 2], b: &Value, what: &str) {
    same(a[0], &b[0], what);
    same(a[1], &b[1], what);
}
fn v3s(a: [f64; 3], b: &Value, what: &str) {
    for i in 0..3 {
        same(a[i], &b[i], what);
    }
}
fn frame(v: &Value) -> Frame {
    Frame { o: v3(&v["o"]), x: v3(&v["x"]), u: v3(&v["u"]), v: v3(&v["v"]), len: n(&v["len"]) }
}

#[test]
fn bends() {
    let o = oracle();
    for c in arr(&o["bendClean"]) {
        let got = bend::clean_bends(&c["in"]);
        let want = arr(&c["out"]);
        assert_eq!(got.len(), want.len(), "{:?}", c["in"]);
        for (g, w) in got.iter().zip(want.iter()) {
            same(g.at, &w["at"], "at");
            same(g.angle, &w["angle"], "angle");
            match (g.r, w.get("r")) {
                (Some(r), Some(wr)) => same(r, wr, "r"),
                (None, None) => {}
                (g, w) => panic!("r {g:?} vs {w:?}"),
            }
        }
    }
    let rows = arr(&o["bends"]);
    assert_eq!(rows.len(), 39);
    let mut formed_checked = 0;
    for r in &rows {
        let list: Vec<bend::Bend> =
            arr(&r["s"]).iter().map(|b| bend::Bend { at: n(&b["at"]), angle: n(&b["angle"]), r: b.get("r").map(n) }).collect();
        let (l, t, off) = (n(&r["L"]), n(&r["t"]), n(&r["off"]));
        assert_eq!(bend::check(&list, l, t), r["check"].as_str(), "{:?}", r["s"]);
        let lay = bend::layout(&list, t, off);
        let wl = &r["lay"];
        let wb = arr(&wl["bends"]);
        assert_eq!(lay.bends.len(), wb.len());
        for (b, w) in lay.bends.iter().zip(wb.iter()) {
            for (g, k) in
                [(b.s0, "s0"), (b.s1, "s1"), (b.sg, "sg"), (b.rho, "rho"), (b.th, "th"), (b.angle, "angle"), (b.r, "r"), (b.at, "at")]
            {
                same(g, &w[k], k);
            }
            v2s(b.p, &w["P"], "P");
            v2s(b.c, &w["C"], "C");
            v2s(b.d, &w["d"], "d");
            v2s(b.n, &w["n"], "n");
        }
        v2s(lay.end.p, &wl["end"]["P"], "end P");
        v2s(lay.end.d, &wl["end"]["d"], "end d");
        v2s(lay.end.n, &wl["end"]["n"], "end n");
        same(lay.end.s, &wl["end"]["s"], "end s");
        let xs = [-5.0, 0.0, 10.0, 55.0, 99.0, 100.0, 101.0, 150.0, 199.5, 230.0, 300.0, 400.0];
        for (i, x) in xs.iter().enumerate() {
            let f = &r["formed"][i];
            same(*x, &f[0], "x");
            for (k, v) in [t / 2.0, -t / 2.0, 0.0].iter().enumerate() {
                v2s(bend::formed(&lay, *v, *x), &f[k + 1], "formed");
                formed_checked += 1;
            }
            same(bend::turn_at(&lay, *x), &r["turn"][i], "turn");
        }
        let side = bend::side_loop(&lay, t, l);
        let ws = arr(&r["side"]);
        assert_eq!(side.len(), ws.len());
        for (g, w) in side.iter().zip(ws.iter()) {
            v2s(*g, w, "side");
        }
    }
    assert!(formed_checked > 1000);
}

#[test]
fn sheet_units_text() {
    let o = oracle();
    for u in ["mm", "ftin"] {
        sheet_units::set_sheet_units(u);
        let w = &o["units"][u];
        assert_eq!(sheet_units::sheet_units(), s(&w["who"]));
        assert_eq!(sheet_units::weight_unit(), s(&w["wunit"]));
        for r in arr(&w["lens"]) {
            let v = n(&r[0]);
            assert_eq!(sheet_units::len_text(v), s(&r[1]), "{u} {v}");
            assert_eq!(sheet_units::tenth_text(v), s(&r[2]), "{u} {v}");
            assert_eq!(sheet_units::size_text(v, &cc_detail::js::num_to_string(v)), s(&r[3]), "{u} {v}");
            assert_eq!(sheet_units::inch_text(v / 25.4), s(&r[4]), "{u} {v}");
        }
        let mut finite = 0;
        for r in arr(&w["values"]) {
            let got = sheet_units::len_value(&s(&r[0]));
            same(got, &r[1], &format!("{u} {:?}", r[0]));
            if got.is_finite() {
                finite += 1;
            }
        }
        assert!(finite >= 10);
        for r in arr(&w["plates"]) {
            assert_eq!(sheet_units::plate_text(&s(&r[0])), s(&r[1]), "{u} {:?}", r[0]);
        }
        for r in arr(&w["unitText"]) {
            assert_eq!(sheet_units::unit_text(&s(&r[0])), s(&r[1]), "{u} {:?}", r[0]);
        }
        for r in arr(&w["weight"]) {
            let k = n(&r[0]);
            assert_eq!(sheet_units::weight_text(k, 1), s(&r[1]));
            assert_eq!(sheet_units::weight_text(k, 0), s(&r[2]));
            assert_eq!(sheet_units::weight_text(k, 3), s(&r[3]));
            assert_eq!(sheet_units::meters_text(k, 2), s(&r[4]));
            assert_eq!(sheet_units::meters_text(k, 1), s(&r[5]));
        }
        for r in arr(&w["head"]) {
            assert_eq!(sheet_units::head_text(&s(&r[0])), s(&r[1]), "{u} {:?}", r[0]);
        }
    }
    sheet_units::set_sheet_units("x");
    assert_eq!(sheet_units::sheet_units(), s(&o["unitsAfter"]));
    assert!(!sheet_units::ftin());
}

fn style_eq(g: &dim_style::DimStyle, w: &Value) {
    assert_eq!(g.style, s(&w["style"]));
    same(g.h, &w["h"], "h");
    assert_eq!(g.group, w["group"].as_bool().unwrap_or(false));
    assert_eq!(g.holes, w["holes"].as_bool().unwrap_or(false));
    assert_eq!(g.edges, w["edges"].as_bool().unwrap_or(false));
    assert_eq!(g.heights, w["heights"].as_bool().unwrap_or(false));
    assert_eq!(g.overall, w["overall"].as_bool().unwrap_or(false));
}
#[test]
fn dim_styles() {
    let o = oracle();
    for c in arr(&o["dims"]) {
        style_eq(&dim_style::clean_dims(&c["in"]), &c["clean"]);
        dim_style::with_dims(&c["in"], || {
            let w = &c["within"];
            style_eq(&dim_style::dim_style(), &w["s"]);
            for (i, nat) in ["need", "always", "x"].iter().enumerate() {
                assert_eq!(dim_style::row_ord(nat), s(&w["ord"][i]));
            }
            same(dim_style::spread(10.0), &w["spread"], "spread");
            for (i, has) in [true, false].iter().enumerate() {
                let want: Vec<String> = arr(&w["off"][i]).iter().map(s).collect();
                let got: Vec<String> = dim_style::off_notes(*has).iter().map(|x| x.to_string()).collect();
                assert_eq!(got, want);
            }
        });
        style_eq(&dim_style::dim_style(), &c["after"]);
    }
}

fn saddle_eq(g: &saddle::Saddle, w: &Value) {
    assert_eq!(g.end, s(&w["end"]));
    for (a, k) in [(g.d, "d"), (g.angle, "angle"), (g.turn, "turn"), (g.offset, "offset"), (g.shift, "shift"), (g.gap, "gap")] {
        same(a, &w[k], k);
    }
}
#[test]
fn saddles() {
    let o = oracle();
    let mut some = 0;
    for c in arr(&o["saddleClean"]) {
        match (saddle::clean_saddle(&c["in"]), &c["out"]) {
            (None, Value::Null) => {}
            (Some(g), w) => {
                saddle_eq(&g, w);
                some += 1;
            }
            (None, w) => panic!("{:?} vs {w}", c["in"]),
        }
    }
    assert!(some >= 3);
    for c in arr(&o["saddleFace"]) {
        let cut = saddle::clean_saddle(&c["c"]).expect("cut");
        let f = saddle::saddle_face(&cut, 1000.0);
        same(f.r, &c["S"]["R"], "R");
        v3s(f.a, &c["S"]["A"], "A");
        v3s(f.p, &c["S"]["P"], "P");
        same(f.s, &c["S"]["s"], "s");
        for r in arr(&c["x"]) {
            same(saddle::saddle_x(&f, n(&r[0]), n(&r[1])), &r[2], "x");
            assert_eq!(saddle::saddle_misses(&f, n(&r[0]), n(&r[1])), r[3].as_bool().unwrap_or(false));
        }
        let rows = saddle::unroll(60.3, 1500.0, &cut.end, Some(&f), 12);
        let w = arr(&c["unroll"]);
        assert_eq!(rows.len(), w.len());
        for (g, r) in rows.iter().zip(w.iter()) {
            same(g.deg, &r["deg"], "deg");
            same(g.arc, &r["arc"], "arc");
            same(g.back, &r["back"], "back");
        }
    }
    assert!(saddle::unroll(60.0, 100.0, "start", None, 24).is_empty());
    assert!(arr(&o["unrollNone"]).is_empty());
    let mut fits = 0;
    for c in arr(&o["fit"]) {
        let a = saddle::FitA { e: v3(&c["a"]["E"]), x: v3(&c["a"]["x"]), u: v3(&c["a"]["u"]), v: v3(&c["a"]["v"]), s: n(&c["a"]["s"]) };
        let b = saddle::FitB { o: v3(&c["b"]["o"]), x: v3(&c["b"]["x"]), d: n(&c["b"]["d"]) };
        match (saddle::saddle_fit(&a, &b), &c["out"]) {
            (None, Value::Null) => {}
            (Some(g), w) => {
                saddle_eq(&g, w);
                fits += 1;
            }
            (None, w) => panic!("fit none vs {w}"),
        }
    }
    assert!(fits >= 8);
}

#[test]
fn curves() {
    let o = oracle();
    for c in arr(&o["curveClean"]) {
        match (curve::clean_curve(&c["in"]), &c["out"]) {
            (None, Value::Null) => {}
            (Some(g), w) => {
                same(g.rise, &w["rise"], "rise");
                assert_eq!(g.axis, s(&w["axis"]));
            }
            (None, w) => panic!("curve none vs {w}"),
        }
    }
    for c in arr(&o["curveMath"]) {
        same(curve::radius_of(n(&c["c"]), n(&c["s"])), &c["r"], "radius");
        assert_eq!(curve::rise_fits(n(&c["c"]), n(&c["s"])), c["fits"].as_bool().unwrap_or(false));
    }
    for c in arr(&o["riseOfRadius"]) {
        match (curve::rise_of_radius(n(&c["c"]), n(&c["r"])), &c["out"]) {
            (None, Value::Null) => {}
            (Some(g), w) => same(g, w, "riseOfRadius"),
            (None, w) => panic!("{w}"),
        }
    }
    let mut arcs = 0;
    for c in arr(&o["arc"]) {
        let (start, end) = if c["start"].is_null() { ([0.0, 0.0, 0.0], [1000.0, 0.0, 0.0]) } else { (v3(&c["start"]), v3(&c["end"])) };
        let rot = if c["rot"].is_null() { f64::NAN } else { n(&c["rot"]) };
        let got = curve::arc_through(start, end, rot, &s(&c["axis"]), v3(&c["p"]));
        match got {
            curve::ArcThrough::Error(e) => assert_eq!(c["out"]["error"].as_str(), Some(e), "{:?}", c),
            curve::ArcThrough::Arc { rise, axis, rotation } => {
                same(rise, &c["out"]["rise"], "rise");
                assert_eq!(axis, s(&c["out"]["axis"]));
                same(rotation, &c["out"]["rotation"], "rotation");
                arcs += 1;
            }
        }
    }
    assert!(arcs >= 15);
    let mut made = 0;
    for c in arr(&o["partCurve"]) {
        let cv = if c["cv"].is_null() { None } else { curve::clean_curve(&c["cv"]) };
        let got = curve::part_curve(cv.as_ref(), n(&c["L0"]), n(&c["a"]), n(&c["len"]));
        match (&got, &c["c"]) {
            (None, Value::Null) => {
                assert!(curve::roll_data(n(&c["len"]), None).is_none() && c["roll"].is_null());
            }
            (Some(g), w) => {
                made += 1;
                same(g.r, &w["R"], "R");
                same(g.x0, &w["x0"], "x0");
                same(g.dev, &w["dev"], "dev");
                same(curve::cut_length(n(&c["len"]), Some(g)), &c["cutLength"], "cutLength");
                let len = n(&c["len"]);
                let f = cc_detail::geom::frame([0.0, 0.0, 0.0], [len, 0.0, 0.0], 0.0);
                for b in arr(&c["bend"]) {
                    let (u, v, x) = (n(&b["in"][0]), n(&b["in"][1]), n(&b["in"][2]));
                    v3s(curve::bend_point(g, u, v, x), &b["bp"], "bend");
                    // endX of a part with no end cuts: 0 and the length
                    let endx = |e: &str, _u: f64, _v: f64| if e == "start" { 0.0 } else { len };
                    v3s(curve::rolled_point(g, &f, 3.0, &endx, x, u, v), &b["rp"], "rolled");
                    same(curve::turn_at(g, x), &b["turn"], "turn");
                    same(curve::along_part(len, Some(g), x), &b["along"], "along");
                }
                let st = curve::stations(g, 0.0, len);
                let ws = arr(&c["stations"]);
                assert_eq!(st.len(), ws.len());
                for (a, b) in st.iter().zip(ws.iter()) {
                    same(*a, b, "station");
                }
                same(curve::arc_between(g, 10.0, len - 10.0), &c["between"], "between");
                let rd = curve::roll_data(len, Some(g)).expect("roll");
                for (a, k) in [(rd.r, "R"), (rd.chord, "chord"), (rd.rise, "rise"), (rd.dev, "dev"), (rd.side, "side")] {
                    same(a, &c["roll"][k], k);
                }
                assert_eq!(rd.axis, s(&c["roll"]["axis"]));
            }
            (None, w) => panic!("partCurve none vs {w}"),
        }
    }
    assert!(made >= 8);
}

#[test]
fn end_cuts_and_edge_welds() {
    let o = oracle();
    for c in arr(&o["endcut"]) {
        let p = &c["p"];
        let cut = |e: &str| {
            let k = &p["endCuts"][e];
            if k.is_null() || p["endCuts"].is_null() {
                None
            } else {
                Some(end_cut::EndCut { ku: n(&k["ku"]), kv: n(&k["kv"]), saddle: !k["saddle"].is_null() })
            }
        };
        let x0 = |e: &str| n(&p["endCuts"][e]["x0"]);
        let kinds = s(&p["profile"]["kind"]);
        let endx = |e: &str, u: f64, v: f64| {
            let k = &p["endCuts"][e];
            if p["endCuts"].is_null() || k.is_null() {
                if e == "start" { 0.0 } else { n(&p["length"]) }
            } else {
                x0(e) + n(&k["ku"]) * u + n(&k["kv"]) * v
            }
        };
        let part = end_cut::CutPart {
            kind: &kinds,
            width: n(&p["profile"]["width"]),
            depth: n(&p["profile"]["depth"]),
            length: n(&p["length"]),
            cuts: [cut("start"), cut("end")],
            end_x: &endx,
        };
        let got: Vec<String> = end_cut::end_cut_notes(&part, &|e| format!("shopdwg.end.{e}"))
            .iter()
            .map(|(a, b)| match b {
                Some(b) => format!("{} {}", a.stub(), b.stub()),
                None => a.stub(),
            })
            .collect();
        // the JS stub's `t` makes the end word `shopdwg.end.<end>` with no fills: the same text fills the note
        let want: Vec<String> = arr(&c["out"]).iter().map(s).collect();
        assert_eq!(got.len(), want.len(), "{p}");
        for (g, w) in got.iter().zip(want.iter()) {
            assert_eq!(g, w);
        }
    }
    for c in arr(&o["edgeClean"]) {
        match (edge_weld::clean_edge_weld(&c["in"]), &c["out"]) {
            (None, Value::Null) => {}
            (Some(g), w) => {
                assert_eq!(g.on, s(&w["on"]));
                same(g.edge, &w["edge"], "edge");
                same(g.from, &w["from"], "from");
                same(g.length, &w["length"], "length");
                same(g.size, &w["size"], "size");
                assert_eq!(g.side, s(&w["side"]));
            }
            (None, w) => panic!("{:?} vs {w}", c["in"]),
        }
    }
    let plates = arr(&o["plates"]);
    let mut paths = 0;
    for c in arr(&o["edgeWelds"]) {
        let p = &plates[c["pi"].as_u64().unwrap_or(0) as usize];
        let fr = frame(&p["frame"]);
        let pr = edge_weld::PlateRef {
            outline: p.get("outline").filter(|v| v.is_object()),
            length: n(&p["length"]),
            b: n(&p["profile"]["b"]),
            t: n(&p["profile"]["t"]),
            frame: &fr,
            voff: n(&p["voff"]),
            is_plate: p["type"] == "plate",
        };
        let w = &c["w"];
        let ew = edge_weld::EdgeWeld {
            on: "m1".into(),
            edge: n(&w["edge"]),
            from: n(&w["from"]),
            length: n(&w["length"]),
            size: n(&w["size"]),
            side: if w["side"] == "far" { "far" } else { "near" },
        };
        same(edge_weld::edge_length(&pr, ew.edge), &c["len"], "len");
        match (edge_weld::edge_weld_path(&pr, &ew), &c["path"]) {
            (None, Value::Null) => {}
            (Some(g), wp) => {
                paths += 1;
                assert_eq!(g.pts.len(), arr(&wp["pts"]).len());
                for (a, b) in g.pts.iter().zip(arr(&wp["pts"]).iter()) {
                    v3s(*a, b, "pts");
                }
                same(g.length, &wp["length"], "length");
                v3s(g.mid, &wp["mid"], "mid");
            }
            (None, wp) => panic!("path none vs {wp}"),
        }
        if !c["mirror"].is_null() {
            let m = edge_weld::mirror_edge_weld(&ew, &pr);
            same(m.edge, &c["mirror"]["edge"], "m edge");
            same(m.from, &c["mirror"]["from"], "m from");
            same(m.length, &c["mirror"]["length"], "m length");
        }
    }
    assert!(paths >= 20);
}
