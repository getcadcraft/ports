//! sleeves-model.js (MW.1279): sleeves made by a rule where pipes and ducts cross walls, floors and roofs.
//!
//! A sleeve is a Cutting solid (a cylinder for a round run, a box for a rectangular or oval duct) that may cut one element only, tagged with the
//! property set `CadCraft_Sleeve`: Run (the run's GlobalId), Host (the element's GlobalId), At "x,y,z" (the middle of the crossing, plan mm on the run's
//! level), System, Size, State ('' | moved | norun | nohost). The size is the project's rule table (`mep_structure::size_by_rule`). [`follow_sleeves`]
//! (called by `sync_cutters` while no sleeve is cut yet) puts each sleeve on its run again after every change, or flags it.
//!
//! [`read_sleeves`], [`sleeve_solid`], [`add_sleeves_in`] and [`remove_sleeves_in`] (the bodies of `addSleeves` / `removeSleeves`, to run inside a change:
//! the JavaScript wraps them in `op`), [`follow_sleeves`].

use cc_io_ifc::model::{Id, id_key};

use crate::api::R;
use crate::draw::cutters_geo::{self as cg, CutterChange, CutterSpec};
use crate::draw::cutters_read::read_cutters;
use crate::draw::levels::read_levels;
use crate::draw::m;
use crate::draw::tr;
use crate::draw::writer::{W, key_err, row};
use crate::mep_model::{Run, read_runs, section_of, system_label};
use crate::mep_structure::{Crossing, RuleSize, SleeveRule, crossings_of, read_sleeve_rules, run_pieces, size_by_rule};
use crate::mep_write::{plan_layout, plan_run};
use crate::util::apply4;
use crate::wapi::P;

pub const SLEEVE_PSET: &str = "CadCraft_Sleeve";
/// How much longer than the crossing the solid is, at least (mm): it must come out of both faces.
const PAST: f64 = 40.0;

/// One sleeve as `readSleeves` gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct Sleeve {
    pub id: Id,
    pub guid: String,
    pub run: String,
    pub host: String,
    pub at: Vec<f64>,
    pub system: String,
    pub size_label: String,
    pub state: String,
    pub shape: String,
    pub width: f64,
    pub depth: f64,
    pub diameter: f64,
    pub storey: String,
    pub openings: usize,
    pub failed: Vec<String>,
}
/// `t(key, vars)` on the 0.17.0 catalog, then the earlier ones (the plain `tr::t` does not read the 0.17.0 file: other oracles pin the key text)
fn word(key: &str, vars: &[(&str, &str)]) -> String {
    match tr::CATALOG_0170.get(key) {
        Some(serde_json::Value::String(s)) => tr::fill(s, vars),
        _ => tr::t(key, vars),
    }
}
/// `num(s)`: `String(s || '').split(',').map(Number)`
fn num_list(s: &str) -> Vec<f64> {
    s.split(',').map(crate::js::str_num).collect()
}
fn near2(a: &[f64], b: &[f64; 3]) -> f64 {
    let g = |i: usize| a.get(i).copied().unwrap_or(f64::NAN);
    m::hypot3(g(0) - b[0], g(1) - b[1], g(2) - b[2])
}
fn text_of(ps: &std::collections::HashMap<String, P>, k: &str) -> String {
    ps.get(k).filter(|v| v.truthy()).map(|v| v.string()).unwrap_or_default()
}
/// `readSleeves(w)`
pub fn read_sleeves(w: &mut W<'_>) -> R<Vec<Sleeve>> {
    let mut out = Vec::new();
    for c in read_cutters(w)? {
        let Some(ps) = w.read_pset(c.id, SLEEVE_PSET)? else { continue };
        out.push(Sleeve {
            id: c.id,
            guid: c.guid.clone(),
            run: text_of(&ps, "Run"),
            host: text_of(&ps, "Host"),
            at: num_list(&text_of(&ps, "At")),
            system: text_of(&ps, "System"),
            size_label: text_of(&ps, "Size"),
            state: text_of(&ps, "State"),
            shape: c.shape.clone(),
            width: c.width,
            depth: c.depth,
            diameter: c.diameter,
            storey: c.storey.clone(),
            openings: c.openings.len(),
            failed: c.failed.clone(),
        });
    }
    Ok(out)
}
/// The tag a sleeve carries.
pub struct Tag<'a> {
    pub run: &'a str,
    pub host: &'a str,
    pub at: &'a [f64],
    pub system: &'a str,
    pub size_label: &'a str,
    pub state: &'a str,
}
/// `writeTag(w, id, t)`
pub fn write_tag(w: &mut W<'_>, id: Id, t: &Tag<'_>) -> R<()> {
    let at: Vec<String> = t.at.iter().map(|v| crate::js::num_str(m::round(v * 1000.0) / 1000.0)).collect();
    w.upsert_pset(
        id,
        SLEEVE_PSET,
        &[
            row("Run", "IFCIDENTIFIER", P::s(t.run)),
            row("Host", "IFCIDENTIFIER", P::s(t.host)),
            row("At", "IFCTEXT", P::s(&at.join(","))),
            row("System", "IFCLABEL", P::s(t.system)),
            row("Size", "IFCLABEL", P::s(t.size_label)),
            row("State", "IFCLABEL", P::s(t.state)),
        ],
    )?;
    Ok(())
}

