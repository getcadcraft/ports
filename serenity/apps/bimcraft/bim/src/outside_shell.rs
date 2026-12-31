//! outside-shell.js (BimCraft 0.17.0, MW.1586): Design checks, "Outside the shell": beams, members, ceilings and floors that come out
//! past the outside face of the walls or through the roof. Plain data in (the page reads it with outside-shell-read.js), findings out.
//! Every length is mm in the model's own axes; areas go out in m².
//!
//!   shell = { storeys: [{ id, name, elev, loops, holes, walls: [{ guid, name, a, b, t }], hasWalls }],
//!             items: [{ guid, kind ('beam' | 'member' | 'ceiling' | 'floor'), name, typeName?, storey, meant?, floorUse?,
//!                       polys: [{ outer, holes? }], lines?: [[[x, y]]], tops: [[x, y, z]] }],
//!             roof: [[x0, y0, z0, x1, y1, z1, x2, y2, z2]] }

use serde_json::{Value as J, json};

use crate::js;
use crate::jsv::{self, jnum, num, sval, truthy};

pub type Pt = [f64; 2];
pub type Ring = Vec<Pt>;

/// Beams and members whose name or type holds one of these are meant to stick out (matched without case; English words).
pub const MEANT_WORDS: [&str; 5] = ["balcony", "canopy", "overhang", "cantilever", "eave"];
pub const MEANT_USES: [&str; 2] = ["balcony", "canopy"];

/// `meantByName(...texts)`.
pub fn meant_by_name(texts: &[&str]) -> bool {
    let s = js::lower(&texts.iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" "));
    MEANT_WORDS.iter().any(|w| s.contains(w))
}

/// `inRing(p, poly)`: even-odd containment.
pub fn in_ring(p: Pt, poly: &[Pt]) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let j = if i == 0 { n - 1 } else { i - 1 };
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
    }
    c
}

/// `toSeg(p, a, b)`: the nearest point of the segment.
pub fn to_seg(p: Pt, a: Pt, b: Pt) -> Pt {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    [a[0] + t * dx, a[1] + t * dy]
}

/// The nearest point of any ring: (distance, point).
fn nearest(p: Pt, rings: &[Ring]) -> (f64, Option<Pt>) {
    let (mut d, mut at) = (f64::INFINITY, None);
    for r in rings {
        for i in 0..r.len() {
            let q = to_seg(p, r[i], r[(i + 1) % r.len()]);
            let e = (p[0] - q[0]).hypot(p[1] - q[1]);
            if e < d {
                d = e;
                at = Some(q);
            }
        }
    }
    (d, at)
}

/// One level's outline: outer rings, courtyards and its outside walls.
#[derive(Clone, Debug, Default)]
pub struct Storey {
    pub id: String,
    pub name: String,
    pub elev: f64,
    pub loops: Vec<Ring>,
    pub holes: Vec<Ring>,
    pub walls: Vec<Wall>,
    pub has_walls: bool,
}

#[derive(Clone, Debug)]
pub struct Wall {
    pub guid: String,
    pub name: String,
    pub a: Pt,
    pub b: Pt,
    pub t: f64,
}

/// The outline(s) an element is held against.
pub struct Region<'a> {
    pub list: Vec<&'a Storey>,
    pub rings: Vec<Ring>,
}

impl<'a> Region<'a> {
    pub fn new(list: Vec<&'a Storey>) -> Region<'a> {
        let rings = list.iter().flat_map(|s| s.loops.iter().chain(s.holes.iter()).cloned()).collect();
        Region { list, rings }
    }
    /// inside = in an outer ring of one level and in none of its courtyards
    pub fn inside(&self, p: Pt) -> bool {
        self.list.iter().any(|s| s.loops.iter().any(|r| in_ring(p, r)) && !s.holes.iter().any(|h| in_ring(p, h)))
    }
}

/// One plan polygon: its outer ring and its holes.
#[derive(Clone, Debug, Default)]
pub struct Poly {
    pub outer: Ring,
    pub holes: Vec<Ring>,
}

type Interval = [f64; 2];

fn crossings(x: f64, ring: &[Pt], out: &mut Vec<f64>) {
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a[0] > x) != (b[0] > x) {
            out.push(a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]));
        }
    }
}

