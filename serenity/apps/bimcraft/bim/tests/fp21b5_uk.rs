//! The UK section names of struct-types.js (BimCraft 0.17.0: UB, UC, PFC, EA, UEA, SHS, RHS, CHS, CFSHS, CFRHS, CFCHS) against the release's
//! own answers: tests/data/fp21b5_uk_oracle.json, made by tests/fp21b5_uk_oracle.mjs (the names the b3 oracle left out):
//!   node tests/fp21b5_uk_oracle.mjs tests/data <scratch dir> <release folder>
mod common_e;
use cc_bim::draw::struct_types as st;
use cc_bim::draw::writer::W;
use common_e::{close, load, open};
use serde_json::{Value as J, json};

fn base() -> String {
    std::fs::read_to_string(format!("{}/tests/data/fp21b3_base.ifc", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn n(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn s(v: &J) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn min_in(v: &J) -> st::MemberIn {
    let d = st::MemberIn::default();
    st::MemberIn {
        shape: v.get("shape").map_or(d.shape.clone(), s),
        width: v
            .get("width")
            .map_or(d.width, |x| if x.is_string() { x.as_str().and_then(|t| t.parse().ok()).unwrap_or(f64::NAN) } else { n(x) }),
        depth: v
            .get("depth")
            .map_or(d.depth, |x| if x.is_string() { x.as_str().and_then(|t| t.parse().ok()).unwrap_or(f64::NAN) } else { n(x) }),
        section: v.get("section").map_or(d.section.clone(), s),
        material: v.get("material").map_or(d.material.clone(), s),
        profile_id: v.get("profileId").map_or(d.profile_id.clone(), s),
    }
}
fn spec_json(sp: &st::MemberSpec) -> J {
    let mut o = json!({"shape": sp.shape, "width": sp.width, "depth": sp.depth, "section": sp.section, "material": sp.material, "area": sp.area, "mass": sp.mass, "name": sp.name});
    o["rec"] = match sp.rec {
        None => J::Null,
        Some(r) => json!({"name": r.name}),
    };
    o
}

#[test]
fn uk_catalogue_and_specs() {
    let o = load("fp21b5_uk_oracle.json");
    let p = &o["pure"];
    for (f_, want) in p["names"].as_object().unwrap() {
        let l = st::section_names(f_);
        let got = json!({"n": l.len(), "first": l.first(), "last": l.last(), "mid": l.get(l.len() >> 1), "all": l.len()});
        close(&got, want, &format!("names {f_}"));
    }
    for r in p["records"].as_array().unwrap() {
        let name = r[0].as_str().unwrap();
        let got = st::section_record(name);
        assert_eq!(got.is_some(), !r[1].is_null(), "record {name}");
        if let Some(g) = got {
            assert_eq!(g.name, r[1]["name"].as_str().unwrap(), "record {name}");
            assert_eq!(g.family, r[1]["family"].as_str().unwrap(), "record {name}");
            assert_eq!(g.kind, r[1]["kind"].as_str().unwrap(), "record {name}");
            for (k, v) in [
                ("d", g.d()),
                ("bf", g.bf()),
                ("tw", g.tw()),
                ("tf", g.tf()),
                ("r", g.r()),
                ("b", g.b()),
                ("t", g.t()),
                ("ro", g.ro()),
                ("ri", g.ri()),
            ] {
                if let Some(want) = r[1].get(k) {
                    close(&json!(v), want, &format!("record {name}.{k}"));
                }
            }
        }
    }
    let mut api = open(base());
    let mut w = W::new(&mut api).unwrap();
    assert_eq!(p["specs"].as_array().unwrap().len(), 13);
    for r in p["specs"].as_array().unwrap() {
        let name = format!("spec {}", r["s"]);
        let min = min_in(&r["s"]);
        for (key, with) in [("noW", false), ("withW", true)] {
            let got = if with { st::member_spec(&min, Some(&mut w)) } else { st::member_spec(&min, None) };
            let want = &r[key];
            match (got, want.get("threw")) {
                (Err(e), Some(t)) => assert_eq!(&e.0, t.as_str().unwrap(), "{name} {key}"),
                (Err(e), None) => panic!("{name} {key}: Rust threw {}", e.0),
                (Ok(_), Some(t)) => panic!("{name} {key}: JS threw {t}"),
                (Ok(sp), None) => {
                    let mut w_ = want.clone();
                    if let Some(o) = w_.as_object_mut() {
                        o.retain(|k, _| {
                            ["shape", "width", "depth", "section", "material", "area", "mass", "name", "rec"].contains(&k.as_str())
                        });
                        if let Some(rec) = o.get_mut("rec").filter(|x| !x.is_null()) {
                            *rec = json!({"name": rec["name"]});
                        }
                    }
                    close(&spec_json(&sp), &w_, &format!("{name} {key}"));
                    if with && let Some(loops) = r.get("loops").filter(|l| !l.is_null()) {
                        close(&json!(st::section_loops(&sp)), loops, &format!("{name} loops"));
                        if let Some(p) = &sp.profile {
                            assert_eq!(&st::profile_key(p), r["key"].as_str().unwrap(), "{name} key");
                        }
                    }
                }
            }
        }
    }
}
