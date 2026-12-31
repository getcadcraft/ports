//! pipes.js (0.17.0): a typed slope or length for one pipe — [`set_pipe_slope`] (the upper invert and the length stay, the lower
//! invert moves) and [`set_pipe_length`] (the lower structure moves along the pipe's own line, the slope stays) — with their
//! helpers [`pipe_ends`] and [`off_seg`], and the default diameters ([`default_pipe_dia`], [`default_struct_dia`]).

use crate::js::JsHypot;
use crate::js::{max, min};
use crate::pipes::{Network, Pipe, Structure, per_unit};

/// `defaultPipeDia(units)`: 300 mm or 12 in.
pub fn default_pipe_dia(units: &str) -> f64 {
    if units == "m" { 300.0 } else { 12.0 }
}
/// `defaultStructDia(units)`: 1200 mm or 48 in.
pub fn default_struct_dia(units: &str) -> f64 {
    if units == "m" { 1200.0 } else { 48.0 }
}

/// The two ends of a pipe: indexes of the pipe and its two structures, and the plan length.
#[derive(Clone, Copy, Debug)]
pub struct Ends {
    pub p: usize,
    pub a: usize,
    pub b: usize,
    pub len: f64,
}
/// `pipeEnds(net, pipeId)`: `None` when the pipe or either structure is missing, or both ends are one structure.
pub fn pipe_ends(net: &Network, pipe_id: &str) -> Option<Ends> {
    let p = net.pipes.iter().position(|q| q.id == pipe_id)?;
    let a = net.structures.iter().position(|s| s.id == net.pipes[p].from)?;
    let b = net.structures.iter().position(|s| s.id == net.pipes[p].to)?;
    if a == b {
        return None;
    }
    let (sa, sb) = (&net.structures[a], &net.structures[b]);
    Some(Ends { p, a, b, len: (sb.x - sa.x).hypot2(sb.y - sa.y) })
}

/// What the two setters give: the new network (`None` when refused), the problem (`pipe`, `noinv`, `slope`, `length`, `crosses`) and
/// the structure in the way.
#[derive(Clone, Debug)]
pub struct Edit {
    pub net: Option<Network>,
    pub problem: Option<&'static str>,
    pub other: Option<Structure>,
}
fn refused(problem: &'static str) -> Edit {
    Edit { net: None, problem: Some(problem), other: None }
}

/// `setPipeSlope(net, pipeId, percent)`: the pipe at `percent` slope: the upper invert and the length stay, the lower invert moves (a
/// negative slope runs uphill and is listed by `analyzeNetwork`).
pub fn set_pipe_slope(net: &Network, pipe_id: &str, percent: f64) -> Edit {
    let Some(e) = pipe_ends(net, pipe_id) else { return refused("pipe") };
    let Some(inv_up) = net.pipes[e.p].inv_up.filter(|v| v.is_finite()) else { return refused("noinv") };
    if !percent.is_finite() || percent.abs() > 1000.0 {
        return refused("slope");
    }
    let inv_dn = inv_up - (percent / 100.0) * e.len;
    let mut n = net.clone();
    n.pipes[e.p] = Pipe { inv_dn: Some(inv_dn), ..net.pipes[e.p].clone() };
    Edit { net: Some(n), problem: None, other: None }
}

/// `offSeg(x, y, a, b)`: the distance from (x, y) to the segment a–b.
pub fn off_seg(x: f64, y: f64, a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx * dx + dy * dy;
    let u = if l != 0.0 && !l.is_nan() { max(0.0, min(1.0, ((x - a.0) * dx + (y - a.1) * dy) / l)) } else { 0.0 };
    (x - a.0 - dx * u).hypot2(y - a.1 - dy * u)
}

/// `setPipeLength(net, pipeId, length, units)`: the pipe `length` long: the lower structure moves along the pipe's own line (its other
/// pipes follow it) and the pipe keeps its slope (the lower invert moves). Refused (`crosses`, with `other`) when the new stretch of
/// the line runs into another structure.
pub fn set_pipe_length(net: &Network, pipe_id: &str, length: f64, units: &str) -> Edit {
    let Some(e) = pipe_ends(net, pipe_id).filter(|e| e.len > 1e-9) else { return refused("pipe") };
    if !length.is_finite() || !(length > 1e-6) || length > 1e7 {
        return refused("length");
    }
    let per = per_unit(if units == "m" { "m" } else { "ft" });
    let rad = |s: &Structure| {
        let d = if s.dia == 0.0 || s.dia.is_nan() { 0.0 } else { s.dia };
        d / per / 2.0
    };
    let (sa, sb) = (&net.structures[e.a], &net.structures[e.b]);
    let to = (sa.x + ((sb.x - sa.x) * length) / e.len, sa.y + ((sb.y - sa.y) * length) / e.len);
    let hit = net.structures.iter().enumerate().find(|(i, s)| {
        if *i == e.a || *i == e.b {
            return false;
        }
        let reach = rad(s) + rad(sb);
        (off_seg(s.x, s.y, (sb.x, sb.y), to) < reach && (s.x - sb.x).hypot2(s.y - sb.y) >= reach)
            || (off_seg(s.x, s.y, (sa.x, sa.y), to) < rad(s) && off_seg(s.x, s.y, (sa.x, sa.y), (sb.x, sb.y)) >= rad(s))
    });
    if let Some((_, s)) = hit {
        return Edit { net: None, problem: Some("crosses"), other: Some(s.clone()) };
    }
    if (to.0 - sa.x).hypot2(to.1 - sa.y) < rad(sa) + rad(sb) && length < e.len {
        return Edit { net: None, problem: Some("crosses"), other: Some(sa.clone()) };
    }
    let p = &net.pipes[e.p];
    let inv_dn = match (p.inv_up.filter(|v| v.is_finite()), p.inv_dn.filter(|v| v.is_finite())) {
        (Some(up), Some(dn)) => Some(up - ((up - dn) / e.len) * length),
        _ => p.inv_dn,
    };
    let mut n = net.clone();
    n.structures[e.b] = Structure { x: to.0, y: to.1, ..net.structures[e.b].clone() };
    n.pipes[e.p] = Pipe { inv_dn, ..p.clone() };
    Edit { net: Some(n), problem: None, other: None }
}