/// `evenOdd(x, rings)`: the intervals of a vertical line at x inside the rings.
pub fn even_odd(x: f64, rings: &[&[Pt]]) -> Vec<Interval> {
    let mut ys = Vec::new();
    for r in rings {
        crossings(x, r, &mut ys);
    }
    ys.sort_by(|p, q| js::num_cmp(*p, *q));
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < ys.len() {
        out.push([ys[i], ys[i + 1]]);
        i += 2;
    }
    out
}

fn union(list: Vec<Interval>) -> Vec<Interval> {
    let mut s: Vec<Interval> = list.into_iter().filter(|i| i[1] > i[0]).collect();
    s.sort_by(|p, q| js::num_cmp(p[0], q[0]));
    let mut out: Vec<Interval> = Vec::new();
    for i in s {
        match out.last_mut() {
            Some(l) if i[0] <= l[1] => l[1] = l[1].max(i[1]),
            _ => out.push([i[0], i[1]]),
        }
    }
    out
}

fn minus(a: &[Interval], b: &[Interval]) -> Vec<Interval> {
    let mut out = Vec::new();
    for [a0, a1] in a {
        let mut at = *a0;
        for [b0, b1] in b {
            if *b1 <= at || *b0 >= *a1 {
                continue;
            }
            if *b0 > at {
                out.push([at, *b0]);
            }
            at = at.max(*b1);
        }
        if at < *a1 {
            out.push([at, *a1]);
        }
    }
    out
}

fn edges_of<'a>(rings: impl Iterator<Item = &'a Ring>) -> Vec<[Pt; 2]> {
    rings.flat_map(|r| (0..r.len()).map(move |i| [r[i], r[(i + 1) % r.len()]])).collect()
}

/// `meetX(e, f)`: the x where two segments cross (strictly inside both), else None.
pub fn meet_x(e: [Pt; 2], f: [Pt; 2]) -> Option<f64> {
    let [a, b] = e;
    let [c, d] = f;
    let (rx, ry, sx, sy) = (b[0] - a[0], b[1] - a[1], d[0] - c[0], d[1] - c[1]);
    let den = rx * sy - ry * sx;
    if den.abs() < 1e-12 {
        return None;
    }
    let t = ((c[0] - a[0]) * sy - (c[1] - a[1]) * sx) / den;
    let u = ((c[0] - a[0]) * ry - (c[1] - a[1]) * rx) / den;
    if t > 0.0 && t < 1.0 && u > 0.0 && u < 1.0 { Some(a[0] + t * rx) } else { None }
}

/// The part of a footprint outside a region.
#[derive(Clone, Debug, PartialEq)]
pub struct OutsidePart {
    /// mm²
    pub area: f64,
    pub total: f64,
    /// the largest distance from the outline, mm
    pub reach: f64,
    /// the point that far out
    pub at: Option<Pt>,
}

