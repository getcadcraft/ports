//! The assembly drawing of drawings.js of DetailCraft 0.17.0, on the 0.17 sheet builder (`drawings_sheet17.rs`): `assemblyGeometry` (a rolled main part taken as cut,
//! a built-up plate main part face on, holes with their slots, groove welds with where they open, welds along a plate's edge), `assemblySheet` (front, top and end views
//! with hidden lines, rows of dimensions the tracker can move, weld symbols, the part list, the loose bolts and the notes) and `view3d` (the whole assembly in the
//! largest room left). `drawings.rs` still has the 0.16 assembly sheet; nothing there calls this.

use crate::build::{Built, Hole, Part};
use crate::connections::Weld;
use crate::cope::{Cope, cope_in, cope_sloped, fillet_loop, push_notch};
use crate::dim_adjust::ConnRef;
use crate::dim_style::{dim_style, off_notes, spread as far};
use crate::dimrows::{Row, row_h, spacings};
use crate::display::To;
use crate::drawings::{BoxP, SCALES, hull, pick_scale, runs_behind, uniq};
use crate::drawings_017::{hole_spot, weld_look, weld_words, wsz};
use crate::drawings_sheet17::{Item17, PO, S17, Sheet17, WeldOpts, frame_of_sheet, side_row, style, text_box};
use crate::edge_weld::{EdgeWeld, PlateRef, edge_weld_path};
use crate::end_cut::{CutPart, EndCut, end_cut_notes};
use crate::freeroom::{Rect, free_room};
use crate::geom::{V3, add, cross, dot, mul, norm, sub, to_local, to_world};
use crate::i18n::{F, t, t0};
use crate::js::{acos, max, max_of, min, min_of, num_to_string, round, to_fixed};
use crate::marks::{AsmRow, Marks};
use crate::pdf::text_width;
use crate::plate_shape::{tessellate, world_corners, world_loops};
use crate::sheet_units::{head_text, len_text, plate_text, size_text, tenth_text, weight_text};
use crate::slot::{SlotHole, hole_size, slot_dir, slot_ring};
use crate::solidview::{ViewInput, part_solid, part_value, view_of_step};
use serde_json::{Value, json};
use std::f64::consts::PI;

/// What `drawingSet` sets for the sheets it makes: `asmDims` ('plates' = where the attached parts go, the holes being on each part's drawing), `asm3d` and
/// `hiddenLines`.
#[derive(Clone, Copy, Debug)]
pub struct AsmOpts {
    pub plates_only: bool,
    pub view3d: bool,
    pub hidden_lines: bool,
}
impl Default for AsmOpts {
    fn default() -> AsmOpts {
        AsmOpts { plates_only: false, view3d: true, hidden_lines: true }
    }
}

/// A part's section as the assembly views read it: the profile's, or (a plate seen face on) the strip `faceSection` makes.
#[derive(Clone, Debug)]
pub struct Sec {
    pub kind: String,
    pub width: f64,
    pub depth: f64,
    pub t: f64,
    pub tw: f64,
    pub tf: f64,
    pub loops: Vec<Vec<[f64; 2]>>,
}
/// `faceSection(t, lo, hi)`: a plate's cross-section seen along it, for the face-on assembly views: t wide, from v = lo to hi.
pub fn face_section(tk: f64, lo: f64, hi: f64) -> Sec {
    Sec {
        kind: "PL".into(),
        width: tk,
        depth: hi - lo,
        t: tk,
        tw: f64::NAN,
        tf: f64::NAN,
        loops: vec![vec![[-tk / 2.0, lo], [tk / 2.0, lo], [tk / 2.0, hi], [-tk / 2.0, hi]]],
    }
}
fn sec_of(p: &Part) -> Sec {
    let q = &p.profile;
    Sec { kind: q.kind.clone(), width: q.width, depth: q.depth, t: q.t(), tw: q.tw(), tf: q.tf(), loops: q.loops.clone() }
}

/// A plate (or part) of an assembly, as a box in the main part's frame.
#[derive(Clone, Debug)]
pub struct AsmBox17 {
    pub part: usize,
    pub id: String,
    pub conn: Option<String>,
    pub pts: Vec<V3>,
    pub mark: Option<String>,
    pub center: V3,
}
/// A hole in the main part's frame: `{ part, conn, c, a, t, d, size, run?, along? }`.
#[derive(Clone, Debug)]
pub struct AsmHole17 {
    pub part_id: String,
    pub conn: Option<String>,
    pub c: V3,
    pub a: V3,
    pub t: f64,
    pub d: f64,
    pub size: String,
    pub run: Option<f64>,
    pub along: Option<V3>,
}
/// A fillet along a plate's edge (FX.1358).
#[derive(Clone, Debug)]
pub struct AsmEdge17 {
    pub size: f64,
    pub length: f64,
    pub side: &'static str,
    pub tip: V3,
    pub mark: Option<String>,
}
/// What `assemblyGeometry` gives.
#[derive(Clone, Debug)]
pub struct Asm17 {
    /// the main part, taken as cut when it is rolled
    pub main: Part,
    pub subs: Vec<usize>,
    pub boxes: Vec<AsmBox17>,
    pub holes: Vec<AsmHole17>,
    pub bolts: Vec<usize>,
    pub welds: Vec<usize>,
    pub edge: Vec<AsmEdge17>,
    pub ext: [[f64; 2]; 3],
    pub face: bool,
    pub section: Sec,
}

/// curve.js `straight(part)`: the part as cut before rolling: its length the developed length, its holes, copes and end cuts measured along the center line.
pub fn straight(p: &Part) -> Part {
    let Some(c) = p.shaped.curve.as_ref() else { return p.clone() };
    let sx = |x: f64| crate::curve::arc_between(c, 0.0, x);
    let mut q = p.clone();
    q.length = c.dev;
    q.frame.len = c.dev;
    for h in &mut q.holes {
        h.x = sx(h.x);
    }
    for k in &mut q.cuts {
        if k.kind == "cope" {
            k.length = if k.end == "start" { sx(k.length) } else { c.dev - sx(p.length - k.length) };
        }
    }
    if let Some(e) = &mut q.end_cuts
        && let Some(f) = &mut e.end
    {
        f.x0 += c.dev - p.length;
    }
    q
}

/// `boxCorners(part, t0, t1)` of 0.17: a shaped plate's own corners, a plane-cut end (mitre) with each corner on its cut face.
pub fn box_corners17(part: &Part, t0: f64, t1: f64) -> Vec<V3> {
    if part.outline.is_some() && t0 < 1e-3 && t1 > part.length - 1e-3 {
        return world_corners(&part_value(part));
    }
    let (w, d) = (part.profile.width / 2.0, part.profile.depth / 2.0);
    let ec = part.end_cuts.as_ref();
    let at = |tt: f64, u: f64, v: f64| {
        if ec.is_some_and(|e| e.start.is_some()) && tt.abs() < 1e-9 {
            part.end_x("start", u, v)
        } else if ec.is_some_and(|e| e.end.is_some()) && (tt - part.length).abs() < 1e-9 {
            part.end_x("end", u, v)
        } else {
            tt
        }
    };
    let mut out = Vec::with_capacity(8);
    for tt in [t0, t1] {
        for [u, v] in [[-w, -d], [w, -d], [w, d], [-w, d]] {
            out.push(to_world(&part.frame, at(tt, u, v), u, v, part.voff));
        }
    }
    out
}

/// What `holeGeom(part, h)` of 0.17 gives: a hole's center (world), axis (world, unit) and the thickness it goes through, with a slot's run and direction.
#[derive(Clone, Copy, Debug)]
pub struct HoleG17 {
    pub c: V3,
    pub axis: V3,
    pub t: f64,
    pub d: f64,
    pub run: Option<f64>,
    pub along: Option<V3>,
}
/// `holeGeom(part, h)`.
pub fn hole_geom17(part: &Part, h: &Hole) -> HoleG17 {
    let s = hole_spot(&part.profile, &h.face, h.y, h.wall);
    let f = &part.frame;
    let (run, along) = match h.slot {
        Some(sl) => {
            let [c, q] = slot_dir(sl);
            (Some(sl.run), Some(add(mul(f.x, c), mul(if h.face == "web" { f.v } else { f.u }, q))))
        }
        None => (None, None),
    };
    HoleG17 { c: to_world(f, h.x, s.u, s.v, part.voff), axis: if s.axis == 'u' { f.u } else { f.v }, t: s.t, d: h.d, run, along }
}

fn slot_hole(h: &Hole) -> SlotHole {
    SlotHole { x: h.x, y: h.y, d: h.d, slot: h.slot, wall: h.wall, sh: false }
}

