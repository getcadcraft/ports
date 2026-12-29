//! dims-assoc.js (CadCraft 0.17.0): what the 0.12.1 form in `cc_cad::dimassoc` lacks — dimensions tied to plan walls' centre
//! lines (0.12, #1973), to a block reference's insertion point, outline corners and holes (MW.336), and to the corners,
//! edges and round edges of 3D solids (MW.1528, `dims_solid.rs` finds the features).
//!
//! `cc-cad` cannot see walls (`cc-cad-geom`) or the 3D kernel, so it keeps the 2D rules and offers two seams, both filled
//! here by [`install`]: an [`Ext`](cc_cad::dimassoc::Ext) (the point a wall, block or `sk` tie stands for, `isWall`,
//! `axisFeature`) that its own `sync_map` uses, and a second `Doc` hook ([`follow_solids_hook`]) that is the reference's
//! `followSolids`: it runs inside every change, before `sync_map` (the reference's order), and keeps the ties to 3D solids.
//! The old API (`features`, `feature_point`, `host_at`, `reassociate`) is unchanged; the 0.17.0 forms are
//! [`features_in`], [`feature_point_in`], [`host_at_in`] and [`reassociate_ext`].
//!
//! Not ported: the ACIS reader's bodies (`blockSolidPoints` of a solid held as ACIS): none are offered, so such a block
//! reference offers no `sk` points and an existing `sk` tie keeps its point (the reference does the same while the reader
//! is loading).

use cc_cad::dimassoc::{
    self, Ext, Feature, Link, Reassoc, assoc_links, drop_link, is_solid_link, link_at, link_count, link_from_value, link_to_value,
    new_token, same, set_link, token_of, tol_of, with_token, write_links,
};
use cc_cad::doc::{Doc, DocError, EntOp, MODEL};
use cc_cad::entity::{Entity, Geo};
use cc_cad::js;
use cc_cad_geom::geom::{insert_matrix, m_apply};
use cc_cad_geom::pick::entity_bounds;
use cc_cad_geom::plan2d_walls::{self, P, WallModel};
use cc_geom::P2;
use serde_json::{Value, json};
use std::collections::BTreeMap;

use crate::dims_solid as ds;

/// The largest fraction a `wt…` feature names (`PARTS`).
const PARTS: f64 = 1e15;

fn p2(p: P) -> P2 {
    P2::new(p.x, p.y)
}

// ---- walls-snap.js: wallsAtPoint, crossingWall ----

/// One wall near a point (`wallsAtPoint`): the wall, the distance off its centre line, the distance along it, its length and
/// its unit normal.
#[derive(Clone, Debug)]
pub struct WallAt<'a> {
    pub w: &'a WallModel,
    pub off: f64,
    pub s: f64,
    pub len: f64,
    pub n: P2,
}

/// `wallsAtPoint(walls, p, reach)`: the walls whose body (half the thickness, plus `reach`) holds the point, nearest centre
/// line first.
pub fn walls_at_point<'a>(walls: &'a [WallModel], p: P2, reach: f64) -> Vec<WallAt<'a>> {
    let mut out: Vec<WallAt<'a>> = Vec::new();
    for w in walls {
        let len = js::hypot(w.b.x - w.a.x, w.b.y - w.a.y);
        if !(len > 1e-12) {
            continue;
        }
        let u = P2::new((w.b.x - w.a.x) / len, (w.b.y - w.a.y) / len);
        let s = (p.x - w.a.x) * u.x + (p.y - w.a.y) * u.y;
        let off = (-(p.x - w.a.x) * u.y + (p.y - w.a.y) * u.x).abs();
        if s < -reach || s > len + reach || off > w.t / 2.0 + reach {
            continue;
        }
        out.push(WallAt { w, off, s, len, n: P2::new(-u.y, u.x) });
    }
    // Array.prototype.sort is stable
    out.sort_by(|a, b| a.off.partial_cmp(&b.off).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// `crossingWall(cands, e, skipId)`: of the walls at a dimension's point, the nearest one that does not run along the
/// dimension (`|normal · e| >= 0.05`).
pub fn crossing_wall<'a, 'b>(cands: &'b [WallAt<'a>], e: P2, skip_id: Option<&Value>) -> Option<&'b WallAt<'a>> {
    cands.iter().find(|c| !skip_id.is_some_and(|s| &c.w.id == s) && (c.n.x * e.x + c.n.y * e.y).abs() >= 0.05)
}