/// `outsidePart(polys, region)`: the part of a footprint (the union of `polys`) outside a region. Exact for straight outlines: the plane
/// is cut into strips at every corner and crossing.
pub fn outside_part(polys: &[Poly], region: &Region<'_>) -> OutsidePart {
    let fp_rings: Vec<&Ring> = polys.iter().flat_map(|p| std::iter::once(&p.outer).chain(p.holes.iter())).collect();
    let fp_edges = edges_of(fp_rings.iter().copied());
    let rg_edges = edges_of(region.rings.iter());
    let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for p in polys {
        for q in &p.outer {
            x0 = x0.min(q[0]);
            x1 = x1.max(q[0]);
            y0 = y0.min(q[1]);
            y1 = y1.max(q[1]);
        }
    }
    let mut xs: Vec<f64> = Vec::new();
    let mut push = |x: f64| {
        if x >= x0 && x <= x1 {
            xs.push(x);
        }
    };
    for [a, _] in &fp_edges {
        push(a[0]);
    }
    for [a, _] in &rg_edges {
        push(a[0]);
    }
    let near: Vec<[Pt; 2]> = rg_edges
        .iter()
        .filter(|[a, b]| a[0].max(b[0]) >= x0 && a[0].min(b[0]) <= x1 && a[1].max(b[1]) >= y0 && a[1].min(b[1]) <= y1)
        .copied()
        .collect();
    if fp_edges.len() * near.len() <= 200_000 {
        for e in &fp_edges {
            for f in &near {
                if let Some(x) = meet_x(*e, *f) {
                    push(x);
                }
            }
        }
    }
    for i in 0..near.len() {
        for j in (i + 1)..near.len() {
            if let Some(x) = meet_x(near[i], near[j]) {
                push(x);
            }
        }
    }
    xs.sort_by(|p, q| js::num_cmp(*p, *q));
    let (mut area, mut total, mut reach) = (0.0_f64, 0.0_f64, 0.0_f64);
    let mut at: Option<Pt> = None;
    let mut look = |p: Pt| {
        if region.inside(p) {
            return;
        }
        let n = nearest(p, &region.rings);
        if n.0 > reach {
            reach = n.0;
            at = Some(p);
        }
    };
    let foot = |x: f64| -> Vec<Interval> {
        union(
            polys
                .iter()
                .flat_map(|p| {
                    let mut rs: Vec<&[Pt]> = vec![&p.outer];
                    rs.extend(p.holes.iter().map(Vec::as_slice));
                    even_odd(x, &rs)
                })
                .collect(),
        )
    };
    let inner = |x: f64| -> Vec<Interval> {
        union(
            region
                .list
                .iter()
                .flat_map(|s| {
                    let lo = union(s.loops.iter().flat_map(|r| even_odd(x, &[r.as_slice()])).collect());
                    let ho = union(s.holes.iter().flat_map(|h| even_odd(x, &[h.as_slice()])).collect());
                    minus(&lo, &ho)
                })
                .collect(),
        )
    };
    for i in 0..xs.len().saturating_sub(1) {
        let dx = xs[i + 1] - xs[i];
        if dx < 1e-6 {
            continue;
        }
        let x = (xs[i] + xs[i + 1]) / 2.0;
        let a = foot(x);
        let out = minus(&a, &inner(x));
        total += a.iter().fold(0.0, |s, [p, q]| s + q - p) * dx;
        area += out.iter().fold(0.0, |s, [p, q]| s + q - p) * dx;
        let pxs: Vec<f64> = if dx > 2.0 { vec![xs[i] + 1e-4, x, xs[i + 1] - 1e-4] } else { vec![x] };
        for px in pxs {
            for [p, q] in minus(&foot(px), &inner(px)) {
                look([px, p]);
                look([px, (p + q) / 2.0]);
                look([px, q]);
            }
        }
    }
    for [a, b] in &fp_edges {
        let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / 50.0).ceil().max(1.0).min(400.0);
        let steps = n as usize;
        for i in 0..steps {
            let f = i as f64 / n;
            look([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
        }
    }
    OutsidePart { area, total, reach, at }
}

/// `outsideLength(line, region)`: how much of a polyline is outside the region (mm).
pub fn outside_length(line: &[Pt], region: &Region<'_>) -> f64 {
    let mut out = 0.0;
    let e = edges_of(region.rings.iter());
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (rx, ry) = (b[0] - a[0], b[1] - a[1]);
        let l = rx.hypot(ry);
        let mut ts = vec![0.0, 1.0];
        for [c, d] in &e {
            let (sx, sy) = (d[0] - c[0], d[1] - c[1]);
            let den = rx * sy - ry * sx;
            if den.abs() < 1e-12 {
                continue;
            }
            let t = ((c[0] - a[0]) * sy - (c[1] - a[1]) * sx) / den;
            let u = ((c[0] - a[0]) * ry - (c[1] - a[1]) * rx) / den;
            if t > 0.0 && t < 1.0 && (0.0..=1.0).contains(&u) {
                ts.push(t);
            }
        }
        ts.sort_by(|p, q| js::num_cmp(*p, *q));
        for k in 0..ts.len() - 1 {
            let m = (ts[k] + ts[k + 1]) / 2.0;
            if !region.inside([a[0] + rx * m, a[1] + ry * m]) {
                out += (ts[k + 1] - ts[k]) * l;
            }
        }
    }
    out
}

/// `roofZ(tris, p)`: the roof's outer surface over plan point p (model z), or None where no roof covers it. `tris` are nine numbers a triangle.
pub fn roof_z(tris: &[[f64; 9]], p: Pt) -> Option<f64> {
    let mut best: Option<f64> = None;
    for t in tris {
        let (ax, ay) = (t[0], t[1]);
        let (bx, by, cx, cy) = (t[3] - ax, t[4] - ay, t[6] - ax, t[7] - ay);
        let den = bx * cy - by * cx;
        if den.abs() < 1.0 {
            continue;
        }
        let (px, py) = (p[0] - ax, p[1] - ay);
        let u = (px * cy - py * cx) / den;
        let v = (bx * py - by * px) / den;
        if u < -1e-9 || v < -1e-9 || u + v > 1.0 + 1e-9 {
            continue;
        }
        let z = t[2] + u * (t[5] - t[2]) + v * (t[8] - t[2]);
        if best.is_none_or(|b| z > b) {
            best = Some(z);
        }
    }
    best
}

