//! team-lines.js (0.17.0): feature lines shared between the drawings of one team (the site's SharedLines service,
//! `/api/v1/team/lines`). No page, no network: the host hands in a [`Transport`] (in Studio, the desktop shell's cloud request,
//! where the sign-in stays). Arcs are sent as chords (the format is points only; `chords` says so) and units travel as
//! `geometry.style` "units=ft|m". Results are `{ ok, code, message }` objects as in the JS; `code` is the server's
//! (teamwork_closed, not_found, forbidden, invalid, throttled ...) or "offline" / "no_file".
//!
//! One difference: where the JS reads a field of a malformed server reply and throws a TypeError (a `line` missing from a
//! successful `create` / `update` / `pull`), the answer here is `{ ok: false, code: "invalid" }`.

use serde_json::{Map, Value, json};

use crate::geo::P3;
use crate::js::{self, jnum, slice16_range, str_to_number, string_or_empty, to_js_string, truthy};
use crate::re;

const FT: f64 = 0.3048;

/// `UUID_RE.test(s)`.
pub fn is_uuid(s: &str) -> bool {
    js::test(re!("^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$", i), s)
}

/// `Number.parseInt(v, 10)`.
fn parse_int10(v: &Value) -> f64 {
    let s = to_js_string(v);
    let s = js::trim(&s);
    let (neg, rest) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    let n = str_to_number(&digits);
    if neg { -n } else { n }
}

/// `cleanShared(o)`: `{ uuid, revision }` from untrusted data, or None.
pub fn clean_shared(o: Option<&Value>) -> Option<Value> {
    let o = o.filter(|o| o.is_object() || o.is_array())?;
    let uuid = if truthy(o.get("uuid")) { string_or_empty(o.get("uuid")) } else { String::new() };
    if !is_uuid(&uuid) {
        return None;
    }
    let rev = o.get("revision").map_or(f64::NAN, parse_int10);
    let ok = rev.is_finite() && rev >= 1.0 && rev < 1e9;
    Some(json!({ "uuid": uuid.to_lowercase(), "revision": if ok { rev } else { 1.0 } }))
}

/// A feature line as the team calls need it.
#[derive(Clone, Debug, Default)]
pub struct TeamFeature {
    pub name: String,
    pub pts: Vec<P3>,
    /// The bulge of each point's segment to the next (0 = straight).
    pub bulges: Vec<f64>,
    pub closed: bool,
    /// `f.shared`, untrusted.
    pub shared: Option<Value>,
}

fn num_json(x: f64) -> Value {
    if x.is_finite() { jnum(x) } else { Value::Null }
}

/// `toGeometry(f, units)`: `{ geometry: { points, closed, style }, chords }` (arcs become chords within 0.01).
pub fn to_geometry(f: &TeamFeature, units: &str) -> (Value, bool) {
    let arcs = f.bulges.iter().any(|b| *b != 0.0 && !b.is_nan());
    let pts: Vec<P3> = if arcs {
        let mut padded = f.bulges.clone();
        padded.resize(f.pts.len(), 0.0);
        crate::featureline::flatten_bulged(&f.pts, &padded, f.closed).iter().map(|p| P3 { x: p.x, y: p.y, z: p.z }).collect()
    } else {
        f.pts.clone()
    };
    let points: Vec<Value> = pts.iter().map(|p| json!([num_json(p.x), num_json(p.y), num_json(p.z)])).collect();
    (json!({ "points": points, "closed": f.closed, "style": format!("units={}", if units == "m" { "m" } else { "ft" }) }), arcs)
}

/// `fromGeometry(geo, units)`: `(pts, closed)` in `units` (a line made in the other unit is scaled), None when it is not usable.
pub fn from_geometry(geo: Option<&Value>, units: &str) -> Option<(Vec<P3>, bool)> {
    let geo = geo?;
    let points = geo.get("points")?.as_array().filter(|a| a.len() >= 2)?;
    let style = if truthy(geo.get("style")) { string_or_empty(geo.get("style")) } else { String::new() };
    let from = js::exec(re!("units=(ft|m)\\b"), &style).and_then(|c| c.get(1).cloned().flatten()).unwrap_or_else(|| units.to_string());
    let k = if from == units {
        1.0
    } else if from == "m" {
        1.0 / FT
    } else {
        FT
    };
    let mut pts = Vec::new();
    for p in points {
        let a = p.as_array().filter(|a| a.len() >= 2)?;
        if !a.iter().all(|v| v.as_f64().is_some_and(f64::is_finite)) {
            return None;
        }
        let g = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(0.0);
        pts.push(P3 { x: g(0) * k, y: g(1) * k, z: g(2) * k });
    }
    let closed = truthy(geo.get("closed")) && pts.len() >= 3;
    Some((pts, closed))
}

