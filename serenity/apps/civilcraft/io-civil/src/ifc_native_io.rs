//! ifc-native.js, the part that reads a file: `productHashes` (every product's fingerprint), `readNative` (the CadCraft_Native set of an
//! IFC and what the file is now), `gzip` / `gunzip` (CompressionStream's gzip), base64, and `prettyJson`. The pure parts (hash64,
//! diffElements, decide, reconcile, entityNumbers) are in `cc_civil::ifc_native`; this module stands on `cc_io_ifc::IfcFile` (the
//! JS-shaped file model), which `cc-civil` may not depend on (layers), so it lives here.

use std::collections::HashMap;

use cc_civil::ifc_native::{BIG_BYTES, NATIVE_FORMAT, entity_numbers, hash64};
use cc_civil::js::{locale_compare, num_to_string, ord, round};
use cc_io_ifc::Value as Sv;
use cc_io_ifc::model::{IfcFile, id_key};
use serde_json::{Map, Value, json};

/// What `valueOf(v)` of ifc-native.js gives: `null`, a number (rounded to 6 places), a string, or the raw value (a list, a reference).
#[derive(Clone, Debug, PartialEq)]
pub enum Jv {
    Null,
    Num(f64),
    Str(String),
    Raw(Value),
}

/// A number as `JSON.parse` of its JS text gives it (an integer stays one).
fn jnum(n: f64) -> Value {
    serde_json::from_str(&num_to_string(n)).unwrap_or(Value::Null)
}

fn sv_json(v: &Sv) -> Value {
    match v {
        Sv::Null => Value::Null,
        Sv::Derived => json!({ "derived": true }),
        Sv::Num(n) => jnum(*n),
        Sv::Str(s) => Value::String(s.lossy().into_owned()),
        Sv::Ref(n) => json!({ "ref": jnum(*n) }),
        Sv::Enum(e) => json!({ "enum": &**e }),
        Sv::Bin(b) => json!({ "bin": &**b }),
        Sv::Typed(t) => json!({ "typed": &*t.0, "value": sv_json(&t.1) }),
        Sv::List(l) => Value::Array(l.iter().map(sv_json).collect()),
    }
}

/// `valueOf(v)` (ifc-native.js).
pub fn value_of(v: Option<&Sv>) -> Jv {
    match v {
        None | Some(Sv::Null) => Jv::Null,
        Some(Sv::Typed(t)) => value_of(Some(&t.1)),
        Some(Sv::Enum(e)) => Jv::Str(format!(".{e}.")),
        Some(Sv::Num(n)) => Jv::Num(round(n * 1e6) / 1e6),
        Some(Sv::Str(s)) => Jv::Str(s.lossy().into_owned()),
        Some(other) => Jv::Raw(sv_json(other)),
    }
}

fn raw_to_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Array(a) => a.iter().map(raw_to_string).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_string(),
        Value::String(s) => s.clone(),
        Value::Number(n) => num_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::Bool(b) => b.to_string(),
    }
}

impl Jv {
    /// `String(v)`, with null as `'null'` (as `String(null)`); see [`Jv::join_text`] for what `Array.join` does with it.
    pub fn to_js_string(&self) -> String {
        match self {
            Jv::Null => "null".to_string(),
            Jv::Num(n) => num_to_string(*n),
            Jv::Str(s) => s.clone(),
            Jv::Raw(v) => raw_to_string(v),
        }
    }
    /// What `Array.prototype.join` writes for the element: nothing for null.
    pub fn join_text(&self) -> String {
        match self {
            Jv::Null => String::new(),
            other => other.to_js_string(),
        }
    }
    /// `String(valueOf(x) ?? '')`.
    pub fn text_or_empty(&self) -> String {
        match self {
            Jv::Null => String::new(),
            other => other.to_js_string(),
        }
    }
    fn json(&self) -> Value {
        match self {
            Jv::Null => Value::Null,
            Jv::Num(n) => jnum(*n),
            Jv::Str(s) => Value::String(s.clone()),
            Jv::Raw(v) => v.clone(),
        }
    }
}

