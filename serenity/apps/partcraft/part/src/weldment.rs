//! weldment.js (0.17.0) — the Structural member feature: what stands alone of it. The reader of a member feature
//! (`readMember`, with the section lookup and the own-profile cleaner passed in as functions: `shapes/sections.js`,
//! `slotted.js` and `own-section.js` are not in the Rust tree), the corner names, the "uses" checks, the section's round parts
//! (`sectionArcs`), the section's loops moved to an anchor (`profileLoops`, on loops the caller has), and the member frame.
//!
//! Not here (blocked on `shapes/sections.js`, `slotted.js`, `slot-frame.js`, `joint-plate.js` bodies, `weld-corner-words.js`
//! and the mesh kernel's `ctx`): `memberTools`, `memberFaces`, `memberSection`, `sectionOf`, `memberFamilies`,
//! `memberFamilyRows`, `memberDisplay`.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::vec as v;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

pub const ANCHORS: [&str; 9] = ["c", "tl", "tc", "tr", "ml", "mr", "bl", "bc", "br"];
pub const CORNERS: [&str; 3] = ["miter", "butt", "cope"];
pub const DEFAULT_SECTION: &str = "HSS2X2X1/4";
pub const MAX_SEGS: usize = 500;
pub const PLATE_WHERE: [&str; 4] = ["free", "picked", "tees", "all"];
pub const CONNECTORS: [&str; 4] = ["none", "bracket", "endfastener", "hidden"];
pub const MAX_PANELS: usize = 200;
pub const MAX_CORNERS: usize = 2000;
pub const MAX_GAP: f64 = 1e5;
pub const MAX_CLEAR: f64 = 1000.0;
/// joint-plate.js `JOINT_SIDES` / `MAX_JOINT_OVERRIDES`.
pub const JOINT_SIDES: [&str; 3] = ["mid", "plus", "minus"];
pub const MAX_JOINT_OVERRIDES: usize = 2000;
pub const WELD_BASE_MEMBER: &str = "Member";

/// `WELD_DEFAULTS.member()`.
pub fn weld_defaults_member() -> Value {
    jv::obj(vec![
        ("segs", Value::Array(vec![])),
        ("section", DEFAULT_SECTION.into()),
        ("rotate", jv::num(0.0)),
        ("anchor", "c".into()),
        ("corner", "miter".into()),
        ("caps", Value::Null),
        ("gussets", Value::Null),
    ])
}

/// `cornerKey` on the two lines' names (`sketch:line`).
pub fn corner_key_names(a: &str, b: &str) -> String {
    let mut k = [a.to_string(), b.to_string()];
    k.sort_by(|x, y| js::cmp16(x, y));
    k.join("|")
}
/// A corner's name: the two sketch lines that meet there, in sorted order.
pub fn corner_key(a: &Value, b: &Value) -> String {
    let mut k = [seg_name(a), seg_name(b)];
    k.sort_by(|x, y| x.encode_utf16().cmp(y.encode_utf16()));
    k.join("|")
}
/// `s.sketch + ':' + s.line` (an absent field reads "undefined").
pub fn seg_name(s: &Value) -> String {
    let f = |k: &str| match s.get(k) {
        None => "undefined".to_string(),
        Some(x) => js_str(x),
    };
    format!("{}:{}", f("sketch"), f("line"))
}
fn js_str(x: &Value) -> String {
    match x {
        Value::String(s) => s.clone(),
        Value::Number(n) => js::num_str(n.as_f64().unwrap_or(f64::NAN)),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        other => jv::stringify(other),
    }
}
/// `/^[^|:]{1,40}:[^|:]{1,40}\|[^|:]{1,40}:[^|:]{1,40}$/`.
pub fn corner_key_ok(k: &str) -> bool {
    let halves: Vec<&str> = k.split('|').collect();
    if halves.len() != 2 {
        return false;
    }
    halves.iter().all(|h| {
        let p: Vec<&str> = h.split(':').collect();
        p.len() == 2 && p.iter().all(|x| (1..=40).contains(&js::len16(x)))
    })
}

