//! drawing-model.js against the JS: `tests/drawing_model_oracle.mjs` ran the 0.17.0 module under node (every operation on several
//! drawings, among them a large one with sections, details, breaks, sheets and hidden bodies; the readers and the file-version
//! tests on hostile input; two sequences of operations) and saved what it answered and what it did to the drawing
//! (`tests/data/drawing_model_oracle.json`). Every case is replayed, numbers at 1e-9.

mod a2_common;
use a2_common::{dec, replay};
use cc_part::drawing_model as m;
use cc_part::jv;
use serde_json::{Value, json};
use std::collections::HashMap;

const DATA: &str = include_str!("data/drawing_model_oracle.json");

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn pairs(v: &Value) -> Vec<(&str, Value)> {
    v.as_object().map(|o| o.iter().map(|(k, x)| (k.as_str(), x.clone())).collect()).unwrap_or_default()
}
fn n(x: f64) -> Value {
    jv::num(x)
}
fn strs(v: Vec<String>) -> Value {
    Value::Array(v.into_iter().map(Value::String).collect())
}
fn opt(v: Option<Value>) -> Value {
    v.unwrap_or(Value::Null)
}

fn apply(op: &str, d: &mut Value, a: &[Value]) -> Result<Value, String> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(Value::Null);
    Ok(match op {
        "nextLetter" => json!(m::next_letter(d)),
        "newId" => json!(m::new_id(d, s(&arg(0)))?),
        "setLayout" => {
            m::set_layout(d, s(&arg(0)), &pairs(&arg(1)));
            Value::Null
        }
        "viewSheet" => json!(m::view_sheet(d, s(&arg(0)))?),
        "viewIds" => strs(m::view_ids(Some(d))),
        "descendants" => strs(m::descendants(d, s(&arg(0)))),
        "defaultAlign" => opt(m::default_align(Some(d), s(&arg(0)))),
        "alignOf" => opt(m::align_of(Some(d), s(&arg(0)))),
        "addView" => json!(m::add_view(d, &arg(0), s(&arg(1)))?),
        "setHideBodies" => {
            m::set_hide_bodies(d, s(&arg(0)), Some(&arg(1)));
            Value::Null
        }
        "inheritHidden" => {
            m::inherit_hidden(d, s(&arg(0)), arg(1).as_str());
            Value::Null
        }
        "removeView" => strs(m::remove_view(d, s(&arg(0)))),
        "showView" => {
            m::show_view(d, s(&arg(0)));
            Value::Null
        }
        "moveToSheet" => {
            m::move_to_sheet(d, s(&arg(0)), s(&arg(1)));
            Value::Null
        }
        "copyView" => json!(m::copy_view(d, s(&arg(0)), s(&arg(1)))?),
        "addSheet" => json!(m::add_sheet(d, &arg(0))?),
        "setSheet" => {
            m::set_sheet(d, s(&arg(0)), &arg(1));
            Value::Null
        }
        "removeSheet" => json!(m::remove_sheet(d, s(&arg(0)))?),
        "addBreak" => json!(m::add_break(d, &arg(0))?),
        "removeBreak" => {
            m::remove_break(d, s(&arg(0)));
            Value::Null
        }
        "addBreakout" => json!(m::add_breakout(d, &arg(0))?),
        "removeBreakout" => {
            m::remove_breakout(d, s(&arg(0)));
            Value::Null
        }
        "breaksFor" => Value::Array(m::breaks_for(Some(d), s(&arg(0)))?),
        "geometryKey" => json!(m::geometry_key(Some(d))),
        "setPerBody" => {
            m::set_per_body(d, s(&arg(0)), s(&arg(1)), &pairs(&arg(2)));
            Value::Null
        }
        "setViewName" => {
            m::set_view_name(d, s(&arg(0)), Some(&arg(1)));
            Value::Null
        }
        "viewNameOf" => json!(m::view_name_of(Some(d), s(&arg(0)))),
        "canShade" => json!(m::can_shade(Some(d), s(&arg(0)))),
        "shadeOf" => opt(m::shade_of(Some(d), s(&arg(0))).map(|x| json!(x))),
        "reshapeDetail" => {
            let id = s(&arg(0)).to_string();
            let spec = arg(1);
            let has = jv::arr(d.get("views")).iter().any(|v| jv::s(v, "id") == id);
            let target: &mut Value = if has {
                d.get_mut("views")
                    .and_then(Value::as_array_mut)
                    .and_then(|vs| vs.iter_mut().find(|v| jv::s(v, "id") == id))
                    .ok_or("no view")?
            } else {
                d.get_mut("detail").ok_or("Cannot read properties of undefined")?
            };
            m::reshape_detail(target, &spec)?;
            Value::Null
        }
        "readDetailRegion" => {
            let mut out = json!({"id": "v9", "type": "detail"});
            m::read_detail_region(&arg(0), &mut out).map_err(|_| "need".to_string())?;
            out
        }
        "usesViewSet" => json!(m::uses_view_set(Some(d))),
        "usesMargins" => json!(m::uses_margins(Some(d))),
        "usesSheetControls" => json!(m::uses_sheet_controls(Some(d))),
        "usesHiddenBodies" => json!(m::uses_hidden_bodies(Some(d))),
        "usesViewNames" => json!(m::uses_view_names(Some(d))),
        "usesShadedViews" => json!(m::uses_shaded_views(Some(d))),
        "usesStepsFacesWindows" => json!(m::uses_steps_faces_windows(Some(d))),
        "sheetsOf" => Value::Array(m::sheets_of(Some(d))),
        "frameBox" => {
            let sheet = m::sheets_of(Some(d)).into_iter().find(|x| jv::s(x, "id") == s(&arg(0)));
            let f = m::frame_box(sheet.as_ref(), jv::as_num(a.get(1)).unwrap_or(f64::NAN), jv::as_num(a.get(2)).unwrap_or(f64::NAN));
            json!({"l": n(f.l), "r": n(f.r), "t": n(f.t), "b": n(f.b), "x0": n(f.x0), "y0": n(f.y0), "x1": n(f.x1), "y1": n(f.y1), "w": n(f.w), "h": n(f.h), "own": f.own})
        }
        other => return Err(format!("unknown op {other}")),
    })
}

