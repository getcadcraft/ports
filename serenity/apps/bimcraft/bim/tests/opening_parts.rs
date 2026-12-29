//! opening-kinds.js, sunshade.js, projecting-window.js and opening-styles.js (draw/opening_kinds.rs, sunshade.rs, projecting_window.rs,
//! opening_styles.rs) against the JavaScript of BimCraft 0.17.0, recorded in data/{opening_kinds,sunshade,projecting_window,opening_styles}_oracle.json by:
//!   node tests/opening_parts_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::opening_kinds::*;
use cc_bim::draw::opening_styles::*;
use cc_bim::draw::projecting_window::*;
use cc_bim::draw::sunshade::*;
use cc_bim::family_starters::{StarterOpening, starter_opening};
use common_e::{close, f, load};
use serde_json::{Value as J, json};

/// Objects without their null-valued keys (the oracle writes an undefined as null).
fn strip(v: &J) -> J {
    match v {
        J::Object(m) => J::Object(m.iter().filter(|(_, x)| !x.is_null()).map(|(k, x)| (k.clone(), strip(x))).collect()),
        J::Array(a) => J::Array(a.iter().map(strip).collect()),
        o => o.clone(),
    }
}
fn same(got: &J, want: &J, what: &str) {
    close(&strip(got), &strip(want), what);
}
fn ty(k: &str) -> StarterOpening {
    starter_opening(k).unwrap()
}
fn j(v: Option<Detail>) -> J {
    v.map_or(J::Null, |d| d.to_json())
}
fn kop(o: &J) -> KindOp {
    KindOp {
        door: o["kind"] == "door",
        width: f(&o["width"]),
        height: f(&o["height"]),
        face_right: o["face"] == "right",
        hand_b: o["hand"] == "b",
    }
}
fn det(v: &J) -> Option<Detail> {
    if v.is_null() { None } else { Some(Detail::from_json(v)) }
}
fn sol(s: &[Solid]) -> J {
    J::Array(s.iter().map(Solid::to_json).collect())
}

#[test]
fn opening_kinds_agree() {
    let d = load("opening_kinds_oracle.json");
    for k in d["kinds"].as_array().unwrap() {
        let t = ty(k["type"].as_str().unwrap());
        let raw = if k["rawUndef"] == true { None } else { Some(&k["raw"]) };
        let got = j(clean_detail(Some(&t), raw, k["fresh"] == true));
        same(&got, &k["out"]["ok"], &format!("cleanDetail {} {}", k["type"], k["raw"]));
    }
    for s in d["solids"].as_array().unwrap() {
        let t = ty(s["type"].as_str().unwrap());
        let op = kop(&s["op"]);
        let dt = det(&s["detail"]);
        let tt = f(&s["t"]);
        let name = format!("{} {}", s["type"], s["op"]);
        let got = kind_solids(Some(&t), &op, tt, dt.as_ref()).map_or(J::Null, |v| sol(&v));
        same(&got, &s["solids"]["ok"], &format!("kindSolids {name}"));
        let sym = kind_symbol(Some(&t), &op, tt, dt.as_ref()).map_or(J::Null, |y| {
            json!({"lines": y.lines, "thin": y.thin, "dashed": y.dashed, "reach": y.reach,
              "arcs": y.arcs.iter().map(|a| { let mut o = json!({"c": a.c, "r": a.r}); if let (Some(fr), Some(to)) = (a.from, a.to) { o["from"] = json!(fr); o["to"] = json!(to); } else { o["a0"] = json!(a.a0); o["a1"] = json!(a.a1); } o }).collect::<Vec<_>>()})
        });
        same(&sym, &s["symbol"]["ok"], &format!("kindSymbol {name}"));
        same(&json!(pivot_at(op.width, dt.as_ref())), &s["pivotAt"]["ok"], "pivotAt");
        let (n, p) = blades(100.0, 2000.0, dt.as_ref());
        same(&json!({"n": n, "pitch": p}), &s["blades"]["ok"], "blades");
    }
    let parts: Vec<([f64; 6], &'static str)> = vec![
        ([0.0, -50.0, 0.0, 1000.0, 50.0, 2000.0], "glass"),
        ([0.0, -50.0, 0.0, 1000.0, 50.0, 100.0], "frame"),
        ([100.0, -10.0, 200.0, 700.0, 10.0, 900.0], "glass"),
    ];
    for b in d["bars"].as_array().unwrap() {
        let t = ty(b["type"].as_str().unwrap());
        assert_eq!(has_glass(Some(&t)), b["hasGlass"] == true);
        same(&sol(&bar_solids(&parts, Some(&t), det(&b["detail"]).as_ref())), &b["out"]["ok"], "barSolids");
    }
    for m in d["marks"].as_array().unwrap() {
        let o = kop(&m["op"]);
        same(&json!(tilt_turn_marks(o.width, o.height, o.hand_b)), &m["out"], "tiltTurnMarks");
    }
    assert!(!has_glass(None));
}

