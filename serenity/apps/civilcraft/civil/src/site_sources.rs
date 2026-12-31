//! site-sources.js (0.17.0, 0.8 EG.63): "Address to site". The importer framework that turns layers read from open-data files into what a site
//! needs to know for a point: the parcel, the buildings round it, the zoning, the soils and the flood zone; plus the items the site-context
//! builder takes. No network: the files and the point are brought, the layers are what the GIS readers return.
//!
//! A layer is `{ name, geom: "pt"|"ln"|"pg", fields, features: [{ g: { t, c }, p }] }` in the layer's own coordinates (longitude/latitude
//! for GeoJSON). The registry (`KINDS`, the field-name tables and the 19 `SOURCES`) is the JavaScript's own data, kept as
//! `site_sources_registry.json` (generated from `site-sources.js`, text unchanged).

use crate::js::JsHypot;
use serde_json::{Map, Value, json};
use std::sync::OnceLock;

use crate::js::{arr, jnum};

fn registry() -> &'static Value {
    static R: OnceLock<Value> = OnceLock::new();
    R.get_or_init(|| serde_json::from_str(include_str!("site_sources_registry.json")).unwrap_or(Value::Null))
}
/// `KINDS`.
pub fn kinds() -> Vec<String> {
    arr(registry().get("kinds")).iter().filter_map(|k| k.as_str().map(String::from)).collect()
}
/// `SOURCES`.
pub fn sources() -> Vec<Value> {
    arr(registry().get("sources")).to_vec()
}
/// The field-name tables (`NAMES`): kind → field → the upper-cased names it is read under.
pub fn names() -> Value {
    registry().get("names").cloned().unwrap_or(Value::Null)
}

type Pt = [f64; 2];
/// A reader's geometry.
#[derive(Clone, Debug)]
pub enum Geom {
    Pt(Pt),
    Ln(Vec<Vec<Pt>>),
    /// polygons of rings (the first ring is the outer one, the rest are holes)
    Pg(Vec<Vec<Vec<Pt>>>),
}
fn pt(v: &Value) -> Pt {
    let a = arr(Some(v));
    let n = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [n(0), n(1)]
}
fn ring(v: &Value) -> Vec<Pt> {
    arr(Some(v)).iter().map(pt).collect()
}
impl Geom {
    fn from_json(v: &Value) -> Option<Geom> {
        let c = v.get("c")?;
        match v.get("t")?.as_str()? {
            "pt" => Some(Geom::Pt(pt(c))),
            "ln" => Some(Geom::Ln(arr(Some(c)).iter().map(ring).collect())),
            "pg" => Some(Geom::Pg(arr(Some(c)).iter().map(|poly| arr(Some(poly)).iter().map(ring).collect()).collect())),
            _ => None,
        }
    }
    fn lines_json(&self) -> Value {
        match self {
            Geom::Ln(l) => {
                Value::Array(l.iter().map(|r| Value::Array(r.iter().map(|p| json!([jnum(p[0]), jnum(p[1])])).collect())).collect())
            }
            _ => Value::Null,
        }
    }
    fn polys_json(&self) -> Value {
        match self {
            Geom::Pg(g) => Value::Array(g.iter().map(|poly| Value::Array(poly.iter().map(|r| ring_json(r)).collect())).collect()),
            _ => Value::Null,
        }
    }
}
fn ring_json(r: &[Pt]) -> Value {
    Value::Array(r.iter().map(|p| json!([jnum(p[0]), jnum(p[1])])).collect())
}

