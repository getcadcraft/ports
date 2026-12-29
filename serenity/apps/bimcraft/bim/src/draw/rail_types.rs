//! rail-types.js (0.15 MW.683): railing types for the Railing tool's guard and handrail (fence types are lib/fence). A type ("spec", all lengths mm) is
//! a Barriers Library type of sub-type guard, balustrade or handrail. [`clean_spec`] checks one, [`railing_type_from_item`] / [`railing_type_item`]
//! go to and from a Library item, [`typed_railing_parts`] lays the posts, bars, balusters, panels and brackets along a path, [`typed_railing_items`]
//! writes them as representation items, [`style_typed`] colours them, [`plan_symbol`] draws them on the plan, and [`ensure_railing_type`] /
//! [`read_railing_types`] keep the `IfcRailingType` of a spec in the file.

use cc_io_ifc::model::Id;
use serde_json::{Map, Value as J, json};

use crate::api::R;
use crate::draw::tr;
use crate::draw::writer::W;
use crate::js::{round, slice16, trim};
use crate::jsv::{get, jnum, parse, sval, truthy};
use crate::wapi::{JV, P};

pub const TYPE_PSET: &str = "CadCraft_RailingType";
pub const INFILLS: [&str; 5] = ["balusters", "panel", "mesh", "cable", "rails"];
pub const FRAMES: [&str; 5] = ["painted", "steel", "stainless", "aluminium", "timber"];
pub const FILLS: [&str; 3] = ["glass", "mesh", "frame"];
/// `SUBS`: sub-type → IFC predefined type
pub const SUBS: [(&str, &str); 3] = [("guard", "GUARDRAIL"), ("balustrade", "BALUSTRADE"), ("handrail", "HANDRAIL")];
/// Labelled usual choices for what a type leaves out.
pub const DEF_HEIGHT: f64 = 1070.0;
pub const DEF_POST_SIZE: f64 = 50.0;
pub const DEF_POST_SPACING: f64 = 1500.0;
pub const DEF_RAIL_SIZE: f64 = 50.0;
pub const DEF_INFILL_GAP: f64 = 100.0;
pub const DEF_WALL_GAP: f64 = 50.0;
pub const DEF_BRACKET_SPACING: f64 = 1200.0;
/// Bottom rail centre above the walking surface; a panel's clearance under the top rail and above the surface.
pub const BOTTOM_RAIL_Z: f64 = 100.0;
pub const PANEL_CLEAR: f64 = 80.0;
pub const BRACKET_BAR: f64 = 12.0;
pub const BRACKET_DROP: f64 = 30.0;

fn color(m: &str) -> Option<[f64; 3]> {
    Some(match m {
        "painted" => [0.95, 0.95, 0.93],
        "steel" => [0.35, 0.37, 0.4],
        "stainless" => [0.78, 0.8, 0.82],
        "aluminium" => [0.68, 0.7, 0.72],
        "timber" => [0.6, 0.42, 0.24],
        "glass" => [0.62, 0.82, 0.86],
        "mesh" => [0.48, 0.5, 0.53],
        _ => return None,
    })
}
fn clear(m: &str) -> f64 {
    match m {
        "glass" => 0.65,
        "mesh" => 0.45,
        _ => 0.0,
    }
}
fn infill_size(i: &str) -> f64 {
    match i {
        "balusters" => 20.0,
        "panel" => 12.0,
        "mesh" => 6.0,
        "cable" => 5.0,
        _ => 25.0,
    }
}

/// `fin(v)`
fn fin(v: Option<&J>) -> Option<f64> {
    v.and_then(J::as_f64).filter(|x| x.is_finite())
}
/// `str(v, 120)`: control characters as spaces, trimmed, at most n UTF-16 units
fn text(v: Option<&J>, n: usize) -> String {
    let s: String = sval(v).chars().map(|c| if c <= '\u{1f}' || c == '\u{7f}' { ' ' } else { c }).collect();
    slice16(trim(&s), n)
}
fn pick(v: Option<&J>, list: &[&str], d: &str) -> String {
    match v.and_then(J::as_str) {
        Some(s) if list.contains(&s) => s.to_string(),
        _ => d.to_string(),
    }
}
fn num(v: Option<&J>, d: f64, lo: f64, hi: f64) -> f64 {
    match fin(v) {
        Some(x) if x >= lo && x <= hi => x,
        _ => d,
    }
}
fn sub_ok(s: &str) -> bool {
    SUBS.iter().any(|(k, _)| *k == s)
}
/// `SUBS[sub]`
pub fn predefined(sub: &str) -> &'static str {
    SUBS.iter().find(|(k, _)| *k == sub).map_or("", |(_, v)| v)
}

