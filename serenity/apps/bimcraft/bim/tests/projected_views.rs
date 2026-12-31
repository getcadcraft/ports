//! projected-views.js and the section-line half of res-sheets.js (0.17.0) against the JavaScript: readSectionLines (kind, jog points, hidden),
//! sectionDir, the section placed as an elevation marker / a jogged line / a hidden line, readOwnProjectedView, readProjectedView (with the
//! template a view follows), setProjectedIn and projectedBox. Each scenario runs its steps in ONE change on a copy of a base model.
//! Expected values come from the JavaScript, in data/projected_views_oracle.json:
//!   node tests/projected_views_oracle.mjs tests/data <scratch dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::projected_views as pv;
use cc_bim::draw::resops::{ResOp, read_sections, section_dir};
use cc_bim::draw::writer::{W, row};
use cc_bim::wapi::P;
use common_e::{close, load, run_op};
use serde_json::{Value as J, json};

fn step(w: &mut W<'_>, s: &J, level: &str, project: f64) -> Result<J, JsErr> {
    let key = s["key"].as_str().unwrap_or("").to_string();
    Ok(match s["fn"].as_str().unwrap_or("") {
        "place" => {
            let mut spec = s["spec"].clone();
            spec["level"] = json!(level);
            let (_, _, made) = ResOp::new("placeSectionLine", vec![spec]).body(w)?;
            json!({ "guid": made.first().map(|m| m.0.clone()) })
        }
        "pset" => {
            let rows: Vec<_> = s["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| row(r[0].as_str().unwrap(), r[1].as_str().unwrap(), P::s(r[2].as_str().unwrap())))
                .collect();
            w.upsert_pset(project, s["name"].as_str().unwrap(), &rows)?;
            json!(true)
        }
        "sections" => J::Array(
            read_sections(w)?
                .iter()
                .map(|x| {
                    json!({ "guid": x.guid, "name": x.name, "kind": x.kind, "level": x.level, "a": x.a, "b": x.b, "look": x.look, "depth": x.depth,
                    "points": x.points, "hidden": x.hidden })
                })
                .collect(),
        ),
        "dir" => J::Array(
            read_sections(w)?
                .iter()
                .map(|x| {
                    let (o, dir, u) = section_dir(x);
                    json!({ "o": o, "dir": dir, "u": u })
                })
                .collect(),
        ),
        "own" => pv::read_own_projected_view(w, &key),
        "read" => pv::read_projected_view(w, &key)?,
        "set" => pv::set_projected_in(w, &key, &s["changes"])?,
        "box" => pv::projected_box(&s["view"]).map_or(J::Null, |b| json!({ "x0": b[0], "y0": b[1], "x1": b[2], "y1": b[3] })),
        "only" => J::Object(pv::clean_only(s.get("only"), s.get("overall"))),
        other => panic!("unknown step {other}"),
    })
}

#[test]
fn projected_views_and_section_lines_match_the_javascript() {
    let d = load("projected_views_oracle.json");
    let bases = load("wall_write_bases_oracle.json");
    let mut n = 0;
    for sc in d["scenarios"].as_array().unwrap() {
        let name = sc["name"].as_str().unwrap().to_string();
        let text = bases["info"][sc["base"].as_str().unwrap()]["text"].as_str().unwrap().to_string();
        let steps = sc["steps"].as_array().unwrap().clone();
        let want = sc["op"]["result"]["results"].clone();
        run_op(text, &sc["op"], move |w| {
            let st = w.ids("IFCBUILDINGSTOREY")[0];
            let level = w.must(st)?.a("GlobalId").val_str().unwrap_or_default();
            let project = w.ids("IFCPROJECT")[0];
            let mut results: Vec<J> = Vec::new();
            for (i, s) in steps.iter().enumerate() {
                let r = match step(w, s, &level, project) {
                    Ok(v) => json!({ "ok": v }),
                    Err(e) => json!({ "threw": e.0 }),
                };
                close(&r, &want[i], &format!("{name}: step {i} ({} {})", s["fn"], s["key"]));
                results.push(r);
            }
            Ok(json!({ "results": results }))
        });
        n += 1;
    }
    assert_eq!(n, 3);
}