fn num(x: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::finite(x).is_some_and(|n| n >= lo && n <= hi)
}
fn may(x: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::nullish(x) || num(x, lo, hi)
}
/// `Object.entries(x)` of an object or an array (an array's keys are its indices).
fn entries(x: &Value) -> Vec<(String, &Value)> {
    match x {
        Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
        _ => Vec::new(),
    }
}
fn is_obj(x: Option<&Value>) -> bool {
    jv::is_obj_like(x)
}
fn clone_json(x: &Value) -> Value {
    x.clone()
}
fn in_list(list: &[&str], x: Option<&Value>) -> bool {
    jv::as_str(x).is_some_and(|s| list.contains(&s))
}
/// `x ?? d` for a string choice.
fn pick<'a>(x: Option<&'a Value>, d: &'a Value) -> Option<&'a Value> {
    if jv::nullish(x) { Some(d) } else { x }
}

/// What `readMember` needs of the reader (part.js's context) and of the modules not in the tree.
pub struct ReadCtx<'a> {
    pub ids: &'a HashSet<String>,
    pub types: &'a HashMap<String, String>,
    /// `memberSection(name)?.name`: the canonical name of a known section, or none.
    pub member_section: &'a dyn Fn(&str) -> Option<String>,
    /// own-section.js `cleanOwn(o)`: the sound profile as a fresh copy (`{ name, loops }`), or none.
    pub clean_own: &'a dyn Fn(&Value) -> Option<Value>,
}

