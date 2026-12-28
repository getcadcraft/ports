//! rc/barlaps.js against the JS run under node. Oracle data: tests/data/rc_barlaps_oracle.json, made with
//! `node --import ./reg.mjs o_barlaps.mjs rc_barlaps_oracle.json` (o_barlaps.mjs imports app/rc/barlaps.js, bars.js and rebar.js of
//! DetailCraft 0.17.0; eight centre lines, one radius or one per corner, hostile lap plans, three design settings, bars #8 and H25, hooks
//! and cranks at laps; every case's expected value is what the JS returned).

mod common;
use cc_detail::rc::barlaps::{self as bl, BarLine, EndHook, LapCrank, LapOpts, Loc, Shape, Solved};
use cc_detail::rc::bars::Rc;
use cc_detail::rebar::bar;
use common::{arr, close, deq, n, pts, v3};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/rc_barlaps_oracle.json")).unwrap_or(Value::Null)
}
fn rc_of(v: &Value) -> Rc {
    match v {
        Value::Array(a) => Rc::Each(a.iter().map(n).collect()),
        x => Rc::One(n(x)),
    }
}
fn rc_json(r: &Rc) -> Value {
    match r {
        Rc::One(x) => json!(x),
        Rc::Each(v) => json!(v),
    }
}
fn line_json(l: &BarLine) -> Value {
    json!({
        "total": l.total,
        "straights": l.straights.iter().map(|s| json!({ "n": s.n, "i": s.i, "s0": s.s0, "s1": s.s1, "a": s.a, "b": s.b, "dir": s.dir })).collect::<Vec<_>>(),
        "bends": l.bends.iter().map(|b| json!({ "s0": b.s0, "s1": b.s1, "i": b.i, "r": b.r, "c": b.c, "a": b.a, "b": b.b, "angle": b.angle, "wide": b.wide })).collect::<Vec<_>>(),
        "pts": l.pts,
        "rc": rc_json(&l.rc),
    })
}
fn solved_json(s: &Solved) -> Value {
    match s {
        Solved::Ok(c) => json!({ "ok": true, "centres": c }),
        Solved::No(None) => json!({ "ok": false, "straight": null }),
        Solved::No(Some(w)) => json!({ "ok": false, "straight": { "n": w.n, "len": w.len, "need": w.need } }),
    }
}
fn hook_of(h: &Value) -> Option<EndHook> {
    h.is_object().then(|| EndHook { angle: n(&h["angle"]), tail: n(&h["tail"]), u: v3(&h["u"]) })
}
fn hook_json(h: &Option<EndHook>) -> Value {
    h.as_ref().map_or(Value::Null, |h| json!({ "angle": h.angle, "tail": h.tail, "u": h.u }))
}

#[test]
fn clean_plans() {
    let o = oracle();
    for r in arr(&o["cleanLap"]) {
        deq(&bl::clean_bar_lap(&r["in"]).to_json(), &r["out"], &r["in"].to_string());
    }
    for r in arr(&o["setShare"]) {
        let lists: Vec<Vec<f64>> = arr(&r["l"]).iter().map(|l| arr(l).iter().map(n).collect()).collect();
        assert!(close(bl::set_share(&lists, n(&r["L"])), n(&r["out"])));
    }
    for r in arr(&o["flatten"]) {
        let got = bl::flatten(&pts(&r["p"]));
        match (got, &r["out"]) {
            (None, w) => assert_eq!(w["ok"], false, "{r}"),
            (Some(f), w) => {
                assert_eq!(w["ok"], true, "{r}");
                deq(&json!({ "o": f.o, "x": f.x, "y": f.y }), &w["frame"], "frame");
                deq(&json!(f.pts), &w["pts"], "pts");
            }
        }
    }
}

