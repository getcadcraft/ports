//! site3d.js `siteInput(project)` (0.17.0) and the scene it makes on projects that hold what the glue composes: a railway built as a track
//! (the project's own corridors, or the flat stand-in ones when there is no ground), a road, ground PV arrays on the terrain, open pits (one cut
//! into the ground with a haul ramp, one cut without a ramp, one left out of the view); m and ft, with ground and without.
//! Oracle: `APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs sg_oracle.mjs > ../data/site_scene_glue_oracle.json` from
//! `tests/oracle_js_w5_v3` (the file also holds the project's alignments, geo and solar state the JavaScript ran on).
mod oracle_util;
use cc_civil::points::Pt;
use cc_civil::project::Project;
use cc_civil::site3d::{Opts, build_site3d, site_input};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn sum<T>(it: impl IntoIterator<Item = T>, f: impl Fn(T) -> f64) -> f64 {
    it.into_iter().map(f).sum()
}
fn arr(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

fn project(units: &str, with_ground: bool, state: &Value) -> Project {
    let k = if units == "m" { 1.0 } else { 3.28084 };
    let mut p = Project::new();
    p.state["units"] = json!(units);
    for key in ["alignments", "geo", "solar"] {
        p.state[key] = state[key].clone();
    }
    if with_ground {
        let mut pts = Vec::new();
        let mut n = 1;
        let mut x = -50;
        while x <= 900 {
            let mut y = -50;
            while y <= 650 {
                let (xf, yf) = (f64::from(x), f64::from(y));
                pts.push(Pt {
                    n: n.to_string(),
                    x: xf * k,
                    y: yf * k,
                    z: Some((96.0 + 0.015 * xf + 0.01 * yf + 2.0 * (xf / 70.0).sin()) * k),
                    d: "G".into(),
                    blk: None,
                });
                n += 1;
                y += 25;
            }
            x += 25;
        }
        p.set_points(pts, "ground");
    }
    p
}

fn surf(s: Option<&cc_civil::tin::Surface>) -> Value {
    match s {
        Some(z) => json!({ "n": z.x.as_vec().len(), "tris": z.tris.as_vec().len() / 3, "sz": z.z.as_vec().iter().sum::<f64>() }),
        None => Value::Null,
    }
}

#[test]
fn the_input_and_scene_of_pits_arrays_and_tracks_match_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/site_scene_glue_oracle.json")).unwrap_or(Value::Null);
    let cases = o.as_object().map(|m| m.len()).unwrap_or(0);
    assert_eq!(cases, 4);
    for (name, want) in o.as_object().cloned().unwrap_or_default() {
        let units = if name.starts_with("m_") { "m" } else { "ft" };
        let mut p = project(units, name.ends_with("ground"), &want["state"]);
        let ps = cc_civil::pit_view::pit_scene(&mut p);
        assert_same(&want["pitNotes"], &json!(ps.notes), &format!("{name}: pit notes"));
        assert_eq!(want["pitCut"].as_bool(), Some(ps.ground.is_some()), "{name}: pit cut");
        assert_eq!(want["sceneGround"]["n"].as_u64(), ps.ground.as_ref().map(|g| g.x.as_vec().len() as u64), "{name}: cut ground");
        let inp = site_input(&mut p);
        assert_same(&want["eg"], &surf(inp.eg()), &format!("{name}: eg"));
        assert_same(&want["fg"], &surf(inp.fg()), &format!("{name}: fg"));
        assert_eq!(want["contoursEg"].as_u64(), Some(inp.contours_eg.len() as u64), "{name}: contours");
        assert_same(&want["contourPts"], &json!(sum(inp.contours_eg.iter(), |c| c.pts.len() as f64)), &format!("{name}: contour points"));
        assert_same(&want["contourZ"], &json!(sum(inp.contours_eg.iter(), |c| c.z)), &format!("{name}: contour z"));
        let pits: Vec<Value> = inp
            .ext
            .pits
            .iter()
            .map(|q| {
                let road = &q["road"];
                let benches = arr(&q["benches"]);
                json!({ "id": q["id"], "name": q["name"],
                    "road": if road.is_null() { Value::Null } else { json!({ "n": arr(&road["pts"]).len(), "s": sum(arr(&road["pts"]), |t| sum(arr(t), num)), "width": road["width"] }) },
                    "benches": benches.len(), "z": sum(benches, |b| num(&b["z"])), "loops": sum(benches, |b| arr(&b["loops"]).len() as f64),
                    "pts": sum(benches, |b| sum(arr(&b["loops"]), |l| sum(arr(l), |t| num(&t[0]) + num(&t[1])))) })
            })
            .collect();
        assert_same(&want["pits"], &json!(pits), &format!("{name}: pits"));
        let solar: Vec<Value> = inp
            .ext
            .solar
            .iter()
            .map(|q| {
                let tables = arr(&q["plan"]["tables"]);
                json!({ "id": q["id"], "name": q["name"], "count": q["plan"]["count"], "kwp": q["plan"]["kwp"], "tables": tables.len(),
                    "sx": sum(tables, |t| sum(arr(&t["corners"]), |c| sum(arr(c), num))) })
            })
            .collect();
        assert_same(&want["solar"], &json!(solar), &format!("{name}: solar"));
        let tracks: Vec<Value> = inp
            .ext
            .tracks
            .iter()
            .map(|t| {
                json!({ "id": t.id, "name": t.name, "n": t.sections.len(), "units": t.units,
                "tr": sum(&t.sections, |q| num(&q["track"]["z0"]) + num(&q["track"]["E"])) })
            })
            .collect();
        assert_same(&want["tracks"], &json!(tracks), &format!("{name}: tracks"));
        let sc = build_site3d(&inp, &Opts::read(Some(&json!({}))));
        let meshes: Vec<Value> = sc
            .meshes
            .iter()
            .map(|m| json!({ "key": m.key, "tris": m.indices.len() / 3, "pos": m.positions.iter().map(|v| f64::from(*v)).sum::<f64>() }))
            .collect();
        let want_m = arr(&want["scene"]["meshes"]);
        assert_eq!(want_m.len(), meshes.len(), "{name}: meshes {meshes:?}");
        for (w, h) in want_m.iter().zip(&meshes) {
            assert_eq!(w["key"], h["key"], "{name}");
            assert_eq!(w["tris"], h["tris"], "{name}: {} triangles", w["key"]);
            let (a, b) = (num(&w["pos"]), num(&h["pos"]));
            assert!((a - b).abs() <= 1e-6 * (1.0 + a.abs()), "{name}: {} position sum {a} vs {b}", w["key"]);
        }
        let lines: Vec<Value> = sc.lines.iter().map(|l| json!({ "key": l.key, "n": l.positions.len() / 6 })).collect();
        assert_same(&want["scene"]["lines"], &json!(lines), &format!("{name}: lines"));
        assert_same(&want["scene"]["notes"], &json!(sc.notes), &format!("{name}: notes"));
        assert_eq!(sc.counts.triangles, num(&want["scene"]["counts"]["triangles"]), "{name}: triangles");
    }
}
