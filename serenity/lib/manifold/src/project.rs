// Copyright 2021 The Manifold Authors; Rust port 2026 CadCraft.
// Licensed under the Apache License, Version 2.0 (the "License"); you may not use this file except in compliance with
// the License. You may obtain a copy of the License at http://www.apache.org/licenses/LICENSE-2.0
// Unless required by applicable law or agreed to in writing, software distributed under the License is distributed on
// an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied. See the License for the
// specific language governing permissions and limitations under the License.
//
//! `Manifold::Project` (face_op.cpp `Impl::Project`), wrapped as `new CrossSection(polygons, 'Positive')` as manifold-3d's
//! JavaScript does: the outline of the solid seen from above, onto the X-Y plane.
//!
//! The silhouette edges ("cusps") are the half-edges whose own triangle faces up (normal z >= 0) and whose partner's
//! triangle faces down (z < 0). Each runs from its start vertex to its end vertex, counter-clockwise round the outside as
//! seen from above, so the contours, followed edge to edge, fill with the Positive rule. Where a vertex has several
//! cusps the first of them (lowest half-edge index) is taken.

use std::collections::BTreeMap;

use crate::cross_section::{CrossSection, FillRule};
use crate::csg::Manifold;
use crate::imp::Impl;
use crate::util::{Fault, Get, R};

/// `Impl::Project`: the closed contours of the silhouette, in the X-Y plane.
fn project_polys(imp: &Impl) -> R<Vec<Vec<[f64; 2]>>> {
    let nedge = imp.halfedge.len();
    // the cusps, by start vertex, in half-edge order
    let mut by_start: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
    for e in 0..nedge {
        let edge = i32::try_from(e).map_err(|_| Fault::Index)?;
        let pair = imp.halfedge.pair(edge)?;
        if pair < 0 {
            continue;
        }
        let up = imp.face_normal.at(edge / 3)?.z >= 0.0;
        let down = imp.face_normal.at(pair / 3)?.z < 0.0;
        if up && down {
            by_start.entry(imp.halfedge.start(edge)?).or_default().push(edge);
        }
    }
    let mut polys: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut guard = 0usize;
    while let Some((&first, _)) = by_start.iter().find(|(_, v)| !v.is_empty()) {
        let mut poly: Vec<[f64; 2]> = Vec::new();
        let mut v = first;
        loop {
            guard = guard.saturating_add(1);
            if guard > nedge.saturating_add(1) {
                return Err(Fault::Index);
            }
            let Some(list) = by_start.get_mut(&v) else { break };
            if list.is_empty() {
                break;
            }
            let edge = list.remove(0);
            let p = imp.vert_pos.at(imp.halfedge.start(edge)?)?;
            poly.push([p.x, p.y]);
            v = imp.halfedge.end(edge)?;
            if v == first {
                break;
            }
        }
        polys.push(poly);
    }
    Ok(polys)
}

impl Manifold {
    /// `Project()` as manifold-3d's JavaScript returns it: the outline of this solid seen from above, as a `CrossSection` with the
    /// Positive fill rule.
    pub fn project(&self) -> CrossSection {
        let imp = self.leaf_impl();
        let polys = project_polys(&imp).unwrap_or_default();
        CrossSection::new(&polys, FillRule::Positive)
    }
}
