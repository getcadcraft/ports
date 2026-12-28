//! JS-oracle tests for `cc_m3d::nurbs_analytic` (nurbs/analytic.js at tag modelcraft-v0.16.0, run under Node): surface
//! and curve records (`at`, `chart`, `normalAt`, `sval`, `sdist`, `project`, `hbound`, `sameSurface`, `rayHits`,
//! `cpoint`, `cderiv`, `cparam`, `cdist`, `segDist`, `cbox`, `inRange`, `sameCurve`, `toNurbs`), the closed-form
//! `intersectSS` (every pair of kinds, the ssi formula curves in their three modes, the refusals) and `intersectCC`
//! (lines, conics, ssi curves, refusals), `recognise` with its (u, v) map, `planePatch`, `revPatch`, `arcTheta` and
//! `arcParam`. Expected values are the Node output (`data/nurbs_analytic_oracle.json`, written to 13 significant
//! digits; inputs in full), made with
//!   node oracle_analytic.mjs > apps/modelcraft/m3d/tests/data/nurbs_analytic_oracle.json
//! (the script imports `app/nurbs/analytic.js`, `curve.js`, `surface.js`, `construct.js` and `vec.js` of the 0.16.0 tree
//! and runs each case, hostile ones included: touching and coincident surfaces, a cylinder along a cone's ruling, the
//! apex, huge and zero tolerances). Floats are compared to 1e-9 (relative to the value, at least 1).

use std::sync::OnceLock;

use cc_m3d::nurbs_analytic::*;
use cc_m3d::nurbs_curve::Curve;
use cc_m3d::nurbs_surface::Surface;
use serde_json::Value;

const ORACLE: &str = include_str!("data/nurbs_analytic_oracle.json");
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

fn surf_rec(v: &Value) -> ASurf {
    let (o, x, y, z) = (p3(&v["o"]), p3(&v["x"]), p3(&v["y"]), p3(&v["z"]));
    match v["kind"].as_str().unwrap_or("") {
        "plane" => ASurf::plane(o, x, y, p3(&v["n"])),
        "cylinder" => ASurf::cylinder(o, x, y, z, num(&v["r"])),
        "cone" => ASurf::cone(o, x, y, z, num(&v["a"])),
        "sphere" => ASurf::sphere(o, x, y, z, num(&v["r"])),
        _ => ASurf::torus(o, x, y, z, num(&v["R"]), num(&v["r"]), v["pc"].as_f64().unwrap_or(0.0)),
    }
}
fn nurbs_curve(v: &Value) -> Curve {
    Curve {
        deg: v["deg"].as_u64().unwrap_or(0) as usize,
        knots: list(&v["knots"]).iter().map(num).collect(),
        cvs: list(&v["cvs"]).iter().map(p3).collect(),
        w: v["w"].as_array().map(|a| a.iter().map(num).collect()),
    }
}
fn nurbs_surface(v: &Value) -> Surface {
    Surface {
        deg_u: v["degU"].as_u64().unwrap_or(0) as usize,
        deg_v: v["degV"].as_u64().unwrap_or(0) as usize,
        knots_u: list(&v["knotsU"]).iter().map(num).collect(),
        knots_v: list(&v["knotsV"]).iter().map(num).collect(),
        cvs: list(&v["cvs"]).iter().map(|r| list(r).iter().map(p3).collect()).collect(),
        w: v["w"].as_array().map(|a| a.iter().map(|r| list(r).iter().map(num).collect()).collect()),
    }
}
fn curve_rec(v: &Value) -> ACurve {
    match v["kind"].as_str().unwrap_or("") {
        "line" => ACurve::Line { p: p3(&v["p"]), d: p3(&v["d"]) },
        "circle" => ACurve::Circle { c: p3(&v["c"]), x: p3(&v["x"]), y: p3(&v["y"]), a: num(&v["a"]), b: num(&v["b"]) },
        "ellipse" => ACurve::Ellipse { c: p3(&v["c"]), x: p3(&v["x"]), y: p3(&v["y"]), a: num(&v["a"]), b: num(&v["b"]) },
        "bspline" => bspline_curve(nurbs_curve(&v["curve"]), num(&v["dev"])),
        _ => {
            let mode = match v["mode"].as_str().unwrap_or("") {
                "full" => SsiMode::Full,
                "loop" => SsiMode::Loop,
                _ => SsiMode::Open,
            };
            ssi_curve(surf_rec(&v["a"]), surf_rec(&v["b"]), num(&v["sg"]), mode, num(&v["m"]), num(&v["d"]), num(&v["lo"]), num(&v["hi"]))
        }
    }
}

