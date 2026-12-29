// Oracle test for plan_annos: the expected values come from the JavaScript
// (node tests/fp19f2_c_oracle.mjs tests/data/fp19f2_c_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::jsv::{get, jnum, jstr, num, sval};
use cc_bim::plan_annos as pa;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f2_c_oracle.json");

fn throws() -> J {
    json!({ "$throws": true })
}
fn nf(v: Option<&J>) -> f64 {
    match v {
        None | Some(J::Null) => f64::NAN,
        other => num(other),
    }
}
fn pt(v: Option<&J>) -> [f64; 2] {
    let a = v.and_then(J::as_array).cloned().unwrap_or_default();
    [nf(a.first()), nf(a.get(1))]
}
fn jp(p: [f64; 2]) -> J {
    json!([jnum(p[0]), jnum(p[1])])
}
fn jpts(v: &[[f64; 2]]) -> J {
    J::Array(v.iter().map(|p| jp(*p)).collect())
}
fn opt_pt(p: Option<[f64; 2]>) -> J {
    p.map_or(J::Null, jp)
}
fn some(v: Option<&J>) -> Option<&J> {
    v.filter(|x| !x.is_null())
}
fn unit_of(v: Option<&J>) -> String {
    match v {
        Some(J::String(s)) => s.clone(),
        _ => "mm".to_string(),
    }
}
fn frame_json(f: Option<pa::Frame>) -> J {
    match f {
        None => J::Null,
        Some(f) => {
            json!({ "pts": jpts(&f.pts), "origin": jp(f.origin), "u": jp(f.u), "n": jp(f.n), "s": f.s.iter().map(|x| jnum(*x)).collect::<Vec<_>>(), "order": f.order })
        }
    }
}
fn edit_json(r: Result<J, String>) -> J {
    match r {
        Ok(s) => json!({ "spec": s }),
        Err(e) => json!({ "error": e }),
    }
}
fn dim_json(d: &pa::Dim) -> J {
    J::Object(d.json())
}

