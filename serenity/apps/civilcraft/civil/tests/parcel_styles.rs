//! parcel-styles.js (0.17.0), every exported function but `paintStyled` (it draws on a canvas), against the module run under Node:
//!   node ps_oracle.mjs > tests/data/parcel_styles_oracle.json
//! (hand-made and random styles, rings and parcels from a fixed seed; the changes run one after the other on a project state;
//! a hatch's pieces are summarised by their count, first, last and a weighted sum, or listed whole when there are few.)

mod oracle_util;
use cc_civil::geo::P2;
use cc_civil::parcel_styles as ps;
use oracle_util::assert_same;
use ps::Style;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/parcel_styles_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn nonnull(v: &Value) -> Option<&Value> {
    Some(v).filter(|v| !v.is_null())
}
fn styles(v: &Value) -> Vec<Value> {
    list(v)
}
fn sv(s: &[Style]) -> Value {
    json!(s.iter().map(Style::to_value).collect::<Vec<_>>())
}
fn seg_sm(s: &[[f64; 4]]) -> Value {
    let sum = s.iter().fold(0.0, |a, q| a + q[0] * 1.7 + q[1] * 0.3 + q[2] * 0.11 + q[3] * 0.07);
    json!({ "n": s.len(), "first": s.first().map_or(Value::Null, |q| json!(q)), "last": s.last().map_or(Value::Null, |q| json!(q)), "sum": sum, "all": if s.len() <= 12 { json!(s) } else { Value::Null } })
}
/// `normItems`: the pieces of a hatch item are summarised.
fn norm(items: &[Value]) -> Value {
    json!(
        items
            .iter()
            .map(|it| {
                if it["kind"] == json!("segs") {
                    let s: Vec<[f64; 4]> = list(&it["segs"])
                        .iter()
                        .map(|q| {
                            [
                                q[0].as_f64().unwrap_or(0.0),
                                q[1].as_f64().unwrap_or(0.0),
                                q[2].as_f64().unwrap_or(0.0),
                                q[3].as_f64().unwrap_or(0.0),
                            ]
                        })
                        .collect();
                    let mut o = it.clone();
                    o["segs"] = seg_sm(&s);
                    o
                } else {
                    it.clone()
                }
            })
            .collect::<Vec<_>>()
    )
}

#[test]
fn cleaners_and_lists() {
    let o = oracle();
    let i = &o["in"];
    assert_same(&o["cleanName"], &json!(list(&i["names"]).iter().map(|v| ps::clean_name(nonnull(v))).collect::<Vec<_>>()), "cleanName");
    assert_same(&o["cleanLayer"], &json!(list(&i["layers"]).iter().map(|v| ps::clean_layer(nonnull(v))).collect::<Vec<_>>()), "cleanLayer");
    assert_same(
        &o["cleanStyleId"],
        &json!(list(&i["ids"]).iter().map(|v| ps::clean_style_id(nonnull(v))).collect::<Vec<_>>()),
        "cleanStyleId",
    );
    assert_same(
        &o["cleanStyle"],
        &json!(list(&i["styles"]).iter().map(|v| ps::clean_style(v).map_or(Value::Null, |s| s.to_value())).collect::<Vec<_>>()),
        "cleanStyle",
    );
    assert_same(&o["readyStyles"], &sv(&ps::ready_styles()), "readyStyles");
    assert_same(
        &o["cleanStyles"],
        &json!(list(&i["lists"]).iter().map(|l| sv(&ps::clean_styles(nonnull(l)))).collect::<Vec<_>>()),
        "cleanStyles",
    );
    assert_same(&o["stylesOf"], &json!(list(&i["states"]).iter().map(|st| sv(&ps::styles_of(st))).collect::<Vec<_>>()), "stylesOf");
    let all = ps::ready_styles();
    let got: Vec<Value> = list(&i["parcelStyleIds"])
        .iter()
        .map(|id| {
            let id = id.as_str();
            json!([ps::style_of(id, &all).to_value(), ps::style_of(id, &all[1..2]).to_value(), ps::style_of(id, &[]).to_value()])
        })
        .collect();
    assert_same(&o["styleOf"], &json!(got), "styleOf");
    let c = &o["consts"];
    assert_eq!(c["STD"], json!(ps::STD));
    assert_eq!(c["MAX_STYLES"].as_u64(), Some(ps::MAX_STYLES as u64));
    assert_eq!(
        (
            c["MAX_HATCH"].as_f64(),
            c["MAX_HATCH_ALL"].as_f64(),
            c["MIN_SPACING"].as_f64(),
            c["MAX_SPACING"].as_f64(),
            c["MAX_WEIGHT"].as_f64(),
            c["HATCH_WIDTH"].as_f64()
        ),
        (
            Some(ps::MAX_HATCH),
            Some(ps::MAX_HATCH_ALL),
            Some(ps::MIN_SPACING),
            Some(ps::MAX_SPACING),
            Some(ps::MAX_WEIGHT),
            Some(ps::HATCH_WIDTH)
        )
    );
    assert_eq!(c["FILLS"], json!(ps::FILLS));
    assert_eq!(c["PATTERNS"], json!(ps::PATTERNS));
}

