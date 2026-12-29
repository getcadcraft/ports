//! placed-rc.js of DetailCraft 0.17.0 — which dapped ends and corbels stand on which concrete member (MW.1506), and what the member's problem list says about
//! them. No DOM. The geometry is `rc::placed`; the records and their checks are `dapped` and `corbel`.
//!
//!   `placed_of(state)` → id of an element → `{ daps: [{ end, rec }], corbels: [{ face, z, rec }] }`, the records with the member's sizes in
//!   `placed_checks(items, placed, db)` → the seats `[{ beam, dap, column, corbel, seat }]`; adds checks to the items
//!   `nibs_over(state, placed, column, corbel)` → the column faces a dapped end's nib is over, nearest first

use crate::js::{hypot, max, round, to_number, truthy};
use crate::rc::elements::{beam_frame, column_frame};
use crate::rc::placed::{face_frame, hosted, seat_of};
use crate::rc::v3::{V3, dot, sub};
use serde_json::{Map, Value, json};

fn num(v: Option<&Value>) -> f64 {
    v.map_or(f64::NAN, to_number)
}
fn fnum(v: &Value, k: &str) -> f64 {
    num(v.get(k))
}
fn p3(v: Option<&Value>) -> V3 {
    let g = |i: usize| v.and_then(|a| a.get(i)).map_or(f64::NAN, to_number);
    [g(0), g(1), g(2)]
}
fn text<'a>(v: Option<&'a Value>) -> &'a str {
    v.and_then(Value::as_str).unwrap_or("")
}
fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// `placedOf(state)`: the dapped ends (on a beam, one per end) and the corbels (on a column) the model's records name, each with the member's sizes
/// put in (`hosted`).
pub fn placed_of(state: &Value) -> Map<String, Value> {
    let mut map: Map<String, Value> = Map::new();
    let els: Vec<&Value> = state.get("rc").map(|rc| list(rc, "elements").iter().collect()).unwrap_or_default();
    let find = |id: &str| els.iter().copied().find(|e| text(e.get("id")) == id);
    for r in list(state, "dappedEnds") {
        let Some(host) = r.get("host").filter(|h| truthy(Some(*h))) else { continue };
        let Some(el) = find(text(host.get("el"))) else { continue };
        if text(el.get("kind")) != "beam" {
            continue;
        }
        let id = text(el.get("id")).to_string();
        let slot = map.entry(id).or_insert_with(|| json!({ "daps": [], "corbels": [] }));
        let end = host.get("end").cloned().unwrap_or(Value::Null);
        if list(slot, "daps").iter().any(|d| d.get("end") == Some(&end)) {
            continue;
        }
        if let Some(a) = slot.get_mut("daps").and_then(Value::as_array_mut) {
            a.push(json!({ "end": end, "rec": hosted(r, el, "dap") }));
        }
    }
    for r in list(state, "corbels") {
        let Some(host) = r.get("host").filter(|h| truthy(Some(*h))) else { continue };
        let Some(el) = find(text(host.get("el"))) else { continue };
        if text(el.get("kind")) != "column" {
            continue;
        }
        let id = text(el.get("id")).to_string();
        let slot = map.entry(id).or_insert_with(|| json!({ "daps": [], "corbels": [] }));
        if let Some(a) = slot.get_mut("corbels").and_then(Value::as_array_mut) {
            a.push(json!({ "face": host.get("face").cloned().unwrap_or(Value::Null), "z": host.get("z").cloned().unwrap_or(Value::Null), "rec": hosted(r, el, "corbel") }));
        }
    }
    map
}