/// `axisFeature(w, p)`: the centre-line feature of wall model `w` at `p` (`wa`, `wb`, `wm`, `wt…`), or None off its centre
/// line.
pub fn axis_feature(w: &WallModel, p: P2) -> Option<String> {
    let (a, b) = (p2(w.a), p2(w.b));
    if same(a, p) {
        return Some("wa".into());
    }
    if same(b, p) {
        return Some("wb".into());
    }
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    if !(l2 > 0.0) {
        return None;
    }
    let k = ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2;
    if !(k > 0.0 && k < 1.0) || !same(P2::new(a.x + dx * k, a.y + dy * k), p) {
        return None;
    }
    if same(P2::new(a.x + dx / 2.0, a.y + dy / 2.0), p) {
        return Some("wm".into());
    }
    let n = js::min(PARTS - 1.0, js::max(0.0, js::round(k * PARTS)));
    Some(format!("wt{}", js::num_to_string(n)))
}

fn is_wall_entity(e: &Entity) -> bool {
    matches!(e.geo, Geo::Insert(_)) && plan2d_walls::is_wall(&e.to_value())
}

fn wall_model_of(e: &Entity) -> Option<WallModel> {
    if !matches!(e.geo, Geo::Insert(_)) {
        return None;
    }
    plan2d_walls::model(&e.to_value())
}

// ---- dims-ors.js blockHoles ----

/// A circle of a block reference, placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    pub c: P2,
    pub r: f64,
}

/// `blockHoles(e, blocks)`: the circles (holes) of a block reference, placed; none when the reference is scaled unevenly.
pub fn block_holes(doc: &Doc, e: &Entity) -> Vec<Hole> {
    let Geo::Insert(ins) = &e.geo else { return Vec::new() };
    let Some(blk) = doc.blocks.get(&ins.block) else { return Vec::new() };
    let m = insert_matrix(ins, blk);
    let (kx, ky) = (js::hypot(m[0], m[1]), js::hypot(m[2], m[3]));
    if !(kx > 0.0) || (kx - ky).abs() > 1e-9 * js::max(1.0, kx) {
        return Vec::new();
    }
    blk.entities
        .iter()
        .filter_map(|b| match &b.geo {
            Geo::Circle(c) if c.r > 0.0 => Some(Hole { c: m_apply(&m, P2::new(c.cx, c.cy)), r: c.r * kx }),
            _ => None,
        })
        .collect()
}

// ---- features, as 0.17.0 offers them ----

/// `features(e, blocks)` of dims-assoc.js 0.17.0: a block reference offers its insertion point `p`, its outline corners
/// `bc0`..`bc3` and its hole centres `bh0`..; a wall its `wa`, `wb`, `wm` and `p`; the others as `cc_cad::dimassoc::features`.
pub fn features_in(doc: &Doc, e: &Entity) -> Vec<Feature> {
    let f = |g: &str, x: f64, y: f64| Feature { g: g.to_string(), p: P2::new(x, y) };
    if let Geo::Insert(ins) = &e.geo {
        if !is_wall_entity(e) {
            let mut out = vec![f("p", ins.x, ins.y)];
            if doc.blocks.get(&ins.block).is_some() {
                let b = entity_bounds(e, Some(&doc.blocks));
                if [b.min_x, b.min_y, b.max_x, b.max_y].iter().all(|v| v.is_finite()) {
                    let corners = [(b.min_x, b.min_y), (b.max_x, b.min_y), (b.max_x, b.max_y), (b.min_x, b.max_y)];
                    for (i, q) in corners.iter().enumerate() {
                        out.push(f(&format!("bc{i}"), q.0, q.1));
                    }
                }
                for (i, h) in block_holes(doc, e).iter().enumerate() {
                    out.push(f(&format!("bh{i}"), h.c.x, h.c.y));
                }
            }
            return out;
        }
        if let Some(w) = wall_model_of(e) {
            return vec![
                f("wa", w.a.x, w.a.y),
                f("wb", w.b.x, w.b.y),
                f("wm", (w.a.x + w.b.x) / 2.0, (w.a.y + w.b.y) / 2.0),
                f("p", ins.x, ins.y),
            ];
        }
    }
    dimassoc::features(e)
}

