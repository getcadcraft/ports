//! `modelaudit/interfaces.js` — LOD 350 interface rules between disciplines, host-free (0.10 BK.20) — and
//! `interfaces-detailcraft.js`, DetailCraft's adapter that reads its model into the plain shapes the rules take. Millimetres.
//!
//! The rules are `openingRules` (a wall with its openings: every door / window sits in an opening of its wall, the opening fits
//! inside the wall, two openings do not overlap, and a wide opening has its lintel / header: an element, or a note), and
//! `penetrationRules` (a service that crosses a wall or slab has an opening or sleeve there). Findings are reported per discipline
//! pair as advisory problems. The limits are data and CadCraft's own starting values, not a standard (see
//! [`interface_limits`]). Values are JSON as the JS reads them: a finding is `{ code, pair, severity, about, [part], vars, [req],
//! [found] }`.

use crate::js::{num, ord, to_js_string, truthy};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// `INTERFACE_LIMITS`.
pub fn interface_limits() -> Value {
    json!({
        "note": "CadCraft starting values, not a standard: set them to your project's rules.",
        "lintelOver": 1000, "edge": 0, "head": 0, "tolerance": 1, "sleeveReach": 50
    })
}

/// The codes the rules report.
pub const INTERFACE_CODES: [&str; 6] = [
    "iface.opening.novoid",
    "iface.opening.nohost",
    "iface.opening.fit",
    "iface.opening.overlap",
    "iface.lintel.missing",
    "iface.penetration",
];

/// `Number.isFinite(x)` on a JSON value: a finite number (a string is not).
fn fin(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}

/// `mergeInterfaceLimits(over)`: the defaults, with any of the five limits `over` gives as a number of at least zero.
pub fn merge_interface_limits(over: Option<&Value>) -> Value {
    let mut out = interface_limits();
    for k in ["lintelOver", "edge", "head", "tolerance", "sleeveReach"] {
        if let Some(x) = fin(over.and_then(|o| o.get(k))).filter(|x| *x >= 0.0)
            && let Some(m) = out.as_object_mut()
        {
            m.insert(k.into(), json!(x));
        }
    }
    out
}

fn english(key: &str) -> Option<&'static str> {
    Some(match key {
        "iface.opening.novoid" => "{label} has no opening in its wall.",
        "iface.opening.nohost" => "{label} is not in a wall.",
        "iface.opening.fit" => "{label} does not fit inside {wall}: {why}.",
        "iface.opening.overlap" => "{label} and {other} overlap in {wall}.",
        "iface.lintel.missing" => "{label} is {width} mm wide (over {limit} mm) and has no lintel or header, and none is noted.",
        "iface.penetration" => "{service} crosses {host} with no opening or sleeve.",
        "iface.why.start" => "it starts {by} mm before the wall does",
        "iface.why.end" => "it runs {by} mm past the wall's end",
        "iface.why.top" => "it is {by} mm taller than the wall allows",
        "iface.why.base" => "it starts {by} mm below the wall's base",
        "iface.why.size" => "it has no size",
        _ => return None,
    })
}