/// A checked spec.
#[derive(Clone, Debug, PartialEq)]
pub struct RailSpec {
    pub name: String,
    pub sub: String,
    pub kind: String,
    pub height: f64,
    pub rail_size: f64,
    pub top_profile: String,
    pub frame: String,
    pub uuid: Option<String>,
    // a handrail
    pub wall_gap: f64,
    pub bracket_spacing: f64,
    pub wall_side: String,
    // a guard or balustrade
    pub infill: String,
    pub post_size: f64,
    pub post_spacing: f64,
    pub infill_size: f64,
    pub infill_gap: f64,
    pub bottom_rail: bool,
    pub fill: String,
}
impl RailSpec {
    pub fn hand(&self) -> bool {
        self.sub == "handrail"
    }
    /// The spec as the JavaScript object (its key order: `JSON.stringify` of it is what the file keeps)
    pub fn to_json(&self) -> J {
        let mut m = Map::new();
        m.insert("name".into(), json!(self.name));
        m.insert("sub".into(), json!(self.sub));
        m.insert("kind".into(), json!(self.kind));
        m.insert("height".into(), jnum(self.height));
        m.insert("railSize".into(), jnum(self.rail_size));
        m.insert("topProfile".into(), json!(self.top_profile));
        m.insert("frame".into(), json!(self.frame));
        if let Some(u) = &self.uuid {
            m.insert("uuid".into(), json!(u));
        }
        if self.hand() {
            m.insert("wallGap".into(), jnum(self.wall_gap));
            m.insert("bracketSpacing".into(), jnum(self.bracket_spacing));
            m.insert("wallSide".into(), json!(self.wall_side));
        } else {
            m.insert("infill".into(), json!(self.infill));
            m.insert("postSize".into(), jnum(self.post_size));
            m.insert("postSpacing".into(), jnum(self.post_spacing));
            m.insert("infillSize".into(), jnum(self.infill_size));
            m.insert("infillGap".into(), jnum(self.infill_gap));
            m.insert("bottomRail".into(), json!(self.bottom_rail));
            m.insert("fill".into(), json!(self.fill));
        }
        J::Object(m)
    }
}
/// `/^[0-9a-f-]{8,40}$/i`
fn uuid_like(s: &str) -> bool {
    (8..=40).contains(&s.chars().count()) && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}