/// `/^wt(\d{1,15})$/`: the fraction along a wall's centre line a `wt…` feature names.
fn along(g: &str) -> Option<f64> {
    let rest = g.strip_prefix("wt")?;
    if rest.is_empty() || rest.len() > 15 || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse::<f64>().ok().map(|v| v / PARTS)
}

/// `featurePoint(e, g, blocks)`.
pub fn feature_point_in(doc: &Doc, e: &Entity, g: &str) -> Option<P2> {
    if let Some(k) = along(g) {
        let w = if is_wall_entity(e) { wall_model_of(e) } else { None }?;
        return Some(P2::new(w.a.x + (w.b.x - w.a.x) * k, w.a.y + (w.b.y - w.a.y) * k));
    }
    features_in(doc, e).into_iter().find(|x| x.g == g).map(|x| x.p)
}

// ---- blocks as JSON, for dims_solid's block functions ----

fn blocks_json(doc: &Doc) -> BTreeMap<String, Value> {
    doc.blocks.iter().map(|(k, b)| (k.clone(), b.to_value())).collect()
}

fn no_bodies(_: &Value) -> Option<Vec<cc_cad_geom::acis_plan::Body>> {
    None
}

/// `tiedPoint(host, L, blocks)`: the point a 2D-object tie stands for now (`sk` = a point of another program's solid inside a
/// block reference).
pub fn tied_point(doc: &Doc, host: &Entity, l: &Link) -> Option<P2> {
    let g = l.g.as_deref().unwrap_or("");
    if g == "sk" {
        let p = l.extras.get("p").and_then(Value::as_array)?;
        let q = [p.first()?.as_f64()?, p.get(1)?.as_f64()?];
        let bj = blocks_json(doc);
        let ev = host.to_value();
        let (x, y) = ds::block_point(&ev, q, &|n| bj.get(n), &no_bodies, true)?;
        return Some(P2::new(x, y));
    }
    feature_point_in(doc, host, g)
}

// ---- the tie-making functions ----

fn dim_kind(e: &Entity) -> Option<&str> {
    dimassoc::dim_of(e).and_then(|d| d.kind.as_deref())
}

/// A token for the object, made and stored when it has none (`tokenOf` / `newToken` / `withToken` / `doc.update`).
fn token_for_obj(doc: &mut Doc, id: u64) -> Result<Option<String>, DocError> {
    let Some(h) = doc.get(id).cloned() else { return Ok(None) };
    if let Some(t) = token_of(&h) {
        return Ok(Some(t));
    }
    let tok = new_token(doc);
    doc.update(id, with_token(&h, &tok))?;
    Ok(Some(tok))
}

