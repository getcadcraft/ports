//! res-railing.js (0.17.0): drawn railings: a guard or handrail along a path on a level, square posts, balusters and rail, or built to a railing type
//! (rail_types.rs) and with a drawn profile for the top rail (MW.624). [`railing_parts`] / [`railing_items`] are the square railing, [`read_railings`] reads
//! the drawn ones, [`place_railing_in`] / [`change_railing_in`] / [`set_railing_in`] / [`xform_railing_in`] / [`move_railing_in`] / [`remove_railings_in`] write them
//! inside a change, [`sync_railings`] makes the ones with a profile again when the profile changed. (The older 0.16 form is in resops.rs.)

use cc_io_ifc::model::{Id, id_key};
use serde_json::{Map, Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::element_types::release_type;
type V2 = [f64; 2];
use crate::draw::rail_types::{
    RailSpec, clean_spec, ensure_railing_type, read_railing_types, style_typed, typed_railing_items, typed_railing_parts,
};
use crate::draw::struct_types::{MemberIn, MemberSpec, member_profiles, member_spec, profile_def, profile_key};
use crate::draw::tr::t0;
use crate::draw::writer::{QRow, Row, W, key_err, round_d, round6, row};
use crate::js::{num_str, str_num};
use crate::jsv::{get, jnum, parse, stringify};
use crate::wapi::{JV, P};

const IN: f64 = 25.4;
pub const RAIL_PSET: &str = "CadCraft_Railing";
/// `RAIL_DEFAULTS`
pub const D_HEIGHT: f64 = 36.0 * IN;
pub const D_BALUSTER: f64 = 1.5 * IN;
pub const D_GAP: f64 = 4.0 * IN - 0.5;
pub const D_POST: f64 = 3.5 * IN;
pub const D_RAIL: f64 = 2.0 * IN;

type V3 = [f64; 3];
/// `railingParts`' options (what is left out takes `RAIL_DEFAULTS`).
#[derive(Clone, Copy, Debug)]
pub struct RailOpts {
    pub height: f64,
    pub baluster: f64,
    pub gap: f64,
    pub post: f64,
    pub rail: f64,
}
impl Default for RailOpts {
    fn default() -> Self {
        RailOpts { height: D_HEIGHT, baluster: D_BALUSTER, gap: D_GAP, post: D_POST, rail: D_RAIL }
    }
}
/// What `railingParts` gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Parts {
    pub rails: Vec<(V3, V3)>,
    pub posts: Vec<V3>,
    pub balusters: Vec<V3>,
    pub length: f64,
    pub height: f64,
    pub baluster: f64,
    pub post: f64,
    pub rail: f64,
}
/// `railingParts(path3, o)`
pub fn railing_parts(path3: &[V3], o: &RailOpts) -> Parts {
    let mut out = Parts {
        rails: Vec::new(),
        posts: Vec::new(),
        balusters: Vec::new(),
        length: 0.0,
        height: o.height,
        baluster: o.baluster,
        post: o.post,
        rail: o.rail,
    };
    let pts: Vec<V3> = path3
        .iter()
        .enumerate()
        .filter(|(i, p)| *i == 0 || (p[0] - path3[i - 1][0]).hypot(p[1] - path3[i - 1][1]) > 1.0)
        .map(|(_, p)| *p)
        .collect();
    if pts.len() < 2 {
        return out;
    }
    out.posts.extend(pts.iter().copied());
    for i in 0..pts.len() - 1 {
        let (a, b) = (pts[i], pts[i + 1]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        out.length += l.hypot(b[2] - a[2]);
        out.rails.push(([a[0], a[1], a[2] + o.height], [b[0], b[1], b[2] + o.height]));
        // balusters between the posts: the clear span (post faces) split so no gap is wider than `gap`
        let clear = l - o.post;
        let n = ((clear - o.gap) / (o.gap + o.baluster)).ceil().max(0.0);
        let mut k = 1.0;
        while k <= n && k <= 100_000.0 {
            let s = o.post / 2.0 + (clear - n * o.baluster) / (n + 1.0) * k + o.baluster * (k - 0.5);
            let t = s / l;
            out.balusters.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]);
            k += 1.0;
        }
    }
    out
}
fn sq(s: f64) -> [[f64; 2]; 4] {
    [[-s / 2.0, -s / 2.0], [s / 2.0, -s / 2.0], [s / 2.0, s / 2.0], [-s / 2.0, s / 2.0]]
}
/// `railingItems(w, parts, P, railProfile)`: representation items of a railing (plan mm = the storey's axes).
pub fn railing_items(w: &mut W<'_>, parts: &Parts, rail_profile: Option<Id>) -> R<Vec<Id>> {
    let mut items = Vec::new();
    fn up(w: &mut W<'_>, p: V3, s: f64, h: f64) -> R<Id> {
        let pr = w.profile(&sq(s), None)?;
        let fr = w.axis_frame(p, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])?;
        w.extrude_at(pr, fr, h, [0.0, 0.0, 1.0])
    }
    let rail_top = parts.height;
    for p in &parts.posts {
        items.push(up(w, *p, parts.post, rail_top + parts.rail / 2.0)?);
    }
    for p in &parts.balusters {
        items.push(up(w, *p, parts.baluster, rail_top - parts.rail / 2.0)?);
    }
    for (a, b) in &parts.rails {
        // a square bar from a to b: a square standing across the rail, swept along the 3D segment
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if l < 1.0 {
            continue;
        }
        let hz = d[0].hypot(d[1]);
        let hz = if hz == 0.0 { 1.0 } else { hz };
        let x = [d[0] / hz, d[1] / hz, 0.0];
        let z = [-x[1], x[0], 0.0];
        // MW.624: a drawn profile stands centred on the rail line (its X across the rail, its Y up)
        let frame = match rail_profile {
            Some(_) => w.axis_frame(*a, x, z)?,
            None => w.axis_frame([a[0] - z[0] * parts.rail / 2.0, a[1] - z[1] * parts.rail / 2.0, a[2] - parts.rail / 2.0], x, z)?,
        };
        let dl = [d[0] / l, d[1] / l, d[2] / l];
        let ex = [dl[0] * z[0] + dl[1] * z[1], dl[2], dl[0] * x[0] + dl[1] * x[1]]; // the direction in the frame's axes
        let pr = match rail_profile {
            Some(p) => p,
            None => w.profile(&[[0.0, 0.0], [parts.rail, 0.0], [parts.rail, parts.rail], [0.0, parts.rail]], None)?,
        };
        items.push(w.extrude_at(pr, frame, l, ex)?);
    }
    Ok(items)
}