#[test]
fn lines_zones_solves_pieces() {
    let o = oracle();
    let rows = arr(&o["line"]);
    assert_eq!(rows.len(), 16);
    let (mut solved, mut refused, mut stops, mut besides) = (0, 0, 0, 0);
    for r in &rows {
        let what = format!("{} {}", r["ln"], r["rn"]);
        let p = pts(&r["pts"]);
        let rc = rc_of(&r["rc"]);
        let line = bl::bar_line(&p, &rc, n(&r["wide"]));
        deq(&line_json(&line), &r["line"], &what);
        let mut hooked = line.clone();
        hooked.hooked = [true, false];
        let zj = |l: &BarLine| json!(bl::no_lap_zones(l, 100.0).iter().map(|z| json!({ "from": z.from, "to": z.to })).collect::<Vec<_>>());
        deq(&zj(&hooked), &r["z"], &what);
        deq(&zj(&line), &r["z2"], &what);
        let rooms: Vec<Value> = [(900.0, 100.0), (1200.0, 250.0)].iter().map(|(l, c)| json!(bl::lap_room(&line, *l, *c))).collect();
        deq(&json!(rooms), &r["rooms"], &what);
        let snaps: Vec<Value> =
            [(900.0, 100.0, 0.0), (900.0, 100.0, 7000.0), (900.0, 100.0, 30000.0), (1200.0, 250.0, 9000.0), (1200.0, 250.0, 14000.0)]
                .iter()
                .map(|(l, c, x)| json!(bl::snap_place(&line, *l, *c, *x)))
                .collect();
        deq(&json!(snaps), &r["snaps"], &what);
        for s in arr(&r["solves"]) {
            let a = arr(&s["a"]);
            let (l, stock, clear) = (n(&a[0]), n(&a[1]), n(&a[2]));
            if a.len() == 4 {
                // the preferred places, the count 0 and the count one over
                let l2 = line.clone();
                let base = bl::solve_laps(&l2, l, stock, clear, None, None);
                let Solved::Ok(c) = base else { panic!("base") };
                let pref: Vec<f64> = c.iter().map(|x| x + 100.0).collect();
                deq(&solved_json(&bl::solve_laps(&l2, l, stock, clear, Some(&pref), Some(c.len()))), &s["r"], &what);
                deq(&solved_json(&bl::solve_laps(&l2, l, stock, clear, None, Some(0))), &s["r0"], &what);
                deq(&solved_json(&bl::solve_laps(&l2, l, stock, clear, None, Some(c.len() + 1))), &s["r1"], &what);
            } else {
                let got = bl::solve_laps(&line, l, stock, clear, None, None);
                if matches!(got, Solved::Ok(_)) {
                    solved += 1;
                } else {
                    refused += 1;
                }
                deq(&solved_json(&got), &s["r"], &format!("{what} {a:?}"));
                let mut l3 = line.clone();
                l3.adds = [200.0, 150.0];
                deq(&solved_json(&bl::solve_laps(&l3, l, stock, clear, None, None)), &s["r2"], &format!("{what} adds {a:?}"));
            }
        }
        for d in arr(&r["drags"]) {
            let a = arr(&d["a"]);
            let others: Vec<f64> = arr(&a[4]).iter().map(n).collect();
            let got = bl::drag_lap(&line, n(&a[0]), n(&a[1]), n(&a[2]), n(&a[3]), &others);
            if got.stop.is_some() {
                stops += 1;
            }
            deq(&json!({ "at": got.at, "stop": got.stop }), &d["r"], &format!("{what} drag {a:?}"));
        }
        for q in arr(&r["pts2"]) {
            let at = bl::point_at(&line, n(&q["s"]));
            if q["r"] == "throw" {
                continue;
            }
            let qn = at.q.map(|k| line.straights[k].n);
            deq(&json!({ "p": at.p, "dir": at.dir, "arc": at.arc.is_some(), "q": qn }), &q["r"], &format!("{what} at {}", q["s"]));
        }
        let want_rc = |v: &Value| if let Value::Array(_) = v { Some(rc_of(v)) } else { None };
        let _ = want_rc;
        for c in arr(&r["cuts"]) {
            let def = if matches!(rc, Rc::One(_)) {
                match &rc {
                    Rc::One(x) => Some(*x),
                    _ => None,
                }
            } else {
                None
            };
            if c["r"] == "throw" {
                continue;
            }
            let got = bl::cut_piece(&line, n(&c["a"]), n(&c["b"]), def);
            deq(&json!({ "pts": got.pts, "shape": got.shape, "rc": rc_json(&got.rc) }), &c["r"], &format!("{what} cut {c}"));
        }
        for c in arr(&r["cuts2"]) {
            let got = bl::cut_piece(&line, n(&c["a"]), n(&c["b"]), Some(60.0));
            deq(&json!({ "pts": got.pts, "shape": got.shape, "rc": rc_json(&got.rc) }), &c["r"], &format!("{what} cut2 {c}"));
        }
        let pc = bl::cut_piece(&line, 0.0, line.total, Some(60.0));
        for b in arr(&r["besides"]) {
            if b["r"] == "throw" {
                continue;
            }
            besides += 1;
            let at = n(&b["at"]);
            let side = b["side"].as_str().unwrap_or("");
            let (p1, r1) = bl::beside_piece(&pc.pts, Some(&pc.rc), &line, 25.0, side, at, 300.0);
            deq(&json!({ "pts": p1, "rc": rc_json(&r1) }), &b["r"], &format!("{what} beside {b}"));
            let (p2, r2) = bl::beside_piece(&pc.pts, None, &line, 25.0, side, at, 0.0);
            deq(&json!({ "pts": p2, "rc": rc_json(&r2) }), &b["r2"], &format!("{what} beside2 {b}"));
        }
        match (bl::plane_normal(&p), &r["pn"]) {
            (None, Value::Null) => {}
            (Some(v), w) => deq(&json!(v), w, "pn"),
            (None, w) => panic!("pn none vs {w}"),
        }
        for (k, s) in [100.0, 4100.0, 9000.0].iter().enumerate() {
            if r["across"][k] == "throw" {
                continue;
            }
            deq(&json!(bl::across_at(&line, *s)), &r["across"][k], &format!("{what} across"));
        }
    }
    assert!(solved > 20 && refused > 5 && stops > 10 && besides > 30, "{solved} {refused} {stops} {besides}");
}

