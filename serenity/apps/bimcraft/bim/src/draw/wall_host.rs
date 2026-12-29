//! wall-host.js — walls hosted on walls (MW.1653): the tie of a wall to its host, where a hosted wall stands for a tie, which of the
//! host's openings go through it, the checks that refuse a pair, and the pieces of the file the ties are kept in. wall-host-words.js
//! (the English words, laid into the catalog only where the language file has no key) is [`WORDS`].
//!
//! Not here: the commands and the follow-up that run inside a model-ops.js change (`hostSnapshot`, `keepHosted`, `hostWallOn`,
//! `setHostValues`, `setFree`, `carryHosts`, `followHosts`, `syncRepeats`): they stand on `op`, the 0.17 `updateWall` and
//! wall-shape.js `readWallOpenings` / `putOpening`.

use cc_io_ifc::model::Id;
use serde_json::Value as J;

use crate::api::{JsErr, R};
use crate::draw::m::{self, V2, cross, dot, sub};
use crate::draw::tr::t;
use crate::draw::wall_model::{HOST_PSET, HostTie, ModelWall};
use crate::draw::writer::W;
use crate::draw::writer::row;
use crate::wapi::P;

pub const MARK_PSET: &str = "CadCraft_HostedOpening";
const MIN_LEN: f64 = 20.0;
const MIN_OPEN: f64 = 50.0;
/// sin(0.5 degrees)
fn parallel_limit() -> f64 {
    m::sin(0.5 * std::f64::consts::PI / 180.0)
}

/// wall-host-words.js `WORDS`
pub const WORDS: [(&str, &str); 32] = [
    ("hostwall.tool.hint", "Click the wall to host on, near the face the picked wall is to lie against. Esc cancels."),
    ("hostwall.button", "Host on a wall"),
    ("hostwall.free", "Set free"),
    ("hostwall.row", "Host wall"),
    ("hostwall.named", "{type} on {level}, {length} long"),
    ("hostwall.face", "Face"),
    ("hostwall.face.inside", "Inside face"),
    ("hostwall.face.outside", "Outside face"),
    ("hostwall.gap", "Gap to the face"),
    ("hostwall.start", "From the host start"),
    ("hostwall.end", "From the host end"),
    ("hostwall.note", "This wall follows its host and has the same door and window openings. Edit an opening on the host."),
    ("hostwall.opening", "Comes from the host wall: change it there."),
    ("hostwall.hosted", "Walls hosted on this wall: {n}"),
    ("hostwall.done", "The wall is now hosted: it follows its host and takes its openings."),
    ("hostwall.freed", "The wall is set free. Its openings stay as ordinary openings."),
    ("hostwall.err.same", "Pick another wall: a wall cannot host itself."),
    ("hostwall.err.curved", "A curved wall cannot be hosted or be a host."),
    ("hostwall.err.taper", "A wall with two thicknesses cannot be hosted or be a host."),
    ("hostwall.err.slant", "A slanted wall cannot be hosted or be a host."),
    ("hostwall.err.stack", "A stacked wall cannot be hosted or be a host."),
    ("hostwall.err.level", "The host must be on the same level."),
    ("hostwall.err.cycle", "A wall cannot host its own host."),
    ("hostwall.err.short", "The wall would be too short against that host."),
    ("hostwall.err.off", "This wall is hosted: it can only move along its host. Choose Set free in its properties to move it off."),
    ("hostwall.err.derived", "This opening comes from the host wall. Change it on the host."),
    ("hostwall.err.value", "Type a length."),
    ("hostwall.del.title", "Other walls are hosted here"),
    ("hostwall.del.line", "Hosted walls: {n}. Delete them too, or set them free where they stand?"),
    ("hostwall.del.too", "Delete them too"),
    ("hostwall.del.free", "Set them free"),
    ("hostwall.del.cancel", "Cancel"),
];

/// `t(key, fill)` once `ensureWords()` has run: the catalog's word, else the one of [`WORDS`]
pub fn word(key: &str, fill: &[(&str, &str)]) -> String {
    let got = t(key, fill);
    if got != key {
        return got;
    }
    match WORDS.iter().find(|(k, _)| *k == key) {
        Some((_, v)) => {
            let mut out = (*v).to_string();
            for (k, val) in fill {
                out = out.replace(&format!("{{{k}}}"), val);
            }
            out
        }
        None => got,
    }
}
pub(crate) fn fail<T>(key: &str) -> R<T> {
    Err(JsErr(word(key, &[])))
}