/// `tieToWalls(doc, d)`: a new linear or aligned dimension → itself, its `p1` / `p2` tied to the wall whose centre line they
/// are on. Inside a change.
pub fn tie_to_walls(doc: &mut Doc, d: &Entity) -> Result<Entity, DocError> {
    let Some(dd) = dimassoc::dim_of(d) else { return Ok(d.clone()) };
    if !matches!(dd.kind(), "linear" | "aligned") {
        return Ok(d.clone());
    }
    let (Some(a), Some(b)) = (dd.p1, dd.p2) else { return Ok(d.clone()) };
    let rot = dd.rot.unwrap_or(0.0);
    let walls: Vec<(u64, WallModel)> =
        doc.entities().filter(|e| is_wall_entity(e) && doc.visible(e)).filter_map(|e| Some((e.id?, wall_model_of(e)?))).collect();
    if walls.is_empty() {
        return Ok(d.clone());
    }
    let models: Vec<WallModel> = walls.iter().map(|(_, m)| m.clone()).collect();
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = if js::hypot(dx, dy) == 0.0 { 1.0 } else { js::hypot(dx, dy) };
    let e = if dd.kind() == "aligned" { P2::new(dx / len, dy / len) } else { P2::new(rot.cos(), rot.sin()) };
    let mut assoc: Vec<(String, Link)> = Vec::new();
    for (key, pt) in [("p1", a), ("p2", b)] {
        let on: Vec<WallAt<'_>> =
            walls_at_point(&models, pt, tol_of(pt) * 10.0).into_iter().filter(|c| axis_feature(c.w, pt).is_some()).collect();
        if on.is_empty() {
            continue;
        }
        // at a corner or a T the point is on two centre lines: the wall this dimension measures across is the one it follows
        let Some(c) = crossing_wall(&on, e, None).or_else(|| on.first()) else { continue };
        let Some(host_id) = walls.iter().find(|(_, m)| m.id == c.w.id).map(|(i, _)| *i) else { continue };
        let Some(g) = axis_feature(c.w, pt) else { continue };
        let Some(tok) = token_for_obj(doc, host_id)? else { continue };
        assoc.push((key.to_string(), Link::new(tok, Some(g))));
    }
    if assoc.is_empty() {
        return Ok(d.clone());
    }
    let mut out = d.clone();
    write_links(&mut out, &assoc);
    if let Some(id) = d.id {
        doc.update(id, out.clone())?;
    }
    Ok(out)
}

/// `tieToBlocks(doc, dim, refs)` (MW.336): a quick dimension of block references → the dimension, its `p1` / `p2` / `c` tied to
/// the reference feature they sit on. Inside a change.
pub fn tie_to_blocks(doc: &mut Doc, d: &Entity, refs: &[u64]) -> Result<Entity, DocError> {
    let Some(did) = d.id else { return Ok(d.clone()) };
    if dim_kind(d).is_none_or(str::is_empty) || refs.is_empty() {
        return Ok(d.clone());
    }
    let mut assoc = assoc_links(d);
    for key in ["p1", "p2", "c"] {
        let Some(kp) = dimassoc::dim_point(d, key) else { continue };
        if link_at(&assoc, key).is_some() {
            continue;
        }
        for &id in refs {
            let Some(h) = doc.get(id).cloned() else { continue };
            if !matches!(h.geo, Geo::Insert(_)) {
                continue;
            }
            let Some(f) = features_in(doc, &h).into_iter().find(|x| same(x.p, kp)) else { continue };
            let tok = match token_of(&h) {
                Some(t) => t,
                None => {
                    let t = new_token(doc);
                    doc.update(id, with_token(&h, &t))?;
                    t
                }
            };
            set_link(&mut assoc, key, Link::new(tok, Some(f.g)));
            break;
        }
    }
    if assoc.is_empty() {
        return Ok(d.clone());
    }
    let mut out = d.clone();
    write_links(&mut out, &assoc);
    doc.update(did, out.clone())?;
    Ok(out)
}

/// `tieToSolids(doc, d, zs, extra)` (MW.1528): a new dimension → itself, tied to the corners, edges or round edge of the 3D
/// solids it was made on. Inside a change. `zs` = the heights picked for `p1` / `p2`; `extra` = ties the command already has
/// (a round edge picked), as `(key, link)`.
pub fn tie_to_solids(doc: &mut Doc, d: &Entity, zs: &[Option<f64>], extra: Option<&[(String, Value)]>) -> Result<Entity, DocError> {
    let Some(did) = d.id else { return Ok(d.clone()) };
    if dimassoc::dim_of(d).is_none() || !doc.in_model() {
        return Ok(d.clone());
    }
    let found: Vec<(String, Value)> = match extra {
        Some(x) => x.to_vec(),
        None if matches!(dim_kind(d), Some("linear" | "aligned")) => {
            let m3 = cc_io_cad::m3dmodel::model_of(doc, "");
            let k = cc_io_cad::m3dmodel::k_of(doc);
            let pt = |key: &str| dimassoc::dim_point(d, key).map(|p| (p.x, p.y));
            let (a, b) = ds::tie_new(&m3, k, pt("p1"), pt("p2"), zs);
            let mut v = Vec::new();
            if let Some(a) = a {
                v.push(("p1".to_string(), a));
            }
            if let Some(b) = b {
                v.push(("p2".to_string(), b));
            }
            v
        }
        None => Vec::new(),
    };
    let mut assoc = assoc_links(d);
    for (k, v) in &found {
        if link_at(&assoc, k).is_none()
            && let Some(l) = link_from_value(v)
        {
            set_link(&mut assoc, k, l);
        }
    }
    // a wall tie made first keeps its point
    if assoc.len() == link_count(d) {
        return Ok(d.clone());
    }
    let mut out = d.clone();
    write_links(&mut out, &assoc);
    doc.update(did, out.clone())?;
    Ok(out)
}

