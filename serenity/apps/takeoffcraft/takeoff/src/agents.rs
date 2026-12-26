//! `agents.js` — TakeoffCraft for AI assistants and scripts (docs/AGENTS-SPEC.md §5.2): the DOM-free readers the live tools
//! answer with. `takeoff_summary`, `items_list`, `takeoff_quantities` and `takeoff_estimate` give the assistant its read-only
//! view of the takeoff; `obj_s` is the schema helper the tool definitions are written with.
//!
//! Not here: `installAgents` (it registers the tools with the host's control channel, `getHost().control`, which this tree
//! has no counterpart of), the edit tools over a live model (`addItemsTo`, `addMarksTo`, the CAD tools) and the tool schemas.

use crate::estimate_layout::{estimate_layout, layout_answer, sheet_layout};
use crate::estimate_signoff::{missing_rates, signoff_holds};
use crate::jv::{self, Obj, n, s};
use crate::model::{QOpts, estimate_all, item_qty, quantities, sheet_breakdown};
use crate::units::{format_rate, unit_label};
use serde_json::{Value, json};
use std::collections::HashMap;

/// `r4(n)`: a number rounded to four decimals; anything else as it is.
fn r4(v: Option<&Value>) -> Value {
    match v {
        Some(Value::Number(x)) => match x.as_f64() {
            Some(f) if f.is_finite() => n(cc_m3d::js::round(f * 1e4) / 1e4),
            _ => Value::Number(x.clone()),
        },
        Some(other) => other.clone(),
        None => Value::Null,
    }
}
fn r4f(x: f64) -> Value {
    r4(Some(&n(x)))
}

