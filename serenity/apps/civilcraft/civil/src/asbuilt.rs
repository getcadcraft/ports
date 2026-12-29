//! asbuilt.js (0.17.0): as-built check: surveyed points against design, with the tolerances typed. It lists differences against
//! those tolerances; it certifies nothing. Signs, the same everywhere: level difference = surveyed - design (+ = the point is
//! higher than design); offset = right of the line is + (looking up station, or downstream along a pipe).
//!
//! A point is never passed unless every difference that applies to it was worked out and is inside its tolerance. A difference
//! exactly on its tolerance passes. Points are `{ n, x, y, z? }` as JSON; the pipe network is the project's `{ structures, pipes }`.
//!
//! Not here: `asBuiltSheets` (the PDF table pages): they stand on `plot.js` (paper sizes, margins), which is not in the crate.

use crate::alignment::Alignment;
use crate::i18n::{F, t};
use crate::js::{self, to_fixed};
use serde_json::{Map, Value, json};

const EPS: f64 = 1e-9;

fn fin(v: Option<f64>) -> Option<f64> {
    v.filter(|x| x.is_finite())
}
fn over(d: f64, tol: f64) -> bool {
    d.abs() > tol + EPS
}
fn num(v: Option<&Value>) -> f64 {
    js::number(v)
}
fn opt(v: Option<f64>) -> Value {
    v.map_or(Value::Null, js::jnum)
}

/// One checked point.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub n: Value,
    pub x: f64,
    pub y: f64,
    pub z: Option<f64>,
    pub design: Option<f64>,
    pub dz: Option<f64>,
    pub off: Option<f64>,
    /// `Some` where the row carries a station (null inside when it was not found)
    pub sta: Option<Option<f64>>,
    pub pipe: Option<Value>,
    pub pipe_name: Option<Value>,
    pub at: Option<f64>,
    /// drainage rows: 'up' | 'dn' | none
    pub end: Option<Option<&'static str>>,
    /// 'pass' | 'fail' | 'none'
    pub status: &'static str,
    pub fails: Vec<&'static str>,
    pub why: Option<&'static str>,
}
impl Row {
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("n".into(), self.n.clone());
        m.insert("x".into(), js::jnum(self.x));
        m.insert("y".into(), js::jnum(self.y));
        m.insert("z".into(), opt(self.z));
        m.insert("design".into(), opt(self.design));
        m.insert("dz".into(), opt(self.dz));
        m.insert("off".into(), opt(self.off));
        if let Some(s) = self.sta {
            m.insert("sta".into(), opt(s));
        }
        if let Some(p) = &self.pipe {
            m.insert("pipe".into(), p.clone());
        }
        if let Some(p) = &self.pipe_name {
            m.insert("pipeName".into(), p.clone());
        }
        if let Some(a) = self.at {
            m.insert("at".into(), js::jnum(a));
        }
        if let Some(e) = self.end {
            m.insert("end".into(), e.map_or(Value::Null, |e| json!(e)));
        }
        m.insert("status".into(), json!(self.status));
        m.insert("fails".into(), json!(self.fails));
        m.insert("why".into(), self.why.map_or(Value::Null, |w| json!(w)));
        Value::Object(m)
    }
}
/// The pass, fail and none counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sum {
    pub total: usize,
    pub pass: usize,
    pub fail: usize,
    pub none: usize,
}
impl Sum {
    pub fn to_value(self) -> Value {
        json!({ "total": self.total, "pass": self.pass, "fail": self.fail, "none": self.none })
    }
}
/// The fall of one pipe between its upper and lower end shots.
#[derive(Clone, Debug, PartialEq)]
pub struct Fall {
    pub pipe: Value,
    pub name: Value,
    pub len: f64,
    pub up: Option<Value>,
    pub dn: Option<Value>,
    pub design: Option<f64>,
    pub surveyed: Option<f64>,
    pub diff: Option<f64>,
    pub reverse: bool,
    pub status: &'static str,
    pub why: Option<&'static str>,
}
impl Fall {
    pub fn to_value(&self) -> Value {
        json!({ "pipe": self.pipe, "name": self.name, "len": js::jnum(self.len), "up": self.up, "dn": self.dn, "design": opt(self.design), "surveyed": opt(self.surveyed),
            "diff": opt(self.diff), "reverse": self.reverse, "status": self.status, "why": self.why })
    }
}
/// What the three checks give.
#[derive(Clone, Debug)]
pub struct Checked {
    pub rows: Vec<Row>,
    pub falls: Vec<Fall>,
    pub sum: Sum,
}
impl Checked {
    pub fn to_value(&self, with_falls: bool) -> Value {
        let mut m = Map::new();
        m.insert("rows".into(), Value::Array(self.rows.iter().map(Row::to_value).collect()));
        if with_falls {
            m.insert("falls".into(), Value::Array(self.falls.iter().map(Fall::to_value).collect()));
        }
        m.insert("sum".into(), self.sum.to_value());
        Value::Object(m)
    }
}

