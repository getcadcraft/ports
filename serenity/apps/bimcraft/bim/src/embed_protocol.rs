//! `embed-protocol.js` (MW.1214): the messages between BimCraft in a frame and the web page around it. DOM-free. The
//! envelope, the version, the error codes and the origin checks are those of the drawing app's frame; the message
//! table is this app's own.
//!
//! Every message is `{ cadcraft: 'embed', v: 1 or 2, id, type, ... }`; an answer carries the asker's id. Messages are
//! JSON values. A byte payload cannot be JSON, so a message carries it as `{"$arraybuffer": n}` (an `ArrayBuffer` of n
//! bytes) or `{"$view": n}` (a typed array or DataView of n bytes).
//!
//! [`origin_of`], [`check_origin`], [`clean_origins`], [`is_envelope`], [`make`], [`ids_allowed`],
//! [`check_page_message`], [`check_frame_message`], [`url_allowed`], [`contract`].
//!
//! `origin_of` follows the WHATWG URL parser for http and https addresses with ASCII host names, IPv4 and IPv6 hosts; a
//! host with non-ASCII letters (an internationalised name, which the browser turns into punycode) gives '' here.

use serde_json::{Map, Value as J, json};

use crate::jsv::{get, jstr};

pub const NAME: &str = "cadcraft.embed";
pub const MARK: &str = "embed";
/// 2 adds edit mode (MW.1673). A page speaking 1 is still served and is answered in 1.
pub const VERSION: u32 = 2;
pub const VERSIONS: [u32; 2] = [1, 2];
pub const SAVE_FORMATS: [&str; 2] = ["ifc", "ifcxml"];
pub const MODES: [&str; 2] = ["view", "edit"];
/// Largest model taken from a page or an address, in bytes.
pub const MAX_BYTES: u64 = 150 * 1024 * 1024;
pub const MAX_NAME: usize = 255;
pub const MAX_VIEW_NAME: usize = 255;
pub const MAX_IDS: usize = 5000;
pub const MAX_ID_LEN: usize = 64;
pub const MAX_EVENT_IDS: usize = 200;
pub const MAX_LIST: usize = 500;
pub const MAX_COORD: f64 = 1e9;
pub const REQUEST_TIMEOUT_MS: u32 = 30000;

/// The messages a page may send, in table order, with the frame modes each is answered in; the flag is `download`
/// ('in view mode only when the address has download=1').
pub const PAGE_TO_FRAME: [(&str, &[&str], bool); 15] = [
    ("hello", &["view", "edit"], false),
    ("open", &["view", "edit"], false),
    ("fit", &["view", "edit"], false),
    ("levels", &["view", "edit"], false),
    ("views", &["view", "edit"], false),
    ("view", &["view", "edit"], false),
    ("camera", &["view", "edit"], false),
    ("setCamera", &["view", "edit"], false),
    ("select", &["view", "edit"], false),
    ("hide", &["view", "edit"], false),
    ("isolate", &["view", "edit"], false),
    ("showAll", &["view", "edit"], false),
    ("mode", &["view", "edit"], false),
    ("get", &["view", "edit"], true),
    ("saved", &["edit"], false),
];
pub const FRAME_TO_PAGE: [&str; 12] =
    ["ready", "opened", "selection", "view", "error", "ack", "views", "levels", "camera", "changed", "save", "got"];
pub const ERROR_CODES: [&str; 9] = ["unknown", "version", "mode", "refused", "bad", "fetch", "toobig", "format", "timeout"];

/// `isPageType(type)`.
pub fn is_page_type(t: &str) -> bool {
    PAGE_TO_FRAME.iter().any(|p| p.0 == t)
}

// ---- origins ------------------------------------------------------------------------------------------------------------

fn parse_ipv4_number(s: &str) -> Option<u64> {
    if s.is_empty() {
        return None;
    }
    let (digits, radix) = if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        (h, 16)
    } else if s.len() > 1 && s.starts_with('0') {
        (&s[1..], 8)
    } else {
        (s, 10)
    };
    if digits.is_empty() {
        return Some(0);
    }
    u64::from_str_radix(digits, radix).ok()
}

