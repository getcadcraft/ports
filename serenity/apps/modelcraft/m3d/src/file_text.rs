//! file-text.js — the .modelcraft text, as written (0.10 PERF.38): `prettyJson` (one property per line, indent 1, lists of
//! plain numbers on one line, so a version-control diff and merge read the file; the same JSON) and the autosave's first
//! copy with each mesh's `slotHash` as the text reads back (`fileTextChecked`). The meshes' arrays are already base64 text in
//! a `serde_json::Value` (the JS keeps typed arrays until `encodeRaw`), so `fileText` is `pretty_json` of the value. The
//! page's worker plumbing (`useLang`, `exportFile`) is not here.

use serde_json::{Map, Value};

use crate::json::Out;
use crate::mesh_ws::Mesh;
use crate::paint::is_paint;

fn scalar(v: &Value) -> String {
    let mut o = Out::new(false);
    o.value(v);
    o.s
}

fn plain_numbers(a: &[Value]) -> bool {
    !a.is_empty() && a.iter().all(|x| x.as_f64().is_some_and(f64::is_finite) && x.is_number())
}

fn write(v: &Value, depth: usize, out: &mut String) {
    match v {
        Value::Array(a) if a.is_empty() => out.push_str("[]"),
        Value::Array(a) if plain_numbers(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&scalar(x));
            }
            out.push(']');
        }
        Value::Array(a) => {
            out.push_str("[\n");
            for (i, x) in a.iter().enumerate() {
                out.push_str(&" ".repeat(depth + 1));
                write(x, depth + 1, out);
                out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
            }
            out.push_str(&" ".repeat(depth));
            out.push(']');
        }
        Value::Object(o) if o.is_empty() => out.push_str("{}"),
        Value::Object(o) => {
            out.push_str("{\n");
            for (i, (k, x)) in o.iter().enumerate() {
                out.push_str(&" ".repeat(depth + 1));
                out.push_str(&scalar(&Value::String(k.clone())));
                out.push_str(": ");
                write(x, depth + 1, out);
                out.push_str(if i + 1 < o.len() { ",\n" } else { "\n" });
            }
            out.push_str(&" ".repeat(depth));
            out.push('}');
        }
        other => out.push_str(&scalar(other)),
    }
}

/// `prettyJson(obj)`: `JSON.stringify(obj, null, 1)` with every list of plain numbers on one line.
pub fn pretty_json(v: &Value) -> String {
    let mut s = String::new();
    write(v, 0, &mut s);
    s
}

/// `fileText({ j })`: what `modelText()` writes from the model's JSON.
pub fn file_text(j: &Value) -> String {
    pretty_json(j)
}

/// `fileTextChecked({ j })`: the same text, and for each mesh definition `Mesh.slotHash()` of the mesh that text reads back
/// as (a mesh that does not read back is left out: it is written whole later).
pub fn file_text_checked(j: &Value) -> (String, Map<String, Value>) {
    let mut slots = Map::new();
    if let Some(defs) = j.get("defs").and_then(Value::as_array) {
        for d in defs {
            let (Some(id), true) = (d.get("id").and_then(Value::as_str), d.get("kind").and_then(Value::as_str) == Some("mesh")) else {
                continue;
            };
            if !crate::json::truthy(d.get("mesh")) {
                continue;
            }
            if let Ok(m) = Mesh::from_json(&d["mesh"], &is_paint) {
                slots.insert(id.to_string(), Value::String(m.slot_hash()));
            }
        }
    }
    (pretty_json(j), slots)
}