fn run(name: &str, a: &[J]) -> Option<J> {
    let a0 = a.first();
    let a1 = a.get(1);
    let a2 = a.get(2);
    let a3 = a.get(3);
    let a4 = a.get(4);
    Some(match name {
        "columnPoints" => jpts(&pa::column_points(a0?)),
        "lineCross" => opt_pt(pa::line_cross(pt(a0), pt(a1), pt(a2), pt(a3))),
        "near" => J::Bool(pa::near(num(a0), num(a1), some(a2).map_or(0.01, |x| num(Some(x))))),
        "isWallReference" => J::Bool(pa::is_wall_reference(a0)),
        "locationOffset" => {
            let t = nf(a1);
            pa::location_offset(a0, t, a2, some(a3)).map_or(J::Null, jnum)
        }
        "referencePoint" => {
            let r = a0?;
            let walls: Vec<J> = a1.and_then(J::as_array).cloned().unwrap_or_default();
            if !r.is_object() {
                return Some(J::Null);
            }
            opt_pt(pa::reference_point(get(r, "wall"), get(r, "reference"), get(r, "station"), &walls, some(a2)))
        }
        "refPoint" => match pa::ref_point(a1, a0?, a2) {
            Some((p, live)) => json!({ "p": jp(p), "live": live }),
            None => J::Null,
        },
        "refElement" => {
            let ctx = a0?;
            let r = a1?;
            match pa::ref_element(Some(r), ctx, a2) {
                None => J::Null,
                Some(mut e) => {
                    let mut probe = serde_json::Map::new();
                    for k in a3.and_then(J::as_array).cloned().unwrap_or_default() {
                        let key = k.as_str().unwrap_or("").to_string();
                        probe.insert(key.clone(), pa::ref_prop(ctx, r, &key).unwrap_or(J::Null));
                    }
                    if let Some(m) = e.as_object_mut() {
                        m.insert("probe".to_string(), J::Object(probe));
                    }
                    e
                }
            }
        }
        "noteText" => jstr(&pa::note_text(a1?, a0?, a2, &unit_of(a3))),
        "fillFields" => {
            let no = |_: &str| None;
            jstr(&pa::fill_fields(&sval(a0), some(a1), &unit_of(a2), &no))
        }
        "validSpec" => J::Bool(pa::valid_spec(a0?)),
        "fmtDeg" => jstr(&pa::fmt_deg(nf(a0))),
        "fmtSpot" => jstr(&pa::fmt_spot(nf(a0), &sval(a1))),
        "spotValue" => jnum(pa::spot_value(a1?, a0?, a2)),
        "dimLine" => dim_json(&pa::dim_line(pt(a0), pt(a1), &sval(a2))),
        "chainDims" => {
            let pts: Vec<[f64; 2]> = a0.and_then(J::as_array).map(|v| v.iter().map(|p| pt(Some(p))).collect()).unwrap_or_default();
            let base = some(a5(a)).map(|b| {
                let v = b.as_array().cloned().unwrap_or_default();
                [pt(v.first()), pt(v.get(1))]
            });
            J::Array(pa::chain_dims(&pts, &sval(a1), nf(a2), cc_truthy(a3), nf(a4), base).iter().map(dim_json).collect())
        }
        "dimFrame" => {
            let ctx = a0?;
            let st = a2;
            frame_json(pa::dim_frame(a1?, &|r| pa::ref_point(Some(r), ctx, st).map(|x| x.0)))
        }
        "addRef" => {
            let ctx = a0?;
            let st = a3;
            edit_json(pa::add_ref(a1?, a2?, &|r| pa::ref_point(Some(r), ctx, st).map(|x| x.0)))
        }
        "removeRef" => {
            let ctx = a0?;
            let st = a3;
            edit_json(pa::remove_ref(a1?, num(a2) as usize, &|r| pa::ref_point(Some(r), ctx, st).map(|x| x.0)))
        }
        "moveRef" => {
            let ctx = a0?;
            let st = a4;
            edit_json(pa::move_ref(a1?, num(a2) as usize, a3?, &|r| pa::ref_point(Some(r), ctx, st).map(|x| x.0)))
        }
        "angleBasis" => match pa::angle_basis(a1?, a0?, a2) {
            Some(b) => json!({ "V": jp(b.v), "u1": jp(b.u1), "u2": jp(b.u2), "free": b.free }),
            None => J::Null,
        },
        "angleSweep" => match pa::angle_sweep(a1?, a0?, a2) {
            Some(s) => json!({ "V": jp(s.v), "a0": jnum(s.a0), "a1": jnum(s.a1), "deg": jnum(s.deg), "u1": jp(s.u1), "u2": jp(s.u2) }),
            None => J::Null,
        },
        "annoGeometry" => {
            let (ctx, rec, o) = (a0?, a1?, a2?);
            if !rec.is_object() {
                return Some(throws());
            }
            let r1 = |mm: f64| cc_bim::js::num_str(cc_bim::js::round(mm * 10.0) / 10.0);
            let units = sval(get(o, "units"));
            let opts = pa::GeoOpts {
                ratio: some(get(o, "ratio")).map_or(f64::NAN, |x| num(Some(x))),
                units: &units,
                fmt: if get(o, "fmt").and_then(J::as_str) == Some("r1") { Some(&r1) } else { None },
                turn: some(get(o, "turn")).map_or(0.0, |x| num(Some(x))),
                key: some(get(o, "key")).cloned(),
                gap: some(get(o, "gap")).map(|x| num(Some(x))),
                mark: None,
            };
            pa::anno_geometry(rec, ctx, &opts).unwrap_or(J::Null)
        }
        "annoCurves" => {
            let g = a0?;
            J::Array(pa::anno_curves(g).iter().map(|l| jpts(l)).collect())
        }
        "annoItems" => {
            let prims: Vec<J> = a0.and_then(J::as_array).cloned().unwrap_or_default();
            let (sc, ox, oy, f) = (num(a1), num(a2), num(a3), num(a4));
            J::Array(pa::anno_items(&prims, &|p| [p[0] * sc + ox, f * p[1] * sc + oy]))
        }
        "cleanSpec" => match pa::clean_spec(a0?) {
            Ok(s) => s,
            Err(_) => throws(),
        },
        "framePoints" => match pa::frame_points(&sval(a0), nf(a1), nf(a2), nf(a3), nf(a4)) {
            Some(v) => jpts(&v),
            None => J::Null,
        },
        _ => return None,
    })
}
fn a5(a: &[J]) -> Option<&J> {
    a.get(5)
}
fn cc_truthy(v: Option<&J>) -> bool {
    cc_bim::jsv::truthy(v)
}

fn resolve(doc: &J, v: &J) -> J {
    if let Some(k) = v.get("$fx").and_then(J::as_str) {
        return doc["fixtures"][k].clone();
    }
    v.clone()
}

#[test]
fn fp19f2_c_plan_annos() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut bad = Vec::new();
    let mut ran = 0;
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let f = c["fn"].as_str().unwrap_or("");
        let args: Vec<J> = c["args"].as_array().map(|a| a.iter().map(|x| resolve(&doc, x)).collect()).unwrap_or_default();
        match run(f, &args) {
            None => bad.push(format!("case {i}: no Rust function for {f}")),
            Some(got) => {
                ran += 1;
                if let Err(e) = fp19f_common::same(&c["out"], &got, &format!("{f}#{i}")) {
                    let a = serde_json::to_string(&args).unwrap_or_default();
                    bad.push(format!("{e}\n    args {}", a.chars().take(300).collect::<String>()));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), ran, bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(ran > 1100);
}