fn win(v: &J) -> ShadeWin {
    ShadeWin {
        width: f(&v["width"]),
        height: f(&v["height"]),
        face_right: v["face"] == "right",
        offset: v.get("offset").map_or(f64::NAN, f),
    }
}
#[test]
fn sunshade_agrees() {
    let d = load("sunshade_oracle.json");
    for s in d["shades"].as_array().unwrap() {
        let raw = RawShade::from_json(&s["raw"]);
        let want = &s["clean"]["ok"];
        let got = clean_shade(raw.as_ref()).map_or(J::Null, |c| c.to_json());
        same(&got, want, &format!("cleanShade {}", s["raw"]));
        for p in s["per"].as_array().unwrap() {
            let w = win(&p["w"]);
            let got: J = J::Array(
                shade_solids(raw.as_ref(), &w, 250.0)
                    .iter()
                    .map(|q| json!({"part": q.part, "x0": q.x0, "x1": q.x1, "box": q.bx, "pts": q.pts}))
                    .collect(),
            );
            same(&got, &p["solids"]["ok"], "shadeSolids");
            same(&json!(shade_plan(raw.as_ref(), &w, 250.0)), &p["plan"]["ok"], "shadePlan");
        }
    }
    for s in d["sun"].as_array().unwrap() {
        let lat = f(&s["site"]["lat"]);
        let n = noon_sun(lat, s["site"].get("lon").and_then(J::as_f64));
        let w = &s["noon"]["ok"];
        same(
            &json!({"month": n.month, "day": n.day, "altitude": n.altitude, "azimuth": n.azimuth, "hemisphere": if n.north {"north"} else {"south"}}),
            w,
            "noonSun",
        );
        let site = cc_bim::pv_sun::Site {
            lat,
            lon: s["site"].get("lon").and_then(J::as_f64).unwrap_or(f64::NAN),
            north: s["site"].get("north").map(|n| [f(&n[0]), f(&n[1])]),
            tz: None,
            elevation: None,
        };
        for a in s["az"].as_array().unwrap() {
            let g = wall_out_azimuth([f(&a["a"][0]), f(&a["a"][1])], [f(&a["b"][0]), f(&a["b"][1])], a["f"] == "right", &site);
            same(&json!(g), &a["out"]["ok"], "wallOutAzimuth");
        }
    }
    for n in d["needs"].as_array().unwrap() {
        let raw = RawShade::from_json(&n["raw"]);
        let (alt, az, waz) = (f(&n["sun"]["altitude"]), f(&n["sun"]["azimuth"]), f(&n["waz"]));
        let g = needed(raw.as_ref(), 1200.0, alt, az, waz);
        let mut o = json!({"lit": g.lit, "why": g.why});
        for (k, v) in [("gamma", g.gamma), ("profile", g.profile), ("projection", g.projection), ("blade", g.blade), ("fill", g.fill)] {
            if let Some(v) = v {
                o[k] = json!(v);
            }
        }
        if let Some(r) = g.reaches {
            o["reaches"] = json!(r);
        }
        same(&o, &n["out"]["ok"], &format!("needed {}", n["raw"]));
        let p = profile_angle(alt, az, waz);
        same(&json!({"gamma": p.gamma, "profile": p.profile, "lit": p.lit}), &n["prof"]["ok"], "profileAngle");
    }
}

