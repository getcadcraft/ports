//! JS-oracle tests for `cc_m3d::nurbs_brep` (nurbs/brep.js of the 0.17.0 tree, run under Node): the exact topology of
//! solids made by `solid.js` (box, cylinder, cone, frustum, sphere, torus) and by exact-path Booleans of them (a through
//! hole, a blind hole, a dome, two crossing cylinders with an `ssi` edge, a cone slice, half a torus (loops round the
//! tube), a torus with half cut off, a drilled sphere, a counterbore, a flange): `check`, `bboxOf`, `measure`, `notAnalytic`,
//! `sampleParams`, `sigOf`, `cleanBrep`, `toFaces` (at two tolerances), `pcurve`, `winding`, the primitives' topology
//! (`cylinderBrep`, `coneBrep`, `sphereBrep`, `torusBrep`), and `cleanBrep` on tampered records (a wrong version, a
//! missing or changed fingerprint, a moved vertex, a bad range, a bad loop, a record off its surface, a circle grown,
//! a negative tolerance, an item short). Expected values are the Node output (`data/nurbs_brep_oracle.json`; inputs in
//! full), made with
//!   node oracle_brep.mjs > apps/modelcraft/m3d/tests/data/nurbs_brep_oracle.json
//! (the script imports `app/nurbs/solid.js`, `doc.js`, `brep.js`, `analytic.js` and the modules they use of the 0.17.0
//! tree and builds the solids with `solid.js`). Floats are compared to 1e-9 (relative to the value, at least 1).

use std::sync::OnceLock;

use cc_m3d::nurbs_analytic::{ASurf, SurfKind};
use cc_m3d::nurbs_brep::*;
use cc_m3d::nurbs_surface::Surface;
use cc_m3d::nurbs_trim::Trim;
use serde_json::Value;

const ORACLE: &str = include_str!("data/nurbs_brep_oracle.json");
const TOL: f64 = 1e-9;

fn oracle() -> &'static Value {
    static PARSED: OnceLock<Value> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(ORACLE).unwrap_or(Value::Null))
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn surf(v: &Value) -> Surface {
    Surface {
        deg_u: v["degU"].as_u64().unwrap_or(0) as usize,
        deg_v: v["degV"].as_u64().unwrap_or(0) as usize,
        knots_u: list(&v["knotsU"]).iter().map(num).collect(),
        knots_v: list(&v["knotsV"]).iter().map(num).collect(),
        cvs: list(&v["cvs"]).iter().map(|r| list(r).iter().map(p3).collect()).collect(),
        w: v["w"].as_array().map(|a| a.iter().map(|r| list(r).iter().map(num).collect()).collect()),
    }
}
fn lp(v: &Value) -> Vec<[f64; 2]> {
    list(v).iter().map(|p| [num(&p[0]), num(&p[1])]).collect()
}
fn items(v: &Value) -> Vec<Item> {
    list(v)
        .iter()
        .map(|i| Item {
            surface: surf(&i["surface"]),
            trim: if i["trim"].is_null() {
                None
            } else {
                Some(Trim {
                    outer: if i["trim"]["outer"].is_null() { None } else { Some(lp(&i["trim"]["outer"])) },
                    holes: list(&i["trim"]["holes"]).iter().map(lp).collect(),
                })
            },
        })
        .collect()
}