/// A drawn railing as `readRailings` gives it.
#[derive(Clone, Debug)]
pub struct Railing {
    pub id: Id,
    pub guid: String,
    pub storey: Option<Id>,
    pub level: String,
    pub points: Vec<V2>,
    pub height: f64,
    pub base: f64,
    pub kind: String,
    pub profile_id: String,
    pub spec: Option<RailSpec>,
    pub type_id: Option<Id>,
    pub gap: Option<f64>,
}
fn spec_from(text: Option<&P>) -> Option<RailSpec> {
    let t = text.filter(|t| t.truthy())?.string();
    clean_spec(&parse(&t)?)
}
/// `readRailings(w)`
pub fn read_railings(w: &mut W<'_>) -> R<Vec<Railing>> {
    let mut out = Vec::new();
    let list = w.ids("IFCRAILING");
    let so = w.storey_of()?;
    let mut type_of: Vec<(Id, Option<Id>)> = Vec::new();
    for rid in w.ids("IFCRELDEFINESBYTYPE") {
        let rel = w.must(rid)?;
        let t = rel.a("RelatingType").href();
        for h in rel.a("RelatedObjects").hrefs() {
            match type_of.iter_mut().find(|(i, _)| id_key(*i) == id_key(h)) {
                Some(e) => e.1 = t,
                None => type_of.push((h, t)),
            }
        }
    }
    let um = w.unit_mm;
    for id in list {
        let Some(ps) = w.read_pset(id, RAIL_PSET)? else { continue };
        let l = w.must(id)?;
        let text = |k: &str| match ps.get(k) {
            Some(v) if v.truthy() => v.string(),
            _ => String::new(),
        };
        let points: Vec<V2> = text("Points")
            .split(';')
            .map(|q| q.split(',').map(str_num).collect::<Vec<f64>>())
            .filter(|q| q.len() == 2 && q.iter().all(|x| x.is_finite()))
            .map(|q| [q[0] * um, q[1] * um])
            .collect();
        let numv = |k: &str| ps.get(k).map_or(f64::NAN, P::number);
        let gap = numv("Gap");
        out.push(Railing {
            id,
            guid: l.a("GlobalId").val_str().unwrap_or_default(),
            storey: so.get(&id_key(id)).copied(),
            level: text("Level"),
            points,
            height: numv("Height") * um,
            base: (match ps.get("Base") {
                Some(v) if v.truthy() => v.number(),
                _ => 0.0,
            }) * um,
            kind: if text("Kind") == "handrail" { "handrail".into() } else { "guard".into() },
            profile_id: text("ProfileId"),
            spec: spec_from(ps.get("Spec")),
            type_id: type_of.iter().find(|(i, _)| id_key(*i) == id_key(id)).and_then(|(_, t)| *t),
            gap: if gap > 0.0 { Some(gap * um) } else { None },
        });
    }
    Ok(out)
}
/// `specOfRailing(r, name)`: the settings Save as type keeps: the railing's own type settings, or those of the square railing it is.
pub fn spec_of_railing(r: &Railing, name: &str) -> Option<RailSpec> {
    let mut base = match &r.spec {
        Some(s) => s.to_json().as_object().cloned().unwrap_or_default(),
        None => {
            let mut m = Map::new();
            m.insert("sub".into(), json!(if r.kind == "handrail" { "balustrade" } else { "guard" }));
            m.insert("kind".into(), json!(r.kind));
            m.insert("infill".into(), json!("balusters"));
            m.insert("postSize".into(), jnum(D_POST));
            m.insert("postSpacing".into(), json!(0));
            m.insert("railSize".into(), jnum(D_RAIL));
            m.insert("infillSize".into(), jnum(D_BALUSTER));
            m.insert("infillGap".into(), jnum(D_GAP));
            m.insert("bottomRail".into(), json!(false));
            m.insert("frame".into(), json!("painted"));
            m
        }
    };
    base.insert("height".into(), jnum(r.height));
    if !name.is_empty() {
        base.insert("name".into(), json!(name));
        base.remove("uuid");
    }
    clean_spec(&J::Object(base))
}
/// `defineBy(w, id, typeId)`: the railing is defined by this type (the file's IfcRailingType), or by none.
fn define_by(w: &mut W<'_>, id: Id, type_id: Option<Id>) -> R<()> {
    release_type(w, id)?;
    if let Some(t) = type_id {
        w.relate_type(id, t)?;
    }
    Ok(())
}
fn points_text(w: &W<'_>, p: &[V2]) -> String {
    p.iter().map(|q| format!("{},{}", num_str(round_d(w.u(q[0]), 3)), num_str(round_d(w.u(q[1]), 3)))).collect::<Vec<_>>().join(";")
}
fn jerr(m: &str) -> JsErr {
    JsErr(m.to_string())
}
/// `writeRailing(w, r)`: the railing's shape, property sets and quantities.
fn write_railing(w: &mut W<'_>, r: &Railing) -> R<()> {
    // MW.624: the rail's section can be a drawn profile; a profile that is gone leaves the square rail
    let mut spec: Option<MemberSpec> = None;
    if !r.profile_id.is_empty() {
        spec = member_spec(
            &MemberIn { shape: "profile".into(), profile_id: r.profile_id.clone(), material: "steel".into(), ..Default::default() },
            Some(w),
        )
        .ok();
    }
    let path: Vec<V3> = r.points.iter().map(|p| [p[0], p[1], r.base]).collect();
    let (items, balusters, posts, counts): (Vec<Id>, usize, usize, Option<crate::draw::rail_types::Counts>);
    let length;
    let rails: Vec<(V3, V3)>;
    if let Some(rs) = &r.spec {
        // 0.15 MW.683: built from the railing's type settings
        let mut o = rs.to_json().as_object().cloned().unwrap_or_default();
        o.insert("height".into(), jnum(r.height));
        if let Some(s) = &spec {
            o.insert("railSize".into(), jnum(s.depth));
        }
        let typed = clean_spec(&J::Object(o)).ok_or_else(|| jerr("Cannot read properties of null (reading 'height')"))?;
        let tp = typed_railing_parts(&path, &typed);
        let prof = match &spec {
            Some(s) => Some(profile_def(w, s)?),
            None => None,
        };
        let list = typed_railing_items(w, &tp, &typed, prof)?;
        style_typed(w, &list, &typed)?;
        items = list.iter().map(|x| x.0).collect();
        counts = Some(tp.counts.clone());
        rails = tp.bars.iter().filter(|b| b.top).map(|b| (b.a, b.b)).collect();
        length = tp.length;
        balusters = tp.balusters.len();
        posts = tp.posts.len();
    } else {
        let mut o = RailOpts { height: r.height, ..Default::default() };
        if let Some(g) = r.gap {
            o.gap = g;
        }
        if let Some(s) = &spec {
            o.rail = s.depth;
        }
        let parts = railing_parts(&path, &o);
        let prof = match &spec {
            Some(s) => Some(profile_def(w, s)?),
            None => None,
        };
        let its = railing_items(w, &parts, prof)?;
        let sty = w.surface_style(&t0("res.style.rail"), [0.95, 0.95, 0.93], 0.0)?;
        for it in &its {
            w.style_item(*it, sty)?;
        }
        items = its;
        counts = None;
        rails = parts.rails.clone();
        length = parts.length;
        balusters = parts.balusters.len();
        posts = parts.posts.len();
    }
    let rep = w.rep("body", "Body", "SweptSolid", &items)?;
    w.set_shape(r.id, &[rep])?;
    let spec_text = match &r.spec {
        Some(s) => {
            let mut o = s.to_json().as_object().cloned().unwrap_or_default();
            o.insert("height".into(), jnum(r.height));
            clean_spec(&J::Object(o))
                .map(|c| stringify(&c.to_json()))
                .ok_or_else(|| jerr("Cannot read properties of null (reading 'height')"))?
        }
        None => String::new(),
    };
    let mut rows: Vec<Row> = vec![
        row("Points", "IFCTEXT", P::s(&points_text(w, &r.points))),
        row("Height", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(r.height)))),
        row("Base", "IFCLENGTHMEASURE", P::Num(round6(w.u(r.base)))),
        row("Kind", "IFCLABEL", P::s(&r.kind)),
        row("ProfileId", "IFCLABEL", P::s(if spec.is_some() { &r.profile_id } else { "" })),
        row(
            "ProfileKey",
            "IFCTEXT",
            P::s(&match spec.as_ref().and_then(|s| s.profile.as_ref()) {
                Some(p) => profile_key(p),
                None => String::new(),
            }),
        ),
        row("Spec", "IFCTEXT", P::s(&spec_text)),
    ];
    if let Some(g) = r.gap.filter(|g| *g > 0.0 && r.spec.is_none()) {
        rows.push(row("Gap", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(g)))));
    }
    w.upsert_pset(r.id, RAIL_PSET, &rows)?;
    let c = counts.unwrap_or_default();
    let q: Vec<Row> = vec![
        row("Length", "IFCLENGTHMEASURE", P::Num(round6(w.u(length)))),
        row("Balusters", "IFCINTEGER", P::Num(balusters as f64)),
        row("Posts", "IFCINTEGER", P::Num(posts as f64)),
        row("Panels", "IFCINTEGER", P::Num(c.panels as f64)),
        row("PanelArea", "IFCAREAMEASURE", P::Num(round_d(c.panel_area / 1e6, 4))),
        row("InfillRails", "IFCINTEGER", P::Num(c.infill_rails as f64)),
        row("Brackets", "IFCINTEGER", P::Num(c.brackets as f64)),
    ];
    w.upsert_pset(r.id, "CadCraft_RailingQuantities", &q)?;
    if let Some(s) = &spec {
        // MW.624: the rail's own length, section area and volume (the schedule keeps them)
        let rl: f64 =
            rails.iter().fold(0.0, |n, (a, b)| n + ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt());
        let rows: Vec<QRow> =
            vec![("Length".into(), "length", rl), ("CrossSectionArea".into(), "area", s.area), ("NetVolume".into(), "volume", s.area * rl)];
        w.upsert_qto(r.id, "Qto_RailBaseQuantities", &rows)?;
    }
    Ok(())
}

