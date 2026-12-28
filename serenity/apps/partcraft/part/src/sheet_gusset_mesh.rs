//! sheet-mesh.js — `FEATURES.sheetgusset` (0.16 MW.1523, kept in 0.17): a gusset across a bend of the sheet, and the
//! helpers it is made of (`wallRun`, `gussetWalls`, `gussetWords`). The numbers of the gusset (`gussetPlaces`,
//! `gussetProblem`, `gussetTools`) are [`crate::sheet_gusset`].

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{self, Ctx, FR, Out, Tool};
use crate::sheet_form_words::form_words;
use crate::sheet_gusset::{self as sg, Gusset, GussetBend, GussetWall};
use crate::sheet_mesh::{ccw, clip_loops, edit, need_body, panel_local, slab, state_for_ctx};
use crate::sketch;
use crate::spline::P2;
use crate::vec::{self as v, V3};
use cc_manifold::{CrossSection, FillRule};
use serde_json::Value;

fn v3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

fn loops(x: Option<&Value>) -> Vec<Vec<P2>> {
    jv::arr(x)
        .iter()
        .map(|l| {
            jv::arr(Some(l))
                .iter()
                .map(|p| {
                    let a = jv::arr(Some(p));
                    [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
                })
                .collect()
        })
        .collect()
}

/// `wallRun(panel, p0, d)`: how far a wall runs from `p0` (the panel's coordinates) along the unit direction `d` before its
/// outline, a hole or a clip ends it.
pub fn wall_run(panel: &Value, p0: P2, d: P2) -> f64 {
    let mut wall = loops(panel.get("region"));
    for c in jv::arr(panel.get("clips")) {
        wall = clip_loops(&wall, jv::n(c, "na"), jv::n(c, "nb"), jv::n(c, "c"));
    }
    let q = [p0[0] + d[0] * 1e-4, p0[1] + d[1] * 1e-4];
    if !sketch::inside_loops(&wall, q) {
        return 0.0;
    }
    let mut best = f64::INFINITY;
    for lp in &wall {
        for i in 0..lp.len() {
            let a = lp[i];
            let b = lp[(i + 1) % lp.len()];
            let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
            let den = d[0] * ey - d[1] * ex;
            if den.abs() < 1e-12 {
                continue;
            }
            let (wx, wy) = (a[0] - q[0], a[1] - q[1]);
            let u = (wx * ey - wy * ex) / den;
            let vv = (wx * d[1] - wy * d[0]) / den;
            if u >= 0.0 && u < best && vv >= -1e-9 && vv <= 1.0 + 1e-9 {
                best = u;
            }
        }
    }
    if best == f64::INFINITY { 0.0 } else { best + 1e-4 }
}

/// One wall of a gusset's bend: the panel, where its edge runs and which way it leads off the bend.
pub struct Wall {
    pub panel: Value,
    pub from: Box<dyn Fn(f64) -> V3>,
    pub dir: V3,
    pub d: P2,
    pub len: f64,
    pub name: String,
}

/// `gussetWalls(ctx, st, bend, centres, width)`: a bend's two walls for a gusset across [s - w/2, s + w/2], or `None`
/// when the bend takes none.
pub fn gusset_walls(ctx: &Ctx, st: &Value, bend: &Value, centres: &[f64], width: f64) -> Option<Vec<Wall>> {
    let made = ctx.features().iter().find(|x| jv::strict_eq(x.get("id"), bend.get("fid")))?;
    let sec = bend.get("sec").unwrap_or(&Value::Null);
    if jv::truthy(bend.get("virtual")) || jv::truthy(sec.get("arc")) || sg::NO_GUSSET_BENDS.contains(&jv::s(made, "type")) {
        return None;
    }
    let pieces = jv::arr(st.get("pieces"));
    let parent = pieces.iter().find(|p| jv::strict_eq(p.get("id"), bend.get("parent")))?;
    let leg = pieces.iter().find(|p| jv::is_str(p.get("k"), "panel") && jv::strict_eq(p.get("parent"), bend.get("id")))?;
    if !jv::is_str(parent.get("k"), "panel") {
        return None;
    }
    let (o, e, u, vv) = (v3(sec.get("o")), v3(sec.get("e")), v3(sec.get("u")), v3(sec.get("v")));
    let th = jv::n(st, "t");
    let (r3, theta) = (jv::n(bend, "r3"), jv::n(bend, "theta"));
    let (sin, cos) = (js::sin(theta), js::cos(theta));
    let edge0 = move |s: f64| v::add(o, v::mul(e, s));
    let edge1 = move |s: f64| v::add(edge0(s), v::add(v::mul(u, r3 * sin), v::mul(vv, r3 * (1.0 - cos))));
    let _ = th;
    let (s0, s1) = (jv::n(bend, "s0"), jv::n(bend, "s1"));
    let defs: [(Value, Box<dyn Fn(f64) -> V3>, V3); 2] =
        [(parent.clone(), Box::new(edge0), v::mul(u, -1.0)), (leg.clone(), Box::new(edge1), v::add(v::mul(u, cos), v::mul(vv, sin)))];
    let mut out = Vec::new();
    for (panel, from, dir) in defs {
        let (px, py) = (v3(panel.get("x")), v3(panel.get("y")));
        let d = [v::dot(dir, px), v::dot(dir, py)];
        let mut len = f64::INFINITY;
        for c in centres {
            for x in [-width / 2.0, 0.0, width / 2.0] {
                // a place off the bend is refused by its own code, so it is measured at the nearest end
                let s = js::max(s0 + 1e-3, js::min(s1 - 1e-3, c + x));
                let l = panel_local(&panel, from(s));
                len = js::min(len, wall_run(&panel, [l[0], l[1]], d));
            }
        }
        let feat = ctx.features().iter().find(|x| jv::strict_eq(x.get("id"), panel.get("feat")));
        let fname = feat.map(|x| js::str_of(x.get("name"))).filter(|s| !s.is_empty());
        let name = fname.unwrap_or_else(|| js::str_of(made.get("name")));
        out.push(Wall { panel, from, dir, d, len, name });
    }
    Some(out)
}

/// `gussetWords(name, b)`: why a gusset cannot be made, in words.
pub fn gusset_words(name: &str, b: &Value) -> String {
    let n = |k: &str| F::N(js::fixed_num(jv::n(b, k), 3));
    let nm = || ("name", F::S(name.to_string()));
    match jv::s(b, "code") {
        "kind" => t("sheet.gusset.err.kind", &[nm()]),
        "angle" => t("sheet.gusset.err.angle", &[nm(), ("angle", n("angle"))]),
        "narrow" => t("sheet.gusset.err.narrow", &[nm(), ("min", n("min"))]),
        "short" => t("sheet.gusset.err.short", &[nm(), ("min", n("min"))]),
        "overlap" => t("sheet.gusset.err.overlap", &[nm(), ("step", n("step")), ("width", n("width"))]),
        "wide" => t("sheet.gusset.err.wide", &[nm(), ("len", n("len"))]),
        _ => t("sheet.gusset.err.long", &[nm(), ("wall", F::S(js::str_of(b.get("wall")))), ("max", n("max"))]),
    }
}

/// `FEATURES.sheetgusset`: gussets across a bend, each a hull added and a hull cut.
pub fn sheet_gusset(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    let st0 = state_for_ctx(ctx, f)?;
    let mut ed = edit(&st0, f);
    need_body(ctx)?;
    let name = js::str_of(f.get("name"));
    let fname = [("name", F::S(name.clone()))];
    let Some(bref) = f.get("bend").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
        return Err(t("sheet.gusset.err.pick", &fname));
    };
    let cut = bref.rfind('.').unwrap_or(0);
    let (fid, k) = (&bref[..cut], bref[cut + 1..].trim().parse::<f64>().unwrap_or(f64::NAN));
    let bend = jv::arr(ed.st.get("pieces"))
        .iter()
        .filter(|p| jv::is_str(p.get("k"), "bend") && jv::is_str(p.get("fid"), fid))
        .nth(if k >= 0.0 && k.fract() == 0.0 { js::usize_of(js::i64_of(k)) } else { usize::MAX })
        .cloned();
    let Some(bend) = bend else { return Err(t("sheet.gusset.err.gone", &fname)) };
    let th = jv::n(&st0, "t");
    let g = Gusset::from_json(f);
    let (s0, s1) = (jv::n(&bend, "s0"), jv::n(&bend, "s1"));
    let (r3, theta) = (jv::n(&bend, "r3"), jv::n(&bend, "theta"));
    let centres = sg::gusset_places(&g, s0, s1);
    let walls = gusset_walls(ctx, &st0, &bend, &centres, g.width);
    let gb = GussetBend {
        r3,
        theta,
        s0,
        s1,
        walls: walls.as_ref().map(|w| w.iter().map(|x| GussetWall { len: x.len, name: x.name.clone() }).collect()),
    };
    if let Some(bad) = sg::gusset_problem(&gb, &g, th) {
        return Err(gusset_words(&name, &bad));
    }
    let walls = walls.unwrap_or_default();
    let sec = bend.get("sec").unwrap_or(&Value::Null);
    let (e, u, vv, o) = (v3(sec.get("e")), v3(sec.get("u")), v3(sec.get("v")), v3(sec.get("o")));
    let x = v::cross(u, vv); // right-handed (the gusset is the same both ways along the bend)
    let tools = sg::gusset_tools(r3, theta, jv::n(&bend, "nseg"), &g, th);
    let tan = sg::tangent_at(r3, theta);
    let other = jv::arr(bend.get("forms")).iter().any(|o2| {
        let xs: Vec<f64> = jv::arr(o2.get("strip")).iter().map(|q| jv::as_num(jv::arr(Some(q)).first()).unwrap_or(f64::NAN)).collect();
        centres.iter().any(|c| js::min_of(xs.clone()) < c + g.width / 2.0 && js::max_of(xs.clone()) > c - g.width / 2.0)
    });
    if other {
        return Err(form_words("sheet.form.err.bend_other", &fname));
    }
    let mut adds: Vec<Tool> = Vec::new();
    let mut cuts: Vec<Tool> = Vec::new();
    let mut list: Vec<Value> = jv::arr(bend.get("gussets")).to_vec();
    let fid_own = jv::s(f, "id").to_string();
    let body = ctx.body.clone();
    for (i, c) in centres.iter().enumerate() {
        if list.iter().any(|q| (jv::n(q, "s") - c).abs() < (jv::n(q, "width") + g.width) / 2.0 + 1e-6) {
            return Err(t("sheet.gusset.err.other", &fname));
        }
        // the walls under it are whole: no hole, no cut, no other shape
        for w in &walls {
            let at = |s: f64, a: f64| -> P2 {
                let l = panel_local(&w.panel, v::add((w.from)(s), v::mul(w.dir, a)));
                [l[0], l[1]]
            };
            let lp = tools.shape.lp;
            let foot = ccw(&[at(c - g.width / 2.0, 0.0), at(c + g.width / 2.0, 0.0), at(c + g.width / 2.0, lp), at(c - g.width / 2.0, lp)]);
            let cs = CrossSection::new(&[foot], FillRule::Positive);
            let wall_err = || Err(t("sheet.gusset.err.wall", &[("name", F::S(name.clone())), ("wall", F::S(w.name.clone()))]));
            for o2 in jv::arr(w.panel.get("forms")) {
                let outline = loops(Some(&Value::Array(vec![o2.get("outline").cloned().unwrap_or(Value::Null)])));
                let other_cs = CrossSection::new(&[ccw(outline.first().map_or(&[][..], |l| l.as_slice()))], FillRule::Positive);
                if cs.intersect(&other_cs).area() > 1e-9 {
                    return wall_err();
                }
            }
            let slab_m = slab(ctx, &w.panel, &cs, 0.0, th);
            let kept = match &body {
                Some(b) => b.intersect(&slab_m).volume(),
                None => 0.0,
            };
            if kept < slab_m.volume() * (1.0 - 2e-4) {
                return wall_err();
            }
        }
        let mat = v::basis_matrix(x, u, vv, v::add(o, v::mul(e, *c)));
        let surfs = || Some(Value::Array(vec![kernel::surf_other(&format!("{fid_own}.form:{i}"))]));
        let add = ctx.t(kernel::xf(&tools.add, &mat));
        adds.push(Tool { m: add, op: "add".into(), surfs: surfs() });
        let cutm = ctx.t(kernel::xf(&tools.cut, &mat));
        cuts.push(Tool { m: cutm, op: "cut".into(), surfs: surfs() });
        let gname = if centres.len() > 1 { format!("{name} {}", i + 1) } else { name.clone() };
        list.push(jv::obj(vec![
            ("id", format!("{fid_own}.{i}").into()),
            ("fid", fid_own.clone().into()),
            ("name", gname.into()),
            ("s", jv::num(*c)),
            ("width", jv::num(g.width)),
            ("style", g.style.clone().into()),
            ("sinHalf", jv::num(js::sin(theta / 2.0))),
            ("H", jv::num(tools.shape.h)),
            ("edge", jv::num(tools.shape.edge)),
            ("lp", jv::num(if tan < g.reach { tools.shape.lp } else { 0.0 })),
        ]));
    }
    let bend_id = bend.get("id").cloned().unwrap_or(Value::Null);
    let pieces: Vec<Value> = jv::arr(ed.st.get("pieces"))
        .iter()
        .map(|p| {
            if jv::strict_eq(p.get("id"), Some(&bend_id)) {
                let mut q = p.clone();
                jv::set(&mut q, "gussets", Value::Array(list.clone()));
                q
            } else {
                p.clone()
            }
        })
        .collect();
    jv::set(&mut ed.st, "pieces", Value::Array(pieces));
    ctx.sheetmetal.set(&fid_own, ed.plain());
    adds.extend(cuts);
    Ok(Out {
        tools: Some(adds),
        warning: None,
        info: Some(jv::obj(vec![("gussets", jv::unum(centres.len())), ("added", jv::num(tools.shape.added))])),
        ..Out::default()
    })
}
