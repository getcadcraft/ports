//! JS-oracle tests for `cc_m3d::acis_tess`, `acis_geom` and `acis_cdt` (acis/tess.js, geom.js and cdt.js at tag
//! modelcraft-v0.16.0, run under Node). Expected values are the Node output (`data/acis_tess_oracle.json`, outputs to
//! 13 significant digits, inputs in full), made with
//!   node oracle_tess.mjs > apps/modelcraft/m3d/tests/data/acis_tess_oracle.json
//! The script builds the ACIS test solids of the 0.16.0 tree (`tests/tools/acis/fixtures.mjs`: box, cylinder, frustum,
//! cone, sphere, hemisphere, torus, box with hole, spline patch, region, warped box; SAT versions 400, 700 and 21500),
//! plus 126 hostile ones (random pointers cut or redirected and numbers scaled, shifted, zeroed or negated in the SAT
//! text), runs `tokenize` and `decode` (not ported: their records are in the file), then `tessellate` and `estimate`
//! with twelve option sets (quality names, sag, sagRel, maxEdge, angle, a low triangle limit, a step), and runs `cdt`
//! on 60 point sets. Large meshes are compared by counts, sums and a hash of their index lists. Floats are compared to
//! 1e-9 (relative to the value, at least 1).

use std::sync::OnceLock;

use cc_m3d::acis_cdt::cdt;
use cc_m3d::acis_geom::{AcisCurve, AcisSurface, Bs3};
use cc_m3d::acis_tess::*;
use serde_json::Value;

const ORACLE: &str = include_str!("data/acis_tess_oracle.json");
const TOL: f64 = 1e-9;