/// `cleanSpec(o)`: a checked spec from any object, or None.
pub fn clean_spec(o: &J) -> Option<RailSpec> {
    if !(o.is_object() || o.is_array()) {
        return None;
    }
    let sub = get(o, "sub").and_then(J::as_str).filter(|s| sub_ok(s))?.to_string();
    let hand = sub == "handrail";
    let g = |k: &str| get(o, k);
    let infill = pick(g("infill"), &INFILLS, "balusters");
    let mut s = RailSpec {
        name: text(g("name"), 120),
        kind: if g("kind").and_then(J::as_str) == Some("handrail") || hand { "handrail".into() } else { "guard".into() },
        height: num(g("height"), if hand { 900.0 } else { DEF_HEIGHT }, 300.0, 10000.0),
        rail_size: num(g("railSize"), if hand { 40.0 } else { DEF_RAIL_SIZE }, 5.0, 500.0),
        top_profile: pick(g("topProfile"), &["rect", "round"], "rect"),
        frame: pick(g("frame"), &FRAMES, "painted"),
        uuid: None,
        wall_gap: 0.0,
        bracket_spacing: 0.0,
        wall_side: String::new(),
        infill: String::new(),
        post_size: 0.0,
        post_spacing: 0.0,
        infill_size: 0.0,
        infill_gap: 0.0,
        bottom_rail: false,
        fill: String::new(),
        sub,
    };
    let u = if get(o, "uuid").is_none_or(J::is_null) { String::new() } else { sval(g("uuid")) };
    if uuid_like(&u) {
        s.uuid = Some(u);
    }
    if hand {
        s.wall_gap = num(g("wallGap"), DEF_WALL_GAP, 0.0, 1000.0);
        s.bracket_spacing = num(g("bracketSpacing"), DEF_BRACKET_SPACING, 100.0, 10000.0);
        s.wall_side = pick(g("wallSide"), &["left", "right"], "left");
    } else {
        let sp = num(g("postSpacing"), DEF_POST_SPACING, 0.0, 10000.0);
        s.post_size = num(g("postSize"), DEF_POST_SIZE, 10.0, 500.0);
        s.post_spacing = if sp > 0.0 { sp.max(200.0) } else { 0.0 };
        s.infill_size = num(g("infillSize"), infill_size(&infill), 1.0, 500.0);
        s.infill_gap = num(g("infillGap"), DEF_INFILL_GAP, 5.0, 2000.0);
        s.bottom_rail = match g("bottomRail") {
            None => infill == "balusters",
            Some(v) => truthy(Some(v)),
        };
        s.fill = pick(
            g("fill"),
            &FILLS,
            if infill == "panel" {
                "glass"
            } else if infill == "mesh" {
                "mesh"
            } else {
                "frame"
            },
        );
        s.infill = infill;
    }
    Some(s)
}

/// `railingTypeFromItem(it)`: the spec of a Library item: a Barriers type of sub-type guard, balustrade or handrail; anything else is None.
pub fn railing_type_from_item(it: &J) -> Option<RailSpec> {
    let ty = get(it, "type");
    let b = if get(it, "kind").and_then(J::as_str) == Some("type")
        && ty.and_then(|t| get(t, "element")).and_then(J::as_str) == Some("barrier")
    {
        ty.and_then(|t| get(t, "barrier"))
    } else {
        None
    }?;
    let sub = get(b, "subtype").and_then(J::as_str).filter(|s| sub_ok(s))?;
    fin(get(b, "height"))?;
    let empty = J::Object(Map::new());
    let a = get(it, "source_attrs").filter(|x| x.is_object() || x.is_array()).unwrap_or(&empty);
    let attr = |k: &str| get(a, k).filter(|v| truthy(Some(v))).cloned();
    let bg = |k: &str| get(b, k).cloned();
    let mut o = Map::new();
    let mut put = |k: &str, v: Option<J>| {
        if let Some(v) = v {
            o.insert(k.into(), v);
        }
    };
    put("name", get(it, "name").cloned());
    put("uuid", get(it, "uuid").cloned());
    put("sub", Some(json!(sub)));
    put("height", bg("height"));
    put("railSize", bg("railSize"));
    put("topProfile", attr("CC-RAILING-TOP-PROFILE").or_else(|| bg("profile")));
    put("frame", get(a, "CC-RAILING-FRAME").cloned());
    if sub == "handrail" {
        put("wallGap", bg("wallGap"));
        put("bracketSpacing", bg("bracketSpacing"));
        put("wallSide", get(a, "CC-RAILING-WALL-SIDE").cloned());
    } else {
        put("kind", get(a, "CC-RAILING-KIND").cloned());
        put("infill", bg("infill"));
        put("postSize", bg("postSize"));
        put("postSpacing", bg("postSpacing"));
        put("infillSize", bg("infillSize"));
        put("infillGap", bg("infillGap"));
        put("fill", get(a, "CC-RAILING-FILL").cloned());
        if let Some(x) = attr("CC-RAILING-BOTTOM-RAIL") {
            put("bottomRail", Some(json!(x.as_str() == Some("yes"))));
        }
    }
    clean_spec(&J::Object(o))
}
/// `railingTypeItem(spec, name)`: the spec as a Barriers Library item (Save as type)
pub fn railing_type_item(spec: &J, name: Option<&J>) -> Option<J> {
    let mut o = spec.as_object().cloned().unwrap_or_default();
    match name {
        Some(n) => {
            o.insert("name".into(), n.clone());
        }
        None => {
            o.remove("name");
        }
    }
    let s = clean_spec(&J::Object(o))?;
    let r = |v: f64| jnum(round(v * 1000.0) / 1000.0);
    let barrier = if s.hand() {
        json!({ "subtype": "handrail", "height": r(s.height), "profile": s.top_profile, "railSize": r(s.rail_size), "wallGap": r(s.wall_gap), "bracketSpacing": r(s.bracket_spacing) })
    } else {
        json!({ "subtype": s.sub, "height": r(s.height), "infill": s.infill, "postSize": r(s.post_size), "postSpacing": r(s.post_spacing), "railSize": r(s.rail_size), "infillSize": r(s.infill_size), "infillGap": r(s.infill_gap) })
    };
    let mut attrs = Map::new();
    attrs.insert("CC-RAILING-FRAME".into(), json!(s.frame));
    if s.hand() {
        attrs.insert("CC-RAILING-WALL-SIDE".into(), json!(s.wall_side));
    } else {
        attrs.insert("CC-RAILING-TOP-PROFILE".into(), json!(s.top_profile));
        attrs.insert("CC-RAILING-FILL".into(), json!(s.fill));
        attrs.insert("CC-RAILING-BOTTOM-RAIL".into(), json!(if s.bottom_rail { "yes" } else { "no" }));
        attrs.insert("CC-RAILING-KIND".into(), json!(s.kind));
    }
    Some(json!({
        "format": "cadcraft-library-item", "format_version": 1, "name": if s.name.is_empty() { "Railing".to_string() } else { s.name.clone() }, "kind": "type", "category": "types/barriers", "description": "",
        "ifc": { "class": "IfcRailingType", "predefined": predefined(&s.sub) }, "type": { "element": "barrier", "lod": 200, "barrier": barrier },
        "plan": { "layers": [], "entities": [] }, "body": null, "params": {}, "source_attrs": attrs,
    }))
}