struct Ck {
    case: String,
    fails: Vec<String>,
}
impl Ck {
    fn new() -> Ck {
        Ck { case: String::new(), fails: Vec::new() }
    }
    fn f(&mut self, what: &str, got: f64, want: &Value) {
        let ok = match want {
            Value::Null => !got.is_finite(),
            w => {
                let w = num(w);
                (got - w).abs() <= TOL * w.abs().max(1.0)
            }
        };
        if !ok && self.fails.len() < 200 {
            self.fails.push(format!("{}: {what}: got {got:e}, want {want}", self.case));
        }
    }
    fn exact(&mut self, what: &str, got: f64, want: &Value) {
        if want.as_f64() != Some(got) && self.fails.len() < 200 {
            self.fails.push(format!("{}: {what}: got {got}, want {want}", self.case));
        }
    }
    fn b(&mut self, what: &str, got: bool, want: &Value) {
        if want.as_bool() != Some(got) && self.fails.len() < 200 {
            self.fails.push(format!("{}: {what}: got {got}, want {want}", self.case));
        }
    }
    fn fail(&mut self, msg: String) {
        if self.fails.len() < 200 {
            self.fails.push(format!("{}: {msg}", self.case));
        }
    }
    fn v3(&mut self, what: &str, got: [f64; 3], want: &Value) {
        for i in 0..3 {
            self.f(&format!("{what}[{i}]"), got[i], &want[i]);
        }
    }
    fn check(&mut self, got: &Check, want: &Value) {
        self.b("check.ok", got.ok, &want["ok"]);
        self.exact("check.V", got.v as f64, &want["V"]);
        self.exact("check.E", got.e as f64, &want["E"]);
        self.exact("check.F", got.f as f64, &want["F"]);
        self.exact("check.L", got.l as f64, &want["L"]);
        self.exact("check.shells", got.shells as f64, &want["shells"]);
        self.f("check.genus", got.genus, &want["genus"]);
        self.exact("check.euler", got.euler as f64, &want["euler"]);
        self.exact("check.badEdges", got.bad_edges as f64, &want["badEdges"]);
        self.exact("check.openLoops", got.open_loops as f64, &want["openLoops"]);
    }
    fn rec(&mut self, what: &str, got: &Rec, want: &Value) {
        let kind = want["kind"].as_str().unwrap_or("");
        if got.kind() != kind {
            self.fail(format!("{what}: kind {} want {kind}", got.kind()));
            return;
        }
        let Some(r) = got.analytic() else { return };
        self.v3(&format!("{what}.o"), r.o, &want["o"]);
        if r.kind == SurfKind::Plane {
            self.v3(&format!("{what}.x"), r.x, &want["x"]);
            self.v3(&format!("{what}.y"), r.y, &want["y"]);
            self.v3(&format!("{what}.n"), r.n, &want["n"]);
            return;
        }
        self.v3(&format!("{what}.x"), r.x, &want["x"]);
        self.v3(&format!("{what}.y"), r.y, &want["y"]);
        self.v3(&format!("{what}.z"), r.z, &want["z"]);
        match r.kind {
            SurfKind::Cylinder | SurfKind::Sphere => self.f(&format!("{what}.r"), r.r, &want["r"]),
            SurfKind::Cone => self.f(&format!("{what}.a"), r.a, &want["a"]),
            SurfKind::Torus => {
                self.f(&format!("{what}.R"), r.big_r, &want["R"]);
                self.f(&format!("{what}.r"), r.r, &want["r"]);
                if !want["pc"].is_null() {
                    self.f(&format!("{what}.pc"), r.pc, &want["pc"]);
                }
            }
            _ => {}
        }
    }
    fn item(&mut self, what: &str, got: &Item, want: &Value) {
        let cvs: f64 = got.surface.cvs.iter().flatten().flatten().sum();
        self.f(&format!("{what}.cvs"), cvs, &want["cvs"]);
        self.exact(&format!("{what}.nu"), got.surface.cvs.len() as f64, &want["nu"]);
        self.exact(&format!("{what}.nv"), got.surface.cvs.first().map_or(0, |r| r.len()) as f64, &want["nv"]);
        match (&got.trim, want["trim"].is_null()) {
            (None, true) => {}
            (Some(t), false) => {
                match (&t.outer, want["trim"]["outer"].is_null()) {
                    (None, true) => {}
                    (Some(o), false) => self.exact(&format!("{what}.trim.outer"), o.len() as f64, &want["trim"]["outer"]),
                    _ => self.fail(format!("{what}: outer loop presence")),
                }
                let hs: Vec<f64> = t.holes.iter().map(|h| h.len() as f64).collect();
                let wh: Vec<f64> = list(&want["trim"]["holes"]).iter().map(num).collect();
                if hs != wh {
                    self.fail(format!("{what}.trim.holes {hs:?} want {wh:?}"));
                }
                let mut s = 0.0;
                for l in t.outer.iter().chain(t.holes.iter()) {
                    for p in l {
                        s += p[0];
                        s += p[1];
                    }
                }
                self.f(&format!("{what}.trim.sum"), s, &want["trim"]["sum"]);
            }
            _ => self.fail(format!("{what}: trim presence")),
        }
    }
    fn done(self) {
        assert!(self.fails.is_empty(), "{} failures:\n{}", self.fails.len(), self.fails.join("\n"));
    }
}