/// Fill `g` from the untrusted feature `f`; → true for a member (`Err` carries the refusal's words).
pub fn read_member(f: &Value, g: &mut Value, c: &ReadCtx) -> Result<bool, String> {
    if !jv::is_str(f.get("type"), "member") {
        return Ok(false);
    }
    let name = g.get("name").map(js_str).unwrap_or_else(|| "undefined".to_string());
    let need = |ok: bool, key: &str| -> Result<(), String> { if ok { Ok(()) } else { Err(t(key, &[("name", F::S(name.clone()))])) } };
    let segs: &[Value] = jv::arr(f.get("segs"));
    let id_has = |x: Option<&Value>| jv::as_str(x).is_some_and(|s| c.ids.contains(s));
    let seg_ok = |s: &Value| {
        jv::truthy(Some(s))
            && id_has(s.get("sketch"))
            && jv::as_str(s.get("sketch")).is_some_and(|k| c.types.get(k).map(String::as_str) == Some("sketch"))
            && jv::as_str(s.get("line")).is_some_and(|l| js::len16(l) <= 40)
    };
    need(jv::as_arr(f.get("segs")).is_some() && segs.len() <= MAX_SEGS && segs.iter().all(seg_ok), "model.file.bad.its_lines")?;
    let own = if jv::nullish(f.get("own")) { None } else { f.get("own").and_then(|o| (c.clean_own)(o)) };
    let section_name = jv::as_str(f.get("section"));
    let sec_ok = match section_name {
        Some(sn) if js::len16(sn) <= 40 => {
            if jv::nullish(f.get("own")) {
                (c.member_section)(sn).is_some()
            } else {
                own.as_ref().is_some_and(|o| jv::is_str(o.get("name"), sn)) && (c.member_section)(sn).is_none()
            }
        }
        _ => false,
    };
    need(sec_ok, "model.file.bad.its_section")?;
    let ref_ok = |r: Option<&Value>| -> bool {
        if jv::nullish(r) {
            return true;
        }
        let Some(r) = r else { return true };
        if !is_obj(Some(r)) {
            return false;
        }
        let kind = jv::as_str(r.get("kind"));
        if kind == Some("face") {
            return id_has(r.get("feature"))
                && jv::as_str(r.get("face")).is_some_and(|x| js::len16(x) <= 80)
                && (jv::nullish(r.get("entity")) || jv::as_str(r.get("entity")).is_some_and(|x| js::len16(x) <= 80));
        }
        if kind == Some("fixed") {
            let a3 =
                |k: &str, lo: f64, hi: f64| jv::as_arr(r.get(k)).is_some_and(|a| a.len() == 3 && a.iter().all(|x| num(Some(x), lo, hi)));
            return a3("o", -1e9, 1e9) && a3("n", -1.0, 1.0);
        }
        false
    };
    need(segs.iter().all(|s| ref_ok(s.get("f0")) && ref_ok(s.get("f1"))), "model.file.bad.its_lines")?;
    let cn = f.get("conn");
    let conn_ok = jv::nullish(cn)
        || cn.is_some_and(|cn| {
            is_obj(Some(cn))
                && in_list(&CONNECTORS, pick(cn.get("all"), &Value::String("none".into())))
                && (jv::nullish(cn.get("show")) || matches!(cn.get("show"), Some(Value::Bool(_))))
                && (jv::nullish(cn.get("over"))
                    || cn.get("over").is_some_and(|o| {
                        is_obj(Some(o))
                            && entries(o).len() <= 2000
                            && entries(o).iter().all(|(k, v)| js::len16(k) <= 80 && in_list(&CONNECTORS, Some(v)))
                    }))
        });
    need(conn_ok, "model.file.bad.its_corners")?;
    let runs = f.get("runs");
    let runs_ok = jv::nullish(runs)
        || runs.is_some_and(|r| {
            is_obj(Some(r))
                && entries(r).len() <= 2000
                && entries(r).iter().all(|(k, v)| js::len16(k) <= 80 && jv::int(Some(v)).is_some_and(|n| n >= 0.0 && n < segs.len() as f64))
        });
    need(runs_ok, "model.file.bad.its_corners")?;
    let pn = f.get("panels");
    let panels_ok = jv::nullish(pn)
        || jv::as_arr(pn).is_some_and(|p| {
            p.len() <= MAX_PANELS
                && p.iter().all(|q| {
                    jv::truthy(Some(q))
                        && jv::as_arr(q.get("members")).is_some_and(|m| {
                            m.len() == 4
                                && m.iter().all(|s| {
                                    jv::truthy(Some(s))
                                        && id_has(s.get("sketch"))
                                        && jv::as_str(s.get("line")).is_some_and(|l| js::len16(l) <= 40)
                                })
                        })
                        && num(q.get("t"), 0.1, 1000.0)
                        && num(pick(q.get("depth"), &Value::from(8)), 0.0, 1000.0)
                        && num(pick(q.get("gap"), &Value::from(1)), 0.0, 1000.0)
                })
        });
    need(panels_ok, "model.file.bad.its_lines")?;
    need(num(pick(f.get("rotate"), &Value::from(0)), -360.0, 360.0), "model.file.bad.the_angle")?;
    need(in_list(&ANCHORS, pick(f.get("anchor"), &Value::String("c".into()))), "model.file.bad.its_anchor")?;
    need(in_list(&CORNERS, pick(f.get("corner"), &Value::String("miter".into()))), "model.file.bad.its_corners")?;
    let fc = f.get("corners");
    let ok_corner = |k: &str, v: &Value| -> bool {
        js::len16(k) <= 200
            && corner_key_ok(k)
            && jv::truthy(Some(v))
            && is_obj(Some(v))
            && (jv::nullish(v.get("type")) || in_list(&CORNERS, v.get("type")))
            && (jv::nullish(v.get("through")) || jv::as_str(v.get("through")).is_some_and(|th| k.split('|').any(|p| p == th)))
            && (jv::nullish(v.get("gap")) || num(v.get("gap"), 0.0, MAX_GAP))
            && (jv::nullish(v.get("clear")) || num(v.get("clear"), 0.0, MAX_CLEAR))
    };
    let corners_ok = jv::nullish(fc)
        || fc.is_some_and(|x| matches!(x, Value::Object(m) if m.len() <= MAX_CORNERS && m.iter().all(|(k, v)| ok_corner(k, v))));
    need(corners_ok, "model.file.bad.its_corners")?;
    need(
        (jv::nullish(f.get("gap")) || num(f.get("gap"), 0.0, MAX_GAP))
            && (jv::nullish(f.get("clear")) || num(f.get("clear"), 0.0, MAX_CLEAR)),
        "model.file.bad.its_corners",
    )?;
    let caps = f.get("caps");
    need(jv::nullish(caps) || caps.is_some_and(|x| is_obj(Some(x)) && num(x.get("t"), 0.1, 1000.0)), "model.file.bad.its_caps")?;
    let gus = f.get("gussets");
    need(
        jv::nullish(gus) || gus.is_some_and(|x| is_obj(Some(x)) && num(x.get("size"), 1.0, 1e5) && num(x.get("t"), 0.1, 1000.0)),
        "model.file.bad.its_gussets",
    )?;
    let pq = f.get("plates");
    let ok_plates = |q: &Value| -> bool {
        jv::truthy(Some(q))
            && is_obj(Some(q))
            && num(q.get("t"), 0.1, 1000.0)
            && in_list(&PLATE_WHERE, pick(q.get("where"), &Value::String("free".into())))
            && (num(q.get("over"), 0.0, 1000.0)
                || q.get("over")
                    .is_some_and(|o| jv::truthy(Some(o)) && is_obj(Some(o)) && num(o.get("w"), 1.0, 1e5) && num(o.get("h"), 1.0, 1e5)))
            && (jv::nullish(q.get("ends"))
                || jv::as_arr(q.get("ends")).is_some_and(|e| {
                    e.len() <= 2 * MAX_SEGS
                        && e.iter().all(|x| {
                            jv::truthy(Some(x))
                                && jv::int(x.get("seg")).is_some_and(|s| s >= 0.0 && s < segs.len() as f64)
                                && jv::as_num(x.get("end")).is_some_and(|n| n == 0.0 || n == 1.0)
                        })
                }))
            && (jv::nullish(q.get("holes"))
                || q.get("holes").is_some_and(|h| {
                    is_obj(Some(h))
                        && jv::int(h.get("rows")).is_some_and(|n| (1.0..=20.0).contains(&n))
                        && jv::int(h.get("cols")).is_some_and(|n| (1.0..=20.0).contains(&n))
                        && num(h.get("d"), 0.1, 1000.0)
                        && num(h.get("edge"), 0.0, 1e5)
                }))
    };
    need(jv::nullish(pq) || pq.is_some_and(ok_plates), "model.file.bad.its_plates")?;
    let jp = f.get("jointPlates");
    let ok_own = |k: &str, o: &Value| -> bool {
        js::len16(k) <= 80
            && jv::truthy(Some(o))
            && is_obj(Some(o))
            && (jv::nullish(o.get("on")) || matches!(o.get("on"), Some(Value::Bool(_))))
            && may(o.get("t"), 0.1, 1000.0)
            && may(o.get("reach"), 1.0, 1e5)
            && may(o.get("margin"), 0.0, 1e4)
    };
    let jp_ok = jv::nullish(jp)
        || jp.is_some_and(|j| {
            is_obj(Some(j))
                && num(j.get("t"), 0.1, 1000.0)
                && num(j.get("reach"), 1.0, 1e5)
                && may(j.get("margin"), 0.0, 1e4)
                && may(j.get("radius"), 0.0, 1e4)
                && in_list(&JOINT_SIDES, pick(j.get("side"), &Value::String("mid".into())))
                && (jv::nullish(j.get("over"))
                    || j.get("over").is_some_and(|o| {
                        is_obj(Some(o)) && entries(o).len() <= MAX_JOINT_OVERRIDES && entries(o).iter().all(|(k, v)| ok_own(k, v))
                    }))
        });
    need(jp_ok, "model.file.bad.its_joint_plates")?;

    // ---- the checks passed: fill g
    let section_out: String = match &own {
        Some(o) => jv::s(o, "name").to_string(),
        None => (c.member_section)(section_name.unwrap_or("")).unwrap_or_default(),
    };
    let seg_vals: Vec<Value> = segs
        .iter()
        .map(|s| {
            let mut m = Map::new();
            m.insert("sketch".into(), s.get("sketch").cloned().unwrap_or(Value::Null));
            m.insert("line".into(), s.get("line").cloned().unwrap_or(Value::Null));
            for k in ["f0", "f1"] {
                if jv::truthy(s.get(k)) {
                    if let Some(x) = s.get(k) {
                        m.insert(k.into(), clone_json(x));
                    }
                }
            }
            Value::Object(m)
        })
        .collect();
    let rot = pick(f.get("rotate"), &Value::from(0)).cloned().unwrap_or(Value::Null);
    let anc = pick(f.get("anchor"), &Value::String("c".into())).cloned().unwrap_or(Value::Null);
    let cor = pick(f.get("corner"), &Value::String("miter".into())).cloned().unwrap_or(Value::Null);
    jv::set(g, "segs", Value::Array(seg_vals));
    jv::set(g, "section", Value::String(section_out));
    jv::set(g, "rotate", rot);
    jv::set(g, "anchor", anc);
    jv::set(g, "corner", cor);
    jv::set(
        g,
        "caps",
        if jv::truthy(caps) { jv::obj(vec![("t", caps.and_then(|c| c.get("t")).cloned().unwrap_or(Value::Null))]) } else { Value::Null },
    );
    jv::set(
        g,
        "gussets",
        if jv::truthy(gus) {
            let x = gus.unwrap_or(&Value::Null);
            jv::obj(vec![("size", x.get("size").cloned().unwrap_or(Value::Null)), ("t", x.get("t").cloned().unwrap_or(Value::Null))])
        } else {
            Value::Null
        },
    );
    if let Some(pq) = pq.filter(|x| jv::truthy(Some(x))) {
        let over = match pq.get("over") {
            Some(o) if o.is_number() => o.clone(),
            Some(o) => jv::obj(vec![("w", o.get("w").cloned().unwrap_or(Value::Null)), ("h", o.get("h").cloned().unwrap_or(Value::Null))]),
            None => Value::Null,
        };
        let mut m: Vec<(&str, Value)> = vec![
            ("t", pq.get("t").cloned().unwrap_or(Value::Null)),
            ("over", over),
            ("where", pick(pq.get("where"), &Value::String("free".into())).cloned().unwrap_or(Value::Null)),
        ];
        let ends = jv::arr(pq.get("ends"));
        if !ends.is_empty() {
            m.push((
                "ends",
                Value::Array(
                    ends.iter()
                        .map(|x| {
                            jv::obj(vec![
                                ("seg", x.get("seg").cloned().unwrap_or(Value::Null)),
                                ("end", x.get("end").cloned().unwrap_or(Value::Null)),
                            ])
                        })
                        .collect(),
                ),
            ));
        }
        let holes = match pq.get("holes").filter(|h| jv::truthy(Some(h))) {
            Some(h) => jv::obj(vec![
                ("rows", h.get("rows").cloned().unwrap_or(Value::Null)),
                ("cols", h.get("cols").cloned().unwrap_or(Value::Null)),
                ("d", h.get("d").cloned().unwrap_or(Value::Null)),
                ("edge", h.get("edge").cloned().unwrap_or(Value::Null)),
            ]),
            None => Value::Null,
        };
        m.push(("holes", holes));
        jv::set(g, "plates", jv::obj(m));
    } else {
        jv::del(g, "plates");
    }
    if let Some(jp) = jp.filter(|x| jv::truthy(Some(x))) {
        let mut over = Map::new();
        if let Some(o) = jp.get("over") {
            for (k, ov) in entries(o) {
                let mut m = Map::new();
                for key in ["on", "t", "reach", "margin"] {
                    if !jv::nullish(ov.get(key)) {
                        if let Some(x) = ov.get(key) {
                            m.insert(key.into(), x.clone());
                        }
                    }
                }
                over.insert(k, Value::Object(m));
            }
        }
        let ormv = |k: &str| if jv::nullish(jp.get(k)) { Value::from(0) } else { jp.get(k).cloned().unwrap_or(Value::Null) };
        jv::set(
            g,
            "jointPlates",
            jv::obj(vec![
                ("t", jp.get("t").cloned().unwrap_or(Value::Null)),
                ("reach", jp.get("reach").cloned().unwrap_or(Value::Null)),
                ("margin", ormv("margin")),
                ("radius", ormv("radius")),
                ("side", pick(jp.get("side"), &Value::String("mid".into())).cloned().unwrap_or(Value::Null)),
                ("all", Value::Bool(!matches!(jp.get("all"), Some(Value::Bool(false))))),
                ("over", Value::Object(over)),
            ]),
        );
    } else {
        jv::del(g, "jointPlates");
    }
    if jv::is_true(f.get("solid")) {
        jv::set(g, "solid", Value::Bool(true));
    } else {
        jv::del(g, "solid");
    }
    match own {
        Some(o) => jv::set(g, "own", o),
        None => jv::del(g, "own"),
    }
    let mut corners = Map::new();
    if let Some(Value::Object(m)) = fc {
        for (k, v) in m {
            let mut o = Map::new();
            for key in ["type", "through", "gap", "clear"] {
                if !jv::nullish(v.get(key)) {
                    if let Some(x) = v.get(key) {
                        o.insert(key.into(), x.clone());
                    }
                }
            }
            if !o.is_empty() {
                corners.insert(k.clone(), Value::Object(o));
            }
        }
    }
    if corners.is_empty() {
        jv::del(g, "corners")
    } else {
        jv::set(g, "corners", Value::Object(corners))
    }
    for key in ["gap", "clear"] {
        match jv::as_num(f.get(key)) {
            Some(n) if n > 0.0 => jv::set(g, key, f.get(key).cloned().unwrap_or(Value::Null)),
            _ => jv::del(g, key),
        }
    }
    match runs.filter(|r| !entries(r).is_empty()) {
        Some(r) => jv::set(g, "runs", r.clone()),
        None => jv::del(g, "runs"),
    }
    let conn_on = cn.is_some_and(|cn| {
        let all = cn.get("all");
        (jv::truthy(all) && !jv::is_str(all, "none"))
            || jv::truthy(cn.get("show"))
            || cn.get("over").is_some_and(|o| !entries(o).is_empty())
    });
    if conn_on {
        let cn = cn.unwrap_or(&Value::Null);
        let over = cn.get("over").filter(|o| !jv::nullish(Some(o))).map(|o| {
            let mut m = Map::new();
            for (k, v) in entries(o) {
                m.insert(k, v.clone());
            }
            Value::Object(m)
        });
        jv::set(
            g,
            "conn",
            jv::obj(vec![
                ("all", pick(cn.get("all"), &Value::String("none".into())).cloned().unwrap_or(Value::Null)),
                ("over", over.unwrap_or_else(|| Value::Object(Map::new()))),
                ("show", Value::Bool(jv::truthy(cn.get("show")))),
            ]),
        );
    } else {
        jv::del(g, "conn");
    }
    match pn.and_then(Value::as_array).filter(|p| !p.is_empty()) {
        Some(p) => jv::set(
            g,
            "panels",
            Value::Array(
                p.iter()
                    .map(|q| {
                        let members: Vec<Value> = jv::arr(q.get("members"))
                            .iter()
                            .map(|s| {
                                jv::obj(vec![
                                    ("sketch", s.get("sketch").cloned().unwrap_or(Value::Null)),
                                    ("line", s.get("line").cloned().unwrap_or(Value::Null)),
                                ])
                            })
                            .collect();
                        jv::obj(vec![
                            ("members", Value::Array(members)),
                            ("t", q.get("t").cloned().unwrap_or(Value::Null)),
                            ("depth", pick(q.get("depth"), &Value::from(8)).cloned().unwrap_or(Value::Null)),
                            ("gap", pick(q.get("gap"), &Value::from(1)).cloned().unwrap_or(Value::Null)),
                        ])
                    })
                    .collect(),
            ),
        ),
        None => jv::del(g, "panels"),
    }
    Ok(true)
}