/// `assemblyGeometry(built, marks, mainId, edgeWelds)`: everything in an assembly in the main part's own frame. Local coordinates [x, u, v]: x along the main
/// part from its cut start, (u, v) from its section center.
pub fn assembly_geometry17(built: &Built, marks: &Marks, main_id: &str, edge_welds: &[EdgeWeld]) -> Option<Asm17> {
    let mi = *built.by_id.get(main_id)?;
    let as_built = built.parts.get(mi)?;
    let main = straight(as_built);
    let subs: Vec<usize> =
        built.parts.iter().enumerate().filter(|(_, p)| p.id != main_id && marks.asm_of(&p.id) == Some(main_id)).map(|(i, _)| i).collect();
    let f = main.frame;
    // FX.852: a plate that is the main part of a built-up member (or has its own outline) is drawn with its face to the front: the view's (x, u, v) is the plate's (x, −v, u)
    let face = main.kind == "plate" && main.conn.is_none() && (main.outline.is_some() || (!subs.is_empty() && main.asm_as.is_some()));
    let loc = |w: V3| {
        let l = to_local(&f, w, main.voff);
        if face { [l.x, -l.v, l.u] } else { [l.x, l.u, l.v] }
    };
    let dir = |a: V3| if face { [dot(a, f.x), -dot(a, f.v), dot(a, f.u)] } else { [dot(a, f.x), dot(a, f.u), dot(a, f.v)] };
    let middle = |p: &Part| loc(to_world(&p.frame, p.length / 2.0, 0.0, 0.0, p.voff));
    let shift = |i: usize, p: &Part| -> f64 {
        match (&as_built.shaped.curve, subs.contains(&i)) {
            (Some(c), true) => {
                let x = middle(p)[0];
                crate::curve::along_part(as_built.length, Some(c), x) - x
            }
            _ => 0.0,
        }
    };
    let on = |sh: f64, q: V3| if sh != 0.0 { [q[0] + sh, q[1], q[2]] } else { q };
    let mut boxes = Vec::new();
    for &i in &subs {
        let Some(p) = built.parts.get(i) else { continue };
        let sh = shift(i, p);
        boxes.push(AsmBox17 {
            part: i,
            id: p.id.clone(),
            conn: p.conn.clone(),
            pts: box_corners17(p, 0.0, p.length).into_iter().map(|q| on(sh, loc(q))).collect(),
            mark: marks.part_mark(&p.id).map(str::to_string),
            center: on(sh, middle(p)),
        });
    }
    let mut holes = Vec::new();
    let mut each: Vec<(usize, &Part, f64)> = Vec::new();
    let main_ref = &main;
    each.push((mi, main_ref, 0.0));
    for &i in &subs {
        if let Some(p) = built.parts.get(i) {
            each.push((i, p, shift(i, p)));
        }
    }
    for (_, p, sh) in &each {
        for h in &p.holes {
            let g = hole_geom17(p, h);
            holes.push(AsmHole17 {
                part_id: p.id.clone(),
                conn: h.conn.as_deref().map(str::to_string).or_else(|| p.conn.clone()),
                c: on(*sh, loc(g.c)),
                a: dir(g.axis),
                t: g.t,
                d: g.d,
                size: hole_size(&slot_hole(h)).text(),
                run: g.run,
                along: g.along.map(dir),
            });
        }
    }
    let conns: Vec<&str> =
        subs.iter().filter_map(|&i| built.parts.get(i)).filter_map(|p| p.conn.as_deref()).filter(|c| !c.is_empty()).collect();
    let bolts: Vec<usize> = built
        .bolts
        .iter()
        .enumerate()
        .filter(|(_, b)| b.conn.as_deref().is_some_and(|c| conns.contains(&c)) || b.also.as_deref().is_some_and(|c| conns.contains(&c)))
        .map(|(i, _)| i)
        .collect();
    let mut ids: Vec<&str> = vec![main_id];
    ids.extend(subs.iter().filter_map(|&i| built.parts.get(i)).map(|p| p.id.as_str()));
    let welds: Vec<usize> =
        built.welds.iter().enumerate().filter(|(_, w)| w.between.iter().all(|x| ids.contains(&x.as_str()))).map(|(i, _)| i).collect();
    let pd = if face { face_section(main.profile.t(), -main.profile.b() / 2.0, main.profile.b() / 2.0) } else { sec_of(&main) };
    let mut all: Vec<V3> = vec![[0.0, -pd.width / 2.0, -pd.depth / 2.0], [main.length, pd.width / 2.0, pd.depth / 2.0]];
    for b in &boxes {
        all.extend(b.pts.iter().copied());
    }
    let ext = [0, 1, 2].map(|k| [min_of(all.iter().map(|p| p[k])), max_of(all.iter().map(|p| p[k]))]);
    let mut edge = Vec::new();
    for w in edge_welds.iter().filter(|w| ids.contains(&w.on.as_str())) {
        let Some(p) = built.get(&w.on) else { continue };
        let pr = PlateRef {
            outline: p.outline.as_ref(),
            length: p.length,
            b: p.profile.b(),
            t: p.profile.t(),
            frame: &p.frame,
            voff: p.voff,
            is_plate: p.kind == "plate",
        };
        if let Some(q) = edge_weld_path(&pr, w) {
            edge.push(AsmEdge17 {
                size: w.size,
                length: q.length,
                side: w.side,
                tip: loc(q.mid),
                mark: marks.part_mark(&w.on).map(str::to_string),
            });
        }
    }
    Some(Asm17 { main, subs, boxes, holes, bolts, welds, edge, ext, face, section: pd })
}

/// `paintArea(part)` of 0.17 (m²): a shaped plate by its outline, any other part by its section's perimeter and the length it is cut to.
pub fn paint_area17(p: &Part) -> f64 {
    match &p.outline {
        Some(o) => (2.0 * crate::plate_shape::outline_area(o) + crate::plate_shape::outline_perimeter(o) * p.profile.t()) / 1e6,
        None => p.profile.perimeter * p.cut_length() / 1e6,
    }
}

/// `w.open` is truthy: a groove weld says which way its bevel opens (a vector), or says only that it does.
fn is_open(w: &Weld) -> bool {
    w.open || w.x.open_dir.is_some()
}

fn ratio(n: f64) -> String {
    format!("1:{}", num_to_string(n))
}
fn fmt(v: f64) -> String {
    num_to_string(round(v))
}
fn fmt1(v: f64) -> String {
    num_to_string(round(v * 10.0) / 10.0)
}

/// `drawHidden(S, pts, style, closed, occluders, hidden)`: a polyline with its runs behind occluders left out (hidden = None) or in the hidden style.
fn draw_hidden(
    s: &mut S17,
    hidden_on: bool,
    pts: Vec<[f64; 2]>,
    pen: &crate::display::Pen,
    closed: bool,
    occluders: &[Vec<[f64; 2]>],
    hidden: Option<&crate::display::Pen>,
) {
    let po = |c: bool| if c { PO::pen(pen).closed() } else { PO::pen(pen) };
    if occluders.is_empty() || !hidden_on {
        s.p(pts, po(closed));
        return;
    }
    let runs = runs_behind(&pts, closed, occluders);
    if runs.iter().all(|r| !r.hidden) {
        s.p(pts, po(closed));
        return;
    }
    for r in runs {
        if !r.hidden {
            s.p(r.pts, po(false));
        } else if let Some(h) = hidden {
            s.p(r.pts, PO::pen(h));
        }
    }
}

/// `drawHoles(S, holes, i, j, k, Fi, Fj, r)`: holes seen along their axis (a ring, or a slot's ring, with the center lines) or from the side (the sides and the axis).
#[allow(clippy::too_many_arguments)]
fn draw_holes17(s: &mut S17, holes: &[AsmHole17], i: usize, j: usize, k: usize, fi: &dyn Fn(f64) -> f64, fj: &dyn Fn(f64) -> f64, r: f64) {
    for h in holes {
        let a = h.a;
        let c = [fi(h.c[i]), fj(h.c[j])];
        if a[k].abs() > 0.99 {
            let rr = max(0.5, h.d / 2.0 * r);
            let half = h.run.map_or(0.0, |run| run / 2.0 * r);
            let e = h.along.map_or([0.0, 0.0], |al| [al[i], al[j]]);
            let rx = rr + 1.0 + half * e[0].abs();
            let ry = rr + 1.0 + half * e[1].abs();
            if h.run.is_some() {
                s.p(slot_ring(c, rr, half, e, 8), PO::w(0.3).closed());
            } else {
                s.c(c, rr, 0.3, false);
            }
            s.p(vec![[c[0] - rx, c[1]], [c[0] + rx, c[1]]], PO::pen(&style::center()));
            s.p(vec![[c[0], c[1] - ry], [c[0], c[1] + ry]], PO::pen(&style::center()));
        } else if a[k].abs() < 0.01 {
            let (ai, aj) = (a[i], a[j]);
            let half = h.t / 2.0;
            let rad = h.d / 2.0
                + match (h.run, h.along) {
                    (Some(run), Some(al)) => run / 2.0 * (al[j] * ai - al[i] * aj).abs(),
                    _ => 0.0,
                };
            let pp = |sv: f64, n: f64| [fi(h.c[i] + ai * sv - aj * n), fj(h.c[j] + aj * sv + ai * n)];
            for n in [-rad, rad] {
                s.p(vec![pp(-half, n), pp(half, n)], PO::pen(&style::hidden()));
            }
            s.p(vec![pp(-half - 2.0 / r * 0.5, 0.0), pp(half + 2.0 / r * 0.5, 0.0)], PO::pen(&style::center()));
        }
    }
}

/// `sideRow` and `rowH` are in `drawings_sheet17.rs` / `dimrows.rs`; this is the row of heights beside a view.
fn wrapped(text: &str, w: f64, h: f64) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match out.last_mut() {
            Some(last) if text_width(&format!("{last} {word}"), h, false) <= w => {
                last.push(' ');
                last.push_str(word);
            }
            _ => {
                let first = out.is_empty();
                out.push(if first { word.to_string() } else { format!("   {word}") });
            }
        }
    }
    out
}

/// What `assemblySheet` returns: `{ id, kind: 'assembly', title, scale, S, sortKey, asm }`.
pub struct AsmSheet17 {
    pub id: String,
    pub title: String,
    pub scale: String,
    pub s: S17,
    pub asm: Asm17,
}