#[test]
fn lap_bar_cases() {
    let o = oracle();
    let settings = [
        json!({ "code": "aci", "fc": 28, "fy": 420, "stock": 12000, "lapClass": "B" }),
        json!({ "code": "ec2", "fc": 30, "fy": 500, "stock": 12000, "gammaC": 1.5, "gammaS": 1.15, "alphaCt": 1, "lapClear": 8, "lapArc": 15 }),
        json!({ "code": "aci", "fc": 25, "fy": 500, "stock": 6000, "coating": "epoxy", "lambda": 0.85 }),
    ];
    let rows = arr(&o["lapBar"]);
    assert_eq!(rows.len(), 198);
    let (mut laps, mut issues) = (0, 0);
    for r in &rows {
        let Some(b) = bar(r["bn"].as_str().unwrap_or("")) else { panic!("bar") };
        let l = &r["loc"];
        let shape = |v: &Value| Shape { pts: pts(&v["pts"]), rc: rc_of(&v["rc"]), def: n(&v["def"]) };
        let loc = Loc {
            pts: pts(&l["pts"]),
            rc: rc_of(&l["rc"]),
            def: n(&l["def"]),
            base: shape(&l["base"]),
            core: shape(&l["core"]),
            hooks: [hook_of(&l["hooks"][0]), hook_of(&l["hooks"][1])],
            adds: [n(&l["adds"][0]), n(&l["adds"][1])],
            extra: n(&l["extra"]),
            lap_cranks: arr(&l["lapCranks"])
                .iter()
                .map(|c| LapCrank { s0: n(&c["s0"]), s1: n(&c["s1"]), after: c["after"] == true, by: v3(&c["by"]) })
                .collect(),
        };
        let plan = if r["plan"].is_null() { Value::Null } else { r["plan"].clone() };
        let s = &settings[r["si"].as_u64().unwrap_or(0) as usize];
        let o2 = LapOpts {
            settings: s,
            index: r["index"].as_u64().unwrap_or(0) as usize,
            n: r["n"].as_u64().unwrap_or(1) as usize,
            spacing: n(&r["spacing"]),
            share: r["share"].as_f64(),
            rec_cover: r["rec"]["cover"].as_f64(),
            lap_plan: &plan,
            shape: r["rec"]["shape"].as_str().unwrap_or(""),
        };
        let got = bl::lap_bar(b, &loc, &o2);
        laps += got.laps.len();
        issues += got.issues.len();
        let pieces: Vec<Value> = got
            .pieces
            .iter()
            .map(|p| {
                let mut v = json!({ "pts": p.pts, "rc": rc_json(&p.rc), "shape": p.shape, "s0": p.s0, "s1": p.s1, "length": p.length, "hooks": [hook_json(&p.hooks[0]), hook_json(&p.hooks[1])] });
                if p.cranked {
                    v["cranked"] = json!(true);
                }
                v
            })
            .collect();
        let inp = &got.inputs;
        let v = json!({
            "plan": got.plan.to_json(), "total": got.line.total, "hooked": got.line.hooked, "adds": got.line.adds, "L": got.l, "req": got.req,
            "inputs": { "cover": inp.cover, "coverFrom": inp.cover_from, "clear": inp.clear, "clearFrom": inp.clear_from, "top": inp.top },
            "share": got.share, "clear": got.clear,
            "laps": got.laps.iter().map(|l| json!({ "at": l.at, "len": l.len, "share": l.share })).collect::<Vec<_>>(),
            "pieces": pieces, "issues": got.issues, "def": got.def,
        });
        deq(&v, &r["r"], &format!("{} {} s{} {} h{} i{}", r["bn"], r["ln"], r["si"], r["plan"], r["hi"], r["index"]));
    }
    assert!(laps > 100 && issues > 80, "{laps} {issues}");
}
