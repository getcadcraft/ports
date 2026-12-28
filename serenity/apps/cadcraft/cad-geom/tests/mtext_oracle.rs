//! mtext.rs (mtext.js, 0.17.0) against the JavaScript: `tests/data/mtext_oracle.json` came from `mtext_oracle.mjs`
//! (see its header for the node command). `\M+` multi-byte escapes are not in the oracle (the DBCS tables are not in this crate).

use cc_cad_geom::mtext::*;
use serde_json::Value;

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn f(v: &Value) -> Option<f64> {
    v.as_f64()
}
fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{what}: {a} vs {b}");
}
fn kind(k: &TokKind) -> &'static str {
    match k {
        TokKind::Text => "text",
        TokKind::Tab => "tab",
        TokKind::Para => "para",
        TokKind::Esc => "esc",
        TokKind::Code => "code",
        TokKind::Stack => "stack",
        TokKind::Open => "open",
        TokKind::Close => "close",
    }
}
fn opt(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}
fn u16s(x: &str) -> Vec<u16> {
    x.encode_utf16().collect()
}

#[test]
fn mtext_matches() {
    let w: Value = serde_json::from_str(include_str!("data/mtext_oracle.json")).unwrap();
    let raws: Vec<&str> = w["raws"].as_array().unwrap().iter().map(|x| s(x)).collect();
    for (i, raw) in raws.iter().enumerate() {
        let toks = tokenize(raw);
        let want = w["tokenize"][i].as_array().unwrap();
        assert_eq!(toks.len(), want.len(), "tokenize {raw:?}");
        for (t, e) in toks.iter().zip(want) {
            assert_eq!(kind(&t.kind), s(&e["kind"]), "kind {raw:?}");
            assert_eq!(t.src, s(&e["src"]), "src {raw:?}");
            assert_eq!(t.plain, s(&e["plain"]), "plain {raw:?}");
            if t.kind == TokKind::Stack {
                assert_eq!((t.num.as_str(), t.den.as_str(), t.sep.as_str()), (s(&e["num"]), s(&e["den"]), s(&e["sep"])), "stack {raw:?}");
            }
        }
        assert_eq!(plain_of(raw), s(&w["plainOf"][i]), "plainOf {raw:?}");
        assert_eq!(has_formatting(raw), w["hasFormatting"][i].as_bool().unwrap(), "hasFormatting {raw:?}");
        let p = parse(raw);
        let wp = &w["parse"][i];
        assert_eq!(p.plain, s(&wp["plain"]), "parse plain {raw:?}");
        let ws = wp["segs"].as_array().unwrap();
        assert_eq!(p.segs.len(), ws.len(), "segs {raw:?}");
        let mut ids: Vec<*const MStyle> = Vec::new();
        for (g, e) in p.segs.iter().zip(ws) {
            assert_eq!(g.text, s(&e["text"]), "seg text {raw:?}");
            assert_eq!((g.para, g.tab), (e["para"].as_bool().unwrap(), e["tab"].as_bool().unwrap()), "seg flags {raw:?}");
            match (&g.stack, e["stack"].as_object()) {
                (Some(a), Some(b)) => {
                    assert_eq!((a.num.as_str(), a.den.as_str(), a.sep.as_str()), (s(&b["num"]), s(&b["den"]), s(&b["sep"])))
                }
                (None, None) => {}
                _ => panic!("stack {raw:?}"),
            }
            // style sharing: the n-th distinct style object in the JS is the n-th in Rust
            let ptr = std::rc::Rc::as_ptr(&g.st);
            let sid = ids.iter().position(|q| *q == ptr).unwrap_or_else(|| {
                ids.push(ptr);
                ids.len() - 1
            });
            assert_eq!(sid as u64, e["sid"].as_u64().unwrap(), "style identity {raw:?}");
            let st = &g.st;
            let j = &e["st"];
            let color = match &st.color {
                Some(MColor::Aci(n)) => serde_json::json!({ "aci": n }),
                Some(MColor::Rgb(r)) => serde_json::json!({ "rgb": r }),
                None => Value::Null,
            };
            assert_eq!(color.to_string(), j["color"].to_string(), "color {raw:?}");
            for (name, v) in [("b", st.b), ("i", st.i), ("u", st.u), ("o", st.o), ("k", st.k), ("px", st.px)] {
                assert_eq!(v, j[name].as_bool().unwrap(), "{name} {raw:?}");
            }
            let h = match st.h {
                Some(HSize::Rel(r)) => ("rel", r),
                Some(HSize::Abs(a)) => ("abs", a),
                None => ("", 0.0),
            };
            let jh = j["h"].as_object().and_then(|o| o.iter().next()).map_or(("", 0.0), |(k, v)| (k.as_str(), v.as_f64().unwrap()));
            assert_eq!(h, jh, "h {raw:?}");
            for (name, v) in [("w", st.w), ("obl", st.obl), ("tr", st.tr)] {
                assert_eq!(v, f(&j[name]), "{name} {raw:?}");
            }
            assert_eq!(st.font, opt(&j["font"]), "font {raw:?}");
            assert_eq!(st.shx, j["shx"].as_bool().unwrap_or(false), "shx {raw:?}");
            close(st.pi, f(&j["pi"]).unwrap(), "pi");
            close(st.pl, f(&j["pl"]).unwrap(), "pl");
            assert_eq!(st.pq, opt(&j["pq"]), "pq {raw:?}");
            let pt: Option<Vec<f64>> = j["pt"].as_array().map(|a| a.iter().map(|x| f(x).unwrap()).collect());
            assert_eq!(st.pt.as_ref().map(|v| v.as_ref().clone()), pt, "pt {raw:?}");
        }
    }
    for e in w["edits"].as_array().unwrap() {
        assert_eq!(edit_plain(s(&e["raw"]), s(&e["o"]), s(&e["n"])), opt(&e["r"]), "edit {e}");
    }
    for e in w["hunks"].as_array().unwrap() {
        let got: Vec<Vec<u64>> =
            hunks(&u16s(s(&e["a"])), &u16s(s(&e["b"]))).iter().map(|h| h.iter().map(|x| *x as u64).collect()).collect();
        let want: Vec<Vec<u64>> =
            e["r"].as_array().unwrap().iter().map(|h| ["a0", "a1", "b0", "b1"].iter().map(|k| h[k].as_u64().unwrap()).collect()).collect();
        assert_eq!(got, want, "hunks {e}");
    }
    for e in w["heightFactor"].as_array().unwrap() {
        let st = match &e["st"] {
            Value::Object(o) => {
                let mut m = MStyle::default();
                if let Some(r) = o.get("h").and_then(|h| h.get("rel")).and_then(Value::as_f64) {
                    m.h = Some(HSize::Rel(r));
                }
                if let Some(a) = o.get("h").and_then(|h| h.get("abs")).and_then(Value::as_f64) {
                    m.h = Some(HSize::Abs(a));
                }
                Some(m)
            }
            _ => None,
        };
        close(height_factor(st.as_ref(), f(&e["h"]).unwrap()), f(&e["r"]).unwrap(), &format!("heightFactor {e}"));
    }
    for e in w["withPlain"].as_array().unwrap() {
        let (o, n) = (&e["o"], &e["n"]);
        let got = with_plain(o["mt"].as_str(), s(&o["s"]), s(&n["s"]));
        match (&e["r"], got) {
            (Value::String(x), None) if x == "same" => assert!(o.get("mt").is_none(), "{e}"),
            (Value::String(x), Some(Some(g))) if x == "same" => assert_eq!(Some(g.as_str()), o["mt"].as_str(), "{e}"),
            (Value::Object(r), Some(g)) => assert_eq!(g.as_deref(), r.get("mt").and_then(Value::as_str), "{e}"),
            (Value::Object(r), None) => assert!(!r.contains_key("mt") || n.get("mt").is_some(), "{e}"),
            (r, g) => panic!("withPlain {e}: {r:?} vs {g:?}"),
        }
    }
    for e in w["richOf"].as_array().unwrap() {
        let o = &e["e"];
        let got = rich_of(o["mt"].as_str(), s(&o["s"]));
        match (&e["r"], got) {
            (Value::Null, None) => {}
            (r, Some(g)) => {
                assert_eq!(s(&r["plain"]), g.plain, "{e}");
                assert_eq!(r["n"].as_u64().unwrap() as usize, g.segs.len(), "{e}");
            }
            (r, g) => panic!("richOf {e}: {r:?} vs {g:?}"),
        }
    }
}
