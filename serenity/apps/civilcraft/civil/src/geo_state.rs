//! geo-state.js (0.8 EG.9/10/11/27/28 CV.1): what a project keeps under `geo` — [`clean_geo`] cleans an untrusted `geo` object (numbers
//! bounded, text cut, unknown fields dropped) and [`geo_count`] counts its items. Known difference: a network whose `points` is `null`
//! (the JS throws a TypeError there) is kept with no points.

use serde_json::{Map, Value, json};

use crate::geotech::clean_boring;
use crate::js::{arr, jnum, number, slice16_range, string_or_empty, truthy};

/// `fin(v)`: a finite number once `Number(v)` has run; `''`, null and undefined are not.
fn fin(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) if s.is_empty() => false,
        Some(x) => number(Some(x)).is_finite(),
    }
}

/// `N(v, d, lo, hi)`.
fn n(v: Option<&Value>, d: f64, lo: f64, hi: f64) -> Value {
    jnum(if fin(v) { hi.min(lo.max(number(v))) } else { d })
}
fn nb(v: Option<&Value>, d: f64) -> Value {
    n(v, d, -1e9, 1e9)
}

/// `S(v, n)`: `String(v ?? '')` cut to `n` UTF-16 units.
fn s(v: Option<&Value>, len: i64) -> Value {
    json!(slice16_range(&string_or_empty(v), 0, Some(len)))
}

fn pt(p: Option<&Value>) -> Option<Value> {
    let p = p.filter(|v| truthy(Some(v)))?;
    if fin(p.get("x")) && fin(p.get("y")) { Some(json!({ "x": nb(p.get("x"), 0.0), "y": nb(p.get("y"), 0.0) })) } else { None }
}

/// `arr(a, f, max)`: the first `max` items through `f`, the ones it refuses left out.
fn list(a: Option<&Value>, max: usize, mut f: impl FnMut(Option<&Value>) -> Option<Value>) -> Vec<Value> {
    arr(a).iter().take(max).filter_map(|x| f(Some(x))).collect()
}

fn one_of(v: Option<&Value>, ok: &[&str], d: &str) -> Value {
    match v.and_then(Value::as_str) {
        Some(x) if ok.contains(&x) => json!(x),
        _ => json!(d),
    }
}
fn is_str(v: Option<&Value>, x: &str) -> bool {
    v.and_then(Value::as_str) == Some(x)
}
fn yes_no(v: Option<&Value>) -> Value {
    json!(if is_str(v, "no") { "no" } else { "yes" })
}