type V3 = [f64; 3];
/// A post: its foot, the direction of its run and its size.
#[derive(Clone, Debug, PartialEq)]
pub struct Post {
    pub p: V3,
    pub u: [f64; 2],
    pub size: f64,
}
/// A bar from a to b.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub a: V3,
    pub b: V3,
    pub size: f64,
    pub round: bool,
    pub top: bool,
    pub mat: &'static str,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Baluster {
    pub p: V3,
    pub size: f64,
    pub h: f64,
    pub u: [f64; 2],
}
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub a: V3,
    pub b: V3,
    pub z0: f64,
    pub h: f64,
    pub thk: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Bracket {
    pub p: V3,
    pub n: [f64; 2],
    pub reach: f64,
    pub z: f64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub posts: usize,
    pub balusters: usize,
    pub panels: usize,
    pub panel_area: f64,
    pub infill_rails: usize,
    pub brackets: usize,
}
/// What `typedRailingParts` gives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    pub posts: Vec<Post>,
    pub bars: Vec<Bar>,
    pub balusters: Vec<Baluster>,
    pub panels: Vec<Panel>,
    pub brackets: Vec<Bracket>,
    pub length: f64,
    pub counts: Counts,
}
fn hyp2(a: V3, b: V3) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
/// `typedRailingParts(path3, spec)`: the parts of a typed railing along path3 (the walking surface, [[x, y, z]…] in plan mm).
pub fn typed_railing_parts(path3: &[V3], spec: &RailSpec) -> Parts {
    let mut out = Parts::default();
    let pts: Vec<V3> = path3.iter().enumerate().filter(|(i, p)| *i == 0 || hyp2(path3[i - 1], **p) > 1.0).map(|(_, p)| *p).collect();
    if pts.len() < 2 {
        return out;
    }
    let (h, rail, hand) = (spec.height, spec.rail_size, spec.hand());
    for i in 0..pts.len() - 1 {
        let (a, b) = (pts[i], pts[i + 1]);
        let l = hyp2(a, b);
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let at = |s: f64, z: f64| -> V3 { [a[0] + u[0] * s, a[1] + u[1] * s, a[2] + (b[2] - a[2]) * s / l + z] };
        out.length += l.hypot(b[2] - a[2]);
        out.bars.push(Bar { a: at(0.0, h), b: at(l, h), size: rail, round: spec.top_profile == "round", top: true, mat: "frame" });
        if hand {
            let inset = (l / 4.0).min(150.0);
            let n = (((l - 2.0 * inset) / spec.bracket_spacing - 1e-9).ceil() + 1.0).max(2.0);
            let side = if spec.wall_side == "right" { -1.0 } else { 1.0 };
            for k in 0..(n as usize) {
                out.brackets.push(Bracket {
                    p: at(inset + (l - 2.0 * inset) * k as f64 / (n - 1.0), 0.0),
                    n: [-u[1] * side, u[0] * side],
                    reach: spec.wall_gap + rail / 2.0,
                    z: h - rail / 2.0,
                });
            }
            continue;
        }
        let post = spec.post_size;
        let bays = if spec.post_spacing > 0.0 { (l / spec.post_spacing - 1e-9).ceil().max(1.0) } else { 1.0 };
        for k in (if i > 0 { 1 } else { 0 })..=(bays as usize) {
            out.posts.push(Post { p: at(l * k as f64 / bays, 0.0), u, size: post });
        }
        let under = h - rail / 2.0;
        for k in 0..(bays as usize) {
            let s0 = l * k as f64 / bays + post / 2.0;
            let s1 = l * (k + 1) as f64 / bays - post / 2.0;
            let clr = s1 - s0;
            if clr < 1.0 {
                continue;
            }
            let bottom = (rail * 0.6).max(10.0);
            if spec.bottom_rail {
                out.bars.push(Bar {
                    a: at(s0, BOTTOM_RAIL_Z),
                    b: at(s1, BOTTOM_RAIL_Z),
                    size: bottom,
                    round: false,
                    top: false,
                    mat: "frame",
                });
            }
            if spec.infill == "balusters" {
                let (size, gap) = (spec.infill_size, spec.infill_gap);
                let n = ((clr - gap) / (gap + size) - 1e-9).ceil().max(0.0);
                let z0 = if spec.bottom_rail { BOTTOM_RAIL_Z } else { 0.0 };
                for j in 1..=(n as usize) {
                    let jf = j as f64;
                    out.balusters.push(Baluster {
                        p: at(s0 + (clr - n * size) / (n + 1.0) * jf + size * (jf - 0.5), z0),
                        size,
                        h: under - z0,
                        u,
                    });
                }
            } else if spec.infill == "panel" || spec.infill == "mesh" {
                let z0 = if spec.bottom_rail { BOTTOM_RAIL_Z + bottom / 2.0 + 20.0 } else { PANEL_CLEAR };
                let ph = under - PANEL_CLEAR - z0;
                if ph > 1.0 && clr > 21.0 {
                    out.panels.push(Panel { a: at(s0 + 10.0, 0.0), b: at(s1 - 10.0, 0.0), z0, h: ph, thk: spec.infill_size });
                    out.counts.panel_area += (clr - 20.0) * ph;
                }
            } else {
                // horizontal rails or cables, equally spaced under the top rail, no gap wider than the type's
                let (size, gap) = (spec.infill_size, spec.infill_gap);
                let floor = if spec.bottom_rail { BOTTOM_RAIL_Z + bottom / 2.0 } else { 0.0 };
                let room = under - floor;
                let n = ((room - gap) / (gap + size) - 1e-9).ceil().max(0.0);
                for j in 1..=(n as usize) {
                    let jf = j as f64;
                    let z = floor + (room - n * size) / (n + 1.0) * jf + size * (jf - 0.5);
                    out.bars.push(Bar { a: at(s0, z), b: at(s1, z), size, round: spec.infill == "cable", top: false, mat: "frame" });
                    out.counts.infill_rails += 1;
                }
            }
        }
    }
    out.counts.posts = out.posts.len();
    out.counts.balusters = out.balusters.len();
    out.counts.panels = out.panels.len();
    out.counts.brackets = out.brackets.len();
    out
}