/// The WHATWG IPv4 parser: Some(Ok(address)) for an IPv4 host, Some(Err) a failure, None when the host is not a number.
fn ipv4_host(host: &str) -> Option<Result<String, ()>> {
    let mut parts: Vec<&str> = host.split('.').collect();
    if parts.last() == Some(&"") {
        if parts.len() == 1 {
            return None;
        }
        parts.pop();
    }
    let last = parts.last().copied().unwrap_or("");
    let numeric_last = !last.is_empty() && last.bytes().all(|b| b.is_ascii_digit());
    let hex_last = (last.starts_with("0x") || last.starts_with("0X")) && last[2..].bytes().all(|b| b.is_ascii_hexdigit());
    if !(numeric_last || hex_last) {
        return None;
    }
    if parts.len() > 4 {
        return Some(Err(()));
    }
    let mut nums: Vec<u64> = Vec::new();
    for p in &parts {
        match parse_ipv4_number(p) {
            Some(n) => nums.push(n),
            None => return Some(Err(())),
        }
    }
    let n_len = nums.len();
    if nums[..n_len - 1].iter().any(|n| *n > 255) {
        return Some(Err(()));
    }
    let max = 256u64.checked_pow(u32::try_from(5 - n_len).unwrap_or(1)).unwrap_or(u64::MAX);
    if nums[n_len - 1] >= max {
        return Some(Err(()));
    }
    let mut ipv4 = nums[n_len - 1];
    for (i, n) in nums[..n_len - 1].iter().enumerate() {
        ipv4 += n * 256u64.pow(u32::try_from(3 - i).unwrap_or(0));
    }
    Some(Ok(format!("{}.{}.{}.{}", (ipv4 >> 24) & 255, (ipv4 >> 16) & 255, (ipv4 >> 8) & 255, ipv4 & 255)))
}

