//! JS-oracle tests for `cc_m3d::nurbs_trim` (nurbs/trim.js of the 0.17.0 tree, run under Node): loop cleaning, rectangle
//! and circle loops, `addLoop` (crossings, a hole outside), `contains`, `uvArea`, `wholePatch`, the cut tessellation (a
//! plane, a bicubic bump and a rational cylinder, each with an outer loop, holes, two holes with one rightmost x, touching
//! holes, a hole on the patch edge, the whole patch, a triangle, an L), `area`, `curveLoop`, `onSurface` and `planarFill`
//! (nested squares, apart, overlapping, open, off the plane, none, a circle, a tilted square). Expected values are the Node
//! output (`data/nurbs_trim_oracle.json`; inputs in full), made with
//!   node oracle_trim.mjs > apps/modelcraft/m3d/tests/data/nurbs_trim_oracle.json
//! (the script imports `app/nurbs/trim.js`, `surface.js`, `construct.js` and `curve.js` of the 0.17.0 tree). Floats are
//! compared to 1e-9 (relative to the value, at least 1); triangle index sums and counts exactly.

use std::sync::OnceLock;

use cc_m3d::nurbs_curve::Curve;
use cc_m3d::nurbs_surface::Surface;
use cc_m3d::nurbs_trim::*;
use serde_json::Value;

const ORACLE: &str = include_str!("data/nurbs_trim_oracle.json");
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
fn curve(v: &Value) -> Curve {
    Curve {
        deg: v["deg"].as_u64().unwrap_or(0) as usize,
        knots: list(&v["knots"]).iter().map(num).collect(),
        cvs: list(&v["cvs"]).iter().map(p3).collect(),
        w: v["w"].as_array().map(|a| a.iter().map(num).collect()),
    }
}
fn lp(v: &Value) -> Vec<[f64; 2]> {
    list(v).iter().map(|p| [num(&p[0]), num(&p[1])]).collect()
}
fn trim_of(v: &Value) -> Trim {
    Trim { outer: if v["outer"].is_null() { None } else { Some(lp(&v["outer"])) }, holes: list(&v["holes"]).iter().map(lp).collect() }
}