/// `view3d(S, G)`: the whole assembly seen from its start, front and top, in the largest room left on the sheet; none when it would be too small to help. Put on
/// last, so nothing else moves, and left out of the sheet's content hash.
fn view3d17(s: &mut S17, g: &Asm17, built: &Built) {
    let main = &g.main;
    let f = main.frame;
    let (x, front, up) = if g.face { (f.x, f.v, f.u) } else { (f.x, mul(f.u, -1.0), f.v) };
    let n = norm(add(add(mul(x, -0.55), front), mul(up, 0.6)));
    let u = norm(sub(up, mul(n, dot(up, n))));
    let r = cross(u, n);
    let o = f.o;
    let mut solids = vec![part_solid(main)];
    for &i in &g.subs {
        if let Some(p) = built.parts.get(i) {
            solids.push(part_solid(p));
        }
    }
    let pts: Vec<V3> = solids
        .iter()
        .flat_map(|sd| sd.faces.iter().flat_map(|q| q.loops.first().cloned().unwrap_or_default()))
        .map(|p| sub(p, o))
        .collect();
    let at = |d: V3| {
        let v: Vec<f64> = pts.iter().map(|p| dot(*p, d)).collect();
        [min_of(v.iter().copied()), max_of(v.iter().copied())]
    };
    let [x0, x1] = at(r);
    let [y0, y1] = at(u);
    let (w, h) = (x1 - x0, y1 - y0);
    let sheet = s.sheet;
    let scale_for = |rw: f64, rh: f64| SCALES.iter().copied().find(|n| w / n <= rw - 8.0 && h / n <= rh - 13.0);
    let mut boxes: Vec<Rect> = Vec::new();
    for it in &s.items {
        let b = match it {
            Item17::Text { s: txt, x, y, h, align, rot, bold, .. } => {
                let b = text_box(txt, *x, *y, *h, To { align, rot: *rot, bold: *bold });
                BoxP { x0: b.x0, x1: b.x1, y0: b.y0, y1: b.y1 }
            }
            Item17::Circle { c, r, .. } => BoxP { x0: c[0] - r, x1: c[0] + r, y0: c[1] - r, y1: c[1] + r },
            Item17::Path { pts, .. } => BoxP {
                x0: min_of(pts.iter().map(|p| p[0])),
                x1: max_of(pts.iter().map(|p| p[0])),
                y0: min_of(pts.iter().map(|p| p[1])),
                y1: max_of(pts.iter().map(|p| p[1])),
            },
        };
        if b.x1 - b.x0 < sheet.w - 25.0 || b.y1 - b.y0 < sheet.h - 25.0 {
            boxes.push(Rect { x0: b.x0, y0: b.y0, x1: b.x1, y1: b.y1 });
        }
    }
    if sheet.strip == 0.0 {
        boxes.push(Rect { x0: sheet.w - 282.0, x1: sheet.w, y0: 0.0, y1: 54.0 });
    }
    let area = Rect { x0: 13.0, y0: 13.0, x1: sheet.w - 13.0, y1: sheet.h - 13.0 };
    let score = |rw: f64, rh: f64| match scale_for(rw, rh) {
        Some(n) if max(w, h) / n >= 45.0 => 1e6 / n + min(rw * rh, 9e4) / 1e5,
        _ => 0.0,
    };
    let Some(room) = free_room(&boxes, &area, &score) else { return };
    let Some(nn) = scale_for(room.x1 - room.x0, room.y1 - room.y0) else { return };
    let (cx, cy) = ((room.x0 + room.x1) / 2.0, (room.y0 + room.y1) / 2.0 - 2.5);
    let m = |p: [f64; 2]| [cx + (p[0] - (x0 + x1) / 2.0) / nn, cy + (p[1] - (y0 + y1) / 2.0) / nn];
    let first = s.items.len();
    let out = view_of_step(
        &solids,
        &ViewInput { o, r, u, n, win: [x0 - 50.0, x1 + 50.0, y0 - 50.0, y1 + 50.0], near: f64::INFINITY },
        max(5.0, nn),
    );
    for l in &out.lines {
        s.p(l.iter().map(|&p| m(p)).collect(), PO::pen(&style::thin()));
    }
    s.t(&t0("sheet.view.3d"), cx, cy + h / nn / 2.0 + 3.0, 2.4, To::center().bold(), Default::default());
    for k in first..s.items.len() {
        s.refd.insert(k);
    }
}

fn prep_value(p: &Part, built_json: &Value) -> Value {
    let _ = built_json;
    let mut v = crate::build::part_json(p);
    if let Some(o) = v.as_object_mut() {
        o.insert("profile".into(), json!({ "kind": p.profile.kind, "t": p.profile.t(), "b": p.profile.b() }));
        o.insert("preps".into(), Value::Array(p.shaped.preps.clone()));
        if let Some(eb) = &p.shaped.end_bevels {
            o.insert(
                "endBevels".into(),
                json!({ "start": eb[0].clone().unwrap_or(Value::Null), "end": eb[1].clone().unwrap_or(Value::Null) }),
            );
        }
    }
    v
}