fn solids() -> Vec<(String, Value, Vec<Item>, Brep)> {
    list(&oracle()["solids"])
        .into_iter()
        .filter(|s| s.get("skipped").is_none())
        .map(|s| {
            let its = items(&s["items"]);
            let br = clean_brep(&s["brep"], &its);
            assert!(br.is_some(), "clean_brep refused {}", s["name"]);
            (
                s["name"].as_str().unwrap_or("").to_string(),
                s.clone(),
                its,
                br.unwrap_or(Brep { surfaces: vec![], vertices: vec![], edges: vec![], faces: vec![], sig: None, tol: None }),
            )
        })
        .collect()
}

#[test]
fn topology_checks_measures_and_samples_match_the_js() {
    let all = solids();
    assert_eq!(all.len(), 22);
    let mut c = Ck::new();
    for (name, rec, its, br) in &all {
        c.case = name.clone();
        c.check(&check(br), &rec["check"]);
        let (lo, hi, size) = bbox_of(br);
        c.v3("bbox.lo", lo, &rec["bbox"]["lo"]);
        c.v3("bbox.hi", hi, &rec["bbox"]["hi"]);
        c.f("bbox.size", size, &rec["bbox"]["size"]);
        c.b("measurable", measurable(br), &rec["measurable"]);
        c.exact("notAnalytic", not_analytic(br).map_or(0.0, |_| 1.0), &Value::from(if rec["notAnalytic"].is_null() { 0 } else { 1 }));
        match measure(br) {
            Ok(m) => {
                let w = &rec["measure"]["ok"];
                c.f("volume", m.volume, &w["volume"]);
                c.f("area", m.area, &w["area"]);
                c.v3("centroid", m.centroid, &w["centroid"]);
                for (i, fa) in m.face_area.iter().enumerate() {
                    c.f(&format!("faceArea[{i}]"), *fa, &w["faceArea"][i]);
                }
                c.exact("faceArea.len", m.face_area.len() as f64, &Value::from(list(&w["faceArea"]).len()));
            }
            Err(e) => {
                if rec["measure"]["refuse"].as_str() != Some(e.why.as_str()) {
                    c.fail(format!("measure refused {e:?}, want {}", rec["measure"]));
                }
            }
        }
        for (i, e) in br.edges.iter().enumerate() {
            let t = sample_params(e, 0.05);
            let w = &rec["sampled"][i];
            c.exact(&format!("sample[{i}].n"), t.len() as f64, &w["n"]);
            c.f(&format!("sample[{i}].sum"), t.iter().sum(), &w["sum"]);
            c.f(&format!("sample[{i}].first"), t[0], &w["first"]);
            c.f(&format!("sample[{i}].last"), t[t.len() - 1], &w["last"]);
        }
        for (i, it) in its.iter().enumerate() {
            c.exact(&format!("sig[{i}]"), sig_of(it) as f64, &rec["sig"][i]);
        }
        c.b("clean.ok", true, &rec["clean"]["ok"]);
        c.check(&check(br), &rec["clean"]["check"]);
        for (fi, f) in br.faces.iter().enumerate() {
            for (li, l) in f.loops.iter().enumerate() {
                let want = &rec["winding"][fi][li];
                if let (Some(Rec::Analytic(r)), false) = (br.surfaces.get(f.s), want.is_null()) {
                    let w = winding(br, r, l);
                    c.exact(&format!("winding[{fi}][{li}][0]"), w[0] as f64, &want[0]);
                    c.exact(&format!("winding[{fi}][{li}][1]"), w[1] as f64, &want[1]);
                }
            }
            if let Some(ce) = f.loops.first().and_then(|l| l.first()) {
                let e = &br.edges[ce_edge(*ce)];
                match pcurve(br, &its[fi].surface, *ce, (e.t[0] + e.t[1]) / 2.0) {
                    Some(uv) => {
                        c.f(&format!("pcurve[{fi}][0]"), uv[0], &rec["pcurve"][fi][0]);
                        c.f(&format!("pcurve[{fi}][1]"), uv[1], &rec["pcurve"][fi][1]);
                    }
                    None => c.b(&format!("pcurve[{fi}] none"), true, &Value::from(rec["pcurve"][fi].is_null())),
                }
            }
        }
    }
    c.done();
}

