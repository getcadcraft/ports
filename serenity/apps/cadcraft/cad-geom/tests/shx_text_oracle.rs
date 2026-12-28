//! shx_text.rs, shx_lib.rs and mtext_draw.rs (shx-text.js, shx-lib.js, mtext-draw.js `runColor`, 0.17.0) against the JavaScript:
//! `tests/data/shx_text_oracle.json` came from `shx_text_oracle.mjs`.

use cc_cad::Doc;
use cc_cad::doc::StyleTable;
use cc_cad_geom::mtext::{MColor, MStyle};
use cc_cad_geom::mtext_draw::*;
use cc_cad_geom::shx::ShxKind;
use cc_cad_geom::shx_lib::*;
use cc_cad_geom::shx_text::*;
use cc_cad_geom::text_layout::{StrokeFace, TextEngine, TextIn};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) => match s.as_str() {
            "Infinity" => f64::INFINITY,
            "-Infinity" => f64::NEG_INFINITY,
            _ => f64::NAN,
        },
        _ => v.as_f64().unwrap(),
    }
}
fn close(a: f64, b: f64, what: &str) {
    assert!((a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{what}: {a} vs {b}");
}
fn bytes(v: &Value) -> Vec<u8> {
    v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect()
}
fn kind_name(k: ShxKind) -> &'static str {
    match k {
        ShxKind::Shapes => "shapes",
        ShxKind::Unifont => "unifont",
        ShxKind::Bigfont => "bigfont",
    }
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}
fn face_eq(f: &Option<Rc<ShxFace>>, j: &Value, what: &str) {
    match (f, j.is_null()) {
        (None, true) => {}
        (Some(f), false) => {
            assert_eq!(
                (f.name.as_str(), f.reverse, f.big.is_some()),
                (j["name"].as_str().unwrap(), j["reverse"].as_bool().unwrap(), j["big"].as_bool().unwrap()),
                "{what}"
            );
            for (s, w) in ["", "A", "AB (", "e", "1,", "?!", "ÀÉ", "\u{5d0}", "A B"].iter().zip(nums(&j["adv"])) {
                close(f.adv(s), w, &format!("adv {s:?} {what}"));
            }
            for (s, w) in ["", "A", "AB", " A ", "(", "1", "B("].iter().zip(j["ends"].as_array().unwrap()) {
                let e = f.ends(s);
                close(e[0], num(&w[0]), &format!("ends {s:?} {what}"));
                close(e[1], num(&w[1]), &format!("ends {s:?} {what}"));
            }
            for (s, w) in ["", "A", "(", "A(", "e"].iter().zip(nums(&j["rise"])) {
                close(f.rise(s), w, &format!("rise {s:?} {what}"));
            }
        }
        (a, b) => panic!("{what}: {} vs null={b}", a.is_some()),
    }
}
fn text_in(e: &Value) -> TextIn {
    let o = |k: &str| e.get(k).and_then(Value::as_f64);
    let st = |k: &str| e.get(k).and_then(Value::as_str).map(str::to_string);
    TextIn {
        s: st("s").unwrap(),
        h: o("h").unwrap(),
        wf: o("wf"),
        ww: o("ww"),
        ls: o("ls"),
        ha: st("ha"),
        va: st("va"),
        font: st("font"),
        mt: st("mt"),
        style: st("style"),
    }
}

#[test]
fn shx_text_matches() {
    let w: Value = serde_json::from_str(include_str!("data/shx_text_oracle.json")).unwrap();
    let (romans, simplex, big, junk) =
        (bytes(&w["fonts"]["romans"]), bytes(&w["fonts"]["simplex"]), bytes(&w["fonts"]["big"]), bytes(&w["fonts"]["junk"]));
    let st = Rc::new(RefCell::new(ShxText::new()));
    // ---- the library, in the order the JS did it
    let ev: Vec<&Value> = w["libEvents"].as_array().unwrap().iter().collect();
    let by = |n: &str| ev.iter().find(|e| e["n"] == n).map(|e| &e["v"]).unwrap();
    for r in by("fontKey").as_array().unwrap() {
        assert_eq!(font_key(r[0].as_str().unwrap()), r[1].as_str().unwrap(), "fontKey {r}");
    }
    let add_json = |r: AddResult| -> Value {
        match r {
            AddResult::Ok { key, name, kind, shapes, replaced } => {
                json!({ "ok": true, "key": key, "name": name, "kind": kind_name(kind), "shapes": shapes, "replaced": replaced })
            }
            AddResult::Err { error, detail } => json!({ "ok": false, "error": error, "detail": detail }),
        }
    };
    let strip = |mut v: Value| {
        if v["detail"].is_null() {
            v.as_object_mut().unwrap().remove("detail");
        }
        v
    };
    {
        let mut s = st.borrow_mut();
        assert_eq!(strip(add_json(s.lib.add("", &romans))), *by("add-noname"));
        assert_eq!(strip(add_json(s.lib.add("x.shx", &junk))), *by("add-junk"));
        assert_eq!(by("has0")[0], json!(s.lib.has("romans")));
        assert_eq!(by("has0")[1].as_u64().unwrap() as usize, s.lib.items.len());
        assert_eq!(add_json(s.lib.add("C:\\f\\Romans.SHX", &romans)), *by("add-romans"));
        assert_eq!(add_json(s.lib.add("simplex.shx", &simplex)), *by("add-simplex"));
        assert_eq!(add_json(s.lib.add("big.shx", &big)), *by("add-big"));
        assert_eq!(add_json(s.lib.add("romans.shx", &romans)), *by("replace"));
        let g = by("get");
        assert_eq!(
            (
                s.lib.get("ROMANS").is_some(),
                s.lib.get("nope").is_none(),
                s.lib.item("romans").map(|i| i.name.clone()),
                s.lib.item("romans").map(|i| i.bytes)
            ),
            (g[0].as_bool().unwrap(), g[1].as_bool().unwrap(), g[2].as_str().map(str::to_string), g[3].as_u64().map(|x| x as usize))
        );
        let rows = |l: &ShxLibrary| -> Value {
            Value::Array(l.list().iter().map(|r| json!({ "key": r.key, "name": r.name, "bytes": r.bytes, "kind": kind_name(r.kind), "fontName": r.font_name, "shapes": r.shapes, "reverse": r.reverse })).collect())
        };
        assert_eq!(rows(&s.lib), *by("list"));
        let rv = by("reverse");
        let r1 = s.lib.set_reverse("simplex", true);
        let r2 = s.lib.set_reverse("nope", true);
        assert_eq!(
            (json!(r1), json!(r2), json!(s.lib.list().iter().map(|r| r.reverse).collect::<Vec<_>>())),
            (rv[0].clone(), rv[1].clone(), rv[2].clone())
        );
        assert_eq!(json!(s.lib.set_reverse("simplex", false)), *by("reverseOff"));
        let se = by("session");
        let a = s.lib.add_session("sess.shx", &simplex);
        let b = s.lib.add_session("", &simplex);
        let c = s.lib.add_session("romans.shx", &romans);
        assert_eq!((a, b.is_err(), c), (Ok(se[0]["replaced"].as_bool().unwrap()), true, Ok(se[2]["replaced"].as_bool().unwrap())));
        let rm = by("remove");
        assert_eq!(
            (json!(s.lib.remove("sess")), json!(s.lib.remove("sess")), s.lib.items.len() as u64),
            (rm[0].clone(), rm[1].clone(), rm[2].as_u64().unwrap())
        );
    }
    // ---- the drawing
    let mut doc = Doc::new();
    let ents: Vec<Value> = [("Standard", 3), ("Missing", 2), ("Big", 1), ("Dim", 1), ("BigMissing", 1), ("Simp", 1), ("Missing2", 1)]
        .iter()
        .flat_map(|(s, n)| {
            (0..*n).map(move |_| {
                if *s == "Standard" {
                    json!({ "type": "text", "x": 0, "y": 0, "h": 1, "s": "t" })
                } else {
                    json!({ "type": "text", "x": 0, "y": 0, "h": 1, "s": "t", "style": s })
                }
            })
        })
        .collect();
    doc.load(&json!({ "entities": ents, "blocks": [{ "name": "b", "base": { "x": 0, "y": 0 }, "entities": [{ "type": "text", "x": 0, "y": 0, "h": 1, "s": "t", "style": "Missing" }, { "type": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 1 }] }] }));
    let styles: Vec<(&str, Value)> = vec![
        ("Standard", json!({ "font": "romans.shx" })),
        ("Big", json!({ "font": "romans.shx", "big": "big.shx" })),
        ("Missing", json!({ "font": "nofont.shx" })),
        ("TT", json!({ "font": "Arial" })),
        ("TT2", json!({ "font": "Calibri" })),
        ("Plain", json!({ "font": "" })),
        ("Dim", json!({ "font": "dim" })),
        ("Simp", json!({ "font": "simplex" })),
        ("TtfFile", json!({ "font": "swiss.ttf" })),
        ("BigMissing", json!({ "font": "romans.shx", "big": "nobig.shx" })),
        ("Rev", json!({ "font": "simplex.shx" })),
        ("Missing2", json!({ "font": "NOFONT.SHX", "big": "other.shx" })),
        ("Unused", json!({ "font": "unused.shx" })),
    ];
    doc.change("styles", |d| {
        for (n, v) in &styles {
            d.set_style(StyleTable::TextStyles, n, Some(v))?;
        }
        Ok(())
    })
    .unwrap();
    st.borrow_mut().use_doc(&doc);
    let style_names: Vec<&str> = w["styleNames"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    // JS order of the table: the loader's own `Standard` entry is not there, the rest as set
    for alt in ["simplex.shx", "Arial", "", "romans", "nofont.shx"] {
        st.borrow_mut().set_font_alt(alt);
        for (i, s) in style_names.iter().enumerate() {
            let e =
                TextIn { s: String::new(), h: 1.0, style: if *s == "nostyle" { None } else { Some(s.to_string()) }, ..Default::default() };
            let f = st.borrow_mut().style_font(&e);
            face_eq(&f, &w["styleFont"][alt][i], &format!("styleFont {alt} {s}"));
        }
    }
    let names: Vec<&str> = w["fontNames"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    for alt in ["simplex.shx", "Arial", "romans", "nofont.shx"] {
        let jw = &w["fontFor"][alt];
        st.borrow_mut().set_font_alt(alt);
        assert_eq!(st.borrow().get_font_alt(), jw["alt"].as_str().unwrap());
        for (hi, how) in ['S', 'F', 'f'].iter().enumerate() {
            for (ni, n) in names.iter().enumerate() {
                let f = st.borrow_mut().font_for(n, *how);
                face_eq(&f, &jw["rows"][hi][ni], &format!("fontFor {alt} {how} {n}"));
            }
        }
    }
    for (i, v) in ["", "  ", " Arial ", "simplex.shx"].iter().enumerate() {
        assert_eq!(st.borrow_mut().set_font_alt(v), w["setFontAlt"][i][1].as_str().unwrap(), "setFontAlt {v:?}");
    }
    assert_eq!(st.borrow_mut().set_font_alt(""), w["setFontAlt"][4][1].as_str().unwrap(), "setFontAlt null");
    for r in w["altIsShx"].as_array().unwrap() {
        st.borrow_mut().set_font_alt(r[0].as_str().unwrap());
        assert_eq!(st.borrow().get_font_alt(), r[1].as_str().unwrap());
    }
    st.borrow_mut().set_font_alt("simplex.shx");
    let miss = st.borrow().missing_fonts(&doc);
    let want = w["missing"].as_array().unwrap();
    assert_eq!(miss.len(), want.len(), "missingFonts {miss:?}");
    for (m, j) in miss.iter().zip(want) {
        assert_eq!((m.font.as_str(), m.texts as u64), (j["font"].as_str().unwrap(), j["texts"].as_u64().unwrap()), "{j}");
        assert_eq!(m.styles, j["styles"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect::<Vec<_>>(), "{j}");
    }
    // ---- layouts and the walk hook, with the hooks installed in an engine
    let mut engine = TextEngine::new();
    ShxText::install(&st, &mut engine);
    let samples = w["samples"].as_array().unwrap();
    for alt in ["simplex.shx", "Arial"] {
        st.borrow_mut().set_font_alt(alt);
        engine.reset_text_layouts();
        for (i, e) in samples.iter().enumerate() {
            let t = text_in(e);
            let l = engine.text_layout(&t);
            let jl = &w["layouts"][alt][i];
            let tag = format!("{alt} sample {i} {e}");
            assert_eq!(
                l.lines,
                jl["lines"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect::<Vec<_>>(),
                "lines {tag}"
            );
            for (a, b) in l.widths.iter().zip(nums(&jl["widths"])) {
                close(*a, b, &format!("widths {tag}"));
            }
            for (k, b) in nums(&jl["box"]).iter().enumerate() {
                close(l.bx[k], *b, &format!("box {tag}"));
            }
            for (a, b) in l.baselines.iter().zip(nums(&jl["baselines"])) {
                close(*a, b, &format!("baselines {tag}"));
            }
            assert_eq!(l.dx.is_some(), !jl["dx"].is_null(), "dx {tag}");
            if let Some(dx) = &l.dx {
                for (a, b) in dx.iter().zip(nums(&jl["dx"])) {
                    close(*a, b, &format!("dx {tag}"));
                }
            }
            if let (Some(runs), Some(jr)) = (&l.runs, jl["runs"].as_array()) {
                for (rs, jrs) in runs.iter().zip(jr) {
                    for (r, j) in rs.iter().zip(jrs.as_array().unwrap()) {
                        close(r.x, num(&j[1]), &format!("run x {tag}"));
                        close(r.w, num(&j[2]), &format!("run w {tag}"));
                        assert_eq!(r.shx.is_some(), j[5].as_u64() == Some(1), "run shx {tag}");
                    }
                }
            } else {
                assert_eq!(l.runs.is_some(), !jl["runs"].is_null(), "runs {tag}");
            }
            // the walk hook, with the object's colour and with the ink
            let placed = PlacedText {
                t: &t,
                x: e["x"].as_f64().unwrap(),
                y: e["y"].as_f64().unwrap(),
                rot: e["rot"].as_f64().unwrap(),
                obl: e["obl"].as_f64().unwrap(),
            };
            for (ci, col) in ["#112233", "ink"].iter().enumerate() {
                let got = st.borrow_mut().shx_parts(&placed, &l, col);
                let jh = &w["hooks"][alt][i][ci];
                match (got, jh.is_null()) {
                    (None, true) => {}
                    (Some(p), false) => {
                        assert_eq!(p.rest, jh["rest"].as_bool().unwrap(), "rest {tag}");
                        let jp = jh["parts"].as_array().unwrap();
                        assert_eq!(p.parts.len(), jp.len(), "parts {tag}");
                        for ((c, prims), j) in p.parts.iter().zip(jp) {
                            assert_eq!(c.as_deref(), j["color"].as_str(), "part colour {tag}");
                            let jpr = j["prims"].as_array().unwrap();
                            assert_eq!(prims.len(), jpr.len(), "prims {tag}");
                            for (q, jq) in prims.iter().zip(jpr) {
                                let jq = nums(jq);
                                for (a, b) in [q.x1, q.y1, q.x2, q.y2].iter().zip(&jq) {
                                    close(*a, *b, &format!("prim {tag}"));
                                }
                            }
                        }
                    }
                    (a, b) => panic!("hook {tag}: {a:?} vs null={b}"),
                }
            }
            if alt == "simplex.shx" {
                close(engine.text_width("AB(", &t), num(&w["measure"][i]), &format!("textWidth {tag}"));
            }
        }
    }
    // ---- the library emptied: every hook falls back
    st.borrow_mut().lib.clear();
    engine.reset_text_layouts();
    for (i, e) in samples.iter().take(4).enumerate() {
        let l = engine.text_layout(&text_in(e));
        for (a, b) in l.widths.iter().zip(nums(&w["empty"]["layout"][i]["widths"])) {
            close(*a, b, "empty widths");
        }
    }
    let t0 = text_in(&samples[0]);
    let placed = PlacedText { t: &t0, x: 0.0, y: 0.0, rot: 0.0, obl: 0.0 };
    let l0 = engine.text_layout(&t0);
    assert!(st.borrow_mut().shx_parts(&placed, &l0, "x").is_none() && w["empty"]["hook"].is_null());
    assert!(
        st.borrow_mut().style_font(&TextIn { style: Some("Standard".into()), ..Default::default() }).is_none()
            && w["empty"]["styleFont"].is_null()
    );
}

#[test]
fn run_color_matches() {
    let w: Value = serde_json::from_str(include_str!("data/shx_text_oracle.json")).unwrap();
    for e in w["runColor"].as_array().unwrap() {
        let st = match &e["st"] {
            Value::Object(o) => {
                let mut m = MStyle::default();
                if let Some(c) = o.get("color") {
                    m.color = if let Some(a) = c.get("aci").and_then(Value::as_i64) {
                        Some(MColor::Aci(a))
                    } else {
                        c.get("rgb").and_then(Value::as_str).map(|r| MColor::Rgb(r.to_string()))
                    };
                }
                Some(m)
            }
            _ => None,
        };
        let got = run_color(st.as_ref(), e["b"].as_str().unwrap(), e["ink"].as_str().unwrap_or("ink"));
        assert_eq!(got, e["r"].as_str().unwrap(), "runColor {e}");
    }
    let c = &w["consts"];
    assert_eq!(
        (UNDERLINE_DROP, UNDERLINE_HAIR, NO_KERNING, FONT_ALT),
        (
            c["UNDERLINE_DROP"].as_f64().unwrap(),
            c["UNDERLINE_HAIR"].as_f64().unwrap(),
            c["NO_KERNING"].as_str().unwrap(),
            c["FONT_ALT"].as_str().unwrap()
        )
    );
}
