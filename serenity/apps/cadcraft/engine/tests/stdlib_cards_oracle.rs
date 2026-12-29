//! stdlib_cards.rs and stdlib_items.rs (`FAMILIES`, `standardCards`, `cardDefaults`, `cardItem`, `memberPolys`, `placeMember`
//! of stdlib.js and `sectionItem`, `partItem`, `localItem` of shapes/items.js; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/stdlib_cards_oracle.json` was made by `node stdlib_cards_oracle.mjs <0.17.0 app dir>
//! > data/stdlib_cards_oracle.json`: every family's cards (a hash over all of them), searches, 60 items (sections as a section
//! and as an elevation, every part family at three sizes, options out of range), seven members placed in a model, and the
//! spellings `findSection` takes. The UK sections (the Blue Book) are not in the Rust table yet and are left out of the cases.

use cc_engine::Lang;
use cc_engine::stdlib_cards::*;
use cc_m3d::Model;
use serde_json::Value;

/// JSON equal, numbers to 1e-9 (relative).
fn same(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{at}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{at}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            let mut kx2 = kx.clone();
            kx2.sort();
            ky.sort();
            assert_eq!(kx2, ky, "{at}: keys");
            for (k, p) in x {
                same(p, &y[k], &format!("{at}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}

fn hash(cards: &[Card]) -> i32 {
    let mut h: i32 = 0;
    for c in cards {
        let mut a: i32 = 0;
        for ch in format!("{}{}{}", c.name, c.model, c.size).chars() {
            let mut b = [0u16; 2];
            // the JavaScript hashes code points, not UTF-16 units
            let _ = ch.encode_utf16(&mut b);
            a = a.wrapping_mul(31).wrapping_add(i32::try_from(u32::from(ch)).unwrap());
        }
        h = h.wrapping_mul(31).wrapping_add(a);
    }
    h
}

fn card_value(c: &Card) -> Value {
    serde_json::json!({ "key": c.key, "size": c.size, "name": c.name, "model": c.model, "source": c.source })
}

#[test]
fn cards_items_and_members_match() {
    let o: Value = serde_json::from_str(include_str!("data/stdlib_cards_oracle.json")).unwrap();
    let lang = Lang::new(&o["strings"]);
    let tv = |k: &str, v: &[(&str, String)]| lang.t(k, v);
    // families
    let fams = families();
    let want = o["families"].as_array().unwrap();
    assert_eq!(fams.len(), want.len(), "families");
    for (f, w) in fams.iter().zip(want) {
        assert_eq!(f.key, w["key"].as_str().unwrap());
        assert_eq!(f.group == Group::Sections, w["group"] == "sections", "{} group", f.key);
        assert_eq!(f.source, w["source"].as_str().unwrap(), "{} source", f.key);
        assert_eq!(f.label(&tv), w["label"].as_str().unwrap(), "{} label", f.key);
        let opts: Vec<&str> = w["options"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
        assert_eq!(f.options, opts, "{} options", f.key);
        assert_eq!(f.units, w["units"].as_str(), "{} units", f.key);
    }
    // cards
    let mut cards_seen = 0;
    for c in o["cards"].as_array().unwrap() {
        let key = c["key"].as_str().unwrap();
        let q = c["q"].as_str().unwrap_or("");
        let what = format!("cards {key} {q:?}");
        let (got, total) = standard_cards(key, q, usize::try_from(c["limit"].as_u64().unwrap()).unwrap(), &tv);
        assert_eq!(total as u64, c["total"].as_u64().unwrap(), "{what} total");
        assert_eq!(got.len() as u64, c["n"].as_u64().unwrap(), "{what} shown");
        cards_seen += got.len();
        if let Some(h) = c["hash"].as_i64() {
            assert_eq!(i64::from(hash(&got)), h, "{what} hash");
            let first: Vec<Value> = got.iter().take(3).map(card_value).collect();
            same(&Value::Array(first), &c["first"], &format!("{what} first"));
            let last: Vec<Value> = got.iter().skip(got.len().saturating_sub(2)).map(card_value).collect();
            same(&Value::Array(last), &c["last"], &format!("{what} last"));
        } else {
            let all: Vec<Value> = got.iter().map(card_value).collect();
            same(&Value::Array(all), &c["first"], &what);
        }
    }
    assert!(cards_seen > 1500, "{cards_seen}");
    // items
    let (mut oks, mut errs) = (0, 0);
    for i in o["items"].as_array().unwrap() {
        let (key, size) = (i["key"].as_str().unwrap(), i["size"].as_str().unwrap());
        let what = format!("item {key} {size} {}", i["opts"]);
        same(&card_defaults(key, size), &i["defaults"], &format!("{what} defaults"));
        let r = &i["r"];
        match card_item(key, size, &i["opts"], &tv) {
            Ok(it) => {
                oks += 1;
                assert_eq!(r["ok"], true, "{what}: the JavaScript refused");
                same(&it, &r["item"], &what);
            }
            Err((e, field)) => {
                errs += 1;
                assert_eq!(r["ok"], false, "{what}: {e}");
                assert_eq!(e, r["error"].as_str().unwrap(), "{what} error");
                assert_eq!(field.as_deref(), r["field"].as_str(), "{what} field");
            }
        }
    }
    assert!(oks >= 50 && errs >= 6, "{oks} {errs}");
    // members
    for m in o["members"].as_array().unwrap() {
        let name = m["name"].as_str().unwrap();
        let sec = find_section(m["sec"].as_str().unwrap()).unwrap();
        let pt = |v: &Value| (!v.is_null()).then(|| [v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap()]);
        let (a, b, z0, k) = (pt(&m["a"]), pt(&m["b"]).unwrap(), m["z0"].as_f64().unwrap(), m["k"].as_f64().unwrap());
        let r = &m["r"];
        if let Some(e) = r.get("error") {
            assert_eq!(member_polys(sec, a, b, z0, k, &tv).unwrap_err(), e.as_str().unwrap(), "{name}");
            continue;
        }
        let (polys, len) = member_polys(sec, a, b, z0, k, &tv).unwrap();
        same(&serde_json::json!(len), &r["length"], &format!("{name} length"));
        let want = r["polys"].as_array().unwrap();
        assert_eq!(polys.len(), want.len(), "{name} faces");
        for (i, (p, w)) in polys.iter().zip(want).enumerate() {
            let got = if w.is_array() { serde_json::json!(p.loops[0]) } else { serde_json::json!({ "loops": p.loops }) };
            same(&got, w, &format!("{name} face {i}"));
        }
        let mut model = Model::new();
        let placed = model.change("Member", |mm| place_member(mm, sec, a, b, z0, k, &tv).map_err(|_| cc_m3d::Error::Type)).unwrap();
        let w = &r["placed"];
        assert_eq!(placed, w["iid"].as_f64().unwrap(), "{name} iid");
        let inst = model.root().unwrap().insts.get(placed).unwrap();
        same(&serde_json::json!(inst.m), &w["m"], &format!("{name} matrix"));
        let def = model.def(&inst.def).unwrap();
        assert_eq!(def.name, w["name"].as_str().unwrap(), "{name} name");
        assert_eq!(def.verts.len() as u64, w["verts"].as_u64().unwrap(), "{name} verts");
        assert_eq!(def.faces.len() as u64, w["faces"].as_u64().unwrap(), "{name} faces in def");
        let info = cc_m3d::def::with_plain_face_tris(|| cc_m3d::solids::solid_info(def));
        assert_eq!(info.closed, w["closed"].as_bool().unwrap(), "{name} closed");
        same(&serde_json::json!(info.volume.unwrap()), &w["volume"], &format!("{name} volume"));
    }
    // findSection
    for f in o["finds"].as_array().unwrap() {
        let n = f["n"].as_str().unwrap();
        assert_eq!(find_section(n).map(|s| s.name.as_str()), f["found"].as_str(), "find {n:?}");
    }
}