fn has_member(part: &Value, test: impl Fn(&Value) -> bool) -> bool {
    jv::arr(part.get("features")).iter().any(|f| jv::is_str(f.get("type"), "member") && test(f))
}
/// `usesMember(part)`.
pub fn uses_member(part: &Value) -> bool {
    has_member(part, |_| true)
}
/// 0.14 MW.305: a member with end plates.
pub fn uses_member_plates(part: &Value) -> bool {
    has_member(part, |f| jv::truthy(f.get("plates")))
}
/// 0.16 MW.1727: a frame with a corner of its own, a weld gap or a cope clearance.
pub fn uses_member_corners(part: &Value) -> bool {
    has_member(part, |f| {
        let keys = f.get("corners").map_or(0, |c| entries(c).len());
        keys > 0 || gt0(f.get("gap")) || gt0(f.get("clear"))
    })
}
/// JS `x > 0` for a JSON value (a numeric string counts: `'3' > 0`).
fn gt0(x: Option<&Value>) -> bool {
    match x {
        Some(Value::Number(n)) => n.as_f64().is_some_and(|v| v > 0.0),
        Some(Value::String(s)) => js::str_num(s) > 0.0,
        Some(Value::Bool(b)) => *b,
        _ => false,
    }
}
/// MW.1743: a member with joint plates.
pub fn uses_member_joint_plates(part: &Value) -> bool {
    has_member(part, |f| jv::truthy(f.get("jointPlates")))
}
/// The sketches a member feature needs (distinct, in order).
pub fn member_deps(f: &Value) -> Vec<Value> {
    if !jv::is_str(f.get("type"), "member") || jv::as_arr(f.get("segs")).is_none() {
        return Vec::new();
    }
    // a Set of values: an absent sketch (undefined) is one value, null another (both read null in a list)
    let mut seen: Vec<Option<&Value>> = Vec::new();
    for s in jv::arr(f.get("segs")) {
        let k = s.get("sketch");
        if !seen.iter().any(|o| *o == k) {
            seen.push(k);
        }
    }
    seen.into_iter().map(|o| o.cloned().unwrap_or(Value::Null)).collect()
}
/// "4 x Ø18": the hole pattern of a plate.
pub fn plate_holes(rows: f64, cols: f64, d: f64) -> String {
    format!("{} x Ø{}", js::num_str(rows * cols), js::num_str(d))
}

