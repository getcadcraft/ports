//! boxlid-screw.js (0.17.0), the solids: the screw-in lid's plug and socket (the helical solid of threads.js, `boltSolid`) and the plate outline with its grip
//! (plain, knurl, flats or finger notches). The sizes are in `boxlid_parts::screw_dims` and `notch_dims`.

use crate::boxlid_parts::{notch_dims, screw_corners};
use crate::hw_lib::P2;
use crate::js;
use crate::jv;
use crate::threads::bolt_section;
use cc_manifold::{CrossSection, FillRule, Manifold, OpType, Retain};
use serde_json::Value;

const OVERLAP: f64 = 0.3;
const PI: f64 = std::f64::consts::PI;

/// threads.js `boltSolid(M, T, corners, h, { hand, segments })`: a helical solid (the right-hand one, or its mirror image).
pub fn bolt_solid(corners: &[P2], h: f64, hand: &str, segments: f64) -> Manifold {
    let lead = corners.last().map_or(f64::NAN, |c| c[0]);
    let poly = bolt_section(corners, "right", segments);
    let cs = CrossSection::new(&[poly], FillRule::Positive);
    let turns = h / lead;
    let slices = js::max(1.0, (turns * js::max(24.0, segments)).ceil());
    let right = Manifold::extrude(&cs.to_polygons(), h, (slices - 1.0) as i32, 360.0 * turns, [1.0, 1.0]);
    if hand == "left" { right.mirror([0.0, 1.0, 0.0]) } else { right }
}

fn pair(d: &Value, k: &str) -> [f64; 2] {
    let a = jv::arr(d.get(k));
    [a.first().and_then(Value::as_f64).unwrap_or(f64::NAN), a.get(1).and_then(Value::as_f64).unwrap_or(f64::NAN)]
}
fn cyl(r0: f64, r1: f64, z0: f64, z1: f64, res: f64) -> Manifold {
    Manifold::cylinder(z1 - z0, r0, r1, res as i32, false).translate([0.0, 0.0, z0])
}

/// `screwPlug(M, T, d, { z0, res, ext })`: a threaded cylinder of length `lp` from z = z0 up (axis z, centred on the origin), tip chamfered at 45 degrees.
pub fn screw_plug(d: &Value, z0: f64, res: f64, ext: f64) -> Manifold {
    let _keep = Retain::new();
    let (pitch, depth, lp) = (jv::n(d, "pitch"), jv::n(d, "depth"), jv::n(d, "lp"));
    let r_plug = pair(d, "rPlug");
    let corners = screw_corners(pitch, depth, r_plug[0]);
    let bolt = bolt_solid(&corners, lp + ext, "right", res).translate([0.0, 0.0, z0 - ext]);
    let (r_maj, top) = (r_plug[1] + 0.05, z0 + lp);
    let ch = r_maj - r_plug[0];
    let keep = Manifold::union(&[cyl(r_maj, r_maj, z0 - ext, top - ch + 1e-3, res), cyl(r_maj, r_plug[0], top - ch, top - ch + ch, res)]);
    let m = bolt.intersect(&keep);
    m.num_tri(); // built while the handles are held, as the JS builds it
    m
}

/// The socket's material: the cavity to take from a box (`cut`, grooves into the wall), or the collar to add inside the opening (`add`).
pub struct Socket {
    pub cut: Option<Manifold>,
    pub add: Option<Manifold>,
}

/// `screwSocket(M, T, d, { res })`, in the frame where the rim is z = 0 and the thread goes down to z = -zone.
pub fn screw_socket(d: &Value, res: f64) -> Socket {
    // the JS keeps every solid alive until the feature is built, which decides how a chain of booleans is folded (see `cc_manifold::Retain`)
    let _keep = Retain::new();
    let (pitch, depth, zone, ro) = (jv::n(d, "pitch"), jv::n(d, "depth"), jv::n(d, "zone"), jv::n(d, "ro"));
    let r_sock = pair(d, "rSock");
    let corners = screw_corners(pitch, depth, r_sock[0]);
    let (ext, h) = (0.5, zone + 0.5);
    let bolt = bolt_solid(&corners, h, "right", res).translate([0.0, 0.0, -zone]);
    let (ch, r_maj) = (depth, r_sock[1]);
    let cone = Manifold::cylinder(ch + ext, r_sock[0], r_maj + ext, res as i32, false).translate([0.0, 0.0, -ch]);
    if jv::s(d, "where") == "wall" {
        let cut = Manifold::union(&[bolt, cone]);
        cut.num_tri();
        return Socket { cut: Some(cut), add: None };
    }
    let ring = cyl(ro + OVERLAP, ro + OVERLAP, -zone, -zone + h, res);
    let collar = ring.subtract(&bolt).subtract(&cone);
    let bx = Manifold::cube([4.0 * ro + 4.0, 4.0 * ro + 4.0, zone], true).translate([0.0, 0.0, -zone / 2.0]);
    let add = collar.intersect(&bx);
    add.num_tri();
    Socket { cut: None, add: Some(add) }
}