/// `cleanGeo(obj, units, id)` → the clean `geo` or `None` when nothing is left. `id(v, prefix)` gives an unused id.
pub fn clean_geo(obj: Option<&Value>, units: &str, id: &dyn Fn(Option<&Value>, &str) -> String) -> Option<Value> {
    let obj = obj.filter(|v| matches!(v, Value::Object(_) | Value::Array(_)))?;
    let g = |k: &str| obj.get(k);
    let mut out = Map::new();
    let mut put = |k: &str, v: Vec<Value>| {
        if !v.is_empty() {
            out.insert(k.into(), Value::Array(v));
        }
    };
    put(
        "borings",
        list(g("borings"), 500, |b| {
            let mut c = clean_boring(b, units)?;
            c["id"] = json!(id(b.and_then(|x| x.get("id")), "bo"));
            Some(c)
        }),
    );
    put(
        "plans",
        list(g("plans"), 1, |p| {
            let p = p.filter(|v| matches!(v, Value::Object(_) | Value::Array(_)))?;
            Some(json!({ "id": id(p.get("id"), "ip"), "show": if is_str(p.get("show"), "no") { "no" } else { "yes" } }))
        }),
    );
    put(
        "sections",
        list(g("sections"), 200, |sec| {
            let sec = sec?;
            let line = list(sec.get("line"), 500, pt);
            (line.len() >= 2).then(|| json!({ "id": id(sec.get("id"), "sx"), "name": s(sec.get("name"), 80), "line": line, "width": n(sec.get("width"), 1e9, 0.0, 1e9) }))
        }),
    );
    put(
        "slopes",
        list(g("slopes"), 100, |sl| {
            let sl = sl.filter(|v| truthy(Some(v)))?;
            let surcharge = list(sl.get("surcharge"), 20, |q| {
                let q = q?;
                (fin(q.get("x0")) && fin(q.get("x1")) && fin(q.get("q")))
                    .then(|| json!({ "x0": nb(q.get("x0"), 0.0), "x1": nb(q.get("x1"), 0.0), "q": n(q.get("q"), 0.0, 0.0, 1e5) }))
            });
            let mut mats = Map::new();
            if let Some(m) = sl.get("materials").and_then(Value::as_object) {
                for (k, v) in m.iter().take(40) {
                    let mut row = Map::new();
                    row.insert("gamma".into(), n(v.get("gamma"), 18.0, 5.0, 35.0));
                    row.insert("c".into(), n(v.get("c"), 0.0, 0.0, 5000.0));
                    row.insert("phi".into(), n(v.get("phi"), 28.0, 0.0, 60.0));
                    if fin(v.get("cu")) {
                        row.insert("cu".into(), n(v.get("cu"), 0.0, 0.0, 5000.0));
                    }
                    mats.insert(slice16_range(k, 0, Some(40)), Value::Object(row));
                }
            }
            let opt = |k: &str| if fin(sl.get(k)) { nb(sl.get(k), 0.0) } else { Value::Null };
            Some(
                json!({ "id": id(sl.get("id"), "sl"), "name": s(sl.get("name"), 80), "section": s(sl.get("section"), 20), "ru": n(sl.get("ru"), 0.0, 0.0, 1.0),
                "kh": n(sl.get("kh"), 0.0, 0.0, 1.0), "method": if is_str(sl.get("method"), "ordinary") { "ordinary" } else { "bishop" },
                "water": opt("water"), "floor": opt("floor"), "surcharge": surcharge, "materials": mats }),
            )
        }),
    );
    put(
        "settles",
        list(g("settles"), 100, |st| {
            let st = st.filter(|v| truthy(Some(v)))?;
            let l = st.get("load");
            let lg = |k: &str| l.and_then(|x| x.get(k));
            Some(json!({ "id": id(st.get("id"), "se"), "name": s(st.get("name"), 80), "boring": s(st.get("boring"), 20),
                "water": if fin(st.get("water")) { nb(st.get("water"), 0.0) } else { Value::Null },
                "load": { "q": n(lg("q"), 100.0, 0.0, 1e6), "B": n(lg("B"), 2.0, 0.01, 1e4), "L": n(lg("L"), 2.0, 0.01, 1e4), "depth": n(lg("depth"), 0.0, -1e4, 1e4),
                    "at": if is_str(lg("at"), "corner") { "corner" } else { "centre" }, "method": if is_str(lg("method"), "2:1") { "2:1" } else { "boussinesq" } } }))
        }),
    );
    put(
        "junctions",
        list(g("junctions"), 100, |j| {
            let j = j?;
            let c = pt(j.get("centre"));
            let legs = list(j.get("legs"), 8, |l| {
                let l = l?;
                if !fin(l.get("bearing")) {
                    return None;
                }
                let mut o = Map::new();
                o.insert("bearing".into(), n(l.get("bearing"), 0.0, -720.0, 720.0));
                o.insert("halfWidth".into(), n(l.get("halfWidth"), 6.0, 0.1, 200.0));
                o.insert("length".into(), n(l.get("length"), 30.0, 1.0, 1e4));
                o.insert("name".into(), s(l.get("name"), 40));
                if fin(l.get("radius")) {
                    o.insert("radius".into(), n(l.get("radius"), 9.0, 0.0, 500.0));
                }
                Some(Value::Object(o))
            });
            let c = c?;
            (legs.len() >= 2).then(|| json!({ "id": id(j.get("id"), "ju"), "name": s(j.get("name"), 80), "centre": c, "legs": legs, "radius": n(j.get("radius"), 9.0, 0.0, 500.0),
                "speed": n(j.get("speed"), 50.0, 5.0, 200.0), "gap": n(j.get("gap"), 7.5, 1.0, 20.0), "curb": if is_str(j.get("curb"), "3centre") { "3centre" } else { "simple" },
                "crossings": one_of(j.get("crossings"), &["continental", "ladder"], "none"), "show": yes_no(j.get("show")) }))
        }),
    );
    put(
        "stripes",
        list(g("stripes"), 100, |st| {
            let st = st.filter(|v| truthy(Some(v)))?;
            let pl = st.get("plan");
            let pg = |k: &str| pl.and_then(|x| x.get(k));
            let breaks = list(pg("breaks"), 50, |b| {
                let b = b?;
                (fin(b.get("from")) && fin(b.get("to"))).then(|| json!({ "from": nb(b.get("from"), 0.0), "to": nb(b.get("to"), 0.0) }))
            });
            let signs = list(st.get("signs"), 200, |q| {
                let q = q?;
                let kinds = ["stop", "yield", "speed", "street", "no-parking", "crossing"];
                (fin(q.get("station")) && q.get("kind").and_then(Value::as_str).is_some_and(|k| kinds.contains(&k))).then(|| {
                    json!({ "kind": q.get("kind"), "station": nb(q.get("station"), 0.0), "side": if is_str(q.get("side"), "L") { "L" } else { "R" },
                        "offset": n(q.get("offset"), 2.0, 0.0, 100.0), "text": s(q.get("text"), 40) })
                })
            });
            Some(
                json!({ "id": id(st.get("id"), "st"), "name": s(st.get("name"), 80), "alignment": s(st.get("alignment"), 20), "show": yes_no(st.get("show")),
                "plan": { "lanesLeft": n(pg("lanesLeft"), 1.0, 0.0, 8.0), "lanesRight": n(pg("lanesRight"), 1.0, 0.0, 8.0), "laneWidth": n(pg("laneWidth"), 3.6, 1.0, 10.0),
                    "centre": one_of(pg("centre"), &["double", "dashed", "none"], "double"), "edge": pg("edge") != Some(&Value::Bool(false)), "breaks": breaks },
                "signs": signs }),
            )
        }),
    );
    put(
        "links",
        list(g("links"), 100, |l| {
            let l = l?;
            let (a, b) = (pt(l.get("a")), pt(l.get("b")));
            let (mut a, mut b) = (a?, b?);
            a["h"] = n(l.get("a").and_then(|x| x.get("h")), 30.0, 0.0, 500.0);
            b["h"] = n(l.get("b").and_then(|x| x.get("h")), 30.0, 0.0, 500.0);
            let f = |k: &str, d: f64, lo: f64, hi: f64| n(l.get(k), d, lo, hi);
            Some(
                json!({ "id": id(l.get("id"), "lk"), "name": s(l.get("name"), 80), "a": a, "b": b, "f": f("f", 5.0, 0.1, 100.0), "pt": f("pt", 20.0, -50.0, 80.0),
                "gt": f("gt", 30.0, -20.0, 80.0), "gr": f("gr", 30.0, -20.0, 80.0), "sensitivity": f("sensitivity", -85.0, -140.0, 0.0), "k": f("k", 4.0 / 3.0, 0.5, 5.0),
                "clutter": f("clutter", 0.0, 0.0, 100.0), "terrain": one_of(l.get("terrain"), &["average", "smooth", "mountain"], "average"),
                "towerWidth": f("towerWidth", 0.0, 0.0, 50.0), "towerSolidity": f("towerSolidity", 0.3, 0.01, 1.0), "antennaArea": f("antennaArea", 0.5, 0.0, 100.0),
                "wind": f("wind", 40.0, 0.0, 120.0), "towerWeight": f("towerWeight", 0.0, 0.0, 1e6), "footing": f("footing", 0.0, 0.0, 100.0),
                "towerLegs": if matches!(l.get("towerLegs"), Some(Value::Number(x)) if x.as_f64() == Some(3.0)) || is_str(l.get("towerLegs"), "3") { 3 } else { 4 },
                "legCapacity": f("legCapacity", 0.0, 0.0, 1e7), "loadFactor": f("loadFactor", 1.0, 0.1, 5.0), "legE": f("legE", 200.0, 1.0, 1000.0), "legI": f("legI", 0.0, 0.0, 1e7),
                "legLength": f("legLength", 0.0, 0.0, 100.0), "legK": f("legK", 1.0, 0.3, 3.0) }),
            )
        }),
    );
    put(
        "covers",
        list(g("covers"), 30, |c| {
            let c = c?;
            let mut a = pt(c.get("tx"))?;
            a["h"] = n(c.get("tx").and_then(|x| x.get("h")), 30.0, 0.0, 500.0);
            let f = |k: &str, d: f64, lo: f64, hi: f64| n(c.get(k), d, lo, hi);
            Some(
                json!({ "id": id(c.get("id"), "cg"), "name": s(c.get("name"), 80), "tx": a, "f": f("f", 2.0, 0.1, 100.0), "pt": f("pt", 30.0, -50.0, 80.0),
                "gt": f("gt", 10.0, -20.0, 80.0), "gr": f("gr", 0.0, -20.0, 80.0), "sensitivity": f("sensitivity", -90.0, -140.0, 0.0), "rxH": f("rxH", 2.0, 0.0, 200.0),
                "range": f("range", 3000.0, 10.0, 200000.0), "step": f("step", 100.0, 1.0, 5000.0), "k": f("k", 4.0 / 3.0, 0.5, 5.0), "clutter": f("clutter", 0.0, 0.0, 100.0),
                "show": yes_no(c.get("show")) }),
            )
        }),
    );
    put(
        "pits",
        list(g("pits"), 50, |p| {
            let p = p.filter(|v| truthy(Some(v)))?;
            let f = |k: &str, d: f64, lo: f64, hi: f64| n(p.get(k), d, lo, hi);
            let tri = |k: &str, d: f64, lo: f64, hi: f64| {
                let a = p.get(k);
                Value::Array((0..3).map(|i| n(a.and_then(|x| x.get(i)), d, lo, hi)).collect())
            };
            let samples = list(p.get("samples"), 5000, |q| {
                let q = q?;
                (fin(q.get("x")) && fin(q.get("y")) && fin(q.get("z")) && fin(q.get("grade")))
                    .then(|| json!({ "x": nb(q.get("x"), 0.0), "y": nb(q.get("y"), 0.0), "z": nb(q.get("z"), 0.0), "grade": n(q.get("grade"), 0.0, 0.0, 1e6) }))
            });
            Some(
                json!({ "id": id(p.get("id"), "pt"), "name": s(p.get("name"), 80), "nx": f("nx", 10.0, 1.0, 120.0), "ny": f("ny", 10.0, 1.0, 120.0), "nz": f("nz", 6.0, 1.0, 60.0),
                "size": tri("size", 10.0, 0.1, 1e3), "origin": tri("origin", 0.0, -1e9, 1e9), "density": f("density", 2.7, 0.5, 10.0), "price": f("price", 0.0, 0.0, 1e9),
                "recovery": f("recovery", 0.9, 0.0, 1.0), "processCost": f("processCost", 0.0, 0.0, 1e9), "miningCost": f("miningCost", 0.0, 0.0, 1e9), "slope": f("slope", 45.0, 10.0, 85.0),
                "phases": f("phases", 0.0, 0.0, 12.0), "oreCapacity": f("oreCapacity", 0.0, 0.0, 1e12), "moveCapacity": f("moveCapacity", 0.0, 0.0, 1e12),
                "discount": f("discount", 0.1, 0.0, 1.0), "rampGrade": f("rampGrade", 0.1, 0.01, 0.3), "rampWidth": f("rampWidth", 0.0, 0.0, 200.0),
                "rampOn": if is_str(p.get("rampOn"), "yes") { "yes" } else { "no" }, "cut": if is_str(p.get("cut"), "yes") { "yes" } else { "no" },
                "show3d": yes_no(p.get("show3d")), "samples": samples }),
            )
        }),
    );
    put(
        "nets",
        list(g("nets"), 20, |nt| {
            let nt = nt.filter(|v| truthy(Some(v)))?;
            let pts_v = nt.get("points");
            if !matches!(pts_v, Some(Value::Object(_) | Value::Array(_) | Value::Null)) {
                return None;
            }
            let mut points = Map::new();
            if let Some(m) = pts_v.and_then(Value::as_object) {
                for (k, p) in m.iter().take(400) {
                    if !(fin(p.get("x")) && fin(p.get("y"))) {
                        continue;
                    }
                    let mut o = Map::new();
                    o.insert("x".into(), nb(p.get("x"), 0.0));
                    o.insert("y".into(), nb(p.get("y"), 0.0));
                    if truthy(p.get("fixed")) {
                        o.insert("fixed".into(), json!(true));
                    }
                    if fin(p.get("sx")) {
                        o.insert("sx".into(), n(p.get("sx"), 0.0, 0.0, 1e3));
                    }
                    if fin(p.get("sy")) {
                        o.insert("sy".into(), n(p.get("sy"), 0.0, 0.0, 1e3));
                    }
                    points.insert(slice16_range(k, 0, Some(30)), Value::Object(o));
                }
            }
            let obs = list(nt.get("obs"), 4000, |o| {
                let o = o.filter(|v| truthy(Some(v)))?;
                if !o.get("type").and_then(Value::as_str).is_some_and(|t| ["dist", "dir", "angle", "az", "vec"].contains(&t)) {
                    return None;
                }
                let mut r = Map::new();
                for (k, v) in o.as_object()? {
                    let text_keys = ["type", "from", "to", "at", "back", "fore", "set"];
                    let num_keys = ["value", "sd", "dx", "dy", "sdx", "sdy"];
                    let keep = if text_keys.contains(&k.as_str()) {
                        matches!(v, Value::String(_) | Value::Number(_))
                    } else {
                        num_keys.contains(&k.as_str()) && fin(Some(v))
                    };
                    if keep {
                        r.insert(k.clone(), if let Value::String(t) = v { json!(slice16_range(t, 0, Some(30))) } else { v.clone() });
                    }
                }
                Some(Value::Object(r))
            });
            Some(
                json!({ "id": id(nt.get("id"), "nw"), "name": s(nt.get("name"), 80), "free": if is_str(nt.get("free"), "yes") { "yes" } else { "no" },
                "points": points, "obs": obs }),
            )
        }),
    );
    put(
        "turnouts",
        list(g("turnouts"), 200, |t| {
            let t = t.filter(|v| truthy(Some(v)))?;
            let f = |k: &str, d: f64, lo: f64, hi: f64| n(t.get(k), d, lo, hi);
            Some(
                json!({ "id": id(t.get("id"), "tu"), "name": s(t.get("name"), 80), "n": f("n", 8.0, 3.0, 30.0), "gauge": f("gauge", 1.435, 0.5, 3.0),
                "side": if is_str(t.get("side"), "R") { "R" } else { "L" }, "switchLength": f("switchLength", 6.1, 1.0, 50.0), "switchAngle": f("switchAngle", 0.0143, 0.001, 0.2),
                "alignment": s(t.get("alignment"), 20), "station": f("station", 0.0, -1e9, 1e9), "spacing": f("spacing", 0.0, 0.0, 100.0), "show": yes_no(t.get("show")) }),
            )
        }),
    );
    put(
        "clearances",
        list(g("clearances"), 100, |c| {
            let c = c?;
            let outline = list(c.get("outline"), 60, |p| {
                let p = p?;
                (fin(p.get("o")) && fin(p.get("z")))
                    .then(|| json!({ "o": n(p.get("o"), 0.0, -50.0, 50.0), "z": n(p.get("z"), 0.0, -5.0, 50.0) }))
            });
            let f = |k: &str, d: f64, lo: f64, hi: f64| n(c.get(k), d, lo, hi);
            (outline.len() >= 3).then(|| json!({ "id": id(c.get("id"), "cl"), "name": s(c.get("name"), 80), "outline": outline, "radius": f("radius", 0.0, 0.0, 1e7),
                "cant": f("cant", 0.0, 0.0, 400.0), "base": f("base", 1500.0, 500.0, 3000.0), "length": f("length", 20.0, 0.0, 100.0), "bogie": f("bogie", 14.0, 0.0, 100.0),
                "curve": if is_str(c.get("curve"), "L") { "L" } else { "R" } }))
        }),
    );
    put(
        "traverses",
        list(g("traverses"), 100, |t| {
            let t = t?;
            let a = pt(t.get("start"))?;
            let legs = list(t.get("legs"), 2000, |l| {
                let l = l?;
                (fin(l.get("dist")) && fin(l.get("az")))
                    .then(|| json!({ "dist": n(l.get("dist"), 0.0, 0.0, 1e7), "az": n(l.get("az"), 0.0, -720.0, 720.0) }))
            });
            let e = pt(t.get("end"));
            if legs.is_empty() {
                return None;
            }
            let mut o = json!({ "id": id(t.get("id"), "tv"), "name": s(t.get("name"), 80), "start": a, "legs": legs });
            if let Some(e) = e {
                o["end"] = e;
            }
            Some(o)
        }),
    );
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}

/// `geoCount(g)`: the number of items in all the collections.
pub fn geo_count(g: Option<&Value>) -> usize {
    g.and_then(Value::as_object).map_or(0, |m| m.values().filter_map(Value::as_array).map(Vec::len).fold(0usize, usize::saturating_add))
}
