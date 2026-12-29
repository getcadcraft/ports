//! boxlid-caps.js (0.17.0), `capSolids`: the screw cap or bayonet cap and the neck it fits on, in the box's frame (axis z through the origin, base on
//! z = 0). The sizes are `boxlid_parts::cap_dims`.

use crate::boxlid_parts::{cap_dims, screw_corners};
use crate::boxlid_screw_mesh::{bolt_solid, grip_outline};
use crate::hw_lib::{P2, extrude};
use crate::js;
use crate::jv;
use cc_manifold::{CrossSection, FillRule, Manifold, Retain};
use serde_json::Value;

const BEAD: f64 = 0.8;
const MOUTH: f64 = 0.5;
const PI: f64 = std::f64::consts::PI;

/// What `capSolids` returns: the box with the neck, the cap turned over to print (plate on z = 0, centred on the origin), and how far the neck stands out.
pub struct Caps {
    pub box_: Manifold,
    pub lid: Manifold,
    pub past: f64,
}

/// `capSolids(M, T, f, box, { res })`; `box` takes the already hollow box. A refusal is `Err(message key)`.
pub fn cap_solids(f: &Value, box_: &Manifold, res: f64) -> Result<Caps, String> {
    let _keep = Retain::new();
    let d = cap_dims(f).map_err(|p| p.key.to_string())?;
    let n = |k: &str| jv::n(&d, k);
    let (r, h_, w, c) = (n("R"), n("H"), n("w"), n("c"));
    let cyl = |r0: f64, r1: f64, z0: f64, z1: f64| Manifold::cylinder(z1 - z0, r0, r1, res as i32, false).translate([0.0, 0.0, z0]);
    let tube = |ri: f64, ro: f64, z0: f64, z1: f64| cyl(ro, ro, z0, z1).subtract(&cyl(ri, ri, z0 - 1.0, z1 + 1.0));
    let sector = |r0: f64, r1: f64, a0: f64, a1: f64, z0: f64, z1: f64| -> Manifold {
        let cnt = js::max(2.0, ((a1 - a0) / (2.0 * PI) * res).ceil()) as usize;
        let mut p: Vec<P2> = Vec::new();
        for i in 0..=cnt {
            let a = a0 + (a1 - a0) * i as f64 / cnt as f64;
            p.push([r1 * js::cos(a), r1 * js::sin(a)]);
        }
        for i in (0..=cnt).rev() {
            let a = a0 + (a1 - a0) * i as f64 / cnt as f64;
            p.push([r0 * js::cos(a), r0 * js::sin(a)]);
        }
        extrude(&CrossSection::new(&[p], FillRule::Positive), z1 - z0).translate([0.0, 0.0, z0])
    };
    let root = r - js::min(0.3, w / 2.0);
    let mut box_m = box_.clone();
    let outline = CrossSection::circle(n("Ro"), res as i32);
    let (skirt_bottom, pitch, depth) = (n("skirtBottom"), n("pitch"), n("depth"));
    let mut cap = extrude(&grip_outline(&outline, f, n("keep"))?, n("zone") + n("T")).translate([0.0, 0.0, skirt_bottom]);
    if jv::s(f, "style") == "screwcap" {
        let lp = n("zone") - MOUTH;
        let (z0, h) = (h_ - lp - pitch, lp + 2.0 * pitch);
        let bolt = |minor: f64| bolt_solid(&screw_corners(pitch, depth, minor), h, "right", res).translate([0.0, 0.0, z0]);
        let (top, a) = (r + depth + 0.05, h_ - lp);
        let ch = top - r;
        let band = Manifold::union(&[cyl(r, top, a, a + ch), cyl(top, top, a + ch, h_ - ch), cyl(top, r, h_ - ch, h_)]).subtract(&cyl(
            root,
            root,
            a - 1.0,
            h_ + 1.0,
        ));
        box_m = Manifold::union(&[box_m, bolt(r).intersect(&band)]);
        let socket = bolt(r + c).intersect(&cyl(r + c + depth + 1.0, r + c + depth + 1.0, skirt_bottom - 0.02, h_));
        let mouth = cyl(r + c + depth + 0.02, r + c, skirt_bottom - 0.02, skirt_bottom + depth);
        cap = cap.subtract(&Manifold::union(&[socket, mouth]));
    } else {
        let (lug_h, lug_d, alpha, lugs_n) = (n("lugH"), n("lugD"), n("alpha"), n("lugs"));
        let top = h_ - lug_h;
        let da = alpha + c / r;
        let mut lugs: Vec<Manifold> = Vec::new();
        let mut cuts: Vec<Manifold> = vec![cyl(r + c, r + c, skirt_bottom - 1.0, h_)];
        for i in 0..lugs_n as usize {
            let a = 2.0 * PI * i as f64 / lugs_n;
            let entry = a - PI / 2.0;
            lugs.push(sector(root, r + lug_d, a - alpha, a + alpha, top - lug_h, top));
            cuts.push(sector(r, r + lug_d + c, entry - da, entry + da, skirt_bottom - 1.0, top + c));
            cuts.push(sector(r, r + lug_d + c, entry - da, a + da, top - lug_h - c, top + c));
        }
        let mut all = vec![box_m];
        all.extend(lugs);
        box_m = Manifold::union(&all);
        cap = cap.subtract(&Manifold::union(&cuts));
    }
    let tether = d.get("tether").filter(|q| jv::truthy(Some(q))).cloned();
    if let Some(q) = &tether {
        let (bead_top, tn) = (jv::n(q, "beadTop"), |k: &str| jv::n(q, k));
        let _ = tn;
        let ring = Manifold::union(&[
            cyl(r, r + BEAD, bead_top - 2.0 * BEAD - 0.4, bead_top - BEAD - 0.4),
            cyl(r + BEAD, r + BEAD, bead_top - BEAD - 0.4, bead_top - BEAD),
            cyl(r + BEAD, r, bead_top - BEAD, bead_top),
        ])
        .subtract(&cyl(root, root, bead_top - 2.0 * BEAD - 1.0, bead_top + 1.0));
        box_m = Manifold::union(&[box_m, ring]);
    }
    let mut lid = cap.rotate(180.0, 0.0, 0.0).translate([0.0, 0.0, h_ + n("T")]);
    if let Some(q) = &tether {
        let (qlen, qri, qro, qw, qt) = (jv::n(q, "len"), jv::n(q, "ri"), jv::n(q, "ro"), jv::n(q, "w"), jv::n(q, "t"));
        let (xr, x0) = (n("Ro") + qlen + qro, n("keep") + 0.2);
        let strip = Manifold::cube([xr - (qri + qro) / 2.0 - x0, qw, qt], false).translate([x0, -qw / 2.0, 0.0]);
        let ring = tube(qri, qro, 0.0, qt).translate([xr, 0.0, 0.0]);
        lid = Manifold::union(&[lid, strip, ring]);
    }
    box_m.num_tri();
    lid.num_tri();
    Ok(Caps { box_: box_m, lid, past: n("out") })
}