/// The ray from (0, 0) at angle `a` meets the outline polygon where?
fn ray_hit(poly: &[P2], a: f64) -> P2 {
    let (dx, dy) = (js::cos(a), js::sin(a));
    let mut best = f64::INFINITY;
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let (ex, ey) = (q[0] - p[0], q[1] - p[1]);
        let den = dx * ey - dy * ex;
        if js::abs(den) < 1e-12 {
            continue;
        }
        let s = (p[0] * dy - p[1] * dx) / den;
        let t = (p[0] * ey - p[1] * ex) / den;
        if s >= -1e-9 && s <= 1.0 + 1e-9 && t > 0.0 && t < best {
            best = t;
        }
    }
    if best.is_finite() { [dx * best, dy * best] } else { [0.0, 0.0] }
}

/// `gripOutline(M, T, outline, f, keep)`: the plate outline (a cross-section about its own centre) with the grip: plain, knurl (V grooves round the edge),
/// flats or finger notches. `keep` is the plug's major radius; the grip never reaches inside it plus 0.4 mm. A refusal is `Err(message key)`.
pub fn grip_outline(outline: &CrossSection, f: &Value, keep: f64) -> Result<CrossSection, String> {
    let grip = f.get("grip").filter(|g| !g.is_null()).map_or("plain".to_string(), |g| js::string_of(Some(g)));
    if grip == "plain" {
        return Ok(outline.clone());
    }
    let (bmin, bmax) = outline.bounds();
    let (cx, cy) = ((bmin[0] + bmax[0]) / 2.0, (bmin[1] + bmax[1]) / 2.0);
    let span = js::min(bmax[0] - bmin[0], bmax[1] - bmin[1]);
    let num = |k: &str, dflt: f64| f.get(k).filter(|v| !v.is_null()).map_or(dflt, |v| jv::as_num(Some(v)).unwrap_or(f64::NAN));
    if grip == "flats" {
        let n = num("flats", 6.0);
        let rp = span / 2.0;
        let ap = js::min(rp, js::max(rp * (1.0 + js::cos(PI / n)) / 2.0, keep + 0.4));
        let rc = ap / js::cos(PI / n);
        let pts: Vec<P2> = (0..n.max(0.0) as usize)
            .map(|i| {
                let a = PI / n + 2.0 * PI * i as f64 / n;
                [cx + rc * js::cos(a), cy + rc * js::sin(a)]
            })
            .collect();
        return Ok(outline.intersect(&CrossSection::new(&[pts], FillRule::Positive)));
    }
    if grip == "notches" {
        let rim = span / 2.0;
        let nd = notch_dims(f, rim, keep).map_err(|p| p.key.to_string())?;
        let (n, d, rc) = (jv::n(&nd, "n"), jv::n(&nd, "d"), jv::n(&nd, "rc"));
        let off0 = if jv::truthy(f.get("tether")) { PI / n } else { 0.0 };
        let mut cuts: Vec<CrossSection> = Vec::new();
        for k in 0..n as usize {
            let a = off0 + 2.0 * PI * k as f64 / n;
            let rho = rim - d + rc;
            cuts.push(CrossSection::circle(rc, 48).translate([cx + rho * js::cos(a), cy + rho * js::sin(a)]));
        }
        return Ok(outline.subtract(&CrossSection::batch_boolean(&cuts, OpType::Add)));
    }
    // knurl: about one groove every 2.5 mm of edge, 0.8 mm deep (less on a small plate)
    let polys: Vec<Vec<P2>> = outline.to_polygons().into_iter().map(|p| p.into_iter().map(|[x, y]| [x - cx, y - cy]).collect()).collect();
    let poly = polys.first().cloned().unwrap_or_default();
    let mut per = 0.0;
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        per += js::hypot2(q[0] - p[0], q[1] - p[1]);
    }
    let n = js::max(12.0, js::round(per / 2.5));
    let gd = js::max(0.2, js::min(js::min(0.8, 0.06 * span), span / 2.0 - keep - 0.4));
    let hw = js::min(0.7, per / n / 3.0);
    let mut cuts: Vec<CrossSection> = Vec::new();
    for k in 0..n as usize {
        let a = 2.0 * PI * (k as f64 + 0.5) / n;
        let [hx, hy] = ray_hit(&poly, a);
        let l = js::hypot2(hx, hy);
        let (ux, uy) = (hx / l, hy / l);
        let (tx, ty) = (-uy, ux);
        let (out, wide) = (0.5, hw * (gd + 0.5) / gd);
        let ap = [cx + hx - ux * gd, cy + hy - uy * gd];
        let b1 = [cx + hx + ux * out + tx * wide, cy + hy + uy * out + ty * wide];
        let b2 = [cx + hx + ux * out - tx * wide, cy + hy + uy * out - ty * wide];
        let mut tri = vec![ap, b1, b2];
        let ar = (b1[0] - ap[0]) * (b2[1] - ap[1]) - (b2[0] - ap[0]) * (b1[1] - ap[1]);
        if ar < 0.0 {
            tri.reverse();
        }
        cuts.push(CrossSection::new(&[tri], FillRule::Positive));
    }
    Ok(outline.subtract(&CrossSection::batch_boolean(&cuts, OpType::Add)))
}