fn parse_ipv6(s: &str) -> Option<String> {
    let b: Vec<char> = s.chars().collect();
    let mut addr = [0u16; 8];
    let (mut piece, mut compress): (usize, Option<usize>) = (0, None);
    let mut p = 0;
    if b.first() == Some(&':') {
        if b.get(1) != Some(&':') {
            return None;
        }
        p = 2;
        piece = 1;
        compress = Some(1);
    }
    while p < b.len() {
        if piece == 8 {
            return None;
        }
        if b[p] == ':' {
            if compress.is_some() {
                return None;
            }
            p += 1;
            piece += 1;
            compress = Some(piece);
            continue;
        }
        let (mut value, mut length) = (0u32, 0);
        while length < 4 && p < b.len() && b[p].is_ascii_hexdigit() {
            value = value * 16 + b[p].to_digit(16)?;
            p += 1;
            length += 1;
        }
        if p < b.len() && b[p] == '.' {
            if length == 0 {
                return None;
            }
            p -= length;
            if piece > 6 {
                return None;
            }
            let mut seen = 0;
            while p < b.len() {
                let mut v4: Option<u32> = None;
                if seen > 0 {
                    if b[p] == '.' && seen < 4 {
                        p += 1;
                    } else {
                        return None;
                    }
                }
                if p >= b.len() || !b[p].is_ascii_digit() {
                    return None;
                }
                while p < b.len() && b[p].is_ascii_digit() {
                    let n = b[p].to_digit(10)?;
                    v4 = match v4 {
                        None => Some(n),
                        Some(0) => return None,
                        Some(x) => Some(x * 10 + n),
                    };
                    if v4? > 255 {
                        return None;
                    }
                    p += 1;
                }
                addr[piece] = u16::try_from(u32::from(addr[piece]) * 0x100 + v4?).ok()?;
                seen += 1;
                if seen == 2 || seen == 4 {
                    piece += 1;
                }
            }
            if seen != 4 {
                return None;
            }
            break;
        } else if p < b.len() && b[p] == ':' {
            p += 1;
            if p >= b.len() {
                return None;
            }
        } else if p < b.len() {
            return None;
        }
        addr[piece] = u16::try_from(value).ok()?;
        piece += 1;
    }
    if let Some(c) = compress {
        let mut swaps = piece - c;
        piece = 7;
        while piece != 0 && swaps > 0 {
            let other = c + swaps - 1;
            addr.swap(piece, other);
            piece -= 1;
            swaps -= 1;
        }
    } else if piece != 8 {
        return None;
    }
    // serialise: the first longest run of two or more zero pieces becomes '::'
    let (mut best, mut best_len, mut i) = (None, 0, 0);
    while i < 8 {
        if addr[i] == 0 {
            let start = i;
            while i < 8 && addr[i] == 0 {
                i += 1;
            }
            if i - start > best_len && i - start > 1 {
                best = Some(start);
                best_len = i - start;
            }
        } else {
            i += 1;
        }
    }
    let mut out = String::new();
    let mut ignore0 = false;
    for (i, v) in addr.iter().enumerate() {
        if ignore0 && *v == 0 {
            continue;
        }
        ignore0 = false;
        if best == Some(i) {
            out.push_str(if i == 0 { "::" } else { ":" });
            ignore0 = true;
            continue;
        }
        out.push_str(&format!("{v:x}"));
        if i != 7 {
            out.push(':');
        }
    }
    Some(format!("[{out}]"))
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() + 0 && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `originOf(url)`: the origin of an address, or '' when it is not an http(s) one.
pub fn origin_of(url: &str) -> String {
    origin_parts(url).unwrap_or_default()
}

fn origin_parts(url: &str) -> Option<String> {
    let t = url.trim_matches(|c: char| (c as u32) <= 0x20);
    let s: String = t.chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
    let colon = s.find(':')?;
    let scheme = &s[..colon];
    let mut sc = scheme.chars();
    if !sc.next()?.is_ascii_alphabetic() || !sc.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let rest = s[colon + 1..].trim_start_matches(['/', '\\']);
    let end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    let mut auth = &rest[..end];
    if let Some(at) = auth.rfind('@') {
        auth = &auth[at + 1..];
        if auth.is_empty() {
            return None;
        }
    }
    let (host_s, port_s) = if auth.starts_with('[') {
        let close = auth.find(']')?;
        let after = &auth[close + 1..];
        match after.strip_prefix(':') {
            Some(p) => (&auth[..=close], Some(p)),
            None if after.is_empty() => (&auth[..=close], None),
            None => return None,
        }
    } else {
        match auth.find(':') {
            Some(i) => (&auth[..i], Some(&auth[i + 1..])),
            None => (auth, None),
        }
    };
    let default_port: u32 = if scheme == "https" { 443 } else { 80 };
    let port: Option<u32> = match port_s {
        None | Some("") => None,
        Some(p) => {
            if !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let n: u32 = p.trim_start_matches('0').parse().ok().or(if p.bytes().all(|b| b == b'0') { Some(0) } else { None })?;
            if n > 65535 {
                return None;
            }
            Some(n)
        }
    };
    if host_s.is_empty() {
        return None;
    }
    let host = if host_s.starts_with('[') {
        parse_ipv6(&host_s[1..host_s.len() - 1])?
    } else {
        let decoded = percent_decode(host_s)?;
        if !decoded.is_ascii() || decoded.is_empty() {
            return None;
        }
        let lower = decoded.to_ascii_lowercase();
        if lower.bytes().any(|b| {
            b <= 0x1f
                || b == 0x7f
                || matches!(b, b' ' | b'#' | b'%' | b'/' | b':' | b'<' | b'>' | b'?' | b'@' | b'[' | b'\\' | b']' | b'^' | b'|')
        }) {
            return None;
        }
        match ipv4_host(&lower) {
            Some(Ok(a)) => a,
            Some(Err(())) => return None,
            None => lower,
        }
    };
    let shown = port.filter(|p| *p != default_port).map_or(String::new(), |p| format!(":{p}"));
    Some(format!("{scheme}://{host}{shown}"))
}

/// `checkOrigin(origin, allowed, own)`: is `origin` the frame's own or exactly one of `allowed`? A look-alike, 'null',
/// '*' and an empty list never match. `origin` and `allowed` are as the message carried them.
pub fn check_origin(origin: &J, allowed: &J, own: &str) -> bool {
    let J::String(o) = origin else { return false };
    if o.is_empty() || o == "null" || o == "*" {
        return false;
    }
    if !own.is_empty() && o == own {
        return true;
    }
    match allowed {
        J::Array(a) => a.iter().any(|x| matches!(x, J::String(s) if s != "*" && s == o)),
        _ => false,
    }
}

/// `cleanOrigins(list)`: the allowed list as the server wrote it: only exact http(s) origins, no '*', no paths.
pub fn clean_origins(list: &J) -> Vec<String> {
    let J::Array(a) = list else { return Vec::new() };
    let mut out: Vec<String> = Vec::new();
    for o in a {
        if let J::String(s) = o {
            if s != "*" && origin_of(s) == *s && !out.contains(s) {
                out.push(s.clone());
            }
        }
    }
    out
}

/// `isEnvelope(m)`.
pub fn is_envelope(m: &J) -> bool {
    get(m, "cadcraft") == Some(&jstr(MARK)) && matches!(get(m, "type"), Some(J::String(_)))
}

/// `make(type, fields, id, v)`: a message; `fields` may not set cadcraft, v, type or id.
pub fn make(kind: &str, fields: &Map<String, J>, id: Option<J>, v: u32) -> J {
    let mut m = Map::new();
    m.insert("cadcraft".into(), jstr(MARK));
    m.insert("v".into(), json!(v));
    m.insert("id".into(), id.unwrap_or(J::Null));
    m.insert("type".into(), jstr(kind));
    for (k, val) in fields {
        if !["cadcraft", "v", "type", "id"].contains(&k.as_str()) {
            m.insert(k.clone(), val.clone());
        }
    }
    J::Object(m)
}

fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}
fn is_num(v: Option<&J>) -> Option<f64> {
    match v {
        Some(J::Number(n)) => n.as_f64().filter(|x| x.is_finite()),
        _ => None,
    }
}
/// The byte length of an ArrayBuffer (`{"$arraybuffer": n}`) or a view (`{"$view": n}`).
fn is_bytes(v: &J) -> Option<u64> {
    get(v, "$arraybuffer").or_else(|| get(v, "$view")).and_then(J::as_u64)
}