/// What `sleeveSolid(run, c, rules)` gives: the cutting solid for one crossing.
#[derive(Debug, Clone, PartialEq)]
pub struct SleeveSolid {
    pub shape: &'static str,
    pub width: f64,
    pub depth: f64,
    pub diameter: f64,
    pub height: f64,
    pub origin: [f64; 3],
    pub angles: [f64; 3],
    /// the rule's size (what `sizeByRule` gave)
    pub size: RuleSize,
}
/// `sleeveSolid(run, c, rules)`: cylinder or box along the run at the crossing, sized by the rule.
pub fn sleeve_solid(run: &Run, c: &Crossing, rules: &[SleeveRule]) -> Option<SleeveSolid> {
    let sec = section_of(run, None)?;
    let round = sec.round;
    let size = size_by_rule(
        &run.kind,
        &run.system,
        if run.insulation.is_finite() { run.insulation } else { 0.0 },
        (sec.w, if round { sec.w } else { sec.h }),
        rules,
    );
    let d = c.dir;
    let height = c.through + 2.0 * m::max(size.w, size.h) + PAST;
    let vertical = d[2].abs() > 0.999;
    let tilt = d[2].clamp(-1.0, 1.0).acos() * 180.0 / std::f64::consts::PI;
    let turn = if vertical {
        m::atan2(c.wd[1], c.wd[0]) * 180.0 / std::f64::consts::PI
    } else {
        m::atan2(d[0], -d[1]) * 180.0 / std::f64::consts::PI
    };
    let r6 = |a: f64| m::round(a * 1e6) / 1e6;
    let angles = [r6(if vertical { if d[2] > 0.0 { 0.0 } else { 180.0 } } else { tilt }), 0.0, r6(turn)];
    let origin = [0, 1, 2].map(|k| c.at[k] - d[k] * height / 2.0);
    let (shape, width, depth, diameter) = if round { ("cylinder", 0.0, 0.0, size.w) } else { ("box", size.w, size.h, 0.0) };
    Some(SleeveSolid { shape, width, depth, diameter, height, origin, angles, size })
}
fn level_guid(w: &mut W<'_>, storey: Option<Id>) -> R<String> {
    let Some(s) = storey else { return Ok(String::new()) };
    Ok(read_levels(w)?.into_iter().find(|l| id_key(l.id) == id_key(s)).and_then(|l| l.guid).unwrap_or_default())
}
fn storey_id_of(w: &mut W<'_>, guid: &str) -> R<Option<Id>> {
    Ok(read_levels(w)?.into_iter().find(|l| l.guid.as_deref() == Some(guid)).map(|l| l.id))
}