/// What [`host_at_in`] finds: the object, the feature and, for a point of a solid in a block, `p` in the block's coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct HostPick {
    pub id: u64,
    pub g: String,
    pub p: Option<[f64; 2]>,
}

/// `hostAt(doc, p, exceptId)` of 0.17.0: the feature of an object at a snapped point (a block reference's corners and holes,
/// and its solids' own points, included).
pub fn host_at_in(doc: &Doc, p: P2, except_id: Option<u64>) -> Option<HostPick> {
    let mut best: Option<HostPick> = None;
    let mut bd = tol_of(p) * 10.0;
    let mut bj: Option<BTreeMap<String, Value>> = None;
    for e in doc.entities() {
        let Some(id) = e.id else { continue };
        if Some(id) == except_id || matches!(e.geo, Geo::Dim(_) | Geo::Mleader(_) | Geo::Viewport(_)) || !doc.visible(e) {
            continue;
        }
        for f in features_in(doc, e) {
            let d = f.p.dist(p);
            if d <= bd {
                bd = d;
                best = Some(HostPick { id, g: f.g, p: None });
            }
        }
        if matches!(e.geo, Geo::Insert(_)) && !is_wall_entity(e) {
            let map = bj.get_or_insert_with(|| blocks_json(doc));
            let ev = e.to_value();
            // MW.1528: a solid's own point wins over the block's outline corner (it turns with the reference)
            for f in ds::block_solid_points(&ev, &|n| map.get(n), &no_bodies) {
                let d = P2::new(f.x, f.y).dist(p);
                if d <= bd {
                    bd = d;
                    best = Some(HostPick { id, g: "sk".into(), p: Some(f.p) });
                }
            }
        }
    }
    best
}

/// What a DIMREASSOCIATE point answered: an object's feature, or a link to a 3D solid.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Feature(HostPick),
    Solid(Value),
}

/// What a DIMREASSOCIATE call ties (0.17.0 `picks`): a whole curve (`o`), or named points.
#[derive(Clone, Debug, PartialEq)]
pub enum ExtPicks {
    ObjectId(u64),
    ObjectSolid(Value),
    Points(Vec<(String, Pick)>),
}

fn circle_entity(cx: f64, cy: f64, r: f64) -> Entity {
    Entity::from_value(&json!({ "type": "circle", "layer": "0", "cx": cx, "cy": cy, "r": r }))
}