struct Check {
    case: String,
    fails: Vec<String>,
}
impl Check {
    fn new() -> Check {
        Check { case: String::new(), fails: Vec::new() }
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
    fn s(&mut self, what: &str, got: &str, want: &Value) {
        if want.as_str() != Some(got) && self.fails.len() < 200 {
            self.fails.push(format!("{}: {what}: got {got}, want {want}", self.case));
        }
    }
    fn fail(&mut self, msg: String) {
        if self.fails.len() < 200 {
            self.fails.push(format!("{}: {msg}", self.case));
        }
    }
    fn lp(&mut self, what: &str, got: &[[f64; 2]], want: &Value) {
        let w = list(want);
        if w.len() != got.len() {
            self.fail(format!("{what}: {} points, want {}", got.len(), w.len()));
            return;
        }
        for (i, p) in got.iter().enumerate() {
            self.f(&format!("{what}[{i}][0]"), p[0], &w[i][0]);
            self.f(&format!("{what}[{i}][1]"), p[1], &w[i][1]);
        }
    }
    fn trim(&mut self, what: &str, got: &Trim, want: &Value) {
        match (&got.outer, want["outer"].is_null()) {
            (Some(o), false) => self.lp(&format!("{what}.outer"), o, &want["outer"]),
            (None, true) => {}
            _ => self.fail(format!("{what}: outer presence")),
        }
        let wh = list(&want["holes"]);
        if wh.len() != got.holes.len() {
            self.fail(format!("{what}: {} holes, want {}", got.holes.len(), wh.len()));
            return;
        }
        for (i, h) in got.holes.iter().enumerate() {
            self.lp(&format!("{what}.holes[{i}]"), h, &wh[i]);
        }
    }
    fn tess(&mut self, what: &str, t: &TrimTess, w: &Value) {
        self.exact(&format!("{what}.np"), t.positions.len() as f64, &w["np"]);
        self.exact(&format!("{what}.nt"), (t.indices.len() / 3) as f64, &w["nt"]);
        self.exact(&format!("{what}.idxSum"), t.indices.iter().map(|i| *i as f64).sum::<f64>(), &w["idxSum"]);
        // an untrimmed result has no `openPieces` in the JS (null)
        if !w["open"].is_null() {
            self.exact(&format!("{what}.open"), t.open_pieces as f64, &w["open"]);
        }
        self.b(&format!("{what}.trimmed"), t.trimmed, &w["trimmed"]);
        self.exact(&format!("{what}.nuP"), t.u_params.len() as f64, &w["nuP"]);
        self.exact(&format!("{what}.nvP"), t.v_params.len() as f64, &w["nvP"]);
        let sp: f64 = t.positions.iter().flatten().sum();
        let sn: f64 = t.normals.iter().flatten().sum();
        let su: f64 = t.uvs.iter().flatten().sum();
        // the sums over thousands of terms: a few ulps more than a single value
        for (n, got, want) in [("sumP", sp, &w["sumP"]), ("sumN", sn, &w["sumN"]), ("sumUV", su, &w["sumUV"])] {
            self.f(&format!("{what}.{n}"), got, want);
        }
        if let (Some(f), Some(l)) = (t.positions.first(), t.positions.last()) {
            for i in 0..3 {
                self.f(&format!("{what}.first[{i}]"), f[i], &w["first"][i]);
                self.f(&format!("{what}.last[{i}]"), l[i], &w["last"][i]);
            }
        }
        if let Some(k) = &t.k {
            self.f(&format!("{what}.sumK"), k.iter().sum(), &w["sumK"]);
        }
        if let Some(h) = &t.h {
            self.f(&format!("{what}.sumH"), h.iter().sum(), &w["sumH"]);
        }
    }
    fn code(&mut self, what: &str, got: &Fail, want: &Value) {
        self.s(&format!("{what}.err"), got.code, &want["err"]);
        if let Some(mm) = want["vars"]["mm"].as_f64() {
            match got.vars.iter().find(|(k, _)| *k == "mm") {
                Some((_, FailVar::Num(n))) => self.f(&format!("{what}.mm"), *n, &Value::from(mm)),
                _ => self.fail(format!("{what}: no mm variable")),
            }
        }
    }
    fn done(self) {
        assert!(self.fails.is_empty(), "{} failures:\n{}", self.fails.len(), self.fails.join("\n"));
    }
}

#[test]
fn tessellation_area_and_loops_match_the_js() {
    let o = oracle();
    let surfs: std::collections::HashMap<String, Surface> =
        o["surfaces"].as_object().map(|m| m.iter().map(|(k, v)| (k.clone(), surf(v))).collect()).unwrap_or_default();
    assert_eq!(surfs.len(), 3);
    let mut c = Check::new();
    let cases = list(&o["cases"]);
    assert_eq!(cases.len(), 27);
    for rec in &cases {
        let sn = rec["surface"].as_str().unwrap_or("");
        c.case = format!("{sn}/{}", rec["trim"].as_str().unwrap_or(""));
        let Some(sf) = surfs.get(sn) else { continue };
        let trim = trim_of(&rec["input"]);
        let (ua, ub) = cc_m3d::nurbs_surface::domain_u(sf);
        let (va, vb) = cc_m3d::nurbs_surface::domain_v(sf);
        for (i, (u, v)) in [(0.5, 0.5), (0.05, 0.05), (0.35, 0.25), (0.5, 0.95), (1.2, 0.5)].iter().enumerate() {
            c.b(&format!("contains[{i}]"), contains(sf, Some(&trim), ua + (ub - ua) * u, va + (vb - va) * v), &rec["contains"][i]);
        }
        c.f("uvArea", uv_area(Some(&trim), Some(sf)).unwrap_or(f64::NAN), &rec["uvArea"]);
        if let Some(out) = &trim.outer {
            c.b("whole", whole_patch(sf, out), &rec["whole"]);
        }
        let opts = TessOpts { tol: 0.05, max_per_span: 6, ..TessOpts::default() };
        c.tess("tess", &tessellate(sf, Some(&trim), &opts), &rec["tess"]["ok"]);
        let optk = TessOpts { tol: 0.2, max_per_span: 3, curvature: true, ..TessOpts::default() };
        c.tess("tessK", &tessellate(sf, Some(&trim), &optk), &rec["tessK"]["ok"]);
        let og = TessOpts { u_params: Some(vec![0.0, 0.3, 0.6, 1.0]), v_params: Some(vec![0.0, 0.5, 1.0]), ..TessOpts::default() };
        c.tess("tessG", &tessellate(sf, Some(&trim), &og), &rec["tessG"]["ok"]);
        c.f("area", area(sf, Some(&trim), &opts), &rec["area"]["ok"]);
    }
    // untrimmed, and the grid given
    let plane = &surfs["plane"];
    let bump = &surfs["bump"];
    c.case = "untrimmed".into();
    c.tess("untrimmed", &tessellate(plane, None, &TessOpts { tol: 0.1, ..TessOpts::default() }), &o["untrimmed"]);
    c.case = "gridGiven".into();
    let g = TessOpts { u_params: Some(vec![0.0, 0.25, 0.5, 1.0]), v_params: Some(vec![0.0, 0.5, 1.0]), ..TessOpts::default() };
    c.tess("gridGiven", &tessellate(bump, None, &g), &o["gridGiven"]);
    c.case = "gridGivenTrim".into();
    let circ = Trim { outer: Some(circle_loop(bump, 0.5, 0.5, 0.3, 24)), holes: vec![] };
    c.tess("gridGivenTrim", &tessellate(bump, Some(&circ), &g), &o["gridGivenTrim"]["ok"]);
    c.done();
}

#[test]
fn clean_add_and_the_loop_makers_match_the_js() {
    let o = oracle();
    let plane = surf(&o["surfaces"]["plane"]);
    let bump = surf(&o["surfaces"]["bump"]);
    let mut c = Check::new();
    // cleanTrim, hostile inputs included
    let ins = list(&o["clean_in"]);
    let outs = list(&o["clean"]);
    assert_eq!(ins.len(), outs.len());
    for (i, (x, want)) in ins.iter().zip(outs.iter()).enumerate() {
        c.case = format!("clean[{i}]");
        let outer = if x["outer"].is_null() { None } else { Some(lp(&x["outer"])) };
        let holes = x["holes"].as_array().map(|h| h.iter().map(lp).collect::<Vec<_>>());
        let r = clean_trim(outer.as_deref(), holes.as_deref(), &plane);
        match (&r, want.get("err")) {
            (Err(e), Some(_)) => c.code("clean", e, want),
            (Ok(None), None) => c.b("null", want["ok"].is_null(), &Value::Bool(true)),
            (Ok(Some(t)), None) => c.trim("clean", t, &want["ok"]),
            _ => c.fail(format!("clean: got {r:?}, want {want}")),
        }
    }
    c.case = "clean NaN".into();
    let r = clean_trim(Some(&[[0.0, 0.0], [1.0, 0.0], [f64::NAN, 1.0]]), None, &plane);
    match r {
        Err(e) => c.code("cleanNaN", &e, &o["cleanNaN"]),
        Ok(t) => c.fail(format!("NaN accepted: {t:?}")),
    }
    // addLoop
    let adds = list(&o["add"]);
    let step = |a: Option<&Trim>, l: Vec<[f64; 2]>, hole: bool| add_loop(&plane, a, &l, hole);
    let results: Vec<Result<Trim, Fail>> = vec![
        step(None, vec![[0.1, 0.1], [0.9, 0.9], [0.9, 0.1], [0.1, 0.9]], false),
        step(step(None, rect_loop(&plane, 0.2, 0.4, 0.2, 0.4), false).ok().as_ref(), rect_loop(&plane, 0.3, 0.9, 0.3, 0.9), true),
        step(step(None, rect_loop(&plane, 0.2, 0.8, 0.2, 0.8), false).ok().as_ref(), rect_loop(&plane, 0.3, 0.5, 0.3, 0.5), true),
        step(None, rect_loop(&plane, 0.9, 0.1, 0.9, 0.1), false),
    ];
    assert_eq!(results.len(), adds.len());
    for (i, (r, want)) in results.iter().zip(adds.iter()).enumerate() {
        c.case = format!("add[{i}]");
        match (r, want.get("err")) {
            (Err(e), Some(_)) => c.code("add", e, want),
            (Ok(t), None) => c.trim("add", t, &want["ok"]),
            _ => c.fail(format!("add: got {r:?}, want {want}")),
        }
    }
    c.case = "rect/circle".into();
    c.lp("rect", &rect_loop(&bump, 0.7, 0.2, 0.9, 0.1), &o["rect"]);
    c.lp("circle", &circle_loop(&bump, 0.4, 0.6, 0.25, 7), &o["circle"]);
    c.done();
}

#[test]
fn curve_loop_on_surface_and_planar_fill_match_the_js() {
    let o = oracle();
    let flat = surf(&o["flatPlane"]);
    let mut c = Check::new();
    c.case = "curveLoopCircle".into();
    match curve_loop(&flat, &curve(&o["curveLoopCircle_curve"]), 0.1, 256) {
        Ok(l) => c.lp("loop", &l, &o["curveLoopCircle"]["ok"]),
        Err(e) => c.fail(format!("{e:?}")),
    }
    c.case = "curveLoopPoly".into();
    match curve_loop(&flat, &curve(&o["curveLoopPoly_curve"]), 0.1, 16) {
        Ok(l) => c.lp("loop", &l, &o["curveLoopPoly"]["ok"]),
        Err(e) => c.fail(format!("{e:?}")),
    }
    c.case = "curveLoopOpen".into();
    match curve_loop(&flat, &curve(&o["curveLoopOpen_curve"]), 0.1, 256) {
        Err(e) => c.code("open", &e, &o["curveLoopOpen"]),
        Ok(l) => c.fail(format!("open curve accepted: {} points", l.len())),
    }
    c.case = "curveLoopOff".into();
    match curve_loop(&flat, &curve(&o["curveLoopOff_curve"]), 0.1, 256) {
        Err(e) => c.code("off", &e, &o["curveLoopOff"]),
        Ok(l) => c.fail(format!("off-surface curve accepted: {} points", l.len())),
    }
    // onSurface on the cylinder
    c.case = "onSurface".into();
    let cyl = surf(&o["surfaces"]["cyl"]);
    let w = &o["onSurface"]["ok"];
    let l = lp(&w["loop"]);
    let r = on_surface(&cyl, &l, 1e-2, 512);
    c.exact("n", r.len() as f64, &w["n"]);
    let s: f64 = r.iter().map(|q| q.uv[0] + q.uv[1] + q.p[0] + q.p[1] + q.p[2]).sum();
    c.f("sum", s, &w["sum"]);
    if let (Some(f), Some(la)) = (r.first(), r.last()) {
        for i in 0..2 {
            c.f(&format!("first.uv[{i}]"), f.uv[i], &w["first"]["uv"][i]);
            c.f(&format!("last.uv[{i}]"), la.uv[i], &w["last"]["uv"][i]);
        }
        for i in 0..3 {
            c.f(&format!("first.p[{i}]"), f.p[i], &w["first"]["p"][i]);
            c.f(&format!("last.p[{i}]"), la.p[i], &w["last"]["p"][i]);
        }
    }
    // planarFill
    for (k, rec) in list(&o["planar"]).iter().enumerate() {
        c.case = format!("planar[{k}]");
        let curves: Vec<Curve> = list(&rec["curves"]).iter().map(curve).collect();
        let samples = if k == 6 { 32 } else { 256 };
        let r = planar_fill(&curves, 0.01, &[], samples);
        let want = &rec["r"];
        match (r, want.get("err")) {
            (Err(e), Some(_)) => c.code("planar", &e, want),
            (Ok((faces, rep)), None) => {
                let w = &want["ok"];
                c.exact("faces", faces.len() as f64, &w["report"]["faces"]);
                c.exact("faces.len", faces.len() as f64, &Value::from(list(&w["faces"]).len()));
                c.f("flatness", rep.flatness, &w["report"]["flatness"]);
                for i in 0..3 {
                    c.f(&format!("origin[{i}]"), rep.origin[i], &w["report"]["plane"]["origin"][i]);
                    c.f(&format!("normal[{i}]"), rep.normal[i], &w["report"]["plane"]["normal"][i]);
                }
                for (fi, (f, wf)) in faces.iter().zip(list(&w["faces"]).iter()).enumerate() {
                    c.exact(&format!("face{fi}.outer"), f.outer as f64, &wf["outer"]);
                    c.exact(&format!("face{fi}.holes"), f.holes.len() as f64, &Value::from(list(&wf["holes"]).len()));
                    for i in 0..3 {
                        c.f(&format!("face{fi}.normal[{i}]"), f.normal[i], &wf["normal"][i]);
                    }
                    c.trim(&format!("face{fi}.trim"), &f.trim, &wf["trim"]);
                    for (i, row) in f.surface.cvs.iter().enumerate() {
                        for (j, p) in row.iter().enumerate() {
                            for d in 0..3 {
                                c.f(&format!("face{fi}.cv[{i}][{j}][{d}]"), p[d], &wf["cvs"][i][j][d]);
                            }
                        }
                    }
                }
            }
            (r, _) => c.fail(format!("planar: got {r:?}, want {want}")),
        }
    }
    c.done();
}