/// One crossing the person ticked (an `openings()` row with the host's express id).
#[derive(Debug, Clone)]
pub struct SleeveRow {
    pub run: String,
    pub host_id: Id,
    pub cross: Crossing,
}
/// What `addSleeves` reports.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AddOut {
    pub added: usize,
    pub changed: usize,
    pub dropped: usize,
    /// (run, why: 'norun' | 'nocut')
    pub skipped: Vec<(String, &'static str)>,
    pub ids: Vec<Id>,
    pub id: Option<Id>,
}
/// `addSleeves(rows, { drop })` inside a change: one undo step. A crossing that has a sleeve already gets that one changed. Refuses with
/// `mep.st.sl.err.none` when nothing was added, changed or dropped.
pub fn add_sleeves_in(w: &mut W<'_>, rows: &[SleeveRow], drop: &[String]) -> R<AddOut> {
    let dropped = if drop.is_empty() { 0 } else { cg::remove_cutters(w, drop)? };
    let runs = read_runs(w)?;
    let rules = read_sleeve_rules(w);
    let cands: Vec<cg::Cand> = cg::candidates_of(w)?.into_iter().filter(|c| c.kind != "mass").collect();
    let have = read_sleeves(w)?;
    let mut out = AddOut { dropped, ..AddOut::default() };
    for o in rows {
        let run = runs.iter().find(|r| r.guid == o.run);
        let host = cands.iter().find(|c| id_key(c.id) == id_key(o.host_id));
        let (Some(run), Some(host)) = (run, host.filter(|h| !h.curved)) else {
            out.skipped.push((o.run.clone(), if run.is_none() { "norun" } else { "nocut" }));
            continue;
        };
        let storey = level_guid(w, run.storey)?;
        let Some(s) = sleeve_solid(run, &o.cross, &rules) else { continue };
        let label = section_of(run, None).map(|x| x.label).unwrap_or_default();
        let old = have
            .iter()
            .find(|h| h.run == o.run && h.host == host.own && near2(&h.at, &o.cross.at) < m::max(m::max(s.size.w, s.size.h), 100.0));
        let id;
        if let Some(old) = old {
            cg::change_cutter(
                w,
                &old.guid,
                &CutterChange {
                    width: Some(s.width),
                    depth: Some(s.depth),
                    diameter: Some(s.diameter),
                    height: Some(s.height),
                    shape: Some(s.shape.to_string()),
                    origin: Some(s.origin),
                    angles: Some(s.angles),
                    targets: Some(Some(vec![host.guid.clone()])),
                    ..CutterChange::default()
                },
            )?;
            id = old.id;
            out.changed += 1;
        } else {
            let name = word("mep.st.sl.name", &[("size", &label), ("system", &system_label(&run.kind, &run.system))]);
            let spec = CutterSpec {
                shape: Some(s.shape.to_string()),
                width: s.width,
                depth: s.depth,
                diameter: s.diameter,
                height: s.height,
                origin: Some(s.origin),
                angles: Some(s.angles),
                targets: Some(vec![host.guid.clone()]),
                storey,
                name: Some(name),
                ..CutterSpec::default()
            };
            id = cg::add_cutter(w, &spec)?.0;
            out.added += 1;
        }
        write_tag(w, id, &Tag { run: &o.run, host: &host.own, at: &o.cross.at, system: &run.system, size_label: &label, state: "" })?;
        out.ids.push(id);
        if out.id.is_none() {
            out.id = Some(id);
        }
    }
    if out.added == 0 && out.changed == 0 && dropped == 0 {
        return Err(key_err("mep.st.sl.err.none"));
    }
    Ok(out)
}
/// `removeSleeves(guids)` inside a change → how many
pub fn remove_sleeves_in(w: &mut W<'_>, guids: &[String]) -> R<usize> {
    cg::remove_cutters(w, guids)
}