/// `encodeURIComponent(s)`.
pub fn encode_uri_component(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')') {
            o.push(char::from(b));
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}
/// `qs({ ... })`: the pairs whose value is not empty, as a query string.
pub fn qs(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{}={}", encode_uri_component(k), encode_uri_component(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// `request({ method, path, body, contentType })`.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub body: Option<Vec<u8>>,
    pub content_type: Option<String>,
}
/// `{ status, json() }`: `json` None when the body is not JSON.
#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    pub json: Option<Value>,
}
/// A request that threw: `e.code` and `e.message`.
#[derive(Clone, Debug)]
pub struct TransportError {
    pub code: Option<String>,
    pub message: String,
}
/// The host's way to the site.
pub trait Transport {
    fn request(&mut self, r: &Request) -> Result<Response, TransportError>;
}

enum Called {
    Ok(Value),
    Err { code: String, message: Value },
}

/// `createTeamLines({ request, drawing, units })`.
pub struct TeamLines<T: Transport> {
    send: Option<T>,
    ctx: Option<Map<String, Value>>,
    id: String,
    units: Box<dyn Fn() -> String>,
}

fn ok_with(extra: Value) -> Value {
    let mut o = Map::new();
    o.insert("ok".into(), Value::Bool(true));
    if let Value::Object(m) = extra {
        o.extend(m);
    }
    Value::Object(o)
}
fn fail(code: &str, message: Value) -> Value {
    json!({ "ok": false, "code": code, "message": message })
}
fn invalid(msg: &str) -> Value {
    fail("invalid", json!(msg))
}

impl<T: Transport> TeamLines<T> {
    pub fn new(send: Option<T>, drawing: &str, units: Box<dyn Fn() -> String>) -> Self {
        let id = if is_uuid(drawing) { drawing.to_lowercase() } else { String::new() };
        TeamLines { send, ctx: None, id, units }
    }
    /// `tl.drawing`.
    pub fn drawing(&self) -> &str {
        &self.id
    }
    /// `tl.available()`.
    pub fn available(&self) -> bool {
        self.send.is_some()
    }
    /// `tl.setRequest(fn)`.
    pub fn set_request(&mut self, send: Option<T>) {
        self.send = send;
        self.ctx = None;
    }

    fn call(&mut self, method: &str, path: &str, body: Option<Value>) -> Result<Called, Value> {
        let Some(send) = self.send.as_mut() else {
            return Err(fail("offline", json!("Not signed in here.")));
        };
        let req = Request {
            method: method.to_string(),
            path: path.to_string(),
            body: body.as_ref().and_then(|b| serde_json::to_vec(b).ok()),
            content_type: body.as_ref().map(|_| "application/json".to_string()),
        };
        let res = match send.request(&req) {
            Ok(r) => r,
            Err(e) => {
                let code = if e.code.as_deref() == Some("not_allowed") { "not_allowed" } else { "offline" };
                return Err(fail(code, json!(e.message)));
            }
        };
        if (200..300).contains(&res.status) {
            let data = res.json.as_ref().and_then(|j| j.get("data")).filter(|d| truthy(Some(d))).cloned().unwrap_or_else(|| json!({}));
            return Ok(Called::Ok(data));
        }
        let j = res.json.as_ref();
        let pick = |k: &str| j.and_then(|j| j.get(k)).filter(|v| truthy(Some(v)));
        let code = match pick("code").or_else(|| pick("error")) {
            Some(c) => to_js_string(c),
            None if res.status == 429 => "throttled".into(),
            None if res.status >= 500 => "server".into(),
            None => "error".into(),
        };
        let message = pick("message").cloned().unwrap_or_else(|| json!(""));
        Ok(Called::Err { code, message })
    }
    /// `call()` then the failure as the JS result object.
    fn call_ok(&mut self, method: &str, path: &str, body: Option<Value>) -> Result<Value, Value> {
        match self.call(method, path, body)? {
            Called::Ok(d) => Ok(d),
            Called::Err { code, message } => Err(bad(&code, &message)),
        }
    }
    fn no_file(&self) -> Option<Value> {
        if self.id.is_empty() { Some(fail("no_file", json!("This file is not in the cloud."))) } else { None }
    }

