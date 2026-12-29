//! skp/legacy.js of 0.17.0 (MW.1539, dimensions and texts): the parts of its annotation reader that need no walked archive: a point moved by a placement
//! (`move`), a point inside a flat polygon with holes (`insidePoint`), the middle of a text record (`textAnchor`).

use crate::legacy::newell;
use crate::model::P3;
use crate::util::{Reader, ok_num};

/// `move(m, p)`: a point moved by a 4×4 matrix (column-major, as a placement keeps it).
pub fn move_pt(m: &[f64; 16], p: P3) -> P3 {
    let [x, y, z] = p;
    let at = |i: usize| {
        let c = |k: usize| m.get(k.saturating_mul(4).saturating_add(i)).copied().unwrap_or(f64::NAN);
        c(0) * x + c(1) * y + c(2) * z + c(3)
    };
    [at(0), at(1), at(2)]
}

/// `insidePoint(loops)`: a point inside a flat polygon with holes, level with the outer loop's middle (the middle of the widest stretch inside); None when
/// the level crosses no edge.
pub fn inside_point(loops: &[Vec<P3>]) -> Option<P3> {
    let outer = loops.first()?;
    let n = newell(outer).map(f64::abs);
    let max = n.iter().copied().fold(f64::NEG_INFINITY, |a, b| if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) });
    let drop = n.iter().position(|v| *v == max);
    let rest: Vec<usize> = (0..3).filter(|i| Some(*i) != drop).collect();
    let (u, w) = (*rest.first()?, *rest.get(1)?);
    let at = |p: &P3, k: usize| p.get(k).copied().unwrap_or(f64::NAN);
    let lo = outer.iter().map(|p| at(p, w)).fold(f64::INFINITY, f64::min);
    let hi = outer.iter().map(|p| at(p, w)).fold(f64::NEG_INFINITY, f64::max);
    let level = lo + (hi - lo) * 0.5000123;
    let mut hits: Vec<P3> = Vec::new();
    for l in loops {
        for (i, a) in l.iter().enumerate() {
            let b = l.get(i.saturating_add(1).checked_rem(l.len())?)?;
            if (at(a, w) > level) == (at(b, w) > level) {
                continue;
            }
            let t = (level - at(a, w)) / (at(b, w) - at(a, w));
            hits.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]);
        }
    }
    hits.sort_by(|a, b| (at(a, u) - at(b, u)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    let (mut best, mut wide) = (None, 0.0);
    for [a, b] in hits.as_chunks::<2>().0 {
        let span = at(b, u) - at(a, u);
        if span > wide {
            wide = span;
            best = Some([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0]);
        }
    }
    best
}

/// What `textAnchor` finds: a connection (the leader's tip: how it is held, its point), what it is held to and the leader vector (tip → words).
#[derive(Clone, Debug, PartialEq)]
pub struct TextAnchor {
    pub kind: u32,
    pub ok: bool,
    pub p: P3,
    pub r#ref: Option<u32>,
    pub lead: P3,
}
fn f64s(r: &mut Reader<'_>) -> Option<P3> {
    Some([r.f64().ok()?, r.f64().ok()?, r.f64().ok()?])
}
/// `textAnchor(r, end)`: the middle of a text record: four u32 of zero, a connection (the leader's tip), [ref][u32 n1][u32 n2], two bytes, the leader
/// vector (tip → words), the view direction, then the closing 15 bytes. None when it does not fit exactly (a text on a path through groups, or a layout
/// we have not seen). Never moves the reader: it looks at bytes `[r.pos, end)`.
pub fn text_anchor(r: &Reader<'_>, end: usize) -> Option<TextAnchor> {
    let mut s = Reader { b: r.b, pos: r.pos, end: end.min(r.b.len()) };
    let size = end.checked_sub(r.pos)?;
    if size != 123 && size != 127 {
        return None; // a 6-byte reference is 4 longer
    }
    for _ in 0..4 {
        if s.u32().ok()? != 0 {
            return None;
        }
    }
    let (kind, four) = (s.u32().ok()?, s.u32().ok()?);
    let p = f64s(&mut s)?;
    let t = s.u16().ok()?;
    let rf = match t {
        0 => None,
        0x7fff => Some(s.u32().ok()?),
        t => Some(u32::from(t)),
    };
    if s.u32().ok()? != 0 || s.u32().ok()? != 0 {
        return None;
    }
    s.skip(2).ok()?;
    let lead = f64s(&mut s)?;
    let view = f64s(&mut s)?;
    if s.left() != 15 || four != 4 || !lead.iter().all(|v| ok_num(*v)) || !view.iter().all(|v| ok_num(*v)) {
        return None;
    }
    Some(TextAnchor { kind, ok: four == 4, p, r#ref: rf, lead })
}
