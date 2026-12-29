//! lib/walls (BimCraft 0.17.0): cut.js, draw.js, curve-fit.js and hold.js (draw/walls_cut.rs, walls_draw.rs, walls_curve_fit.rs,
//! walls_hold.rs). Every function on straight and curved walls, hostile numbers, refusals; hold.js with a mock host (centre lines and
//! faces, grid lines, dimensions between wall mid points, the real join solver for moves). Expected values come from the JavaScript,
//! recorded in data/walls_lib_oracle.json by:
//!   node tests/walls_lib_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::m::{self, V2};
use cc_bim::draw::wall_square::{Plan, SqWall, square_move};
use cc_bim::draw::walls_curve_fit as cf;
use cc_bim::draw::walls_cut::{self as cut, CutOpening, CutWall, WallsErr};
use cc_bim::draw::walls_draw::{self as dr, Path, Seg};
use cc_bim::draw::walls_hold::{self as hold, ChainDim, DimRes, HoldCtx, HoldWall, LineP};
use common_e::{close, f, load};
use serde_json::{Value as J, json};

fn num(v: &J) -> f64 {
    if v.is_null() {
        f64::NAN
    } else if v.as_str() == Some("inf") {
        f64::INFINITY
    } else {
        f(v)
    }
}
fn v2(v: &J) -> V2 {
    [num(&v[0]), num(&v[1])]
}
fn jn(x: f64) -> J {
    if x == f64::INFINITY {
        json!("inf")
    } else if x.is_finite() {
        json!(x)
    } else {
        J::Null
    }
}
fn jv(p: V2) -> J {
    json!([jn(p[0]), jn(p[1])])
}
fn ok(v: J) -> J {
    json!({ "ok": v })
}
fn err(e: &WallsErr) -> J {
    json!({ "threw": e.key, "hold": e.hold.clone().unwrap_or(J::Null), "r": e.r.map_or(J::Null, jn) })
}
fn res<T>(r: Result<T, WallsErr>, f: impl FnOnce(T) -> J) -> J {
    match r {
        Ok(v) => ok(f(v)),
        Err(e) => err(&e),
    }
}
fn flag(o: &J, k: &str) -> bool {
    o.get(k).is_some_and(hold::truthy)
}
fn cut_wall(w: &J) -> CutWall {
    CutWall {
        guid: w["guid"].as_str().unwrap_or("").into(),
        a: v2(&w["a"]),
        b: v2(&w["b"]),
        bulge: num(&w["bulge"]),
        t: num(&w["t"]),
        type_key: w.get("typeKey").and_then(|v| v.as_str()).map(String::from),
        join_off: (flag(&w["joinOff"], "a"), flag(&w["joinOff"], "b")),
    }
}
fn cut_json(c: &cut::Cut) -> J {
    json!({
        "parts": c.parts.iter().map(|p| json!({ "a": jv(p.a), "b": jv(p.b), "bulge": jn(p.bulge), "keep": p.keep, "joinOff": { "a": p.join_off.0, "b": p.join_off.1 } })).collect::<Vec<_>>(),
        "cut": [jn(c.cut[0]), jn(c.cut[1])],
    })
}
fn path(p: &J) -> Path {
    Path {
        points: p["points"].as_array().map(|a| a.iter().map(v2).collect()).unwrap_or_default(),
        bulges: p["bulges"].as_array().map(|a| a.iter().map(num).collect()).unwrap_or_default(),
        closed: flag(p, "closed"),
        smooth: flag(p, "smooth"),
    }
}
fn path_json(p: &Path) -> J {
    let mut o = json!({ "points": p.points.iter().map(|x| jv(*x)).collect::<Vec<_>>(), "bulges": p.bulges.iter().map(|x| jn(*x)).collect::<Vec<_>>(), "closed": p.closed });
    if p.smooth {
        o["smooth"] = json!(true);
    }
    o
}
fn seg_json(s: &Seg) -> J {
    json!({ "a": jv(s.a), "b": jv(s.b), "bulge": jn(s.bulge) })
}
/// The table a case names ("a" and "b" are the two pick-line sets).
fn table<'a>(tables: &'a J, name: &str) -> &'a J {
    match name {
        "a" => &tables["lines"],
        "b" => &tables["lines2"],
        n => &tables[n],
    }
}
fn lines(t: &J) -> Vec<Seg> {
    t.as_array()
        .map(|a| {
            a.iter()
                .map(|l| Seg { a: v2(&l["a"]), b: v2(&l["b"]), bulge: if l["bulge"].is_null() { 0.0 } else { num(&l["bulge"]) } })
                .collect()
        })
        .unwrap_or_default()
}
fn opt_f(v: &J, k: &str, d: f64) -> f64 {
    match v.get(k) {
        Some(x) if !x.is_null() => num(x),
        _ => d,
    }
}