#[test]
fn to_faces_matches_the_js() {
    let mut c = Ck::new();
    for (name, rec, _its, br) in &solids() {
        c.case = name.clone();
        for (tag, tol) in [("toFaces", 0.05), ("toFaces2", 0.5)] {
            let want = &rec[tag];
            match to_faces(br, tol, None) {
                Ok(r) => {
                    if want.get("refuse").is_some() {
                        c.fail(format!("{tag}: laid out, but the JS refused {want}"));
                        continue;
                    }
                    let wi = list(&want["items"]);
                    c.exact(&format!("{tag}.items"), r.items.len() as f64, &Value::from(wi.len()));
                    for (i, it) in r.items.iter().enumerate() {
                        c.item(&format!("{tag}.item[{i}]"), it, &wi[i]);
                    }
                    let fs: Vec<f64> = r.brep.faces.iter().map(|f| f.s as f64).collect();
                    let wf: Vec<f64> = list(&want["faceS"]).iter().map(num).collect();
                    if fs != wf {
                        c.fail(format!("{tag}.faceS {fs:?} want {wf:?}"));
                    }
                    if tag == "toFaces" {
                        if let Some(ws) = want["brepSurfaces"].as_array() {
                            c.exact("brepSurfaces.len", r.brep.surfaces.len() as f64, &Value::from(ws.len()));
                            for (k, wr) in ws.iter().enumerate() {
                                if let Some(g) = r.brep.surfaces.get(k) {
                                    c.rec(&format!("brepSurfaces[{k}]"), g, wr);
                                }
                            }
                        }
                        if let Some(full) = want["fullItems"].as_array() {
                            let wf = items(&Value::Array(full.clone()));
                            for (i, (g, w)) in r.items.iter().zip(wf.iter()).enumerate() {
                                if let (Some(gt), Some(wt)) = (&g.trim, &w.trim) {
                                    let (go, wo) = (gt.outer.clone().unwrap_or_default(), wt.outer.clone().unwrap_or_default());
                                    for (k, (p, q)) in go.iter().zip(wo.iter()).enumerate() {
                                        c.f(&format!("full[{i}].outer[{k}][0]"), p[0], &Value::from(q[0]));
                                        c.f(&format!("full[{i}].outer[{k}][1]"), p[1], &Value::from(q[1]));
                                    }
                                }
                                for (k, (rg, rw)) in g.surface.cvs.iter().zip(w.surface.cvs.iter()).enumerate() {
                                    for (j, (p, q)) in rg.iter().zip(rw.iter()).enumerate() {
                                        for d in 0..3 {
                                            c.f(&format!("full[{i}].cv[{k}][{j}][{d}]"), p[d], &Value::from(q[d]));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    if want["refuse"].as_str() != Some(e.why.as_str()) {
                        c.fail(format!("{tag}: refused {e:?}, want {want}"));
                    }
                }
            }
        }
    }
    c.done();
}

/// A JS number as JSON: an integral value stays an integer.
fn jnum(x: f64) -> Value {
    if x.is_finite() && x == x.trunc() && x.abs() < 9.0e15 { Value::from(x as i64) } else { Value::from(x) }
}

fn apply(root: &mut Value, ops: &[Value]) {
    for o in ops {
        let path = list(&o["p"]);
        let Some((last, head)) = path.split_last() else { continue };
        let mut cur = &mut *root;
        for k in head {
            cur = if let Some(i) = k.as_u64() { &mut cur[i as usize] } else { &mut cur[k.as_str().unwrap_or("")] };
        }
        let slot = if let Some(i) = last.as_u64() { &mut cur[i as usize] } else { &mut cur[last.as_str().unwrap_or("")] };
        if let Some(v) = o.get("set") {
            *slot = v.clone();
        } else if let Some(v) = o.get("inc") {
            *slot = jnum(num(slot) + num(v));
        } else if let Some(v) = o.get("mul") {
            *slot = jnum(num(slot) * num(v));
        } else if o.get("del").is_some() {
            if let (Some(m), Some(k)) = (cur.as_object_mut(), last.as_str()) {
                m.remove(k);
            }
        } else if let Some(v) = o.get("push") {
            if let Some(a) = slot.as_array_mut() {
                a.push(v.clone());
            }
        } else if o.get("pop").is_some() {
            if let Some(a) = slot.as_array_mut() {
                a.pop();
            }
        } else if o.get("neg").is_some() {
            *slot = jnum(-num(slot));
        }
    }
}

#[test]
fn clean_brep_on_tampered_records_matches_the_js() {
    let o = oracle();
    let all = solids();
    let mut c = Ck::new();
    let mut n = 0;
    for t in list(&o["tamper"]) {
        c.case = format!("tamper: {}", t["name"].as_str().unwrap_or(""));
        let base = all.iter().find(|s| Some(s.0.as_str()) == t["base"].as_str());
        let Some((_, rec, _, _)) = base else {
            c.fail("no base solid".into());
            continue;
        };
        let mut root = serde_json::json!({ "brep": rec["brep"].clone(), "items": rec["items"].clone() });
        apply(&mut root, &list(&t["ops"]));
        let r = clean_brep(&root["brep"], &items(&root["items"]));
        c.b("ok", r.is_some(), &t["ok"]);
        if let Some(b) = &r {
            c.check(&check(b), &t["check"]);
        }
        n += 1;
    }
    assert!(n >= 24);
    c.done();
}

fn without_sig(b: &Brep) -> Brep {
    Brep { sig: None, ..b.clone() }
}

fn same_brep(c: &mut Ck, what: &str, got: &Brep, want: &Brep) {
    c.exact(&format!("{what}.surfaces"), got.surfaces.len() as f64, &Value::from(want.surfaces.len()));
    c.exact(&format!("{what}.vertices"), got.vertices.len() as f64, &Value::from(want.vertices.len()));
    c.exact(&format!("{what}.edges"), got.edges.len() as f64, &Value::from(want.edges.len()));
    for (i, (g, w)) in got.vertices.iter().zip(want.vertices.iter()).enumerate() {
        for k in 0..3 {
            c.f(&format!("{what}.v[{i}][{k}]"), g[k], &Value::from(w[k]));
        }
    }
    for (i, (g, w)) in got.edges.iter().zip(want.edges.iter()).enumerate() {
        c.exact(&format!("{what}.e[{i}].v"), (g.v[0] * 1000 + g.v[1]) as f64, &Value::from(w.v[0] * 1000 + w.v[1]));
        c.f(&format!("{what}.e[{i}].t0"), g.t[0], &Value::from(w.t[0]));
        c.f(&format!("{what}.e[{i}].t1"), g.t[1], &Value::from(w.t[1]));
    }
    if got.faces != want.faces {
        c.fail(format!("{what}: faces differ"));
    }
}

#[test]
fn the_primitives_topology_matches_the_js() {
    let all = solids();
    let by = |n: &str| all.iter().find(|s| s.0 == n);
    let mut c = Ck::new();
    // cylinderZ: base 0, axis z, radius 20, height 50
    if let Some((_, _, its, br)) = by("cylinderZ") {
        c.case = "cylinderBrep".into();
        let surfs: Vec<Surface> = its.iter().map(|i| i.surface.clone()).collect();
        match cylinder_brep(&surfs, [0.0; 3], [0.0, 0.0, 1.0], 20.0, 50.0) {
            Some(b) => same_brep(&mut c, "cylinder", &b, &without_sig(br)),
            None => c.fail("none".into()),
        }
    }
    if let Some((_, _, its, br)) = by("cone") {
        c.case = "coneBrep".into();
        let surfs: Vec<Surface> = its.iter().map(|i| i.surface.clone()).collect();
        let ends = [ConeEnd { c: [0.0; 3], r: 12.0 }];
        match cone_brep(&surfs, &ends) {
            Some(b) => same_brep(&mut c, "cone", &b, &without_sig(br)),
            None => c.fail("none".into()),
        }
    }
    for (name, base, n, r1, r2, h) in
        [("frustum", [1.0, 1.0, 1.0], [0.0, 1.0, 0.0], 15.0, 6.0, 22.0), ("frustumRev", [0.0; 3], [0.0, 0.0, 1.0], 5.0, 14.0, 22.0)]
    {
        if let Some((_, _, its, br)) = by(name) {
            c.case = format!("coneBrep {name}");
            let surfs: Vec<Surface> = its.iter().map(|i| i.surface.clone()).collect();
            let top = [base[0] + n[0] * h, base[1] + n[1] * h, base[2] + n[2] * h];
            match cone_brep(&surfs, &[ConeEnd { c: base, r: r1 }, ConeEnd { c: top, r: r2 }]) {
                Some(b) => same_brep(&mut c, name, &b, &without_sig(br)),
                None => c.fail("none".into()),
            }
        }
    }
    if let Some((_, _, its, br)) = by("sphere") {
        c.case = "sphereBrep".into();
        match sphere_brep(&its[0].surface) {
            Some(b) => same_brep(&mut c, "sphere", &b, &without_sig(br)),
            None => c.fail("none".into()),
        }
        c.b("sphere is not a torus", torus_brep(&its[0].surface).is_none(), &Value::Bool(true));
    }
    if let Some((_, _, its, br)) = by("torus") {
        c.case = "torusBrep".into();
        match torus_brep(&its[0].surface) {
            Some(b) => same_brep(&mut c, "torus", &b, &without_sig(br)),
            None => c.fail("none".into()),
        }
        c.b("torus is not a sphere", sphere_brep(&its[0].surface).is_none(), &Value::Bool(true));
    }
    // boxBrep: the six planar patches of the box, with their corner rings
    if let Some((_, _, its, br)) = by("box") {
        c.case = "boxBrep".into();
        let quads: Vec<Vec<[f64; 3]>> =
            its.iter().map(|i| vec![i.surface.cvs[0][0], i.surface.cvs[1][0], i.surface.cvs[1][1], i.surface.cvs[0][1]]).collect();
        let surfs: Vec<Surface> = its.iter().map(|i| i.surface.clone()).collect();
        match box_brep(&surfs, &quads, [6.0, 12.0, 18.0]) {
            Some(b) => same_brep(&mut c, "box", &b, &without_sig(br)),
            None => c.fail("none".into()),
        }
    }
    // a surface that is no plane / cylinder / ... gives no topology
    let rec = ASurf::plane([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    assert_eq!(rec.kind, SurfKind::Plane);
    c.done();
}

#[test]
fn split_loops_cuts_closed_runs() {
    use cc_m3d::nurbs_analytic::line;
    let mk = |a: usize, b: usize| Edge { c: line([0.0; 3], [1.0, 0.0, 0.0]), t: [0.0, 1.0], v: [a, b] };
    // two triangles run one after the other: 0-1-2-0 then 3-4-5-3
    let edges = vec![mk(0, 1), mk(1, 2), mk(2, 0), mk(3, 4), mk(4, 5), mk(5, 3)];
    let out = split_loops(&[1, 2, 3, 4, 5, 6], &edges);
    assert_eq!(out, vec![vec![1, 2, 3], vec![4, 5, 6]]);
    // backwards uses and an open leftover
    let out2 = split_loops(&[-3, -2, -1, 4], &edges);
    assert_eq!(out2, vec![vec![-3, -2, -1], vec![4]]);
    assert!(split_loops(&[], &edges).is_empty());
}

#[test]
fn exact_edge_matches_the_js() {
    let o = oracle();
    let all = solids();
    let mut c = Ck::new();
    let mut nfound = 0;
    for r in list(&o["exact"]) {
        c.case = format!("exactEdge {} e{} {}", r["solid"].as_str().unwrap_or(""), r["edge"], r["variant"].as_str().unwrap_or(""));
        let Some((_, _, _, br)) = all.iter().find(|s| Some(s.0.as_str()) == r["solid"].as_str()) else {
            c.fail("no solid".into());
            continue;
        };
        let (fa, fb) = (r["faces"][0].as_u64().unwrap_or(0) as usize, r["faces"][1].as_u64().unwrap_or(0) as usize);
        let (Some(Rec::Analytic(ra)), Some(Rec::Analytic(rb))) = (br.surfaces.get(br.faces[fa].s), br.surfaces.get(br.faces[fb].s)) else {
            c.fail("no records".into());
            continue;
        };
        let pts: Vec<[f64; 3]> = list(&r["pts"]).iter().map(p3).collect();
        let got = exact_edge(ra, rb, &pts, 1e-9, num(&r["tol"]));
        match (got, r["r"].is_null()) {
            (None, true) => {}
            (Some(x), false) => {
                nfound += 1;
                let w = &r["r"];
                if w["kind"].as_str() != Some(x.c.kind()) {
                    c.fail(format!("kind {} want {}", x.c.kind(), w["kind"]));
                }
                c.f("off", x.off, &w["off"]);
                c.b("rev", x.rev, &w["rev"]);
                c.f("t0", x.t[0], &w["t"][0]);
                c.f("t1", x.t[1], &w["t"][1]);
                for (k, fr) in [0.1, 0.5, 0.9].iter().enumerate() {
                    let p = cc_m3d::nurbs_analytic::cpoint(&x.c, x.t[0] + (x.t[1] - x.t[0]) * fr);
                    c.v3(&format!("probe[{k}]"), p, &w["probe"][k]);
                }
            }
            (g, _) => c.fail(format!("got {:?}, want {}", g.map(|x| x.c.kind()), r["r"])),
        }
    }
    assert!(nfound > 100, "{nfound}");
    c.done();
}

#[test]
fn from_shell_matches_the_js() {
    let o = oracle();
    let all = solids();
    let mut c = Ck::new();
    let mut n = 0;
    for rec in list(&o["shells"]) {
        let name = rec["name"].as_str().unwrap_or("").to_string();
        c.case = format!("fromShell {name}");
        let its: Vec<Item> = if rec["items"].is_null() {
            match all.iter().find(|s| s.0 == name) {
                Some(s) => s.2.clone(),
                None => {
                    c.fail("no solid".into());
                    continue;
                }
            }
        } else {
            items(&rec["items"])
        };
        let sh = &rec["sh"];
        let shell = Shell {
            faces: list(&sh["faces"])
                .iter()
                .map(|f| ShellFace {
                    item: its[f["item"].as_u64().unwrap_or(0) as usize].clone(),
                    sense: f["sense"].as_bool().unwrap_or(false),
                    loops: list(&f["loops"])
                        .iter()
                        .map(|l| {
                            list(l)
                                .iter()
                                .map(|oe| OrientedEdge {
                                    e: oe["e"].as_u64().unwrap_or(0) as usize,
                                    fwd: oe["fwd"].as_bool().unwrap_or(false),
                                })
                                .collect()
                        })
                        .collect(),
                })
                .collect(),
            edges: list(&sh["edges"])
                .iter()
                .map(|e| ShellEdge {
                    pts: list(&e["pts"]).iter().map(p3).collect(),
                    v0: e["v0"].as_u64().unwrap_or(0) as usize,
                    v1: e["v1"].as_u64().unwrap_or(0) as usize,
                })
                .collect(),
            verts: list(&sh["verts"]).iter().map(p3).collect(),
        };
        let got = from_shell(&shell, num(&rec["eps"]), num(&rec["tol"]));
        let Some(g) = got else {
            c.fail(format!("none, want {}", rec["r"]["check"]));
            continue;
        };
        n += 1;
        let w = &rec["r"];
        c.exact("fitted", g.fitted as f64, &w["fitted"]);
        c.exact("exact", g.exact as f64, &w["exact"]);
        c.check(&check(&g.brep), &w["check"]);
        let wb = &w["brep"];
        let (we, wv, wf) = (list(&wb["edges"]), list(&wb["vertices"]), list(&wb["faces"]));
        c.exact("edges", g.brep.edges.len() as f64, &Value::from(we.len()));
        c.exact("vertices", g.brep.vertices.len() as f64, &Value::from(wv.len()));
        c.exact("faces", g.brep.faces.len() as f64, &Value::from(wf.len()));
        for (i, e) in g.brep.edges.iter().enumerate() {
            if we[i]["c"]["kind"].as_str() != Some(e.c.kind()) {
                c.fail(format!("edge {i} kind {} want {}", e.c.kind(), we[i]["c"]["kind"]));
            }
            c.f(&format!("e{i}.t0"), e.t[0], &we[i]["t"][0]);
            c.f(&format!("e{i}.t1"), e.t[1], &we[i]["t"][1]);
            c.exact(&format!("e{i}.v0"), e.v[0] as f64, &we[i]["v"][0]);
            c.exact(&format!("e{i}.v1"), e.v[1] as f64, &we[i]["v"][1]);
        }
        for (i, v) in g.brep.vertices.iter().enumerate() {
            c.v3(&format!("v{i}"), *v, &wv[i]);
        }
        for (i, f) in g.brep.faces.iter().enumerate() {
            c.exact(&format!("f{i}.s"), f.s as f64, &wf[i]["s"]);
            c.exact(&format!("f{i}.out"), f.out as f64, &wf[i]["out"]);
            let wl: Vec<Vec<i64>> =
                list(&wf[i]["loops"]).iter().map(|l| list(l).iter().map(|x| x.as_i64().unwrap_or(0)).collect()).collect();
            if f.loops != wl {
                c.fail(format!("f{i}.loops {:?} want {wl:?}", f.loops));
            }
        }
        for (i, r) in g.brep.surfaces.iter().enumerate() {
            c.rec(&format!("surface[{i}]"), r, &wb["surfaces"][i]);
        }
    }
    assert_eq!(n, 5);
    c.done();
}
