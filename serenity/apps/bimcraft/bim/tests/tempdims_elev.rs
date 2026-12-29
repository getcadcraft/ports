//! tempdims-elev.js (BimCraft 0.17.0): the click-and-type figures of what is picked in an elevation, a section or the 3D view, and the
//! distances along a wall (draw/tempdims_elev.rs). Every figure's `apply(mm)` is run at three distances and compared with the operation the
//! JavaScript sent to its mock host. Expected values come from the JavaScript, recorded in data/tempdims_elev_oracle.json by:
//!   node tests/tempdims_elev_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use std::rc::Rc;

use cc_bim::draw::m::V2;
use cc_bim::draw::tempdims_elev::{
    Action, Ctx, Sel, View, along_wall, crossing_spans, elev_figures, face_ends_from, parallel_sin, wall_in_frame,
};
use common_e::{close, load};
use serde_json::{Value as J, json};

const MMS: [f64; 3] = [150.5, 1200.0, -50.0];

fn jn(x: f64) -> J {
    if x.is_finite() { json!(x) } else { J::Null }
}
fn jv(p: V2) -> J {
    json!([jn(p[0]), jn(p[1])])
}
fn rnd1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}
fn view_of(v: &J) -> View {
    let p = |k: &str| [v[k][0].as_f64().unwrap_or(f64::NAN), v[k][1].as_f64().unwrap_or(f64::NAN)];
    View { right: p("right"), dir: p("dir"), base: v["base"].as_f64().unwrap_or(0.0), level_x: v["levelX"].as_f64().unwrap_or(0.0) }
}
fn sel_of(s: &J) -> Sel {
    let g = |k: &str| s.get(k).and_then(|x| x.as_str()).map(str::to_string);
    Sel {
        wall: g("wall"),
        cross: g("cross"),
        opening: g("opening"),
        hole: g("hole"),
        floor: g("floor"),
        level: g("level"),
        column: g("column"),
        beam: g("beam"),
    }
}
fn act(a: &Action) -> J {
    a.to_json()
}
fn figures(sel: &J, view: &J, model: &J, o: &J) -> J {
    let fmt = |mm: f64| format!("{}", cc_bim::js::num_str(rnd1(mm)));
    let t = |k: &str, v: &[(&str, &str)]| if v.is_empty() { k.to_string() } else { format!("{k}:{}", v[0].1) };
    let ctx = Ctx {
        fmt: &fmt,
        t: &t,
        from: o["from"].as_str().map(str::to_string),
        grow: o["grow"].as_str().map(str::to_string),
        size_name: Rc::new(|w, h| format!("{}x{}", cc_bim::js::num_str(w), cc_bim::js::num_str(h))),
        has_refuse: o["refuse"].as_bool().unwrap_or(true),
    };
    let f = elev_figures(&sel_of(sel), &view_of(view), model, &ctx);
    J::Array(
        f.iter()
            .map(|x| {
                json!({ "id": x.id, "a": jv(x.a), "b": jv(x.b), "off": jn(x.off), "text": x.text, "value": jn(x.value), "min": jn(x.min),
                    "apply": x.apply.as_ref().map_or(J::Null, |a| J::Array(MMS.iter().map(|mm| act(&a(*mm))).collect())) })
            })
            .collect(),
    )
}
fn wall<'a>(model: &'a J, guid: &str) -> &'a J {
    model["walls"].as_array().and_then(|w| w.iter().find(|x| x["guid"] == guid)).unwrap_or(&J::Null)
}
fn along(model: &J, guid: &str, hole: bool) -> J {
    let (w, o) = if hole {
        let mut found = (J::Null, J::Null);
        for q in model["walls"].as_array().cloned().unwrap_or_default() {
            if let Some(h) = q["holes"].as_array().and_then(|h| h.iter().find(|x| x["guid"] == guid)) {
                found = (q.clone(), h.clone());
            }
        }
        found
    } else {
        let o = model["openings"].as_array().and_then(|a| a.iter().find(|x| x["guid"] == guid)).cloned().unwrap_or(J::Null);
        (model["walls"].as_array().and_then(|a| a.iter().find(|x| x["id"] == o["wall"])).cloned().unwrap_or(J::Null), o)
    };
    J::Array(
        along_wall(model, &w, &o, hole)
            .iter()
            .map(|d| {
                json!({ "id": d.id, "s0": jn(d.s0), "s1": jn(d.s1), "value": jn(d.value),
                    "offsets": MMS.iter().map(|m| jn((d.offset)(*m))).collect::<Vec<_>>(),
                    "fits": MMS.iter().map(|m| (d.fits)((d.offset)(*m))).collect::<Vec<_>>() })
            })
            .collect(),
    )
}

#[test]
fn elevation_figures_agree_with_the_javascript() {
    let d = load("tempdims_elev_oracle.json");
    let (m1, m2) = (&d["model"], &d["model2"]);
    let views = d["views"].as_array().cloned().unwrap_or_default();
    let mut kinds = std::collections::BTreeMap::new();
    for (i, c) in d["cases"].as_array().unwrap().iter().enumerate() {
        let (name, a) = (c[0].as_str().unwrap(), &c[1]);
        let got = match name {
            "elevFigures" => {
                let model = if a[2] == "model2" { m2 } else { m1 };
                figures(&a[0], &views[a[1].as_u64().unwrap() as usize], model, &a[3])
            }
            "elevFigures-null" => {
                // a missing selection or snapshot gives no figures (the host passes none: nothing to compute)
                json!([])
            }
            "faceEndsFrom" => {
                let w = wall(m1, a[0].as_str().unwrap());
                let r = face_ends_from(m1["walls"].as_array().unwrap(), w, a[1].as_str().unwrap());
                json!([jn(r[0]), jn(r[1])])
            }
            "crossingSpans" => {
                let w = wall(m1, a[0].as_str().unwrap());
                let (y0, y1) = (a[1].as_f64().unwrap_or(f64::NEG_INFINITY), a[2].as_f64().unwrap_or(f64::INFINITY));
                J::Array(crossing_spans(m1, w, y0, y1).iter().map(|s| json!({ "guid": s.guid, "s0": jn(s.s0), "s1": jn(s.s1) })).collect())
            }
            "alongWall" => along(m1, a[0].as_str().unwrap(), a[1].as_bool().unwrap()),
            "wallInFrame" => {
                let w = wall(m1, a[0].as_str().unwrap());
                match wall_in_frame(&view_of(&views[a[1].as_u64().unwrap() as usize]), m1, w) {
                    None => J::Null,
                    Some(r) => {
                        let at: Vec<J> = [0.0, 100.0, 2500.0].iter().map(|s| jn(r.at(*s))).collect();
                        json!({ "u": jv(r.u), "len": jn(r.len), "along": jn(r.along), "xa": jn(r.xa), "x0": jn(r.x0), "x1": jn(r.x1), "floor": jn(r.floor),
                        "parallel": r.parallel, "at": at })
                    }
                }
            }
            "PARALLEL_SIN" => jn(parallel_sin()),
            other => panic!("unknown {other}"),
        };
        *kinds.entry(name).or_insert(0) += 1;
        close(&got, &c[2], &format!("case {i} {name} {}", a.to_string().chars().take(140).collect::<String>()));
    }
    assert!(kinds["elevFigures"] > 150 && kinds["alongWall"] >= 9, "{kinds:?}");
}