fn square(s: f64) -> [[f64; 2]; 4] {
    [[-s / 2.0, -s / 2.0], [s / 2.0, -s / 2.0], [s / 2.0, s / 2.0], [-s / 2.0, s / 2.0]]
}
fn circle(w: &mut W<'_>, d: f64) -> R<Id> {
    let c0 = w.t("IFCLENGTHMEASURE", P::Num(0.0));
    let c1 = w.t("IFCLENGTHMEASURE", P::Num(0.0));
    let pt = w.make("IFCCARTESIANPOINT", vec![JV::L(vec![c0, c1])])?;
    let ax = w.make("IFCAXIS2PLACEMENT2D", vec![JV::H(pt), JV::Null])?;
    let r = w.t("IFCPOSITIVELENGTHMEASURE", P::Num(w.u(d / 2.0)));
    w.make("IFCCIRCLEPROFILEDEF", vec![JV::s("AREA"), JV::Null, JV::H(ax), r])
}
/// `bar(w, a, b, profile)`: a bar from a to b (3D): its section stands across the run, swept along the segment.
fn bar(w: &mut W<'_>, a: V3, b: V3, profile: Id) -> R<Option<Id>> {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if l < 1.0 {
        return Ok(None);
    }
    let hz = {
        let h = d[0].hypot(d[1]);
        if h == 0.0 { 1.0 } else { h }
    };
    let x = [d[0] / hz, d[1] / hz, 0.0];
    let z = [-x[1], x[0], 0.0];
    let dl = [d[0] / l, d[1] / l, d[2] / l];
    let frame = w.axis_frame(a, x, z)?;
    Ok(Some(w.extrude_at(profile, frame, l, [dl[0] * z[0] + dl[1] * z[1], dl[2], dl[0] * x[0] + dl[1] * x[1]])?))
}
/// `typedRailingItems(w, parts, spec, railProfile)`: representation items of typed parts, each with the material it takes. `rail_profile` (MW.624) = a drawn section for the top rail.
pub fn typed_railing_items(w: &mut W<'_>, parts: &Parts, spec: &RailSpec, rail_profile: Option<Id>) -> R<Vec<(Id, &'static str)>> {
    let mut items: Vec<(Id, &'static str)> = Vec::new();
    fn up(w: &mut W<'_>, p: V3, s: f64, h: f64, u: [f64; 2]) -> R<Id> {
        let pr = w.profile(&square(s), None)?;
        let fr = w.axis_frame(p, [0.0, 0.0, 1.0], [u[0], u[1], 0.0])?;
        w.extrude_at(pr, fr, h, [0.0, 0.0, 1.0])
    }
    for q in &parts.posts {
        items.push((up(w, q.p, q.size, spec.height - spec.rail_size / 2.0, q.u)?, "frame"));
    }
    for q in &parts.balusters {
        items.push((up(w, q.p, q.size, q.h, q.u)?, "frame"));
    }
    for q in &parts.bars {
        let profile = match rail_profile {
            Some(p) if q.top => p,
            _ if q.round => circle(w, q.size)?,
            _ => w.profile(&square(q.size), None)?,
        };
        if let Some(id) = bar(w, q.a, q.b, profile)? {
            items.push((id, q.mat));
        }
    }
    for q in &parts.panels {
        let (dx, dy) = (q.b[0] - q.a[0], q.b[1] - q.a[1]);
        let len = dx.hypot(dy);
        if len < 1.0 {
            continue;
        }
        let x = [dx / len, dy / len, 0.0];
        let n = [x[1], -x[0], 0.0];
        let rise = q.b[2] - q.a[2];
        let frame = w.axis_frame([q.a[0] - n[0] * q.thk / 2.0, q.a[1] - n[1] * q.thk / 2.0, q.a[2]], n, x)?;
        let pr = w.profile(&[[0.0, q.z0], [len, rise + q.z0], [len, rise + q.z0 + q.h], [0.0, q.z0 + q.h]], None)?;
        let id = w.extrude_at(pr, frame, q.thk, [0.0, 0.0, 1.0])?;
        items.push((id, if spec.fill == "frame" { "frame" } else { "fill" }));
    }
    for q in &parts.brackets {
        let z = q.z - BRACKET_DROP;
        let end = [q.p[0] + q.n[0] * q.reach, q.p[1] + q.n[1] * q.reach, q.p[2] + z];
        let pr = w.profile(&square(BRACKET_BAR), None)?;
        if let Some(id) = bar(w, [q.p[0], q.p[1], q.p[2] + z], end, pr)? {
            items.push((id, "frame"));
        }
        items.push((
            up(w, [q.p[0], q.p[1], q.p[2] + z - BRACKET_BAR / 2.0], BRACKET_BAR, BRACKET_DROP + BRACKET_BAR / 2.0, [1.0, 0.0])?,
            "frame",
        ));
    }
    Ok(items)
}

/// `t(key)` on the 0.17.0 catalog, then the earlier ones
fn word(key: &str) -> String {
    match tr::CATALOG_0170.get(key) {
        Some(J::String(s)) => s.clone(),
        _ => tr::t(key, &[]),
    }
}
/// `materialName(m)`
pub fn material_name(m: &str) -> String {
    word(&format!("res.rt.mat.{m}"))
}
/// `styleTyped(w, items, spec)`: the surface styles and the material names of a spec.
pub fn style_typed(w: &mut W<'_>, items: &[(Id, &'static str)], spec: &RailSpec) -> R<()> {
    let mut made: Vec<(String, Id)> = Vec::new();
    for (id, mat) in items {
        let m = if *mat == "fill" { spec.fill.clone() } else { spec.frame.clone() };
        let st = match made.iter().find(|(k, _)| *k == m) {
            Some((_, s)) => *s,
            None => {
                let s = w.surface_style(&material_name(&m), color(&m).unwrap_or([f64::NAN; 3]), clear(&m))?;
                made.push((m.clone(), s));
                s
            }
        };
        w.style_item(*id, st)?;
    }
    Ok(())
}

