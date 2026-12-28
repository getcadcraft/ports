//! JS-oracle test for `places` (ifc/places.js at modelcraft-0.17.0, run under Node). Expected values are the Node output
//! in `data/places_oracle.json`, made with
//!   node --no-warnings oracle_places.mjs > lib/io-ifc/tests/data/places_oracle.json
//! (matOf, placeOfMat, compose, invert, turnAbout, fromTwoPoints over 140+ places including 1e300 and -0; hashOf over
//! twelve lengths up to 2.5 MB; recordName / packRecord; parseRecords over 26 good and hostile texts; findRecord.)

use cc_io_ifc::js_json::{J, parse};
use cc_io_ifc::places::*;

const ORACLE: &str = include_str!("data/places_oracle.json");

fn g<'a>(j: &'a J, k: &str) -> &'a J {
    j.get(k).unwrap_or_else(|| panic!("missing {k}"))
}
fn arr(j: &J) -> &[J] {
    match j {
        J::Arr(a) => a,
        o => panic!("not an array: {o:?}"),
    }
}
fn st(j: &J) -> &str {
    match j {
        J::Str(s) => s,
        o => panic!("not a string: {o:?}"),
    }
}
/// A number, with the oracle's tokens for NaN / infinity / -0.
fn n(j: &J) -> f64 {
    match j {
        J::Num(x) => *x,
        J::Str(s) => match s.as_str() {
            "$NaN" => f64::NAN,
            "$Inf" => f64::INFINITY,
            "$-Inf" => f64::NEG_INFINITY,
            "$-0" => -0.0,
            o => panic!("{o}"),
        },
        o => panic!("not a number: {o:?}"),
    }
}
fn near(a: f64, b: f64, what: &str) {
    assert!((a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs().min(1e12)), "{what}: rust {a} js {b}");
}
fn pl(j: &J) -> Place {
    let f = |k: &str| j.get(k).map_or(f64::NAN, n);
    Place { x: f("x"), y: f("y"), z: f("z"), turn: f("turn") }
}
fn same_place(a: &Place, b: &Place, what: &str) {
    near(a.x, b.x, &format!("{what} x"));
    near(a.y, b.y, &format!("{what} y"));
    near(a.z, b.z, &format!("{what} z"));
    near(a.turn, b.turn, &format!("{what} turn"));
}
fn v3(j: &J) -> [f64; 3] {
    let a = arr(j);
    [n(&a[0]), n(&a[1]), n(&a[2])]
}

#[test]
fn constants() {
    let o = parse(ORACLE).unwrap();
    let c = g(&o, "consts");
    assert_eq!(PLACES_PSET, st(g(c, "PLACES_PSET")));
    assert_eq!(HASH_BYTES as f64, n(g(c, "HASH_BYTES")));
    same_place(&ZERO, &pl(g(c, "ZERO")), "ZERO");
}

#[test]
fn matrices_and_algebra() {
    let o = parse(ORACLE).unwrap();
    for (i, c) in arr(g(&o, "places")).iter().enumerate() {
        let p = pl(g(c, "p"));
        let m = mat_of(&p);
        for (k, w) in arr(g(c, "mat")).iter().enumerate() {
            near(m[k], n(w), &format!("matOf #{i}[{k}]"));
        }
        same_place(&place_of_mat(&m), &pl(g(c, "back")), &format!("placeOfMat #{i}"));
        same_place(&invert(&p), &pl(g(c, "inv")), &format!("invert #{i}"));
    }
    for (i, c) in arr(g(&o, "partial")).iter().enumerate() {
        let src = g(c, "p");
        // a missing or non-number field reads as 0 in the JS (`p.x || 0`); the Rust place holds numbers only
        let f = |k: &str| match src.get(k) {
            Some(J::Num(x)) => *x,
            _ => 0.0,
        };
        let p = Place { x: f("x"), y: f("y"), z: f("z"), turn: f("turn") };
        for (k, w) in arr(g(c, "mat")).iter().enumerate() {
            near(mat_of(&p)[k], n(w), &format!("partial matOf #{i}[{k}]"));
        }
        same_place(&invert(&p), &pl(g(c, "inv")), &format!("partial invert #{i}"));
    }
    for (i, c) in arr(g(&o, "compose")).iter().enumerate() {
        same_place(&compose(&pl(g(c, "a")), &pl(g(c, "b"))), &pl(g(c, "c")), &format!("compose #{i}"));
    }
    for (i, c) in arr(g(&o, "turnAbout")).iter().enumerate() {
        same_place(&turn_about(&pl(g(c, "p")), n(g(c, "d")), &v3(g(c, "c"))), &pl(g(c, "r")), &format!("turnAbout #{i}"));
    }
    for (i, c) in arr(g(&o, "twoPoints")).iter().enumerate() {
        let r = from_two_points(v3(g(c, "a0")), v3(g(c, "b0")), v3(g(c, "a1")), v3(g(c, "b1")));
        same_place(&r, &pl(g(c, "r")), &format!("fromTwoPoints #{i}"));
    }
}

#[test]
fn hash_of_the_first_megabyte() {
    let o = parse(ORACLE).unwrap();
    for c in arr(g(&o, "hash")) {
        let len = n(g(c, "n")) as usize;
        let bytes: Vec<u8> = (0..len).map(|i| ((i * 31 + 7 + (i >> 8) * 13) & 255) as u8).collect();
        assert_eq!(hash_of(&bytes), st(g(c, "h")), "n={len}");
    }
}