/// `JSON.stringify(x)` of a JS value built from serde (numbers as JS writes them).
fn stringify(v: &Value) -> String {
    cc_civil::project::js_stringify(v)
}

fn ref_of(v: Option<&Sv>) -> Option<f64> {
    match v {
        Some(Sv::Ref(n)) => Some(*n),
        _ => None,
    }
}

fn refs_of(v: Option<&Sv>) -> Vec<Option<f64>> {
    match v {
        Some(Sv::List(l)) => l.iter().map(|x| ref_of(Some(x))).collect(),
        _ => Vec::new(),
    }
}

fn utf16_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

type R<T> = Result<T, String>;

fn attr<'a>(f: &'a IfcFile<'_>, id: Option<f64>, name: &str) -> R<Option<&'a Sv>> {
    match id {
        None => Ok(None),
        Some(id) => f.attr(id, name).map_err(|e| e.to_string()),
    }
}

struct Walker<'a, 'b> {
    f: &'a IfcFile<'b>,
    memo: HashMap<u64, (f64, f64)>,
    big_bytes: usize,
}

impl Walker<'_, '_> {
    /// `walk(id, depth)`: the rounded-later [sum, count] of every number an entity reaches (its shape or its placement).
    fn walk(&mut self, id: Option<f64>, depth: u32) -> R<(f64, f64)> {
        let Some(id) = id else { return Ok((0.0, 0.0)) };
        if depth > 40 {
            return Ok((0.0, 0.0));
        }
        let key = id_key(id);
        if let Some(r) = self.memo.get(&key) {
            return Ok(*r);
        }
        self.memo.insert(key, (0.0, 0.0));
        let f = self.f;
        if let Some(rec) = f.rec(id)
            && f.edit(id).is_none()
            && !f.is_gone(id)
            && f.ix.types.get(rec).is_some_and(|t| *t != 0)
        {
            let (s, e) = (f.ix.starts.get(rec).copied().unwrap_or(0), f.ix.ends.get(rec).copied().unwrap_or(0));
            if usize::try_from(e.saturating_sub(s)).is_ok_and(|n| n >= self.big_bytes) {
                let (su, eu) = (usize::try_from(s).unwrap_or(0), usize::try_from(e).unwrap_or(0));
                let mut err: Option<String> = None;
                let r = entity_numbers(f.bytes(), su, eu, &mut |rid| match self.walk(Some(rid), depth + 1) {
                    Ok(p) => p,
                    Err(e) => {
                        err = Some(e);
                        (0.0, 0.0)
                    }
                })?;
                if let Some(e) = err {
                    return Err(e);
                }
                self.memo.insert(key, r);
                return Ok(r);
            }
        }
        let (mut sum, mut n) = (0.0, 0.0);
        if let Some(ps) = f.params(id).map_err(|e| e.to_string())? {
            for v in ps {
                self.visit(v, depth, &mut sum, &mut n)?;
            }
        }
        self.memo.insert(key, (sum, n));
        Ok((sum, n))
    }

    fn visit(&mut self, v: &Sv, depth: u32, sum: &mut f64, n: &mut f64) -> R<()> {
        match v {
            Sv::Num(x) => {
                *sum += x;
                *n += 1.0;
            }
            Sv::List(l) => {
                for x in l.iter() {
                    self.visit(x, depth, sum, n)?;
                }
            }
            Sv::Ref(r) => {
                let (a, b) = self.walk(Some(*r), depth + 1)?;
                *sum += a;
                *n += b;
            }
            Sv::Typed(t) => self.visit(&t.1, depth, sum, n)?,
            _ => {}
        }
        Ok(())
    }
}

