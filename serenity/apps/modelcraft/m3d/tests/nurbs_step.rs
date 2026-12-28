//! JS-oracle test for `cc_m3d::nurbs_step` (nurbs/step.js of the 0.17.0 tree, run under Node): `shell_of` on the 23 solids
//! of the `nurbs_brep` oracle (plus a coarse tolerance and an open box) and `derive_topology` of a box. Expected values are
//! the Node output (`data/nurbs_step_oracle.json`), made with
//!   node oracle_step.mjs tests/data/nurbs_brep_oracle.json > tests/data/nurbs_step_oracle.json
//! Floats to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use cc_m3d::nurbs_brep::Item;
use cc_m3d::nurbs_step as st;
use cc_m3d::nurbs_trim::Trim;
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_step_oracle.json");

fn lp(v: &Value) -> Vec<[f64; 2]> {
    list(v).iter().map(|p| [num(&p[0]), num(&p[1])]).collect()
}
fn items(v: &Value) -> Vec<Item> {
    list(v)
        .iter()
        .map(|i| Item {
            surface: surf(&i["surface"]),
            trim: if i["trim"].is_null() {
                None
            } else {
                Some(Trim {
                    outer: if i["trim"]["outer"].is_null() { None } else { Some(lp(&i["trim"]["outer"])) },
                    holes: list(&i["trim"]["holes"]).iter().map(lp).collect(),
                })
            },
        })
        .collect()
}
fn sum_p(a: &[[f64; 3]]) -> f64 {
    a.iter().map(|p| p[0] + 2.0 * p[1] + 3.0 * p[2]).sum()
}

fn summary(r: &Result<st::ShellOut, String>) -> Value {
    match r {
        Err(why) => json!({ "ok": { "fail": why } }),
        Ok(o) => {
            let sh = &o.shell;
            json!({ "ok": {
                "stats": { "faces": o.stats.faces, "edges": o.stats.edges, "vertices": o.stats.vertices, "loops": o.stats.loops, "euler": o.stats.euler },
                "verts": sh.verts,
                "edges": sh.edges.iter().map(|e| json!({ "v0": e.v0, "v1": e.v1, "n": e.pts.len(), "first": e.pts[0], "last": e.pts[e.pts.len() - 1], "sum": sum_p(&e.pts) })).collect::<Vec<_>>(),
                "faces": sh.faces.iter().map(|f| json!({ "sense": f.sense, "loops": f.loops.iter().map(|l| l.iter().map(|o| json!([o.e, o.fwd])).collect::<Vec<_>>()).collect::<Vec<_>>() })).collect::<Vec<_>>(),
            } })
        }
    }
}

#[test]
fn shell_of_matches_js() {
    let want = parse(ORACLE);
    let mut n = 0;
    for c in list(&want["cases"]) {
        let its = items(&c["items"]);
        let tol = c["tol"].as_f64().unwrap_or(0.05);
        let got = summary(&st::shell_of(&its, tol));
        same(&format!("shell_of {}", c["name"]), &got, &c["r"]);
        n += 1;
    }
    assert!(n >= 25, "cases: {n}");
}

#[test]
fn derive_topology_matches_js() {
    use cc_m3d::nurbs_solid as sol;
    let want = parse(ORACLE);
    let cases = list(&want["derive"]);
    assert!(!cases.is_empty());
    for c in cases {
        let (d, id, _, _) =
            sol::box_(&cc_m3d::nurbs_doc::new_doc(), [1.0, 2.0, 3.0], [10.0, 20.0, 30.0], "").unwrap_or_else(|e| panic!("{}", e.code));
        let bare: Vec<_> =
            sol::solids(&d).iter().map(|x| cc_m3d::nurbs_doc::SolidRec { brep: None, brep_json: None, ..x.clone() }).collect();
        let d2 = sol::with_solids(&d, bare);
        let (d3, rep) = sol::derive_topology(&d2, &id, 0.05).unwrap_or_else(|e| panic!("{}", e.code));
        let w = &c["report"];
        assert_eq!(rep.ok, w["ok"].as_bool().unwrap_or(false));
        assert_eq!(rep.edges.map(|x| x as u64), w["edges"].as_u64());
        assert_eq!(rep.exact.map(|x| x as u64), w["exact"].as_u64());
        assert_eq!(rep.fitted.map(|x| x as u64), w["fitted"].as_u64());
        let sd = sol::solid(&d3, &id).and_then(|x| x.brep.as_ref());
        assert_eq!(sd.is_some(), c["hasBrep"].as_bool().unwrap_or(false));
        assert_eq!(sd.map(|b| b.edges.len() as u64), c["edges"].as_u64());
    }
}

/// Compare two STEP texts line by line: everything but the numbers exactly, the numbers to 1e-9 (relative, at least 1).
fn step_same(what: &str, got: &str, want: &str) {
    let (g, w): (Vec<&str>, Vec<&str>) = (got.split('\n').collect(), want.split('\n').collect());
    assert_eq!(g.len(), w.len(), "{what}: line count");
    let mut bad: Vec<String> = Vec::new();
    for (i, (a, b)) in g.iter().zip(&w).enumerate() {
        if a == b {
            continue;
        }
        if !line_same(a, b) {
            bad.push(format!("{what} line {}: got {a}\n want {b}", i + 1));
        }
    }
    assert!(bad.is_empty(), "{} differing lines:\n{}", bad.len(), bad.iter().take(8).cloned().collect::<Vec<_>>().join("\n"));
}

