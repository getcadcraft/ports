//! walk-drive-model.js (BimCraft 0.17.0) against the JavaScript. Expected values are recorded by the Node oracle in
//! data/fp22_b2_drive_oracle.json (the worlds the vehicle drives through are described in the file, both sides build the same one):
//!   node tests/fp22_b2_drive_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp22_b2_common;
use cc_bim::jsv::{jnum, num};
use cc_bim::walk_drive_model as wd;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp22_b2_drive_oracle.json");

fn opt(v: &J, k: &str) -> Option<f64> {
    v.get(k).filter(|x| !x.is_null()).map(|x| num(Some(x)))
}
fn state(v: &J) -> wd::State {
    wd::create_state(opt(v, "x"), opt(v, "z"), opt(v, "y"), opt(v, "yf"), opt(v, "h"), opt(v, "v"), opt(v, "steer"), opt(v, "turn"))
}
fn dims_in(v: &J) -> wd::Dims {
    let g = |k: &str| num(v.get(k));
    wd::Dims { l: g("L"), w: g("W"), h: g("H"), wb: g("wb"), wr: g("wr"), rear: g("rear"), front: g("front") }
}
fn dims_j(d: &wd::Dims) -> J {
    json!({ "L": jnum(d.l), "W": jnum(d.w), "H": jnum(d.h), "wb": jnum(d.wb), "wr": jnum(d.wr), "rear": jnum(d.rear), "front": jnum(d.front) })
}
fn v3(a: [f64; 3]) -> J {
    json!([jnum(a[0]), jnum(a[1]), jnum(a[2])])
}
fn v2(a: [f64; 2]) -> J {
    json!([jnum(a[0]), jnum(a[1])])
}
fn input(v: &J) -> wd::Input {
    let b = |k: &str| v.get(k).and_then(J::as_bool).unwrap_or(false);
    wd::Input { fwd: b("fwd"), back: b("back"), left: b("left"), right: b("right"), fast: b("fast"), brake: b("brake") }
}

struct Scene {
    boxes: Vec<[f64; 6]>,
    floors: Vec<(f64, f64, f64, f64, f64)>,
    people: Vec<[f64; 3]>,
}
fn scene(w: &J) -> Scene {
    let arr = |k: &str| w.get(k).and_then(J::as_array).cloned().unwrap_or_default();
    Scene {
        boxes: arr("boxes")
            .iter()
            .map(|b| {
                let mut o = [0.0; 6];
                for (i, s) in o.iter_mut().enumerate() {
                    *s = num(b.get(i));
                }
                o
            })
            .collect(),
        floors: arr("floors")
            .iter()
            .map(|f| (num(f.get("x0")), num(f.get("z0")), num(f.get("x1")), num(f.get("z1")), num(f.get("y"))))
            .collect(),
        people: arr("people").iter().map(|p| [num(p.get(0)), num(p.get(1)), num(p.get(2))]).collect(),
    }
}
impl wd::World for Scene {
    fn ray(&self, from: [f64; 3], dir: [f64; 3], far: f64) -> Option<f64> {
        let mut best: Option<f64> = None;
        for b in &self.boxes {
            let (mut t0, mut t1, mut ok) = (0.0_f64, far, true);
            for i in 0..3 {
                let (lo, hi) = (b[i], b[i + 3]);
                if dir[i].abs() < 1e-12 {
                    if from[i] < lo || from[i] > hi {
                        ok = false;
                        break;
                    }
                } else {
                    let mut a = (lo - from[i]) / dir[i];
                    let mut c = (hi - from[i]) / dir[i];
                    if a > c {
                        std::mem::swap(&mut a, &mut c);
                    }
                    t0 = t0.max(a);
                    t1 = t1.min(c);
                    if t0 > t1 {
                        ok = false;
                        break;
                    }
                }
            }
            if ok && best.is_none_or(|x| t0 < x) {
                best = Some(t0);
            }
        }
        best
    }
    fn floor(&self, x: f64, z: f64, from_y: f64) -> Option<f64> {
        let mut best: Option<f64> = None;
        for f in &self.floors {
            if x >= f.0 && x <= f.2 && z >= f.1 && z <= f.3 && f.4 <= from_y + 1e-9 && best.is_none_or(|b| f.4 > b) {
                best = Some(f.4);
            }
        }
        best
    }
    fn people(&self) -> Vec<[f64; 3]> {
        self.people.clone()
    }
}