/// `reassociate(doc, dimId, picks)` of 0.17.0: tie a dimension's points to object features or 3D solids (one undo step). The
/// points go to the features at once.
pub fn reassociate_ext(doc: &mut Doc, dim_id: u64, picks: &ExtPicks) -> Reassoc {
    let Some(d) = doc.get(dim_id).cloned() else { return Reassoc { ok: false, links: 0 } };
    if dimassoc::dim_of(&d).is_none() || dim_kind(&d).is_none_or(str::is_empty) {
        return Reassoc { ok: false, links: 0 };
    }
    let mut links = 0usize;
    let r = doc.change("DIMREASSOCIATE", |doc| {
        let mut next = d.clone();
        let mut assoc = assoc_links(&next);
        let kind = dim_kind(&d).unwrap_or("").to_string();
        match picks {
            ExtPicks::ObjectSolid(link) => {
                let m3 = cc_io_cad::m3dmodel::model_of(doc, "");
                let k = cc_io_cad::m3dmodel::k_of(doc);
                if let Some(r) = ds::resolve(&m3, k, link)
                    && let Some(rad) = r.r
                    && matches!(kind.as_str(), "radius" | "diameter" | "jogged")
                    && let Some(moved) = dimassoc::on_curve(&next, &circle_entity(r.x, r.y, rad))
                    && let Some(l) = link_from_value(&r.link)
                {
                    next = moved;
                    assoc = vec![("o".to_string(), l)];
                    links = links.saturating_add(1);
                }
            }
            ExtPicks::ObjectId(id) => {
                if let Some(h) = doc.get(*id).cloned()
                    && matches!(h.geo, Geo::Circle(_) | Geo::Arc(_))
                    && matches!(kind.as_str(), "radius" | "diameter" | "jogged" | "arc")
                    && let Some(moved) = dimassoc::on_curve(&next, &h)
                    && let Some(tok) = token_for_obj(doc, *id)?
                {
                    next = moved;
                    assoc = vec![("o".to_string(), Link::new(tok, None))];
                    links = links.saturating_add(1);
                }
            }
            ExtPicks::Points(list) => {
                for (key, pk) in list {
                    if !matches!(key.as_str(), "p1" | "p2" | "c") || dimassoc::dim_point(&d, key).is_none() {
                        continue;
                    }
                    match pk {
                        Pick::Solid(link) => {
                            let m3 = cc_io_cad::m3dmodel::model_of(doc, "");
                            let k = cc_io_cad::m3dmodel::k_of(doc);
                            if let Some(r) = ds::resolve(&m3, k, link)
                                && let Some(l) = link_from_value(&r.link)
                            {
                                dimassoc::set_dim_point(&mut next, key, P2::new(r.x, r.y));
                                set_link(&mut assoc, key, l);
                                drop_link(&mut assoc, "o");
                                links = links.saturating_add(1);
                            }
                        }
                        Pick::Feature(h) => {
                            let Some(host) = doc.get(h.id).cloned() else { continue };
                            let mut link = Link::new(String::new(), Some(h.g.clone()));
                            if let (true, Some(p)) = (h.g == "sk", h.p) {
                                link.extras.insert("p".into(), json!([p[0], p[1]]));
                            }
                            let Some(fp) = tied_point(doc, &host, &link) else { continue };
                            let Some(tok) = token_for_obj(doc, h.id)? else { continue };
                            link.t = tok;
                            dimassoc::set_dim_point(&mut next, key, fp);
                            set_link(&mut assoc, key, link);
                            drop_link(&mut assoc, "o");
                            links = links.saturating_add(1);
                        }
                    }
                }
            }
        }
        if links > 0 {
            if let Some(o) = dimassoc::dim_of_mut(&mut next) {
                o.block = None;
            }
            write_links(&mut next, &assoc);
            doc.update(dim_id, next)?;
        }
        Ok(())
    });
    let ok = r.is_ok();
    Reassoc { ok, links: if ok { links } else { 0 } }
}

// ---- followSolids ----

fn tp_of(e: &Entity) -> Option<P2> {
    let t = e.extra.get("tp")?;
    Some(P2::new(t.get("x")?.as_f64()?, t.get("y")?.as_f64()?))
}

fn circle_of(x: &ds::Resolved) -> Entity {
    circle_entity(x.x, x.y, x.r.unwrap_or(f64::NAN))
}