fn tokens(s: &str) -> Vec<(bool, String)> {
    // numbers are runs of digits with a '.' (STEP reals) possibly signed and with an exponent; the rest is text
    let b: Vec<char> = s.chars().collect();
    let mut out: Vec<(bool, String)> = Vec::new();
    let mut i = 0;
    let mut text = String::new();
    while i < b.len() {
        let c = b[i];
        let prev_ok = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == '_' || b[i - 1] == '#');
        if (c.is_ascii_digit() || ((c == '-' || c == '+') && i + 1 < b.len() && b[i + 1].is_ascii_digit())) && prev_ok {
            let mut j = i + 1;
            while j < b.len() && (b[j].is_ascii_digit() || b[j] == '.') {
                j += 1;
            }
            if j < b.len() && b[j] == 'E' && j + 1 < b.len() && (b[j + 1].is_ascii_digit() || b[j + 1] == '-' || b[j + 1] == '+') {
                j += 2;
                while j < b.len() && b[j].is_ascii_digit() {
                    j += 1;
                }
            }
            let t: String = b[i..j].iter().collect();
            if t.contains('.') {
                if !text.is_empty() {
                    out.push((false, std::mem::take(&mut text)));
                }
                out.push((true, t));
                i = j;
                continue;
            }
        }
        text.push(c);
        i += 1;
    }
    if !text.is_empty() {
        out.push((false, text));
    }
    out
}

fn line_same(a: &str, b: &str) -> bool {
    let (ta, tb) = (tokens(a), tokens(b));
    ta.len() == tb.len()
        && ta.iter().zip(&tb).all(|(x, y)| {
            if x.0 != y.0 {
                return false;
            }
            if !x.0 {
                return x.1 == y.1;
            }
            match (x.1.parse::<f64>(), y.1.parse::<f64>()) {
                (Ok(p), Ok(q)) => (p - q).abs() <= 1e-9 * q.abs().max(1.0),
                _ => x.1 == y.1,
            }
        })
}

#[test]
fn write_step_matches_js() {
    let want = parse(include_str!("data/nurbs_step_write_oracle.json"));
    let mut n = 0;
    for c in list(&want["cases"]) {
        let name = c["name"].as_str().unwrap_or("?").to_string();
        let doc =
            cc_m3d::nurbs_doc::from_json(&c["doc"].to_string(), &cc_m3d::nurbs_doc::CAPS).unwrap_or_else(|e| panic!("{name}: {}", e.code));
        let o = &c["o"];
        let opts = st::WriteOpts {
            name: o["name"].as_str().unwrap_or("nurbs").to_string(),
            author: o["author"].as_str().unwrap_or("").to_string(),
            org: o["org"].as_str().unwrap_or("").to_string(),
            time: Some("2026-03-04T05:06:07.123Z".to_string()),
            tol: 0.05,
        };
        let r = st::write_step(&doc, &opts).unwrap_or_else(|e| panic!("{name}: {}", e.code));
        step_same(&name, &r.text, c["text"].as_str().unwrap_or(""));
        let ws = list(&c["solids"]);
        assert_eq!(r.solids.len(), ws.len(), "{name}: solids");
        for (g, w) in r.solids.iter().zip(&ws) {
            assert_eq!(g.id, w["id"].as_str().unwrap_or(""), "{name}");
            assert_eq!(g.closed, w["closed"].as_bool().unwrap_or(false), "{name}");
            assert_eq!(g.curves, w["curves"].as_str(), "{name}");
            assert_eq!(g.why.as_deref(), w["why"].as_str(), "{name}");
            if g.closed {
                assert_eq!(g.faces as u64, w["faces"].as_u64().unwrap_or(0), "{name} faces");
                assert_eq!(g.edges as u64, w["edges"].as_u64().unwrap_or(0), "{name} edges");
                assert_eq!(g.vertices as u64, w["vertices"].as_u64().unwrap_or(0), "{name} vertices");
                assert_eq!(g.loops as u64, w["loops"].as_u64().unwrap_or(0), "{name} loops");
                assert_eq!(g.euler, w["euler"].as_i64().unwrap_or(0), "{name} euler");
            }
            assert_eq!(g.voids.map(|x| x as u64), w["voids"].as_u64(), "{name} voids");
            assert_eq!(g.fitted.map(|x| x as u64), w["fitted"].as_u64(), "{name} fitted");
        }
        let wsh = list(&c["sheets"]);
        assert_eq!(r.sheets.len(), wsh.len(), "{name}: sheets");
        for (g, w) in r.sheets.iter().zip(&wsh) {
            assert_eq!(
                (g.id.as_str(), g.closed, g.faces as u64),
                (w["id"].as_str().unwrap_or(""), w["closed"].as_bool().unwrap_or(false), w["faces"].as_u64().unwrap_or(0))
            );
        }
        n += 1;
    }
    assert!(n >= 20, "cases {n}");
}

#[test]
fn real_and_str_match_js() {
    let r = |x: f64| st::real(x).unwrap_or_default();
    assert_eq!(r(1.0), "1.");
    assert_eq!(r(-0.0), "0.");
    assert_eq!(r(2.5e-7), "2.5E-7");
    assert_eq!(r(1e21), "1.E+21");
    assert_eq!(r(0.1), "0.1");
    assert_eq!(st::real(f64::NAN).err().map(|e| e.code), Some("nurbs.err.step_number"));
    assert_eq!(st::str_lit("it's \\ \u{3a9} \u{1F600}"), "'it''s \\\\ \\X2\\03A9\\X0\\ \\X4\\0001F600\\X0\\'");
}