struct Check {
    case: String,
    fails: Vec<String>,
}
impl Check {
    fn f(&mut self, what: &str, got: f64, want: &Value) {
        let ok = match want {
            Value::Null => !got.is_finite(),
            w => {
                let w = num(w);
                (got - w).abs() <= TOL * w.abs().max(1.0)
            }
        };
        if !ok && self.fails.len() < 400 {
            self.fails.push(format!("{}: {what}: got {got:e}, want {want}", self.case));
        }
    }
    fn v(&mut self, what: &str, got: [f64; 3], want: &Value) {
        for i in 0..3 {
            self.f(&format!("{what}[{i}]"), got[i], &want[i]);
        }
    }
    fn b(&mut self, what: &str, got: bool, want: &Value) {
        if want.as_bool() != Some(got) && self.fails.len() < 400 {
            self.fails.push(format!("{}: {what}: got {got}, want {want}", self.case));
        }
    }
    fn s(&mut self, what: &str, got: &str, want: &Value) {
        if want.as_str() != Some(got) && self.fails.len() < 400 {
            self.fails.push(format!("{}: {what}: got {got}, want {want}", self.case));
        }
    }
    fn fail(&mut self, msg: String) {
        if self.fails.len() < 400 {
            self.fails.push(format!("{}: {msg}", self.case));
        }
    }
    fn refusal(&mut self, got: &Refuse, want: &Value) {
        self.s("refuse", &got.why, &want["refuse"]);
        let vars = want["vars"].as_object().cloned().unwrap_or_default();
        if vars.len() != got.vars.len() {
            self.fail(format!("refuse vars: got {:?}, want {}", got.vars, want["vars"]));
        }
        for (k, val) in &got.vars {
            if vars.get(k).and_then(|x| x.as_str()) != Some(val.as_str()) {
                self.fail(format!("refuse var {k}: got {val}, want {:?}", vars.get(k)));
            }
        }
    }
    fn nurbs(&mut self, what: &str, got: &Curve, want: &Value, tol_mul: f64) {
        self.f(&format!("{what}.deg"), got.deg as f64, &want["deg"]);
        let wk = list(&want["knots"]);
        if wk.len() != got.knots.len() || list(&want["cvs"]).len() != got.cvs.len() {
            self.fail(format!("{what}: sizes {}/{} vs {}/{}", got.knots.len(), got.cvs.len(), wk.len(), list(&want["cvs"]).len()));
            return;
        }
        let _ = tol_mul;
        for (i, k) in got.knots.iter().enumerate() {
            self.f(&format!("{what}.knots[{i}]"), *k, &wk[i]);
        }
        for (i, p) in got.cvs.iter().enumerate() {
            self.v(&format!("{what}.cvs[{i}]"), *p, &want["cvs"][i]);
        }
        match (&got.w, want["w"].as_array()) {
            (Some(w), Some(ww)) if w.len() == ww.len() => {
                for (i, x) in w.iter().enumerate() {
                    self.f(&format!("{what}.w[{i}]"), *x, &ww[i]);
                }
            }
            (None, None) => {}
            _ => self.fail(format!("{what}: weights present differ")),
        }
    }
    fn surface(&mut self, what: &str, got: &Surface, want: &Value) {
        self.f(&format!("{what}.degU"), got.deg_u as f64, &want["degU"]);
        self.f(&format!("{what}.degV"), got.deg_v as f64, &want["degV"]);
        let rows = list(&want["cvs"]);
        if rows.len() != got.cvs.len() {
            self.fail(format!("{what}: rows {} vs {}", got.cvs.len(), rows.len()));
            return;
        }
        for (i, row) in got.cvs.iter().enumerate() {
            let wr = list(&rows[i]);
            if wr.len() != row.len() {
                self.fail(format!("{what}: row {i} length"));
                return;
            }
            for (j, p) in row.iter().enumerate() {
                self.v(&format!("{what}.cvs[{i}][{j}]"), *p, &wr[j]);
            }
        }
        for (i, k) in got.knots_u.iter().enumerate() {
            self.f(&format!("{what}.knotsU[{i}]"), *k, &want["knotsU"][i]);
        }
        for (i, k) in got.knots_v.iter().enumerate() {
            self.f(&format!("{what}.knotsV[{i}]"), *k, &want["knotsV"][i]);
        }
        match (&got.w, want["w"].as_array()) {
            (Some(w), Some(ww)) => {
                for (i, row) in w.iter().enumerate() {
                    for (j, x) in row.iter().enumerate() {
                        self.f(&format!("{what}.w[{i}][{j}]"), *x, &ww[i][j]);
                    }
                }
            }
            (None, None) => {}
            _ => self.fail(format!("{what}: weights present differ")),
        }
    }
    fn arc(&mut self, what: &str, got: &ArcMap, want: &Value) {
        self.f(&format!("{what}.sweep"), got.sweep, &want["sweep"]);
        self.f(&format!("{what}.n"), got.n, &want["n"]);
        self.f(&format!("{what}.dom0"), got.dom[0], &want["dom"][0]);
        self.f(&format!("{what}.dom1"), got.dom[1], &want["dom"][1]);
    }
    fn map(&mut self, got: &UvMap, want: &Value) {
        let ty = match got.kind {
            MapType::Affine => "affine",
            MapType::Rev => "rev",
            MapType::Sph => "sph",
        };
        self.s("map.type", ty, &want["type"]);
        match got.kind {
            MapType::Affine => {
                self.v("map.o", got.o, &want["o"]);
                self.v("map.eu", got.eu, &want["eu"]);
                self.v("map.ev", got.ev, &want["ev"]);
                for i in 0..2 {
                    self.f("map.du", got.du[i], &want["du"][i]);
                    self.f("map.dv", got.dv[i], &want["dv"][i]);
                }
            }
            _ => {
                self.b("map.swap", got.swap, &want["swap"]);
                self.arc("map.ath", &got.ath, &want["ath"]);
                self.f("map.th0", got.th0, &want["th0"]);
                self.f("map.dir", got.dir, &want["dir"]);
                if got.kind == MapType::Rev {
                    for i in 0..2 {
                        self.f("map.lin", got.lin[i], &want["lin"][i]);
                        self.f("map.dom", got.dom[i], &want["dom"][i]);
                    }
                } else {
                    self.arc("map.aph", &got.aph, &want["aph"]);
                    self.f("map.ph0", got.ph0, &want["ph0"]);
                    self.f("map.sig", got.sig, &want["sig"]);
                }
            }
        }
    }
    fn rec(&mut self, got: &ASurf, want: &Value) {
        self.s("rec.kind", got.kind.name(), &want["kind"]);
        self.v("rec.o", got.o, &want["o"]);
        if got.kind == SurfKind::Plane {
            self.v("rec.x", got.x, &want["x"]);
            self.v("rec.y", got.y, &want["y"]);
            self.v("rec.n", got.n, &want["n"]);
            return;
        }
        self.v("rec.x", got.x, &want["x"]);
        self.v("rec.y", got.y, &want["y"]);
        self.v("rec.z", got.z, &want["z"]);
        match got.kind {
            SurfKind::Cylinder | SurfKind::Sphere => self.f("rec.r", got.r, &want["r"]),
            SurfKind::Cone => self.f("rec.a", got.a, &want["a"]),
            _ => {
                self.f("rec.R", got.big_r, &want["R"]);
                self.f("rec.r", got.r, &want["r"]);
            }
        }
    }
    /// A serialised curve: kind, period, cscale, samples.
    fn ser(&mut self, got: &ACurve, want: &Value) {
        self.s("curve.kind", got.kind(), &want["kind"]);
        self.f("period", period(got), &want["period"]);
        self.f("cscale", cscale(got), &want["cscale"]);
        match got {
            ACurve::Line { p, d } => {
                self.v("line.p", *p, &want["p"]);
                self.v("line.d", *d, &want["d"]);
            }
            ACurve::Circle { c, x, y, a, b } | ACurve::Ellipse { c, x, y, a, b } => {
                self.v("c", *c, &want["c"]);
                self.v("x", *x, &want["x"]);
                self.v("y", *y, &want["y"]);
                self.f("a", *a, &want["a"]);
                self.f("b", *b, &want["b"]);
            }
            ACurve::Ssi(q) => {
                self.f("ssi.sc", q.sc, &want["rec"]["sc"]);
            }
            ACurve::Bspline(_) => {}
        }
        for (i, s) in list(&want["samples"]).iter().enumerate() {
            let t = num(&s["t"]);
            self.v(&format!("sample[{i}].p"), cpoint(got, t), &s["p"]);
            if s.get("d").is_some() {
                self.v(&format!("sample[{i}].d"), cderiv(got, t), &s["d"]);
            }
        }
    }
}