    /// `tl.context()`: which project this file is in.
    pub fn context(&mut self) -> Value {
        if let Some(n) = self.no_file() {
            return n;
        }
        if let Some(c) = &self.ctx {
            return ok_with(Value::Object(c.clone()));
        }
        let path = format!("/api/v1/sync/versions?{}", qs(&[("drawing", &self.id)]));
        let data = match self.call_ok("GET", &path, None) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let d = data.get("drawing").filter(|d| truthy(Some(d))).cloned().unwrap_or_else(|| json!({}));
        let project = string_or_empty(d.get("project"));
        if !is_uuid(&project) {
            return fail("not_found", json!("This file has no project."));
        }
        let mut c = Map::new();
        c.insert("project".into(), json!(project));
        c.insert("projectName".into(), json!(string_or_empty(d.get("project_name"))));
        c.insert("canEdit".into(), json!(d.get("can_edit") == Some(&Value::Bool(true))));
        self.ctx = Some(c.clone());
        ok_with(Value::Object(c))
    }

    /// `tl.list()`: the project's shared lines and every team line this drawing follows.
    pub fn list(&mut self) -> Value {
        let c = self.context();
        if c.get("ok") != Some(&Value::Bool(true)) {
            return c;
        }
        let project = string_or_empty(c.get("project"));
        let a = self.call_ok("GET", &format!("/api/v1/team/lines?{}", qs(&[("project", &project)])), None);
        let id = self.id.clone();
        let b = self.call_ok("GET", &format!("/api/v1/team/lines?{}", qs(&[("drawing", &id)])), None);
        let a = match a {
            Ok(a) => a,
            Err(e) => return e,
        };
        let b = match b {
            Ok(b) => b,
            Err(e) => return e,
        };
        let empty = Vec::new();
        let key = |x: &Value| x.get("uuid").map_or_else(|| "undefined".to_string(), Value::to_string);
        let following: Vec<(String, &Value)> =
            b.get("following").and_then(Value::as_array).unwrap_or(&empty).iter().map(|x| (key(x), x)).collect();
        let mut seen: Vec<String> = Vec::new();
        let mut lines = Vec::new();
        let spread = |l: &Value, f: bool, behind: bool| {
            let mut o = l.as_object().cloned().unwrap_or_default();
            o.insert("following".into(), json!(f));
            o.insert("behind".into(), json!(behind));
            Value::Object(o)
        };
        for l in a.get("lines").and_then(Value::as_array).unwrap_or(&empty) {
            let k = key(l);
            seen.push(k.clone());
            let f = following.iter().rev().find(|(fk, _)| *fk == k).map(|(_, f)| *f);
            lines.push(spread(l, f.is_some(), f.is_some_and(|f| truthy(f.get("behind")))));
        }
        // a line of another project of the team (the Map keeps the last of equal keys, in first-seen order)
        let mut done: Vec<String> = Vec::new();
        for (k, _) in &following {
            if done.contains(k) {
                continue;
            }
            done.push(k.clone());
            let f = following.iter().rev().find(|(fk, _)| fk == k).map(|(_, f)| *f);
            if let Some(f) = f
                && !seen.contains(k)
            {
                lines.push(spread(f, true, truthy(f.get("behind"))));
            }
        }
        json!({ "ok": true, "lines": lines })
    }

    fn units(&self) -> String {
        (self.units)()
    }

    /// `tl.share(f)`: publish one feature line; this drawing follows it.
    pub fn share(&mut self, f: &TeamFeature) -> Value {
        let c = self.context();
        if c.get("ok") != Some(&Value::Bool(true)) {
            return c;
        }
        if c.get("canEdit") != Some(&Value::Bool(true)) {
            return fail("forbidden", json!("You can only view this file."));
        }
        let (geometry, chords) = to_geometry(f, &self.units());
        let body = json!({ "action": "create", "project": c["project"], "name": f.name, "geometry": geometry });
        let data = match self.call_ok("POST", "/api/v1/team/lines", Some(body)) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let Some(line) = data.get("line").filter(|l| l.is_object()) else { return invalid("The site's answer has no line.") };
        let shared = clean_shared(Some(&json!({ "uuid": line.get("uuid"), "revision": line.get("revision") })));
        let fo =
            self.call_ok("POST", "/api/v1/team/lines", Some(json!({ "action": "follow", "drawing": self.id, "line": line.get("uuid") })));
        if let Err(mut e) = fo {
            if let Some(o) = e.as_object_mut() {
                o.insert("shared".into(), shared.unwrap_or(Value::Null));
            }
            return e;
        }
        json!({ "ok": true, "shared": shared, "chords": chords })
    }