/// `productHashes(file)` → `{ all, items: { GlobalId: hash }, names: { GlobalId: Name }, classes }`: every product's fingerprint: class, name,
/// object type, its property sets and quantities (values), where it is placed (the placement chain's numbers) and the numbers of its shape
/// (a rounded sum and a count over every number its representation reaches). `big_bytes` is the option of the same name (default [`BIG_BYTES`]).
pub fn product_hashes(f: &IfcFile<'_>, big_bytes: Option<usize>) -> R<Value> {
    let s = f.schema;
    // property sets and quantities by object
    let mut props: HashMap<u64, Vec<String>> = HashMap::new();
    for rel in f.of_type("IFCRELDEFINESBYPROPERTIES", false) {
        let Some(def) = ref_of(attr(f, Some(rel), "RelatingPropertyDefinition")?) else { continue };
        let t = f.ty(def).unwrap_or("").to_string();
        let name = value_of(attr(f, Some(def), "Name")?).text_or_empty();
        let mut vals: Vec<(Jv, Jv)> = Vec::new();
        if t == "IFCPROPERTYSET" {
            for pr in refs_of(attr(f, Some(def), "HasProperties")?) {
                vals.push((value_of(attr(f, pr, "Name")?), value_of(attr(f, pr, "NominalValue")?)));
            }
        } else if t == "IFCELEMENTQUANTITY" {
            for q in refs_of(attr(f, Some(def), "Quantities")?) {
                let ps = match q {
                    Some(q) => f.params(q).map_err(|e| e.to_string())?,
                    None => None,
                };
                vals.push((value_of(ps.and_then(|p| p.first())), value_of(ps.and_then(|p| p.get(3)))));
            }
        }
        let mut idx: Vec<usize> = (0..vals.len()).collect();
        // vals.sort((a, b) => String(a[0]).localeCompare(String(b[0]))): stable
        idx.sort_by(|&a, &b| match (vals.get(a), vals.get(b)) {
            (Some(x), Some(y)) => ord(locale_compare(&x.0.to_js_string(), &y.0.to_js_string())),
            _ => std::cmp::Ordering::Equal,
        });
        let arr: Vec<Value> = idx.iter().filter_map(|&i| vals.get(i)).map(|(k, v)| Value::Array(vec![k.json(), v.json()])).collect();
        let text = format!("{}{}", name, stringify(&Value::Array(arr)));
        for o in refs_of(attr(f, Some(rel), "RelatedObjects")?).into_iter().flatten() {
            props.entry(id_key(o)).or_default().push(text.clone());
        }
    }
    let mut w = Walker { f, memo: HashMap::new(), big_bytes: big_bytes.unwrap_or(BIG_BYTES) };
    let mut items: Vec<(String, String)> = Vec::new();
    let (mut names, mut classes) = (Map::new(), Map::new());
    let mut item_map = Map::new();
    for t in s.subtypes("IFCPRODUCT").iter() {
        for id in f.of_type(t, false) {
            let Jv::Str(gid) = value_of(attr(f, Some(id), "GlobalId")?) else { continue };
            let rep = ref_of(attr(f, Some(id), "Representation")?);
            let (gs, gn) = w.walk(rep, 0)?;
            let pl = ref_of(attr(f, Some(id), "ObjectPlacement")?);
            let (ps, pn) = w.walk(pl, 0)?;
            let name = value_of(attr(f, Some(id), "Name")?);
            let mut pr = props.get(&id_key(id)).cloned().unwrap_or_default();
            pr.sort_by(|a, b| utf16_cmp(a, b));
            let key = [
                t.to_string(),
                name.join_text(),
                value_of(attr(f, Some(id), "ObjectType")?).join_text(),
                pr.join("|"),
                num_to_string(round(gs * 1000.0) / 1000.0),
                num_to_string(gn),
                num_to_string(round(ps * 1000.0) / 1000.0),
                num_to_string(pn),
            ]
            .join("\u{1}");
            let h = hash64(&key);
            items.retain(|(g, _)| *g != gid);
            items.push((gid.clone(), h.clone()));
            item_map.insert(gid.clone(), Value::String(h));
            names.insert(gid.clone(), Value::String(name.text_or_empty()));
            classes.insert(gid, Value::String(s.pretty(t).unwrap_or("").to_string()));
        }
    }
    items.sort_by(|a, b| utf16_cmp(&a.0, &b.0));
    let all = hash64(&items.iter().map(|(k, h)| format!("{k}:{h}")).collect::<Vec<_>>().join(","));
    Ok(json!({ "all": all, "items": Value::Object(item_map), "names": Value::Object(names), "classes": Value::Object(classes) }))
}