struct Check {
    what: &'static str,
    value: Option<f64>,
    tol: f64,
    why: Option<&'static str>,
}
/// `judge(row, checks)`: status of one row from the differences that apply to it: any failure fails; else anything not worked out
/// = not checked.
fn judge(row: &mut Row, checks: &[Check]) {
    row.fails = checks.iter().filter(|c| c.value.is_some_and(|v| over(v, c.tol))).map(|c| c.what).collect();
    let missing = checks.iter().find(|c| c.value.is_none());
    row.status = if !row.fails.is_empty() {
        "fail"
    } else if missing.is_some() {
        "none"
    } else {
        "pass"
    };
    row.why = missing.and_then(|m| m.why);
}
fn base(p: &Value) -> Row {
    Row {
        n: p.get("n").cloned().unwrap_or(Value::Null),
        x: num(p.get("x")),
        y: num(p.get("y")),
        z: None,
        design: None,
        dz: None,
        off: None,
        sta: None,
        pipe: None,
        pipe_name: None,
        at: None,
        end: None,
        status: "none",
        fails: Vec::new(),
        why: None,
    }
}
fn z_of(p: &Value) -> Option<f64> {
    fin(p.get("z").and_then(Value::as_f64))
}
/// `skipped(p, why, extra)`.
fn skipped(p: &Value, why: &'static str) -> Row {
    let mut r = base(p);
    r.z = z_of(p);
    r.status = "none";
    r.why = Some(why);
    r
}
fn summary(rows: &[Row]) -> Sum {
    let mut s = Sum { total: rows.len(), pass: 0, fail: 0, none: 0 };
    for r in rows {
        match r.status {
            "pass" => s.pass += 1,
            "fail" => s.fail += 1,
            _ => s.none += 1,
        }
    }
    s
}
/// `level(p, design)`: the surveyed level, the design level and the difference.
fn level(p: &Value, design: Option<f64>) -> (Option<f64>, Option<f64>, Option<f64>) {
    let z = z_of(p);
    let d = fin(design);
    (z, d, z.zip(d).map(|(z, d)| z - d))
}
fn why_level(z: Option<f64>, no_design: &'static str) -> &'static str {
    if z.is_none() { "noz" } else { no_design }
}
/// `(a ?? Infinity) - (b ?? Infinity) || (a2 ?? 0) - (b2 ?? 0)`.
fn two_keys(a: (Option<f64>, Option<f64>), b: (Option<f64>, Option<f64>)) -> f64 {
    let d = a.0.unwrap_or(f64::INFINITY) - b.0.unwrap_or(f64::INFINITY);
    if d != 0.0 && !d.is_nan() { d } else { a.1.unwrap_or(0.0) - b.1.unwrap_or(0.0) }
}

/// The tolerances as typed (every field is given for the check that uses it).
#[derive(Clone, Copy, Debug, Default)]
pub struct Tol {
    pub tol_h: f64,
    pub tol_v: f64,
    pub reach: f64,
    pub tol_inv: f64,
    pub end_reach: f64,
    pub tol_fall: f64,
}

/// `checkString(al, points, { level, tolH, tolV, reach })`: an alignment and its profile. `level(sta)` is the design level there.
pub fn check_string(
    al: &Alignment,
    points: &[Value],
    level_at: &dyn Fn(f64) -> Option<f64>,
    tol_h: f64,
    tol_v: f64,
    reach: f64,
) -> Checked {
    let mut rows = Vec::new();
    for p in points {
        let so = al.station_offset(num(p.get("x")), num(p.get("y")));
        let Some(so) = so.filter(|s| !s.outside) else {
            let mut r = skipped(p, "beyond");
            r.sta = Some(None);
            rows.push(r);
            continue;
        };
        if so.off.abs() > reach + EPS {
            let mut r = skipped(p, "far");
            r.sta = Some(Some(so.sta));
            r.off = Some(so.off);
            rows.push(r);
            continue;
        }
        let (z, design, dz) = level(p, level_at(so.sta));
        let mut r = base(p);
        r.sta = Some(Some(so.sta));
        r.off = Some(so.off);
        r.z = z;
        r.design = design;
        r.dz = dz;
        judge(
            &mut r,
            &[
                Check { what: "line", value: Some(so.off), tol: tol_h, why: None },
                Check { what: "level", value: dz, tol: tol_v, why: Some(why_level(z, "nodesign")) },
            ],
        );
        rows.push(r);
    }
    js::sort_by(&mut rows, |a, b| two_keys((a.sta.flatten(), a.off), (b.sta.flatten(), b.off)));
    let sum = summary(&rows);
    Checked { rows, falls: Vec::new(), sum }
}

/// `checkSurface(points, { elevation, tolV })`: a design surface. `elevation(x, y)` is the design level there.
pub fn check_surface(points: &[Value], elevation: &dyn Fn(f64, f64) -> Option<f64>, tol_v: f64) -> Checked {
    let mut rows = Vec::new();
    for p in points {
        let d = fin(elevation(num(p.get("x")), num(p.get("y"))));
        if d.is_none() {
            rows.push(skipped(p, "offsurface"));
            continue;
        }
        let (z, design, dz) = level(p, d);
        let mut r = base(p);
        r.z = z;
        r.design = design;
        r.dz = dz;
        judge(&mut r, &[Check { what: "level", value: dz, tol: tol_v, why: Some("noz") }]);
        rows.push(r);
    }
    let sum = summary(&rows);
    Checked { rows, falls: Vec::new(), sum }
}

/// A pipe of a network with both ends placed.
struct Placed<'a> {
    p: &'a Value,
    a: (f64, f64),
    dx: f64,
    dy: f64,
    len: f64,
}
/// `placedPipes(net)`: the pipes of a network with their two ends placed, those the survey can be measured against.
fn placed_pipes(net: &Value) -> Vec<Placed<'_>> {
    let structures = js::arr(net.get("structures"));
    // a Map keyed by id: the last structure with an id wins
    let at = |id: Option<&Value>| structures.iter().rev().find(|s| s.get("id") == id && id.is_some());
    let mut out = Vec::new();
    for p in js::arr(net.get("pipes")) {
        let (Some(a), Some(b)) = (at(p.get("from")), at(p.get("to"))) else { continue };
        let (ax, ay) = (num(a.get("x")), num(a.get("y")));
        let (dx, dy) = (num(b.get("x")) - ax, num(b.get("y")) - ay);
        let len = js::hypot(dx, dy);
        if len > EPS {
            out.push(Placed { p, a: (ax, ay), dx, dy, len });
        }
    }
    out
}
struct Against {
    u: f64,
    at: f64,
    dist: f64,
    off: f64,
}
/// `against(q, x, y)`: where a point sits against a pipe: chainage from the upper end (held to the pipe), distance, side.
fn against(q: &Placed, x: f64, y: f64) -> Against {
    let u = js::max(0.0, js::min(1.0, ((x - q.a.0) * q.dx + (y - q.a.1) * q.dy) / (q.len * q.len)));
    let dist = js::hypot(x - (q.a.0 + q.dx * u), y - (q.a.1 + q.dy * u));
    let cross = (x - q.a.0) * q.dy - (y - q.a.1) * q.dx;
    Against { u, at: u * q.len, dist, off: if cross < 0.0 { -dist } else { dist } }
}
/// `invertAt(p, u)`: the design invert of a pipe at chainage share `u`.
fn invert_at(p: &Value, u: f64) -> Option<f64> {
    let (up, dn) = (fin(p.get("invUp").and_then(Value::as_f64)), fin(p.get("invDn").and_then(Value::as_f64)));
    up.zip(dn).map(|(up, dn)| up + (dn - up) * u)
}
struct Shot {
    n: Value,
    z: f64,
    u: f64,
    dist: f64,
    off: f64,
}