/// `planSymbol(points, spec)`: plan lines of a typed railing: the run, posts as squares, panels as two faces, balusters as small squares, brackets as ticks.
pub fn plan_symbol(points: &[[f64; 2]], spec: &RailSpec) -> Vec<[f64; 4]> {
    let path: Vec<V3> = points.iter().map(|p| [p[0], p[1], 0.0]).collect();
    let parts = typed_railing_parts(&path, spec);
    let mut lines: Vec<[f64; 4]> = Vec::new();
    let mut boxed = |p: V3, u: [f64; 2], s: f64| {
        let h = s / 2.0;
        let n = [-u[1], u[0]];
        let c: Vec<[f64; 2]> =
            [[-h, -h], [h, -h], [h, h], [-h, h]].iter().map(|[i, j]| [p[0] + u[0] * i + n[0] * j, p[1] + u[1] * i + n[1] * j]).collect();
        for k in 0..4 {
            lines.push([c[k][0], c[k][1], c[(k + 1) % 4][0], c[(k + 1) % 4][1]]);
        }
    };
    for q in &parts.posts {
        boxed(q.p, q.u, q.size);
    }
    for q in &parts.balusters {
        boxed(q.p, q.u, q.size);
    }
    for q in &parts.panels {
        let (dx, dy) = (q.b[0] - q.a[0], q.b[1] - q.a[1]);
        let len = {
            let l = dx.hypot(dy);
            if l == 0.0 { 1.0 } else { l }
        };
        let n = [-dy / len * q.thk / 2.0, dx / len * q.thk / 2.0];
        for s in [1.0, -1.0] {
            lines.push([q.a[0] + n[0] * s, q.a[1] + n[1] * s, q.b[0] + n[0] * s, q.b[1] + n[1] * s]);
        }
    }
    for q in &parts.brackets {
        lines.push([q.p[0], q.p[1], q.p[0] + q.n[0] * q.reach, q.p[1] + q.n[1] * q.reach]);
    }
    if parts.panels.is_empty() {
        for i in 0..points.len().saturating_sub(1) {
            lines.push([points[i][0], points[i][1], points[i + 1][0], points[i + 1][1]]);
        }
    }
    lines
}