/// `idsAllowed(ids)`: an array of short non-empty strings, capped.
pub fn ids_allowed(ids: Option<&J>) -> bool {
    match ids {
        Some(J::Array(a)) => a.len() <= MAX_IDS && a.iter().all(|s| matches!(s, J::String(t) if !t.is_empty() && len16(t) <= MAX_ID_LEN)),
        _ => false,
    }
}
fn vec3(p: Option<&J>) -> bool {
    match p {
        Some(J::Array(a)) => a.len() == 3 && a.iter().all(|n| is_num(Some(n)).is_some_and(|x| x.abs() <= MAX_COORD)),
        _ => false,
    }
}

/// The answer of a message check.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub ok: bool,
    pub code: Option<&'static str>,
    pub message: Option<String>,
    pub versions: Option<Vec<u32>>,
}
impl Check {
    fn good() -> Check {
        Check { ok: true, code: None, message: None, versions: None }
    }
    fn bad(code: &'static str, message: impl Into<String>) -> Check {
        Check { ok: false, code: Some(code), message: Some(message.into()), versions: None }
    }
    /// As the JavaScript's `{ ok, code, message, versions }` object.
    pub fn json(&self) -> J {
        let mut m = Map::new();
        m.insert("ok".into(), J::Bool(self.ok));
        if let Some(c) = self.code {
            m.insert("code".into(), jstr(c));
        }
        if let Some(c) = &self.message {
            m.insert("message".into(), jstr(c));
        }
        if let Some(v) = &self.versions {
            m.insert("versions".into(), json!(v));
        }
        J::Object(m)
    }
}

fn version_ok(m: &J) -> bool {
    matches!(get(m, "v"), Some(J::Number(n)) if n.as_f64().is_some_and(|x| VERSIONS.iter().any(|v| f64::from(*v) == x)))
}
fn has_str(v: Option<&J>, list: &[&str]) -> bool {
    matches!(v, Some(J::String(s)) if list.contains(&s.as_str()))
}