fn oracle() -> &'static Value {
    static PARSED: OnceLock<Value> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(ORACLE).unwrap_or(Value::Null))
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn int(v: &Value) -> i64 {
    v.as_i64().unwrap_or(-1)
}
fn flag(v: &Value) -> bool {
    v.as_bool().unwrap_or(false)
}
fn v3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn opt_v3(v: &Value) -> Option<[f64; 3]> {
    if v.is_null() { None } else { Some(v3(v)) }
}
fn opt_num(v: &Value) -> Option<f64> {
    v.as_f64()
}
fn close(a: f64, b: f64) -> bool {
    if a.is_nan() || b.is_nan() {
        return a.is_nan() && b.is_nan();
    }
    if a.is_infinite() || b.is_infinite() {
        return a == b;
    }
    (a - b).abs() <= TOL * b.abs().max(1.0)
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(num).collect()).unwrap_or_default()
}
fn bs(v: &Value) -> Option<Bs3> {
    if v.is_null() {
        return None;
    }
    let ctrl = v["ctrl"].as_array()?.iter().map(|p| [num(&p[0]), num(&p[1]), num(&p[2]), num(&p[3])]).collect();
    Some(Bs3 {
        rational: flag(&v["rational"]),
        deg_u: usize::try_from(int(&v["degU"])).ok()?,
        deg_v: v["degV"].as_i64().and_then(|d| usize::try_from(d).ok()),
        knots_u: nums(&v["knotsU"]),
        knots_v: nums(&v["knotsV"]),
        ctrl,
        nu: usize::try_from(int(&v["nu"])).ok()?,
        nv: usize::try_from(v["nv"].as_i64().unwrap_or(0)).ok()?,
    })
}
fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn geo(o: &Value) -> Option<Geo> {
    if o.is_null() {
        return None;
    }
    let kind = o["kind"].as_str()?;
    Some(match kind {
        "body" => Geo::Body(body(o)),
        "lump" => Geo::Lump(LumpRec { next: int(&o["next"]), shell: int(&o["shell"]) }),
        "shell" => {
            Geo::Shell(ShellRec { next: int(&o["next"]), subshell: int(&o["subshell"]), face: int(&o["face"]), wire: int(&o["wire"]) })
        }
        "subshell" => Geo::Subshell(SubshellRec {
            parent: int(&o["parent"]),
            sibling: int(&o["sibling"]),
            child: int(&o["child"]),
            face: int(&o["face"]),
        }),
        "face" => Geo::Face(FaceRec {
            next: int(&o["next"]),
            loop_: int(&o["loop"]),
            shell: int(&o["shell"]),
            subshell: int(&o["subshell"]),
            surface: int(&o["surface"]),
            reversed: flag(&o["reversed"]),
            double: flag(&o["double"]),
        }),
        "loop" => Geo::Loop(LoopRec { next: int(&o["next"]), coedge: int(&o["coedge"]), face: int(&o["face"]) }),
        "coedge" => Geo::Coedge(CoedgeRec {
            next: int(&o["next"]),
            prev: int(&o["prev"]),
            partner: int(&o["partner"]),
            edge: int(&o["edge"]),
            reversed: flag(&o["reversed"]),
            owner: int(&o["owner"]),
        }),
        "edge" => Geo::Edge(EdgeRec {
            v0: int(&o["v0"]),
            v1: int(&o["v1"]),
            t0: opt_num(&o["t0"]),
            t1: opt_num(&o["t1"]),
            coedge: int(&o["coedge"]),
            curve: int(&o["curve"]),
            reversed: flag(&o["reversed"]),
        }),
        "vertex" => Geo::Vertex(VertexRec { edge: int(&o["edge"]), point: int(&o["point"]) }),
        "point" => Geo::Point(v3(&o["p"])),
        "transform" => Geo::Transform(TransformRec {
            rows: [v3(&o["rows"][0]), v3(&o["rows"][1]), v3(&o["rows"][2])],
            t: v3(&o["t"]),
            s: num(&o["s"]),
        }),
        "surface" => Geo::Surface(match o["type"].as_str()? {
            "plane" => AcisSurface::Plane {
                root: v3(&o["root"]),
                normal: v3(&o["normal"]),
                udir: opt_v3(&o["udir"]),
                reverse_v: flag(&o["reverseV"]),
            },
            "cone" => AcisSurface::Cone {
                centre: v3(&o["centre"]),
                normal: v3(&o["normal"]),
                major: v3(&o["major"]),
                ratio: num(&o["ratio"]),
                sin: num(&o["sin"]),
                cos: num(&o["cos"]),
                u_scale: opt_num(&o["uScale"]),
                reverse_u: flag(&o["reverseU"]),
            },
            "sphere" => AcisSurface::Sphere {
                centre: v3(&o["centre"]),
                radius: num(&o["radius"]),
                origin: opt_v3(&o["origin"]),
                pole: opt_v3(&o["pole"]),
                reverse_v: flag(&o["reverseV"]),
            },
            "torus" => AcisSurface::Torus {
                centre: v3(&o["centre"]),
                normal: v3(&o["normal"]),
                major: num(&o["major"]),
                minor: num(&o["minor"]),
                origin: opt_v3(&o["origin"]),
                reverse_v: flag(&o["reverseV"]),
            },
            "spline" => AcisSurface::Spline { reversed: flag(&o["reversed"]), bs: bs(&o["bs"]), subtype: text(&o["subtype"]) },
            _ => AcisSurface::Other { name: text(&o["name"]) },
        }),
        "curve" => Geo::Curve(match o["type"].as_str()? {
            "straight" => AcisCurve::Straight { root: v3(&o["root"]), dir: v3(&o["dir"]) },
            "ellipse" => {
                AcisCurve::Ellipse { centre: v3(&o["centre"]), normal: v3(&o["normal"]), major: v3(&o["major"]), ratio: num(&o["ratio"]) }
            }
            "intcurve" => AcisCurve::Intcurve { reversed: flag(&o["reversed"]), bs: bs(&o["bs"]), subtype: text(&o["subtype"]) },
            _ => AcisCurve::Other { name: text(&o["name"]) },
        }),
        k => Geo::Other { kind: k.to_string(), name: text(&o["name"]) },
    })
}
fn body(o: &Value) -> BodyRec {
    BodyRec { i: int(&o["i"]), lump: int(&o["lump"]), wire: int(&o["wire"]), transform: int(&o["transform"]) }
}

fn dec_of(d: &Value) -> Dec {
    Dec {
        records: d["records"].as_array().map(|a| a.iter().map(|r| r.as_str().map(str::to_string)).collect()).unwrap_or_default(),
        objs: d["objs"].as_array().map(|a| a.iter().map(geo).collect()).unwrap_or_default(),
        bodies: d["bodies"].as_array().map(|a| a.iter().map(body).collect()).unwrap_or_default(),
        resabs: opt_num(&d["resabs"]),
    }
}

fn opts_of(o: &Value) -> Opts {
    let quality = match &o["quality"] {
        Value::Null => QualityIn::None,
        Value::String(s) => QualityIn::Name(s.clone()),
        q => QualityIn::Custom {
            angle: q["angle"].as_f64().unwrap_or(0.0),
            sag: q["sag"].as_f64().unwrap_or(0.0),
            sag_rel: q["sagRel"].as_f64().unwrap_or(0.0),
            max_edge: q["maxEdge"].as_f64().unwrap_or(0.0),
        },
    };
    Opts { max_triangles: o["maxTriangles"].as_f64(), step: o["step"].as_f64(), quality }
}

