//! print-repair.js — `rotKey` and `joinOverlaps` (repair beyond flat holes, 0.7 LC.21 item 5). `rot_key` names a triangle
//! up to rotation (so the same triangle twice, or back to back, can be told apart). `join_overlaps` is the fix for
//! separate pieces that overlap: the union of every closed piece through Manifold.

use cc_m3d::vec::P3;

use crate::print3d::Mesh;
use crate::print_solid::{BoolError, boolean_tris};

/// `rotKey(a, b, c)`: the corner indices in the rotation that starts at the smallest ("a,b,c").
pub fn rot_key(a: u32, b: u32, c: u32) -> String {
    if a < b && a < c {
        format!("{a},{b},{c}")
    } else if b < c {
        format!("{b},{c},{a}")
    } else {
        format!("{c},{a},{b}")
    }
}

/// `joinOverlaps(MF, mesh)`: triangles of the union of every closed piece (pieces = triangles joined by edges); `Err(Open)`
/// when a piece is not closed.
pub fn join_overlaps(mesh: &Mesh) -> Result<Vec<[P3; 3]>, BoolError> {
    let p = &mesh.positions;
    let pt = |v: u32| {
        let o = (v as usize) * 3;
        [p.get(o).copied().unwrap_or(f64::NAN), p.get(o + 1).copied().unwrap_or(f64::NAN), p.get(o + 2).copied().unwrap_or(f64::NAN)]
    };
    let tris: Vec<[u32; 3]> = mesh.indices.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    let mut parent: Vec<usize> = (0..tris.len()).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut by_edge: std::collections::HashMap<(u32, u32), usize> = std::collections::HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let key = if a < b { (a, b) } else { (b, a) };
            match by_edge.get(&key) {
                None => {
                    by_edge.insert(key, i);
                }
                Some(&o) => {
                    let (ra, rb) = (find(&mut parent, o), find(&mut parent, i));
                    if ra != rb {
                        parent[ra] = rb;
                    }
                }
            }
        }
    }
    let mut index: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let mut groups: Vec<Vec<[P3; 3]>> = Vec::new();
    for (i, t) in tris.iter().enumerate() {
        let r = find(&mut parent, i);
        let gi = *index.entry(r).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[gi].push([pt(t[0]), pt(t[1]), pt(t[2])]);
    }
    boolean_tris(&groups, &[], "union")
}
