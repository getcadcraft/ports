// Oracle test for depth_cue, services_row, explode_trade and pens: the expected values come from the JavaScript
// (node tests/fp19f_c_oracle.mjs <out> <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::jsv::{jarr_f, jnum, jobj, jstr, num, sval};
use cc_bim::{depth_cue as dc, explode_trade as et, pens as pn, services_row as sr};
use serde_json::{Map, Value as J};

fn s(a: &[J], i: usize) -> Option<String> {
    match a.get(i) {
        Some(J::String(x)) => Some(x.clone()),
        _ => None,
    }
}

fn run(name: &str, a: &[J]) -> Option<J> {
    Some(match name {
        "cleanCue" => dc::clean_cue(a.first()).map_or(J::Null, |c| c.json()),
        "shadeAt" => {
            let cue = dc::clean_cue(a.get(1));
            // the JS is handed an already clean cue (or null)
            let given = match a.get(1) {
                Some(J::Object(_)) => {
                    Some(dc::Cue { near: num(a.get(1)?.get("near")), far: num(a.get(1)?.get("far")), faint: num(a.get(1)?.get("faint")) })
                }
                _ => None,
            };
            let _ = cue;
            jnum(dc::shade_at(num(a.first()), given.as_ref()))
        }
        "cueColor" => {
            jstr(&dc::cue_color(num(a.first()), &s(a, 1).unwrap_or_else(|| "#000000".into()), &s(a, 2).unwrap_or_else(|| "#ffffff".into())))
        }
        "encodeServices" => {
            let sp = match a.first() {
                Some(v @ J::Object(_)) => Some(sr::Services {
                    storey: match v.get("storey") {
                        Some(J::String(g)) => Some(g.clone()),
                        _ => None,
                    },
                    hidden: match v.get("hidden") {
                        Some(J::Array(h)) => h.iter().map(|x| sval(Some(x))).collect(),
                        _ => vec![],
                    },
                }),
                _ => None,
            };
            jstr(&sr::encode_services(sp.as_ref()))
        }
        "decodeServices" => {
            let t = match a.first() {
                Some(J::Null) | None => String::new(),
                other => sval(other),
            };
            sr::decode_services(&t).map_or(J::Null, |x| x.json())
        }
        "systemTrade" => et::system_trade(a.first()).map_or(J::Null, jstr),
        "tradeOf" => et::trade_of(a.first().unwrap_or(&J::Null)),
        "bySystem" => J::Bool(s(a, 0).is_some_and(|c| et::by_system(&c))),
        "judgedClass" => et::judged_class(a.first(), a.get(1)).map_or(J::Null, |x| jstr(&x)),
        "tradeOffsets" => {
            let mut boxes = Vec::new();
            if let Some(J::Object(m)) = a.first() {
                for (k, v) in m {
                    let p = |n: &str| {
                        let g = |i: usize| num(v.get(n).and_then(|x| x.get(i)));
                        [g(0), g(1), g(2)]
                    };
                    boxes.push((k.clone(), p("min"), p("max")));
                }
            }
            let o = a.get(1);
            let dir = o.and_then(|x| x.get("dir")).and_then(J::as_str).unwrap_or("up").to_string();
            let gap = match o.and_then(|x| x.get("gap")) {
                None => 3.0,
                g => num(g),
            };
            let off: Vec<String> = match o.and_then(|x| x.get("off")) {
                Some(J::Array(v)) => v.iter().map(|x| sval(Some(x))).collect(),
                _ => vec![],
            };
            et::offsets_json(&et::trade_offsets(&boxes, &dir, gap, &off))
        }
        "normSpec" => et::norm_spec(a.first()).json(),
        "encodeSpec" => jstr(&et::encode_spec(a.first())),
        "encodeBy" => jstr(&et::encode_by(a.first())),
        "decodeSpec" => et::decode_spec(a.first()).map_or(J::Null, |x| x.json()),
        "decodeBy" => et::decode_by(a.first()).unwrap_or(J::Null),
        "storeySteps" => {
            let list: Vec<J> = a.first().and_then(|x| x.as_array()).cloned().unwrap_or_default();
            if !matches!(a.first(), Some(J::Array(_)) | Some(J::Null) | None) {
                return None;
            }
            J::Array(et::storey_steps(&list).into_iter().map(|(k, v)| J::Array(vec![k, jnum(v)])).collect())
        }
        "defaultGap" => jnum(et::default_gap(&a.first().and_then(|x| x.as_array()).cloned().unwrap_or_default())),
        "topContentStep" => {
            let steps: Vec<(J, f64)> = a
                .first()
                .and_then(|x| x.as_array())
                .map(|v| v.iter().map(|p| (p.get(0).cloned().unwrap_or(J::Null), num(p.get(1)))).collect())
                .unwrap_or_default();
            jnum(et::top_content_step(&steps, &a.get(1).and_then(|x| x.as_array()).cloned().unwrap_or_default()))
        }
        "explodeOffset" => {
            let step = match a.first() {
                Some(J::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
                _ => f64::NAN,
            };
            let top = num(a.get(2));
            jarr_f(&et::explode_offset(step, s(a, 1).as_deref(), top, a.get(3)))
        }
        "cleanOverride" => pn::clean_override(a.first()).unwrap_or(J::Null),
        "penFor" => {
            let list: Vec<J> = a.first().and_then(|x| x.as_array()).cloned().unwrap_or_default();
            let it = a.get(1)?;
            let g = |k: &str| it.get(k).and_then(J::as_str).map(str::to_string);
            pn::pen_for(&list, &pn::Item { kind: g("kind"), cls: g("cls"), type_key: g("typeKey"), guid: g("guid") }).unwrap_or(J::Null)
        }
        "penColors" => J::Array(
            pn::pen_colors(a.first(), a.get(1), &|k: &J| k.clone()).into_iter().map(|(k, c)| J::Array(vec![k, jstr(&c)])).collect(),
        ),
        "isPenViewKey" => J::Bool(pn::is_pen_view_key(a.first())),
        "effectiveHand" => {
            let ctx = a.get(1)?;
            let hands: Map<String, J> = ctx.get("hands").and_then(|x| x.as_object()).cloned().unwrap_or_default();
            let callouts: Vec<J> = ctx.get("callouts").and_then(|x| x.as_array()).cloned().unwrap_or_default();
            let templates: Vec<J> = ctx.get("templates").and_then(|x| x.as_array()).cloned().unwrap_or_default();
            let tmap = ctx.get("templateOf").and_then(|x| x.as_object()).cloned();
            let amap = ctx.get("alias").and_then(|x| x.as_object()).cloned();
            let tof = |k: &str| tmap.as_ref().and_then(|m| m.get(k)).and_then(J::as_str).unwrap_or("").to_string();
            let alias = |k: &str| amap.as_ref().and_then(|m| m.get(k)).and_then(J::as_str).unwrap_or(k).to_string();
            let c = pn::HandCtx {
                hands: &hands,
                callouts: &callouts,
                templates: &templates,
                template_of: if tmap.is_some() { Some(&tof) } else { None },
                alias: if amap.is_some() { Some(&alias) } else { None },
            };
            match a.first() {
                Some(J::String(k)) => pn::effective_hand(k, &c, 0).unwrap_or(J::Null),
                _ => J::Null,
            }
        }
        _ => return None,
    })
}

#[test]
fn matches_the_javascript() {
    let _ = jobj(vec![]);
    let bad = fp19f_common::check(include_str!("data/fp19f_c_oracle.json"), &run);
    assert!(bad.is_empty(), "{} failures, first 15:\n{}", bad.len(), bad.iter().take(15).cloned().collect::<Vec<_>>().join("\n"));
}