#[test]
fn changes() {
    let o = oracle();
    let ops = list(&o["in"]["ops"]);
    for (run, want) in list(&o["ops"]).iter().enumerate() {
        let mut st = want["fresh"].clone();
        for (n, (op, step)) in ops.iter().zip(list(&want["steps"])).enumerate() {
            let r: Value = match op["op"].as_str().unwrap_or("") {
                "add" => ps::add_style(&mut st, op["id"].as_str().unwrap_or(""), op["name"].as_str().unwrap_or(""), op.get("from"))
                    .map_or(Value::Null, |s| s.to_value()),
                "update" => json!(ps::update_style(&mut st, op["id"].as_str().unwrap_or(""), &op["patch"])),
                "set" => {
                    ps::set_parcel_style(&mut st, &list(&op["ids"]), op["style"].as_str().unwrap_or(""));
                    Value::Null
                }
                "using" => json!(ps::parcels_using(&st, op["id"].as_str().unwrap_or(""))),
                _ => json!(ps::delete_style(
                    &mut st,
                    op["id"].as_str().unwrap_or(""),
                    op.get("give").and_then(Value::as_str).unwrap_or(ps::STD)
                )),
            };
            assert_same(&step["r"], &r, &format!("run {run} step {n} result"));
            assert_same(&step["state"], &st, &format!("run {run} step {n} state"));
        }
    }
    let mut st = json!({ "parcelStyles": (0..200).map(|i| json!({ "id": format!("ps{i}"), "name": "n" })).collect::<Vec<_>>() });
    let r = ps::add_style(&mut st, "ps999", "x", None);
    assert_eq!(
        (r.is_none(), st["parcelStyles"].as_array().map(Vec::len)),
        (o["full"][0].is_null(), o["full"][1].as_u64().map(|n| n as usize))
    );
}

fn ring(v: &Value) -> Vec<P2> {
    list(v).iter().map(|p| P2 { x: p["x"].as_f64().unwrap_or(0.0), y: p["y"].as_f64().unwrap_or(0.0) }).collect()
}

#[test]
fn hatch() {
    let o = oracle();
    let i = &o["in"];
    let rings = list(&i["rings"]);
    let got: Vec<Value> = list(&i["hatchArgs"])
        .iter()
        .map(|c| {
            let max = c["max"].as_f64().unwrap_or(0.0);
            let h = ps::hatch_segments(
                &ring(&rings[c["ring"].as_u64().unwrap_or(0) as usize]),
                c["pattern"].as_str().unwrap_or(""),
                c["angle"].as_f64().unwrap_or(0.0),
                c["spacing"].as_f64().unwrap_or(f64::NAN),
                max,
            );
            let mut v = seg_sm(&h.segs);
            v["factor"] = json!(h.factor);
            v
        })
        .collect();
    assert_same(&o["hatchSegments"], &json!(got), "hatchSegments");
    assert!(list(&o["hatchSegments"]).iter().any(|h| h["factor"].as_f64().is_some_and(|f| f > 1.0)));
}

#[test]
fn items_and_layers() {
    let o = oracle();
    let i = &o["in"];
    let sts: Vec<Style> = styles(&i["pStyles"]).iter().filter_map(ps::clean_style).collect();
    assert_same(&i["pStyles"], &sv(&sts), "the styles read back");
    let parcels = list(&i["parcels"]);
    let opts = list(&i["opts"]);
    let mut got = Vec::new();
    for p in [&parcels[0], &parcels[1], &parcels[4]] {
        for s in &sts {
            for op in &opts {
                let r = ps::parcel_items(
                    p,
                    s,
                    op["units"].as_str().unwrap_or("ft"),
                    op["unitPerMm"].as_f64().unwrap_or(1.0),
                    op["max"].as_f64().unwrap_or(ps::MAX_HATCH),
                );
                got.push(json!({ "items": norm(&r.items), "count": r.count, "factor": r.factor }));
            }
        }
    }
    assert_same(&o["parcelItems"], &json!(got), "parcelItems");
    let r = ps::parcel_items(&parcels[0], &sts[2], "ft", 1.0, ps::MAX_HATCH);
    assert_same(
        &o["parcelItemsDefault"],
        &json!({ "items": norm(&r.items), "count": r.count, "factor": r.factor }),
        "parcelItems defaults",
    );
    let mut got = Vec::new();
    for (units, upm) in [("ft", 1.0), ("m", 0.2), ("ft", 0.01)] {
        let (items, report) = ps::styled_parcels(&parcels, &sts, units, upm);
        got.push(json!({ "items": norm(&items), "report": report.iter().map(|(k, c, f)| json!([k, { "count": c, "factor": f }])).collect::<Vec<_>>() }));
    }
    assert_same(&o["styledParcels"], &json!(got), "styledParcels");
    let (items, report) = ps::styled_parcels(&parcels[..3], &sts, "ft", 1.0);
    assert_same(
        &o["styledParcelsDefault"],
        &json!({ "items": norm(&items), "report": report.iter().map(|(k, c, f)| json!([k, { "count": c, "factor": f }])).collect::<Vec<_>>() }),
        "styledParcels defaults",
    );
    assert_same(&o["nearestAci"], &json!(list(&i["colors"]).iter().map(|c| ps::nearest_aci(c.as_str())).collect::<Vec<_>>()), "nearestAci");
    let (ll, li) = (list(&i["layerList"]), list(&i["layerItems"]));
    let got = json!([
        ps::with_style_layers(&ll, &li),
        ps::with_style_layers(&ll, &[]),
        ps::with_style_layers(&ll, &[json!({ "layer": "A" }), Value::Null]),
        ps::with_style_layers(&[], &li)
    ]);
    assert_same(&o["withStyleLayers"], &got, "withStyleLayers");
    assert_same(&o["isStyled"], &json!(list(&i["styledItems"]).iter().map(ps::is_styled).collect::<Vec<_>>()), "isStyled");
    let got: Vec<Value> = list(&i["swatchArgs"])
        .iter()
        .map(|a| {
            norm(&ps::swatch_items(&sts[a[0].as_u64().unwrap_or(0) as usize], a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(0.0)))
        })
        .collect();
    assert_same(&o["swatch"], &json!(got), "swatchItems");
}
