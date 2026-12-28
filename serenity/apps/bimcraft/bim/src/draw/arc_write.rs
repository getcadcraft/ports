//! model-arcs.js, the IFC half (`arcAxisCurve`, `profileCurve`) and head-body.js (`headBody`): the Axis of a curved wall as an
//! IfcTrimmedCurve on an IfcCircle in the wall's axes; a closed profile curve whose points may carry a bulge (IFC4 IfcIndexedPolyCurve with
//! IfcLineIndex / IfcArcIndex segments, IFC2X3 an IfcPolyline of chords); and the solid of an opening with a shaped head or a drawn outline,
//! pushed through the wall `deep` to each side. (The arc geometry itself is `wall_outlines.rs`.)

use cc_io_ifc::model::Id;

use crate::api::{JsErr, R};
use crate::draw::m::V2;
use crate::draw::opening_heads::{RawHead, head_path};
use crate::draw::wall_outlines::{ARC_STEP, arc_mid, arc_of, flat_poly, wall_axes};
use crate::draw::writer::{W, round6};
use crate::wapi::{JV, P};

/// `arcAxisCurve(w, wall)`: the Axis of a curved wall (a straight wall has no arc: the JS throws reading `C` of null).
pub fn arc_axis_curve(w: &mut W<'_>, a: V2, b: V2, bulge: f64) -> R<Id> {
    let k = arc_of(a, b, bulge).ok_or_else(|| JsErr("Cannot read properties of null (reading 'C')".into()))?;
    let (_, to_local, _) = wall_axes(a, b);
    let c = to_local(k.c);
    let p = w.point2mm(c[0], c[1])?;
    let pos = w.make("IFCAXIS2PLACEMENT2D", vec![JV::H(p), JV::Null])?;
    let r = round6(w.u(k.r));
    let circle = w.make("IFCCIRCLE", vec![JV::H(pos), JV::Num(r)])?;
    let s = w.point2mm(0.0, 0.0)?;
    let e = w.point2mm(k.chord, 0.0)?;
    w.make("IFCTRIMMEDCURVE", vec![JV::H(circle), JV::L(vec![JV::H(s)]), JV::L(vec![JV::H(e)]), JV::Bool(k.sg > 0.0), JV::s("CARTESIAN")])
}

fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

/// `profileCurve(w, pts)`: a closed profile curve whose points (mm) may carry a bulge (`[x, y, bulge]`, 0 = none).
pub fn profile_curve(w: &mut W<'_>, pts: &[[f64; 3]]) -> R<Id> {
    if !pts.iter().any(|p| truthy(p[2])) || !w.v4 {
        return w.polyline2(&flat_poly(pts, ARC_STEP), true);
    }
    let mut list: Vec<JV> = Vec::new();
    let mut segs: Vec<JV> = Vec::new();
    let add = |w: &W<'_>, list: &mut Vec<JV>, x: f64, y: f64| -> usize {
        list.push(JV::L(vec![JV::Num(round6(w.u(x))), JV::Num(round6(w.u(y)))]));
        list.len()
    };
    let first = add(w, &mut list, pts[0][0], pts[0][1]);
    for (i, p) in pts.iter().enumerate() {
        let q = pts[(i + 1) % pts.len()];
        let i0 = if i == 0 { first } else { list.len() };
        let last = i == pts.len() - 1;
        let nums = |v: &[usize]| P::Arr(v.iter().map(|x| P::Num(*x as f64)).collect());
        if !truthy(p[2]) {
            let i1 = if last { first } else { add(w, &mut list, q[0], q[1]) };
            segs.push(w.t("IFCLINEINDEX", nums(&[i0, i1])));
            continue;
        }
        let m = arc_mid([p[0], p[1]], [q[0], q[1]], p[2]);
        let im = add(w, &mut list, m[0], m[1]);
        let i1 = if last { first } else { add(w, &mut list, q[0], q[1]) };
        segs.push(w.t("IFCARCINDEX", nums(&[i0, im, i1])));
    }
    let pl = w.make("IFCCARTESIANPOINTLIST2D", vec![JV::L(list)])?;
    w.make("IFCINDEXEDPOLYCURVE", vec![JV::H(pl), JV::L(segs), JV::Bool(false)])
}

/// `headBody(w, head, width, height, deep)`: the solid of an opening with a shaped head or a drawn outline: its outline in the wall's
/// face plane (arcs kept as arcs), pushed through the wall `deep` to each side.
pub fn head_body(w: &mut W<'_>, head: Option<&RawHead>, width: f64, height: f64, deep: f64) -> R<Id> {
    let curve = profile_curve(w, &head_path(head, width, height))?;
    let prof = w.make("IFCARBITRARYCLOSEDPROFILEDEF", vec![JV::s("AREA"), JV::Null, JV::H(curve)])?;
    let frame = w.axis_frame([0.0, deep, 0.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0])?;
    w.extrude_at(prof, frame, 2.0 * deep, [0.0, 0.0, 1.0])
}