fn curve_out(ck: &mut Check, c: &ACurve, inp: &Value, want: &Value) {
    ck.ser(c, &want["s"]);
    let ps: Vec<[f64; 3]> = list(&inp["ps"]).iter().map(p3).collect();
    let (lo, hi) = (num(&inp["lo"]), num(&inp["hi"]));
    for (i, p) in ps.iter().enumerate() {
        if let Some(w) = want["param"].get(i) {
            ck.f(&format!("cparam[{i}]"), cparam(c, *p), w);
        }
        if let Some(w) = want["cdist"].get(i) {
            ck.f(&format!("cdist[{i}]"), cdist(c, *p), w);
        }
        if let Some(w) = want["seg"].get(i) {
            ck.f(&format!("segdist[{i}]"), seg_dist(c, lo, hi, *p), w);
        }
    }
    let b1 = cbox(c, lo, hi);
    let b2 = cbox(c, -1.0, 7.0);
    let (b1, b2) = if matches!(c, ACurve::Bspline(_)) { (cbox(c, lo, hi), cbox(c, 0.0, 1.0)) } else { (b1, b2) };
    for k in 0..6 {
        ck.f(&format!("box[{k}]"), b1[k], &want["box"][k]);
        ck.f(&format!("box2[{k}]"), b2[k], &want["box2"][k]);
    }
    if !want["cn"].is_null() {
        ck.v("cnormal", cnormal(c), &want["cn"]);
    }
    for (i, q) in [[0.5, 0.4, 2.0, 0.0], [7.0, 0.4, 2.0, 0.0], [-6.0, 0.4, 2.0, 0.1]].iter().enumerate() {
        if let Some(w) = want["inr"].get(i) {
            match (in_range(c, q[0], q[1], q[2], q[3]), w.as_f64()) {
                (Some(g), Some(_)) => ck.f(&format!("inRange[{i}]"), g, w),
                (None, None) => {}
                (g, _) => ck.fail(format!("inRange[{i}]: got {g:?}, want {w}")),
            }
        }
    }
}

