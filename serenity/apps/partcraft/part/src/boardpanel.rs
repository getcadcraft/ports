//! boardpanel.js (0.17.0): the Printed hardware kind Perforated board (`boardpanel`), DOM-free: the grid of round holes (or slots), the screw holes
//! on bosses and the split to fit the print bed. Millimetres, 64-bit. The mesh is `wallmount-mesh.js`. The board lies as it prints: front face on the
//! plane, bosses standing up from its back.

use crate::boardopenings::{self, At};
use crate::hardware::{BracketHole, bracket_hole, screw};
use crate::js;
use crate::jv;
use serde_json::{Value, json};
use std::collections::HashSet;

pub const BOARD_MAX_HOLES: f64 = 4000.0;
pub const BOARD_MAX_TRIANGLES: f64 = 500000.0;
pub const BOARD_MAX_PIECES: f64 = 100.0;
pub const BOARD_PIECE_GAP: f64 = 10.0;
pub const BOARD_MIN_MARGIN: f64 = 0.4;
pub const BOARD_HOLE_SHAPES: [&str; 2] = ["plain", "countersunk"];
pub const BOARD_HOLE_MODES: [&str; 2] = ["clear", "typed"];
pub const BOARD_HOLE_KINDS: [&str; 2] = ["round", "slot"];
const E: f64 = 1e-9;

fn r6(x: f64) -> f64 {
    js::prec_num(x, 6)
}
fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn pos(x: f64) -> bool {
    x.is_finite() && x > 0.0
}
fn nn(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}

/// `boardSides(resolution = 64)`: sides of a board hole for the part's Curves setting: a multiple of four, kept modest.
pub fn board_sides(resolution: f64) -> f64 {
    js::max(12.0, js::min(32.0, 4.0 * js::round(resolution / 8.0)))
}
/// `insideOutline(x, y, w, h, r)`: how far (x, y) lies inside the rounded outline (negative outside).
pub fn inside_outline(x: f64, y: f64, w: f64, h: f64, r: f64) -> f64 {
    let qx = js::abs(x) - (w / 2.0 - r);
    let qy = js::abs(y) - (h / 2.0 - r);
    r - (js::hypot2(js::max(qx, 0.0), js::max(qy, 0.0)) + js::min(js::max(qx, qy), 0.0))
}
/// `screwIndices(n, spacing, S)`: the grid indices of the screw holes in one direction.
pub fn screw_indices(count_n: f64, spacing: f64, s: f64) -> Vec<f64> {
    if !(s > 0.0) {
        return if count_n > 1.0 { vec![0.0, count_n - 1.0] } else { vec![0.0] };
    }
    let count = js::round((count_n - 1.0) * spacing / s) + 1.0;
    if count < 2.0 {
        return vec![((count_n - 1.0) / 2.0).floor()];
    }
    let step = (count_n - 1.0) / (count - 1.0);
    let len = if count.is_finite() && count < 100_000.0 { count as usize } else { 0 };
    let mut at: Vec<f64> = (0..len)
        .map(|k| {
            let k = k as f64;
            if 2.0 * k <= count - 1.0 { js::round(k * step) } else { count_n - 1.0 - js::round((count - 1.0 - k) * step) }
        })
        .collect();
    at.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    at.dedup();
    at
}