pub(crate) fn len(a: V2) -> f64 {
    m::hypot(a[0], a[1])
}
pub(crate) fn unit(a: V2) -> V2 {
    let l = len(a);
    let l = if l != 0.0 && !l.is_nan() { l } else { 1.0 };
    [a[0] / l, a[1] / l]
}
pub(crate) fn mid(x: &ModelWall) -> V2 {
    [(x.base.a[0] + x.base.b[0]) / 2.0, (x.base.a[1] + x.base.b[1]) / 2.0]
}
pub(crate) fn parallel(x: &ModelWall, y: &ModelWall) -> bool {
    cross(unit(sub(x.base.b, x.base.a)), unit(sub(y.base.b, y.base.a))).abs() <= parallel_limit()
}
fn truthy(v: f64) -> bool {
    v != 0.0 && !v.is_nan()
}

/// A tie: where a wall stands against a host.
#[derive(Clone, Debug, PartialEq)]
pub struct Tie {
    pub host: String,
    pub side: i32,
    pub gap: f64,
    pub start: f64,
    pub end: f64,
    pub dir: i32,
}

/// `tieFrom(host, wall)`: where a wall stands against a host: the tie's numbers, or None when the two do not run the same way
pub fn tie_from(host: &ModelWall, wall: &ModelWall) -> Option<Tie> {
    if truthy(host.bulge) || truthy(wall.bulge) || !parallel(host, wall) {
        return None;
    }
    let d = sub(host.base.b, host.base.a);
    let (u, l) = (unit(d), len(d));
    let off = cross(u, sub(mid(wall), host.base.a));
    let sa = dot(sub(wall.base.a, host.base.a), u);
    let sb = dot(sub(wall.base.b, host.base.a), u);
    Some(Tie {
        host: host.base.guid.clone(),
        side: if off < 0.0 { -1 } else { 1 },
        gap: off.abs() - (host.base.t + wall.base.t) / 2.0,
        start: m::min(sa, sb),
        end: l - m::max(sa, sb),
        dir: if sb >= sa { 1 } else { -1 },
    })
}

/// `placeFrom(host, tie, thickness)`: the hosted wall's centre line for a tie, or None when the host is too short for it
pub fn place_from(host: &ModelWall, tie: &Tie, thickness: f64) -> Option<(V2, V2)> {
    let d0 = sub(host.base.b, host.base.a);
    let (u, l) = (unit(d0), len(d0));
    let (lo, hi) = (tie.start, l - tie.end);
    if !(hi - lo >= MIN_LEN) {
        return None;
    }
    let d = f64::from(tie.side) * ((host.base.t + thickness) / 2.0 + tie.gap);
    let n = [-u[1] * d, u[0] * d];
    let at = |s: f64| [host.base.a[0] + u[0] * s + n[0], host.base.a[1] + u[1] * s + n[1]];
    Some(if tie.dir < 0 { (at(hi), at(lo)) } else { (at(lo), at(hi)) })
}

/// `fullTie(stored, host, wall)`: the stored tie, completed from the wall's place when the file has only the host
pub fn full_tie(stored: Option<&HostTie>, host: Option<&ModelWall>, wall: &ModelWall) -> Option<Tie> {
    let s = stored?;
    if let (Some(side), Some(gap), Some(start), Some(end)) = (s.side, s.gap, s.start, s.end) {
        return Some(Tie { host: s.host.clone(), side, gap, start, end, dir: s.dir });
    }
    host.and_then(|h| tie_from(h, wall))
}

/// `writeTie(w, wallId, tie)`
pub fn write_tie(w: &mut W<'_>, wall_id: Id, tie: &Tie) -> R<()> {
    let l = |v: f64| crate::js::round(w.u(v) * 1e6) / 1e6;
    let rows = vec![
        row("Host", "IFCIDENTIFIER", P::s(&tie.host)),
        row("HostSide", "IFCINTEGER", P::Num(f64::from(tie.side))),
        row("HostGap", "IFCLENGTHMEASURE", P::Num(l(tie.gap))),
        row("HostStart", "IFCLENGTHMEASURE", P::Num(l(tie.start))),
        row("HostEnd", "IFCLENGTHMEASURE", P::Num(l(tie.end))),
        row("HostDir", "IFCINTEGER", P::Num(f64::from(tie.dir))),
    ];
    w.upsert_pset(wall_id, HOST_PSET, &rows)?;
    Ok(())
}
/// `clearTie(w, wallId)`
pub fn clear_tie(w: &mut W<'_>, wall_id: Id) -> R<()> {
    w.upsert_pset(wall_id, HOST_PSET, &[row("Host", "IFCIDENTIFIER", P::s(""))])?;
    Ok(())
}
/// `readMark(w, openingId)`: the host opening a wall's opening comes from
pub fn read_mark(w: &mut W<'_>, opening_id: Id) -> R<String> {
    Ok(match w.read_pset(opening_id, MARK_PSET)? {
        Some(ps) => match ps.get("Source") {
            Some(v) if v.truthy() => v.string(),
            _ => String::new(),
        },
        None => String::new(),
    })
}
/// `writeMarkOn(w, openingId, source)`
pub fn write_mark_on(w: &mut W<'_>, opening_id: Id, source: &str) -> R<()> {
    w.upsert_pset(opening_id, MARK_PSET, &[row("Source", "IFCIDENTIFIER", P::s(source))])?;
    Ok(())
}