fn group3(whole: &str) -> String {
    let mut out = String::new();
    let len = whole.chars().count();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && len.saturating_sub(i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `money(cents)`: `-$1,234.56` (en-US, two decimals).
pub fn money(cents: f64) -> String {
    let a = cents.abs() / 100.0;
    let text = format!("{a:.2}");
    let (whole, frac) = text.split_once('.').unwrap_or((text.as_str(), "00"));
    format!("{}${}.{}", if cents < 0.0 { "-" } else { "" }, group3(whole), frac)
}

/// `objS(properties, required)`: the JSON schema of an object with exactly these properties.
pub fn obj_s(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

fn list<'a>(state: &'a Value, k: &str) -> &'a [Value] {
    jv::arr(state.get(k)).map_or(&[][..], Vec::as_slice)
}

/// `takeoffSummary(state, sheetLabel)`: the takeoff in a few numbers.
pub fn takeoff_summary(state: &Value, sheet_label: &dyn Fn(&str) -> String) -> Value {
    let q = quantities(state, &QOpts::default());
    let unscaled: f64 = q.list.iter().fold(0.0, |a, (_, qq)| a + qq.unscaled);
    let files: Vec<Value> =
        list(state, "files").iter().map(|f| json!({ "name": f.get("name"), "pages": f.get("pages"), "sha256": f.get("hash") })).collect();
    let scaled: Vec<Value> = jv::obj(state.get("sheets"))
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| {
                    let sc = v.get("scale").filter(|x| jv::truthy(Some(x)))?;
                    let label = [sc.get("label"), sc.get("preset")].into_iter().flatten().find(|x| jv::truthy(Some(x))).cloned();
                    Some(json!({ "sheet": sheet_label(k), "scale": label.unwrap_or(Value::Null) }))
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "name": state.get("name"), "items": list(state, "items").len(), "marks": list(state, "marks").len(),
        "files": files, "scaledSheets": scaled, "unscaledMarks": n(unscaled),
        "bidAreas": list(state, "areas").iter().map(|a| a.get("name").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>(),
    })
}

/// `itemsList(state)`: the items as the assistant sees them.
pub fn items_list(state: &Value) -> Value {
    Value::Array(
        list(state, "items")
            .iter()
            .map(|it| {
                let waste = jv::num(it.get("waste")).filter(|w| *w != 0.0).unwrap_or(0.0);
                let height = jv::num(it.get("heightFt")).filter(|w| *w != 0.0).unwrap_or(0.0);
                let mat = jv::num(it.get("mat")).filter(|w| *w != 0.0).unwrap_or(0.0);
                let lab = jv::num(it.get("lab")).filter(|w| *w != 0.0).unwrap_or(0.0);
                let unit = jv::to_string(it.get("unit"));
                json!({
                    "id": it.get("id"), "name": it.get("name"), "type": it.get("type"), "unit": unit_label(&unit), "color": it.get("color"),
                    "heightFt": r4f(height), "wastePercent": r4f(waste / 100.0),
                    "materialPerUnit": format_rate(mat), "laborPerUnit": format_rate(lab),
                    "components": list(it, "components").iter()
                        .map(|c| json!({ "name": c.get("name"), "unit": c.get("unit"), "formula": c.get("formula") })).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

/// `takeoffQuantities(state, sheetLabel, { by })`: quantities per item (default) or per sheet.
pub fn takeoff_quantities(state: &Value, sheet_label: &dyn Fn(&str) -> String, by: &str) -> Value {
    let q = quantities(state, &QOpts::default());
    if by == "sheet" {
        let sb = sheet_breakdown(state, &q);
        let rows: Vec<Value> = sb
            .iter()
            .map(|r| json!({ "sheet": sheet_label(&jv::to_string(r.get("sheet"))), "item": r.get("name"), "quantity": r4(r.get("qty")), "unit": r.get("unit"), "marks": r.get("marks") }))
            .collect();
        let lay = layout_answer(&sheet_layout(&Value::Array(sb), sheet_label, None), &json!({ "marks": "marks" }));
        let mut o = Obj::new();
        o.insert("rows".into(), Value::Array(rows));
        if jv::truthy(Some(&lay)) {
            o.insert("layout".into(), lay);
        }
        return Value::Object(o);
    }
    let items: Vec<Value> = list(state, "items")
        .iter()
        .map(|it| {
            let id = jv::to_string(it.get("id"));
            let empty = crate::model::Q::default();
            let qq = q.get(&id).unwrap_or(&empty);
            let ty = jv::to_string(it.get("type"));
            let qty =
                if ty == "fixed" { qq.fixed.unwrap_or_else(|| jv::num(it.get("qty")).unwrap_or(f64::NAN)) } else { item_qty(it, &qq.tot) };
            let unit = jv::to_string(it.get("unit"));
            let mut o = Obj::new();
            o.insert("id".into(), it.get("id").cloned().unwrap_or(Value::Null));
            o.insert("name".into(), it.get("name").cloned().unwrap_or(Value::Null));
            o.insert("type".into(), it.get("type").cloned().unwrap_or(Value::Null));
            o.insert("unit".into(), s(unit_label(&unit)));
            o.insert("quantity".into(), r4f(qty));
            o.insert("marks".into(), n(qq.tot.marks));
            o.insert("unscaledMarks".into(), n(qq.unscaled));
            o.insert("sheets".into(), Value::Array(qq.by_sheet.iter().map(|(k, _)| s(sheet_label(k))).collect()));
            if ty == "area" {
                o.insert("perimeterFt".into(), r4f(qq.tot.perimeter_ft));
            }
            if ty == "linear" && jv::num(it.get("heightFt")).is_some_and(|h| h > 0.0) {
                o.insert("heightFt".into(), r4(it.get("heightFt")));
            }
            Value::Object(o)
        })
        .collect();
    json!({ "items": items })
}

/// `takeoffEstimate(state)`: the priced estimate as the assistant reads it.
pub fn takeoff_estimate(state: &Value) -> Value {
    let e = estimate_all(state);
    let ej = e.to_json();
    let mut marks_of: HashMap<String, Vec<Value>> = HashMap::new();
    for m in list(state, "marks") {
        marks_of.entry(jv::to_string(m.get("item"))).or_default().push(m.get("id").cloned().unwrap_or(Value::Null));
    }
    let rows: Vec<Value> = e
        .rows
        .iter()
        .map(|r| {
            let mut o = Obj::new();
            for k in ["kind", "name", "unit"] {
                o.insert(k.into(), r.get(k).cloned().unwrap_or(Value::Null));
            }
            if jv::truthy(r.get("error")) {
                if let Some(f) = r.get("formula") {
                    o.insert("formula".into(), f.clone());
                }
                o.insert("error".into(), r.get("error").cloned().unwrap_or(Value::Null));
            } else {
                if jv::truthy(r.get("formula")) {
                    o.insert("formula".into(), r.get("formula").cloned().unwrap_or(Value::Null));
                }
                let waste = jv::num(r.get("waste")).filter(|w| *w != 0.0).unwrap_or(0.0);
                let mat = jv::num(r.get("mat")).filter(|w| *w != 0.0).unwrap_or(0.0);
                let lab = jv::num(r.get("lab")).filter(|w| *w != 0.0).unwrap_or(0.0);
                let total = jv::num(r.get("total")).unwrap_or(f64::NAN);
                o.insert("quantity".into(), r4(r.get("qty")));
                o.insert("wastePercent".into(), r4f(waste / 100.0));
                o.insert("quantityWithWaste".into(), r4(r.get("qtyW")));
                o.insert("materialPerUnit".into(), s(format_rate(mat)));
                o.insert("laborPerUnit".into(), s(format_rate(lab)));
                o.insert("materialCents".into(), r.get("matExt").cloned().unwrap_or(Value::Null));
                o.insert("laborCents".into(), r.get("labExt").cloned().unwrap_or(Value::Null));
                o.insert("totalCents".into(), r.get("total").cloned().unwrap_or(Value::Null));
                o.insert("total".into(), s(money(total)));
                if jv::truthy(r.get("unscaled")) {
                    o.insert("unscaledMarks".into(), r.get("unscaled").cloned().unwrap_or(Value::Null));
                }
                if jv::truthy(r.get("noRate")) {
                    o.insert("missingRate".into(), Value::Bool(true));
                }
            }
            let ids = marks_of.get(&jv::to_string(r.get("itemId"))).cloned().unwrap_or_default();
            o.insert("itemId".into(), r.get("itemId").cloned().unwrap_or(Value::Null));
            o.insert("markCount".into(), n(ids.len() as f64));
            o.insert("marks".into(), Value::Array(ids.into_iter().take(200).collect()));
            Value::Object(o)
        })
        .collect();
    let missing: Vec<Value> = missing_rates(&ej)
        .iter()
        .map(|x| json!({ "kind": x.get("kind"), "name": x.get("name"), "unit": x.get("unit"), "quantity": r4(x.get("qty")) }))
        .collect();
    let so = state.get("signoff").filter(|v| jv::truthy(Some(v)) && signoff_holds(state));
    let signoff = match so {
        Some(so) => {
            let mut o = Obj::new();
            o.insert("signedOff".into(), Value::Bool(true));
            o.insert("by".into(), so.get("by").cloned().unwrap_or(Value::Null));
            if jv::truthy(so.get("role")) {
                o.insert("role".into(), so.get("role").cloned().unwrap_or(Value::Null));
            }
            o.insert("at".into(), so.get("at").cloned().unwrap_or(Value::Null));
            o.insert("totalCents".into(), so.get("total").cloned().unwrap_or(Value::Null));
            o.insert("total".into(), s(money(jv::num(so.get("total")).unwrap_or(f64::NAN))));
            o.insert("linesWithNoRateWhenSigned".into(), so.get("missing").cloned().unwrap_or(Value::Null));
            Value::Object(o)
        }
        None => json!({ "signedOff": false }),
    };
    let handover = match state.get("handover").filter(|v| jv::truthy(Some(v))) {
        Some(h) => {
            json!({ "handedOver": true, "readOnly": true, "by": h.get("by"), "at": h.get("at"), "sealIntact": h.get("sealOk"), "review": h.get("review") })
        }
        None => {
            let mut o = Obj::new();
            o.insert("handedOver".into(), Value::Bool(false));
            if let Some(c) = state.get("copyOf").filter(|v| jv::truthy(Some(v))) {
                o.insert("workingCopyOf".into(), json!({ "by": c.get("by"), "at": c.get("at") }));
            }
            Value::Object(o)
        }
    };
    let mut out = Obj::new();
    out.insert("rows".into(), Value::Array(rows));
    out.insert("materialCents".into(), n(e.mat_total));
    out.insert("laborCents".into(), n(e.lab_total));
    out.insert("totalCents".into(), n(e.total));
    out.insert("total".into(), s(money(e.total)));
    out.insert("errors".into(), n(e.errors));
    out.insert("unscaledMarks".into(), n(e.unscaled));
    out.insert("incomplete".into(), Value::Bool(e.incomplete));
    out.insert("missingRates".into(), Value::Array(missing.clone()));
    out.insert("missingRateCount".into(), n(missing.len() as f64));
    let lay =
        layout_answer(&estimate_layout(state, &ej, None), &json!({ "mat": "materialCents", "lab": "laborCents", "total": "totalCents" }));
    if jv::truthy(Some(&lay)) {
        out.insert("layout".into(), lay);
    }
    out.insert("signoff".into(), signoff);
    out.insert(
        "signoffNote".into(),
        s("Only a person signs an estimate off, in TakeoffCraft (Quantities › Sign off the estimate). No tool signs. Any change to a quantity, a rate or a line clears the sign-off."),
    );
    out.insert("handover".into(), handover);
    Value::Object(out)
}