fn hash(a: &[u32]) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for x in a {
        h = (h ^ *x).wrapping_mul(16_777_619);
    }
    h
}

fn r13(x: f64) -> f64 {
    x
}

fn check_info(label: &str, got: &Option<QualityInfo>, want: &Value, bad: &mut Vec<String>) {
    match (got, want.is_null()) {
        (None, true) => {}
        (Some(g), false) => {
            if g.name != text(&want["name"])
                || !close(g.angle, num(&want["angle"]))
                || !close(g.sag, num(&want["sag"]))
                || !close(g.sag_rel, num(&want["sagRel"]))
                || !close(g.max_edge, num(&want["maxEdge"]))
            {
                bad.push(format!("{label}: {g:?} vs {want}"));
            }
        }
        _ => bad.push(format!("{label}: presence {got:?} vs {want}")),
    }
}

fn check_mesh(m: &Mesh, w: &Value, bad: &mut Vec<String>, tag: &str) {
    let nt = w["nt"].as_u64().unwrap_or(0) as usize;
    if m.triangles.len() != nt {
        bad.push(format!("{tag}: triangle indices {} vs {nt}", m.triangles.len()));
        return;
    }
    if w["big"].is_null() {
        if m.triangles
            != w["triangles"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect::<Vec<_>>()).unwrap_or_default()
        {
            bad.push(format!("{tag}: triangles differ"));
        }
        if m.face_of
            != w["faceOf"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect::<Vec<_>>()).unwrap_or_default()
        {
            bad.push(format!("{tag}: faceOf differs"));
        }
        let want = nums(&w["positions"]);
        if want.len() != m.positions.len() || want.iter().zip(&m.positions).any(|(a, b)| !close(*b, *a)) {
            bad.push(format!("{tag}: positions differ"));
        }
    } else {
        let b = &w["big"];
        if m.positions.len() as u64 != b["np"].as_u64().unwrap_or(0) {
            bad.push(format!("{tag}: positions count"));
        }
        let sum: f64 = m.positions.iter().sum();
        if !close(sum, num(&b["sum"])) && (sum - num(&b["sum"])).abs() > 1e-9 * (m.positions.len() as f64) {
            bad.push(format!("{tag}: position sum {sum} vs {}", b["sum"]));
        }
        if u64::from(hash(&m.triangles)) != b["tri"].as_u64().unwrap_or(0) {
            bad.push(format!("{tag}: triangle hash"));
        }
        if u64::from(hash(&m.face_of)) != b["fo"].as_u64().unwrap_or(0) {
            bad.push(format!("{tag}: faceOf hash"));
        }
    }
    if m.closed != flag(&w["closed"]) || m.sheet != flag(&w["sheet"]) {
        bad.push(format!("{tag}: closed/sheet {} {} vs {} {}", m.closed, m.sheet, w["closed"], w["sheet"]));
    }
    match (m.volume, w["volume"].as_f64()) {
        (None, None) => {}
        (Some(a), Some(b)) if close(a, b) => {}
        (a, b) => bad.push(format!("{tag}: volume {a:?} vs {b:?}")),
    }
    if !close(r13(m.area), num(&w["area"])) {
        bad.push(format!("{tag}: area {} vs {}", m.area, w["area"]));
    }
    let bx = nums(&w["box"]);
    if bx.len() != 6 || bx.iter().zip(m.box_.iter()).any(|(a, b)| !close(*b, *a)) {
        bad.push(format!("{tag}: box {:?} vs {:?}", m.box_, bx));
    }
    let fw = w["faces"].as_array().cloned().unwrap_or_default();
    if fw.len() != m.faces.len() {
        bad.push(format!("{tag}: face count"));
        return;
    }
    for (i, (f, g)) in m.faces.iter().zip(&fw).enumerate() {
        if f.surface != text(&g["surface"]) || f.planar != flag(&g["planar"]) || f.loops.is_some() != flag(&g["hasLoops"]) {
            bad.push(format!("{tag}: face {i} {} {} vs {g}", f.surface, f.planar));
        }
        if let (Some(l), Some(wl)) = (&f.loops, g["loops"].as_array()) {
            let flat: Vec<f64> = l.iter().flatten().flatten().flat_map(|p| p.iter().copied()).collect();
            let wflat: Vec<f64> = wl
                .iter()
                .flat_map(|a| a.as_array().cloned().unwrap_or_default())
                .flat_map(|a| a.as_array().cloned().unwrap_or_default())
                .flat_map(|p| nums(&p))
                .collect();
            if flat.len() != wflat.len() || flat.iter().zip(&wflat).any(|(a, b)| !close(*a, *b)) {
                bad.push(format!("{tag}: face {i} loops differ"));
            }
        }
    }
}