    /// `tl.push(f)`: send a changed line (revision + 1; followers are told).
    pub fn push(&mut self, f: &TeamFeature) -> Value {
        let Some(s) = clean_shared(f.shared.as_ref()) else { return invalid("This line is not shared yet.") };
        if let Some(n) = self.no_file() {
            return n;
        }
        let (geometry, chords) = to_geometry(f, &self.units());
        let body = json!({ "action": "update", "line": s["uuid"], "geometry": geometry, "name": f.name });
        let data = match self.call_ok("POST", "/api/v1/team/lines", Some(body)) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let Some(line) = data.get("line").filter(|l| l.is_object()) else { return invalid("The site's answer has no line.") };
        // this drawing is up to date with what it just sent
        let _ = self.call("POST", "/api/v1/team/lines", Some(json!({ "action": "pull", "drawing": self.id, "line": s["uuid"] })));
        let notified = data.get("notified").filter(|n| !n.is_null()).cloned().unwrap_or_else(|| json!(0));
        json!({ "ok": true, "shared": clean_shared(Some(&json!({ "uuid": s["uuid"], "revision": line.get("revision") }))), "chords": chords, "notified": notified })
    }

    fn taken(&self, line: &Value, shared: Option<Value>, fallback_name: &str) -> Value {
        let units = self.units();
        let geo = from_geometry(line.get("geometry"), &units);
        let Some((pts, closed)) = geo else { return invalid("The line has no usable geometry.") };
        let name = if truthy(line.get("name")) { string_or_empty(line.get("name")) } else { fallback_name.to_string() };
        let pts: Vec<Value> = pts.iter().map(|p| json!({ "x": num_json(p.x), "y": num_json(p.y), "z": num_json(p.z) })).collect();
        json!({ "ok": true, "feature": { "name": slice16_range(&name, 0, Some(120)), "pts": pts, "closed": closed }, "shared": shared })
    }

    /// `tl.place(uuid)`: follow a team line and take its geometry.
    pub fn place(&mut self, line_uuid: &str) -> Value {
        if let Some(n) = self.no_file() {
            return n;
        }
        if !is_uuid(line_uuid) {
            return invalid("No such line.");
        }
        let id = self.id.clone();
        if let Err(e) = self.call_ok("POST", "/api/v1/team/lines", Some(json!({ "action": "follow", "drawing": id, "line": line_uuid }))) {
            return e;
        }
        let data = match self.call_ok("POST", "/api/v1/team/lines", Some(json!({ "action": "pull", "drawing": id, "line": line_uuid }))) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let Some(line) = data.get("line").filter(|l| l.is_object()) else { return invalid("The site's answer has no line.") };
        let shared = clean_shared(Some(&json!({ "uuid": line_uuid, "revision": line.get("revision") })));
        self.taken(line, shared, "")
    }

    /// `tl.pull(f)`: take the newest geometry of a followed line.
    pub fn pull(&mut self, f: &TeamFeature) -> Value {
        let Some(s) = clean_shared(f.shared.as_ref()) else { return invalid("This line is not shared.") };
        if let Some(n) = self.no_file() {
            return n;
        }
        let id = self.id.clone();
        let data = match self.call_ok("POST", "/api/v1/team/lines", Some(json!({ "action": "pull", "drawing": id, "line": s["uuid"] }))) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let Some(line) = data.get("line").filter(|l| l.is_object()) else { return invalid("The site's answer has no line.") };
        let shared = clean_shared(Some(&json!({ "uuid": s["uuid"], "revision": line.get("revision") })));
        self.taken(line, shared, &f.name)
    }

    /// `tl.stop(f)`: stop following (the line stays in the drawing, unlinked).
    pub fn stop(&mut self, f: &TeamFeature) -> Value {
        let Some(s) = clean_shared(f.shared.as_ref()) else { return json!({ "ok": true }) };
        if let Some(n) = self.no_file() {
            return n;
        }
        let id = self.id.clone();
        match self.call_ok("POST", "/api/v1/team/lines", Some(json!({ "action": "unfollow", "drawing": id, "line": s["uuid"] }))) {
            Ok(_) => json!({ "ok": true }),
            Err(e) => e,
        }
    }
}

/// `bad(r)`: a failed call as the result object.
fn bad(code: &str, message: &Value) -> Value {
    fail(code, if truthy(Some(message)) { message.clone() } else { json!("") })
}