/// `checkDrain(net, points, { reach, endReach, tolInv, tolH, tolFall })`: the pipe network.
pub fn check_drain(net: &Value, points: &[Value], tol: &Tol) -> Checked {
    let pipes = placed_pipes(net);
    let mut rows: Vec<Row> = Vec::new();
    // a Map by pipe id: pipes with the same id share one entry
    let mut keys: Vec<Value> = Vec::new();
    let mut ends: Vec<(Vec<Shot>, Vec<Shot>)> = Vec::new();
    let mut slot: Vec<usize> = Vec::new();
    for q in &pipes {
        let id = q.p.get("id").cloned().unwrap_or(Value::Null);
        let k = keys.iter().position(|k| *k == id).unwrap_or_else(|| {
            keys.push(id);
            ends.push((Vec::new(), Vec::new()));
            keys.len() - 1
        });
        slot.push(k);
    }
    for p in points {
        let (px, py) = (num(p.get("x")), num(p.get("y")));
        let mut best: Vec<(usize, Against)> = Vec::new();
        for (qi, q) in pipes.iter().enumerate() {
            let g = against(q, px, py);
            if best.is_empty() || g.dist < best[0].1.dist - 1e-6 {
                best = vec![(qi, g)];
            } else if g.dist <= best[0].1.dist + 1e-6 {
                best.push((qi, g));
            }
        }
        if best.is_empty() || best[0].1.dist > tol.reach + EPS {
            rows.push(skipped(p, "far"));
            continue;
        }
        // two ends at the same distance (a point at a structure): the pipe leaving the structure is used (its upper end); the others
        // share the shot for the fall only when they have the same design invert there.
        let use_i = best.iter().position(|m| m.1.u <= EPS).unwrap_or(0);
        let (uq, ug) = (&pipes[best[use_i].0], &best[use_i].1);
        let d = invert_at(uq.p, ug.u);
        let (z, design, dz) = level(p, d);
        let end_of = |qi: usize, g: &Against| -> Option<&'static str> {
            let q = &pipes[qi];
            let (from_up, from_dn) = (g.u * q.len, (1.0 - g.u) * q.len);
            if js::min(from_up, from_dn) > tol.end_reach + EPS {
                return None;
            }
            Some(if from_up <= from_dn { "up" } else { "dn" })
        };
        let mut r = base(p);
        r.off = Some(ug.off);
        r.pipe = Some(uq.p.get("id").cloned().unwrap_or(Value::Null));
        r.pipe_name = Some(uq.p.get("name").cloned().unwrap_or(Value::Null));
        r.at = Some(ug.at);
        r.end = Some(end_of(best[use_i].0, ug));
        r.z = z;
        r.design = design;
        r.dz = dz;
        judge(
            &mut r,
            &[
                Check { what: "line", value: Some(ug.off), tol: tol.tol_h, why: None },
                Check { what: "level", value: dz, tol: tol.tol_inv, why: Some(why_level(z, "nodesign")) },
            ],
        );
        rows.push(r);
        let Some(zv) = z else { continue };
        for (mi, (qi, g)) in best.iter().enumerate() {
            let Some(e) = end_of(*qi, g) else { continue };
            if mi != use_i {
                let same = d.is_some_and(|d| invert_at(pipes[*qi].p, g.u).is_some_and(|v| (v - d).abs() <= 0.0005));
                if !same {
                    continue;
                }
            }
            let q = &pipes[*qi];
            let shot = Shot {
                n: p.get("n").cloned().unwrap_or(Value::Null),
                z: zv,
                u: g.u,
                dist: if e == "up" { g.u * q.len } else { (1.0 - g.u) * q.len },
                off: g.dist,
            };
            let slot_i = slot[*qi];
            if e == "up" { ends[slot_i].0.push(shot) } else { ends[slot_i].1.push(shot) }
        }
    }
    let nearest = |list: &[Shot]| -> Option<usize> {
        let mut idx: Vec<usize> = (0..list.len()).collect();
        js::sort_by(&mut idx, |a, b| {
            let d = list[*a].dist - list[*b].dist;
            if d != 0.0 && !d.is_nan() { d } else { list[*a].off - list[*b].off }
        });
        idx.first().copied()
    };
    let mut falls = Vec::new();
    for (qi, q) in pipes.iter().enumerate() {
        let e = &ends[slot[qi]];
        let (up, dn) = (nearest(&e.0).map(|i| &e.0[i]), nearest(&e.1).map(|i| &e.1[i]));
        let pid = q.p.get("id").cloned().unwrap_or(Value::Null);
        if up.is_none() && dn.is_none() && !rows.iter().any(|r| r.pipe.as_ref() == Some(&pid)) {
            continue;
        }
        let mut f = Fall {
            pipe: pid,
            name: q.p.get("name").cloned().unwrap_or(Value::Null),
            len: q.len,
            up: up.map(|s| s.n.clone()),
            dn: dn.map(|s| s.n.clone()),
            design: None,
            surveyed: None,
            diff: None,
            reverse: false,
            status: "none",
            why: None,
        };
        match (up, dn) {
            (None, _) => f.why = Some("noup"),
            (_, None) => f.why = Some("nodn"),
            (Some(up), Some(dn)) => {
                f.surveyed = Some(up.z - dn.z);
                f.reverse = up.z - dn.z < -EPS;
                match (invert_at(q.p, up.u), invert_at(q.p, dn.u)) {
                    (Some(du), Some(dd)) => {
                        f.design = Some(du - dd);
                        f.diff = Some(up.z - dn.z - (du - dd));
                    }
                    _ => f.why = Some("noinv"),
                }
                f.status = if f.reverse || f.diff.is_some_and(|d| over(d, tol.tol_fall)) {
                    "fail"
                } else if f.diff.is_none() {
                    "none"
                } else {
                    "pass"
                };
            }
        }
        falls.push(f);
    }
    js::sort_by(&mut rows, |a, b| {
        let name = |r: &Row| r.pipe_name.as_ref().filter(|v| !v.is_null()).map_or("\u{ffff}".to_string(), |v| js::to_js_string(v));
        let d = js::locale_compare_num(&name(a), &name(b));
        if d != 0.0 { d } else { a.at.unwrap_or(0.0) - b.at.unwrap_or(0.0) }
    });
    let sum = summary(&rows);
    Checked { rows, falls, sum }
}

