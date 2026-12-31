//! ifc-prism.js `faceReader` (0.17.0, FX.1358) — a faceted body (`IfcFacetedBrep`, `IfcPolygonalFaceSet`) read into faces, each an outer loop and its
//! inner loops, of points `[x, y, z]` in the file's units; `None` for anything else, for a body of more than 4100 faces and for a body with a face that is not
//! a loop of at least three finite points. Triangulated meshes are not read.
//!
//! The JS is handed `line`, `ref`, `val` and `clsName` by the importer; here the entity access is the file's own ([`IfcFile::ty`], [`IfcFile::attr`]).

use crate::model::{Id, IfcFile};
use crate::value::Value;

/// The most faces of a body read as a candidate plate.
pub const MAX_FACES: usize = 4100;

/// Faces of a body: each `[outer, …inner]`, a loop a list of points.
pub type Faces = Vec<Vec<Vec<[f64; 3]>>>;

/// `Number(val(v))`: a number, a measure's number (`IFCLENGTHMEASURE(1.5)`); `$` is 0 (`Number(null)`); anything else NaN.
fn num(v: &Value) -> f64 {
    match v {
        Value::Num(n) => *n,
        Value::Typed(t) => num(&t.1),
        Value::Null => 0.0,
        _ => f64::NAN,
    }
}

/// `line(ref(v))`'s id.
fn id_of(v: &Value) -> Option<Id> {
    match v {
        Value::Ref(n) => Some(*n),
        _ => None,
    }
}

fn list(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_list).unwrap_or(&[])
}

fn attr<'a>(f: &'a IfcFile<'_>, id: Id, name: &str) -> Option<&'a Value> {
    f.attr(id, name).ok().flatten()
}

/// `faceReader({line, ref, val, clsName})(item)`: the faces of the body at line `item`, or `None`.
pub fn read_faces(f: &IfcFile<'_>, item: Id) -> Option<Faces> {
    let ty = f.ty(item)?;
    let mut faces: Faces = Vec::new();
    match ty {
        "IFCFACETEDBREP" => {
            let shell = attr(f, item, "Outer").and_then(id_of);
            let cfs = shell.map_or(&[][..], |s| list(attr(f, s, "CfsFaces")));
            if cfs.len() > MAX_FACES {
                return None;
            }
            for face in cfs {
                let mut loops: Vec<Vec<[f64; 3]>> = Vec::new();
                let fid = id_of(face);
                for bound_ref in fid.map_or(&[][..], |i| list(attr(f, i, "Bounds"))) {
                    let bound = id_of(bound_ref);
                    let poly = bound.and_then(|b| attr(f, b, "Bound")).and_then(id_of);
                    // `!poly?.Polygon`: no loop (or an empty list: the JS array is truthy, so an empty polygon goes on and fails the size check)
                    let pl = poly.filter(|&p| f.has(p))?;
                    let Some(Value::List(points)) = attr(f, pl, "Polygon") else { return None };
                    let pts: Vec<[f64; 3]> = points
                        .iter()
                        .map(|p| {
                            let q: Vec<f64> = id_of(p).map_or(Vec::new(), |i| list(attr(f, i, "Coordinates")).iter().map(num).collect());
                            [
                                q.first().copied().unwrap_or(f64::NAN),
                                q.get(1).copied().unwrap_or(f64::NAN),
                                q.get(2).copied().unwrap_or(f64::NAN),
                            ]
                        })
                        .collect();
                    if bound.and_then(|b| f.ty(b)) == Some("IFCFACEOUTERBOUND") {
                        loops.insert(0, pts);
                    } else {
                        loops.push(pts);
                    }
                }
                faces.push(loops);
            }
        }
        "IFCPOLYGONALFACESET" => {
            let cl = attr(f, item, "Coordinates").and_then(id_of);
            let pts: Vec<Vec<f64>> =
                cl.map_or(Vec::new(), |c| list(attr(f, c, "CoordList")).iter().map(|p| list(Some(p)).iter().map(num).collect()).collect());
            let map: Option<Vec<f64>> = attr(f, item, "PnIndex").and_then(Value::as_list).map(|l| l.iter().map(num).collect());
            // `pts[(map ? map[num(i) - 1] : num(i)) - 1]`: an index that is not a whole number inside the list gives undefined
            let at = |i: &Value| -> Option<[f64; 3]> {
                let k = num(i);
                let k = match &map {
                    Some(m) => *m.get(index_of(k)?)?,
                    None => k,
                };
                let p = pts.get(index_of(k)?)?;
                Some([p.first().copied()?, p.get(1).copied()?, p.get(2).copied()?])
            };
            let fs = list(attr(f, item, "Faces"));
            if fs.len() > MAX_FACES {
                return None;
            }
            for fr in fs {
                let fid = id_of(fr).filter(|&i| f.has(i))?;
                let Some(Value::List(ci)) = attr(f, fid, "CoordIndex") else { return None };
                let mut loops: Vec<Vec<[f64; 3]>> = Vec::new();
                // an index that gives no point is `undefined` in the JS: the face is turned down below
                let loop_of = |l: &[Value]| -> Option<Vec<[f64; 3]>> { l.iter().map(&at).collect() };
                loops.push(loop_of(ci)?);
                for inner in list(attr(f, fid, "InnerCoordIndices")) {
                    loops.push(loop_of(list(Some(inner)))?);
                }
                faces.push(loops);
            }
        }
        _ => return None,
    }
    faces
        .iter()
        .all(|fc| !fc.is_empty() && fc.iter().all(|l| l.len() >= 3 && l.iter().all(|p| p.iter().all(|c| c.is_finite()))))
        .then_some(faces)
}

/// `x - 1` as an array index: a whole number from 1 (JS `a[1.5]` and `a[-1]` are undefined).
fn index_of(k: f64) -> Option<usize> {
    let i = k - 1.0;
    if i.fract() == 0.0 { crate::util::f64_index(i, usize::MAX) } else { None }
}