// ---------------------------------------------------------------------------------------------------- the type in the file
/// A railing type found in the file.
#[derive(Clone, Debug)]
pub struct RailType {
    pub id: Id,
    pub guid: String,
    pub spec: RailSpec,
}
fn record(s: &RailSpec) -> String {
    crate::jsv::stringify(&s.to_json())
}
fn spec_of_type(w: &W<'_>, line: &crate::wapi::Line) -> R<Option<RailSpec>> {
    for h in line.a("HasPropertySets").hrefs() {
        let Some(ps) = w.line(h)? else { continue };
        if ps.a("Name").val_str().as_deref() != Some(TYPE_PSET) {
            continue;
        }
        for ph in ps.a("HasProperties").hrefs() {
            let Some(p) = w.line(ph)? else { continue };
            if p.a("Name").val_str().as_deref() == Some("Record") {
                let Some(j) = parse(&p.a("NominalValue").val().string()) else { return Ok(None) };
                let Some(mut s) = clean_spec(&j) else { return Ok(None) };
                let nm = line.a("Name").val();
                s.name = if nm.truthy() { nm.string() } else { s.name };
                return Ok(Some(s));
            }
        }
    }
    Ok(None)
}
/// `readRailingTypes(w)`
pub fn read_railing_types(w: &W<'_>) -> R<Vec<RailType>> {
    let mut out = Vec::new();
    for id in w.api.ids("IFCRAILINGTYPE", false) {
        let l = w.must(id)?;
        if let Some(spec) = spec_of_type(w, &l)? {
            out.push(RailType { id, guid: l.a("GlobalId").val_str().unwrap_or_default(), spec });
        }
    }
    Ok(out)
}
/// `ensureRailingType(w, spec)`: one IfcRailingType per name and settings: found again, else made (with its property set and material).
pub fn ensure_railing_type(w: &mut W<'_>, spec: &J) -> R<RailType> {
    let s = clean_spec(spec).ok_or_else(|| crate::api::JsErr("Cannot read properties of null (reading 'name')".into()))?;
    if let Some(same) = read_railing_types(w)?.into_iter().find(|x| x.spec.name == s.name && record(&x.spec) == record(&s)) {
        return Ok(same);
    }
    let len = |v: f64| P::Num(w.u(v));
    let mut rows: Vec<(String, String, P)> = vec![
        ("Record".into(), "IFCTEXT".into(), P::s(&record(&s))),
        ("Infill".into(), "IFCLABEL".into(), P::s(&s.infill)),
        ("Height".into(), "IFCPOSITIVELENGTHMEASURE".into(), len(s.height)),
        ("TopRailSize".into(), "IFCPOSITIVELENGTHMEASURE".into(), len(s.rail_size)),
    ];
    if s.hand() {
        rows.push(("BracketSpacing".into(), "IFCPOSITIVELENGTHMEASURE".into(), len(s.bracket_spacing)));
    } else {
        rows.push(("PostSize".into(), "IFCPOSITIVELENGTHMEASURE".into(), len(s.post_size)));
        rows.push(("PostSpacing".into(), "IFCLENGTHMEASURE".into(), len(s.post_spacing)));
        rows.push(("InfillMaterial".into(), "IFCLABEL".into(), P::s(&material_name(&s.fill))));
    }
    rows.push(("FrameMaterial".into(), "IFCLABEL".into(), P::s(&material_name(&s.frame))));
    let ps = w.pset(TYPE_PSET, &rows)?;
    let g = w.guid();
    let guid = g.val_str().unwrap_or_default();
    let oh = w.owner_history();
    let nm = if s.name.is_empty() { word("res.rt.unnamed") } else { s.name.clone() };
    let name = w.l(&nm);
    let id = w.make(
        "IFCRAILINGTYPE",
        vec![g, oh, name, JV::Null, JV::Null, JV::L(vec![JV::H(ps)]), JV::Null, JV::Null, JV::Null, JV::s(predefined(&s.sub))],
    )?;
    let mat = w.material(&material_name(&s.frame))?;
    w.associate_material(id, mat)?;
    Ok(RailType { id, guid, spec: s })
}