#[test]
fn analytic_matches_the_javascript() {
    let cases = list(&oracle()["cases"]);
    assert!(cases.len() > 900, "oracle has {} cases", cases.len());
    let mut ck = Check { case: String::new(), fails: Vec::new() };
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for (idx, case) in cases.iter().enumerate() {
        let op = case["op"].as_str().unwrap_or("");
        let inp = &case["in"];
        let want = &case["out"];
        ck.case = format!("#{idx} {op}");
        *counts.entry(op.to_string()).or_default() += 1;
        match op {
            "surf" => {
                let r = surf_rec(&inp["r"]);
                for (i, ab) in list(&inp["ab"]).iter().enumerate() {
                    ck.v(&format!("at[{i}]"), at(&r, num(&ab[0]), num(&ab[1])), &want["at"][i]);
                }
                for (i, p) in list(&inp["ps"]).iter().map(p3).enumerate() {
                    let c = chart(&r, p);
                    ck.f(&format!("chart[{i}].a"), c[0], &want["chart"][i][0]);
                    ck.f(&format!("chart[{i}].b"), c[1], &want["chart"][i][1]);
                    ck.v(&format!("normal[{i}]"), normal_at(&r, p), &want["normal"][i]);
                    ck.f(&format!("sval[{i}]"), sval(&r, p), &want["sval"][i]);
                    ck.f(&format!("sdist[{i}]"), sdist(&r, p), &want["sdist"][i]);
                    ck.v(&format!("project[{i}]"), project(&r, p), &want["project"][i]);
                    ck.f(&format!("hbound[{i}].0"), hbound(&r, p, 0.2), &want["hbound"][i][0]);
                    ck.f(&format!("hbound[{i}].1"), hbound(&r, p, 5.0), &want["hbound"][i][1]);
                }
            }
            "samesurf" => {
                let got = same_surface(&surf_rec(&inp["r1"]), &surf_rec(&inp["r2"]), num(&inp["eps"]));
                ck.f("sameSurface", f64::from(got), want);
            }
            "ray" => match ray_hits(&surf_rec(&inp["r"]), p3(&inp["p"]), p3(&inp["d"])) {
                Ok(hits) => {
                    let w = list(want);
                    if hits.len() != w.len() {
                        ck.fail(format!("ray: {} hits, want {}", hits.len(), w.len()));
                    } else {
                        for (h, x) in hits.iter().zip(&w) {
                            ck.f("hit.t", h.t, &x["t"]);
                            ck.b("hit.graze", h.graze, &x["graze"]);
                        }
                    }
                }
                Err(e) => ck.refusal(&e, want),
            },
            "curve" => {
                let c = curve_rec(&inp["c"]);
                curve_out(&mut ck, &c, inp, want);
            }
            "tonurbs" => {
                let c = curve_rec(&inp["c"]);
                match to_nurbs(&c, num(&inp["t0"]), num(&inp["t1"])) {
                    Ok(n) => ck.nurbs("toNurbs", &n, want, 1.0),
                    Err(e) => ck.fail(format!("toNurbs: {e}")),
                }
            }
            "samecurve" => {
                let (a, b) = (curve_rec(&inp["c1"]), curve_rec(&inp["c2"]));
                ck.b("sameCurve", same_curve(&a, &b, num(&inp["eps"])), want);
            }
            "iss" => match intersect_ss(&surf_rec(&inp["s1"]), &surf_rec(&inp["s2"]), num(&inp["eps"])) {
                Ok(SsOut::Same(s)) => ck.f("same", f64::from(s), &want["same"]),
                Ok(SsOut::Curves(cs)) => {
                    let w = list(&want["curves"]);
                    if want.get("curves").is_none() || cs.len() != w.len() {
                        ck.fail(format!("iss: {} curves, want {}", cs.len(), w.len()));
                    } else {
                        for (c, x) in cs.iter().zip(&w) {
                            ck.ser(c, x);
                        }
                    }
                }
                // 0.17 answers a touch where this (0.16) oracle has a `tangent` refusal; those cases are checked against the 0.17 JS
                // in `nurbs_analytic_touch.rs`
                Ok(SsOut::Touch) => {
                    if want["refuse"].as_str() != Some("tangent") {
                        ck.fail("iss: touch, want something else".to_string());
                    }
                }
                Err(e) => ck.refusal(&e, want),
            },
            "icc" => match intersect_cc(&curve_rec(&inp["c1"]), &curve_rec(&inp["c2"]), num(&inp["eps"])) {
                Ok(CcOut::Same) => ck.b("same", true, &want["same"]),
                Ok(CcOut::Pts(pts)) => {
                    let w = list(&want["pts"]);
                    if want.get("pts").is_none() || pts.len() != w.len() {
                        ck.fail(format!("icc: {} points, want {}", pts.len(), w.len()));
                    } else {
                        for (p, x) in pts.iter().zip(&w) {
                            ck.v("pt.p", p.p, &x["p"]);
                            ck.f("pt.t1", p.t1, &x["t1"]);
                            ck.f("pt.t2", p.t2, &x["t2"]);
                            ck.b("pt.tangent", p.tangent, &x["tangent"]);
                        }
                    }
                }
                Err(e) => ck.refusal(&e, want),
            },
            "recognise" => {
                let sf = nurbs_surface(&inp["surf"]);
                let got = recognise(&sf);
                match got.kind {
                    None => ck.s("kind", "other", &want["kind"]),
                    Some(k) => {
                        ck.s("kind", k.name(), &want["kind"]);
                        if let Some(r) = &got.rec {
                            ck.rec(r, &want["rec"]);
                        }
                        match (&got.map, want["map"].is_null()) {
                            (Some(m), false) => {
                                ck.map(m, &want["map"]);
                                if let Some(r) = &got.rec {
                                    let (ua, ub) = cc_m3d::nurbs_surface::domain_u(&sf);
                                    let (va, vb) = cc_m3d::nurbs_surface::domain_v(&sf);
                                    for (i, e) in list(&want["uv"]).iter().enumerate() {
                                        let (u, v) = (num(&e["u"]), num(&e["v"]));
                                        let _ = (ua, ub, va, vb);
                                        let c = uv_to_chart(m, r, u, v);
                                        ck.f(&format!("uv[{i}].chart0"), c[0], &e["chart"][0]);
                                        ck.f(&format!("uv[{i}].chart1"), c[1], &e["chart"][1]);
                                        let b = chart_to_uv(m, r, c[0], c[1]);
                                        ck.f(&format!("uv[{i}].back0"), b[0], &e["back"][0]);
                                        ck.f(&format!("uv[{i}].back1"), b[1], &e["back"][1]);
                                        ck.v(&format!("uv[{i}].pt"), cc_m3d::nurbs_surface::point(&sf, u, v), &e["pt"]);
                                    }
                                }
                            }
                            (None, true) => {}
                            (m, _) => ck.fail(format!("map presence: got {}, want {}", m.is_some(), !want["map"].is_null())),
                        }
                    }
                }
            }
            "planepatch" => {
                let p = plane_patch(&surf_rec(&inp["rec"]), [num(&inp["r"][0]), num(&inp["r"][1]), num(&inp["r"][2]), num(&inp["r"][3])]);
                ck.surface("patch", &p.surface, &want["surface"]);
                ck.map(&p.map, &want["map"]);
            }
            "revpatch" => {
                match rev_patch(&surf_rec(&inp["rec"]), [num(&inp["r"][0]), num(&inp["r"][1]), num(&inp["r"][2]), num(&inp["r"][3])]) {
                    Ok(p) => {
                        ck.surface("patch", &p.surface, &want["surface"]);
                        ck.map(&p.map, &want["map"]);
                    }
                    Err(e) => ck.fail(format!("revPatch: {e}")),
                }
            }
            "arcmap" => {
                let a = &inp["A"];
                let am = ArcMap { sweep: num(&a["sweep"]), n: num(&a["n"]), dom: [num(&a["dom"][0]), num(&a["dom"][1])] };
                for (i, u) in list(&inp["us"]).iter().enumerate() {
                    ck.f(&format!("arcTheta[{i}]"), arc_theta(&am, num(u)), &want["theta"][i]);
                }
                for (i, t) in list(&inp["ths"]).iter().enumerate() {
                    ck.f(&format!("arcParam[{i}]"), arc_param(&am, num(t)), &want["param"][i]);
                }
            }
            other => ck.fail(format!("unknown op {other}")),
        }
    }
    eprintln!("cases by op: {counts:?}");
    assert!(
        ck.fails.is_empty(),
        "{} mismatches, first {}:\n{}",
        ck.fails.len(),
        ck.fails.len().min(40),
        ck.fails.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}