/// `checkPageMessage(m, { mode, download })`: check one page-to-frame message. A wrong version answers with the
/// versions spoken.
pub fn check_page_message(m: &J, mode: &str, download: bool) -> Check {
    if !is_envelope(m) {
        return Check::bad("bad", "not a cadcraft message");
    }
    if !version_ok(m) {
        return Check {
            ok: false,
            code: Some("version"),
            message: Some(format!("versions spoken: {}", VERSIONS.map(|v| v.to_string()).join(", "))),
            versions: Some(VERSIONS.to_vec()),
        };
    }
    let kind = get(m, "type").and_then(J::as_str).unwrap_or_default();
    let Some(rule) = PAGE_TO_FRAME.iter().find(|p| p.0 == kind) else { return Check::bad("unknown", "unknown type") };
    if !rule.1.contains(&mode) {
        return Check::bad("mode", format!("{kind} is not available in {mode} mode"));
    }
    if rule.2 && mode == "view" && !download {
        return Check::bad("refused", "this model is open to look at");
    }
    let g = |k: &str| get(m, k);
    let fmts = SAVE_FORMATS.join(" or ");
    match kind {
        "open" => {
            let has_url = matches!(g("url"), Some(J::String(u)) if !u.is_empty());
            let has_bytes = !matches!(g("bytes"), None | Some(J::Null));
            if has_url == has_bytes {
                return Check::bad("bad", "open needs url or bytes");
            }
            if has_bytes {
                let Some(n) = g("bytes").and_then(is_bytes) else { return Check::bad("bad", "bytes must be an ArrayBuffer") };
                if n > MAX_BYTES {
                    return Check::bad("toobig", format!("over {MAX_BYTES} bytes"));
                }
            }
            if let Some(n) = g("name") {
                if !matches!(n, J::String(s) if len16(s) <= MAX_NAME) {
                    return Check::bad("bad", "name");
                }
            }
            if let Some(f) = g("saveFormat") {
                if !has_str(Some(f), &SAVE_FORMATS) {
                    return Check::bad("bad", format!("saveFormat is {fmts}"));
                }
            }
        }
        "view" => {
            if !matches!(g("view"), Some(J::String(v)) if !v.is_empty() && len16(v) <= MAX_VIEW_NAME) {
                return Check::bad("bad", "view needs the id of a saved view");
            }
        }
        "setCamera" => {
            let up_bad = g("up").is_some() && !vec3(g("up"));
            let fov_bad = g("fov").is_some() && !is_num(g("fov")).is_some_and(|f| f > 1.0 && f < 170.0);
            if !vec3(g("eye")) || !vec3(g("target")) || up_bad || fov_bad {
                return Check::bad("bad", "setCamera needs eye and target, three numbers each");
            }
        }
        "select" | "hide" | "isolate" => {
            if !ids_allowed(g("ids")) {
                return Check::bad("bad", format!("ids is a list of element ids (at most {MAX_IDS})"));
            }
        }
        "mode" => {
            if !has_str(g("to"), &MODES) {
                return Check::bad("bad", "to is view or edit");
            }
        }
        "get" => {
            if g("format").is_some() && !has_str(g("format"), &SAVE_FORMATS) {
                return Check::bad("bad", format!("format is {fmts}"));
            }
        }
        "saved" => {
            let n_ok = matches!(g("n"), Some(J::Number(n)) if n.as_f64().is_some_and(|x| x.is_finite() && x.fract() == 0.0 && x >= 1.0));
            if !n_ok || (g("ok").is_some() && !matches!(g("ok"), Some(J::Bool(_)))) {
                return Check::bad("bad", "saved needs the number n of the save");
            }
        }
        _ => {}
    }
    Check::good()
}

/// `checkFrameMessage(m)`: a frame-to-page message must be one of ours; the page side checks this before it believes one.
pub fn check_frame_message(m: &J) -> Check {
    let no = |c: &'static str| Check { ok: false, code: Some(c), message: None, versions: None };
    if !is_envelope(m) {
        return no("bad");
    }
    if !version_ok(m) {
        return no("version");
    }
    let kind = get(m, "type").and_then(J::as_str).unwrap_or_default();
    if !FRAME_TO_PAGE.contains(&kind) {
        return no("unknown");
    }
    if (kind == "save" || kind == "got") && !matches!(get(m, "bytes").and_then(|b| get(b, "$arraybuffer")), Some(_)) {
        return no("bad");
    }
    Check::good()
}