// ---- words, shared by the panel, the CSV and the PDF ----

fn dec(units: &str) -> usize {
    if units == "m" { 3 } else { 2 }
}
/// `signed(v, units)`: a difference with its sign: "+0.12", "-0.05", "0.00". Three decimals in meters.
pub fn signed(v: Option<f64>, units: &str) -> String {
    let Some(v) = fin(v) else { return String::new() };
    let s = to_fixed(v.abs(), dec(units));
    if js::str_to_number(&s) == 0.0 { s } else { format!("{}{}", if v > 0.0 { "+" } else { "-" }, s) }
}
/// `offText(off, units)`.
pub fn off_text(off: Option<f64>, units: &str) -> String {
    let Some(off) = fin(off) else { return String::new() };
    let s = to_fixed(off.abs(), dec(units));
    if js::str_to_number(&s) == 0.0 { s } else { format!("{} {}", s, t(if off < 0.0 { "ab.left" } else { "ab.right" }, &[])) }
}
/// `elev(v, units)`.
pub fn elev(v: Option<f64>, units: &str) -> String {
    fin(v).map_or(String::new(), |v| to_fixed(v, dec(units)))
}
/// `resultText(r)`.
pub fn result_text(r: &Row) -> String {
    match r.status {
        "fail" => {
            t("ab.res.fail", &[("what", F::S(r.fails.iter().map(|f| t(&format!("ab.fail.{f}"), &[])).collect::<Vec<_>>().join(", ")))])
        }
        "none" => t("ab.res.none", &[("why", F::S(t(&format!("ab.why.{}", r.why.unwrap_or("null")), &[])))]),
        _ => t("ab.res.pass", &[]),
    }
}
/// `fallText(f)`.
pub fn fall_text(f: &Fall) -> String {
    if f.reverse {
        return t("ab.fall.reverse", &[]);
    }
    match f.status {
        "fail" => t("ab.res.fail", &[("what", F::S(t("ab.fail.fall", &[])))]),
        "none" => t("ab.res.none", &[("why", F::S(t(&format!("ab.why.{}", f.why.unwrap_or("null")), &[])))]),
        _ => t("ab.res.pass", &[]),
    }
}
/// `sumText(sum)`.
pub fn sum_text(sum: Sum) -> String {
    t("ab.sum", &[("total", sum.total.into()), ("pass", sum.pass.into()), ("fail", sum.fail.into()), ("none", sum.none.into())])
}