#[test]
fn projecting_windows_agree() {
    let d = load("projecting_window_oracle.json");
    for c in d["projs"].as_array().unwrap() {
        let p = Project::from_json(&c["p"]).unwrap();
        let w = PWin { width: f(&c["w"]["width"]), height: f(&c["w"]["height"]), face_right: c["w"]["face"] == "right" };
        let sh = &c["sh"];
        let (cc, bad) = (sh.get("c").map_or(0.0, f), sh["k"] == "bad");
        let wd = w.width;
        let face = move |x: f64| if bad && x < 0.0 { f64::NAN } else { cc * (x - wd / 2.0).powi(2) };
        let inner = move |x: f64| cc * (x - wd / 2.0).powi(2) + 0.5;
        let wall = if sh.is_null() { PWall::plain(250.0) } else { PWall { t: 250.0, face_shift: Some(&face), inner_shift: Some(&inner) } };
        let name = format!("{} {} {}", c["p"], c["w"], sh);
        let r = refusal(&p, &w, Some(&wall)).map_or(J::Null, |r| r.to_json());
        same(&r, &c["refusal"]["ok"], &format!("refusal {name}"));
        same(&clean_project(&p, &w, Some(&wall)).map_or(J::Null, |q| q.to_json()), &c["clean"]["ok"], &format!("clean {name}"));
        let (fp, cut) = fit_project(&p, &w, Some(&wall));
        same(&json!({"project": fp.map_or(J::Null, |q| q.to_json()), "cut": cut}), &c["fit"]["ok"], &format!("fit {name}"));
        if sh.is_null() {
            same(&json!(footprint(&p, &w)), &c["foot"]["ok"], "footprint");
            same(
                &json!(
                    facets(&p, &w).iter().map(|x| json!({"a": x.a, "b": x.b, "length": x.length, "normal": x.normal})).collect::<Vec<_>>()
                ),
                &c["facets"]["ok"],
                "facets",
            );
            same(&json!(glass_area(&p, &w)), &c["area"]["ok"], "glassArea");
            same(&keep_figures(&p).map_or(J::Null, |q| q.to_json()), &c["keep"]["ok"], "keepFigures");
        }
        let sols = project_solids(&p, &w, &wall);
        same(
            &json!(sols.iter().map(|s| json!({"part": s.part, "tag": s.tag, "pts": s.pts, "z0": s.z0, "z1": s.z1})).collect::<Vec<_>>()),
            &c["solids"]["ok"],
            &format!("solids {name}"),
        );
        let pl = project_plan(&p, &w, &wall);
        same(
            &json!({"outline": pl.outline, "legs": pl.legs, "glass": pl.glass, "seat": pl.seat, "sill": pl.sill}),
            &c["plan"]["ok"],
            &format!("plan {name}"),
        );
    }
    for m in d["mo"].as_array().unwrap() {
        let x = &m["x"];
        same(
            &json!(max_out(
                x["kind"].as_str().unwrap(),
                &PWin { width: f(&x["w"]), height: 0.0, face_right: false },
                x.get("angle").and_then(J::as_f64).unwrap_or(45.0)
            )),
            &m["out"],
            "maxOut",
        );
    }
}

#[test]
fn opening_styles_agree() {
    let d = load("opening_styles_oracle.json");
    for c in d["cs"].as_array().unwrap() {
        let got = clean_style(&c["raw"]).map_or(J::Null, |s| s.to_json());
        same(&got, &c["out"]["ok"], &format!("cleanStyle {}", c["raw"]));
    }
    for n in d["names"].as_array().unwrap() {
        let v = if n["undef"] == true { None } else { Some(&n["n"]) };
        assert_eq!(clean_name(v), n["out"].as_str().unwrap(), "cleanName {}", n["n"]);
    }
    let list: Vec<Style> = ["W3", "W3 (2)", "w4", &format!("{} (2)", "a".repeat(54)), &"a".repeat(60)]
        .iter()
        .map(|n| Style {
            id: String::new(),
            name: (*n).to_string(),
            kind: "door",
            type_key: "door-single".into(),
            detail: None,
            width: None,
            height: None,
            sill: None,
        })
        .collect();
    for c in d["fn"].as_array().unwrap() {
        assert_eq!(free_name(c["n"].as_str().unwrap(), &list), c["out"].as_str().unwrap());
    }
    let good = clean_style(&json!({"name": "Door A", "typeKey": "door-pivot", "width": 1000, "detail": {"pivot": 100}})).unwrap();
    let good2 = clean_style(&json!({"name": "Win", "typeKey": "win-louvred", "sill": 700})).unwrap();
    assert_eq!(style_file_text(&[good.clone(), good2.clone()]), d["text"].as_str().unwrap());
    let texts: Vec<String> = vec![style_file_text(&[good.clone(), good2]), style_file_text(&[]), String::new(), "x".repeat(2_000_000)];
    for (i, c) in d["files"].as_array().unwrap().iter().enumerate() {
        let text = if i < texts.len() {
            texts[i].clone()
        } else if c["text"].is_null() {
            "x".repeat(c["big"].as_u64().unwrap() as usize)
        } else {
            c["text"].as_str().unwrap().to_string()
        };
        if i == 3 {
            assert_eq!(parse_style_file(&text).reason, c["out"]["reason"].as_str().unwrap());
            continue;
        }
        let r = parse_style_file(&text);
        let got = json!({"ok": r.ok, "styles": r.styles.iter().map(|s| { let mut o = s.to_json(); o.as_object_mut().unwrap().remove("id"); o["id"] = json!(s.id); o }).collect::<Vec<_>>(),
          "refused": r.refused.iter().map(|(n, w)| json!({"name": n, "why": w})).collect::<Vec<_>>(), "reason": r.reason});
        same(&got, &c["out"], &format!("parseStyleFile #{i}"));
    }
}