/// One opening of the host as `readOpenings` / `readWallOpenings` give it
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub guid: String,
    pub wall_guid: String,
    pub offset: f64,
    pub width: f64,
    pub sill: f64,
    pub height: f64,
    /// the shaped head (a JSON value; `None` = none)
    pub head: Option<J>,
}
/// An opening of the host as it would go through the hosted wall.
#[derive(Clone, Debug, PartialEq)]
pub struct Projected {
    pub of: String,
    pub offset: f64,
    pub width: f64,
    pub sill: f64,
    pub height: f64,
    pub head: Option<J>,
}
fn json_truthy(v: &J) -> bool {
    match v {
        J::Null => false,
        J::Bool(b) => *b,
        J::Number(n) => n.as_f64().is_some_and(truthy),
        J::String(s) => !s.is_empty(),
        _ => true,
    }
}
/// `projectOpenings(host, wall, sources)`: the host's openings as they would go through the hosted wall
pub fn project_openings(host: &ModelWall, wall: &ModelWall, sources: &[Source]) -> Vec<Projected> {
    let d = sub(wall.base.b, wall.base.a);
    let (u, l) = (unit(d), len(d));
    let e = unit(sub(host.base.b, host.base.a));
    let bottom = wall.base.base_offset;
    let roof = if wall.shape.is_some() { f64::INFINITY } else { wall.base.base_offset + wall.base.height };
    let mut out = Vec::new();
    for o in sources {
        if o.wall_guid != host.base.guid {
            continue;
        }
        let at = |s: f64| dot(sub([host.base.a[0] + e[0] * s, host.base.a[1] + e[1] * s], wall.base.a), u);
        let (p, q) = (at(o.offset), at(o.offset + o.width));
        let (s0, s1) = if p <= q { (p, q) } else { (q, p) };
        let (lo, hi) = (m::max(0.0, s0), m::min(l, s1));
        let sill = m::max(bottom, o.sill);
        let top = m::min(roof, o.sill + o.height);
        if !(hi - lo >= MIN_OPEN && top - sill >= MIN_OPEN) {
            continue;
        }
        let whole = (hi - lo - o.width).abs() < 1.0 && (top - sill - o.height).abs() < 1.0;
        let head = o.head.clone().filter(|h| json_truthy(h) && whole);
        out.push(Projected { of: o.guid.clone(), offset: lo, width: hi - lo, sill, height: top - sill, head });
    }
    out
}

/// `checkHost(walls, wall, host)`: refuse a pair that cannot be tied
pub fn check_host(walls: &[ModelWall], wall: &ModelWall, host: &ModelWall) -> R<()> {
    if wall.base.guid == host.base.guid {
        return fail("hostwall.err.same");
    }
    for x in [wall, host] {
        if truthy(x.bulge) {
            return fail("hostwall.err.curved");
        }
        if x.ts.is_some_and(truthy) {
            return fail("hostwall.err.taper");
        }
        if x.shape.as_ref().is_some_and(|s| !s[3].is_empty()) {
            return fail("hostwall.err.slant");
        }
        if x.stack || x.stack_mark.is_some() {
            return fail("hostwall.err.stack");
        }
    }
    if wall.base.storey.map(cc_io_ifc::model::id_key) != host.base.storey.map(cc_io_ifc::model::id_key) {
        return fail("hostwall.err.level");
    }
    let mut seen: Vec<&str> = Vec::new();
    let mut h = Some(host);
    while let Some(cur) = h {
        let Some(tie) = &cur.host_tie else { break };
        if seen.contains(&cur.base.guid.as_str()) {
            break;
        }
        seen.push(cur.base.guid.as_str());
        if tie.host == wall.base.guid {
            return fail("hostwall.err.cycle");
        }
        h = walls.iter().find(|y| y.base.guid == tie.host);
    }
    Ok(())
}
/// `faceAt(host, p)`: which face of `host` a point is on: 'left' | 'right', seen from the host's start to its end
pub fn face_at(host: &ModelWall, p: V2) -> &'static str {
    if cross(unit(sub(host.base.b, host.base.a)), sub(p, host.base.a)) < 0.0 { "right" } else { "left" }
}
/// `hostedOf(walls, guids)`: the walls hosted, however deep, on the walls of `guids` (not those themselves)
pub fn hosted_of(walls: &[ModelWall], guids: &[String]) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for g in guids {
        if !all.contains(g) {
            all.push(g.clone());
        }
    }
    let mut grew = true;
    while grew {
        grew = false;
        for x in walls {
            if let Some(t) = &x.host_tie
                && all.contains(&t.host)
                && !all.contains(&x.base.guid)
            {
                all.push(x.base.guid.clone());
                grew = true;
            }
        }
    }
    all.into_iter().filter(|g| !guids.contains(g)).collect()
}
