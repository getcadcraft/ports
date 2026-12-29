//! ifc-native.js (0.7.1 71.27): CivilCraft saves its project as a PAIR of files side by side — `<name>.ifc` (the deliverable, with the whole
//! project embedded as a fallback) and `<name>.civilcraft` (the full design intent) — and each records the other. The parts here need no IFC
//! reader and no compression: the fingerprints (`hash64`, `hash64Parts`, `entityNumbers`), what changed between the elements CivilCraft wrote
//! and the file as it is now (`diffElements`), which of the two files to open (`decide`) and what to keep of a lone IFC changed elsewhere
//! (`reconcile`). Dates are read as ISO text (`issues::date_ms`), the form the files are written in.

use crate::issues::date_ms;
use crate::js::{self, truthy};
use serde_json::{Value, json};

pub const NATIVE_FORMAT: &str = "civilcraft-native";
pub const NATIVE_VERSION: i64 = 1;
pub const NATIVE_SCHEMA: &str = "IFC4X3_ADD2";
/// From this many survey points Save writes the project file in parts.
pub const PARTS_FROM: f64 = 2e6;
/// An entity of this many bytes or more is summed straight off the file's bytes.
pub const BIG_BYTES: usize = 1 << 20;

fn imul(a: u32, b: u32) -> u32 {
    a.wrapping_mul(b)
}
fn finish(mut h1: u32, mut h2: u32) -> String {
    h1 = imul(h1 ^ (h1 >> 16), 2_246_822_507) ^ imul(h2 ^ (h2 >> 13), 3_266_489_909);
    h2 = imul(h2 ^ (h2 >> 16), 2_246_822_507) ^ imul(h1 ^ (h1 >> 13), 3_266_489_909);
    format!("{h2:08x}{h1:08x}")
}
/// `hash64(str)`: a 64-bit string hash (cyrb64-style, two 32-bit lanes) as 16 hex digits — a fingerprint, not a security measure.
pub fn hash64(s: &str) -> String {
    let (mut h1, mut h2) = (0xdead_beefu32, 0x41c6_ce57u32);
    for c in s.encode_utf16() {
        let c = u32::from(c);
        h1 = imul(h1 ^ c, 2_654_435_761);
        h2 = imul(h2 ^ c, 1_597_334_677);
    }
    finish(h1, h2)
}
/// `hash64Parts(parts)`: the hash of the text the parts make together (the same value as `hash64(parts.join(''))`).
pub fn hash64_parts(parts: &[&str]) -> String {
    let (mut h1, mut h2) = (0xdead_beefu32, 0x41c6_ce57u32);
    for p in parts {
        for c in p.encode_utf16() {
            let c = u32::from(c);
            h1 = imul(h1 ^ c, 2_654_435_761);
            h2 = imul(h2 ^ c, 1_597_334_677);
        }
    }
    finish(h1, h2)
}

const POW10: [f64; 23] =
    [1.0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22];