fn rec_of(j: &J) -> PlaceRecord {
    let f = |k: &str| {
        j.get(k).map_or(f64::NAN, |v| match v {
            J::Num(_) => n(v),
            _ => f64::NAN,
        })
    };
    PlaceRecord {
        file: st(g(j, "file")).to_string(),
        kind: j.get("kind").map_or("model".into(), |k| st(k).to_string()),
        size: j.get("size").cloned().unwrap_or(J::Null),
        hash: j.get("hash").cloned().unwrap_or(J::Null),
        x: f("x"),
        y: f("y"),
        z: f("z"),
        turn: if j.get("turn").is_none() { 0.0 } else { f("turn") },
        tilt: j.get("tilt").map(|t| {
            let a = arr(t);
            [n(&a[0]), n(&a[1])]
        }),
        by: j.get("by").map_or(String::new(), |b| st(b).to_string()),
        up: j.get("up").map(|u| st(u).to_string()),
        angle: j.get("angle").map(n),
        scale: j.get("scale").map(n),
    }
}

#[test]
fn record_names_and_packing() {
    let o = parse(ORACLE).unwrap();
    for (i, c) in arr(g(&o, "records")).iter().enumerate() {
        let r = rec_of(g(c, "r"));
        assert_eq!(record_name(&r), st(g(c, "name")), "recordName #{i}");
        assert_eq!(pack_record(&r), st(g(c, "packed")), "packRecord #{i}");
    }
}

fn got_rec(r: &PlaceRecord) -> String {
    format!(
        "{}|{}|{:?}|{:?}|{}|{}|{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}",
        r.file, r.kind, r.size, r.hash, r.x, r.y, r.z, r.turn, r.tilt, r.by, r.up, r.angle, r.scale
    )
}
fn want_rec(j: &J) -> String {
    let opt = |k: &str| match g(j, k) {
        J::Null => None,
        v => Some(v.clone()),
    };
    let size = opt("size").unwrap_or(J::Null);
    let hash = opt("hash").unwrap_or(J::Null);
    let tilt = opt("tilt").map(|t| {
        let a = arr(&t);
        [n(&a[0]), n(&a[1])]
    });
    // the Rust record keeps `by` as text ('' when the JSON has none or not text)
    let by = match g(j, "by") {
        J::Str(s) => s.clone(),
        _ => String::new(),
    };
    let up = match g(j, "up") {
        J::Str(s) => Some(s.clone()),
        _ => None,
    };
    let angle = opt("angle").map(|v| n(&v));
    let scale = opt("scale").map(|v| n(&v));
    format!(
        "{}|{}|{:?}|{:?}|{}|{}|{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}",
        st(g(j, "file")),
        st(g(j, "kind")),
        size,
        hash,
        n(g(j, "x")),
        n(g(j, "y")),
        n(g(j, "z")),
        n(g(j, "turn")),
        tilt,
        by,
        up,
        angle,
        scale
    )
}

#[test]
fn parse_records_good_and_hostile_texts() {
    let o = parse(ORACLE).unwrap();
    let p = g(&o, "parse");
    let texts = arr(g(p, "texts"));
    let results = arr(g(p, "results"));
    assert_eq!(texts.len(), results.len());
    for (t, w) in texts.iter().zip(results) {
        let t = arr(t);
        let got = parse_records(&[(st(&t[0]).to_string(), st(&t[1]).chars().take(100_000).collect())]);
        let want: Vec<String> = arr(w).iter().map(want_rec).collect();
        assert_eq!(got.iter().map(got_rec).collect::<Vec<_>>(), want, "parseRecords {t:?}");
    }
    // the whole object at once (the JS object keeps the first position of a repeated name; the texts have none)
    let all: Vec<(String, String)> = texts.iter().map(|t| (st(&arr(t)[0]).to_string(), st(&arr(t)[1]).to_string())).collect();
    let got = parse_records(&all);
    let want: Vec<String> = arr(g(p, "all")).iter().map(want_rec).collect();
    assert_eq!(got.iter().map(got_rec).collect::<Vec<_>>(), want);
}

#[test]
fn find_record_by_name_size_hash_kind() {
    let o = parse(ORACLE).unwrap();
    let list: Vec<PlaceRecord> = arr(g(&o, "findList"))
        .iter()
        .map(|j| {
            let mut r = rec_of(&{
                // the record as the parser keeps it (null → absent)
                let J::Obj(fields) = j else { panic!() };
                J::Obj(fields.iter().filter(|(_, v)| !matches!(v, J::Null)).cloned().collect())
            });
            r.by = String::new();
            r
        })
        .collect();
    for c in arr(g(&o, "find")) {
        let name = st(g(c, "name"));
        let size = match g(c, "size") {
            J::Null => None,
            v => Some(n(v)),
        };
        let hash = match g(c, "hash") {
            J::Null => None,
            v => Some(st(v)),
        };
        let kind = st(g(c, "kind"));
        let got = find_record(&list, name, size, hash, kind);
        match g(c, "r") {
            J::Null => assert!(got.is_none(), "{name}"),
            w => {
                let (r, changed) = got.unwrap_or_else(|| panic!("{name}: none"));
                assert_eq!(r.file, st(g(w, "file")));
                assert_eq!(r.kind, st(g(w, "kind")));
                assert_eq!(changed, matches!(g(w, "changed"), J::Bool(true)), "{name} {size:?} {hash:?} {kind}");
            }
        }
    }
}