fn run(f: &str, a: &[J], doc: &J) -> Option<Result<J, String>> {
    let g = |i: usize| a.get(i).cloned().unwrap_or(J::Null);
    let (a0, a1, a2) = (g(0), g(1), g(2));
    Some(Ok(match f {
        "dimsOf" => dims_j(&wd::dims_of(num(a0.get("L")), num(a0.get("W")), opt(&a0, "H"), opt(&a0, "wb"), opt(&a0, "wr"))),
        "createState" => state(&a0).to_json(),
        "forward" => v2(wd::forward(num(Some(&a0)))),
        "right" => v2(wd::right(num(Some(&a0)))),
        "pointOf" => {
            v3(wd::point_of(&state(&a0), &dims_in(&a1), num(Some(&a2)), num(a.get(3)), if g(4).is_null() { 0.0 } else { num(a.get(4)) }))
        }
        "vehicleGap" => jnum(wd::vehicle_gap(&state(&a0), &dims_in(&a1), num(Some(&a2)), num(a.get(3)))),
        "advance" => wd::advance(&state(&a0), &dims_in(&a1), num(Some(&a2))).to_json(),
        "driverSeat" => v3(wd::driver_seat(&state(&a0), &dims_in(&a1))),
        "step" => {
            let w = scene(doc["worlds"].get(a0.as_str()?)?);
            let d = wd::dims_of(4.4, 1.8, Some(1.5), None, None);
            let mut s = state(&a1);
            let mut out = Vec::new();
            for fr in a2.as_array()? {
                let why = wd::step(&mut s, &input(fr.get(0)?), num(fr.get(1)), &w, &d);
                out.push(json!({ "why": why.map_or(J::Null, |x| json!(x.word())), "s": s.to_json() }));
            }
            J::Array(out)
        }
        "exitSpot" => {
            let w = scene(doc["worlds"].get(a0.as_str()?)?);
            let d = wd::dims_of(4.4, 1.8, Some(1.5), None, None);
            let r = if a2.is_null() { 0.25 } else { num(Some(&a2)) };
            wd::exit_spot(&state(&a1), &d, &w, r).map_or(J::Null, |(p, side)| json!({ "point": v3(p), "side": jnum(side) }))
        }
        "keepTransform" => {
            let pl = doc["places"].get(a0.as_str()?)?;
            let m: Vec<Vec<f64>> = pl.get(0)?.as_array()?.iter().map(|r| (0..3).map(|i| num(r.get(i))).collect()).collect();
            let off = [num(pl[1].get(0)), num(pl[1].get(1)), num(pl[1].get(2))];
            let place = move |p: [f64; 3]| {
                let mut o = [0.0; 3];
                for (i, s) in o.iter_mut().enumerate() {
                    let r = &m[i];
                    *s = (r[0] * p[0] + r[1] * p[1] + r[2] * p[2]) / 1000.0 + off[i];
                }
                o
            };
            let k = wd::keep_transform(&state(&a1), &state(&a2), &place);
            let pts: Vec<J> = g(3).as_array()?.iter().map(|p| v2(k.pt([num(p.get(0)), num(p.get(1))]))).collect();
            json!({ "deg": jnum(k.deg), "centre": v2(k.centre), "dx": jnum(k.dx), "dy": jnum(k.dy), "dz": jnum(k.dz), "pts": pts })
        }
        "movedFrom" => J::Bool(wd::moved_from(&state(&a0), &state(&a1))),
        "poseBody" => wd::pose_body(a0.as_str()?, &state(&a1), if a2.is_null() { 0.0 } else { num(Some(&a2)) }),
        "readDr" => wd::read_dr(&a0).unwrap_or(J::Null),
        "drBody" => {
            let parked: Vec<J> = a0.get("parked").and_then(J::as_array).cloned().unwrap_or_default();
            wd::dr_body(opt(&a0, "k").unwrap_or(0.0), a0.get("driving").filter(|x| !x.is_null()), &parked)
        }
        _ => return None,
    }))
}

#[test]
fn walk_drive_model_matches_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 330, &run);
    assert!(bad.is_empty(), "{} failures, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}
