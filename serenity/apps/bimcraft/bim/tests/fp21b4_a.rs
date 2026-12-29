// Oracle test for family_thin, family_points, family_loft and family_tables. The expected values come from the JavaScript
// (BimCraft 0.17.0), recorded in data/fp21b4_a_oracle.json by:
//   node tests/fp21b4_a_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use cc_bim::family_loft as lf;
use cc_bim::family_points as fp;
use cc_bim::family_tables as ft;
use cc_bim::family_thin as th;
use cc_bim::jsv::{jnum, num, sval, truthy};
use serde_json::{Map, Value as J, json};

const DOC: &str = include_str!("data/fp21b4_a_oracle.json");

fn v3(v: &J) -> [f64; 3] {
    [num(v.get(0)), num(v.get(1)), num(v.get(2))]
}
fn v3s(v: &J) -> Vec<[f64; 3]> {
    v.as_array().map(|a| a.iter().map(v3).collect()).unwrap_or_default()
}
fn v2s(v: &J) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(|p| [num(p.get(0)), num(p.get(1))]).collect()).unwrap_or_default()
}
fn pj(p: [f64; 3]) -> J {
    json!([jnum(p[0]), jnum(p[1]), jnum(p[2])])
}
fn pjs(p: &[[f64; 3]]) -> J {
    J::Array(p.iter().map(|x| pj(*x)).collect())
}
fn mesh_of(v: &J) -> fp::Mesh {
    fp::Mesh {
        points: v3s(&v["points"]),
        faces: v["faces"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|f| f.as_array().map(|x| x.iter().map(|i| i.as_u64().unwrap_or(0) as usize).collect()).unwrap_or_default())
                    .collect()
            })
            .unwrap_or_default(),
        tris: v["tris"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|t| {
                        [t[0].as_u64().unwrap_or(0) as usize, t[1].as_u64().unwrap_or(0) as usize, t[2].as_u64().unwrap_or(0) as usize]
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}
fn err_json(e: &cc_bim::family_model::FamErr) -> J {
    json!({ "ok": false, "error": e.to_json() })
}
fn profile_spec(s: &J) -> fp::ProfileSpec {
    fp::ProfileSpec {
        shape: sval(s.get("shape")),
        width: num(s.get("width")),
        height: num(s.get("height")),
        radius: num(s.get("radius")),
        profile: v2s(&s["profile"]),
    }
}
fn sum_mesh(m: &fp::Mesh) -> J {
    let n = m.points.len();
    json!({
        "points": n, "faces": m.faces.len(), "tris": m.tris.len(), "vol": jnum(fp::mesh_volume(m)),
        "p0": pj(m.points[0]), "pl": pj(m.points[n - 1]), "p7": pj(m.points[n / 2]),
        "faceLens": m.faces.iter().take(12).map(Vec::len).collect::<Vec<_>>(),
        "t0": m.tris[0], "tl": m.tris[m.tris.len() - 1],
        "triSum": m.tris.iter().fold(0usize, |s, t| s + t[0] * 3 + t[1] * 5 + t[2] * 7),
        "faceSum": m.faces.iter().fold(0usize, |s, f| s + f.iter().enumerate().fold(0, |a, (i, b)| a + b * (i + 1))),
    })
}
fn table_of(v: &J) -> Option<ft::Table> {
    if v.is_null() { None } else { ft::clean_tables(&json!([v])).into_iter().next() }
}
fn lookups_of(fam: &J) -> Vec<ft::LookupSpec> {
    fam["params"]
        .as_array()
        .map(|ps| {
            ps.iter()
                .filter(|p| p.get("lookup").is_some())
                .map(|p| ft::LookupSpec {
                    table: sval(p["lookup"].get("table")),
                    keys: p["lookup"]["keys"]
                        .as_array()
                        .map(|ks| ks.iter().map(|k| (sval(k.get("col")), sval(k.get("param")))).collect())
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}
fn size_params(v: &J) -> Vec<ft::SizeParam> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|p| ft::SizeParam {
                    key: sval(p.get("key")),
                    label: p.get("label").and_then(J::as_str).map(str::to_string),
                    kind: sval(p.get("kind")),
                })
                .collect()
        })
        .unwrap_or_default()
}
fn node_of(v: &J) -> ft::LookupNode {
    let k = |x: &J| match x["k"].as_str() {
        Some("str") => ft::KeyNode::Str(sval(x.get("v"))),
        Some("var") => ft::KeyNode::Var(sval(x.get("name"))),
        _ => ft::KeyNode::Other,
    };
    ft::LookupNode {
        table: sval(v["table"].get("v")),
        column: sval(v["column"].get("v")),
        keys: v["keys"].as_array().map(|a| a.iter().map(k).collect()).unwrap_or_default(),
    }
}
fn expand(v: &J) -> String {
    match v {
        J::Object(_) => sval(v.get("prefix")) + &sval(v.get("unit")).repeat(v["times"].as_u64().unwrap_or(0) as usize),
        J::Null => String::new(),
        other => sval(Some(other)),
    }
}
fn err_pair(e: &(String, J)) -> J {
    json!({ "ok": false, "error": { "key": e.0, "fill": e.1 } })
}

fn run(f: &str, a: &[J]) -> Option<J> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(J::Null);
    Some(match f {
        "thinRing" => {
            let o = arg(1);
            let side = o.get("side").and_then(J::as_str).unwrap_or("left").to_string();
            let ends = o.get("ends").and_then(J::as_str).unwrap_or("square").to_string();
            json!(th::thin_ring_json(&arg(0), num(o.get("t")), &side, &ends))
        }
        "pointNames" => json!(fp::point_names(num(a.first()) as usize)),
        "pointEnv" => J::Object(fp::point_env(&v3s(&arg(0))).into_iter().map(|(k, v)| (k, jnum(v))).collect::<Map<_, _>>()),
        "samePoints" => fp::same_points(&v3s(&arg(0))).map_or(J::Null, |(i, j)| json!([i, j])),
        "cleanPoints" => fp::clean_points(&arg(0), num(a.get(1)) as usize).map_or(J::Null, |p| pjs(&p)),
        "relative" => pjs(&fp::relative(&v3s(&arg(0)))),
        "defaultPoints" => pjs(&fp::default_points(
            &arg(0)["points"].as_array().map(|ps| ps.iter().map(|p| v3(&p["at"])).collect::<Vec<_>>()).unwrap_or_default(),
        )),
        "isPointFamily" => json!(fp::is_point_family(&arg(0))),
        "toLevel" => pjs(&fp::to_level(v3(&arg(0)), num(a.get(1)), &v3s(&arg(2)))),
        "toLocal" => pjs(&fp::to_local(num(a.first()), &v3s(&arg(1)))),
        "earClip" => json!(fp::ear_clip(&v2s(&arg(0)))),
        "barFrame" => {
            let b = fp::bar_frame(v3(&arg(0)), v3(&arg(1)), num(a.get(2)), &sval(a.get(3)));
            json!({ "u": pj(b.u), "right": pj(b.right), "up": pj(b.up) })
        }
        "spanMesh" => {
            let s = arg(2);
            let spec = fp::SpanSpec {
                profile: profile_spec(&s),
                start: num(s.get("start")),
                end: num(s.get("end")),
                roll: num(s.get("roll")),
                toward: sval(s.get("toward")),
                name: sval(s.get("name")),
            };
            match fp::span_mesh(v3(&arg(0)), v3(&arg(1)), &spec) {
                Ok((m, l)) => json!({ "ok": true, "mesh": m.to_json(), "length": jnum(l) }),
                Err(e) => err_json(&e),
            }
        }
        "meshVolume" => jnum(fp::mesh_volume(&mesh_of(&arg(0)))),
        "panelMesh" => {
            let s = arg(1);
            let spec = fp::PanelSpec { thickness: num(s.get("thickness")), side: sval(s.get("side")), name: sval(s.get("name")) };
            match fp::panel_mesh(&v3s(&arg(0)), &spec) {
                Ok(p) => json!({ "ok": true, "mesh": p.mesh.to_json(), "area": jnum(p.area), "split": p.split }),
                Err(e) => err_json(&e),
            }
        }
        "hull2" => json!(fp::hull2(&v3s(&arg(0))).iter().map(|p| json!([jnum(p[0]), jnum(p[1])])).collect::<Vec<_>>()),
        "loftMesh" => {
            let r = lf::loft_mesh_json(&arg(0));
            if r["ok"] == json!(true) {
                let m = mesh_of(&r["mesh"]);
                let mut o = sum_mesh(&m);
                if let Some(x) = o.as_object_mut() {
                    x.insert("ok".into(), json!(true));
                    x.insert("ends".into(), r["ends"].clone());
                }
                o
            } else {
                r
            }
        }
        "cleanTables" => {
            let t = ft::clean_tables(&arg(0));
            if a.first().is_some_and(|x| x.as_array().is_some_and(|l| l.len() == 30)) {
                json!(t.len())
            } else {
                J::Array(t.iter().map(ft::Table::to_json).collect())
            }
        }
        "lookup" => {
            let o = arg(1);
            let keys: Vec<(String, J)> = o["keys"]
                .as_array()
                .map(|ks| ks.iter().map(|k| (sval(k.get("col")), k.get("value").cloned().unwrap_or(J::Null))).collect())
                .unwrap_or_default();
            let m = o.get("match").and_then(J::as_str).unwrap_or("exact");
            match ft::lookup(table_of(&arg(0)).as_ref(), &sval(o.get("read")), &keys, m) {
                Ok(h) => json!({ "ok": true, "value": h.value.to_json(), "row": h.row }),
                Err(e) => json!({ "ok": false, "why": e.why, "vars": e.vars }),
            }
        }
        "tableKeys" => match table_of(&arg(1)).map(|mut t| {
            // the keys as given (a hand-made table may remember a column that is not there)
            if let Some(k) = arg(1).get("keys").and_then(J::as_array) {
                t.keys = Some(k.iter().map(|x| sval(Some(x))).collect());
            }
            t
        }) {
            Some(t) => ft::table_keys(&lookups_of(&arg(0)), &t).map_or(J::Null, |k| json!(k)),
            None => J::Null,
        },
        "formulaLookup" => {
            let fam = arg(0);
            let node = arg(1);
            let tables: Vec<ft::Table> = ft::clean_tables(&fam["tables"]);
            let is_word = |n: &str| n == "cls";
            match ft::formula_lookup(&tables, &lookups_of(&fam), &node_of(&node), &is_word) {
                Ok(r) => {
                    let t = ft::find_table(&tables, &r.table);
                    json!({
                        "ok": true, "table": t.map(ft::Table::to_json), "read": r.read,
                        "cols": r.cols.iter().map(|c| t.map(|t| json!({ "key": t.columns[*c].key, "kind": t.columns[*c].kind }))).collect::<Vec<_>>(),
                        "keys": node["keys"].as_array().map(|k| k.iter().take(r.keys.len()).cloned().collect::<Vec<_>>()), "match": r.matching,
                    })
                }
                Err(e) => err_pair(&e),
            }
        }
        "tableFromText" => {
            let o = arg(1);
            let units = o.get("units").and_then(J::as_str).unwrap_or("mm").to_string();
            match ft::table_from_text(&expand(&arg(0)), &units, &size_params(&o["params"]), &sval(o.get("name"))) {
                Ok(t) => json!({ "ok": true, "table": t.to_json() }),
                Err(e) => json!({ "ok": false, "errors": e }),
            }
        }
        "convertColumn" => match table_of(&arg(0)) {
            Some(t) => match ft::convert_column(&t, &sval(a.get(1)), &sval(a.get(2)), &sval(a.get(3))) {
                Ok(t) => json!({ "ok": true, "table": t.to_json() }),
                Err(e) => err_pair(&e),
            },
            None => J::Null,
        },
        "tableToCsv" => match table_of(&arg(0)) {
            Some(t) => J::String(ft::table_to_csv(&t, arg(1).get("delimiter").and_then(J::as_str).unwrap_or(","))),
            None => J::Null,
        },
        "typesFromTable" => match table_of(&arg(1)) {
            Some(t) => J::Array(
                ft::types_from_table(&lookups_of(&arg(0)), &t, &size_params(&arg(2)))
                    .into_iter()
                    .map(|m| json!({ "name": m.name, "values": m.values }))
                    .collect(),
            ),
            None => J::Null,
        },
        "mergeTypes" => {
            let sizes: Vec<ft::SizeRow> =
                arg(0).as_array().map(|l| l.iter().filter_map(|x| x.as_object().cloned()).collect()).unwrap_or_default();
            let made: Vec<ft::MadeType> = arg(1)
                .as_array()
                .map(|l| {
                    l.iter()
                        .map(|m| ft::MadeType { name: sval(m.get("name")), values: m["values"].as_object().cloned().unwrap_or_default() })
                        .collect()
                })
                .unwrap_or_default();
            let blank = arg(2).as_object().cloned().unwrap_or_default();
            let key = |v: &Map<String, J>| {
                let mut ks: Vec<&String> = v.keys().collect();
                ks.sort();
                serde_json::to_string(&ks.iter().map(|k| json!([k, v[*k]])).collect::<Vec<_>>()).unwrap_or_default()
            };
            let auto = |z: &ft::SizeRow| sval(z.get("name")).starts_with("Auto");
            let has_opt = truthy(a.get(3));
            let r = ft::merge_types(&sizes, &made, &blank, if has_opt { Some(&key) } else { None }, &auto);
            json!({ "sizes": r.sizes, "added": r.added, "updated": r.updated, "twice": r.twice })
        }
        _ => return None,
    })
}

#[test]
fn matches_the_javascript() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} of the cases differ:\n{}", bad.len(), bad.iter().take(15).cloned().collect::<Vec<_>>().join("\n"));
}