/// The section's loops with the anchor point at (0, 0), and its bounding box (`profileLoops` on loops the caller has).
#[derive(Clone, Debug)]
pub struct Profile {
    pub loops: Vec<Vec<[f64; 2]>>,
    pub a: [f64; 2],
    pub w: f64,
    pub h: f64,
    pub r: f64,
}
pub fn profile_loops_from(loops: &[Vec<[f64; 2]>], anchor: &str) -> Profile {
    let mut lo = [f64::INFINITY, f64::INFINITY];
    let mut hi = [f64::NEG_INFINITY, f64::NEG_INFINITY];
    if let Some(first) = loops.first() {
        for &[u, w] in first {
            lo = [js::min(lo[0], u), js::min(lo[1], w)];
            hi = [js::max(hi[0], u), js::max(hi[1], w)];
        }
    }
    let ch: Vec<char> = anchor.chars().collect();
    let c1 = ch.get(1).copied();
    let c0 = ch.first().copied();
    let au = if c1 == Some('l') {
        lo[0]
    } else if c1 == Some('r') {
        hi[0]
    } else {
        (lo[0] + hi[0]) / 2.0
    };
    let av = if c0 == Some('t') {
        hi[1]
    } else if c0 == Some('b') {
        lo[1]
    } else {
        (lo[1] + hi[1]) / 2.0
    };
    let a = if anchor == "c" {
        [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
    } else if anchor == "ml" {
        [lo[0], (lo[1] + hi[1]) / 2.0]
    } else if anchor == "mr" {
        [hi[0], (lo[1] + hi[1]) / 2.0]
    } else {
        [au, av]
    };
    let out: Vec<Vec<[f64; 2]>> = loops.iter().map(|l| l.iter().map(|&[u, w]| [u - a[0], w - a[1]]).collect()).collect();
    let mut r = f64::NEG_INFINITY;
    if let Some(first) = out.first() {
        for &[u, w] in first {
            r = js::max(r, js::hypot2(u, w));
        }
    }
    Profile { loops: out, a, w: hi[0] - lo[0], h: hi[1] - lo[1], r }
}

/// FX.1025: the round parts of a section's outline → `[cx, cy, r]` per arc.
pub fn section_arcs(loops: &[Vec<[f64; 2]>]) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = Vec::new();
    let fit = |pts: &[[f64; 2]]| -> Option<[f64; 3]> {
        let a = pts[0];
        let m = pts[pts.len() / 2];
        let z = pts[pts.len() - 1];
        let d = 2.0 * (a[0] * (m[1] - z[1]) + m[0] * (z[1] - a[1]) + z[0] * (a[1] - m[1]));
        if d.abs() < 1e-12 {
            return None;
        }
        let sq = |q: [f64; 2]| q[0] * q[0] + q[1] * q[1];
        let ux = (sq(a) * (m[1] - z[1]) + sq(m) * (z[1] - a[1]) + sq(z) * (a[1] - m[1])) / d;
        let uy = (sq(a) * (z[0] - m[0]) + sq(m) * (a[0] - z[0]) + sq(z) * (m[0] - a[0])) / d;
        let r = js::hypot2(a[0] - ux, a[1] - uy);
        if r > 1e-9 && pts.iter().all(|q| (js::hypot2(q[0] - ux, q[1] - uy) - r).abs() <= 1e-6 * r + 1e-9) {
            Some([ux, uy, r])
        } else {
            None
        }
    };
    for lp in loops {
        let n = lp.len() as i64;
        if n < 4 {
            continue;
        }
        let at = |i: i64| lp[(((i % n) + n) % n) as usize];
        let len = |i: i64| js::hypot2(at(i + 1)[0] - at(i)[0], at(i + 1)[1] - at(i)[1]);
        let turn = |i: i64| {
            let (a, b, c) = (at(i - 1), at(i), at(i + 1));
            js::atan2(
                (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]),
                (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1]),
            )
        };
        let inner: Vec<bool> = (0..n)
            .map(|i| {
                let (l0, l1, tr) = (len(i - 1), len(i), turn(i).abs());
                (l0 - l1).abs() <= 1e-6 * js::max(js::max(l0, l1), 1e-9) && tr > 1e-3 && tr < 0.9
            })
            .collect();
        if inner.iter().all(|&x| x) {
            if n >= 16 {
                if let Some(c) = fit(lp) {
                    out.push(c);
                }
            }
            continue;
        }
        let Some(start) = (0..n).find(|&i| inner[i as usize] && !inner[((i + n - 1) % n) as usize]) else { continue };
        let mut k = 0i64;
        while k < n {
            if !inner[((start + k) % n) as usize] {
                k += 1;
                continue;
            }
            let mut e = k;
            while e + 1 < n && inner[((start + e + 1) % n) as usize] {
                e += 1;
            }
            let pts: Vec<[f64; 2]> = ((k - 1)..=(e + 1)).map(|j| at(start + j)).collect();
            if e - k >= 1 {
                if let Some(c) = fit(&pts) {
                    out.push(c);
                }
            }
            k = e + 1;
        }
    }
    out
}