/// `entityNumbers(b, s, e, refSub)`: the [sum, count] of every number an entity's parameters reach, read from the bytes `b[s..e)` without
/// making a parsed list: numbers as they come, a reference as the [sum, count] of the entity it names (`ref_sub`), added where it stands.
/// A number of up to 15 digits and a point is its digits over a power of ten (both exact doubles: one correctly rounded division); anything
/// else goes through the number parser. A damaged number is the error `Bad number`.
pub fn entity_numbers(b: &[u8], s: usize, e: usize, ref_sub: &mut dyn FnMut(f64) -> (f64, f64)) -> Result<(f64, f64), String> {
    let at = |i: usize| b.get(i).copied();
    let e = e.min(b.len());
    let (mut sum, mut n, mut i) = (0.0f64, 0.0f64, s);
    while i < e {
        let c = b[i];
        if c == 35 {
            // #id
            let (mut j, mut id) = (i + 1, 0.0f64);
            while j < e && b[j].is_ascii_digit() {
                id = id * 10.0 + f64::from(b[j] - 48);
                j += 1;
            }
            let (a, k) = ref_sub(id);
            sum += a;
            n += k;
            i = j;
            continue;
        }
        if c == 39 {
            // 'string'
            i += 1;
            while i < e {
                if b[i] == 39 {
                    if at(i + 1) == Some(39) {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if c == 34 {
            i += 1;
            while i < e && b[i] != 34 {
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == 46 {
            i += 1;
            while i < e && b[i] != 46 {
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == 45 || c == 43 || c.is_ascii_digit() {
            let (mut j, mut neg, mut m, mut digits, mut dec, mut fast) = (i, false, 0.0f64, 0, -1i32, true);
            if c == 45 {
                neg = true;
                j += 1;
            } else if c == 43 {
                j += 1;
            }
            while j < e {
                let d = b[j];
                if d.is_ascii_digit() {
                    if digits < 15 {
                        m = m * 10.0 + f64::from(d - 48);
                        digits += 1;
                    } else {
                        fast = false;
                    }
                    if dec >= 0 {
                        dec += 1;
                    }
                } else if d == 46 && dec < 0 {
                    dec = 0;
                } else {
                    break;
                }
                j += 1;
            }
            if j < e && matches!(b[j], 69 | 101 | 43 | 45) {
                fast = false;
            }
            let v;
            if fast && dec.max(0) <= 22 {
                v = m / POW10[dec.max(0) as usize];
            } else {
                let mut k = i;
                let mut t = String::new();
                while k < e && (b[k].is_ascii_digit() || matches!(b[k], 45 | 43 | 46 | 69 | 101)) {
                    t.push(char::from(b[k]));
                    k += 1;
                }
                j = k;
                let t2 = if t.ends_with('.') {
                    format!("{t}0")
                } else {
                    // t.replace(/\.(?=[eE])/, '.0'): the first point that an exponent follows
                    match t.char_indices().find(|(p, ch)| *ch == '.' && matches!(t.as_bytes().get(p + 1), Some(b'e' | b'E'))) {
                        Some((p, _)) => format!("{}.0{}", &t[..p], &t[p + 1..]),
                        None => t.clone(),
                    }
                };
                v = t2.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(|| format!("Bad number {t}"))?;
            }
            sum += if neg && fast { -v } else { v };
            n += 1.0;
            i = j;
            continue;
        }
        if c.is_ascii_alphabetic() || c == 95 {
            // IFCLENGTHMEASURE( … )
            i += 1;
            while i < e && (b[i].is_ascii_alphanumeric() || b[i] == 95) {
                i += 1;
            }
            continue;
        }
        i += 1;
    }
    Ok((sum, n))
}

/// `diffElements(native, current)`: what changed between the elements CivilCraft wrote and the file as it is now.
/// `native.elements` = { GlobalId: [tag, hash] }; `current` = { items, names, classes } by GlobalId.
pub fn diff_elements(native: Option<&Value>, current: &Value) -> Value {
    let (mut missing, mut changed, mut added) = (Vec::new(), Vec::new(), Vec::new());
    let items = current.get("items").and_then(Value::as_object);
    let elements = native.and_then(|n| n.get("elements")).and_then(Value::as_object);
    if let Some(el) = elements {
        for (gid, v) in el {
            let tag = v.get(0).cloned().unwrap_or(Value::Null);
            let h = v.get(1).cloned().unwrap_or(Value::Null);
            match items.and_then(|i| i.get(gid)) {
                None => missing.push(json!({ "gid": gid, "tag": tag })),
                Some(cur) if *cur != h => changed.push(json!({ "gid": gid, "tag": tag, "name": current["names"].get(gid) })),
                Some(_) => {}
            }
        }
    }
    if let Some(items) = items {
        for gid in items.keys() {
            if !elements.is_some_and(|e| e.get(gid).is_some_and(|v| truthy(Some(v)))) {
                added.push(json!({ "gid": gid, "name": current["names"].get(gid), "cls": current["classes"].get(gid) }));
            }
        }
    }
    json!({ "missing": missing, "changed": changed, "added": added })
}

fn time(s: Option<&Value>) -> f64 {
    match s {
        Some(v) if truthy(Some(v)) => date_ms(Some(v)).filter(|x| x.is_finite()).unwrap_or(0.0),
        _ => 0.0,
    }
}
fn warn(code: &str, key: &str, vars: Value, fixes: &[&str]) -> Value {
    json!({ "code": code, "severity": "warning", "msg": { "key": key, "vars": vars }, "fixes": fixes })
}
fn str_of(v: Option<&Value>) -> Value {
    v.cloned().unwrap_or(Value::Null)
}

/// `decide({ ifc: { name, native, current } | null, json: { name, text } | null })` → `{ open, text?, warnings, diff, reconcile? }`; open is
/// 'json' | 'embedded' | 'import' | 'none'.
pub fn decide(ifc: Option<&Value>, json: Option<&Value>) -> Value {
    let mut warnings: Vec<Value> = Vec::new();
    let n = ifc.and_then(|i| i.get("native")).filter(|n| truthy(Some(n)));
    let obj: Option<Value> = json.and_then(|j| j.get("text")).and_then(Value::as_str).and_then(|t| serde_json::from_str::<Value>(t).ok());
    let diff = match (n, ifc) {
        (Some(n), Some(i)) => diff_elements(Some(n), &i["current"]),
        _ => json!({ "missing": [], "changed": [], "added": [] }),
    };
    let intact = n.zip(ifc).is_some_and(|(n, i)| i["current"].get("all") == n.get("entityHash"));
    let cnt = |k: &str| diff[k].as_array().map_or(0, Vec::len);
    let (ifc_name, json_name) = (str_of(ifc.and_then(|i| i.get("name"))), str_of(json.and_then(|j| j.get("name"))));
    let obj_pair = |k: &str| obj.as_ref().and_then(|o| o.get("pair")).and_then(|p| p.get(k));
    let json_text = || str_of(json.and_then(|j| j.get("text")));
    if let (Some(_), Some(_)) = (json, ifc) {
        let Some(o) = obj.as_ref().filter(|o| truthy(Some(o))) else {
            return json!({ "open": "none", "warnings": warnings, "diff": diff });
        };
        let _ = o;
        let Some(n) = n else {
            warnings.push(warn(
                "ifc.native.changed",
                "ifc.native.foreign",
                json!({ "ifc": ifc_name, "json": json_name }),
                &["ifcSave", "ifcTake"],
            ));
            return json!({ "open": "json", "text": json_text(), "warnings": warnings, "diff": diff });
        };
        let text = json.and_then(|j| j.get("text")).and_then(Value::as_str).unwrap_or("");
        let matches =
            obj_pair("entityHash") == n.get("entityHash") && n.get("jsonHash").and_then(Value::as_str) == Some(hash64(text).as_str());
        if intact && matches {
            return json!({ "open": "json", "text": json_text(), "warnings": warnings, "diff": diff });
        }
        if !intact {
            warnings.push(warn(
                "ifc.native.changed",
                "ifc.native.changed",
                json!({ "ifc": ifc_name, "json": json_name, "missing": cnt("missing"), "changed": cnt("changed"), "added": cnt("added") }),
                &["ifcSave", "ifcTake"],
            ));
            return json!({ "open": "json", "text": json_text(), "warnings": warnings, "diff": diff });
        }
        let json_time = time(obj_pair("savedAt").filter(|v| truthy(Some(v))).or_else(|| o.get("saved")));
        if json_time >= time(n.get("savedAt")) || !n.get("jsonText").is_some_and(|t| truthy(Some(t))) {
            warnings.push(warn("ifc.native.stale", "ifc.native.stale.ifc", json!({ "ifc": ifc_name, "json": json_name }), &["ifcSave"]));
            return json!({ "open": "json", "text": json_text(), "warnings": warnings, "diff": diff });
        }
        warnings.push(warn("ifc.native.stale", "ifc.native.stale.json", json!({ "ifc": ifc_name, "json": json_name }), &["ifcSave"]));
        return json!({ "open": "embedded", "text": n["jsonText"], "warnings": warnings, "diff": diff });
    }
    if ifc.is_some() {
        let Some(n) = n else { return json!({ "open": "import", "warnings": warnings, "diff": diff }) };
        if !n.get("jsonText").is_some_and(|t| truthy(Some(t))) {
            warnings.push(warn("ifc.native.changed", "ifc.native.noembed", json!({ "ifc": ifc_name }), &["ifcTake"]));
            return json!({ "open": "import", "warnings": warnings, "diff": diff });
        }
        if intact {
            return json!({ "open": "embedded", "text": n["jsonText"], "warnings": warnings, "diff": diff });
        }
        warnings.push(warn(
            "ifc.native.changed",
            "ifc.native.changed.alone",
            json!({ "ifc": ifc_name, "missing": cnt("missing"), "changed": cnt("changed"), "added": cnt("added") }),
            &["ifcSave", "ifcTake"],
        ));
        return json!({ "open": "embedded", "text": n["jsonText"], "warnings": warnings, "diff": diff, "reconcile": true });
    }
    if json.is_some() {
        if !obj.as_ref().is_some_and(|o| truthy(Some(o))) {
            return json!({ "open": "none", "warnings": warnings, "diff": diff });
        }
        if let Some(p) = obj_pair("ifc").filter(|p| truthy(Some(p))) {
            warnings.push(warn("ifc.native.missing", "ifc.native.missing", json!({ "ifc": p, "json": json_name }), &["ifcSave"]));
        }
        return json!({ "open": "json", "text": json_text(), "warnings": warnings, "diff": diff });
    }
    json!({ "open": "none", "warnings": warnings, "diff": diff })
}

/// `/^(?:el\|)?(al|road|pad|pipe|struct|parcel|mass|building|storey)\|([^|]+)/` → (kind, id).
fn obj_of(tag: Option<&Value>) -> Option<(String, String)> {
    let t = tag.and_then(Value::as_str)?;
    let t = t.strip_prefix("el|").unwrap_or(t);
    let mut parts = t.splitn(3, '|');
    let kind = parts.next()?;
    if !["al", "road", "pad", "pipe", "struct", "parcel", "mass", "building", "storey"].contains(&kind) {
        return None;
    }
    let rest = t.get(kind.len() + 1..).filter(|_| t.as_bytes().get(kind.len()) == Some(&b'|'))?;
    let id: String = rest.chars().take_while(|c| *c != '|').collect();
    (!id.is_empty()).then(|| (kind.to_string(), id))
}
fn name_of(x: &Value) -> Value {
    match x.get("name") {
        Some(n) if truthy(Some(n)) => n.clone(),
        _ => x.get("id").cloned().unwrap_or(Value::Null),
    }
}
fn same_id(x: &Value, id: &str) -> bool {
    x.get("id").is_some_and(|v| js::to_js_string(v) == id)
}

/// `reconcile(obj, diff, readAlignments)`: a lone IFC changed by another program: keep what still matches. An alignment whose elements
/// changed takes the IFC's own alignment (same GlobalId tag) when it can be read; a pad / parcel / mass / pipe / structure whose every
/// element is gone is dropped; nothing else is guessed. → `{ obj, dropped, replaced }`.
pub fn reconcile(mut obj: Value, diff: &Value, read_alignments: &[Value]) -> Value {
    let (mut dropped, mut replaced): (Vec<Value>, Vec<Value>) = (Vec::new(), Vec::new());
    // "kind:id" → (kind, id, changed, missing), in the order first seen
    let mut touched: Vec<(String, String, usize, usize)> = Vec::new();
    for (list, which) in [(&diff["changed"], 0usize), (&diff["missing"], 1usize)] {
        for e in js::arr(Some(list)) {
            let Some((kind, id)) = obj_of(e.get("tag")) else { continue };
            let at = match touched.iter().position(|t| t.0 == kind && t.1 == id) {
                Some(p) => p,
                None => {
                    touched.push((kind, id, 0, 0));
                    touched.len() - 1
                }
            };
            if which == 0 {
                touched[at].2 += 1;
            } else {
                touched[at].3 += 1;
            }
        }
    }
    for (kind, id, changed, missing) in touched {
        if kind == "al" || kind == "road" {
            let Some(pos) = js::arr(obj.get("alignments")).iter().position(|x| same_id(x, &id)) else { continue };
            let al = (kind == "al")
                .then(|| read_alignments.iter().find(|x| x.get("gidTag").and_then(Value::as_str) == Some(format!("al|{id}").as_str())))
                .flatten();
            if let Some(al) = al {
                if let Some(a) = obj["alignments"].get_mut(pos) {
                    for k in ["pis", "pvis", "start"] {
                        a[k] = al.get(k).cloned().unwrap_or(Value::Null);
                    }
                    replaced.push(a.get("name").cloned().unwrap_or(Value::Null));
                }
            } else if kind == "al"
                && missing > 0
                && changed == 0
                && let Some(list) = obj["alignments"].as_array_mut()
            {
                let a = list.remove(pos);
                dropped.push(a.get("name").cloned().unwrap_or(Value::Null));
            }
            continue;
        }
        let list_key = match kind.as_str() {
            "pad" => Some("pads"),
            "parcel" => Some("parcels"),
            "mass" | "building" | "storey" => Some("masses"),
            _ => None,
        };
        if let Some(lk) = list_key
            && missing > 0
            && changed == 0
            && let Some(pos) = js::arr(obj.get(lk)).iter().position(|q| same_id(q, &id))
            && let Some(list) = obj[lk].as_array_mut()
        {
            let x = list.remove(pos);
            dropped.push(name_of(&x));
        }
        if (kind == "pipe" || kind == "struct") && missing > 0 && changed == 0 && truthy(obj.get("network")) {
            let key = if kind == "pipe" { "pipes" } else { "structures" };
            let found = js::arr(obj["network"].get(key)).iter().position(|q| same_id(q, &id));
            if let Some(pos) = found
                && let Some(list) = obj["network"][key].as_array_mut()
            {
                let x = list.remove(pos);
                if kind == "struct" {
                    let xid = x.get("id").cloned().unwrap_or(Value::Null);
                    if let Some(pipes) = obj["network"]["pipes"].as_array_mut() {
                        pipes.retain(|q| q.get("from") != Some(&xid) && q.get("to") != Some(&xid));
                    }
                }
                dropped.push(name_of(&x));
            }
        }
    }
    json!({ "obj": obj, "dropped": dropped, "replaced": replaced })
}
