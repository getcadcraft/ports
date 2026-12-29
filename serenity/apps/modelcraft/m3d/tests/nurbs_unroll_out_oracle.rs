//! JS-oracle test for `cc_m3d::nurbs_unroll_out` (nurbs/unroll-out.js of the 0.17.0 tree, run under Node): DXF, SVG and tiled PDF text of
//! flat pieces and nets (every unit, papers by name, unknown name and own size, overlap and margin, several pages, turned sheets, empty
//! geometry, text with markup characters). Expected values are Node output (`data/nurbs_unroll_out_oracle.json`), made with
//!   node oracle_unroll_out.mjs > tests/data/nurbs_unroll_out_oracle.json
//! A text over 3000 characters is compared by its UTF-16 length, an FNV-1a hash of its code units and its first and last 300 characters.

use cc_m3d::nurbs_unroll_out::*;
use serde_json::Value;

const ORACLE: &str = include_str!("data/nurbs_unroll_out_oracle.json");

fn pts(v: &Value) -> Vec<[f64; 2]> {
    v.as_array()
        .map(|a| a.iter().map(|p| [p[0].as_f64().unwrap_or(f64::NAN), p[1].as_f64().unwrap_or(f64::NAN)]).collect())
        .unwrap_or_default()
}
fn lines(v: &Value) -> Vec<Vec<[f64; 2]>> {
    v.as_array().map(|a| a.iter().map(pts).collect()).unwrap_or_default()
}
fn geometry(v: &Value) -> Geometry {
    Geometry {
        net: v["net"].as_bool().unwrap_or(false),
        cut: v["cut"]
            .as_array()
            .map(|a| a.iter().map(|c| CutLine { pts: pts(&c["pts"]), closed: c["closed"].as_bool().unwrap_or(false) }).collect())
            .unwrap_or_default(),
        fold: lines(&v["fold"]),
        valley: lines(&v["valley"]),
        bend: lines(&v["bend"]),
        texts: v["texts"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|t| Text {
                        at: [t["at"][0].as_f64().unwrap_or(0.0), t["at"][1].as_f64().unwrap_or(0.0)],
                        h: t["h"].as_f64().unwrap_or(0.0),
                        text: t["text"].as_str().unwrap_or("").to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        outline: if v["outline"].is_null() { None } else { Some(pts(&v["outline"])) },
        holes: lines(&v["holes"]),
        rulings: lines(&v["rulings"]),
        curves: lines(&v["curves"]),
    }
}

fn check(what: &str, got: &str, want: &Value) {
    match want {
        Value::String(s) => assert_eq!(got, s, "{what}"),
        o => {
            let units: Vec<u16> = got.encode_utf16().collect();
            assert_eq!(units.len() as u64, o["len"].as_u64().unwrap_or(0), "{what}: length");
            let mut h: u32 = 0x811c_9dc5;
            for u in &units {
                h ^= u32::from(*u);
                h = h.wrapping_mul(0x0100_0193);
            }
            assert_eq!(u64::from(h), o["hash"].as_u64().unwrap_or(0), "{what}: hash");
            let chars: Vec<char> = got.chars().collect();
            let head: String = chars.iter().take(300).collect();
            let tail: String = chars[chars.len().saturating_sub(300)..].iter().collect();
            assert_eq!(head, o["head"].as_str().unwrap_or(""), "{what}: head");
            assert_eq!(tail, o["tail"].as_str().unwrap_or(""), "{what}: tail");
        }
    }
}

#[test]
fn dxf_and_svg_match_js() {
    let w: Value = serde_json::from_str(ORACLE).expect("oracle json");
    for (key, svg) in [("dxf", false), ("svg", true)] {
        let list = w[key].as_array().expect("list");
        assert!(list.len() >= 30);
        for (n, c) in list.iter().enumerate() {
            let g = geometry(&w["geos"][c["g"].as_str().unwrap_or("")]);
            let unit = c["unit"].as_str().unwrap_or("mm");
            let got = if svg { to_svg(&g, unit) } else { to_dxf(&g, unit) };
            check(&format!("{key} {n} {} {unit}", c["g"]), &got, &c["r"]);
        }
    }
}

#[test]
fn tiled_pdf_matches_js() {
    let w: Value = serde_json::from_str(ORACLE).expect("oracle json");
    let list = w["pdf"].as_array().expect("list");
    assert!(list.len() >= 30);
    for (n, c) in list.iter().enumerate() {
        let g = geometry(&w["geos"][c["g"].as_str().unwrap_or("")]);
        let o = &c["opts"];
        let mut opts = PdfOpts::default();
        if let Some(u) = o["unit"].as_str() {
            opts.unit = u.to_string();
        }
        match &o["paper"] {
            Value::String(s) => opts.paper = Paper::Name(s.clone()),
            Value::Array(a) => opts.paper = Paper::Size([a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0)]),
            _ => {}
        }
        if let Some(v) = o["overlap"].as_f64() {
            opts.overlap = v;
        }
        if let Some(v) = o["margin"].as_f64() {
            opts.margin = v;
        }
        let got = to_pdf_tiled(&g, &opts);
        let want = &c["r"];
        let what = format!("pdf {n} {} {o}", c["g"]);
        assert_eq!(got.pages as u64, want["pages"].as_u64().unwrap_or(u64::MAX), "{what}: pages");
        assert_eq!(got.cols, want["cols"].as_f64().unwrap_or(f64::NAN), "{what}: cols");
        assert_eq!(got.rows, want["rows"].as_f64().unwrap_or(f64::NAN), "{what}: rows");
        assert_eq!(got.paper, want["paper"].as_str().unwrap_or(""), "{what}: paper");
        check(&what, &got.text, &want["text"]);
    }
}
