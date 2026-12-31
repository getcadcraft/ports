//! doc-odt.js (BimCraft 0.17.0) against the JavaScript (oracle file data/fp22_b4_odt_oracle.json):
//!   node tests/oracle_js/fp22_b4_odt.mjs tests/data <bimcraft-0.17.0 release folder>
//! Whole files are compared entry by entry (the xml as text, with content.xml's fixed style block written @CS@; styles.xml and pictures by
//! length and a position-weighted sum).
mod fp22_b2_common;
use cc_bim::doc_odt as od;
use cc_bim::jsv::{jnum, jstr};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp22_b4_odt_oracle.json");

fn sum(d: &[u8]) -> f64 {
    let mut s: u64 = 0;
    for (i, b) in d.iter().enumerate() {
        s = (s + (i as u64 + 1) * u64::from(*b)) % 4_294_967_291;
    }
    s as f64
}

fn base_of(v: &J) -> od::Base {
    od::Base { b: v["b"] == true, i: v["i"] == true }
}
fn u8s(a: &[u8]) -> J {
    json!({ "$u8": a })
}
fn pic_json(p: Option<od::Picture>) -> J {
    p.map_or(J::Null, |p| json!({ "type": p.media, "ext": p.ext, "w": jnum(p.w), "h": jnum(p.h) }))
}
fn unzip_stored(z: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut p = 0usize;
    let rd = |p: usize, n: usize| -> usize { z.get(p..p + n).map_or(0, |s| s.iter().rev().fold(0usize, |a, b| a * 256 + usize::from(*b))) };
    while rd(p, 4) == 0x0403_4b50 {
        let (n, nl, el) = (rd(p + 18, 4), rd(p + 26, 2), rd(p + 28, 2));
        let name = String::from_utf8_lossy(z.get(p + 30..p + 30 + nl).unwrap_or(&[])).to_string();
        let data = z.get(p + 30 + nl + el..p + 30 + nl + el + n).unwrap_or(&[]).to_vec();
        out.push((name, data));
        p += 30 + nl + el + n;
    }
    out
}
fn odt_json(blocks: &[J], title: &str, creator: &str, paper: &str) -> Result<J, String> {
    let z = od::doc_odt(blocks, title, creator, "2025-03-04T05:06:07.089Z", paper)?;
    let cs = od::content_styles();
    let entries: Vec<J> = unzip_stored(&z)
        .into_iter()
        .map(|(n, d)| {
            if n == "styles.xml" || n.starts_with("Pictures/") {
                json!({ "name": n, "len": d.len(), "sum": sum(&d) })
            } else {
                json!({ "name": n, "text": String::from_utf8_lossy(&d).replace(&cs, "@CS@") })
            }
        })
        .collect();
    Ok(json!({ "size": z.len(), "sum": sum(&z), "entries": entries }))
}

fn run(f: &str, a: &[J], doc: &J) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    let a2 = a.get(2).cloned().unwrap_or(J::Null);
    let num = |v: &J| v.as_f64().unwrap_or(f64::NAN);
    Some(match f {
        "inlineXml" => {
            let runs =
                if a0 == "hostile" { if a1 == "undef" { J::Null } else { a1.clone() } } else { doc["runSets"][a0.as_str()?].clone() };
            let base = if a0 == "hostile" { od::Base::default() } else { base_of(&a1) };
            od::inline_xml(Some(&runs), base).map(|s| jstr(&s))
        }
        "listXml" => od::list_xml(&doc["lists"][a0.as_str()?], a1 == true).map(|s| jstr(&s)),
        "tableXml" => {
            let t = if a0 == "t16" { json!({ "rows": [vec![json!([]); 16]] }) } else { doc["tables"][a0.as_str()?].clone() };
            od::table_xml(&t, a1.as_u64()? as usize, num(&a2)).map(|(s, x)| json!({ "styles": s, "xml": x }))
        }
        "pictureInfo" => {
            let v = match a0.as_str()? {
                "other" => a1.clone(),
                "undefined" => return Some(od::picture_info(None).map(pic_json)),
                k => u8s(&doc["pics"][k].as_array()?.iter().map(|n| n.as_u64().unwrap_or(0) as u8).collect::<Vec<u8>>()),
            };
            od::picture_info(Some(&v)).map(pic_json)
        }
        "listStyle" => Ok(jstr(&od::list_style(a0.as_str()?, a1 == true))),
        "contentStyles" => Ok(jstr(&od::content_styles())),
        "paraStyle" => {
            let s = |i: usize| a.get(i).and_then(J::as_str).unwrap_or("").to_string();
            Ok(jstr(&od::para_style(&s(0), &s(1), &s(2), &s(3))))
        }
        "stylesXml" => Ok(jstr(&od::styles_xml(a0.as_str()?))),
        "plain" => Ok(jstr(&od::plain(&a0))),
        "docOdt" => {
            let (title, creator, paper) =
                (a1["title"].as_str().unwrap_or(""), a1["creator"].as_str().unwrap_or("BimCraft"), a1["paper"].as_str().unwrap_or("a4"));
            let title = if a1.get("title").is_some_and(J::is_null) { "" } else { title };
            let creator = if a1.get("creator").is_some_and(J::is_null) { "" } else { creator };
            let blocks: Vec<J> = match a0.as_str()? {
                "undefinedBlocks" | "nullBlocks" => vec![],
                "many" => (0..400).map(|i| json!({ "t": if i % 3 != 0 { "p" } else { "h" }, "level": 1 + (i % 4), "runs": [{ "s": format!("Line {i} {}", "word ".repeat(i % 7)) }] })).collect(),
                k => doc["blocks"][k].as_array()?.clone(),
            };
            odt_json(&blocks, title, creator, paper)
        }
        _ => return None,
    })
}

#[test]
fn doc_odt_matches_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 230, &run);
    assert!(
        bad.is_empty(),
        "{} differ, first: {:#?}",
        bad.len(),
        bad.iter()
            .take(5)
            .map(|s| {
                let (l, r) = s.split_once(" vs ").unwrap_or((s, ""));
                let n = l.chars().zip(r.chars()).take_while(|(a, b)| a == b).count();
                s.chars()
                    .take(60)
                    .chain(" … ".chars())
                    .chain(l.chars().skip(n.saturating_sub(100)).take(300))
                    .chain(" ¦ ".chars())
                    .chain(r.chars().skip(n.saturating_sub(100)).take(300))
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
    );
}