/// The member's frame: u across, v the section's depth, d along the line (right-handed: u = v × d).
pub fn member_frame(d: v::V3, rotate: f64) -> (v::V3, v::V3) {
    let up = if d[1].abs() > 0.999 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    let mut vv = v::norm(v::sub(up, v::mul(d, v::dot(up, d))));
    let mut u = v::cross(vv, d);
    if rotate != 0.0 && !rotate.is_nan() {
        let r = v::rotation_about([0.0, 0.0, 0.0], d, rotate);
        u = v::apply_dir(&r, u);
        vv = v::apply_dir(&r, vv);
    }
    (v::norm(u), v::norm(vv))
}

// ---- the section a member names (0.17.0): a steel / EN / UK section (shapes/sections.js), a slotted aluminium size (slotted.js)
// or the person's own profile kept in the feature (own-section.js, ORS4.39).

/// `OWN_FAMILY`.
pub const OWN_FAMILY: &str = "OWN";

/// A member's section: the JS record of `memberSection(name)` / `sectionOf(f)`.
#[derive(Clone, Debug)]
pub enum MemberSection {
    Slot(&'static crate::slotted::SlotRow),
    Steel(&'static crate::weld_sections::Shape),
    /// `{ ...f.own, family: 'OWN' }`: the name and the loops of the profile.
    Own {
        name: String,
        loops: Vec<Vec<[f64; 2]>>,
    },
}
impl MemberSection {
    pub fn name(&self) -> &str {
        match self {
            MemberSection::Slot(r) => &r.name,
            MemberSection::Steel(p) => &p.name,
            MemberSection::Own { name, .. } => name,
        }
    }
    pub fn family(&self) -> &str {
        match self {
            MemberSection::Slot(_) => crate::slotted::SLOT_FAMILY,
            MemberSection::Steel(p) => &p.family,
            MemberSection::Own { .. } => OWN_FAMILY,
        }
    }
}

/// `memberSection(name)`: a section by name: a slotted size, else a steel/EN/UK section.
pub fn member_section(name: &str) -> Option<MemberSection> {
    crate::slotted::find_slot(name).map(MemberSection::Slot).or_else(|| crate::weld_sections::find_section(name).map(MemberSection::Steel))
}
/// `sectionOf(f)`: the section of a member feature: the person's own profile kept in it, else the one its name stands for.
pub fn section_of(f: &Value) -> Option<MemberSection> {
    match f.get("own") {
        Some(o) if jv::truthy(Some(o)) => {
            let loops = o
                .get("loops")
                .and_then(Value::as_array)
                .map(|ls| {
                    ls.iter()
                        .map(|l| {
                            l.as_array()
                                .map(|pts| {
                                    pts.iter()
                                        .map(|q| [jv::as_num(q.get(0)).unwrap_or(f64::NAN), jv::as_num(q.get(1)).unwrap_or(f64::NAN)])
                                        .collect()
                                })
                                .unwrap_or_default()
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(MemberSection::Own { name: js::str_of(o.get("name")), loops })
        }
        _ => member_section(&js::str_of(f.get("section"))),
    }
}
/// `memberFamilies()`: the picker's families, then the slotted one.
pub fn member_families() -> Vec<String> {
    let mut v: Vec<String> = crate::weld_sections::FAMILIES.iter().map(|x| x.id.to_string()).collect();
    v.push(crate::slotted::SLOT_FAMILY.to_string());
    v
}
/// `memberFamilyRows(id)`: the sizes of one family.
pub fn member_family_rows(id: &str) -> Vec<MemberSection> {
    if id == crate::slotted::SLOT_FAMILY {
        crate::slotted::slot_sizes().iter().map(MemberSection::Slot).collect()
    } else {
        crate::weld_sections::family_rows(id).into_iter().map(MemberSection::Steel).collect()
    }
}
/// `memberDisplay(name)`: how a size is written ("30x60", "W12x26").
pub fn member_display(name: &str) -> String {
    match crate::slotted::find_slot(name) {
        Some(r) => crate::slotted::slot_size_text(r),
        None => crate::weld_sections::display_name(name),
    }
}