// ---------------------------------------------------------------------------------------------------------------- hold.js host
#[derive(Clone)]
struct Tw(SqWall);
impl HoldWall for Tw {
    fn guid(&self) -> &str {
        &self.0.guid
    }
    fn a(&self) -> V2 {
        self.0.a
    }
    fn b(&self) -> V2 {
        self.0.b
    }
    fn with_ends(&self, a: V2, b: V2) -> Tw {
        Tw(SqWall { a, b, ..self.0.clone() })
    }
}
struct Mock {
    grids: Vec<(String, (V2, V2))>,
    dims: Vec<(String, [String; 2])>,
}
fn mid(w: &Tw) -> V2 {
    [(w.0.a[0] + w.0.b[0]) / 2.0, (w.0.a[1] + w.0.b[1]) / 2.0]
}
impl HoldCtx<Tw> for Mock {
    fn line_of(&mut self, w: &Tw, reference: &str) -> LineP {
        let l = m::dist(w.0.a, w.0.b);
        let u = [(w.0.b[0] - w.0.a[0]) / l, (w.0.b[1] - w.0.a[1]) / l];
        let off = match reference {
            "left" => w.0.t / 2.0,
            "right" => -w.0.t / 2.0,
            _ => 0.0,
        };
        LineP { p: [w.0.a[0] - u[1] * off, w.0.a[1] + u[0] * off], u }
    }
    fn grid(&mut self, tag: &str) -> Option<(V2, V2)> {
        self.grids.iter().find(|g| g.0 == tag).map(|g| g.1)
    }
    fn dim(&mut self, id: &str, walls: &[Tw]) -> Option<DimRes> {
        let d = self.dims.iter().find(|d| d.0 == id)?;
        let w0 = walls.iter().find(|x| x.0.guid == d.1[0])?;
        let w1 = walls.iter().find(|x| x.0.guid == d.1[1])?;
        let a = mid(w0);
        let m1 = mid(w1);
        let b = [m1[0], a[1]];
        let v = m::dist(a, b);
        if v < 0.001 { None } else { Some(DimRes { value: v, a, b, walls: d.1.clone() }) }
    }
    fn move_(&mut self, walls: &[Tw], guid: &str, d: f64) -> Result<Plan, WallsErr> {
        let rows: Vec<SqWall> = walls.iter().map(|w| w.0.clone()).collect();
        Ok(square_move(&rows, guid, d, None)?)
    }
}
fn sq_wall(w: &J) -> SqWall {
    SqWall {
        guid: w["guid"].as_str().unwrap_or("").into(),
        a: v2(&w["a"]),
        b: v2(&w["b"]),
        t: num(&w["t"]),
        bulge: num(&w["bulge"]),
        storey: w["storey"].as_f64(),
        joins: None,
        len: w["len"].as_f64(),
        ext_side: w["extSide"].as_str().unwrap_or("left").into(),
        join_off: None,
    }
}
fn scene(sc: &J) -> (Vec<Tw>, Mock) {
    let walls = sc["walls"].as_array().unwrap().iter().map(|w| Tw(sq_wall(w))).collect();
    let grids = sc["grids"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), (v2(&v[0]), v2(&v[1])))).collect();
    let dims = sc["dims"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), [v[0].as_str().unwrap().to_string(), v[1].as_str().unwrap().to_string()]))
        .collect();
    (walls, Mock { grids, dims })
}
fn plan_in(p: &J) -> Plan {
    let mut out = Plan::default();
    for e in p.as_array().unwrap() {
        out.set(e[0].as_str().unwrap(), cc_bim::draw::wall_square::Mv { a: v2(&e[1]["a"]), b: v2(&e[1]["b"]) });
    }
    out
}
fn plan_out(p: &Plan) -> J {
    J::Array(p.items.iter().map(|(g, mv)| json!([g, { "a": jv(mv.a), "b": jv(mv.b) }])).collect())
}
fn strs(v: &J) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}
fn line_p(v: &J) -> LineP {
    LineP { p: v2(&v["p"]), u: v2(&v["u"]) }
}
fn kind_of(s: &str) -> &'static str {
    ["wall", "end", "grid", "column", "opening"].into_iter().find(|k| *k == s).unwrap_or("?")
}
fn pf_json(p: hold::PairFollow) -> J {
    match p {
        hold::PairFollow::Follow(i) => json!({ "follow": i }),
        hold::PairFollow::Err(k) => json!({ "err": k }),
    }
}