/// `followSleeves(w)`: every sleeve put on its run again (position, direction, size by the rule), or flagged. Call only while the sleeves' own openings
/// are not in the model: the run is crossed with the whole wall or floor.
pub fn follow_sleeves(w: &mut W<'_>) -> R<()> {
    let list = read_sleeves(w)?;
    if list.is_empty() {
        return Ok(());
    }
    let runs = read_runs(w)?;
    let rules = read_sleeve_rules(w);
    let cands = cg::candidates_of(w)?;
    type Layouts = Vec<(Option<u64>, Option<crate::mep_layout::LayoutResult>)>;
    let mut layouts: Layouts = Vec::new();
    let mut tris: Vec<(u64, Vec<[[f64; 3]; 3]>)> = Vec::new();
    let key = |i: Option<Id>| i.map(id_key);
    for s in &list {
        let run = runs.iter().find(|r| r.guid == s.run);
        let host = cands.iter().find(|c| c.own == s.host);
        let mut state: &str = if host.is_none() {
            "nohost"
        } else if run.is_none() {
            "norun"
        } else {
            ""
        };
        let mut hit: Option<(Crossing, f64)> = None;
        if state.is_empty()
            && let (Some(run), Some(host)) = (run, host)
        {
            if !layouts.iter().any(|(k, _)| *k == key(run.storey)) {
                let mut prs: Vec<_> = runs.iter().filter(|r| key(r.storey) == key(run.storey)).map(|r| plan_run(r, None)).collect();
                layouts.push((key(run.storey), plan_layout(&mut prs).ok()));
            }
            let lay = layouts
                .iter()
                .find(|(k, _)| *k == key(run.storey))
                .and_then(|(_, l)| l.as_ref())
                .and_then(|l| l.runs.iter().find(|(g, _)| *g == run.guid))
                .map(|(_, p)| p);
            let hk = id_key(host.id);
            if !tris.iter().any(|(k, _)| *k == hk) {
                tris.push((hk, cg::world_tris(w, host.id)?));
            }
            if let Some(lay) = lay {
                let Some(st) = run.storey else { return Err(crate::api::JsErr("TypeError: storeyWorld".into())) };
                let mat = w.storey_world(st)?;
                let host_tris = tris.iter().find(|(k, _)| *k == hk).map(|(_, t)| t.as_slice()).unwrap_or(&[]);
                let pieces = run_pieces(&run.parts, lay, &|x| x.unwrap_or(f64::NAN));
                let found = crossings_of(&pieces, host_tris, &|p| apply4(&mat, p[0], p[1], p[2]), None);
                // the sleeve's crossing: the one nearest where it was (the level may have changed: plan only)
                for c in found {
                    let d =
                        m::hypot(c.at[0] - s.at.first().copied().unwrap_or(f64::NAN), c.at[1] - s.at.get(1).copied().unwrap_or(f64::NAN));
                    if hit.as_ref().is_none_or(|h| d < h.1) {
                        hit = Some((c, d));
                    }
                }
            }
            if hit.is_none() {
                state = "moved";
            }
        }
        if !state.is_empty() {
            if state != s.state {
                write_tag(w, s.id, &Tag { run: &s.run, host: &s.host, at: &s.at, system: &s.system, size_label: &s.size_label, state })?;
            }
            continue;
        }
        let (Some(run), Some((c, _))) = (run, hit) else { continue };
        let Some(sol) = sleeve_solid(run, &c, &rules) else { continue };
        let pick = |a: f64, b: f64| if a != 0.0 && !a.is_nan() { a } else { b };
        let same = storey_id_of(w, &s.storey)?.map(id_key) == key(run.storey)
            && s.state.is_empty()
            && near2(&s.at, &c.at) < 0.01
            && (pick(s.diameter, s.width) - pick(sol.diameter, sol.width)).abs() < 0.01
            && (s.depth - sol.depth).abs() < 0.01
            && s.shape == sol.shape;
        if same {
            continue;
        }
        let storey = level_guid(w, run.storey)?;
        cg::change_cutter(
            w,
            &s.guid,
            &CutterChange {
                width: Some(sol.width),
                depth: Some(sol.depth),
                diameter: Some(sol.diameter),
                height: Some(sol.height),
                origin: Some(sol.origin),
                angles: Some(sol.angles),
                shape: Some(sol.shape.to_string()),
                storey: Some(storey),
                ..CutterChange::default()
            },
        )?;
        let label = section_of(run, None).map(|x| x.label).unwrap_or_default();
        write_tag(w, s.id, &Tag { run: &s.run, host: &s.host, at: &c.at, system: &run.system, size_label: &label, state: "" })?;
    }
    Ok(())
}
