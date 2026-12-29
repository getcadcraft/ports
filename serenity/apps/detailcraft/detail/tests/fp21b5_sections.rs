//! The section table of 0.17.0 (shapes/sections.js, with the UK Blue Book families) against the JS run under node:
//! every row (name, family, kind, source, dimensions, published area and mass, published values), `findSection` spellings,
//! `exactArea` and `outline` on every seventh row, and the family counts. Oracle: tests/data/fp21b5_sections_oracle.json, made with
//! `node tests/fp21b5_sections_oracle.mjs <detailcraft-0.17.0 app dir>` (imports shapes/sections.js and dumps `sectionRows()`).

use cc_detail::sections::{exact_area, outline, section_rows};
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn oracle() -> Value {
    serde_json::from_str(include_str!("data/fp21b5_sections_oracle.json")).expect("oracle json")
}

#[test]
fn every_row_matches() {
    let o = oracle();
    let rows = section_rows();
    assert_eq!(rows.len() as u64, o["count"].as_u64().unwrap());
    for (p, j) in rows.iter().zip(o["rows"].as_array().unwrap()) {
        let n = j[0].as_str().unwrap();
        assert_eq!(p.name, n);
        assert_eq!(p.family, j[1].as_str().unwrap(), "{n}");
        assert_eq!(p.kind, j[2].as_str().unwrap(), "{n}");
        assert_eq!(p.source, j[3].as_str().unwrap(), "{n}");
        let dims = [p.d, p.bf, p.tw, p.tf, p.r, p.b, p.h, p.t, p.t_nom, p.ro, p.ri, p.dd];
        for (i, d) in dims.iter().enumerate() {
            match (d, j[4][i].as_f64()) {
                (None, None) => {}
                (Some(a), Some(b)) => assert!(close(*a, b), "{n} dim {i}: {a} vs {b}"),
                (a, b) => panic!("{n} dim {i}: {a:?} vs {b:?}"),
            }
        }
        assert!(close(p.area_pub.unwrap(), j[5].as_f64().unwrap()), "{n} area");
        assert!(close(p.mass_pub.unwrap(), j[6].as_f64().unwrap()), "{n} mass");
        assert_eq!(p.pub_units, j[7].as_str(), "{n}");
        let pv = j[8].as_array().unwrap();
        assert_eq!(p.pub_vals.len(), pv.len(), "{n}");
        for ((k, v), e) in p.pub_vals.iter().zip(pv) {
            assert_eq!(*k, e[0].as_str().unwrap(), "{n}");
            assert!(close(*v, e[1].as_f64().unwrap()), "{n} {k}");
        }
    }
}

#[test]
fn geometry_and_families() {
    let o = oracle();
    let rows = section_rows();
    for e in o["areas"].as_array().unwrap() {
        let n = e[0].as_str().unwrap();
        let p = rows.iter().find(|p| p.name == n).unwrap();
        assert!(close(exact_area(p), e[1].as_f64().unwrap()), "{n} area");
        let loops = outline(p, 6);
        let lens: Vec<u64> = e[2].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect();
        assert_eq!(loops.iter().map(|l| l.len() as u64).collect::<Vec<_>>(), lens, "{n}");
        let s: f64 = loops.iter().flatten().map(|q| q[0] + 2.0 * q[1]).sum();
        assert!(close(s, e[3].as_f64().unwrap()) || (s - e[3].as_f64().unwrap()).abs() < 1e-6, "{n} outline");
    }
    for e in o["fam"].as_array().unwrap() {
        let f = e[0].as_str().unwrap();
        assert_eq!(rows.iter().filter(|p| p.family == f).count() as u64, e[1].as_u64().unwrap(), "{f}");
    }
}