/// `nibsOver(state, placed, column, corbel, frames)`: the column faces a dapped end's nib is over, nearest first: where a corbel would take it.
/// → `[{ face, z, off }]`
pub fn nibs_over(state: &Value, placed: &Map<String, Value>, column: &Value, corbel: &Value) -> Vec<Value> {
    let mut out: Vec<(f64, Value)> = Vec::new();
    let g = column_frame(column);
    let (bl, bb) = (fnum(corbel, "bl"), fnum(corbel, "bb"));
    let (z0, z1) = (fnum(column, "z0"), fnum(column, "z1"));
    for beam in state.get("rc").map(|rc| list(rc, "elements")).unwrap_or(&[]) {
        let Some(p) = placed.get(text(beam.get("id"))) else { continue };
        let f = beam_frame(beam);
        for d in list(p, "daps") {
            for face in 0..4 {
                let c = json!({ "face": face, "z": 0, "rec": corbel });
                let s = seat_of(beam, &f, d, column, &g, &c);
                if s.along.abs() <= bl / 2.0 + 1.0 && s.across.abs() <= bb / 2.0 && s.dz > z0 && s.dz <= z1 + 1.0 {
                    out.push((s.along.abs(), json!({ "face": face, "z": s.dz, "off": s.along.abs() })));
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out.into_iter().map(|(_, v)| v).collect()
}

fn fail(id: &str, code: &str, vars: Value, severity: &str) -> Value {
    json!({ "id": id, "code": code, "clause": "", "status": "fail", "severity": severity, "vars": vars })
}

/// A straight piece of a bar group.
struct Seg {
    a: V3,
    b: V3,
    db: f64,
}
/// `straight(groups, bars, filter)`: member bars as `[{ a, b, db, role }]`.
fn straight(groups: &[Value], db_of: &dyn Fn(&str) -> f64, filter: &dyn Fn(&str) -> bool) -> Vec<Seg> {
    let mut out = Vec::new();
    for g in groups {
        if !filter(text(g.get("role"))) {
            continue;
        }
        let db = db_of(text(g.get("bar")));
        for pts in list(g, "polys") {
            let p = pts.as_array().map_or(&[][..], Vec::as_slice);
            for i in 1..p.len() {
                out.push(Seg { a: p3(p.get(i - 1)), b: p3(p.get(i)), db });
            }
        }
    }
    out
}
fn vlen(v: V3) -> f64 {
    hypot(hypot(v[0], v[1]), v[2])
}

/// `placedChecks(items, placed, bars, frames)`: adds the checks of the placed details to the items (`{ el, res, checks }`) and gives the seats.
/// `db_of(name)` is the diameter of a bar of the table.
pub fn placed_checks(items: &mut [Value], placed: &Map<String, Value>, db_of: &dyn Fn(&str) -> f64) -> Vec<Value> {
    let mut seats: Vec<Value> = Vec::new();
    for it in items.iter_mut() {
        let el = it.get("el").cloned().unwrap_or(Value::Null);
        let Some(p) = placed.get(text(el.get("id"))) else { continue };
        let groups: Vec<Value> = it.get("res").map(|r| list(r, "groups").to_vec()).unwrap_or_default();
        let mut add: Vec<Value> = Vec::new();
        for d in list(p, "daps") {
            let rec = d.get("rec").unwrap_or(&Value::Null);
            let n = crate::dapped::clean_dapped(rec)
                .and_then(|c| crate::dapped::check_dapped(&c).ok())
                .map_or(0, |b| b.checks.iter().chain(b.limits.iter()).filter(|c| c.status == "fail").count());
            if n > 0 {
                let mut c = fail(&format!("dap:{}", text(rec.get("id"))), "dap-check", json!({ "name": rec.get("name"), "n": n }), "error");
                if let Some(m) = c.as_object_mut() {
                    m.insert("tab".into(), json!("dapped"));
                    m.insert("rec".into(), rec.get("id").cloned().unwrap_or(Value::Null));
                }
                add.push(c);
            }
        }
        for c in list(p, "corbels") {
            let rec = c.get("rec").unwrap_or(&Value::Null);
            let checked = crate::corbel::check_corbel(rec);
            let n = list(&checked, "checks").iter().filter(|x| text(x.get("status")) == "fail").count();
            if n > 0 {
                let mut c =
                    fail(&format!("corbel:{}", text(rec.get("id"))), "corbel-check", json!({ "name": rec.get("name"), "n": n }), "error");
                if let Some(m) = c.as_object_mut() {
                    m.insert("tab".into(), json!("corbel"));
                    m.insert("rec".into(), rec.get("id").cloned().unwrap_or(Value::Null));
                }
                add.push(c);
            }
        }
        // the placed bars against the member's own: parallel bars closer than allowed are listed, not moved
        let mine: Vec<Value> =
            groups.iter().filter(|g| text(g.get("role")).starts_with("dap-") || text(g.get("role")).starts_with("cb-")).cloned().collect();
        let kind = text(el.get("kind"));
        if kind == "beam" && !list(p, "daps").is_empty() {
            let f = beam_frame(&el);
            let (ea, ex, ey, ez) = (p3(el.get("a")), p3(f.get("ex")), p3(f.get("ey")), p3(f.get("ez")));
            let yz = |q: V3| [dot(sub(q, ea), ey), dot(sub(q, ea), ez)];
            let along = |s: &Seg| {
                let v = sub(s.b, s.a);
                dot(v, ex).abs() > 0.99 * vlen(v)
            };
            let own: Vec<Seg> = straight(&groups, db_of, &|r| r.starts_with("top") || r.starts_with("bot") || r.starts_with("skin"))
                .into_iter()
                .filter(|s| along(s))
                .collect();
            let mut hits = 0;
            for s in straight(&mine, db_of, &|r| r == "dap-nib").into_iter().filter(|s| along(s)) {
                let [y, z] = yz(s.a);
                let mut xs = [dot(sub(s.a, ea), ex), dot(sub(s.b, ea), ex)];
                xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let hit = own.iter().any(|o| {
                    let [oy, oz] = yz(o.a);
                    let mut ox = [dot(sub(o.a, ea), ex), dot(sub(o.b, ea), ex)];
                    ox.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    ox[0] < xs[1] && xs[0] < ox[1] && hypot(oy - y, oz - z) < (s.db + o.db) / 2.0 - 1.0
                });
                if hit {
                    hits += 1;
                }
            }
            if hits > 0 {
                add.push(fail("placed-hit", "placed-hit", json!({ "n": hits }), "warning"));
            }
            for d in list(p, "daps") {
                let rec = d.get("rec").unwrap_or(&Value::Null);
                let db = db_of(text(rec.get("nibBar")));
                let n = fnum(rec, "nibN");
                let sdb = db_of(text(el.get("stir").and_then(|s| s.get("bar"))));
                let clear =
                    if n > 1.0 { (fnum(&el, "w") - 2.0 * fnum(&el, "cover") - 2.0 * sdb - n * db) / (n - 1.0) } else { f64::INFINITY };
                if clear < max(25.0, db) {
                    add.push(fail(
                        &format!("placed-clear:{}", text(rec.get("id"))),
                        "placed-clear",
                        json!({ "name": rec.get("name"), "found": round(clear), "min": round(max(25.0, db)) }),
                        "warning",
                    ));
                }
            }
        } else if kind == "column" && !list(p, "corbels").is_empty() {
            let own = straight(&groups, db_of, &|r| r == "long");
            let g = column_frame(&el);
            for c in list(p, "corbels") {
                let rec = c.get("rec").unwrap_or(&Value::Null);
                let f = face_frame(&el, num(c.get("face")), &g);
                let s = |q: V3| dot(sub(q, f.o), f.s);
                let main_bar = text(rec.get("mainBar"));
                let db = db_of(main_bar);
                let want = f.half + max(fnum(rec, "proj") - fnum(rec, "cover") - db / 2.0, 0.0);
                let main: Vec<V3> = mine
                    .iter()
                    .filter(|g| text(g.get("role")) == "cb-main" && text(g.get("bar")) == main_bar)
                    .flat_map(|g| list(g, "polys").iter())
                    .filter_map(|pts| pts.get(0).map(|q| p3(Some(q))))
                    .filter(|q0| (dot(sub(*q0, f.o), f.n) - want).abs() < 1.0)
                    .collect();
                let hits = main.iter().filter(|q0| own.iter().any(|o| (s(o.a) - s(**q0)).abs() < (db + o.db) / 2.0 - 1.0)).count();
                if hits > 0 {
                    add.push(fail(&format!("placed-hit:{}", text(rec.get("id"))), "placed-hit", json!({ "n": hits }), "warning"));
                }
                let n = fnum(rec, "mainN");
                let clear = if n > 1.0 && main.len() > 1 {
                    let (first, last) = (main.first().copied().unwrap_or([f64::NAN; 3]), main.last().copied().unwrap_or([f64::NAN; 3]));
                    ((s(last) - s(first)).abs() - (main.len() - 1) as f64 * db) / (main.len() - 1) as f64
                } else {
                    f64::INFINITY
                };
                if clear < max(25.0, db) {
                    add.push(fail(
                        &format!("placed-clear:{}", text(rec.get("id"))),
                        "placed-clear",
                        json!({ "name": rec.get("name"), "found": round(clear), "min": round(max(25.0, db)) }),
                        "warning",
                    ));
                }
            }
        }
        if let Some(a) = it.get_mut("checks").and_then(Value::as_array_mut) {
            a.extend(add);
        }
    }
    // seats: a dapped end lying on a corbel's pad
    let mut more: Vec<(usize, Value)> = Vec::new();
    for beam in items.iter() {
        let bel = beam.get("el").unwrap_or(&Value::Null);
        let Some(bp) = placed.get(text(bel.get("id"))) else { continue };
        let bf = beam_frame(bel);
        for d in list(bp, "daps") {
            for (ci, col) in items.iter().enumerate() {
                let cel = col.get("el").unwrap_or(&Value::Null);
                let Some(cp) = placed.get(text(cel.get("id"))) else { continue };
                let g = column_frame(cel);
                for c in list(cp, "corbels") {
                    let seat = seat_of(bel, &bf, d, cel, &g, c);
                    if !seat.tied {
                        continue;
                    }
                    let (drec, crec) = (d.get("rec").unwrap_or(&Value::Null), c.get("rec").unwrap_or(&Value::Null));
                    seats.push(json!({
                        "beam": bel.get("id"), "dap": drec.get("id"), "column": cel.get("id"), "corbel": crec.get("id"),
                        "seat": { "tied": seat.tied, "along": seat.along, "across": seat.across, "dz": seat.dz, "overhang": seat.overhang, "narrow": seat.narrow, "at": seat.at },
                    }));
                    let cid = text(crec.get("id"));
                    if seat.narrow {
                        more.push((
                            ci,
                            fail(
                                &format!("seat-width:{cid}"),
                                "seat-width",
                                json!({ "bw": round(fnum(bel, "w")), "bb": round(fnum(crec, "bb")) }),
                                "warning",
                            ),
                        ));
                    }
                    if seat.overhang > 0.5 {
                        more.push((ci, fail(&format!("seat-over:{cid}"), "seat-over", json!({ "over": round(seat.overhang) }), "warning")));
                    }
                }
            }
        }
    }
    for (i, c) in more {
        if let Some(a) = items.get_mut(i).and_then(|it| it.get_mut("checks")).and_then(Value::as_array_mut) {
            a.push(c);
        }
    }
    seats
}
