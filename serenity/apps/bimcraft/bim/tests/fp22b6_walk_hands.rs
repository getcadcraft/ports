//! walk-hands.js (walk_hands.rs) against the JavaScript's own run (BimCraft 0.17.0), recorded in
//! data/walk_hands_oracle.json by:
//!   node tests/oracle_js/walk_hands.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::walk_hands::*;
use common_e::{close, load};
use serde_json::{Value as J, json};

fn f(v: &J) -> f64 {
    match v {
        J::String(s) if s == "$NaN" => f64::NAN,
        J::String(s) if s == "$Inf" => f64::INFINITY,
        J::String(s) if s == "$-Inf" => f64::NEG_INFINITY,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn v3(v: &J) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn door(v: &J) -> Door {
    Door {
        key: f(&v["key"]),
        cx: f(&v["cx"]),
        cz: f(&v["cz"]),
        ux: f(&v["ux"]),
        uz: f(&v["uz"]),
        len: f(&v["len"]),
        thick: f(&v["thick"]),
        y0: f(&v["y0"]),
        s: v.get("s").filter(|s| !s.is_null()).map(|s| DoorState { p: f(&s["p"]), want: s["want"].as_bool().unwrap_or(false) }),
    }
}
fn motion(v: &J) -> Motion {
    match v["kind"].as_str().unwrap() {
        "swing" => Motion::Swing(v["leaves"].as_array().unwrap().first().map(|l| [f(&l["hx"]), f(&l["hz"])])),
        "double" => Motion::Double,
        "slide" => Motion::Slide([f(&v["slide"]["dx"]), f(&v["slide"]["dz"])]),
        _ => Motion::Fade,
    }
}
fn jv3(v: &[f64; 3]) -> J {
    json!(v)
}
fn jn(x: f64) -> J {
    if x.is_nan() { json!("$NaN") } else { json!(x) }
}
fn use_json(u: &Option<Use>) -> J {
    u.as_ref().map_or(J::Null, |u| json!({"d": u.d, "p": u.p.map(jn), "st": u.st, "w": jn(u.w)}))
}
fn sample_json(s: &Option<Sample>) -> J {
    s.as_ref().map_or(J::Null, |s| json!({"t": jn(s.t), "f": s.f.map(jn), "h": jn(s.h), "s": jn(s.s), "e": jn(s.e), "u": use_json(&s.u)}))
}
fn hand_json(h: &Hand) -> J {
    let mut m = json!({"key": h.key, "st": h.st, "w": h.w, "t": h.t, "side": h.side, "along": h.along, "done": h.done.len()});
    if h.key.is_some() || h.st.is_some() || h.locked {
        m["locked"] = json!(h.locked);
    }
    m
}

#[test]
fn constants_arm_legs_and_samples() {
    let d = load("walk_hands_oracle.json");
    assert!((f(&d["consts"]["ARM"]) - ARM).abs() < 1e-12);
    assert_eq!(
        (f(&d["consts"]["REACH_NEAR"]), f(&d["consts"]["DELAY"]), f(&d["consts"]["STRIDE"]), f(&d["consts"]["SWING"])),
        (REACH_NEAR, DELAY, STRIDE, SWING)
    );
    assert_eq!(f(&d["consts"]["BODY"]["shoulder"]), BODY_SHOULDER);
    for c in d["arm"].as_array().unwrap() {
        let (u, fo) = if c.get("up").is_some() { (f(&c["up"]), f(&c["fore"])) } else { (BODY_UPPER, BODY_FORE) };
        let t = if c["t"].is_null() { None } else { Some(v3(&c["t"])) };
        let rest = if c["rest"].is_null() { None } else { Some(v3(&c["rest"])) };
        let a = arm_pose(&v3(&c["s"]), t.as_ref(), u, fo, f(&c["w"]), rest.as_ref());
        close(&json!({"elbow": a.elbow, "hand": a.hand}), &c["out"], &format!("arm {c}"));
    }
    for seq in d["legs"].as_array().unwrap() {
        let mut st: Option<Legs> = None;
        for s in seq.as_array().unwrap() {
            if s["moved"] == json!(0.3) && s["dt"] == json!(0.1) && seq.as_array().unwrap().len() == 1 {
                st = Some(Legs { phase: 6.2, amp: 0.3, angle: 0.0 });
            }
            let r = leg_swing(st, f(&s["moved"]), f(&s["speed"]), f(&s["dt"]));
            st = Some(r);
            close(&json!({"phase": r.phase, "amp": r.amp, "angle": r.angle}), &s["out"], "legs");
        }
    }
    let mut threw = 0;
    for c in d["sample"].as_array().unwrap() {
        let list: Vec<Sample> = c["list"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| Sample {
                t: f(&s["t"]),
                f: v3(&s["f"]),
                h: f(&s["h"]),
                s: f(&s["s"]),
                e: f(&s["e"]),
                u: if s["u"].is_null() {
                    None
                } else {
                    Some(Use { d: f(&s["u"]["d"]), p: v3(&s["u"]["p"]), st: s["u"]["st"].as_str().unwrap().into(), w: f(&s["u"]["w"]) })
                },
            })
            .collect();
        let got = sample_at(&list, f(&c["t"]));
        if c["out"].get("threw").is_some() {
            threw += 1;
            assert!(got.is_none(), "{c}");
        } else {
            close(&sample_json(&got), &c["out"], &format!("sample {}", c["t"]));
        }
    }
    assert!(threw >= 1);
}

#[test]
fn door_geometry_and_handles() {
    let d = load("walk_hands_oracle.json");
    for c in d["side"].as_array().unwrap() {
        let dr = door(&c["d"]);
        let (x, z) = (f(&c["x"]), f(&c["z"]));
        assert_eq!(side_of(&dr, x, z), f(&c["side"]));
        close(&json!(along_of(&dr, x, z)), &c["along"], "along");
        close(&json!(across_of(&dr, x, z)), &c["across"], "across");
    }
    let mut found = 0;
    for c in d["mesh"].as_array().unwrap() {
        let got = handle_on_mesh(&door(&c["d"]), &c["v"].as_array().unwrap().iter().map(f).collect::<Vec<_>>(), f(&c["side"]));
        found += usize::from(got.is_some());
        close(&got.map_or(J::Null, |p| jv3(&p)), &c["out"], &format!("mesh {c}"));
    }
    assert!(found >= 6);
    for c in d["closed"].as_array().unwrap() {
        let hw = if c["hw"].is_null() { None } else { Some(v3(&c["hw"])) };
        let got = handle_closed(&door(&c["d"]), &motion(&c["m"]), f(&c["side"]), f(&c["along"]), hw.as_ref());
        close(&json!({"point": got.point, "leaf": got.leaf}), &c["out"], &format!("closed {c}"));
    }
}

#[test]
fn hand_and_wk() {
    let d = load("walk_hands_oracle.json");
    for c in d["hand"].as_array().unwrap() {
        let dr = door(&c["d"]);
        let mut h = create_hand();
        let mut cur = Door { s: Some(DoorState { p: 0.0, want: true }), ..dr.clone() };
        for (i, s) in c["steps"].as_array().unwrap().iter().enumerate() {
            let got = if i == 0 {
                use_door(&mut h, &cur, f(&c["x"]), f(&c["z"]), c["locked"].as_bool().unwrap())
            } else {
                let gone = s["gone"].as_bool().unwrap();
                cur = Door { s: s["s"].as_object().map(|o| DoorState { p: f(&o["p"]), want: o["want"].as_bool().unwrap() }), ..dr.clone() };
                step_hand(&mut h, f(&s["dt"]), if gone { None } else { Some(&cur) }, f(&s["x"]), f(&s["z"]))
            };
            assert_eq!(json!(got), s["out"], "hand step {i} {s}");
            let hj = hand_json(&h);
            let want = &s["hand"];
            close(
                &json!({"key": hj["key"], "st": hj["st"], "w": hj["w"], "t": hj["t"], "side": hj["side"], "along": hj["along"]}),
                &json!({"key": want["key"], "st": want["st"], "w": want["w"], "t": want["t"], "side": want["side"], "along": want["along"]}),
                &format!("hand {i}"),
            );
            assert_eq!(hj["done"], json!(want["done"].as_array().unwrap().len()), "done {i}");
        }
    }
    // guards
    let g = &d["guard"];
    let open = Door {
        s: Some(DoorState { p: 1.0, want: false }),
        ..door(&json!({"key": 7, "cx": 2, "cz": 3, "ux": 1, "uz": 0, "len": 0.9, "thick": 0.1, "y0": 0}))
    };
    let mut h = create_hand();
    assert_eq!(json!(use_door(&mut h, &open, 2.0, 4.0, false)), g[0]["out"]);
    assert_eq!(json!(use_door(&mut h, &open, 2.0, 4.0, true)), g[1]["out"]);
    assert_eq!(json!(use_door(&mut h, &open, 2.0, 4.0, true)), g[2]["out"]);
    assert_eq!(json!(use_door(&mut create_hand(), &Door { s: None, ..open.clone() }, 2.0, 4.0, false)), g[3]["out"]);
    assert_eq!(json!(step_hand(&mut create_hand(), 0.1, Some(&open), 2.0, 4.0)), d["guardStep"][0]["out"]);
    for c in d["wk"].as_array().unwrap() {
        let a = &c["a"];
        let used = a.get("use").filter(|u| !u.is_null()).map(|u| (&u["point"], u["st"].as_str().unwrap(), f(&u["key"]), f(&u["w"])));
        let k = a.get("k").map_or(0.0, f);
        let w = wk_body(k, a.get("feet"), a.get("yaw").map_or(0.0, f), a.get("speed").map_or(0.0, f), a.get("eye").map_or(1.6, f), used);
        let j = json!({"k": w.k, "f": w.f, "h": w.h, "s": w.s, "e": w.e, "u": w.u.as_ref().map_or(J::Null, |u| json!({"d": u.d, "p": u.p, "st": u.st, "w": u.w}))});
        close(&j, &c["out"], &format!("wk {a}"));
    }
    let mut oks = 0;
    for c in d["read"].as_array().unwrap() {
        let got = read_wk(&c["w"]);
        oks += usize::from(got.is_some());
        let j = got.map_or(J::Null, |w| json!({"k": w.k, "f": w.f, "h": w.h, "s": w.s, "e": w.e, "u": w.u.as_ref().map_or(J::Null, |u| json!({"d": u.d, "p": u.p, "st": u.st, "w": u.w}))}));
        close(&j, &c["out"], &format!("readWk {}", c["w"]));
    }
    assert!(oks >= 6);
}