/// What `placeRailingIn` takes (`s`).
#[derive(Clone, Debug)]
pub struct Place {
    pub points: Vec<V2>,
    pub height: f64,
    pub base: f64,
    pub kind: String,
    pub level: String,
    pub guid: Option<String>,
    pub spec: Option<RailSpec>,
    pub type_id: Option<Id>,
    pub profile_id: String,
    pub gap: Option<f64>,
}
fn rail_name(kind: &str) -> String {
    t0(if kind == "handrail" { "res.rail.handrail" } else { "res.rail.guard" })
}
/// `placeRailing(spec)`'s `s`: a type's height and kind come with it
pub fn place_from_json(spec: &J) -> R<Place> {
    let ty = match get(spec, "type").filter(|t| crate::jsv::truthy(Some(t))) {
        Some(t) => clean_spec(t),
        None => None,
    };
    let num = |k: &str| get(spec, k).and_then(J::as_f64);
    let points: Vec<V2> = get(spec, "points")
        .and_then(J::as_array)
        .ok_or_else(|| jerr("Cannot read properties of undefined (reading 'map')"))?
        .iter()
        .map(|p| [p.get(0).and_then(J::as_f64).unwrap_or(f64::NAN), p.get(1).and_then(J::as_f64).unwrap_or(f64::NAN)])
        .collect();
    Ok(Place {
        points,
        height: match &ty {
            Some(t) => t.height,
            None => num("height").unwrap_or(D_HEIGHT),
        },
        base: num("base").unwrap_or(0.0),
        kind: match &ty {
            Some(t) => t.kind.clone(),
            None => get(spec, "kind").and_then(J::as_str).filter(|s| !s.is_empty()).unwrap_or("guard").to_string(),
        },
        level: get(spec, "level").and_then(J::as_str).unwrap_or("").to_string(),
        guid: get(spec, "guid").and_then(J::as_str).map(str::to_string),
        spec: ty,
        type_id: None,
        profile_id: get(spec, "profileId").and_then(J::as_str).unwrap_or("").to_string(),
        gap: num("gap").filter(|g| *g > 0.0),
    })
}
/// `placeRailingIn(w, s)`: the writer-level body of placeRailing (Copy, Rotate-copy, Mirror-copy and Array make railings inside their own op). → (id, guid)
pub fn place_railing_in(w: &mut W<'_>, s: &Place) -> R<(Id, String)> {
    if s.points.len() < 2 {
        return Err(key_err("res.err.rail"));
    }
    if !(s.height >= 300.0) {
        return Err(key_err("model.err.length"));
    }
    let guid = match &s.guid {
        Some(g) if !g.is_empty() => g.clone(),
        _ => w.guid().val_str().unwrap_or_default(),
    };
    let storey = w.by_guid(&s.level)?.ok_or_else(|| key_err("model.err.nolevel"))?;
    let lp = w.must(storey)?.a("ObjectPlacement").href();
    let nm = w.l(&rail_name(&s.kind));
    let pl = JV::H(w.place_at(lp, 0.0, 0.0, 0.0, 0.0)?);
    let oh = w.owner_history();
    let gj = w.gid_jv(&guid);
    let pdef = if w.v4 { if s.kind == "handrail" { "HANDRAIL" } else { "GUARDRAIL" } } else { "NOTDEFINED" };
    let id = w.make("IFCRAILING", vec![gj, oh, nm.clone(), JV::Null, nm, pl, JV::Null, JV::Null, JV::s(pdef)])?;
    w.note_guid(&guid, id);
    w.contain(id, storey)?;
    w.upsert_pset(id, RAIL_PSET, &[row("Level", "IFCIDENTIFIER", P::s(&s.level))])?;
    if let Some(sp) = &s.spec {
        // a copy keeps its original's type
        let t = match s.type_id {
            Some(t) => t,
            None => ensure_railing_type(w, &sp.to_json())?.id,
        };
        w.relate_type(id, t)?;
    }
    let r = Railing {
        id,
        guid: guid.clone(),
        storey: Some(storey),
        level: s.level.clone(),
        points: s.points.clone(),
        height: s.height,
        base: s.base,
        kind: s.kind.clone(),
        profile_id: s.profile_id.clone(),
        spec: s.spec.clone(),
        type_id: s.type_id,
        gap: s.gap,
    };
    write_railing(w, &r)?;
    Ok((id, guid))
}
fn set_names(w: &mut W<'_>, id: Id, kind: &str) -> R<()> {
    if w.v4 {
        let mut l = w.touch(id)?;
        l.set("PredefinedType", JV::e(if kind == "handrail" { "HANDRAIL" } else { "GUARDRAIL" }));
        let nm = w.l(&rail_name(kind));
        l.set("Name", nm);
        w.write(&mut l)?;
    }
    Ok(())
}
/// `changeRailing(guid, ch)` inside a change
pub fn change_railing_in(w: &mut W<'_>, guid: &str, ch: &J) -> R<Id> {
    crate::pin_core::pin_guard_guid(w, guid)?;
    let r = read_railings(w)?.into_iter().find(|x| x.guid == guid).ok_or_else(|| key_err("model.err.gone"))?;
    let mut nx = r.clone();
    if let Some(t) = ch.get("type") {
        // 0.15 MW.683: another type (null = the square railing again); its height and kind come with it
        let truthy = crate::jsv::truthy(Some(t));
        let s = if truthy { clean_spec(t) } else { None };
        if truthy && s.is_none() {
            return Err(key_err("res.rt.err.type"));
        }
        nx.spec = s.clone();
        if let Some(s) = &s {
            nx.height = s.height;
            nx.kind = s.kind.clone();
        }
        let tid = match &s {
            Some(s) => Some(ensure_railing_type(w, &s.to_json())?.id),
            None => None,
        };
        define_by(w, r.id, tid)?;
        set_names(w, r.id, &nx.kind)?;
    }
    if let (Some(c), Some(cur)) = (ch.get("spec").filter(|c| crate::jsv::truthy(Some(c))), nx.spec.clone()) {
        // this railing's own change; its type stays
        let mut o = cur.to_json().as_object().cloned().unwrap_or_default();
        if let Some(m) = c.as_object() {
            for (k, v) in m {
                o.insert(k.clone(), v.clone());
            }
        }
        nx.spec = clean_spec(&J::Object(o));
    }
    match ch.get("height") {
        Some(v) if v.as_f64().is_some_and(|h| h >= 300.0) => nx.height = v.as_f64().unwrap_or(nx.height),
        Some(_) => return Err(key_err("model.err.length")),
        None => {}
    }
    if let Some(b) = ch.get("base").and_then(J::as_f64).filter(|b| b.is_finite()) {
        nx.base = b;
    }
    if let Some(p) = ch.get("points").and_then(J::as_array).filter(|p| p.len() >= 2) {
        nx.points = p
            .iter()
            .map(|q| [q.get(0).and_then(J::as_f64).unwrap_or(f64::NAN), q.get(1).and_then(J::as_f64).unwrap_or(f64::NAN)])
            .collect();
    }
    if let Some(p) = ch.get("profileId").and_then(J::as_str) {
        nx.profile_id = p.to_string(); // MW.624: '' = the square rail again
    }
    if !nx.profile_id.is_empty() && !member_profiles(w)?.iter().any(|x| x.id == nx.profile_id) {
        return Err(key_err("struct.err.profile"));
    }
    if let Some(k) = ch.get("kind").and_then(J::as_str).filter(|k| *k == "guard" || *k == "handrail") {
        nx.kind = k.to_string();
        set_names(w, r.id, k)?;
    }
    if let Some(name) = ch.get("saveAs").filter(|n| crate::jsv::truthy(Some(n))) {
        // 0.15 MW.683 Save as type: these settings under a name, as the file's type of this railing
        let s = spec_of_railing(&nx, &crate::jsv::sval(Some(name)));
        nx.spec = s.clone();
        let sj = s.map(|s| s.to_json()).unwrap_or(J::Null);
        let tid = ensure_railing_type(w, &sj)?.id;
        define_by(w, r.id, Some(tid))?;
    }
    write_railing(w, &nx)?;
    Ok(r.id)
}
/// `setRailingIn(w, r)`: a railing's new path or settings inside a running writer (line-elements.js)
pub fn set_railing_in(w: &mut W<'_>, r: &Railing) -> R<Id> {
    write_railing(w, r)?;
    Ok(r.id)
}
/// `xformRailingIn(w, guid, f, newGuid)`: turn or mirror a railing (f = xform.js `pt`), or make a turned / mirrored copy under newGuid. → (id, guid)
pub fn xform_railing_in(w: &mut W<'_>, guid: &str, f: &dyn Fn(V2) -> V2, new_guid: Option<&str>) -> R<(Id, String)> {
    let r = read_railings(w)?.into_iter().find(|x| x.guid == guid).ok_or_else(|| key_err("model.err.gone"))?;
    let points: Vec<V2> = r.points.iter().map(|p| f(*p)).collect();
    let Some(ng) = new_guid else {
        let n = Railing { points, ..r.clone() };
        write_railing(w, &n)?;
        return Ok((r.id, guid.to_string()));
    };
    let s = Place {
        points,
        height: r.height,
        base: r.base,
        kind: r.kind.clone(),
        level: r.level.clone(),
        guid: Some(ng.to_string()),
        spec: r.spec.clone(),
        type_id: r.type_id,
        profile_id: r.profile_id.clone(),
        gap: r.gap,
    };
    let (id, _) = place_railing_in(w, &s)?;
    Ok((id, ng.to_string()))
}
/// `moveRailingIn(w, guid, dx, dy)`
pub fn move_railing_in(w: &mut W<'_>, guid: &str, dx: f64, dy: f64) -> R<Id> {
    let r = read_railings(w)?.into_iter().find(|x| x.guid == guid).ok_or_else(|| key_err("model.err.gone"))?;
    let n = Railing { points: r.points.iter().map(|p| [p[0] + dx, p[1] + dy]).collect(), ..r.clone() };
    write_railing(w, &n)?;
    Ok(r.id)
}
/// `syncRailings(w)`: railings whose rail section is a drawn profile: made again when that profile changed (or was taken away: they keep the old shape). → n
pub fn sync_railings(w: &mut W<'_>) -> R<usize> {
    let Ok(all) = read_railings(w) else { return Ok(0) };
    let list: Vec<Railing> = all.into_iter().filter(|r| !r.profile_id.is_empty()).collect();
    let mut n = 0;
    let mut profiles = None;
    for r in list {
        if profiles.is_none() {
            profiles = Some(member_profiles(w)?);
        }
        let key = w
            .read_pset(r.id, RAIL_PSET)?
            .and_then(|m| m.get("ProfileKey").cloned())
            .filter(P::truthy)
            .map(|p| p.string())
            .unwrap_or_default();
        if let Some(p) = profiles.as_ref().and_then(|ps| ps.iter().find(|x| x.id == r.profile_id))
            && profile_key(p) != key
        {
            write_railing(w, &r)?;
            n += 1;
        }
    }
    Ok(n)
}
/// `removeRailings(guids)` inside a change
pub fn remove_railings_in(w: &mut W<'_>, guids: &[String]) -> R<()> {
    let list: Vec<Id> = read_railings(w)?.into_iter().filter(|x| guids.contains(&x.guid)).map(|x| x.id).collect();
    if !list.is_empty() {
        w.drop_product(&list)?;
    }
    Ok(())
}
/// `readRailingTypes(w)` (re-exported as res-railing.js does)
pub fn railing_types(w: &W<'_>) -> R<Vec<crate::draw::rail_types::RailType>> {
    read_railing_types(w)
}
