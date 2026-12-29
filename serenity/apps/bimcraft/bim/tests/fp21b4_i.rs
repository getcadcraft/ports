// Oracle test for res_seat (the pure part of res-seat.js). The expected values come from the JavaScript (BimCraft 0.17.0), recorded in
// data/fp21b4_i_oracle.json by:
//   node tests/fp21b4_i_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use cc_bim::jsv::{jnum, num, sval, truthy};
use cc_bim::res_seat as s;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp21b4_i_oracle.json");

fn v2(v: &J) -> [f64; 2] {
    [num(v.get(0)), num(v.get(1))]
}
fn v3(v: &J) -> [f64; 3] {
    [num(v.get(0)), num(v.get(1)), num(v.get(2))]
}
fn nums(v: &J) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| num(Some(x))).collect()).unwrap_or_default()
}
fn wall(v: &J) -> s::Wall {
    s::Wall { guid: sval(v.get("guid")), a: v2(&v["a"]), b: v2(&v["b"]), t: num(v.get("t")) }
}
fn run(v: &J) -> s::Run {
    s::Run {
        kind: sval(v.get("kind")),
        storey: sval(v.get("storey")),
        points: v["points"].as_array().map(|a| a.iter().map(v3).collect()).unwrap_or_default(),
        slope: num(v.get("slope")),
        ends: [truthy(v["ends"].get(0)), truthy(v["ends"].get(1))],
        half: num(v.get("half")),
    }
}
fn ports(v: &J) -> Vec<(String, [f64; 3])> {
    v.as_array().map(|a| a.iter().map(|p| (sval(p.get("storey")), v3(&p["p"]))).collect()).unwrap_or_default()
}
fn pj3(p: &[f64; 3]) -> J {
    json!([jnum(p[0]), jnum(p[1]), jnum(p[2])])
}
fn next_json(n: Option<s::Next>) -> J {
    n.map_or(J::Null, |m| J::Array(m.iter().map(|(i, pts)| json!([i, pts.iter().map(pj3).collect::<Vec<_>>()])).collect()))
}

fn f(name: &str, a: &[J]) -> Option<J> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(J::Null);
    Some(match name {
        "clamp" => jnum(s::clamp(a.first(), num(a.get(1)), num(a.get(2)), num(a.get(3)))),
        "okWall" => json!(s::ok_wall(&arg(0)).is_some()),
        "ITEM_KIND" => json!(s::item_kind(&sval(a.first()))),
        "eqKind" => json!(s::eq_kind(&sval(a.first()))),
        "planLen" => jnum(s::plan_len(&arg(0).as_array().map(|p| p.iter().map(v3).collect::<Vec<_>>()).unwrap_or_default())),
        "isRiser" => json!(s::is_riser(&run(&arg(0)))),
        "straight" => s::straight(&run(&arg(0)))
            .map_or(J::Null, |g| json!({ "A": pj3(&g.a), "B": pj3(&g.b), "L": jnum(g.l), "u": [jnum(g.u[0]), jnum(g.u[1])] })),
        "seatSpot" => {
            let walls: Vec<s::Wall> = arg(0).as_array().map(|w| w.iter().map(wall).collect()).unwrap_or_default();
            let sh = arg(1);
            let shape = s::Shape {
                at: v2(&sh["at"]),
                rot: num(sh.get("rot")),
                bx: [num(sh["box"].get(0)), num(sh["box"].get(1)), num(sh["box"].get(2)), num(sh["box"].get(3))],
                back: if sh["back"].is_null() { None } else { Some(num(sh.get("back"))) },
            };
            let o = arg(2);
            s::seat_spot(&walls, &shape, num(o.get("reach")), num(o.get("gap")))
                .map_or(J::Null, |p| json!({ "at": [jnum(p.at[0]), jnum(p.at[1])], "rot": jnum(p.rot), "wall": p.wall, "side": jnum(p.side), "along": jnum(p.along), "dist": jnum(p.dist), "turn": jnum(p.turn) }))
        }
        "runLine" => {
            let walls: Vec<s::Wall> = arg(0).as_array().map(|w| w.iter().map(wall).collect()).unwrap_or_default();
            let o = arg(2);
            match s::run_line(&walls, &run(&arg(1)), num(o.get("reach")), num(o.get("clearance"))) {
                s::RunLine::Why(w) => json!({ "why": w }),
                s::RunLine::Line { side, wall, off, u, o } => {
                    json!({ "side": jnum(side), "wall": wall, "off": jnum(off), "u": [jnum(u[0]), jnum(u[1])], "o": [jnum(o[0]), jnum(o[1])] })
                }
            }
        }
        "crossing" => {
            s::crossing(v2(&arg(0)), v2(&arg(1)), &nums(&arg(2)), &nums(&arg(3))).map_or(J::Null, |p| json!([jnum(p[0]), jnum(p[1])]))
        }
        "onLeg" => json!(s::on_leg(&nums(&arg(0)), &nums(&arg(1)), &nums(&arg(2)), truthy(a.get(3)), num(a.get(4)))),
        "same" => json!(s::same(&nums(&arg(0)), &nums(&arg(1)), truthy(a.get(2)))),
        "follows" => {
            let set: Vec<s::Run> = arg(0).as_array().map(|r| r.iter().map(run).collect()).unwrap_or_default();
            let l = arg(2);
            let line = s::Line { o: v2(&l["o"]), u: v2(&l["u"]) };
            next_json(s::follows(&set, num(a.get(1)) as usize, &line, &ports(&arg(3))))
        }
        "followsRiser" => {
            let set: Vec<s::Run> = arg(0).as_array().map(|r| r.iter().map(run).collect()).unwrap_or_default();
            next_json(s::follows_riser(&set, num(a.get(1)) as usize, v2(&arg(2)), &ports(&arg(3))))
        }
        _ => return None,
    })
}

#[test]
fn matches_the_javascript() {
    let bad = fp19f_common::check(DOC, &f);
    assert!(
        bad.is_empty(),
        "{} of the cases differ:\n{}",
        bad.len(),
        bad.iter().take(10).map(|s| s.chars().take(600).collect::<String>()).collect::<Vec<_>>().join("\n")
    );
}