/// One feature of a layer.
#[derive(Clone, Debug)]
pub struct Feat {
    pub g: Option<Geom>,
    pub p: Option<Map<String, Value>>,
}
/// A layer as the readers return it.
#[derive(Clone, Debug, Default)]
pub struct Layer {
    pub geom: String,
    /// the field names (`f.name ?? f`)
    pub fields: Vec<String>,
    pub features: Vec<Feat>,
}
/// `{ kind?, layer, fields? }`: a layer with the kind a person gave it and the field names they point at.
#[derive(Clone, Debug, Default)]
pub struct LayerIn {
    pub kind: Option<String>,
    pub layer: Layer,
    pub fields: Map<String, Value>,
}
impl LayerIn {
    pub fn from_json(v: &Value) -> LayerIn {
        let l = v.get("layer").cloned().unwrap_or(Value::Null);
        let fields = arr(l.get("fields"))
            .iter()
            .map(|f| match f.get("name").filter(|n| !n.is_null()) {
                Some(n) => crate::js::to_js_string(n),
                None => crate::js::to_js_string(f),
            })
            .collect();
        let features = arr(l.get("features"))
            .iter()
            .map(|f| Feat { g: f.get("g").and_then(Geom::from_json), p: f.get("p").and_then(Value::as_object).cloned() })
            .collect();
        LayerIn {
            kind: v.get("kind").and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from),
            layer: Layer { geom: l.get("geom").and_then(Value::as_str).unwrap_or("").into(), fields, features },
            fields: v.get("fields").and_then(Value::as_object).cloned().unwrap_or_default(),
        }
    }
}

fn norm(s: &str) -> String {
    s.to_uppercase().chars().filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit()).collect()
}

/// `areaClass(r)`.
fn area_class(r: &Map<String, Value>) -> &'static str {
    let is = |k: &str, v: &str| r.get(k).and_then(Value::as_str) == Some(v);
    if is("natural", "water") || is("waterway", "riverbank") || is("waterway", "dock") {
        "water"
    } else if is("natural", "wood")
        || is("leisure", "park")
        || is("leisure", "garden")
        || ["grass", "forest", "meadow", "recreation_ground"].iter().any(|v| is("landuse", v))
    {
        "green"
    } else {
        ""
    }
}

fn pick(props: Option<&Map<String, Value>>, names: &[Value]) -> Option<Value> {
    let props = props?;
    let mut idx: Vec<(String, &String)> = Vec::new();
    for k in props.keys() {
        let n = norm(k);
        match idx.iter_mut().find(|e| e.0 == n) {
            Some(e) => e.1 = k,
            None => idx.push((n, k)),
        }
    }
    for n in names {
        let n = n.as_str().unwrap_or("");
        if let Some(e) = idx.iter().find(|e| e.0 == n) {
            return props.get(e.1).cloned();
        }
    }
    None
}

/// `mapFeature(kind, props, over)`: the fields a kind needs, found under any of the usual names (a field that is undefined is left out).
pub fn map_feature(kind: &str, props: Option<&Map<String, Value>>, over: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    let names = names();
    let Some(table) = names.get(kind).and_then(Value::as_object) else { return out };
    for (field, list) in table {
        let v = match over.get(field) {
            Some(f) => props.and_then(|p| p.get(&crate::js::to_js_string(f))).cloned(),
            None => pick(props, arr(Some(list))),
        };
        if let Some(v) = v {
            out.insert(field.clone(), v);
        }
    }
    out
}

/// `guessKind(layer)`: `(kind, score)` from the field names (and the geometry).
pub fn guess_kind(layer: &Layer) -> Option<(String, f64)> {
    let have: Vec<String> = layer.fields.iter().map(|f| norm(f)).collect();
    let names = names();
    let score = |kind: &str, keys: &[&str]| -> f64 {
        keys.iter()
            .filter(|k| arr(names.get(kind).and_then(|t| t.get(**k))).iter().any(|n| have.iter().any(|h| Some(h.as_str()) == n.as_str())))
            .count() as f64
    };
    if layer.geom != "pg" {
        return None;
    }
    let has = |s: &str| have.iter().any(|h| h == s);
    let cands = [
        ("flood", score("flood", &["subtype", "sfha", "bfe"]) * 2.0 + if has("FLDZONE") { 2.0 } else { 0.0 }),
        ("soils", score("soils", &["symbol", "key", "name"]) * 2.0),
        ("parcels", score("parcels", &["id", "owner", "address", "use"]) + 0.1),
        ("zoning", score("zoning", &["code", "desc"])),
        ("buildings", score("buildings", &["height", "levels", "kind"]) + 0.05),
    ];
    let mut best: Option<(&str, f64)> = None;
    for (k, s) in cands {
        if s >= 1.0 && best.is_none_or(|b| s > b.1) {
            best = Some((k, s));
        }
    }
    best.map(|(k, s)| (k.to_string(), s))
}

