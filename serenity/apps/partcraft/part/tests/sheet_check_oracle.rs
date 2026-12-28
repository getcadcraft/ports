//! The pure helpers of sheet-check.js and sheet-flat.js (`mergeLines`, `arcPoints`) of PartCraft 0.17.0 against the JS:
//! `tests/asm_sheet_check_oracle.mjs` ran them under node and saved every answer in `tests/data/sheet_check_oracle.json`;
//! each case is replayed here and compared, numbers at 1e-9 (relative).

mod fp19b;

use cc_part::jv;
use cc_part::sheet_check as sc;
use cc_part::spline::P2;
use fp19b::replay;
use serde_json::Value;

const DATA: &str = include_str!("data/sheet_check_oracle.json");

fn p2(v: Option<&Value>) -> P2 {
    let a = jv::arr(v);
    [0, 1].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
}
fn segs(v: Option<&Value>) -> Vec<sc::FlatSeg> {
    jv::arr(v).iter().map(sc::FlatSeg::from_json).collect()
}
fn bx(v: Option<&Value>) -> [f64; 4] {
    let b = v.unwrap_or(&Value::Null);
    [jv::n(b, "x0"), jv::n(b, "x1"), jv::n(b, "y0"), jv::n(b, "y1")]
}
fn hole_json(h: &sc::Hole) -> Value {
    match h.circle {
        Some((c, r)) => jv::obj(vec![("circle", jv::obj(vec![("c", jv::pt2(c)), ("r", jv::num(r))])), ("box", box_json(&h.bx))]),
        None => jv::obj(vec![
            ("edges", Value::Array(h.edges.iter().map(|e| Value::Array(vec![jv::pt2(e[0]), jv::pt2(e[1])])).collect())),
            ("box", box_json(&h.bx)),
        ]),
    }
}
fn box_json(b: &[f64; 4]) -> Value {
    jv::obj(vec![("x0", jv::num(b[0])), ("x1", jv::num(b[1])), ("y0", jv::num(b[2])), ("y1", jv::num(b[3]))])
}
fn results(res: &Value) -> impl Fn(&str) -> Option<(String, String)> + '_ {
    move |id| res.get(id).map(|r| (jv::s(r, "status").to_string(), jv::s(r, "message").to_string()))
}

fn run(fname: &str, i: &Value) -> Option<Value> {
    Some(match fname {
        "up4" => jv::num(sc::up4(jv::n(i, "x"))),
        "segDist" => jv::num(sc::seg_dist(p2(i.get("p")), p2(i.get("a")), p2(i.get("b")))),
        "segSegDist" => jv::num(sc::seg_seg_dist(p2(i.get("a")), p2(i.get("b")), p2(i.get("c")), p2(i.get("d")))),
        "wideAt" => jv::num(sc::wide_at(&jv::arr(i.get("loop")).iter().map(|p| p2(Some(p))).collect::<Vec<_>>())),
        "mergeLines" => Value::Array(sc::merge_lines(&segs(i.get("segs")), jv::n(i, "tol")).iter().map(sc::FlatSeg::to_json).collect()),
        "arcPoints" => {
            let s = sc::FlatSeg::from_json(i.get("s")?);
            Value::Array(sc::arc_points(&s, jv::as_num(i.get("n"))? as usize).iter().map(|p| jv::pt2(*p)).collect())
        }
        "holesOf" => Value::Array(sc::holes_of(&segs(i.get("segs")), bx(i.get("box"))).iter().map(hole_json).collect()),
        "holeDistance" => {
            let holes = sc::holes_of(&segs(i.get("segs")), bx(i.get("box")));
            let h = holes.get(jv::n(i, "i") as usize)?;
            jv::num(sc::hole_distance(h, p2(i.get("a")), p2(i.get("b"))))
        }
        "panelsOf" => Value::Array(sc::panels_of(i.get("state")?).iter().map(|p| p.get("id").cloned().unwrap_or(Value::Null)).collect()),
        "pieceById" => sc::piece_by_id(i.get("state")?, i.get("id")?).and_then(|p| p.get("id").cloned()).unwrap_or(Value::Null),
        "foldedAt" => sc::folded_at(i.get("state")?, p2(i.get("pt"))).map_or(Value::Null, jv::pt3),
        "featureSpot" => sc::feature_spot(i.get("state")?, i.get("id")?)
            .map_or(Value::Null, |s| jv::obj(vec![("point", jv::pt3(s.point)), ("flat", Value::Null), ("radius", jv::num(s.radius))])),
        "wallClashes" => Value::Array(
            sc::wall_clashes(i.get("state")?, i.get("part")?)
                .into_iter()
                .map(|c| jv::obj(vec![("a", c.a), ("b", c.b), ("at", jv::pt3(c.at))]))
                .collect(),
        ),
        "hasSheetP" => sc::has_sheet(i.get("part")?).into(),
        "closesOnItself" => sc::closes_on_itself(i.get("part")?, &results(i.get("res")?)).into(),
        "closesOnItselfNull" => sc::closes_on_itself(i.get("part")?, &|_| None).into(),
        "failWhy" => sc::fail_why(i.get("part")?, &results(i.get("res")?)).into(),
        "failWhyNull" => sc::fail_why(i.get("part")?, &|_| None).into(),
        _ => return None,
    })
}

#[test]
fn sheet_check_helpers_match_the_js() {
    let (seen, bad) = replay(DATA, &run);
    assert!(bad.is_empty(), "{} of {seen} cases differ, first: {:?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
    assert!(seen > 200, "only {seen} cases");
}
