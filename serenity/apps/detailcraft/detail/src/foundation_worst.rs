//! `worstSet(footing, sets, soil, kind)` of foundation.js (0.17.0): of several service or strength load sets, the one the checks go worst with.

use crate::foundation::{check_footing, fc_of};
use crate::js::num;
use crate::rebar::Footing;
use serde_json::Value;

/// The order a JS comparator result gives (`< 0` before, `> 0` after, `0` or NaN: keep).
fn ord(x: f64) -> std::cmp::Ordering {
    if x < 0.0 {
        std::cmp::Ordering::Less
    } else if x > 0.0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/// A check's ratio. A ratio that is infinite (a demand against no capacity) is `null` in the check's JSON, as `JSON.stringify` writes it, so `null` reads as infinity.
fn ratio_of(c: &Value) -> f64 {
    match c.get("ratio") {
        None | Some(Value::Null) => f64::INFINITY,
        v => num(v),
    }
}

/// `SERVICE_IDS`: the checks made on service loads.
const SERVICE_IDS: [&str; 4] = ["bearing", "settlement", "sliding", "overturning"];

/// What `worstSet` answers: the index of the worst set (-1 when there is none) and the sets that lift the footing (strength only, the most uplift first).
#[derive(Clone, Debug, PartialEq)]
pub struct Worst {
    pub i: i64,
    pub uplift: Vec<usize>,
}

/// `worstSet(f, sets, soil, kind)`: each set is a list of column loads. The service checks (bearing, settlement, sliding, overturning) rank the service sets,
/// the strength ones the rest; with no soil capacity given, a service set is ranked by its worst check over 1, then by the highest pressure. A concrete with
/// no f'c is ranked as 28 MPa.
pub fn worst_set(f: &Footing, sets: &[Value], soil: Option<&Value>, kind: &str) -> Worst {
    let all: Vec<usize> = (0..sets.len()).collect();
    let p = |i: usize| -> f64 {
        sets.get(i)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|l| l.get(kind).and_then(|k| k.get("P")).map_or(0.0, |v| if crate::js::truthy(Some(v)) { num(Some(v)) } else { 0.0 }))
            .sum()
    };
    let mut uplift: Vec<usize> = if kind == "strength" { all.iter().copied().filter(|&i| p(i) < 0.0).collect() } else { Vec::new() };
    uplift.sort_by(|&a, &b| ord(p(a) - p(b)));
    let pick: Vec<usize> = all.iter().copied().filter(|i| !uplift.contains(i)).collect();
    if pick.is_empty() {
        return Worst { i: uplift.first().map_or(-1, |&i| i as i64), uplift };
    }
    let fc = fc_of(&f.concrete);
    let mut g = f.clone();
    if fc == 0.0 || fc.is_nan() {
        g.concrete = "28 MPa".to_string();
    }
    let empty = Value::Object(serde_json::Map::new());
    let soil = soil.unwrap_or(&empty);
    let has_qa = soil.get("qa").is_some_and(|q| num(Some(q)) > 0.0);
    let score = |i: usize| -> Vec<f64> {
        let res = check_footing(&g, sets.get(i).unwrap_or(&Value::Null), Some(soil));
        let checks: Vec<&Value> = res.get("checks").and_then(Value::as_array).into_iter().flatten().collect();
        let mut own: Vec<f64> = checks
            .iter()
            .filter(|c| c["status"] != "note" && SERVICE_IDS.contains(&c["id"].as_str().unwrap_or("")) == (kind == "service"))
            .map(|c| ratio_of(c))
            .collect();
        own.sort_by(|a, b| ord(b - a));
        if kind == "service" && !has_qa {
            let first = own.first().copied().unwrap_or(f64::NAN);
            let q = checks.iter().find(|c| c["id"] == "bearing").and_then(|c| c["vars"].get("q")).map_or(0.0, |v| num(Some(v)));
            let mut out = vec![if first > 1.0 { first } else { 0.0 }, q];
            out.extend(own);
            out
        } else {
            own
        }
    };
    // worse(a, b): the first place they differ (by more than 1e-9) says which is higher
    let worse = |a: &[f64], b: &[f64]| -> bool {
        for (k, &v) in a.iter().enumerate() {
            let w = b.get(k).copied().unwrap_or(0.0);
            if (v - w).abs() > 1e-9 {
                return v > w;
            }
        }
        false
    };
    let mut best: Option<(usize, Vec<f64>)> = None;
    for i in pick {
        let s = score(i);
        best = match best {
            None => Some((i, s)),
            Some((bi, bs)) => {
                if worse(&s, &bs) {
                    Some((i, s))
                } else {
                    Some((bi, bs))
                }
            }
        };
    }
    Worst { i: best.map_or(-1, |(i, _)| i as i64), uplift }
}