/// `lonLatBox(lat, lon, radiusM)` → `(minX, minY, maxX, maxY)`.
pub fn lon_lat_box(lat: f64, lon: f64, radius_m: f64) -> (f64, f64, f64, f64) {
    let d_lat = radius_m / 111_320.0;
    let d_lon = radius_m / (111_320.0 * (0.01f64).max((lat * std::f64::consts::PI / 180.0).cos()));
    (lon - d_lon, lat - d_lat, lon + d_lon, lat + d_lat)
}

fn ring_area(r: &[Pt]) -> f64 {
    let n = r.len();
    let mut a = 0.0;
    for i in 0..n {
        if let (Some(p), Some(q)) = (r.get(i), r.get((i + 1) % n)) {
            a += p[0] * q[1] - q[0] * p[1];
        }
    }
    a / 2.0
}
fn in_ring(x: f64, y: f64, r: &[Pt]) -> bool {
    let mut k = false;
    let n = r.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        if let (Some(a), Some(b)) = (r.get(i), r.get(j))
            && ((a[1] > y) != (b[1] > y))
            && x < ((b[0] - a[0]) * (y - a[1])) / (b[1] - a[1]) + a[0]
        {
            k = !k;
        }
        j = i;
    }
    k
}
fn in_poly(x: f64, y: f64, poly: &[Vec<Pt>]) -> bool {
    poly.first().is_some_and(|o| in_ring(x, y, o)) && !poly.iter().skip(1).any(|h| in_ring(x, y, h))
}
fn in_geom(x: f64, y: f64, g: &Geom) -> bool {
    matches!(g, Geom::Pg(c) if c.iter().any(|poly| in_poly(x, y, poly)))
}
type Box4 = (f64, f64, f64, f64);
fn bbox(g: &Geom) -> Box4 {
    let mut b = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut take = |p: &Pt| b = (b.0.min(p[0]), b.1.min(p[1]), b.2.max(p[0]), b.3.max(p[1]));
    match g {
        Geom::Pt(p) => take(p),
        Geom::Ln(l) => l.iter().flatten().for_each(&mut take),
        Geom::Pg(c) => c.iter().flatten().flatten().for_each(&mut take),
    }
    b
}
fn centroid(g: &Geom) -> (f64, f64) {
    let b = bbox(g);
    ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0)
}
fn geom_area(g: &Geom, kx: f64, ky: f64) -> f64 {
    let mut a = 0.0;
    if let Geom::Pg(c) = g {
        for poly in c {
            a += poly.first().map_or(0.0, |o| ring_area(o).abs());
            for h in poly.iter().skip(1) {
                a -= ring_area(h).abs();
            }
        }
    }
    a * kx * ky
}
fn overlaps(a: Box4, b: Box4) -> bool {
    a.0 <= b.2 && a.2 >= b.0 && a.1 <= b.3 && a.3 >= b.1
}
fn text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => crate::js::trim(&crate::js::to_js_string(v)).to_string(),
    }
}
/// `parseFloat`: the longest numeric prefix (digits, one point, a leading minus); `None` when there is none.
fn parse_float(s: &str) -> Option<f64> {
    let b = s.trim_start().as_bytes();
    let mut i = 0;
    if b.first() == Some(&b'-') {
        i += 1;
    }
    let d0 = i;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let mut digits = i - d0;
    if b.get(i) == Some(&b'.') {
        let mut j = i + 1;
        while b.get(j).is_some_and(u8::is_ascii_digit) {
            j += 1;
        }
        digits += j - i - 1;
        if digits > 0 {
            i = j;
        }
    }
    if digits == 0 {
        return None;
    }
    std::str::from_utf8(b.get(..i)?).ok()?.parse::<f64>().ok()
}
fn num(v: Option<&Value>) -> Option<f64> {
    let n = match v {
        Some(Value::Number(n)) => n.as_f64(),
        None | Some(Value::Null) => parse_float(""),
        Some(v) => {
            let s: String = crate::js::to_js_string(v).chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
            parse_float(&s)
        }
    };
    n.filter(|x| x.is_finite())
}
fn jopt(v: Option<f64>) -> Value {
    v.map_or(Value::Null, jnum)
}