/// `followSolids(doc, ops, recs)`: dimensions tied to 3D solids, after a change of a solid or of such a dimension.
fn follow_solids(doc: &mut Doc, ops: &[EntOp]) -> Result<(), DocError> {
    let changed = doc.pending_m3d();
    // the first object before the change, per id of the model
    let mut recs: BTreeMap<u64, Option<Entity>> = BTreeMap::new();
    for op in ops {
        if op.space == MODEL {
            recs.entry(op.id).or_insert_with(|| op.before.clone());
        }
    }
    if !changed && recs.is_empty() {
        return Ok(());
    }
    let ids: Vec<u64> = if changed { doc.space_entities(MODEL).filter_map(|e| e.id).collect() } else { recs.keys().copied().collect() };
    let list: Vec<Entity> = ids
        .into_iter()
        .filter_map(|id| doc.get_in(MODEL, id).cloned())
        .filter(|d| matches!(d.geo, Geo::Dim(_)) && assoc_links(d).iter().any(|(_, l)| is_solid_link(l)))
        .collect();
    if list.is_empty() {
        return Ok(());
    }
    let m3 = cc_io_cad::m3dmodel::model_of(doc, "");
    let k = cc_io_cad::m3dmodel::k_of(doc);
    let mut lost = 0usize;
    for d0 in &list {
        let Some(id) = d0.id else { continue };
        let mut d = d0.clone();
        let mut touched = false;
        let mut assoc = assoc_links(d0);
        let rec = recs.get(&id);
        let is_new = matches!(rec, Some(None));
        let before: Option<&Entity> = rec.and_then(Option::as_ref);
        // the dimension's point was moved on its own in this step
        let by_hand = |key: &str| {
            before.is_some_and(|b| match (dimassoc::dim_point(b, key), dimassoc::dim_point(d0, key)) {
                (Some(x), Some(y)) => !same(x, y),
                _ => true,
            })
        };
        let mut drop = |assoc: &mut Vec<(String, Link)>, key: &str, gone: bool, touched: &mut bool| {
            drop_link(assoc, key);
            *touched = true;
            if gone {
                lost = lost.saturating_add(1);
            }
        };
        let keep = |assoc: &mut Vec<(String, Link)>, key: &str, link: &Value, touched: &mut bool| {
            if link_at(assoc, key).map(|l| link_to_value(&l)).as_ref() != Some(link)
                && let Some(l) = link_from_value(link)
            {
                set_link(assoc, key, l);
                *touched = true;
            }
        };
        if let Some(lo) = link_at(&assoc, "o").filter(is_solid_link) {
            let lov = link_to_value(&lo);
            let mut r = ds::resolve(&m3, k, &lov);
            if is_new
                && let Some(dc) = dimassoc::dim_of(&d).and_then(|x| x.c)
                && !r.as_ref().is_some_and(|x| dimassoc::curve_fits(&d, &circle_of(x)))
            {
                // a copy of the dimension: tied to the round edge it now sits on, if any
                let link = ds::feature_at(&m3, k, dc.x, dc.y, None);
                let alt = link.as_ref().and_then(|l| {
                    let g = l.get("g").and_then(Value::as_str)?;
                    if !g.starts_with("sc") {
                        return None;
                    }
                    let mut nl = l.clone();
                    let o = nl.as_object_mut()?;
                    o.insert("g".into(), json!(format!("so{}", g.get(2..).unwrap_or(""))));
                    match lov.get("r") {
                        Some(rv) => o.insert("r".into(), rv.clone()),
                        None => o.remove("r"),
                    };
                    ds::resolve(&m3, k, &nl)
                });
                r = alt.filter(|a| dimassoc::curve_fits(&d, &circle_of(a)));
                if r.is_none() {
                    drop(&mut assoc, "o", false, &mut touched);
                }
            }
            if link_at(&assoc, "o").is_some() {
                match &r {
                    None => drop(&mut assoc, "o", true, &mut touched),
                    Some(x) if dimassoc::curve_fits(&d, &circle_of(x)) => keep(&mut assoc, "o", &x.link, &mut touched),
                    Some(_) if by_hand("c") || by_hand("p1") => drop(&mut assoc, "o", false, &mut touched),
                    Some(x) => match dimassoc::on_curve(&d, &circle_of(x)) {
                        Some(m) => {
                            d = m;
                            keep(&mut assoc, "o", &x.link, &mut touched);
                            touched = true;
                        }
                        None => drop(&mut assoc, "o", true, &mut touched),
                    },
                }
            }
        }
        let mut deltas: Vec<P2> = Vec::new();
        let mut moves: Vec<ds::Movement> = Vec::new();
        for key in ["p1", "p2", "c"] {
            let Some(l) = link_at(&assoc, key).filter(is_solid_link) else { continue };
            let Some(dk) = dimassoc::dim_point(&d, key) else { continue };
            let lv = link_to_value(&l);
            let mut r = ds::resolve(&m3, k, &lv);
            if is_new && !r.as_ref().is_some_and(|x| same(P2::new(x.x, x.y), dk)) {
                let z = lv.get("w").and_then(Value::as_array).and_then(|w| w.get(2)).and_then(Value::as_f64).map(|z| z / k);
                r = ds::feature_at(&m3, k, dk.x, dk.y, z).and_then(|link| ds::resolve(&m3, k, &link));
                if r.is_none() {
                    drop(&mut assoc, key, false, &mut touched);
                    continue;
                }
            }
            let Some(r) = r else {
                drop(&mut assoc, key, true, &mut touched);
                continue;
            };
            let rp = P2::new(r.x, r.y);
            if same(rp, dk) {
                deltas.push(P2::new(0.0, 0.0));
                keep(&mut assoc, key, &r.link, &mut touched);
                continue;
            }
            if by_hand(key) {
                drop(&mut assoc, key, false, &mut touched);
                continue;
            }
            deltas.push(P2::new(rp.x - dk.x, rp.y - dk.y));
            if let Some(mv) = ds::movement(k, &lv, &r.link) {
                moves.push(mv);
            }
            dimassoc::set_dim_point(&mut d, key, rp);
            keep(&mut assoc, key, &r.link, &mut touched);
            touched = true;
        }
        // the dimension line comes along: moved, turned or scaled with the solid, or shifted when every tied point moved alike
        let need = match dim_kind(&d).unwrap_or("") {
            "ordinate" => 1,
            "linear" | "aligned" => 2,
            _ => 3,
        };
        if let Some(loc) = dimassoc::dim_of(&d).and_then(|x| x.loc)
            && deltas.len() >= need
            && deltas.iter().any(|v| js::hypot(v.x, v.y) > 0.0)
        {
            let tp = tp_of(&d);
            let mut moved: Option<(P2, Option<P2>)> = None;
            if let Some(m0) = moves.first()
                && moves.len() == deltas.len()
                && moves.iter().all(|m| m.key == m0.key)
            {
                let f = |q: P2| {
                    let (x, y) = m0.apply(q.x, q.y);
                    P2::new(x, y)
                };
                moved = Some((f(loc), tp.map(f)));
            } else if let Some(d0) = deltas.first().copied()
                && deltas.iter().all(|v| js::hypot(v.x - d0.x, v.y - d0.y) <= 1e-9)
            {
                let f = |q: P2| P2::new(q.x + d0.x, q.y + d0.y);
                moved = Some((f(loc), tp.map(f)));
            }
            if let Some((nl, ntp)) = moved {
                dimassoc::set_dim_point(&mut d, "loc", nl);
                if let Some(t) = ntp {
                    d.extra.insert("tp".into(), json!({ "x": t.x, "y": t.y }));
                }
            }
        }
        if !touched {
            continue;
        }
        let mut out = d;
        if let Some(o) = dimassoc::dim_of_mut(&mut out) {
            o.block = None;
        }
        write_links(&mut out, &assoc);
        doc.update_in(id, out, MODEL)?;
    }
    if lost > 0 {
        let msg = cc_cad::i18n::catalog().t("dimx.assoc.lost", &[("n", lost.to_string())]);
        doc.note(&msg);
    }
    Ok(())
}

/// The second `Doc` hook of dims-assoc.js (`followSolids`), for `install_op_hook`.
pub fn follow_solids_hook(doc: &mut Doc, ops: &[EntOp]) -> Result<(), DocError> {
    follow_solids(doc, ops)
}

fn ext_tied_point(doc: &Doc, host: &Entity, l: &Link) -> Option<P2> {
    tied_point(doc, host, l)
}

/// Put the 0.17.0 rules on the drawing: the wall, block and `sk` ties of `cc_cad::dimassoc::sync_map`, and `followSolids`.
pub fn install() {
    dimassoc::install_ext(Ext {
        tied_point: ext_tied_point,
        is_wall: is_wall_entity,
        axis_feature: |e, p| axis_feature(&wall_model_of(e)?, p),
    });
    cc_cad::doc::install_op_hook(follow_solids_hook);
}