#[test]
fn tessellate_matches_the_javascript() {
    let o = oracle();
    let decs: Vec<Dec> = o["decs"].as_array().map(|a| a.iter().map(dec_of).collect()).unwrap_or_default();
    let labels: Vec<String> = o["decs"].as_array().map(|a| a.iter().map(|d| text(&d["label"])).collect()).unwrap_or_default();
    let cases = o["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() > 200);
    let mut bad: Vec<String> = Vec::new();
    for (ci, c) in cases.iter().enumerate() {
        let di = c["dec"].as_u64().unwrap_or(0) as usize;
        let tag = format!("case {ci} {} {}", labels[di], c["opts"]);
        let opts = opts_of(&c["opts"]);
        let want = &c["out"];
        let got = tessellate(&decs[di], &opts);
        if want["error"].is_string() {
            if got.is_ok() {
                bad.push(format!("{tag}: JS threw, port did not"));
            }
            continue;
        }
        let Ok(t) = got else {
            bad.push(format!("{tag}: port failed, JS did not"));
            continue;
        };
        let wb = want["bodies"].as_array().cloned().unwrap_or_default();
        if t.bodies.len() != wb.len() {
            bad.push(format!("{tag}: bodies {} vs {}", t.bodies.len(), wb.len()));
        } else {
            for (i, (m, w)) in t.bodies.iter().zip(&wb).enumerate() {
                check_mesh(m, w, &mut bad, &format!("{tag} body {i}"));
            }
        }
        let nd: Vec<(String, usize)> = want["notDrawn"]
            .as_array()
            .map(|a| a.iter().map(|e| (text(&e[0]), e[1].as_u64().unwrap_or(0) as usize)).collect())
            .unwrap_or_default();
        if t.not_drawn != nd {
            bad.push(format!("{tag}: notDrawn {:?} vs {:?}", t.not_drawn, nd));
        }
        if t.faces as u64 != want["faces"].as_u64().unwrap_or(0)
            || t.drawn as u64 != want["drawn"].as_u64().unwrap_or(0)
            || t.triangles != want["triangles"].as_i64().unwrap_or(-1)
        {
            bad.push(format!(
                "{tag}: counts {} {} {} vs {} {} {}",
                t.faces, t.drawn, t.triangles, want["faces"], want["drawn"], want["triangles"]
            ));
        }
        if t.limited != want["limited"].as_bool() {
            bad.push(format!("{tag}: limited {:?} vs {}", t.limited, want["limited"]));
        }
        check_info(&format!("{tag} used"), &t.used, &want["used"], &mut bad);
        check_info(&format!("{tag} asked"), &t.asked, &want["asked"], &mut bad);
        match (estimate_in(&decs[di], &opts.quality), c["est"].as_i64()) {
            (Ok(a), Some(b)) if a == b => {}
            (Err(_), None) => {}
            (a, b) => bad.push(format!("{tag}: estimate {a:?} vs {b:?}")),
        }
    }
    assert!(bad.is_empty(), "{} mismatches, first: {:#?}", bad.len(), &bad[..bad.len().min(25)]);
}

#[test]
fn cdt_matches_the_javascript() {
    let o = oracle();
    let list = o["cdts"].as_array().cloned().unwrap_or_default();
    assert!(list.len() >= 60);
    let mut bad = Vec::new();
    for (i, c) in list.iter().enumerate() {
        let xy = nums(&c["xy"]);
        let rings: Vec<[usize; 2]> = c["rings"]
            .as_array()
            .map(|a| a.iter().map(|r| [r[0].as_u64().unwrap_or(0) as usize, r[1].as_u64().unwrap_or(0) as usize]).collect())
            .unwrap_or_default();
        let got = cdt(&xy, &rings);
        let want: Vec<usize> =
            c["tri"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as usize).collect()).unwrap_or_default();
        if got != want {
            bad.push(format!("cdt {i}: {} vs {} indices", got.len(), want.len()));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