fn wall_at<'a>(walls: &[&'a Wall], p: Pt) -> Option<&'a Wall> {
    let (mut best, mut d) = (None, 30.0);
    for w in walls {
        let q = to_seg(p, w.a, w.b);
        let e = ((p[0] - q[0]).hypot(p[1] - q[1]) - w.t / 2.0).abs();
        if e < d {
            d = e;
            best = Some(*w);
        }
    }
    best
}

fn pt_of(v: Option<&J>) -> Pt {
    let a = v.and_then(J::as_array);
    [num(a.and_then(|x| x.first())), num(a.and_then(|x| x.get(1)))]
}
fn ring_of(v: Option<&J>) -> Ring {
    v.and_then(J::as_array).map(|a| a.iter().map(|p| pt_of(Some(p))).collect()).unwrap_or_default()
}
fn rings_of(v: Option<&J>) -> Vec<Ring> {
    v.and_then(J::as_array).map(|a| a.iter().map(|r| ring_of(Some(r))).collect()).unwrap_or_default()
}
fn storey_of(s: &J) -> Storey {
    Storey {
        id: sval(s.get("id")),
        name: sval(s.get("name")),
        elev: num(s.get("elev")),
        loops: rings_of(s.get("loops")),
        holes: rings_of(s.get("holes")),
        walls: s
            .get("walls")
            .and_then(J::as_array)
            .map(|a| {
                a.iter()
                    .map(|w| Wall {
                        guid: sval(w.get("guid")),
                        name: sval(w.get("name")),
                        a: pt_of(w.get("a")),
                        b: pt_of(w.get("b")),
                        t: num(w.get("t")),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        has_walls: truthy(s.get("hasWalls")),
    }
}

/// The words a finding names a wall with: the wall's name, and "at <name>".
pub struct Words<'a> {
    pub wall: &'a dyn Fn(&Wall) -> String,
    pub at_wall: &'a dyn Fn(&str) -> String,
}

/// `outsideShell(shell, tol, words)` → `{ findings, counted }`.
pub fn outside_shell(shell: &J, tol: f64, words: Option<&Words<'_>>) -> J {
    let wall_word = |w: &Wall| words.map_or_else(|| w.name.clone(), |x| (x.wall)(w));
    let at_word = |n: &str| words.map_or_else(|| format!(", at {n}"), |x| (x.at_wall)(n));
    let storey_list: Vec<Storey> =
        shell.get("storeys").and_then(J::as_array).map(|a| a.iter().map(storey_of).collect()).unwrap_or_default();
    // `new Map(storeys.map((s) => [s.id, s]))`: a later storey of the same id replaces the earlier and keeps its place
    let mut by_id: Vec<&Storey> = Vec::new();
    for s in &storey_list {
        match by_id.iter().position(|x| x.id == s.id) {
            Some(i) => by_id[i] = s,
            None => by_id.push(s),
        }
    }
    let mut ordered = by_id.clone();
    ordered.sort_by(|p, q| js::num_cmp(p.elev, q.elev));
    let find = |id: &str| by_id.iter().find(|s| s.id == id).copied();
    let below = |s: &Storey| ordered.iter().rev().find(|o| o.elev < s.elev - 1.0 && !o.loops.is_empty()).copied();
    let roof: Vec<[f64; 9]> = shell
        .get("roof")
        .and_then(J::as_array)
        .map(|a| {
            a.iter()
                .map(|t| {
                    let mut o = [0.0; 9];
                    for (i, slot) in o.iter_mut().enumerate() {
                        *slot = num(t.get(i));
                    }
                    o
                })
                .collect()
        })
        .unwrap_or_default();
    let all_items: Vec<&J> = shell.get("items").and_then(J::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    let items: Vec<&J> = all_items
        .into_iter()
        .filter(|i| {
            let kind = i.get("kind").and_then(J::as_str).unwrap_or("");
            let name = if truthy(i.get("name")) { sval(i.get("name")) } else { String::new() };
            let type_name = if truthy(i.get("typeName")) { sval(i.get("typeName")) } else { String::new() };
            !truthy(i.get("meant"))
                && !i.get("floorUse").and_then(J::as_str).is_some_and(|u| MEANT_USES.contains(&u))
                && !((kind == "beam" || kind == "member") && meant_by_name(&[&name, &type_name]))
        })
        .collect();
    let mut findings: Vec<J> = Vec::new();
    let mut none: Vec<(String, J, Vec<String>)> = Vec::new();
    for it in &items {
        let kind = it.get("kind").and_then(J::as_str).unwrap_or("");
        let guid = sval(it.get("guid"));
        let storey_key = sval(it.get("storey"));
        let Some(s) = find(&storey_key) else { continue };
        let mut list: Vec<&Storey> = if s.loops.is_empty() { Vec::new() } else { vec![s] };
        if kind == "floor" {
            if let Some(b) = below(s) {
                list.push(b);
            }
        }
        let mut mk = |k: &str, level: &str, vars: J, figures: J| {
            findings.push(json!({ "id": format!("{k}:{guid}"), "group": "outsideshell", "kind": k, "level": level, "vars": vars, "figures": figures, "guids": [guid], "storey": it.get("storey").cloned().unwrap_or(J::Null) }));
        };
        let polys: Vec<Poly> = it
            .get("polys")
            .and_then(J::as_array)
            .map(|a| a.iter().map(|p| Poly { outer: ring_of(p.get("outer")), holes: rings_of(p.get("holes")) }).collect())
            .unwrap_or_default();
        if list.is_empty() {
            if kind != "floor" || s.has_walls {
                match none.iter_mut().find(|(k, ..)| *k == s.id) {
                    Some(slot) => slot.2.push(guid.clone()),
                    None => none.push((s.id.clone(), it.get("storey").cloned().unwrap_or(J::Null), vec![guid.clone()])),
                }
            }
        } else if !polys.is_empty() {
            let region = Region::new(list.clone());
            let r = outside_part(&polys, &region);
            if r.reach > tol {
                let wholly = r.total - r.area <= 1.0_f64.max(r.total * 0.001);
                let lines: Vec<Ring> = rings_of(it.get("lines"));
                let len = if lines.is_empty() { None } else { Some(lines.iter().fold(0.0, |n, l| n + outside_length(l, &region))) };
                let walls: Vec<&Wall> = list.iter().flat_map(|x| x.walls.iter()).collect();
                let w = r.at.and_then(|at| nearest(at, &region.rings).1).and_then(|q| wall_at(&walls, q));
                let name = if truthy(it.get("name")) { sval(it.get("name")) } else { String::new() };
                let vars = json!({ "name": jsv::jstr(&name), "wall": w.map_or(String::new(), |w| at_word(&wall_word(w))) });
                let fig2 = match len {
                    Some(l) => json!({ "id": "outlen", "value": jnum(l), "unit": "mm" }),
                    None => json!({ "id": "outarea", "value": jnum(r.area / 1e6), "unit": "m2" }),
                };
                mk(
                    if wholly { "shellout" } else { "shellpast" },
                    if wholly { "look" } else { "act" },
                    vars,
                    json!([{ "id": "past", "value": jnum(r.reach), "unit": "mm" }, fig2]),
                );
            }
        }
        // through the roof: its top above the roof's outer surface
        let mut above = 0.0_f64;
        for p in it.get("tops").and_then(J::as_array).map(Vec::as_slice).unwrap_or(&[]) {
            let pz = num(p.get(2));
            if let Some(z) = roof_z(&roof, pt_of(Some(p))) {
                if z > s.elev + tol && pz - z > above {
                    above = pz - z;
                }
            }
        }
        if above > tol {
            let name = if truthy(it.get("name")) { sval(it.get("name")) } else { String::new() };
            mk("shellroof", "act", json!({ "name": name }), json!([{ "id": "above", "value": jnum(above), "unit": "mm" }]));
        }
    }
    for (id, id_json, guids) in &none {
        let name = find(id).map_or(String::new(), |s| s.name.clone());
        findings.push(json!({ "id": format!("shellnone:{id}"), "group": "outsideshell", "kind": "shellnone", "level": "look", "vars": { "level": name }, "figures": [],
            "guids": guids.iter().take(12).collect::<Vec<_>>(), "storey": id_json }));
    }
    json!({ "findings": findings, "counted": items.len() })
}