/// A column of the points table: its heading, its share of the width, its alignment and how it reads a row.
pub struct Col<'a, T> {
    pub h: String,
    pub w: f64,
    pub a: &'static str,
    pub get: Box<dyn Fn(&T) -> String + 'a>,
}
/// `columns(kind, units)`: the columns of the points table for a kind of check ('string' | 'surface' | 'drain').
pub fn columns<'a>(kind: &str, units: &'a str) -> Vec<Col<'a, Row>> {
    let u = if units == "m" { "m" } else { "ft" };
    let col = |h: String, w: f64, a: &'static str, get: Box<dyn Fn(&Row) -> String + 'a>| Col { h, w, a, get };
    let point = || col(t("sk.c.point", &[]), 0.08, "left", Box::new(|r: &Row| js::to_js_string(&r.n)));
    let z = || col(t("ab.c.surveyed", &[]), 0.11, "right", Box::new(move |r: &Row| elev(r.z, units)));
    let design = || {
        col(
            if kind == "drain" { t("ab.c.invert", &[]) } else { t("sk.c.design", &[]) },
            0.11,
            "right",
            Box::new(move |r: &Row| elev(r.design, units)),
        )
    };
    let dz = || col(t("ab.c.dz", &[("u", u.into())]), 0.11, "right", Box::new(move |r: &Row| signed(r.dz, units)));
    let off = || col(t("sk.c.off", &[("u", u.into())]), 0.11, "right", Box::new(move |r: &Row| off_text(r.off, units)));
    let res = || col(t("ab.c.result", &[]), 0.3, "left", Box::new(result_text));
    match kind {
        "string" => vec![
            point(),
            col(
                t("sk.c.sta", &[]),
                0.1,
                "right",
                Box::new(move |r: &Row| {
                    r.sta.flatten().filter(|s| s.is_finite()).map_or(String::new(), |s| crate::units::format_station(s, units, None))
                }),
            ),
            off(),
            z(),
            design(),
            dz(),
            res(),
        ],
        "drain" => vec![
            point(),
            col(
                t("ab.c.pipe", &[]),
                0.09,
                "left",
                Box::new(|r: &Row| r.pipe_name.as_ref().filter(|v| !v.is_null()).map_or(String::new(), |v| js::to_js_string(v))),
            ),
            col(t("ab.c.at", &[("u", u.into())]), 0.09, "right", Box::new(move |r: &Row| elev(r.at, units))),
            off(),
            z(),
            design(),
            dz(),
            res(),
        ],
        _ => vec![
            point(),
            col(t("sk.c.n", &[]), 0.14, "right", Box::new(|r: &Row| to_fixed(r.y, 3))),
            col(t("sk.c.e", &[]), 0.14, "right", Box::new(|r: &Row| to_fixed(r.x, 3))),
            z(),
            design(),
            dz(),
            res(),
        ],
    }
}
/// `fallColumns(units)`.
pub fn fall_columns(units: &str) -> Vec<Col<'_, Fall>> {
    let u = if units == "m" { "m" } else { "ft" };
    fn col<'a>(h: String, w: f64, a: &'static str, get: Box<dyn Fn(&Fall) -> String + 'a>) -> Col<'a, Fall> {
        Col { h, w, a, get }
    }
    let shot = |v: &Option<Value>| v.as_ref().filter(|v| !v.is_null()).map_or(String::new(), |v| js::to_js_string(v));
    vec![
        col(
            t("ab.c.pipe", &[]),
            0.12,
            "left",
            Box::new(|f: &Fall| if f.name.is_null() { "undefined".to_string() } else { js::to_js_string(&f.name) }),
        ),
        col(t("ab.c.upshot", &[]), 0.1, "right", Box::new(move |f: &Fall| shot(&f.up))),
        col(t("ab.c.dnshot", &[]), 0.1, "right", Box::new(move |f: &Fall| shot(&f.dn))),
        col(t("ab.c.dfall", &[("u", u.into())]), 0.14, "right", Box::new(move |f: &Fall| elev(f.design, units))),
        col(t("ab.c.sfall", &[("u", u.into())]), 0.14, "right", Box::new(move |f: &Fall| elev(f.surveyed, units))),
        col(t("ab.c.diff", &[("u", u.into())]), 0.12, "right", Box::new(move |f: &Fall| signed(f.diff, units))),
        col(t("ab.c.result", &[]), 0.28, "left", Box::new(fall_text)),
    ]
}
/// `tolText(kind, tol, units)`: the tolerances as typed, one line.
pub fn tol_text(kind: &str, tol: &Tol, units: &str) -> String {
    let u = F::S(if units == "m" { "m" } else { "ft" }.to_string());
    match kind {
        "string" => t("ab.tol.string", &[("h", tol.tol_h.into()), ("v", tol.tol_v.into()), ("r", tol.reach.into()), ("u", u)]),
        "drain" => t(
            "ab.tol.drain",
            &[
                ("i", tol.tol_inv.into()),
                ("h", tol.tol_h.into()),
                ("f", tol.tol_fall.into()),
                ("r", tol.reach.into()),
                ("e", tol.end_reach.into()),
                ("u", u),
            ],
        ),
        _ => t("ab.tol.surface", &[("v", tol.tol_v.into()), ("u", u)]),
    }
}