/// The options of `siteAt`.
pub struct SiteOpts {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub geographic: bool,
    pub grid: usize,
}
impl SiteOpts {
    pub fn new(x: f64, y: f64) -> SiteOpts {
        SiteOpts { x, y, radius: 150.0, geographic: false, grid: 40 }
    }
}

struct Hit<'a> {
    f: &'a Feat,
    g: &'a Geom,
    over: &'a Map<String, Value>,
}

/// `siteAt(layers, { x, y, radius, geographic, grid })` as the JSON the JavaScript gives.
pub fn site_at(layers: &[LayerIn], o: &SiteOpts) -> Value {
    let (x, y, radius) = (o.x, o.y, o.radius);
    let kx = if o.geographic { 111_320.0 * (y * std::f64::consts::PI / 180.0).cos() } else { 1.0 };
    let ky = if o.geographic { 111_320.0 } else { 1.0 };
    let (dx, dy) = if o.geographic { (radius / kx, radius / ky) } else { (radius, radius) };
    let area = (x - dx, y - dy, x + dx, y + dy);
    let mut notes: Vec<Value> = Vec::new();
    let mut by_kind: Vec<(String, Vec<&LayerIn>)> = Vec::new();
    for l in layers {
        let Some(kind) = l.kind.clone().or_else(|| guess_kind(&l.layer).map(|k| k.0)) else {
            notes.push(json!("unknown-layer"));
            continue;
        };
        match by_kind.iter_mut().find(|e| e.0 == kind) {
            Some(e) => e.1.push(l),
            None => by_kind.push((kind, vec![l])),
        }
    }
    let kind_layers = |k: &str| by_kind.iter().find(|e| e.0 == k).map(|e| &e.1);
    let missing: Vec<Value> =
        ["parcels", "buildings", "zoning", "soils", "flood"].iter().filter(|k| kind_layers(k).is_none()).map(|k| json!(k)).collect();
    let feats = |kind: &str| -> Vec<Hit> {
        kind_layers(kind)
            .map(|ls| {
                ls.iter()
                    .flat_map(|l| l.layer.features.iter().map(move |f| (f, &l.fields)))
                    .filter_map(|(f, over)| {
                        let g = f.g.as_ref()?;
                        (matches!(g, Geom::Pg(_)) && overlaps(bbox(g), area)).then_some(Hit { f, g, over })
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let pcs = feats("parcels");
    let mut best: Option<(&Hit, f64)> = None;
    for h in &pcs {
        if in_geom(x, y, h.g) {
            let a = geom_area(h.g, kx, ky);
            if best.is_none_or(|b| a < b.1) {
                best = Some((h, a));
            }
        }
    }
    let neighbours = pcs.len().saturating_sub(usize::from(best.is_some()));
    if kind_layers("parcels").is_some() && best.is_none() {
        notes.push(json!("no-parcel-at-point"));
    }
    let mut parcel = Value::Null;
    if let Some((h, a)) = best {
        let rec = map_feature("parcels", h.f.p.as_ref(), h.over);
        let b = bbox(h.g);
        let outer = match h.g {
            Geom::Pg(c) => c.first().and_then(|p| p.first()).map(|r| ring_json(r)).unwrap_or(Value::Null),
            _ => Value::Null,
        };
        parcel = json!({
            "record": { "id": text(rec.get("id")), "owner": text(rec.get("owner")), "address": text(rec.get("address")), "use": text(rec.get("use")) },
            "area": jnum(a), "ring": outer, "bounds": { "minX": jnum(b.0), "minY": jnum(b.1), "maxX": jnum(b.2), "maxY": jnum(b.3) },
            "claimedArea": jopt(num(rec.get("area"))),
        });
    }
    let mut buildings: Vec<(f64, Value)> = Vec::new();
    for h in feats("buildings") {
        let c = centroid(h.g);
        let d = ((c.0 - x) * kx).hypot2((c.1 - y) * ky);
        if d > radius {
            continue;
        }
        let rec = map_feature("buildings", h.f.p.as_ref(), h.over);
        buildings.push((
            d,
            json!({
                "record": { "height": jopt(num(rec.get("height"))), "levels": jopt(num(rec.get("levels"))), "kind": text(rec.get("kind")), "name": text(rec.get("name")) },
                "area": jnum(geom_area(h.g, kx, ky)), "d": jnum(d), "x": jnum(c.0), "y": jnum(c.1),
            }),
        ));
    }
    buildings.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut samples: Vec<(f64, f64)> = Vec::new();
    if let Some((h, _)) = best {
        let b = bbox(h.g);
        let n = o.grid as f64;
        if let Geom::Pg(c) = h.g {
            for j in 0..o.grid {
                for i in 0..o.grid {
                    let px = b.0 + ((i as f64 + 0.5) * (b.2 - b.0)) / n;
                    let py = b.1 + ((j as f64 + 0.5) * (b.3 - b.1)) / n;
                    if c.iter().any(|poly| in_poly(px, py, poly)) {
                        samples.push((px, py));
                    }
                }
            }
        }
    }
    if samples.is_empty() {
        samples.push((x, y));
    }
    // (id, fields) per kind of record; share = count / samples
    let share = |kind: &str, key: &dyn Fn(&Hit) -> Option<(String, Map<String, Value>)>| -> Vec<(String, Map<String, Value>, f64)> {
        let list = feats(kind);
        let mut tally: Vec<(String, Map<String, Value>, usize)> = Vec::new();
        for (px, py) in &samples {
            let Some(hit) = list.iter().find(|h| in_geom(*px, *py, h.g)) else { continue };
            let Some((id, m)) = key(hit) else { continue };
            match tally.iter_mut().find(|t| t.0 == id) {
                Some(t) => {
                    t.1 = m;
                    t.2 += 1;
                }
                None => tally.push((id, m, 1)),
            }
        }
        tally.sort_by_key(|t| std::cmp::Reverse(t.2));
        tally.into_iter().map(|(id, m, n)| (id, m, n as f64 / samples.len() as f64)).collect()
    };
    let with_share = |v: Vec<(String, Map<String, Value>, f64)>| -> Vec<Value> {
        v.into_iter()
            .map(|(_, mut m, s)| {
                m.insert("share".into(), jnum(s));
                Value::Object(m)
            })
            .collect()
    };
    let zoning = with_share(share("zoning", &|h| {
        let r = map_feature("zoning", h.f.p.as_ref(), h.over);
        let code = text(r.get("code"));
        (!code.is_empty()).then(|| {
            let mut m = Map::new();
            m.insert("code".into(), json!(code));
            m.insert("desc".into(), json!(text(r.get("desc"))));
            (code, m)
        })
    }));
    let soils = with_share(share("soils", &|h| {
        let r = map_feature("soils", h.f.p.as_ref(), h.over);
        let (sym, key) = (text(r.get("symbol")), text(r.get("key")));
        (!sym.is_empty() || !key.is_empty()).then(|| {
            let mut m = Map::new();
            m.insert("symbol".into(), json!(sym));
            m.insert("key".into(), json!(key));
            m.insert("name".into(), json!(text(r.get("name"))));
            (format!("{sym}|{key}"), m)
        })
    }));
    let fz = share("flood", &|h| {
        let r = map_feature("flood", h.f.p.as_ref(), h.over);
        let zone = text(r.get("zone"));
        if zone.is_empty() {
            return None;
        }
        let sf = text(r.get("sfha")).to_uppercase();
        let sfha = if sf.is_empty() {
            zone.chars().next().is_some_and(|c| matches!(c, 'A' | 'V' | 'a' | 'v'))
        } else {
            matches!(sf.as_str(), "T" | "TRUE" | "YES" | "Y" | "1")
        };
        let mut m = Map::new();
        m.insert("zone".into(), json!(zone));
        m.insert("sfha".into(), json!(sfha));
        m.insert("bfe".into(), jopt(num(r.get("bfe"))));
        Some((zone, m))
    });
    let mut flood = Value::Null;
    if kind_layers("flood").is_some() {
        let at_point = feats("flood").into_iter().find(|h| in_geom(x, y, h.g));
        let total: f64 = fz.iter().map(|v| if v.1.get("sfha") == Some(&json!(true)) { v.2 } else { 0.0 }).sum();
        let bfe = fz.iter().find_map(|v| v.1.get("bfe").filter(|b| !b.is_null()).cloned()).unwrap_or(Value::Null);
        flood = json!({
            "zones": with_share(fz.clone()), "share": jnum(total), "sfha": total > 0.0,
            "atPoint": at_point.map_or(String::new(), |h| text(map_feature("flood", h.f.p.as_ref(), h.over).get("zone"))), "bfe": bfe,
        });
    }
    json!({
        "point": { "x": jnum(x), "y": jnum(y) }, "parcel": parcel, "neighbours": neighbours, "buildings": buildings.into_iter().map(|b| b.1).collect::<Vec<_>>(),
        "zoning": zoning, "soils": soils, "flood": flood, "missing": missing, "notes": notes,
    })
}

/// `siteRows(site)`: one row per thing worth saying (the UI words them).
pub fn site_rows(site: &Value) -> Vec<Value> {
    let mut rows = Vec::new();
    let missing: Vec<&str> = arr(site.get("missing")).iter().filter_map(Value::as_str).collect();
    let p = &site["parcel"];
    if !p.is_null() {
        let r = &p["record"];
        rows.push(json!({ "key": "parcel", "id": r["id"], "address": r["address"], "owner": r["owner"], "area": p["area"] }));
        if r["use"].as_str().is_some_and(|s| !s.is_empty()) {
            rows.push(json!({ "key": "use", "value": r["use"] }));
        }
    } else if !missing.contains(&"parcels") {
        rows.push(json!({ "key": "no-parcel" }));
    }
    if site["neighbours"].as_u64().unwrap_or(0) > 0 {
        rows.push(json!({ "key": "neighbours", "n": site["neighbours"] }));
    }
    let b = arr(site.get("buildings"));
    if let Some(first) = b.first() {
        let tallest = b
            .iter()
            .map(|b| {
                let r = &b["record"];
                match r["height"].as_f64() {
                    Some(h) => h,
                    None => r["levels"].as_f64().filter(|l| *l != 0.0).map_or(0.0, |l| l * 3.0),
                }
            })
            .fold(0.0, f64::max);
        rows.push(json!({ "key": "buildings", "n": b.len(), "tallest": jnum(tallest), "nearest": first["d"] }));
    }
    for z in arr(site.get("zoning")) {
        rows.push(json!({ "key": "zoning", "code": z["code"], "desc": z["desc"], "share": z["share"] }));
    }
    for s in arr(site.get("soils")) {
        rows.push(json!({ "key": "soil", "symbol": s["symbol"], "mukey": s["key"], "name": s["name"], "share": s["share"] }));
    }
    let f = &site["flood"];
    if !f.is_null() {
        let zones: Vec<Value> = arr(f.get("zones")).iter().map(|z| z["zone"].clone()).collect();
        rows.push(
            json!({ "key": "flood", "sfha": f["sfha"], "share": f["share"], "atPoint": f["atPoint"], "bfe": f["bfe"], "zones": zones }),
        );
    }
    for k in missing {
        rows.push(json!({ "key": "missing", "kind": k }));
    }
    rows
}

/// `contextItems(layers)`: what the layers hold, as the items the site-context builder takes.
pub fn context_items(layers: &[LayerIn]) -> Vec<Value> {
    let mut out = Vec::new();
    let none = Map::new();
    for l in layers {
        let kind = l.kind.clone().or_else(|| guess_kind(&l.layer).map(|k| k.0)).unwrap_or_default();
        if kind == "roads" {
            for f in &l.layer.features {
                let Some(g @ Geom::Ln(_)) = &f.g else { continue };
                let r = map_feature("roads", f.p.as_ref(), &none);
                let (w, lanes) = (num(r.get("width")), num(r.get("lanes")));
                let from = text(r.get("from"));
                let ow = r.get("oneway");
                let oneway = ow == Some(&json!(true)) || matches!(text(ow).to_lowercase().as_str(), "yes" | "true" | "1");
                out.push(json!({
                    "kind": "road", "lines": g.lines_json(), "name": text(r.get("name")), "label": text(r.get("kind")), "width": jopt(w),
                    "widthFrom": if !from.is_empty() { from } else if w.is_some() { "tag".into() } else { String::new() },
                    "lanes": jopt(lanes.map(|n| (n + 0.5).floor())), "surface": text(r.get("surface")), "oneway": oneway,
                }));
            }
            continue;
        }
        if kind == "areas" {
            for f in &l.layer.features {
                let Some(g @ Geom::Pg(_)) = &f.g else { continue };
                let r = map_feature("areas", f.p.as_ref(), &none);
                let given = text(r.get("cls"));
                let cls = if given.is_empty() { area_class(&r).to_string() } else { given };
                if cls != "water" && cls != "green" {
                    continue;
                }
                out.push(json!({ "kind": cls, "polys": g.polys_json(), "name": text(r.get("name")), "label": text(r.get("tag")) }));
            }
            continue;
        }
        let Some(k) = ["parcels", "buildings", "zoning", "soils", "flood"]
            .iter()
            .position(|n| *n == kind)
            .and_then(|i| ["parcel", "building", "zoning", "soil", "flood"].get(i))
        else {
            continue;
        };
        for f in &l.layer.features {
            let Some(g @ Geom::Pg(c)) = &f.g else { continue };
            let r = map_feature(&kind, f.p.as_ref(), &none);
            let join = |a: &[String], sep: &str| a.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(sep);
            let label = match kind.as_str() {
                "zoning" => join(&[text(r.get("code")), text(r.get("desc"))], " – "),
                "flood" => text(r.get("zone")),
                "soils" => join(&[text(r.get("symbol")), text(r.get("name"))], " "),
                _ => String::new(),
            };
            let name = match kind.as_str() {
                "parcels" => join(&[text(r.get("id")), text(r.get("address"))], " "),
                "buildings" => text(r.get("name")),
                _ => String::new(),
            };
            let _ = g;
            let rings: Vec<Value> = c.iter().filter_map(|poly| poly.first()).map(|r| ring_json(r)).collect();
            let b = kind == "buildings";
            out.push(json!({
                "kind": k, "rings": rings, "name": name, "height": if b { jopt(num(r.get("height"))) } else { Value::Null },
                "levels": if b { jopt(num(r.get("levels"))) } else { Value::Null }, "label": label,
            }));
        }
    }
    out
}
