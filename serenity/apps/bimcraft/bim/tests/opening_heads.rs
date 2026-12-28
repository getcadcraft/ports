//! opening-heads.js (draw/opening_heads.rs). Expected values come from the JavaScript (BimCraft 0.17.0), recorded in
//! data/opening_heads_oracle.json by:
//!   node tests/opening_heads_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::opening_heads::*;
use cc_bim::draw::writer::W;
use common_e::{close, f, load, read_op};
use serde_json::{Value as J, json};

fn pts_of(v: &J) -> Option<Vec<PtB>> {
    v.as_array().map(|a| a.iter().map(|p| [f(&p[0]), f(&p[1]), p.get(2).and_then(J::as_f64).unwrap_or(0.0)]).collect())
}
fn raw(v: &J) -> Option<RawHead> {
    if v.is_null() {
        return None;
    }
    Some(RawHead {
        kind: v["kind"].as_str().unwrap().to_string(),
        rise: v["rise"].as_f64().unwrap_or(f64::NAN),
        radius: v["radius"].as_f64().unwrap_or(f64::NAN),
        pts: pts_of(&v["pts"]),
    })
}
fn pt_json(p: &PtB) -> J {
    if p[2] != 0.0 { json!([p[0], p[1], p[2]]) } else { json!([p[0], p[1]]) }
}
fn head_json(h: &Option<Head>) -> J {
    let Some(h) = h else { return J::Null };
    let mut o = json!({ "kind": h.kind });
    match h.kind.as_str() {
        "arch" => o["rise"] = json!(h.rise),
        "rounded" => o["radius"] = json!(h.radius),
        "outline" => o["pts"] = J::Array(h.pts.as_ref().unwrap().iter().map(pt_json).collect()),
        _ => {}
    }
    o
}
fn res(r: cc_bim::api::R<Option<[f64; 2]>>) -> J {
    match r {
        Ok(v) => ok(json!(v)),
        Err(e) => json!({ "threw": e.0 }),
    }
}
fn ok(v: J) -> J {
    json!({ "ok": v })
}
fn hole_json(o: &HoleOpening) -> J {
    let mut j = json!({ "offset": o.offset, "width": o.width, "sill": o.sill, "height": o.height });
    if o.head.is_some() {
        j["head"] = head_json(&o.head);
    }
    j
}
fn hole(v: &J) -> HoleOpening {
    HoleOpening {
        offset: f(&v["offset"]),
        width: f(&v["width"]),
        sill: f(&v["sill"]),
        height: f(&v["height"]),
        head: clean_head(raw(&v["head"]).as_ref()),
    }
}

#[test]
fn head_geometry() {
    let d = load("opening_heads_oracle.json");
    for c in d["cases"].as_array().unwrap() {
        let h = raw(&c["head"]);
        let (w, ht) = (f(&c["w"]), f(&c["h"]));
        let tag = c["head"].to_string();
        close(&ok(head_json(&clean_head(h.as_ref()))), &c["clean"], &format!("clean {tag}"));
        close(&ok(json!(head_problem(h.as_ref(), w, ht))), &c["problem"], &format!("problem {tag} {w}x{ht}"));
        close(&ok(J::Array(head_path(h.as_ref(), w, ht).iter().map(pt_json).collect())), &c["path"], &format!("path {tag} {w}x{ht}"));
        close(&ok(json!(head_area(h.as_ref(), w, ht))), &c["area"], &format!("area {tag} {w}x{ht}"));
        close(&ok(json!(reveal_length(h.as_ref(), w, ht))), &c["reveal"], &format!("reveal {tag} {w}x{ht}"));
        for (i, x) in [-5.0, 0.0, w / 3.0, w / 2.0, w - 0.0000001, w, w + 1.0, w * 2.0].iter().enumerate() {
            close(&res(head_span_at(h.as_ref(), w, ht, *x)), &c["spans"][i], &format!("span {tag} {w}x{ht} at {x}"));
        }
        for (i, y) in [-5.0, 0.0, ht / 3.0, ht / 2.0, ht * 0.9, ht - 1e-7, ht, ht + 1.0].iter().enumerate() {
            close(&res(head_width_at(h.as_ref(), w, ht, *y)), &c["widths"][i], &format!("width {tag} {w}x{ht} at {y}"));
        }
    }
}

#[test]
fn faceted_outlines_and_boxes() {
    let d = load("opening_heads_oracle.json");
    let first = pts_of(&d["boxes"][0]["pts"]).unwrap();
    for c in d["fac"].as_array().unwrap() {
        let step = c["step"].as_f64().unwrap_or(HEAD_STEP);
        let dia = c["dia"].as_f64().unwrap_or(f64::NAN);
        let got = head_outline(c["kind"].as_str().unwrap(), f(&c["w"]), f(&c["h"]), 300.0, 150.0, dia, Some(&first), step);
        close(&ok(json!(got.unwrap())), &c["out"], &c.to_string());
    }
    for b in d["boxes"].as_array().unwrap() {
        let pts = pts_of(&b["pts"]).unwrap();
        close(&ok(json!(outline_box(&pts))), &b["box"], &b["pts"].to_string());
        close(&ok(json!(outline_simple(&pts))), &b["simple"], &b["pts"].to_string());
        close(&ok(json!(outline_points(&pts, std::f64::consts::PI / 180.0))), &b["points"], &b["pts"].to_string());
        let raw = RawHead { kind: "outline".into(), rise: f64::NAN, radius: f64::NAN, pts: Some(pts) };
        close(&ok(json!(head_area(Some(&raw), 1.0, 1.0))), &b["area"], &b["pts"].to_string());
    }
    for h in d["holes"].as_array().unwrap() {
        close(&ok(hole_json(&hole_of(&hole(&h["o"])))), &h["out"], &h["o"].to_string());
    }
    let mut hit = 0;
    for c in d["cuts"].as_array().unwrap() {
        let got = at_cut(&hole(&c["o"]), f(&c["z"])).unwrap();
        hit += usize::from(got.is_some());
        close(&ok(got.as_ref().map_or(J::Null, hole_json)), &c["out"], &c.to_string());
    }
    assert!(hit > 20);
}

#[test]
fn heads_and_areas_from_the_file() {
    let d = load("opening_heads_oracle.json");
    let text = d["text"].as_str().unwrap().to_string();
    let mut n = 0;
    for op in d["reads"].as_array().unwrap() {
        let name = op["name"].as_str().unwrap().to_string();
        let id = f(&op["id"]);
        let (wd, ht) = (op["wd"].as_f64().unwrap_or(0.0), op["ht"].as_f64().unwrap_or(0.0));
        read_op(text.clone(), op, |w: &mut W<'_>| {
            n += 1;
            Ok(if name.starts_with("readHead") { head_json(&read_head(w, id)?) } else { json!(opening_area(w, id, wd, ht)?) })
        });
    }
    assert!(n > 40);
}