/// `interfaceWords(key, vars)`: the English sentence of a key (the key itself when there is none), `{name}` filled from `vars`.
pub fn interface_words(key: &str, vars: &Value) -> String {
    let tpl = english(key).unwrap_or(key);
    let mut out = String::new();
    let mut rest = tpl;
    while let Some(i) = rest.find('{') {
        out.push_str(rest.get(..i).unwrap_or(""));
        let after = rest.get(i + 1..).unwrap_or("");
        match after.find('}') {
            Some(j) if after.get(..j).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) => {
                let name = after.get(..j).unwrap_or("");
                match vars.get(name).filter(|v| !v.is_null()) {
                    Some(v) => out.push_str(&to_js_string(v)),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                }
                rest = after.get(j + 1..).unwrap_or("");
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn pair(a: Option<&str>, b: Option<&str>) -> String {
    let mut v = [a.filter(|s| !s.is_empty()).unwrap_or("other"), b.filter(|s| !s.is_empty()).unwrap_or("other")];
    v.sort_by(|x, y| x.encode_utf16().cmp(y.encode_utf16()));
    v.join("|")
}
fn r1(v: f64) -> f64 {
    crate::js::round(v)
}
fn s_or(v: Option<&Value>, d: &str) -> String {
    if truthy(v) { v.map_or_else(|| d.to_string(), to_js_string) } else { d.to_string() }
}

/// An opening with its labels, as `inWall` keeps it.
struct InWall<'a> {
    o: &'a Value,
    me: Value,
    wl: Value,
    wd: String,
}

/// `openingRules(walls, openings, limits)`.
pub fn opening_rules(walls: &[Value], openings: &[Value], limits: Option<&Value>) -> Vec<Value> {
    let l = merge_interface_limits(limits);
    let lim = |k: &str| l.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    let (tol, edge, head, lintel_over) = (lim("tolerance"), lim("edge"), lim("head"), lim("lintelOver"));
    let mut out: Vec<Value> = Vec::new();
    // a Map by id: the last wall of an id wins, and ids compare as JS Map keys (the same kind and value)
    let mut by_id: HashMap<String, &Value> = HashMap::new();
    for w in walls {
        by_id.insert(map_key(w.get("id")), w);
    }
    let mut in_wall: Vec<(String, Vec<InWall>)> = Vec::new();
    for o in openings {
        let label = {
            let l = o.get("label");
            if truthy(l) { s_or(l, "") } else { s_or(o.get("kind"), "Opening") }
        };
        let mut me = Map::new();
        me.insert("id".into(), o.get("id").cloned().unwrap_or(Value::Null));
        me.insert("label".into(), json!(label));
        if truthy(o.get("ref")) {
            me.insert("kind".into(), o.get("ref").cloned().unwrap_or(Value::Null));
        }
        let me = Value::Object(me);
        let host = o.get("host").filter(|h| !h.is_null());
        let w = host.and_then(|h| by_id.get(&map_key(Some(h))).copied());
        let Some(w) = w else {
            out.push(json!({ "code": "iface.opening.nohost", "pair": pair(Some("architecture"), Some("architecture")), "severity": "warning", "about": [me], "vars": { "label": label } }));
            continue;
        };
        let wd = if truthy(w.get("discipline")) { s_or(w.get("discipline"), "architecture") } else { "architecture".to_string() };
        let mut wl = Map::new();
        wl.insert("id".into(), w.get("id").cloned().unwrap_or(Value::Null));
        wl.insert("label".into(), json!(s_or(w.get("label"), "Wall")));
        if truthy(w.get("ref")) {
            wl.insert("kind".into(), w.get("ref").cloned().unwrap_or(Value::Null));
        }
        let wl = Value::Object(wl);
        let wlabel = s_or(w.get("label"), "Wall");
        if o.get("hasVoid") == Some(&Value::Bool(false)) {
            out.push(json!({ "code": "iface.opening.novoid", "pair": pair(Some("architecture"), Some(&wd)), "severity": "warning", "about": [me, wl], "vars": { "label": label } }));
        }
        let (width, height, offset) = (num(o.get("width")), num(o.get("height")), num(o.get("offset")));
        let sill_raw = o.get("sill");
        let sill = num(sill_raw);
        let sill_fin = fin(sill_raw);
        let mut why: Vec<(&str, f64)> = Vec::new();
        if !(width > 0.0) || !(height > 0.0) {
            why.push(("size", 0.0));
        } else {
            let wlen = fin(w.get("length"));
            let wh = fin(w.get("height"));
            if offset < edge - tol {
                why.push(("start", r1(edge - offset)));
            }
            if let Some(wl_len) = wlen
                && offset + width > wl_len - edge + tol
            {
                why.push(("end", r1(offset + width - (wl_len - edge))));
            }
            if sill_fin.is_some() && sill < -tol {
                why.push(("base", r1(-sill)));
            }
            if let (Some(wh), Some(_)) = (wh, sill_fin)
                && wh > 0.0
                && sill + height > wh - head + tol
            {
                why.push(("top", r1(sill + height - (wh - head))));
            }
        }
        for (k, by) in &why {
            let vars = json!({ "by": by, "reason": k });
            let words = interface_words(&format!("iface.why.{k}"), &vars);
            out.push(json!({
                "code": "iface.opening.fit", "pair": pair(Some("architecture"), Some(&wd)), "severity": "warning", "about": [me, wl], "part": k,
                "vars": { "label": label, "wall": wlabel, "why": words, "by": by, "reason": k }
            }));
        }
        let lintel = o.get("lintel").filter(|x| truthy(Some(*x)));
        let has_lintel = lintel.is_some_and(|x| truthy(x.get("element")) || !crate::js::trim(&s_or(x.get("note"), "")).is_empty());
        if width > lintel_over + tol && !has_lintel {
            out.push(json!({
                "code": "iface.lintel.missing", "pair": pair(Some("architecture"), Some("structure")), "severity": "warning", "about": [me, wl],
                "vars": { "label": label, "width": r1(width), "limit": r1(lintel_over) },
                "req": { "op": "<=", "value": r1(lintel_over), "unit": "mm" }, "found": { "value": r1(width), "unit": "mm" }
            }));
        }
        if width > 0.0 {
            let key = map_key(w.get("id"));
            let item = InWall { o, me: me.clone(), wl: wl.clone(), wd: wd.clone() };
            match in_wall.iter_mut().find(|(k, _)| *k == key) {
                Some(e) => e.1.push(item),
                None => in_wall.push((key, vec![item])),
            }
        }
    }
    for (_, mut list) in in_wall {
        list.sort_by(|a, b| ord(num(a.o.get("offset")) - num(b.o.get("offset"))));
        for i in 0..list.len() {
            for j in i + 1..list.len() {
                let (Some(a), Some(b)) = (list.get(i), list.get(j)) else { continue };
                if num(b.o.get("offset")) >= num(a.o.get("offset")) + num(a.o.get("width")) - tol {
                    break;
                }
                let z0 = |x: &InWall| fin(x.o.get("sill")).unwrap_or(0.0);
                let (az0, bz0) = (z0(a), z0(b));
                if crate::js::min(az0 + num(a.o.get("height")), bz0 + num(b.o.get("height"))) - crate::js::max(az0, bz0) <= tol {
                    continue; // one above the other
                }
                let (al, bl) = (a.me.get("label").cloned().unwrap_or(Value::Null), b.me.get("label").cloned().unwrap_or(Value::Null));
                out.push(json!({
                    "code": "iface.opening.overlap", "pair": pair(Some("architecture"), Some(&a.wd)), "severity": "warning", "about": [a.me, b.me, a.wl],
                    "vars": { "label": al, "other": bl, "wall": a.wl.get("label").cloned().unwrap_or(Value::Null) }
                }));
            }
        }
    }
    out
}

/// A `Map` key the way JS compares them: the kind and the value (`1` and `"1"` are two keys; NaN is equal to NaN).
fn map_key(v: Option<&Value>) -> String {
    match v {
        None => "u".into(),
        Some(Value::Null) => "n".into(),
        Some(Value::String(s)) => format!("s{s}"),
        Some(Value::Number(n)) => {
            format!("d{}", n.as_f64().map_or(String::from("NaN"), |x| if x == 0.0 { "0".into() } else { x.to_string() }))
        }
        Some(Value::Bool(b)) => format!("b{b}"),
        Some(o) => format!("o{o}"),
    }
}

fn in_box(p: [f64; 3], b: [f64; 6], reach: f64) -> bool {
    p[0] >= b[0] - reach
        && p[0] <= b[3] + reach
        && p[1] >= b[1] - reach
        && p[1] <= b[4] + reach
        && p[2] >= b[2] - reach
        && p[2] <= b[5] + reach
}
fn arr_n<const N: usize>(v: Option<&Value>) -> Option<[f64; N]> {
    let a = v?.as_array()?;
    let mut out = [f64::NAN; N];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = num(a.get(i));
    }
    Some(out)
}

/// `penetrationRules(crossings, sleeves, limits)`: a service that crosses a host with no opening or sleeve at the crossing.
pub fn penetration_rules(crossings: &[Value], sleeves: &[Value], limits: Option<&Value>) -> Vec<Value> {
    let l = merge_interface_limits(limits);
    let reach = l.get("sleeveReach").and_then(Value::as_f64).unwrap_or(f64::NAN);
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for c in crossings {
        let (Some(service), Some(host)) = (c.get("service").filter(|v| truthy(Some(*v))), c.get("host").filter(|v| truthy(Some(*v))))
        else {
            continue;
        };
        let k = format!("{}|{}", undef(service.get("id")), undef(host.get("id")));
        if !seen.insert(k) {
            continue;
        }
        let at = c.get("at").filter(|v| truthy(Some(*v))).and_then(|v| arr_n::<3>(Some(v)));
        if let Some(at) = at
            && sleeves.iter().any(|s| {
                map_key(s.get("host")) == map_key(host.get("id")) && arr_n::<6>(s.get("box")).is_some_and(|b| in_box(at, b, reach))
            })
        {
            continue;
        }
        let name = |v: &Value, d: &str| {
            let l = v.get("label");
            if truthy(l) { s_or(l, d) } else { s_or(v.get("kind"), d) }
        };
        let (sl, hl) = (name(service, "Service"), name(host, "Element"));
        out.push(json!({
            "code": "iface.penetration", "pair": pair(service.get("discipline").and_then(Value::as_str), host.get("discipline").and_then(Value::as_str)),
            "severity": "warning",
            "about": [{ "id": service.get("id").cloned().unwrap_or(Value::Null), "label": sl }, { "id": host.get("id").cloned().unwrap_or(Value::Null), "label": hl }],
            "vars": { "service": sl, "host": hl }
        }));
    }
    out
}

/// `String(v)` of an id, with `undefined` for a missing one (a template-string join).
fn undef(v: Option<&Value>) -> String {
    v.map_or_else(|| "undefined".to_string(), to_js_string)
}

/// `interfaceProblems(findings, { t, kind })`: the shared problems shape: code `iface.*`, `part` = the pair. `t` is the host's
/// language lookup (key, vars) → text; a text equal to the key counts as no translation.
pub fn interface_problems(findings: &[Value], t: Option<&dyn Fn(&str, &Value) -> String>, kind: &str) -> Vec<Value> {
    let say = |key: &str, vars: &Value| -> String {
        if let Some(t) = t {
            let s = t(key, vars);
            if !s.is_empty() && s != key {
                return s;
            }
        }
        interface_words(key, vars)
    };
    findings
        .iter()
        .map(|f| {
            let mut vars = f.get("vars").cloned().unwrap_or_else(|| json!({}));
            let code = f.get("code").and_then(Value::as_str).unwrap_or("");
            if code == "iface.opening.fit"
                && let Some(t) = t
            {
                let reason = vars.get("reason").map_or_else(|| "undefined".to_string(), to_js_string);
                let key = format!("iface.why.{reason}");
                let w = t(&key, &json!({ "by": vars.get("by").cloned().unwrap_or(Value::Null) }));
                if !w.is_empty()
                    && w != key
                    && let Some(m) = vars.as_object_mut()
                {
                    m.insert("why".into(), json!(w));
                }
            }
            let pr = f.get("pair").and_then(Value::as_str).unwrap_or("");
            let part = match f.get("part").filter(|v| truthy(Some(*v))) {
                Some(p) => format!("{pr}.{}", to_js_string(p)),
                None => pr.to_string(),
            };
            let about: Vec<Value> = f
                .get("about")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|x| {
                            json!({
                                "kind": if truthy(x.get("kind")) { x.get("kind").cloned().unwrap_or(Value::Null) } else { json!(kind) },
                                "id": undef(x.get("id")),
                                "label": if truthy(x.get("label")) { s_or(x.get("label"), "") } else { undef(x.get("id")) }
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let text = say(code, &vars);
            let mut p = Map::new();
            p.insert("code".into(), json!(code));
            p.insert("severity".into(), if truthy(f.get("severity")) { f["severity"].clone() } else { json!("warning") });
            p.insert("part".into(), json!(part));
            p.insert("msg".into(), json!({ "key": code, "vars": vars }));
            p.insert("text".into(), json!(text));
            p.insert("about".into(), Value::Array(about));
            p.insert("source".into(), json!({ "name": format!("interfaces {pr}") }));
            if let Some(r) = f.get("req").filter(|v| truthy(Some(*v))) {
                p.insert("req".into(), r.clone());
            }
            if let Some(r) = f.get("found").filter(|v| truthy(Some(*v))) {
                p.insert("found".into(), r.clone());
            }
            Value::Object(p)
        })
        .collect()
}

/// `byPair(findings)`: how many findings each discipline pair has: `[{ pair, n, codes: { code: n } }]` sorted by pair.
pub fn by_pair(findings: &[Value]) -> Vec<Value> {
    let mut m: Vec<(String, f64, Vec<(String, f64)>)> = Vec::new();
    for f in findings {
        let pr = f.get("pair").map_or_else(|| "undefined".to_string(), to_js_string);
        let code = f.get("code").map_or_else(|| "undefined".to_string(), to_js_string);
        let e = match m.iter_mut().find(|e| e.0 == pr) {
            Some(e) => e,
            None => {
                m.push((pr.clone(), 0.0, Vec::new()));
                let n = m.len() - 1;
                &mut m[n]
            }
        };
        e.1 += 1.0;
        match e.2.iter_mut().find(|c| c.0 == code) {
            Some(c) => c.1 += 1.0,
            None => e.2.push((code, 1.0)),
        }
    }
    m.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    m.into_iter()
        .map(|(pair, n, codes)| {
            let mut c = Map::new();
            for (k, v) in codes {
                c.insert(k, json!(v));
            }
            json!({ "pair": pair, "n": n, "codes": Value::Object(c) })
        })
        .collect()
}

/// `dcInterfaceInput(state)`: DetailCraft's walls with openings, read into the plain shapes the rules take: framed wall panels
/// (`state.framing.panels`, kind wall; an opening `{ x, width, height, sill }` and the panel's header over every opening) and
/// reinforced concrete walls (`state.rc.elements`, kind wall; an opening `{ at, sill, w, h }` with trimmer bars round it).
pub fn dc_interface_input(state: &Value) -> (Vec<Value>, Vec<Value>) {
    let (mut walls, mut openings) = (Vec::new(), Vec::new());
    let list = |p: &str| state.pointer(p).and_then(Value::as_array).cloned().unwrap_or_default();
    for p in list("/framing/panels") {
        if p.get("kind").and_then(Value::as_str) != Some("wall") {
            continue;
        }
        let id = format!("panel:{}", undef(p.get("id")));
        let name = if truthy(p.get("name")) { s_or(p.get("name"), "") } else { undef(p.get("id")) };
        walls.push(json!({ "id": id, "ref": "panel", "label": name, "length": p.get("length").cloned(), "height": p.get("height").cloned(), "discipline": "structure" }));
        for (i, o) in
            p.get("openings").filter(|v| truthy(Some(*v))).and_then(Value::as_array).cloned().unwrap_or_default().iter().enumerate()
        {
            let sill = if truthy(o.get("sill")) { o["sill"].clone() } else { json!(0) };
            openings.push(json!({
                "id": format!("{id}:o{}", i + 1), "ref": "panel", "label": format!("{name} opening {}", i + 1), "kind": "opening", "host": id, "hasVoid": true,
                "offset": o.get("x").cloned(), "width": o.get("width").cloned(), "sill": sill, "height": o.get("height").cloned(),
                "lintel": if truthy(p.get("headerSize")) { json!({ "element": true }) } else { Value::Null }
            }));
        }
    }
    for e in list("/rc/elements") {
        let (Some(a), Some(b)) = (e.get("a").and_then(Value::as_array), e.get("b").and_then(Value::as_array)) else { continue };
        if e.get("kind").and_then(Value::as_str) != Some("wall") {
            continue;
        }
        let id = e.get("id").cloned().unwrap_or(Value::Null);
        let name = if truthy(e.get("name")) {
            s_or(e.get("name"), "")
        } else if truthy(e.get("mark")) {
            s_or(e.get("mark"), "")
        } else {
            undef(e.get("id"))
        };
        let len = crate::js::hypot(num(b.first()) - num(a.first()), num(b.get(1)) - num(a.get(1)));
        walls.push(json!({
            "id": id, "ref": "rc", "label": name, "length": crate::js::jnum(len),
            "height": crate::js::jnum(num(e.get("z1")) - num(e.get("z0"))), "discipline": "structure"
        }));
        let idt = undef(e.get("id"));
        for (i, o) in e.get("open").filter(|v| truthy(Some(*v))).and_then(Value::as_array).cloned().unwrap_or_default().iter().enumerate() {
            let sill = if truthy(o.get("sill")) { o["sill"].clone() } else { json!(0) };
            let trim = e.get("trim").filter(|v| !v.is_null()).and_then(|t| t.get("bar"));
            openings.push(json!({
                "id": format!("{idt}:o{}", i + 1), "ref": "rc", "label": format!("{name} opening {}", i + 1), "kind": "opening", "host": id, "hasVoid": true,
                "offset": o.get("at").cloned(), "width": o.get("w").cloned(), "sill": sill, "height": o.get("h").cloned(),
                "lintel": if truthy(trim) { json!({ "element": true }) } else { Value::Null }
            }));
        }
    }
    (walls, openings)
}

/// What `dcInterfaces` answers: the findings, the problems about DetailCraft's own objects, the findings per pair and how many
/// openings were checked.
#[derive(Debug, Clone)]
pub struct DcInterfaces {
    pub findings: Vec<Value>,
    pub problems: Vec<Value>,
    pub pairs: Vec<Value>,
    pub checked: usize,
}

/// `dcInterfaces(state, { limits, t })`: the rules over DetailCraft's walls with openings. An opening is not an object DetailCraft
/// can pick: a finding points at its wall (the `panel:` prefix off), and the problem's `part` says which opening.
pub fn dc_interfaces(state: &Value, limits: Option<&Value>, t: Option<&dyn Fn(&str, &Value) -> String>) -> DcInterfaces {
    let (walls, openings) = dc_interface_input(state);
    let findings = opening_rules(&walls, &openings, limits);
    let pointed: Vec<Value> = findings
        .iter()
        .map(|f| {
            let mut f = f.clone();
            if let Some(about) = f.get("about").and_then(Value::as_array) {
                let kept: Vec<Value> = about
                    .iter()
                    .filter(|a| !is_opening_id(&undef(a.get("id"))))
                    .map(|a| {
                        let mut a = a.clone();
                        let id = undef(a.get("id"));
                        if let Some(m) = a.as_object_mut() {
                            m.insert("id".into(), json!(id.strip_prefix("panel:").unwrap_or(&id)));
                        }
                        a
                    })
                    .collect();
                if let Some(m) = f.as_object_mut() {
                    m.insert("about".into(), Value::Array(kept));
                }
            }
            f
        })
        .collect();
    let mut problems = interface_problems(&pointed, t, "element");
    for (p, f) in problems.iter_mut().zip(&findings) {
        let first = f.get("about").and_then(|a| a.get(0)).and_then(|a| a.get("id")).map_or_else(|| "undefined".to_string(), to_js_string);
        let tail = match first.rfind(":o") {
            Some(i) => first.get(i + 2..).unwrap_or(""),
            None => first.as_str(),
        };
        let part = p.get("part").map_or_else(String::new, to_js_string);
        // replace(/^.*:o/, 'o'): everything up to the last ':o' becomes 'o'
        let which = if first.contains(":o") { format!("o{tail}") } else { first.clone() };
        if let Some(m) = p.as_object_mut() {
            m.insert("part".into(), json!(format!("{part}.{which}")));
        }
    }
    DcInterfaces { pairs: by_pair(&findings), checked: openings.len(), problems, findings }
}

/// `/:o\d+$/`.
fn is_opening_id(s: &str) -> bool {
    match s.rfind(":o") {
        Some(i) => {
            let d = s.get(i + 2..).unwrap_or("");
            !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())
        }
        None => false,
    }
}