/// `assemblySheet(built, marks, row, i, edgeWelds)`.
pub fn assembly_sheet17(
    built: &Built,
    marks: &Marks,
    row: &AsmRow,
    i: usize,
    edge_welds: &[EdgeWeld],
    sheet: Sheet17,
    opts: &AsmOpts,
) -> Option<AsmSheet17> {
    let g = assembly_geometry17(built, marks, row.ids.first()?, edge_welds)?;
    // FX.1358: pieces of one mark may carry different edge welds (the mark does not tell them apart): the sheet says so
    let sig = |id: &str| -> Vec<String> {
        let mut v: Vec<String> = assembly_geometry17(built, marks, id, edge_welds)
            .map(|a| a.edge.iter().map(|w| format!("{},{},{}", num_to_string(w.size), round(w.length), w.side)).collect())
            .unwrap_or_default();
        v.sort();
        v
    };
    let edge_differs = !edge_welds.is_empty() && row.ids.len() > 1 && {
        let sigs: Vec<Vec<String>> = row.ids.iter().map(|id| sig(id)).collect();
        sigs.iter().any(|s| Some(s) != sigs.first())
    };
    let main = &g.main;
    let (boxes, holes, ext, face) = (&g.boxes, &g.holes, g.ext, g.face);
    let p = &g.section;
    let l = main.length;
    let part_mark = |id: &str| marks.part_mark(id).map(str::to_string);
    let mark_or_undef = |id: &str| marks.part_mark(id).unwrap_or("undefined").to_string();
    let main_id = main.id.clone();
    // FX.852: a face-on main plate's own corners (x, height), and the heights it has at its two ends
    let face_loops: Vec<Vec<[f64; 2]>> = if face {
        world_loops(&part_value(main), 0.0, 3.0)
            .iter()
            .map(|lp| {
                lp.iter()
                    .map(|&w| {
                        let q = to_local(&main.frame, w, main.voff);
                        [q.x, q.u]
                    })
                    .collect()
            })
            .collect()
    } else {
        Vec::new()
    };
    let corners: Vec<[f64; 2]> = if face {
        match &main.outline {
            Some(o) => {
                let pt = |q: &Value| -> [f64; 2] {
                    let g = |k: usize| q.get(k).map_or(f64::NAN, crate::js::to_number);
                    [g(0), g(1)]
                };
                let mut v: Vec<[f64; 2]> = o.get("pts").and_then(Value::as_array).map(|a| a.iter().map(pt).collect()).unwrap_or_default();
                if let Some(inner) = o.get("inner").and_then(Value::as_array) {
                    for lp in inner {
                        if let Some(a) = lp.as_array() {
                            v.extend(a.iter().map(pt));
                        }
                    }
                }
                v
            }
            None => vec![[0.0, -p.depth / 2.0], [l, p.depth / 2.0]],
        }
    } else {
        Vec::new()
    };
    let end_span = |end: &str| -> [f64; 2] {
        let at: Vec<f64> = corners.iter().filter(|q| if end == "start" { q[0] < 0.5 } else { q[0] > l - 0.5 }).map(|q| q[1]).collect();
        if at.len() > 1 { [min_of(at.iter().copied()), max_of(at.iter().copied())] } else { [-p.depth / 2.0, p.depth / 2.0] }
    };
    let mut s = S17::new(sheet);
    frame_of_sheet(&mut s);
    let [ex, eu, ev] = ext;
    // the layout from the sheet: rooms grow with k, dimension gaps stay; on a long low sheet (a custom size) the length keeps to what the height has room for
    let (k, w_, hs) = (sheet.k, sheet.w, sheet.h);
    let room_x = min(w_, 1.6 * hs) - 28.0 - 62.0 * k - 68.0;
    let room_v = 48.0 * k;
    let room_u = 32.0 * k;
    let nx = pick_scale(ex[1] - ex[0], room_x);
    let (mut nv, mut nu) = (nx, nx);
    if (ev[1] - ev[0]) / nx < 20.0 {
        nv = pick_scale(ev[1] - ev[0], room_v);
    }
    if (eu[1] - eu[0]) / nx < 15.0 {
        nu = pick_scale(eu[1] - eu[0], room_u);
    }
    let x0 = 28.0;
    let xx = move |x: f64| x0 + (x - ex[0]) / nx;
    let yb = if k > 1.0 { hs - 50.0 - (ev[1] - ev[0]) / nv } else { hs - 105.0 * k };
    let yf = move |v: f64| yb + (v - ev[0]) / nv;
    let ds = dim_style();
    let no_holes = opts.plates_only || !ds.holes;
    let tol = if face { 2.0 } else { 0.5 };
    let drilled: Vec<&AsmHole17> = if no_holes { Vec::new() } else { holes.iter().collect() };
    let across: Vec<&AsmHole17> = drilled.iter().copied().filter(|h| h.a[0].abs() < 0.5).collect();
    let span = |b: &AsmBox17| [min_of(b.pts.iter().map(|q| q[0])), max_of(b.pts.iter().map(|q| q[0]))];
    let edge_of = |[a, b]: [f64; 2]| if b - a < 30.0 && a > 0.5 && b < l - 0.5 { vec![a] } else { vec![a, b] };
    let few = |list: Vec<f64>| if list.len() <= 12 { list } else { Vec::new() };
    let edges: Vec<&AsmBox17> = if ds.edges { boxes.iter().collect() } else { Vec::new() };
    let outline: Vec<f64> = if ds.edges { few(corners.iter().map(|q| q[0]).collect()) } else { Vec::new() };
    let mut all_v = vec![ex[0], ex[1]];
    for b in &edges {
        all_v.extend(if opts.plates_only { edge_of(span(b)) } else { span(b).to_vec() });
    }
    all_v.extend(across.iter().map(|h| h.c[0]));
    all_v.extend(outline.iter().copied());
    let all = uniq(all_v, tol);
    let tight = {
        let sp = spacings(&all, ds.group);
        let n = sp.len();
        sp.iter().enumerate().filter(|(i, _)| *i > 0 && i + 1 < n).any(|(_, s)| (s.b - s.a) / nx < text_width(&s.label, ds.h, false) + 1.0)
    };
    struct RowX {
        name: Option<&'static str>,
        vals: Vec<f64>,
    }
    let rows_x: Vec<RowX> = if !tight {
        vec![RowX { name: None, vals: all.clone() }]
    } else {
        let mut plates = vec![ex[0], ex[1]];
        for b in &edges {
            plates.extend(edge_of(span(b)));
        }
        plates.extend(outline.iter().copied());
        let mut holes_v = vec![ex[0], ex[1]];
        holes_v.extend(across.iter().filter(|h| h.part_id == main_id).map(|h| h.c[0]));
        vec![RowX { name: Some("plates"), vals: uniq(plates, tol) }, RowX { name: Some("holes"), vals: uniq(holes_v, tol) }]
            .into_iter()
            .filter(|r| r.vals.len() > 2)
            .collect()
    };
    // the connections a row of stations measures (dim-adjust.js using): the plates whose faces and the holes whose centres are on it
    let conns_at = |vals: &[f64], ax: usize, hs_: &[&AsmHole17], bs: &[&AsmBox17], mir: f64| -> Vec<ConnRef> {
        let mut out: Vec<(f64, String)> = Vec::new();
        for b in bs {
            if let Some(c) = b.conn.as_ref().filter(|c| !c.is_empty()) {
                for q in &b.pts {
                    for &sv in vals {
                        if (sv - mir * q[ax]).abs() <= tol {
                            out.push((sv, c.clone()));
                        }
                    }
                }
            }
        }
        for h in hs_ {
            if let Some(c) = h.conn.as_ref().filter(|c| !c.is_empty()) {
                for &sv in vals {
                    if (sv - mir * h.c[ax]).abs() <= tol {
                        out.push((sv, c.clone()));
                    }
                }
            }
        }
        let mut seen: Vec<String> = Vec::new();
        let mut res = Vec::new();
        for (sv, c) in out {
            let key = format!("{}|{}", num_to_string(round(sv * 10.0)), c);
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            res.push(ConnRef::At(sv, c));
        }
        res
    };
    let any_wide = rows_x.iter().any(|r| r.vals.len() > 2);
    let yt = yb - if any_wide { far(14.0 + 16.0 * rows_x.len() as f64) } else { far(24.0) };
    let ytf = move |u: f64| yt - (eu[1] - u) / nu;
    s.track.frame("front", &xx, &yf, [xx(ex[0]), yf(ev[0]), xx(ex[1]), yf(ev[1])]);
    s.track.frame("top", &xx, &ytf, [xx(ex[0]), ytf(eu[0]), xx(ex[1]), ytf(eu[1])]);
    let band = min(104.0, yt - room_u - 8.0);
    let (main_mark, asm_mark) = (row.main.as_str(), row.mark.as_str());

    // ---- front view (looking at the web): main outline with copes, flange lines, plates, holes ----
    let cope = |end: &str, side: &str| main.cuts.iter().find(|c| c.kind == "cope" && c.end == end && c.side == side);
    let cp = |c: &crate::state::Cut| Cope { length: c.length, depth: c.depth, depth_in: c.depth_in, r: c.r };
    let h2 = p.depth / 2.0;
    let mut notch: Vec<[f64; 2]> = Vec::new();
    let mut rr: Vec<f64> = Vec::new();
    let (bs, be, te, ts) = (cope("start", "bottom"), cope("end", "bottom"), cope("end", "top"), cope("start", "top"));
    let xs0 = |v: f64| main.end_x("start", 0.0, v);
    let xs1 = |v: f64| main.end_x("end", 0.0, v);
    match bs {
        Some(c) => {
            let k = cp(c);
            push_notch(&mut notch, &mut rr, &k, [0.0, -h2 + c.depth], [c.length, -h2 + cope_in(&k)], [c.length, -h2]);
        }
        None => {
            notch.push([xs0(-h2), -h2]);
            rr.push(0.0);
        }
    }
    match be {
        Some(c) => {
            let k = cp(c);
            push_notch(&mut notch, &mut rr, &k, [l - c.length, -h2], [l - c.length, -h2 + cope_in(&k)], [l, -h2 + c.depth]);
        }
        None => {
            notch.push([xs1(-h2), -h2]);
            rr.push(0.0);
        }
    }
    match te {
        Some(c) => {
            let k = cp(c);
            push_notch(&mut notch, &mut rr, &k, [l, h2 - c.depth], [l - c.length, h2 - cope_in(&k)], [l - c.length, h2]);
        }
        None => {
            notch.push([xs1(h2), h2]);
            rr.push(0.0);
        }
    }
    match ts {
        Some(c) => {
            let k = cp(c);
            push_notch(&mut notch, &mut rr, &k, [c.length, h2], [c.length, h2 - cope_in(&k)], [0.0, h2 - c.depth]);
        }
        None => {
            notch.push([xs0(h2), h2]);
            rr.push(0.0);
        }
    }
    let loop3: Vec<[f64; 3]> = fillet_loop(&notch, Some(&rr)).iter().map(|q| [q[0], q[1], q.get(2).copied().unwrap_or(0.0)]).collect();
    let out: Vec<[f64; 2]> = tessellate(&loop3, 7.5);
    let thick_closed = || PO::pen(&style::thick()).closed();
    if face {
        for lp in &face_loops {
            s.p(lp.iter().map(|&[x, v]| [xx(x), yf(v)]).collect(), thick_closed());
        }
    } else {
        s.p(out.iter().map(|&[x, v]| [xx(x), yf(v)]).collect(), thick_closed());
    }
    let out_p: Vec<[f64; 2]> = out.iter().map(|&[x, v]| [xx(x), yf(v)]).collect();
    s.region(&format!("part:{}", main.id), &out_p);
    let inner = if p.kind == "I" || p.kind == "C" {
        p.tf
    } else if p.kind == "RHS" || p.kind == "CHS" {
        p.t
    } else {
        0.0
    };
    if inner != 0.0 && !inner.is_nan() {
        for side in ["top", "bottom"] {
            let v = if side == "top" { h2 - inner } else { -h2 + inner };
            let (a, b) = (cope("start", side), cope("end", side));
            let xa = match a {
                Some(a) if min(a.depth, cope_in(&cp(a))) > inner => a.length,
                _ => xs0(v),
            };
            let xb = match b {
                Some(b) if min(b.depth, cope_in(&cp(b))) > inner => l - b.length,
                _ => xs1(v),
            };
            if xb > xa {
                s.p(
                    vec![[xx(xa), yf(v)], [xx(xb), yf(v)]],
                    PO::pen(&if p.kind == "I" || p.kind == "C" { style::outline() } else { style::hidden() }),
                );
            }
        }
    }
    s.p(vec![[xx(ex[0]) - 3.0, yf(0.0)], [xx(ex[1]) + 3.0, yf(0.0)]], PO::pen(&style::center()));
    let proj_box = |b: &AsmBox17, i1: usize, i2: usize, fi: &dyn Fn(f64) -> f64, fj: &dyn Fn(f64) -> f64| -> Vec<[f64; 2]> {
        hull(&b.pts.iter().map(|q| [fi(q[i1]), fj(q[i2])]).collect::<Vec<_>>())
    };
    // hidden lines (0.4 D12): the front view looks from −u, the top view from +v; a plate wholly behind the main part's web (front) or top flange (top) is drawn dashed
    let k0 = p.kind.as_str();
    let web_far = match k0 {
        "I" => Some(p.tw / 2.0),
        "C" => Some(-p.width / 2.0 + p.tw),
        "RHS" | "CHS" | "L" => Some(-p.width / 2.0 + p.t),
        _ => None,
    };
    let flange_under = match k0 {
        "I" | "C" => Some(p.depth / 2.0 - p.tf),
        "RHS" | "CHS" => Some(p.depth / 2.0 - p.t),
        _ => None,
    };
    let front_occ: Vec<Vec<[f64; 2]>> = if web_far.is_none() { vec![] } else { vec![out_p.clone()] };
    let behind_web = |b: &AsmBox17| web_far.is_some_and(|wf| min_of(b.pts.iter().map(|q| q[1])) >= wf - 0.01);
    struct Place {
        x: f64,
        y: f64,
        marks: Vec<String>,
        ids: Vec<String>,
    }
    let mut places: Vec<Place> = Vec::new();
    for b in boxes {
        let pts = proj_box(b, 0, 2, &xx, &yf);
        draw_hidden(
            &mut s,
            opts.hidden_lines,
            pts.clone(),
            &style::outline(),
            true,
            if behind_web(b) { &front_occ } else { &[] },
            Some(&style::hidden()),
        );
        s.region(&format!("part:{}", b.id), &pts);
        let top = max_of(pts.iter().map(|q| q[1]));
        let cx = pts.iter().fold(0.0, |a, q| a + q[0]) / pts.len() as f64;
        let mk = b.mark.clone().unwrap_or_else(|| "undefined".into());
        match places.iter_mut().find(|q| (q.x - cx).abs() < 1.0 && (q.y - top).abs() < 1.0) {
            None => places.push(Place { x: cx, y: top, marks: vec![mk], ids: vec![b.id.clone()] }),
            Some(at) => {
                at.ids.push(b.id.clone());
                if !at.marks.contains(&mk) {
                    at.marks.push(mk);
                }
            }
        }
    }
    // a plate inside the member's outline has its mark above the member, not over its lines; a welded one leaves the arrow's side free
    let welded: Vec<&str> =
        g.welds.iter().filter_map(|&wi| built.welds.get(wi)).flat_map(|w| w.between.iter().map(String::as_str)).collect();
    let x_mid_paper = (xx(ex[0]) + xx(ex[1])) / 2.0;
    let gw = |wi: &usize| -> Option<&Weld> { built.welds.get(*wi) };
    // the way along the member a part's groove weld opens to: its arrow comes from there
    let opens = |ids: &[&str]| -> f64 {
        let w = g.welds.iter().filter_map(gw).find(|x| is_open(x) && ids.iter().any(|id| x.between.iter().any(|b| b == id)));
        let k = w.map_or(0.0, |w| w.x.open_dir.map_or(f64::NAN, |d| dot(d, main.frame.x)));
        if k.abs() > 0.7 { if k > 0.0 { 1.0 } else { -1.0 } } else { 0.0 }
    };
    places.sort_by(|a, b| crate::js::ord(a.x - b.x));
    for q in &places {
        let y = if !face && q.y < yf(h2) + 0.1 && q.y > yf(-h2) { yf(h2) } else { q.y };
        let side = if !q.ids.iter().any(|id| welded.contains(&id.as_str())) {
            0.0
        } else {
            let o = opens(&q.ids.iter().map(String::as_str).collect::<Vec<_>>());
            if o != 0.0 {
                -o
            } else if q.x <= x_mid_paper {
                -1.0
            } else {
                1.0
            }
        };
        s.marks_at(&q.marks, q.x, q.y, Some(y), side, 2.2, To::default());
    }
    // a face-on main plate carries its mark inside its face (above it sits the flange's)
    if face {
        let a: Vec<f64> =
            if main.outline.is_some() { corners.iter().filter(|q| q[0] < 0.5).map(|q| q[1]).collect() } else { vec![-h2, h2] };
        let hi = if !a.is_empty() { max_of(a.iter().copied()) } else { h2 };
        s.label(main_mark, xx(l * 0.7), yf((min_of(a.iter().copied()) + hi) / 2.0), 2.6, To::center().bold());
    } else {
        s.marks_at(
            &[main_mark.to_string()],
            xx((ex[0] + ex[1]) / 2.0),
            yf(ev[1]) + 0.5,
            None,
            0.0,
            2.6,
            To { align: "", rot: 0.0, bold: true },
        );
    }
    draw_holes17(&mut s, holes, 0, 2, 1, &xx, &yf, 1.0 / nv);
    // weld symbols: at each welded part's joint with the main part (the top corner where they meet), one per part
    let ordered: Vec<&Weld> =
        g.welds.iter().filter_map(gw).filter(|x| is_open(x)).chain(g.welds.iter().filter_map(gw).filter(|x| !is_open(x))).collect();
    for w in ordered {
        let Some(b) = boxes.iter().find(|bx| w.between.iter().any(|id| *id == bx.id)) else { continue };
        let zone = w.x.zone.unwrap_or(f64::NAN);
        if zone < 0.0 {
            continue; // the groove at an end's other flange is as the first one's, which says so
        }
        let xs: Vec<f64> = b.pts.iter().map(|q| q[0]).collect();
        let vs: Vec<f64> = b.pts.iter().map(|q| q[2]).collect();
        let (bx0, bx1, bv1, bv0) =
            (min_of(xs.iter().copied()), max_of(xs.iter().copied()), max_of(vs.iter().copied()), min_of(vs.iter().copied()));
        let mut tip: [f64; 2];
        if face && bx1 - bx0 > l / 2.0 {
            // a flange along a built-up member: on the flange itself
            let e = if main.outline.is_some() { [end_span("start"), end_span("end")] } else { [[-h2, h2], [-h2, h2]] };
            let up = b.center[2] > 0.0;
            let fr = if up { 0.35 } else { 0.65 };
            let side = if up { 1 } else { 0 };
            tip = [xx(l * fr), yf(e[0][side] + (e[1][side] - e[0][side]) * fr)];
        } else if bx0 >= -0.5 && bx1 <= l + 0.5 {
            // beside the main part (a tab on a column face): at the face
            let above = bv0 >= h2 - 0.5;
            tip = [
                xx((bx0 + bx1) / 2.0),
                yf(if above {
                    h2
                } else if bv1 <= -h2 + 0.5 {
                    -h2
                } else {
                    min(bv1, h2)
                }),
            ];
        } else {
            // at an end (end plate, base plate): the end's top corner
            let xc = if bx1 <= l / 2.0 { max(0.0, bx1) } else { min(l, bx0) };
            tip = [xx(xc), yf(if zone == 0.0 { 0.0 } else { min(bv1, h2) })];
        }
        let faced = if is_open(w) { opens(&[b.id.as_str()]) } else { 0.0 };
        let right = if faced != 0.0 { faced > 0.0 } else { tip[0] <= x_mid_paper };
        if faced != 0.0 {
            tip[0] = xx(if right { bx1 } else { bx0 });
        }
        // the same weld at the same spot (a plate on each side of the web) is one symbol; the notes count the places
        if s.welds.iter().any(|q| {
            let (qx, qy) = (q["x"].as_f64().unwrap_or(f64::NAN), q["y"].as_f64().unwrap_or(f64::NAN));
            crate::js::hypot(qx - tip[0], qy - tip[1]) < 1.0
                && q["size"].as_f64() == Some(w.size)
                && q["allAround"].as_bool().unwrap_or(false) == w.all_round
        }) {
            continue;
        }
        let lk = weld_look(w);
        s.weld_symbol(
            tip,
            w.size,
            &WeldOpts {
                all_around: lk.all_around,
                both: lk.both,
                pending: lk.pending,
                tail: if zone != 0.0 && !zone.is_nan() { t0("sheet.weld.typ") } else { String::new() },
                cjp: lk.cjp,
                pjp: lk.pjp,
                dir: if right { 1.0 } else { -1.0 },
                ..WeldOpts::default()
            },
        );
    }
    // FX.1358: a fillet along a plate edge: the symbol at the middle of the weld
    for w in &g.edge {
        let tip = [xx(w.tip[0]), yf(w.tip[2])];
        if s.welds.iter().any(|q| {
            crate::js::hypot(q["x"].as_f64().unwrap_or(f64::NAN) - tip[0], q["y"].as_f64().unwrap_or(f64::NAN) - tip[1]) < 1.0
                && q["size"].as_f64() == Some(w.size)
        }) {
            continue;
        }
        s.weld_symbol(tip, w.size, &WeldOpts { dir: if tip[0] <= x_mid_paper { 1.0 } else { -1.0 }, ..WeldOpts::default() });
    }

    // dimensions: stations along x (holes seen in this or the top view, plate edges), overall below
    let mut low = yf(ev[0]);
    for (i, r) in rows_x.iter().enumerate() {
        if r.vals.len() < 3 {
            continue;
        }
        let line = low - far(if i > 0 { 5.0 } else { 8.0 });
        let from = if i > 0 { line + 1.5 } else { low - 1.0 };
        let hs_use: Vec<&AsmHole17> = if r.name == Some("plates") { vec![] } else { across.clone() };
        let bs_use: Vec<&AsmBox17> = if r.name == Some("holes") { vec![] } else { edges.clone() };
        s.track.using(&conns_at(&r.vals, 0, &hs_use, &bs_use, 1.0));
        s.begin("front", "h", from, &format!("r{}", crate::dim_adjust::sig_of(&r.vals))); // the row's name moves with it
        low = row_h(
            &mut s.row("h", "front"),
            &Row { vals: &r.vals, at: &xx, line, from, ord: "always", lo: xx(ex[0]) - 6.0, hi: xx(ex[1]) + 6.0 },
        );
        if let Some(name) = r.name {
            s.t(&t0(&format!("sheet.row.{name}")), xx(ex[0]) - 7.0, line - 5.0, 1.9, To::right(), Default::default());
        }
        s.end();
        s.track.using(&[]);
    }
    // the main plate's own length too, when a flange's square end reaches past it
    if ds.overall && face && round(ex[1] - ex[0]) != round(l) {
        low = min(low - far(3.5), yf(ev[0]) - far(8.0));
        s.dim_h(xx(0.0), xx(l), low, yf(ev[0]) - 1.0, l, "front", 0.0, None);
    }
    if ds.overall {
        // extension lines from under the rows, not through them
        s.dim_h(
            xx(ex[0]),
            xx(ex[1]),
            min(low - far(3.5), yf(ev[0]) - far(8.0)),
            low - if low < yf(ev[0]) { 0.5 } else { 1.0 },
            ex[1] - ex[0],
            "front",
            0.0,
            None,
        );
    }
    if face && ds.overall {
        // the web's depth at each end, and the overall height
        let (a, b) = (end_span("start"), end_span("end"));
        s.dim_v(yf(a[0]), yf(a[1]), xx(ex[0]) - 7.0, xx(0.0) - 1.0, a[1] - a[0], "front", 0.0, None);
        s.dim_v(yf(b[0]), yf(b[1]), xx(ex[1]) + 8.0, xx(l) + 1.0, b[1] - b[0], "front", 0.0, None);
        s.dim_v(yf(ev[0]), yf(ev[1]), xx(ex[1]) + 15.0, xx(ex[1]) + 1.0, ev[1] - ev[0], "front", 0.0, None);
    } else if !face {
        let thick = |b: &AsmBox17| -> Vec<f64> {
            let v: Vec<f64> = b.pts.iter().map(|q| q[2]).collect();
            let (a, z) = (min_of(v.iter().copied()), max_of(v.iter().copied()));
            if z - a < 30.0 && a > ev[0] + 0.5 && z < ev[1] - 0.5 { vec![a] } else { vec![a, z] }
        };
        let heights = |hs2: &[&AsmHole17]| -> Vec<f64> {
            let mut v = vec![ev[0], ev[1]];
            v.extend(hs2.iter().filter(|h| h.a[1].abs() > 0.99).map(|h| h.c[2]));
            v.extend(edges.iter().flat_map(|b| thick(b)));
            uniq(v, 0.5)
        };
        // too many to read: the holes of the attached plates are left to each plate's own drawing
        let mut vs_front = heights(&drilled);
        if vs_front.len() as f64 * (ds.h + 0.5) > (ev[1] - ev[0]) / nv + 12.0 {
            vs_front = heights(&drilled.iter().copied().filter(|h| h.part_id == main_id).collect::<Vec<_>>());
        }
        let sel: Vec<&AsmHole17> = drilled.iter().copied().filter(|h| h.a[1].abs() > 0.99).collect();
        s.track.using(&conns_at(&vs_front, 2, &sel, &edges, 1.0));
        side_row(&mut s, &vs_front, &yf, xx(ex[1]) + 8.0, xx(ex[1]) + 1.0, "front");
        s.track.using(&[]);
    }
    let f_title = format!(
        "{}  {}",
        t0("sheet.view.front"),
        if nx == nv { ratio(nx) } else { t("sheet.view.two-scales", &[("length", F::S(ratio(nx))), ("depth", F::S(ratio(nv)))]) }
    );
    // over the marks and weld symbols that stand where it goes
    let y_title = yf(ev[1]) + 4.0 + 5.0 * min(k, 1.0);
    let tw_title = text_width(&f_title, 2.8, true);
    let over: Vec<f64> = s.taken.iter().filter(|b| b.x0 < x0 + tw_title + 3.0 && b.y1 > y_title - 2.0).map(|b| b.y1 + 2.5).collect();
    let top_over = min(max(y_title, max_of(over.iter().copied())), hs - 31.0 * min(k, 1.0));
    s.t(&f_title, x0, max(y_title, top_over), 2.8, To::left().bold(), Default::default());

    // ---- top view (from above the main part's v): flange holes, plate widths ----
    // the top flange's outline (a mitre's ends where its cut face crosses the top of the section)
    let pw = p.width;
    let top_out = [
        [main.end_x("start", -pw / 2.0, h2), -pw / 2.0],
        [main.end_x("end", -pw / 2.0, h2), -pw / 2.0],
        [main.end_x("end", pw / 2.0, h2), pw / 2.0],
        [main.end_x("start", pw / 2.0, h2), pw / 2.0],
    ];
    s.p(top_out.iter().map(|&[x, u]| [xx(x), ytf(u)]).collect(), thick_closed());
    if p.kind == "I" {
        for sg in [-1.0, 1.0] {
            let u = sg * p.tw / 2.0;
            s.p(vec![[xx(main.end_x("start", u, h2)), ytf(u)], [xx(main.end_x("end", u, h2)), ytf(u)]], PO::pen(&style::hidden()));
        }
    }
    s.region(&format!("part:{}", main.id), &[[xx(0.0), ytf(-pw / 2.0)], [xx(l), ytf(pw / 2.0)]]);
    let top_occ: Vec<Vec<[f64; 2]>> = if flange_under.is_none() {
        vec![]
    } else {
        vec![vec![[xx(0.0), ytf(-pw / 2.0)], [xx(l), ytf(-pw / 2.0)], [xx(l), ytf(pw / 2.0)], [xx(0.0), ytf(pw / 2.0)]]]
    };
    let under_flange = |b: &AsmBox17| flange_under.is_some_and(|fu| max_of(b.pts.iter().map(|q| q[2])) <= fu + 0.01);
    for b in boxes {
        let q = proj_box(b, 0, 1, &xx, &ytf);
        draw_hidden(
            &mut s,
            opts.hidden_lines,
            q.clone(),
            &style::outline(),
            true,
            if under_flange(b) { &top_occ } else { &[] },
            Some(&style::hidden()),
        );
        s.region(&format!("part:{}", b.id), &q);
    }
    draw_holes17(&mut s, holes, 0, 1, 2, &xx, &ytf, 1.0 / nu);
    let top_holes: Vec<&AsmHole17> = drilled.iter().copied().filter(|h| h.a[2].abs() > 0.99 && h.part_id == main_id).collect();
    let mut us_v = vec![eu[0], eu[1]];
    us_v.extend(top_holes.iter().map(|h| h.c[1]));
    let us_top = uniq(us_v, 0.5);
    s.track.using(&conns_at(&us_top, 1, &top_holes, &[], 1.0));
    side_row(&mut s, &us_top, &ytf, xx(ex[1]) + 8.0, xx(ex[1]) + 1.0, "top");
    s.track.using(&[]);
    s.t(
        &format!(
            "{}{}",
            t0("sheet.view.top"),
            if nu == nx { String::new() } else { format!("  {}", t("sheet.view.width", &[("scale", F::S(ratio(nu)))])) }
        ),
        x0,
        ytf(eu[1]) + 2.0,
        2.4,
        To::left().bold(),
        Default::default(),
    );

    // ---- end views: one per end that carries plates (or one section view) ----
    let half = l / 2.0;
    let long = |b: &AsmBox17| face && max_of(b.pts.iter().map(|q| q[0])) - min_of(b.pts.iter().map(|q| q[0])) > l / 2.0; // a flange shows at both ends
    let at_end = |end: &str| -> Vec<&AsmBox17> {
        boxes.iter().filter(|b| long(b) || (if end == "start" { b.center[0] < half } else { b.center[0] >= half })).collect()
    };
    let mut ends: Vec<&str> = Vec::new();
    if !at_end("start").is_empty() {
        ends.push("start");
    }
    if !at_end("end").is_empty() {
        ends.push("end");
    }
    if ends.is_empty() {
        ends.push("section");
    }
    let top1 = hs - 52.0 - 28.0 * k; // big sheets: end views hang from the top too
    let slots: Vec<f64> = if k > 1.0 {
        if ends.len() == 1 { vec![top1] } else { vec![top1, top1 - 56.0 * k - 24.0] }
    } else if ends.len() == 1 {
        vec![yb + 13.0 * k]
    } else {
        vec![yb + 36.0 * k, max(yb - 46.0 * k, band + 28.0 * k + 12.0)]
    };
    for (ki, end) in ends.iter().enumerate() {
        let bx: Vec<&AsmBox17> = if *end == "section" { vec![] } else { at_end(end) };
        let hs_: Vec<&AsmHole17> = holes.iter().filter(|h| h.part_id != main_id && bx.iter().any(|b| b.id == h.part_id)).collect();
        let mir = if *end == "start" { -1.0 } else { 1.0 }; // seen from −x: u runs right to left
        // a built-up member's end view shows that end only: the web's depth there and each flange where it crosses it
        let sec = if face && *end != "section" {
            let sp = end_span(end);
            face_section(main.profile.t(), sp[0], sp[1])
        } else {
            p.clone()
        };
        let atend = |b: &AsmBox17| -> Vec<V3> {
            if !long(b) {
                return b.pts.clone();
            }
            let xs: Vec<f64> = b.pts.iter().map(|q| q[0]).collect();
            let xe = if *end == "start" { min_of(xs.iter().copied()) } else { max_of(xs.iter().copied()) };
            let lim = (max_of(xs.iter().copied()) - min_of(xs.iter().copied())).abs() / 4.0;
            b.pts.iter().copied().filter(|q| (q[0] - xe).abs() < lim).collect()
        };
        let mut pts: Vec<[f64; 2]> = sec.loops.first().map_or(vec![], |lp| lp.iter().map(|&[u, v]| [mir * u, v]).collect());
        for b in &bx {
            pts.extend(atend(b).iter().map(|q| [mir * q[1], q[2]]));
        }
        let ux0 = min_of(pts.iter().map(|q| q[0]));
        let ux1 = max_of(pts.iter().map(|q| q[0]));
        let vy0 = min_of(pts.iter().map(|q| q[1]));
        let vy1 = max_of(pts.iter().map(|q| q[1]));
        let ne = pick_scale(max((ux1 - ux0) / (62.0 * sheet.k), (vy1 - vy0) / (56.0 * sheet.k)), 1.0);
        let cx = w_ - 58.0 * sheet.k;
        let cy = slots.get(ki).copied().unwrap_or(f64::NAN);
        let uf = move |u: f64| cx + (u - (ux0 + ux1) / 2.0) / ne;
        let vf = move |v: f64| cy + (v - (vy0 + vy1) / 2.0) / ne;
        s.track.frame(&format!("end:{end}"), &uf, &vf, [uf(ux0), vf(vy0), uf(ux1), vf(vy1)]);
        for lp in &sec.loops {
            s.p(lp.iter().map(|&[u, v]| [uf(mir * u), vf(v)]).collect(), PO::pen(&style::outline()).closed());
        }
        for b in &bx {
            let q = hull(&atend(b).iter().map(|r| [uf(mir * r[1]), vf(r[2])]).collect::<Vec<_>>());
            s.p(q, thick_closed());
        }
        let mapped: Vec<AsmHole17> = hs_
            .iter()
            .map(|h| AsmHole17 {
                c: [h.c[0], mir * h.c[1], h.c[2]],
                a: [h.a[0], mir * h.a[1], h.a[2]],
                along: h.along.map(|al| [al[0], mir * al[1], al[2]]),
                ..(*h).clone()
            })
            .collect();
        draw_holes17(&mut s, &mapped, 1, 2, 0, &uf, &vf, 1.0 / ne);
        let seen: Vec<&AsmHole17> = if no_holes { vec![] } else { hs_.iter().copied().filter(|h| h.a[0].abs() > 0.99).collect() };
        let mut us_v = vec![ux0, ux1];
        us_v.extend(seen.iter().map(|h| mir * h.c[1]));
        let us = uniq(us_v, 0.5);
        s.track.using(&conns_at(&us, 1, &seen, &[], mir));
        let under = if us.len() > 2 {
            row_h(
                &mut s.row("h", "end"),
                &Row {
                    vals: &us,
                    at: &uf,
                    line: vf(vy0) - far(7.0),
                    from: vf(vy0) - 1.0,
                    ord: "need",
                    lo: f64::NEG_INFINITY,
                    hi: w_ - 12.0,
                },
            )
        } else {
            vf(vy0) - far(3.5)
        };
        s.track.using(&[]);
        if ds.overall {
            s.dim_h(
                uf(ux0),
                uf(ux1),
                under - far(if us.len() > 2 { 5.0 } else { 3.5 }),
                if us.len() > 2 { under - 0.5 } else { vf(vy0) - 1.0 },
                ux1 - ux0,
                "end",
                0.0,
                None,
            );
        }
        let mut vv = vec![vy0, vy1];
        vv.extend(seen.iter().map(|h| h.c[2]));
        let vv = uniq(vv, 0.5);
        s.track.using(&conns_at(&vv, 2, &seen, &[], 1.0));
        side_row(&mut s, &vv, &vf, uf(ux0) - 7.0, uf(ux0) - 1.0, "end");
        s.track.using(&[]);
        let name = match *end {
            "section" => t0("sheet.view.section"),
            "start" => t0("sheet.view.end-start"),
            _ => t("sheet.view.end-end", &[("x", F::S(len_text(l)))]),
        };
        s.t(&format!("{name}  {}", ratio(ne)), cx, vf(vy1) + 4.0, 2.3, To::center().bold(), Default::default());
    }

    // ---- part list, loose bolts, welds ----
    let all_parts: Vec<&Part> = std::iter::once(main).chain(g.subs.iter().filter_map(|&i| built.parts.get(i))).collect();
    let mut groups: Vec<(String, usize, &Part)> = Vec::new();
    for q in &all_parts {
        let m = mark_or_undef(&q.id);
        match groups.iter_mut().find(|x| x.0 == m) {
            Some(x) => x.1 += 1,
            None => groups.push((m, 1, q)),
        }
    }
    let mut rows_t: Vec<Vec<String>> = vec![
        ["part", "qty", "profile", "length", "material", "kg-each", "kg", "paint"]
            .iter()
            .map(|k| head_text(&t0(&format!("sheet.parts.col.{k}"))))
            .collect(),
    ];
    let (mut total, mut paint) = (0.0, 0.0);
    for (m, n, q) in &groups {
        let nf = *n as f64;
        let m2 = nf * paint_area17(q);
        total += nf * q.weight;
        paint += m2;
        rows_t.push(vec![
            m.clone(),
            n.to_string(),
            plate_text(&q.profile_name),
            len_text(q.cut_length()),
            q.material.to_string(),
            weight_text(q.weight, 1),
            weight_text(nf * q.weight, 1),
            to_fixed(m2, 2),
        ]);
    }
    rows_t.push(vec![
        t("sheet.asm.title", &[("mark", F::S(asm_mark.to_string()))]),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        weight_text(total, 1),
        to_fixed(paint, 2),
    ]);
    // columns as wide as their contents (2.2 mm text), 3 mm apart; numbers right-aligned
    let right = [1usize, 3, 5, 6, 7];
    let nrows = rows_t.len();
    let mut widths: Vec<f64> = (0..rows_t[0].len())
        .map(|ci| {
            max_of(
                rows_t.iter().enumerate().map(|(ri, r)| text_width(r.get(ci).map_or("", String::as_str), 2.2, ri == 0 || ri == nrows - 1)),
            )
        })
        .collect();
    widths[0] = max(widths[0], 8.0);
    let mut col_x = Vec::new();
    let mut cxx = 22.0;
    for (ci, wd) in widths.iter().enumerate() {
        col_x.push(if right.contains(&ci) { cxx + wd } else { cxx });
        cxx += wd + 3.0;
    }
    let list_right = cxx - 3.0;
    let mut y = band;
    s.t(&t("sheet.parts.title", &[("count", F::N(row.count as f64))]), 22.0, y + 2.0, 2.6, To::left().bold(), Default::default());
    y -= 3.0;
    for (ri, r) in rows_t.iter().enumerate() {
        y -= 4.6;
        for (ci, c) in r.iter().enumerate() {
            let o = To { align: if right.contains(&ci) { "right" } else { "left" }, rot: 0.0, bold: ri == 0 || ri == nrows - 1 };
            s.t(c, col_x[ci], y, 2.2, o, Default::default());
        }
        if ri == 0 || ri + 2 == nrows {
            s.p(vec![[20.0, y - 1.3], [list_right, y - 1.3]], PO::pen(&style::thin()));
        }
    }
    let mut bl: Vec<([String; 5], usize)> = Vec::new();
    for &bi in &g.bolts {
        let Some(b) = built.bolts.get(bi) else { continue };
        let key =
            [b.kind.clone(), num_to_string(b.d), num_to_string(b.length), b.grade.clone(), if b.shop { "1".into() } else { "0".into() }];
        match bl.iter_mut().find(|x| x.0 == key) {
            Some(x) => x.1 += 1,
            None => bl.push((key, 1)),
        }
    }
    if !bl.is_empty() {
        y -= 7.0;
        s.t(&t0("sheet.loose.title"), 22.0, y, 2.4, To::left().bold(), Default::default());
        for (key, n) in &bl {
            y -= 4.4;
            let sz = |v: &str| size_text(crate::js::str_to_number(v), v);
            let txt = t(
                if key[0] == "ANCHORBOLT" { "sheet.loose.rod" } else { "sheet.loose.bolt" },
                &[("n", F::N(*n as f64)), ("d", F::S(sz(&key[1]))), ("length", F::S(sz(&key[2]))), ("grade", F::S(key[3].clone()))],
            );
            let txt = if key[4] == "1" { format!("{txt}  {}", t0("sheet.loose.shop")) } else { txt };
            s.t(&txt, 22.0, y, 2.2, To::left(), Default::default());
        }
    }
    // the unique-by-mark lists the notes below go through (a Map keyed by mark: a later part of the same mark takes the earlier one's place)
    let by_mark = |sel: &dyn Fn(&Part) -> bool| -> Vec<(String, &Part)> {
        let mut v: Vec<(String, &Part)> = Vec::new();
        for q in all_parts.iter().filter(|q| sel(q)) {
            let m = mark_or_undef(&q.id);
            match v.iter_mut().find(|x| x.0 == m) {
                Some(x) => x.1 = q,
                None => v.push((m, q)),
            }
        }
        v
    };
    let mut notes: Vec<String> = Vec::new();
    for (m, q) in by_mark(&|q| q.shaped.curve.is_some()) {
        let r = q.shaped.curve.as_ref().map_or(f64::NAN, |c| c.r);
        notes.push(t("sheet.rolled", &[("mark", F::S(m)), ("r", F::S(len_text(r)))])); // curve.js: these views show it as cut
    }
    fn count<T: Clone + PartialEq>(list: Vec<T>) -> Vec<(T, usize)> {
        let mut m: Vec<(T, usize)> = Vec::new();
        for x in list {
            match m.iter_mut().find(|e| e.0 == x) {
                Some(e) => e.1 += 1,
                None => m.push((x, 1)),
            }
        }
        m
    }
    let mark_of = |id: &str| part_mark(id);
    let g_welds: Vec<&Weld> = g.welds.iter().filter_map(gw).collect();
    for (weld, n) in count(g_welds.iter().map(|w| weld_words(w, &mark_of)).collect()) {
        notes.push(t("sheet.weld.note", &[("weld", F::S(weld)), ("n", F::N(n as f64))]));
    }
    let mut slot_notes: Vec<String> = Vec::new();
    for w in g_welds.iter().filter(|w| w.x.slot.is_some()) {
        let (st, lap) = w.x.slot.unwrap_or((f64::NAN, f64::NAN));
        let note = t(
            "sheet.tube-slot",
            &[
                ("mark", F::S(mark_or_undef(&w.between[0]))),
                ("plate", F::S(mark_or_undef(&w.between[1]))),
                ("t", F::S(tenth_text(st))),
                ("lap", F::S(len_text(lap))),
            ],
        );
        if !slot_notes.contains(&note) {
            slot_notes.push(note);
        }
    }
    notes.extend(slot_notes);
    // a sloped beam's flange plates are not square to the column
    let mut tilt_notes: Vec<String> = Vec::new();
    for &si in &g.subs {
        let Some(q) = built.parts.get(si) else { continue };
        if !g_welds.iter().any(|w| w.x.moment && w.between.iter().any(|b| *b == q.id)) {
            continue;
        }
        let a = acos(min(1.0, dot(q.frame.v, main.frame.x).abs())) * 180.0 / PI;
        if a > 0.06 && a < 45.0 {
            let note = t(
                "sheet.tilt",
                &[("mark", F::S(mark_or_undef(&q.id))), ("angle", F::S(fmt1(a))), ("rise", F::S(fmt(libm::tan(a * PI / 180.0) * 1000.0)))],
            );
            if !tilt_notes.contains(&note) {
                tilt_notes.push(note);
            }
        }
    }
    notes.extend(tilt_notes);
    let edge_keys: Vec<(String, f64, f64, String)> = g
        .edge
        .iter()
        .map(|w| {
            let m = w.mark.clone().unwrap_or_else(|| "undefined".into());
            (format!("{}|{}|{}", num_to_string(w.size), round(w.length), m), w.size, round(w.length), m)
        })
        .collect();
    let mut ek: Vec<(String, (f64, f64, String), usize)> = Vec::new();
    for (key, size, length, m) in edge_keys {
        match ek.iter_mut().find(|e| e.0 == key) {
            Some(e) => e.2 += 1,
            None => ek.push((key, (size, length, m), 1)),
        }
    }
    for (_, (size, length, m), n) in ek {
        notes.push(t(
            "sheet.edgeweld.note",
            &[("n", F::N(n as f64)), ("size", F::S(wsz(size))), ("length", F::S(len_text(length))), ("mark", F::S(m))],
        ));
    }
    if edge_differs {
        notes.push(t0("sheet.edgeweld.differs"));
    }
    // holes per part, said once per part mark
    let mut per_part: Vec<((String, String), usize)> = Vec::new();
    for h in holes {
        let key = (h.part_id.clone(), h.size.clone());
        match per_part.iter_mut().find(|e| e.0 == key) {
            Some(e) => e.1 += 1,
            None => per_part.push((key, 1)),
        }
    }
    let mut hole_notes: Vec<String> = Vec::new();
    for ((id, d), n) in &per_part {
        let note = t(
            if *id == main_id { "sheet.holes" } else { "sheet.holes.each" },
            &[("n", F::N(*n as f64)), ("d", F::S(size_text(crate::js::str_to_number(d), d))), ("mark", F::S(mark_or_undef(id)))],
        );
        if !hole_notes.contains(&note) {
            hole_notes.push(note);
        }
    }
    notes.extend(hole_notes);
    for (m, q) in by_mark(&|_| true) {
        for c in &q.cuts {
            let k = cp(c);
            if c.kind == "cope" && (c.r > 0.0 || cope_sloped(&k) || c.conn) {
                let depth = if cope_sloped(&k) {
                    t("cope.depths", &[("end", F::S(len_text(c.depth))), ("corner", F::S(len_text(cope_in(&k))))])
                } else {
                    len_text(c.depth)
                };
                notes.push(t(
                    if c.r > 0.0 { "sheet.cope-r" } else { "sheet.cope" },
                    &[
                        ("mark", F::S(m.clone())),
                        ("length", F::S(len_text(c.length))),
                        ("depth", F::S(depth)),
                        ("r", F::S(len_text(if c.r.is_nan() { 0.0 } else { c.r }))),
                        ("side", F::S(t0(&format!("app.side.{}", c.side)).to_lowercase())),
                        ("end", F::S(t0(&format!("app.word.{}", c.end)))),
                    ],
                ));
            }
        }
    }
    for k in off_notes(!holes.is_empty()) {
        notes.push(t0(k)); // what the set's dimension style leaves out
    }
    // ends cut plumb or at an angle (end-cut.js)
    for (m, q) in by_mark(&|_| true) {
        let face_of = |f: &Option<crate::build::Face>| f.as_ref().map(|f| EndCut { ku: f.ku, kv: f.kv, saddle: f.saddle.is_some() });
        let (cs, ce) = q.end_cuts.as_ref().map_or((None, None), |e| (face_of(&e.start), face_of(&e.end)));
        let end_x = |e: &str, u: f64, v: f64| q.end_x(e, u, v);
        let cutpart = CutPart {
            kind: &q.profile.kind,
            width: q.profile.width,
            depth: q.profile.depth,
            length: q.length,
            cuts: [cs, ce],
            end_x: &end_x,
        };
        for (head, tail) in end_cut_notes(&cutpart, &|e| t0(&format!("shopdwg.end.{e}"))) {
            let txt = match tail {
                Some(tl) => format!("{} {}", head.text(), tl.text()),
                None => head.text(),
            };
            notes.push(format!("{m}: {txt}"));
        }
    }
    if opts.plates_only {
        if !holes.is_empty() {
            notes.push(t0("sheet.dims-holes"));
        }
    } else if tight && band - 4.4 * (notes.len() as f64 + 2.0) > 55.0 {
        notes.push(t0("sheet.dims-plates")); // a small sheet has no room for it
    }
    // plates a connection has beveled: once per mark, as its own drawing shows it (a flange plate and the one under it are one piece turned over)
    let mut noted: Vec<&Part> = Vec::new();
    for q in &all_parts {
        let own: &Part = if q.conn.is_some() && !q.shaped.preps.is_empty() {
            let m = part_mark(&q.id);
            marks
                .parts
                .iter()
                .find(|gr| Some(&gr.mark) == m.as_ref())
                .and_then(|gr| gr.ids.first())
                .and_then(|id| built.get(id))
                .unwrap_or(q)
        } else {
            q
        };
        if !noted.iter().any(|x| std::ptr::eq(*x, own)) {
            noted.push(own);
        }
    }
    let prep_parts: Vec<(Value, String)> = noted.iter().map(|q| (prep_value(q, &Value::Null), mark_or_undef(&q.id))).collect();
    notes.extend(crate::prep_draw::assembly_notes(&prep_parts)); // FX.1153 / FX.1154
    for (m, q) in by_mark(&|q| q.shaped.bends.is_some()) {
        let nb = q.shaped.bends.as_ref().map_or(0, |b| b.layout.bends.len());
        notes.push(t("sheet.bent", &[("mark", F::S(m)), ("n", F::N(nb as f64))])); // bend.js
    }
    if g_welds.iter().any(|w| is_open(w) || w.both) {
        notes = notes.iter().flat_map(|n| wrapped(n, 145.0, 2.1)).collect(); // a groove weld takes many words
    }
    notes.push(t0("sheet.dims-from"));
    // above the title block (its top is at 52); what does not fit starts in a column of its own to the left, beside the part list
    let notes_x = w_ - 165.0;
    let col_w = max_of(notes.iter().map(|n| text_width(n, 2.1, false))) + 6.0;
    let per_col = max(1.0, ((band - 55.0) / 4.4).floor());
    let wanted = (notes.len() as f64 / per_col).ceil();
    let cols = max(1.0, min(wanted, 1.0 + ((notes_x - list_right - 6.0) / col_w).floor()));
    let nx0 = notes_x - (cols - 1.0) * col_w;
    let each = max(per_col, (notes.len() as f64 / cols).ceil());
    let pitch = min(4.4, max(2.3, (band - 55.0) / each));
    s.t(&t0("sheet.notes"), nx0, band + 2.0, 2.6, To::left().bold(), Default::default());
    for (i2, n) in notes.iter().enumerate() {
        let fi = i2 as f64;
        s.t(n, nx0 + (fi / each).floor() * col_w, band - pitch * (fi % each + 1.0), 2.1, To::left(), Default::default());
    }

    s.t(&t("sheet.asm.title", &[("mark", F::S(asm_mark.to_string()))]), 22.0, hs - 18.0, 4.2, To::left().bold(), Default::default());
    s.t(
        &t(
            "sheet.asm.sub",
            &[
                ("role", F::S(main.role.clone().unwrap_or_else(|| "undefined".into()))),
                ("profile", F::S(plate_text(&main.profile_name))),
                ("length", F::S(len_text(l))),
                ("n", F::N(g.subs.len() as f64)),
                ("count", F::N(row.count as f64)),
            ],
        ),
        22.0,
        hs - 24.0,
        2.6,
        To::left(),
        Default::default(),
    );
    if opts.view3d && !g.subs.is_empty() {
        view3d17(&mut s, &g, built);
    }
    let _ = i;
    Some(AsmSheet17 {
        id: format!("assembly:{asm_mark}"),
        title: t("sheet.asm.title", &[("mark", F::S(asm_mark.to_string()))]),
        scale: if nx != nv { format!("{} / {}", ratio(nx), ratio(nv)) } else { ratio(nx) },
        s,
        asm: g,
    })
}