fn plain_number(s: &str) -> bool {
    let b = s.strip_prefix(['+', '-']).unwrap_or(s);
    let (int, frac) = b.split_once('.').map_or((b, None), |(i, f)| (i, Some(f)));
    !int.is_empty()
        && int.bytes().all(|c| c.is_ascii_digit())
        && frac.is_none_or(|f| !f.is_empty() && f.bytes().all(|c| c.is_ascii_digit()))
}
fn cell(v: &str) -> String {
    let s = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) && !plain_number(v) { format!("'{v}") } else { v.to_string() };
    if s.contains(['"', ',', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}
/// `asBuiltCsv(kind, result, { units, title, tol })`.
pub fn as_built_csv(kind: &str, result: &Checked, units: &str, title: &str, tol: &Tol) -> String {
    let mut out: Vec<Vec<String>> = vec![
        vec![title.to_string()],
        vec![tol_text(kind, tol, units)],
        vec![t("ab.signs", &[])],
        vec![sum_text(result.sum)],
        vec![t("ab.disclaimer", &[])],
        vec![],
    ];
    let cols = columns(kind, units);
    out.push(cols.iter().map(|c| c.h.clone()).collect());
    for r in &result.rows {
        out.push(cols.iter().map(|c| (c.get)(r)).collect());
    }
    if kind == "drain" {
        out.push(vec![]);
        let fc = fall_columns(units);
        out.push(fc.iter().map(|c| c.h.clone()).collect());
        for f in &result.falls {
            out.push(fc.iter().map(|c| (c.get)(f)).collect());
        }
    }
    let mut s = out.iter().map(|r| r.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\r\n");
    s.push_str("\r\n");
    s
}