#[test]
fn the_wall_library_agrees_with_the_javascript() {
    let d = load("walls_lib_oracle.json");
    let scenes = &d["scenes"];
    let tables = &d["tables"];
    let mut n = 0;
    for c in d["cases"].as_array().unwrap() {
        let (fun, a, want) = (c[0].as_str().unwrap(), &c[1], &c[2]);
        let got: J = match fun {
            "wallLength" => {
                let w = cut_wall(&a[0]);
                ok(jn(cut::wall_length(w.a, w.b, w.bulge)))
            }
            "splitAt" => {
                let w = cut_wall(&a[0]);
                let gap = opt_f(&a[2], "gap", 0.0);
                res(cut::split_at(&w, num(&a[1]), gap, flag(&a[2], "free")), |c| cut_json(&c))
            }
            "deleteSegment" => res(cut::delete_segment(&cut_wall(&a[0]), num(&a[1]), num(&a[2])), |c| cut_json(&c)),
            "station" => {
                let w = cut_wall(&a[0]);
                let s = cut::station(w.a, w.b, w.bulge, v2(&a[1]));
                ok(json!({ "s": jn(s.s), "off": jn(s.off) }))
            }
            "crossingAt" => ok(cut::crossing_at(&cut_wall(&a[0]), &cut_wall(&a[1])).map_or(J::Null, jn)),
            "canRejoin" => {
                let o = &a[2];
                ok(cut::can_rejoin(&cut_wall(&a[0]), &cut_wall(&a[1]), opt_f(o, "tol", 1.0), opt_f(o, "maxGap", 5000.0))
                    .map_or(J::Null, |r| json!({ "a": jv(r.a), "b": jv(r.b), "bulge": jn(r.bulge) })))
            }
            "openingsAfter" => {
                let ops: Vec<CutOpening> = a[0]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|o| CutOpening { guid: o["guid"].as_str().unwrap().into(), offset: num(&o["offset"]), width: num(&o["width"]) })
                    .collect();
                let r = cut::openings_after(&ops, [num(&a[1][0]), num(&a[1][1])]);
                ok(
                    json!({ "stay": r.stay, "move": r.moved.iter().map(|(g, o)| json!({ "guid": g, "offset": jn(*o) })).collect::<Vec<_>>(), "cut": r.cut }),
                )
            }
            "rectangle" => res(dr::rectangle(v2(&a[0]), v2(&a[1])), |p| path_json(&p)),
            "rotatedRectangle" => res(dr::rotated_rectangle(v2(&a[0]), v2(&a[1]), v2(&a[2])), |p| path_json(&p)),
            "polygon" => {
                let fit = a[3].get("fit").and_then(|v| v.as_str()).unwrap_or("inscribed");
                res(dr::polygon(v2(&a[0]), v2(&a[1]), num(&a[2]), fit, flag(&a[3], "level")), |p| path_json(&p))
            }
            "arcByCentre" => {
                let ccw = a[3].get("ccw").and_then(|v| v.as_bool());
                res(dr::arc_by_centre(v2(&a[0]), v2(&a[1]), v2(&a[2]), ccw), |p| path_json(&p))
            }
            "tangentArc" => res(dr::tangent_arc(v2(&a[0]), v2(&a[1]), v2(&a[2])), |p| path_json(&p)),
            "endTangent" => {
                let s = Seg { a: v2(&a[0]["a"]), b: v2(&a[0]["b"]), bulge: num(&a[0]["bulge"]) };
                ok(jv(dr::end_tangent(&s)))
            }
            "chainFrom" => {
                let ls = lines(table(tables, a[0].as_str().unwrap()));
                let tol = opt_f(&a[2], "tol", 1.0);
                let i = a[1].as_i64().unwrap();
                ok(if i < 0 {
                    J::Null
                } else {
                    dr::chain_from(&ls, i as usize, tol).map_or(J::Null, |c| json!({ "points": c.points.iter().map(|p| jv(*p)).collect::<Vec<_>>(), "bulges": c.bulges.iter().map(|x| jn(*x)).collect::<Vec<_>>(), "closed": c.closed, "lines": c.lines }))
                })
            }
            "lineAt" => ok(dr::line_at(&lines(table(tables, a[0].as_str().unwrap())), v2(&a[1]), num(&a[2])).map_or(J::Null, |i| json!(i))),
            "outlineAround" => {
                res(dr::outline_around(&lines(table(tables, a[0].as_str().unwrap())), v2(&a[1]), num(&a[2])), |p| path_json(&p))
            }
            "segsOf" => ok(J::Array(dr::segs_of(&path(&a[0])).iter().map(seg_json).collect())),
            "pathArea" => ok(jn(dr::path_area(&path(&a[0])))),
            "offsetPath" => {
                // a path given without `bulges` comes back without them (the JS spreads the input)
                res(dr::offset_path(&path(&a[0]), num(&a[1])), |p| {
                    let mut o = path_json(&p);
                    if a[0].get("bulges").is_none()
                        && let Some(m) = o.as_object_mut()
                    {
                        m.remove("bulges");
                    }
                    o
                })
            }
            "circleArcs" => res(cf::circle_arcs(v2(&a[0]), num(&a[1])), |p| path_json(&p)),
            "ellipseArcs" => {
                res(cf::ellipse_arcs(v2(&a[0]), num(&a[1]), num(&a[2]), num(&a[3]), opt_f(&a[4], "tol", 10.0)), |p| path_json(&p))
            }
            "curveArcs" => {
                let pts: Vec<V2> = a[0].as_array().unwrap().iter().map(v2).collect();
                res(cf::curve_arcs(&pts, flag(&a[1], "closed"), opt_f(&a[1], "tol", 10.0)), |p| path_json(&p))
            }
            "offsetSmooth" => {
                res(cf::offset_smooth(&path(&tables["smooth"][a[0].as_u64().unwrap() as usize]), num(&a[1])), |p| path_json(&p))
            }
            "tightest" => ok(jn(cf::tightest(&path(&tables["smooth"][a[0].as_u64().unwrap() as usize])))),
            "checkRadius" => {
                res(cf::check_radius(&path(&tables["smooth"][a[0].as_u64().unwrap() as usize]), num(&a[1])), |_| json!("same"))
            }
            "loopArea" => ok(jn(cf::loop_area(&path(&tables["smooth"][a[0].as_u64().unwrap() as usize])))),
            "keep" => {
                let (walls, mut ctx) = scene(&scenes[a[0].as_str().unwrap()]);
                let holds: Vec<J> = a[1].as_array().unwrap().clone();
                let passes = a.get(4).and_then(|v| v.as_u64()).map_or(12, |p| p as usize);
                res(hold::keep(&walls, &holds, &plan_in(&a[2]), &mut ctx, &strs(&a[3]), passes), |p| plan_out(&p))
            }
            "followGrid" => {
                let (walls, mut ctx) = scene(&scenes[a[0].as_str().unwrap()]);
                let holds: Vec<J> = a[1].as_array().unwrap().clone();
                res(hold::follow_grid(&walls, &holds, a[2].as_str().unwrap(), &mut ctx), |p| plan_out(&p))
            }
            "drop" => ok(J::Array(hold::drop_holds(a[0].as_array().unwrap(), &strs(&a[1])))),
            "holdsOf" => ok(J::Array(hold::holds_of(a[0].as_array().unwrap(), &strs(&a[1])))),
            "renameGrid" => ok(J::Array(hold::rename_grid(a[0].as_array().unwrap(), a[1].as_str().unwrap(), a[2].as_str().unwrap()))),
            "chainOf" => {
                let (walls, mut ctx) = scene(&scenes[a[0].as_str().unwrap()]);
                let list: Vec<ChainDim> = strs(&a[1]).into_iter().map(|id| ChainDim { r: ctx.dim(&id, &walls), id }).collect();
                ok(hold::chain_of(&list).map_or(J::Null, |(dims, walls)| json!({ "dims": dims, "walls": walls })))
            }
            "distanceTo" => ok(hold::distance_to(&line_p(&a[0]), &line_p(&a[1])).map_or(J::Null, jn)),
            "pairFollow" => {
                let k = [kind_of(a[0][0].as_str().unwrap()), kind_of(a[0][1].as_str().unwrap())];
                let pin = a.get(1).map_or([false, false], |p| [p[0].as_bool().unwrap_or(false), p[1].as_bool().unwrap_or(false)]);
                ok(pf_json(hold::pair_follow(k, pin)))
            }
            "pairCheck" => {
                let o = &a[0];
                let was = if o["was"].is_null() { None } else { Some([v2(&o["was"][0]), v2(&o["was"][1])]) };
                let r = hold::pair_check(
                    [v2(&o["now"][0]), v2(&o["now"][1])],
                    was,
                    v2(&o["dir"]),
                    num(&o["value"]),
                    o["follow"].as_u64().unwrap() as usize,
                    flag(o, "fixed"),
                );
                ok(match r {
                    hold::PairCheck::Kept => J::Null,
                    hold::PairCheck::Shift(s) => json!({ "shift": jv(s) }),
                    hold::PairCheck::Err(k) => json!({ "err": k }),
                })
            }
            other => panic!("unknown case {other}"),
        };
        close(&got, want, &format!("{fun} {}", serde_json::to_string(a).unwrap_or_default().chars().take(200).collect::<String>()));
        n += 1;
    }
    assert!(n > 2000, "cases run: {n}");
}