#[test]
fn drawing_model_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    let mut drawings: HashMap<String, Value> = HashMap::new();
    for c in &cases {
        if c["fn"] == "drawing" {
            drawings.insert(s(&c["input"]["dn"]).to_string(), dec(&c["out"]["ok"]));
        }
    }
    let (count, bad) = replay(DATA, &|f, i| match f {
        "drawing" => Ok(drawings.get(s(&i["dn"])).cloned().unwrap_or(Value::Null)),
        "op" => {
            let before = drawings.get(s(&i["dn"])).cloned().unwrap_or_else(|| json!({}));
            let mut d = before.clone();
            let ret = apply(s(&i["op"]), &mut d, jv::arr(i.get("args")))?;
            let mut o = json!({"ret": ret});
            if jv::stringify(&d) != jv::stringify(&before) {
                jv::set(&mut o, "d", d);
            }
            Ok(o)
        }
        "seq" => {
            let mut d = drawings.get(s(&i["dn"])).cloned().unwrap_or_else(|| json!({}));
            let mut outs = Vec::new();
            for st in jv::arr(i.get("steps")) {
                let a = jv::arr(Some(st));
                let r = match apply(s(&a[0]), &mut d, &a[1..]) {
                    Ok(v) => v,
                    Err(e) => json!({"error": e}),
                };
                outs.push(json!([a[0].clone(), r]));
            }
            Ok(json!({"outs": outs, "d": d}))
        }
        "validScale" => Ok(json!(m::valid_scale(i.get("i")))),
        "isViewRef" => Ok(json!(m::is_view_ref(i.get("i")))),
        "validFrame" => Ok(json!(m::valid_frame(i.get("i")))),
        "readMargins" => Ok(match m::read_margins(i.get("i")) {
            m::Margins::NotMargins => json!(false),
            m::Margins::Builtin => Value::Null,
            m::Margins::Own(v) => v,
        }),
        "marginsFit" => {
            Ok(json!(m::margins_fit(&i["m"], jv::as_num(i.get("W")).unwrap_or(f64::NAN), jv::as_num(i.get("H")).unwrap_or(f64::NAN))))
        }
        "cleanViewName" => {
            let (name, cut, lines) = m::clean_view_name(i.get("i").filter(|x| !x.is_null()));
            Ok(json!({"name": name, "cut": cut, "lines": lines}))
        }
        "readPerBody" => Ok(opt(m::read_per_body(i.get("i")))),
        "readSaved" => Ok(opt(m::read_saved(i.get("i")))),
        "cleanHidden" => Ok(Value::Array(m::clean_hidden(i.get("i")))),
        "snapTo" => {
            let a = jv::arr(i.get("i"));
            Ok(n(m::snap_to(jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN))))
        }
        "snapMove" => {
            let a = jv::arr(i.get("i"));
            let g = |k: usize| jv::as_num(a.get(k)).unwrap_or(f64::NAN);
            let p = jv::arr(a.first());
            let r = m::snap_move([jv::as_num(p.first()).unwrap_or(f64::NAN), jv::as_num(p.get(1)).unwrap_or(f64::NAN)], g(1), g(2), g(3));
            Ok(json!([n(r[0]), n(r[1])]))
        }
        "sheetCtl" => {
            let d = json!({"sheet": i["k"].clone()});
            Ok(json!(m::uses_sheet_controls(Some(&d))))
        }
        "flat" => Ok(json!(m::uses_flat_dims(i.get("d")))),
        "edgeSym" => Ok(json!(m::uses_edge_symbol(i.get("d")))),
        "viewSet" => Ok(json!(m::uses_view_set(i.get("d")))),
        other => Err(format!("unknown {other}")),
    });
    assert!(bad.is_empty(), "{} cases, {} wrong:\n{}", count, bad.len(), bad.join("\n"));
    assert!(count > 1100);
}