/// `urlAllowed(u)`: does a fetch address pass the same rule for `src` and `open { url }`? http and https only.
pub fn url_allowed(u: &str) -> bool {
    !origin_of(u).is_empty()
}

fn f(name: &str, ty: &str, needed: bool, limit: &str) -> J {
    if limit.is_empty() {
        json!({"name": name, "type": ty, "needed": needed})
    } else {
        json!({"name": name, "type": ty, "needed": needed, "limit": limit})
    }
}

/// `contract()`: the contract as the plain object the JSON file holds: every message with its direction, the modes it is
/// allowed in, fields, answer and errors.
pub fn contract() -> J {
    let fmts = SAVE_FORMATS.join(" or ");
    let id_list = f("ids", "array of strings", true, &format!("at most {MAX_IDS} element ids, each 1 to {MAX_ID_LEN} characters"));
    let bytes_out = f("bytes", "ArrayBuffer", true, &format!("the file, transferred; at most {MAX_BYTES} bytes"));
    let coords = format!("three numbers, in metres in the model's own coordinates, Z up, each within {}", crate::js::num_str(MAX_COORD));
    let page = |ty: &str, say: &str, fields: Vec<J>, answer: &str, errors: &[&str]| -> J {
        let modes = PAGE_TO_FRAME.iter().find(|p| p.0 == ty).map_or(&["view", "edit"][..], |p| p.1);
        json!({"type": ty, "from": "page", "modes": modes, "say": say, "fields": fields, "answer": answer, "errors": errors})
    };
    let frame = |ty: &str, say: &str, fields: Vec<J>| -> J {
        let modes: &[&str] = if ty == "changed" || ty == "save" { &["edit"] } else { &["view", "edit"] };
        json!({"type": ty, "from": "frame", "modes": modes, "say": say, "fields": fields})
    };
    let messages = vec![
        page("hello", "Asks the frame to say ready. Send it until you hear ready.", vec![], "ready", &["version"]),
        page(
            "open",
            "Opens a model in place of the one in the frame. Give url or bytes, not both. The frame may first ask the person a question (a length unit, unsaved changes).",
            vec![
                f("url", "string", false, "an http or https address, fetched by the visitor's browser with no cookies"),
                f("bytes", "ArrayBuffer", false, &format!("the file itself; at most {MAX_BYTES} bytes")),
                f("name", "string", false, &format!("the file name, at most {MAX_NAME} characters")),
                f("saveFormat", "string", false, &format!("what Save hands over: {fmts} (ifc by default)")),
            ],
            "ack (name, elements, levels, views), and an opened message",
            &["bad", "toobig", "fetch", "format", "refused", "version"],
        ),
        page("fit", "Shows the whole model.", vec![], "ack", &["bad"]),
        page("levels", "Asks for the levels.", vec![], "levels", &["bad"]),
        page("views", "Asks for the saved views.", vec![], "views", &["bad"]),
        page(
            "view",
            "Goes to a saved view.",
            vec![f("view", "string", true, &format!("the id of a saved view, at most {MAX_VIEW_NAME} characters"))],
            "ack, and a view message",
            &["bad"],
        ),
        page("camera", "Asks where the camera is.", vec![], "camera", &["bad"]),
        page(
            "setCamera",
            "Moves the camera.",
            vec![
                f("eye", "array", true, &coords),
                f("target", "array", true, &coords),
                f("up", "array", false, &coords),
                f("fov", "number", false, "degrees, over 1 and under 170"),
            ],
            "ack",
            &["bad"],
        ),
        page("select", "Selects elements.", vec![id_list.clone()], "ack (count)", &["bad"]),
        page("hide", "Hides elements.", vec![id_list.clone()], "ack (count)", &["bad"]),
        page("isolate", "Shows only these elements.", vec![id_list], "ack (count)", &["bad"]),
        page("showAll", "Shows everything again.", vec![], "ack", &["bad"]),
        page(
            "mode",
            "Switches between looking and editing without loading the model again. Only a frame whose address allows editing can be switched to edit.",
            vec![f("to", "string", true, "view or edit")],
            "ack (mode)",
            &["bad", "refused"],
        ),
        page(
            "get",
            "Asks for the model as it is now, without a Save. While looking it needs download=1 in the address.",
            vec![f("format", "string", false, &format!("{fmts} (ifc by default)"))],
            "got",
            &["bad", "refused", "toobig"],
        ),
        page(
            "saved",
            &format!(
                "Your answer to save: you have the file. Without it, within {} seconds, the frame says the page did not take the file and the model stays unsaved.",
                REQUEST_TIMEOUT_MS / 1000
            ),
            vec![
                f("n", "number", true, "the n of the save you are answering"),
                f("ok", "boolean", false, "false to refuse the file (true by default)"),
            ],
            "nothing (error if no such save is waiting)",
            &["bad", "mode"],
        ),
        frame(
            "ready",
            "The frame is listening. Sent when the frame may speak to your page, and in answer to hello.",
            vec![
                f("mode", "string", true, "view or edit"),
                f("canEdit", "boolean", true, "may the mode be switched to edit"),
                f("app", "string", true, "bimcraft"),
                f("version", "string", true, "the app version"),
                f("protocol", "string", true, NAME),
                f("versions", "array", true, &format!("the protocol versions spoken: {}", VERSIONS.map(|v| v.to_string()).join(", "))),
            ],
        ),
        frame(
            "opened",
            "A model is on screen.",
            vec![
                f("name", "string", true, ""),
                f("elements", "number", true, ""),
                f("levels", "array", true, "{ id, name, on }"),
                f("views", "array", true, "{ id, name }"),
            ],
        ),
        frame(
            "selection",
            "What the person picked.",
            vec![
                f("ids", "array of strings", true, &format!("at most {MAX_EVENT_IDS}")),
                f("count", "number", true, "the true count"),
                f("class", "string", true, ""),
                f("name", "string", true, ""),
            ],
        ),
        frame("view", "The frame went to a saved view.", vec![f("view", "string", true, ""), f("name", "string", true, "")]),
        frame(
            "error",
            "Something was refused.",
            vec![
                f("code", "string", true, &ERROR_CODES.join(", ")),
                f("message", "string", true, "for the person who writes the page"),
                f("of", "string", false, "the type that was refused"),
                f("versions", "array", false, "with code version"),
            ],
        ),
        frame("ack", "Done.", vec![f("of", "string", true, "the type answered")]),
        frame("views", "The saved views.", vec![f("views", "array", true, &format!("{{ id, name }}, at most {MAX_LIST}"))]),
        frame("levels", "The levels.", vec![f("levels", "array", true, &format!("{{ id, name, on }}, at most {MAX_LIST}"))]),
        frame(
            "camera",
            "The camera.",
            vec![
                f("eye", "array", true, "three numbers"),
                f("target", "array", true, "three numbers"),
                f("up", "array", true, "three numbers"),
                f("fov", "number", true, "degrees"),
                f("units", "string", true, "m"),
                f("upAxis", "string", true, "z"),
            ],
        ),
        frame(
            "changed",
            "Editing only: the model has, or no longer has, changes your page has not taken.",
            vec![f("dirty", "boolean", true, "")],
        ),
        frame(
            "save",
            "Editing only: the person saved (or made a file in the frame). Keep the bytes and answer saved.",
            vec![
                f("n", "number", true, "the number of this save"),
                f("name", "string", true, "the file name"),
                f("format", "string", true, &format!("{fmts}, or another file's ending (an export: csv, pdf, ...)")),
                f("size", "number", true, "bytes"),
                bytes_out.clone(),
            ],
        ),
        frame(
            "got",
            "The answer to get.",
            vec![f("format", "string", true, &fmts), f("name", "string", true, ""), f("size", "number", true, "bytes"), bytes_out],
        ),
    ];
    json!({
        "protocol": NAME, "mark": MARK, "version": VERSION, "versions": VERSIONS,
        "envelope": {"cadcraft": MARK, "v": "the version", "id": "a string or number you choose, or null; the answer carries it", "type": "the message name"},
        "maxBytes": MAX_BYTES, "timeoutMs": REQUEST_TIMEOUT_MS, "errorCodes": ERROR_CODES, "messages": messages,
    })
}