// ---------------------------------------------------------------------------- gzip, base64

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (n, slot) in table.iter_mut().enumerate() {
        let mut c = u32::try_from(n).unwrap_or(0);
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *slot = c;
    }
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = table.get(usize::from(u8::try_from((c ^ u32::from(b)) & 0xFF).unwrap_or(0))).copied().unwrap_or(0) ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

/// `gzip(text)`: the text's UTF-8 as a gzip member (header, raw deflate, CRC-32 and length). The compressed bytes need not equal the browser's
/// (the deflate encoder differs); `gunzip` of either gives the text back.
pub fn gzip(text: &str) -> Vec<u8> {
    let data = text.as_bytes();
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    out.extend(miniz_oxide::deflate::compress_to_vec(data, 6));
    out.extend(crc32(data).to_le_bytes());
    out.extend(u32::try_from(data.len() & 0xFFFF_FFFF).unwrap_or(0).to_le_bytes());
    out
}

/// `gunzip(bytes)`: the decoded text (UTF-8, damaged sequences as U+FFFD as `TextDecoder` does), or an error when the stream is not a whole,
/// intact gzip member (`DecompressionStream` refuses it too). Output is capped at 1 GiB.
pub fn gunzip(b: &[u8]) -> R<String> {
    if b.len() < 18 || b.first() != Some(&0x1f) || b.get(1) != Some(&0x8b) || b.get(2) != Some(&8) {
        return Err("not gzip".into());
    }
    let flg = b.get(3).copied().unwrap_or(0);
    let mut i = 10usize;
    if flg & 4 != 0 {
        let n = usize::from(b.get(i).copied().unwrap_or(0)) | (usize::from(b.get(i + 1).copied().unwrap_or(0)) << 8);
        i = i.saturating_add(2).saturating_add(n);
    }
    for bit in [8u8, 16] {
        if flg & bit != 0 {
            while b.get(i).is_some_and(|c| *c != 0) {
                i += 1;
            }
            i += 1;
        }
    }
    if flg & 2 != 0 {
        i = i.saturating_add(2);
    }
    let end = b.len().checked_sub(8).ok_or("short")?;
    let body = b.get(i..end).ok_or("short")?;
    let out = miniz_oxide::inflate::decompress_to_vec_with_limit(body, 1 << 30).map_err(|e| format!("inflate: {e:?}"))?;
    let tail = b.get(end..).ok_or("short")?;
    let crc = u32::from_le_bytes([
        tail.first().copied().unwrap_or(0),
        tail.get(1).copied().unwrap_or(0),
        tail.get(2).copied().unwrap_or(0),
        tail.get(3).copied().unwrap_or(0),
    ]);
    let isize_ = u32::from_le_bytes([
        tail.get(4).copied().unwrap_or(0),
        tail.get(5).copied().unwrap_or(0),
        tail.get(6).copied().unwrap_or(0),
        tail.get(7).copied().unwrap_or(0),
    ]);
    if crc != crc32(&out) || u64::from(isize_) != (out.len() as u64) & 0xFFFF_FFFF {
        return Err("gzip checksum".into());
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `b64.enc(bytes)` (`btoa` of the bytes as a binary string).
pub fn b64_enc(b: &[u8]) -> String {
    let mut out = String::with_capacity(b.len().div_ceil(3).saturating_mul(4));
    for c in b.chunks(3) {
        let n = (u32::from(c.first().copied().unwrap_or(0)) << 16)
            | (u32::from(c.get(1).copied().unwrap_or(0)) << 8)
            | u32::from(c.get(2).copied().unwrap_or(0));
        let at = |k: u32| char::from(B64.get(usize::try_from((n >> k) & 63).unwrap_or(0)).copied().unwrap_or(b'A'));
        out.push(at(18));
        out.push(at(12));
        out.push(if c.len() > 1 { at(6) } else { '=' });
        out.push(if c.len() > 2 { at(0) } else { '=' });
    }
    out
}

/// `b64.dec(text)` (`atob`: the forgiving-base64 decode; an error where `atob` throws).
pub fn b64_dec(text: &str) -> R<Vec<u8>> {
    let mut s: Vec<u8> = text.bytes().filter(|c| !matches!(c, b' ' | b'\t' | b'\n' | 0x0c | b'\r')).collect();
    if s.len().is_multiple_of(4) {
        if s.ends_with(b"==") {
            s.truncate(s.len() - 2);
        } else if s.ends_with(b"=") {
            s.truncate(s.len() - 1);
        }
    }
    if s.len() % 4 == 1 || s.iter().any(|c| !B64.contains(c)) {
        return Err("invalid base64".into());
    }
    let val = |c: u8| u32::try_from(B64.iter().position(|x| *x == c).unwrap_or(0)).unwrap_or(0);
    let mut out = Vec::with_capacity(s.len() / 4 * 3 + 3);
    for c in s.chunks(4) {
        let mut n = 0u32;
        for (k, &ch) in c.iter().enumerate() {
            n |= val(ch) << (18 - 6 * u32::try_from(k).unwrap_or(0));
        }
        let bytes = n.to_be_bytes();
        let take = match c.len() {
            4 => 3,
            3 => 2,
            _ => 1,
        };
        out.extend_from_slice(bytes.get(1..1 + take).unwrap_or(&[]));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------- reading

/// `readNative(bytes)` → `{ native: { version, jsonName, jsonHash, entityHash, savedAt, jsonText, elements } | null, current }` (the JS also
/// returns the open file as `file`: the caller opens it again where it needs it).
pub fn read_native(bytes: &[u8]) -> R<Value> {
    let f = IfcFile::open(bytes).map_err(|e| e.to_string())?;
    let current = product_hashes(&f, None)?;
    let mut native = Value::Null;
    let proj = f.of_type("IFCPROJECT", false).first().copied();
    for rel in f.of_type("IFCRELDEFINESBYPROPERTIES", false) {
        let related = refs_of(attr(&f, Some(rel), "RelatedObjects")?);
        if !proj.is_some_and(|p| related.contains(&Some(p))) {
            continue;
        }
        let Some(def) = ref_of(attr(&f, Some(rel), "RelatingPropertyDefinition")?) else { continue };
        if value_of(attr(&f, Some(def), "Name")?) != Jv::Str("CadCraft_Native".into()) {
            continue;
        }
        let mut p: Vec<(String, Jv)> = Vec::new();
        for pr in refs_of(attr(&f, Some(def), "HasProperties")?) {
            let k = value_of(attr(&f, pr, "Name")?).to_js_string();
            let v = value_of(attr(&f, pr, "NominalValue")?);
            p.retain(|(x, _)| *x != k);
            p.push((k, v));
        }
        let get = |k: &str| p.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone()).unwrap_or(Jv::Null);
        if get("Format") != Jv::Str(NATIVE_FORMAT.into()) {
            continue;
        }
        let truthy_text = |k: &str| match get(k) {
            Jv::Null => String::new(),
            Jv::Num(n) if n == 0.0 || n.is_nan() => String::new(),
            Jv::Str(s) => s,
            other => other.to_js_string(),
        };
        let mut emb: Value = Value::Null;
        if let Jv::Str(e) = get("Embedded")
            && let Some(rest) = e.strip_prefix("gzip+base64:")
            && let Ok(raw) = b64_dec(rest)
            && let Ok(text) = gunzip(&raw)
        {
            emb = serde_json::from_str(&text).unwrap_or(Value::Null);
        }
        let json_text = match emb.get("json") {
            Some(Value::String(s)) => Value::String(s.clone()),
            _ => Value::Null,
        };
        let elements = match emb.get("elements") {
            Some(v @ (Value::Object(_) | Value::Array(_))) => v.clone(),
            _ => json!({}),
        };
        native = json!({
            "version": get("Version").json(), "jsonName": truthy_text("JsonName"), "jsonHash": truthy_text("JsonHash"),
            "entityHash": truthy_text("EntityHash"), "savedAt": truthy_text("SavedAt"), "jsonText": json_text, "elements": elements,
        });
    }
    Ok(json!({ "native": native, "current": current }))
}

// ---------------------------------------------------------------------------- JSON

/// `JSON.stringify(v, null, 1)`: one property per line, indent 1 (numbers as JS writes them).
pub fn stringify_indent1(v: &Value) -> String {
    fn go(v: &Value, depth: usize, out: &mut String) {
        match v {
            Value::Array(a) if !a.is_empty() => {
                out.push('[');
                for (i, x) in a.iter().enumerate() {
                    out.push_str(if i > 0 { ",\n" } else { "\n" });
                    out.push_str(&" ".repeat(depth + 1));
                    go(x, depth + 1, out);
                }
                out.push('\n');
                out.push_str(&" ".repeat(depth));
                out.push(']');
            }
            Value::Object(m) if !m.is_empty() => {
                out.push('{');
                for (i, (k, x)) in m.iter().enumerate() {
                    out.push_str(if i > 0 { ",\n" } else { "\n" });
                    out.push_str(&" ".repeat(depth + 1));
                    out.push_str(&serde_json::to_string(k).unwrap_or_default());
                    out.push_str(": ");
                    go(x, depth + 1, out);
                }
                out.push('\n');
                out.push_str(&" ".repeat(depth));
                out.push('}');
            }
            other => out.push_str(&stringify(other)),
        }
    }
    let mut out = String::new();
    go(v, 0, &mut out);
    out
}

/// `collapse(s)`: lists of plain numbers on one line.
pub fn collapse(s: &str) -> String {
    use std::sync::OnceLock;
    static RE: OnceLock<Option<regex::Regex>> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r#"\[\n\s*(-?\d[^,\[\]{}"\n]*(?:,\n\s*-?\d[^,\[\]{}"\n]*)*)\n\s*\]"#).ok());
    let Some(re) = re else { return s.to_string() };
    let sep = regex::Regex::new(r",\n\s*").ok();
    re.replace_all(s, |c: &regex::Captures<'_>| {
        let body = c.get(1).map_or("", |m| m.as_str());
        let body = sep.as_ref().map_or_else(|| body.to_string(), |r| r.replace_all(body, ", ").into_owned());
        format!("[{body}]")
    })
    .into_owned()
}

/// `prettyJson(obj)`: `JSON.stringify(obj, null, 1)` with lists of plain numbers kept on one line, so a diff and a merge read the file.
pub fn pretty_json(obj: &Value) -> String {
    collapse(&stringify_indent1(obj))
}

/// `prettyJsonParts(project, obj)` (ifc-native.js, for a project of millions of points): `prettyJson` of `obj` with `points` written row by row —
/// each row as `JSON.stringify(row, null, 1)` puts it at that depth, lists of plain numbers collapsed — in place of the points. The JS keeps the
/// result as a list of parts (`TextChunks`, one string cannot hold it); here it is the one text those parts make. `Err` when `obj` already holds
/// the marker text (cannot happen: it is random in the JS).
pub fn pretty_json_parts(table: &cc_civil::point_table::PointTable, obj: &Value) -> R<String> {
    let token = "ccpts:fixed-marker-of-the-parts-writer";
    let mut o = obj.clone();
    if let Some(m) = o.as_object_mut() {
        m.insert("points".into(), json!(token));
    }
    let text = pretty_json(&o);
    let mark = serde_json::to_string(token).map_err(|e| e.to_string())?;
    let at = text
        .find(&mark)
        .filter(|a| text.rfind(&mark) == Some(*a))
        .ok_or_else(|| "the project file could not be written in parts".to_string())?;
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..at]);
    if table.count() == 0 {
        out.push_str("[]");
    } else {
        out.push('[');
        let mut first = true;
        for b in 0..table.block_count() {
            for row in table.block_rows_pretty(b, Some(&|s: String| collapse(&s))) {
                out.push_str(if first { "\n  " } else { ",\n  " });
                out.push_str(&row);
                first = false;
            }
        }
        out.push_str("\n ]");
    }
    out.push_str(&text[at + mark.len()..]);
    Ok(out)
}