/// What `cutPlaces` answers.
#[derive(Clone, Debug, PartialEq)]
pub enum Cuts {
    /// No way to cut it (JS null).
    No,
    /// More pieces than allowed (JS `{ many: true }`).
    Many,
    Places(Vec<f64>),
}
/// `cutPlaces(L, B, places)`: cut places for a length L with max piece B, from the allowed places: fewest pieces, then as even as they can be.
pub fn cut_places(l: f64, b: f64, places: &[f64]) -> Cuts {
    let mut p = vec![-l / 2.0];
    p.extend_from_slice(places);
    p.push(l / 2.0);
    let last = p.len() - 1;
    let mut cnt = 0usize;
    let mut i = 0usize;
    while i < last {
        let mut j = i;
        while j < last && p[j + 1] - p[i] <= b + E {
            j += 1;
        }
        if j == i {
            return Cuts::No;
        }
        i = j;
        cnt += 1;
    }
    if cnt == 1 {
        return Cuts::Places(vec![]);
    }
    if cnt as f64 > BOARD_MAX_PIECES {
        return Cuts::Many;
    }
    let mut cost: Vec<f64> = (0..p.len()).map(|i| if i == 0 { 0.0 } else { f64::INFINITY }).collect();
    let mut back: Vec<Vec<i64>> = Vec::new();
    for k in 1..=cnt {
        let ideal = -l / 2.0 + l * k as f64 / cnt as f64;
        let mut next = vec![f64::INFINITY; p.len()];
        let mut from = vec![-1i64; p.len()];
        let mut lo = 0usize;
        for j in 1..=last {
            while p[j] - p[lo] > b + E {
                lo += 1;
            }
            if k == cnt && j != last {
                continue;
            }
            if k < cnt && j == last {
                continue;
            }
            let own = if k == cnt { 0.0 } else { (p[j] - ideal).powi(2) };
            for i in lo..j {
                if cost[i] + own < next[j] - 1e-9 {
                    next[j] = cost[i] + own;
                    from[j] = i as i64;
                }
            }
        }
        cost = next;
        back.push(from);
    }
    let mut cuts: Vec<f64> = Vec::new();
    let mut j = last as i64;
    for k in (1..cnt).rev() {
        let Some(row) = back.get(k) else { return Cuts::No };
        let Some(&nj) = usize::try_from(j).ok().and_then(|jj| row.get(jj)) else { return Cuts::No };
        j = nj;
        let Some(&at) = usize::try_from(j).ok().and_then(|jj| p.get(jj)) else { return Cuts::No };
        cuts.insert(0, at);
    }
    Cuts::Places(cuts)
}

/// One piece of a split board.
#[derive(Clone, Debug)]
pub struct Piece {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    pub screws: f64,
    pub col: f64,
    pub row: f64,
}
/// `boardPlan`'s answer.
#[derive(Clone, Debug)]
pub struct Plan {
    pub nx: f64,
    pub ny: f64,
    pub radius: f64,
    pub holes: Vec<[f64; 2]>,
    pub left_out: f64,
    pub screws: Vec<[f64; 2]>,
    pub hole: Option<BracketHole>,
    pub boss_d: f64,
    pub boss_r: f64,
    pub step_u: Option<[f64; 2]>,
    pub step_v: Option<[f64; 2]>,
    pub slot: Option<[f64; 4]>,
    pub cuts_x: Vec<f64>,
    pub cuts_y: Vec<f64>,
    pub moved: Vec<(&'static str, f64, f64)>,
    pub extra: Vec<&'static str>,
    pub pieces: Vec<Piece>,
    pub openings: Vec<Vec<[f64; 2]>>,
    pub saved: f64,
    pub triangles: f64,
}
impl Plan {
    /// The plan as the JS object.
    pub fn to_json(&self) -> Value {
        let nv = jv::num;
        let pts = |v: &[[f64; 2]]| Value::Array(v.iter().map(|p| json!([nv(p[0]), nv(p[1])])).collect());
        let step = |s: &Option<[f64; 2]>| s.map_or(Value::Null, |p| json!([nv(p[0]), nv(p[1])]));
        json!({"nx": nv(self.nx), "ny": nv(self.ny), "radius": nv(self.radius), "holes": pts(&self.holes), "leftOut": self.left_out,
            "screws": self.screws.iter().map(|p| json!({"x": nv(p[0]), "y": nv(p[1])})).collect::<Vec<_>>(),
            "hole": self.hole.map_or(Value::Null, |h| h.to_json()), "bossD": nv(self.boss_d), "bossR": nv(self.boss_r), "stepU": step(&self.step_u), "stepV": step(&self.step_v),
            "slot": self.slot.map_or(Value::Null, |s| json!({"w": nv(s[0]), "h": nv(s[1]), "across": nv(s[2]), "up": nv(s[3])})),
            "cutsX": self.cuts_x.iter().map(|x| nv(*x)).collect::<Vec<_>>(), "cutsY": self.cuts_y.iter().map(|x| nv(*x)).collect::<Vec<_>>(),
            "moved": self.moved.iter().map(|(a, f, t)| json!({"axis": a, "from": nv(*f), "to": nv(*t)})).collect::<Vec<_>>(), "extra": self.extra,
            "pieces": self.pieces.iter().map(|p| json!({"x0": nv(p.x0), "x1": nv(p.x1), "y0": nv(p.y0), "y1": nv(p.y1), "col": p.col, "row": p.row, "screws": p.screws})).collect::<Vec<_>>(),
            "openings": self.openings.iter().map(|o| pts(o)).collect::<Vec<_>>(), "saved": nv(self.saved), "triangles": nv(self.triangles)})
    }
}
/// JS `bad(key, vals)`: `{ err: [key, vals] }`, so an absent `vals` is a null second entry.
fn bad(key: &str, vals: Option<Value>) -> Value {
    json!([key, vals.unwrap_or(Value::Null)])
}

/// `boardPlan(f, kit, sides)`: everything the board is made of; `Err([key, values])` when the sizes cannot make it. `kit` is the bracket hole
/// (`holeOf`, taken from `hardware::bracket_hole`) and the screw table.
pub fn board_plan(f: &Value, sides: f64) -> Result<Plan, Value> {
    if let Some(k) = f.get("boardHoles") {
        if !k.as_str().is_some_and(|s| BOARD_HOLE_KINDS.contains(&s)) {
            return Err(bad("hardware.err.kind", None));
        }
    }
    let is_slot = jv::s(f, "boardHoles") == "slot";
    if is_slot && !(pos(n(f, "slotW")) && pos(n(f, "slotH")) && pos(n(f, "spacingUp")) && pos(n(f, "wall"))) {
        return Err(bad("hardware.err.positive", None));
    }
    let (width, height, board_t) = (n(f, "width"), n(f, "height"), n(f, "boardT"));
    if !(pos(width)
        && pos(height)
        && pos(board_t)
        && (is_slot || pos(n(f, "holeD")))
        && pos(n(f, "spacing"))
        && nn(n(f, "margin"))
        && nn(n(f, "radius"))
        && nn(n(f, "screwSpacing"))
        && nn(n(f, "bossD"))
        && nn(n(f, "standoff"))
        && nn(n(f, "bedW"))
        && nn(n(f, "bedD")))
    {
        return Err(bad("hardware.err.positive", None));
    }
    let screw_holes = matches!(f.get("screwHoles"), Some(Value::Bool(_)));
    if !screw_holes || !BOARD_HOLE_MODES.contains(&jv::s(f, "holeMode")) || !BOARD_HOLE_SHAPES.contains(&jv::s(f, "holeShape")) {
        return Err(bad("hardware.err.kind", None));
    }
    let wants_screws = jv::is_true(f.get("screwHoles"));
    let s = n(f, "spacing");
    let sv = if is_slot { n(f, "spacingUp") } else { s };
    let (dw, dh) = if is_slot { (n(f, "slotW"), n(f, "slotH")) } else { (n(f, "holeD"), n(f, "holeD")) };
    let d = js::min(dw, dh);
    let rs = d / 2.0;
    let (half_x, half_y) = ((dw - d) / 2.0, (dh - d) / 2.0);
    let margin = n(f, "margin");
    if margin < BOARD_MIN_MARGIN - E {
        return Err(bad("hardware.err.board_margin", Some(json!({"min": BOARD_MIN_MARGIN}))));
    }
    if is_slot {
        let web = js::min(s - dw, sv - dh);
        if web < n(f, "wall") - E {
            return Err(bad(
                "hardware.err.board_web",
                Some(
                    json!({"web": r6(js::max(0.0, web)), "min": r6(n(f, "wall")), "s": r6(dw + n(f, "wall")), "sv": r6(dh + n(f, "wall"))}),
                ),
            ));
        }
    } else if d >= s - E {
        return Err(bad("hardware.err.board_hole", Some(json!({"d": r6(d), "s": r6(s)}))));
    }
    let count = |len: f64, size: f64, step: f64| {
        let room = len - 2.0 * margin - size;
        if room < -E { 0.0 } else { (room / step + 1e-9).floor() + 1.0 }
    };
    let (nx, ny) = (count(width, dw, s), count(height, dh, sv));
    if nx < 1.0 || ny < 1.0 {
        return Err(bad("hardware.err.board_none", Some(json!({"need": r6((if nx < 1.0 { dw } else { dh }) + 2.0 * margin)}))));
    }
    if nx * ny > BOARD_MAX_HOLES {
        return Err(bad("hardware.err.board_many", Some(json!({"n": nx * ny, "max": BOARD_MAX_HOLES}))));
    }
    let radius = js::min(n(f, "radius"), js::min(width, height) / 2.0);
    let xf = |i: f64| (i - (nx - 1.0) / 2.0) * s;
    let yf = |j: f64| (j - (ny - 1.0) / 2.0) * sv;

    let mut hole: Option<BracketHole> = None;
    let (mut boss_d, mut boss_r, mut reach) = (0.0, 0.0, 0.0);
    let (mut is, mut js_): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
    if wants_screws {
        let h = bracket_hole(f);
        hole = Some(h);
        if !(pos(h.hd) && pos(h.dk)) {
            return Err(bad("hardware.err.positive", None));
        }
        if h.depth > board_t - 0.4 + E {
            return Err(bad("hardware.err.csk_thin", Some(json!({"min": r6(h.depth + 0.4)}))));
        }
        let nominal = if jv::s(f, "holeMode") == "typed" {
            n(f, "hole")
        } else {
            jv::as_str(f.get("screw")).and_then(screw).map_or(f64::NAN, |x| x.d)
        };
        if n(f, "standoff") > 0.0 {
            boss_d = if n(f, "bossD") > 0.0 { n(f, "bossD") } else { r6(2.5 * nominal) };
            if !(boss_d >= h.hd + 1.6 - E) {
                return Err(bad("hardware.err.board_boss_small", Some(json!({"min": r6(h.hd + 1.6)}))));
            }
        }
        reach = js::max(boss_d, h.dk) / 2.0;
        boss_r = boss_d / 2.0;
        is = screw_indices(nx, s, n(f, "screwSpacing"));
        js_ = screw_indices(ny, sv, n(f, "screwSpacing"));
        let least = |at: &[f64], by: f64| at.windows(2).fold(f64::INFINITY, |m, w| js::min(m, (w[1] - w[0]) * by));
        let gap = js::min(least(&is, s), least(&js_, sv));
        if 2.0 * reach > gap + E {
            return Err(bad("hardware.err.board_boss_fit", Some(json!({"d": r6(2.0 * reach), "gap": r6(gap)}))));
        }
        let (i_ends, j_ends) = ([is.first().copied(), is.last().copied()], [js_.first().copied(), js_.last().copied()]);
        let mut edge = f64::INFINITY;
        for i in i_ends {
            for j in j_ends {
                let (iv, jv_) = (i.unwrap_or(f64::NAN), j.unwrap_or(f64::NAN));
                edge = js::min(edge, inside_outline(xf(iv), yf(jv_), width, height, radius));
            }
        }
        if edge < reach - E {
            return Err(bad(
                "hardware.err.board_boss_edge",
                Some(json!({"d": r6(2.0 * reach), "more": r6(((reach - edge) * 100.0).ceil() / 100.0)})),
            ));
        }
    }
    let mut screws: Vec<[f64; 2]> = Vec::new();
    let mut taken: HashSet<(i64, i64)> = HashSet::new();
    for &j in &js_ {
        for &i in &is {
            screws.push([xf(i), yf(j)]);
            taken.insert((i as i64, j as i64));
        }
    }
    let mut holes: Vec<[f64; 2]> = Vec::new();
    let near_x = ((reach + dw / 2.0) / s).ceil();
    let near_y = ((reach + dh / 2.0) / sv).ceil();
    let iset: HashSet<i64> = is.iter().map(|&v| v as i64).collect();
    let jset: HashSet<i64> = js_.iter().map(|&v| v as i64).collect();
    let mut left_out = 0.0;
    let (nxi, nyi) = (nx as i64, ny as i64);
    for j in 0..nyi {
        for i in 0..nxi {
            if taken.contains(&(i, j)) {
                continue;
            }
            let (x, y) = (xf(i as f64), yf(j as f64));
            let mut out = radius > 0.0
                && [-1.0, 1.0].iter().any(|e| {
                    let (px, py) = (x + e * half_x, y + e * half_y);
                    inside_outline(px, py, width, height, radius) < rs + 0.2 - E
                        && js::abs(px) > width / 2.0 - radius
                        && js::abs(py) > height / 2.0 - radius
                });
            let mut dj = -near_y;
            while !out && dj <= near_y {
                let mut di = -near_x;
                while di <= near_x {
                    let (ii, jj) = (i + di as i64, j + dj as i64);
                    if iset.contains(&ii)
                        && jset.contains(&jj)
                        && js::hypot2(js::max(0.0, js::abs(di * s) - half_x), js::max(0.0, js::abs(dj * sv) - half_y))
                            < reach + rs + 0.4 - E
                    {
                        out = true;
                        break;
                    }
                    di += 1.0;
                }
                dj += 1.0;
            }
            if out {
                left_out += 1.0;
            } else {
                holes.push([x, y]);
            }
        }
    }
    let mut triangles = 4.0 * sides * (holes.len() as f64 + 3.0 * screws.len() as f64);
    if triangles > BOARD_MAX_TRIANGLES {
        return Err(bad("hardware.err.board_triangles", Some(json!({"max": BOARD_MAX_TRIANGLES}))));
    }
    let mut moved: Vec<(&'static str, f64, f64)> = Vec::new();
    let mut extra: Vec<&'static str> = Vec::new();
    let mut split = |axis: &'static str, l: f64, cnt: f64, at: &dyn Fn(f64) -> f64, bed: f64, used: &[f64], by: f64| -> Cuts {
        if !(bed > 0.0) || l <= bed + E {
            return Cuts::Places(vec![]);
        }
        let gaps: Vec<f64> = (0..(cnt - 1.0).max(0.0) as usize).map(|k| at(k as f64) + by / 2.0).collect();
        let clear = js::max(reach, by / 2.0);
        let free: Vec<f64> = gaps.iter().copied().filter(|c| used.iter().all(|&i| js::abs(at(i) - c) >= clear - E)).collect();
        let got = cut_places(l, bed, &free);
        let home = cut_places(l, bed, &gaps);
        let Cuts::Places(g) = &got else { return got };
        if let Cuts::Places(h) = home {
            if h.len() != g.len() {
                extra.push(axis);
            } else {
                for (c, t) in h.iter().zip(g) {
                    if js::abs(c - t) > 1e-6 {
                        moved.push((axis, *c, *t));
                    }
                }
            }
        }
        got
    };
    let cx = split("u", width, nx, &xf, n(f, "bedW"), &is, s);
    let cy = split("v", height, ny, &yf, n(f, "bedD"), &js_, sv);
    let cuts_x = match cx {
        Cuts::No => return Err(bad("hardware.err.board_bed", Some(json!({"bed": r6(n(f, "bedW"))})))),
        Cuts::Many => None,
        Cuts::Places(v) => Some(v),
    };
    let cuts_y = match cy {
        Cuts::No => return Err(bad("hardware.err.board_bed", Some(json!({"bed": r6(n(f, "bedD"))})))),
        Cuts::Many => None,
        Cuts::Places(v) => Some(v),
    };
    let (Some(cuts_x), Some(cuts_y)) = (cuts_x, cuts_y) else {
        return Err(bad("hardware.err.board_pieces", Some(json!({"max": BOARD_MAX_PIECES}))));
    };
    if (cuts_x.len() + 1) as f64 * (cuts_y.len() + 1) as f64 > BOARD_MAX_PIECES {
        return Err(bad("hardware.err.board_pieces", Some(json!({"max": BOARD_MAX_PIECES}))));
    }
    let mut xs = vec![-width / 2.0];
    xs.extend(&cuts_x);
    xs.push(width / 2.0);
    let mut ys = vec![-height / 2.0];
    ys.extend(&cuts_y);
    ys.push(height / 2.0);
    let mut pieces: Vec<Piece> = Vec::new();
    for row in 0..ys.len() - 1 {
        for col in 0..xs.len() - 1 {
            let (x0, x1, y0, y1) = (xs[col], xs[col + 1], ys[row], ys[row + 1]);
            let cnt = screws.iter().filter(|q| q[0] > x0 && q[0] < x1 && q[1] > y0 && q[1] < y1).count();
            pieces.push(Piece { x0, x1, y0, y1, screws: cnt as f64, col: col as f64, row: row as f64 });
        }
    }
    let mut openings: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut saved = 0.0;
    if let Some(o) = f.get("openings") {
        let at = At {
            radius,
            sides,
            holes: holes.clone(),
            half: [half_x, half_y],
            rs,
            bosses: screws.clone(),
            boss_r: hole.map_or(0.0, |h| js::max(boss_r, h.dk / 2.0)),
            cuts_x: cuts_x.clone(),
            cuts_y: cuts_y.clone(),
        };
        let cut = boardopenings::board_openings(o, f, &at).map_err(|e| {
            let a = jv::arr(Some(&e));
            json!([a.first().cloned().unwrap_or(Value::Null), a.get(1).cloned().unwrap_or(Value::Null)])
        })?;
        saved = 100.0 * cut.area / (width * height - (4.0 - std::f64::consts::PI) * radius * radius);
        for q in &cut.openings {
            triangles += 4.0 * q.len() as f64;
        }
        openings = cut.openings;
        if triangles > BOARD_MAX_TRIANGLES {
            return Err(bad("hardware.err.board_triangles", Some(json!({"max": BOARD_MAX_TRIANGLES}))));
        }
    }
    let step = |at: &[f64], by: f64| -> Option<[f64; 2]> {
        let list: Vec<f64> = at.windows(2).map(|w| (w[1] - w[0]) * by).collect();
        if list.is_empty() {
            None
        } else {
            Some([r6(list.iter().copied().fold(f64::INFINITY, f64::min)), r6(list.iter().copied().fold(f64::NEG_INFINITY, f64::max))])
        }
    };
    Ok(Plan {
        nx,
        ny,
        radius,
        holes,
        left_out,
        step_u: step(&is, s),
        step_v: step(&js_, sv),
        screws,
        hole,
        boss_d,
        boss_r,
        slot: if is_slot { Some([dw, dh, s, sv]) } else { None },
        cuts_x,
        cuts_y,
        moved,
        extra,
        pieces,
        openings,
        saved,
        triangles,
    })
}

/// `usesBoardOpenings(part)`: a board with openings (written only then).
pub fn uses_board_openings(part: &Value) -> bool {
    jv::arr(part.get("features"))
        .iter()
        .any(|f| jv::s(f, "type") == "hardware" && jv::s(f, "kind") == "boardpanel" && jv::truthy(f.get("openings")))
}
