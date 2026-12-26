//! io/view-svg.js (0.16): the parts of the view-to-SVG writer that work on plain data: `mergeFaces` (polygons in one plane and
//! one colour that share an edge become one face with its boundary loops), `topoOrder` (the painter's order, back to front, with
//! cycles broken at the farthest node) and `writeSvg` (the drawing as an SVG with one layer per kind of thing).
//! `dashOf` of view-pens.js is here with them, as `writeSvg` uses it. 64-bit.
//!
//! Where it differs: `topoOrder` skips an edge that names a node outside 0..count (the JavaScript throws).

use crate::view_cut::{CutPoly, newell};
use cc_m3d::js;
use cc_m3d::omap::OMap;
use cc_m3d::vec::P3;

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(v: P3) -> P3 {
    let l = js::hypot3(v[0], v[1], v[2]);
    if l > 0.0 { [v[0] / l, v[1] / l, v[2] / l] } else { [0.0, 0.0, 1.0] }
}
fn q(v: f64) -> f64 {
    js::round(v * 1e6)
}
fn vk(p: P3) -> String {
    format!("{},{},{}", js::num_str(q(p[0])), js::num_str(q(p[1])), js::num_str(q(p[2])))
}

/// What `mergeFaces` knows about each polygon: unit normal, plane offset, whether it has an area, colour key.
#[derive(Clone, Debug, PartialEq)]
pub struct PolyInfo {
    pub n: P3,
    pub d: f64,
    pub ok: bool,
    pub col: String,
}

/// A merged face: its object, boundary loops, normal, colour, cap and the polygons it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct MergedFace {
    pub obj: f64,
    pub loops: Vec<Vec<P3>>,
    pub n: P3,
    pub col: Option<[f64; 3]>,
    pub cap: Option<usize>,
    pub members: Vec<usize>,
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// `mergeFaces(polys)`.
pub fn merge_faces(polys: &[CutPoly]) -> (Vec<MergedFace>, Vec<PolyInfo>) {
    let mut parent: Vec<usize> = (0..polys.len()).collect();
    let info: Vec<PolyInfo> = polys
        .iter()
        .map(|p| {
            let nw = newell(&p.pts);
            let n = unit(nw);
            let p0 = p.pts.first().copied().unwrap_or([f64::NAN; 3]);
            let col = match (p.cap, p.col) {
                (Some(c), _) => format!("cap{c}"),
                (None, Some(c)) => c.iter().map(|v| js::num_str(*v)).collect::<Vec<_>>().join(","),
                _ => String::new(),
            };
            PolyInfo { n, d: dot(n, p0), ok: js::hypot3(nw[0], nw[1], nw[2]) > 1e-18, col }
        })
        .collect();
    let mut ek: OMap<String, Vec<usize>> = OMap::new();
    for (i, p) in polys.iter().enumerate() {
        if !info[i].ok {
            continue;
        }
        let n = p.pts.len();
        for k in 0..n {
            let (a, b) = (vk(p.pts[k]), vk(p.pts[(k + 1) % n]));
            if a == b {
                continue;
            }
            let key = format!("{}#{}", js::num_str(p.obj), if a < b { format!("{a}>{b}") } else { format!("{b}>{a}") });
            match ek.get_mut(&key) {
                Some(l) => l.push(i),
                None => ek.set(key, vec![i]),
            }
        }
    }
    let lists: Vec<Vec<usize>> = ek.iter().map(|(_, l)| l.clone()).collect();
    for l in &lists {
        for a in 0..l.len() {
            for b in a + 1..l.len() {
                let (i, j) = (l[a], l[b]);
                let (ia, ib) = (&info[i], &info[j]);
                if ia.col != ib.col || dot(ia.n, ib.n) < 1.0 - 1e-9 || (ia.d - ib.d).abs() > 1e-7 {
                    continue;
                }
                let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
                parent[ri] = rj;
            }
        }
    }
    let mut groups: OMap<usize, Vec<usize>> = OMap::new();
    for i in 0..polys.len() {
        if !info[i].ok {
            continue;
        }
        let r = find(&mut parent, i);
        match groups.get_mut(&r) {
            Some(g) => g.push(i),
            None => groups.set(r, vec![i]),
        }
    }
    let mut faces = Vec::new();
    for (_, members) in groups.iter() {
        let mut dir: OMap<String, f64> = OMap::new();
        let mut at: std::collections::HashMap<String, P3> = std::collections::HashMap::new();
        for i in members {
            let pts = &polys[*i].pts;
            let n = pts.len();
            for k in 0..n {
                let (a, b) = (vk(pts[k]), vk(pts[(k + 1) % n]));
                if a == b {
                    continue;
                }
                at.insert(a.clone(), pts[k]);
                at.insert(b.clone(), pts[(k + 1) % n]);
                let key = format!("{a}>{b}");
                let c = dir.get(&key).copied().unwrap_or(0.0) + 1.0;
                dir.set(key, c);
            }
        }
        let mut out: OMap<String, Vec<String>> = OMap::new();
        let entries: Vec<(String, f64)> = dir.iter().map(|(k, c)| (k.clone(), *c)).collect();
        for (k, c) in &entries {
            let Some((a, b)) = k.split_once('>') else { continue };
            let back = dir.get(&format!("{b}>{a}")).copied().unwrap_or(0.0);
            if c - back <= 0.0 {
                continue;
            }
            if !out.has(a) {
                out.set(a.to_string(), Vec::new());
            }
            if let Some(l) = out.get_mut(a) {
                for _ in 0..((c - back) as usize) {
                    l.push(b.to_string());
                }
            }
        }
        let mut loops: Vec<Vec<P3>> = Vec::new();
        let starts: Vec<String> = out.iter().map(|(k, _)| k.clone()).collect();
        for start in starts {
            while out.get(&start).is_some_and(|l| !l.is_empty()) {
                let mut lp = vec![at.get(&start).copied().unwrap_or([f64::NAN; 3])];
                let mut cur = out.get_mut(&start).and_then(Vec::pop).unwrap_or_default();
                let mut guard = 0;
                while cur != start && guard < 100_000 {
                    guard += 1;
                    lp.push(at.get(&cur).copied().unwrap_or([f64::NAN; 3]));
                    let Some(nxt) = out.get_mut(&cur) else { break };
                    let Some(x) = nxt.pop() else { break };
                    cur = x;
                }
                if lp.len() >= 3 {
                    loops.push(lp);
                }
            }
        }
        if loops.is_empty() {
            continue;
        }
        let f = &polys[members[0]];
        faces.push(MergedFace { obj: f.obj, loops, n: info[members[0]].n, col: f.col, cap: f.cap, members: members.clone() });
    }
    (faces, info)
}

/// `topoOrder(count, edges, far)`: back to front; an edge a → b means a is drawn before b; ties by the farthest depth first;
/// a cycle is broken at the farthest node. → (order, cycles).
pub fn topo_order(count: usize, edges: &[(usize, usize)], far: &[f64]) -> (Vec<usize>, usize) {
    let fa = |i: usize| far.get(i).copied().unwrap_or(f64::NAN);
    let mut indeg = vec![0i64; count];
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (a, b) in edges {
        if *a < count && *b < count {
            adj[*a].push(*b);
            indeg[*b] += 1;
        }
    }
    let mut done = vec![false; count];
    let mut order: Vec<usize> = Vec::new();
    let mut heap: Vec<usize> = Vec::new();
    fn less(heap: &[usize], far: &dyn Fn(usize) -> f64, i: usize, j: usize) -> bool {
        far(heap[i]) > far(heap[j])
    }
    fn push(heap: &mut Vec<usize>, far: &dyn Fn(usize) -> f64, x: usize) {
        heap.push(x);
        let mut i = heap.len() - 1;
        while i > 0 {
            let p = (i - 1) >> 1;
            if !less(heap, far, i, p) {
                break;
            }
            heap.swap(i, p);
            i = p;
        }
    }
    fn pop(heap: &mut Vec<usize>, far: &dyn Fn(usize) -> f64) -> usize {
        let top = heap[0];
        let last = heap.pop().unwrap_or(top);
        if !heap.is_empty() {
            heap[0] = last;
            let mut i = 0;
            loop {
                let mut m = i;
                let l = 2 * i + 1;
                let r = l + 1;
                if l < heap.len() && less(heap, far, l, m) {
                    m = l;
                }
                if r < heap.len() && less(heap, far, r, m) {
                    m = r;
                }
                if m == i {
                    break;
                }
                heap.swap(i, m);
                i = m;
            }
        }
        top
    }
    for i in 0..count {
        if indeg[i] == 0 {
            push(&mut heap, &fa, i);
        }
    }
    let mut cycles = 0;
    let mut cursor = 0;
    let mut by_far: Vec<usize> = (0..count).collect();
    js::sort_by(&mut by_far, |a, b| fa(*b) - fa(*a));
    while order.len() < count {
        let x = if heap.is_empty() {
            cycles += 1;
            while done[by_far[cursor]] {
                cursor += 1;
            }
            by_far[cursor]
        } else {
            pop(&mut heap, &fa)
        };
        if done[x] {
            continue;
        }
        done[x] = true;
        order.push(x);
        for y in adj[x].clone() {
            if !done[y] {
                indeg[y] -= 1;
                if indeg[y] == 0 {
                    push(&mut heap, &fa, y);
                }
            }
        }
    }
    (order, cycles)
}

/// A pen of a line drawing: weight in mm, style (`solid`, `dashed`, `dotted`) and colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Pen {
    pub w: f64,
    pub style: String,
    pub color: String,
}

/// `dashOf(pen)` of view-pens.js: the dash lengths in mm for a pen, or none for a solid line.
pub fn dash_of(pen: &Pen) -> Option<[f64; 2]> {
    let w = js::max(pen.w, 0.1);
    match pen.style.as_str() {
        "dashed" => Some([js::round(w * 8.0 * 100.0) / 100.0, js::round(w * 5.0 * 100.0) / 100.0]),
        "dotted" => Some([js::round(w * 100.0) / 100.0, js::round(w * 4.0 * 100.0) / 100.0]),
        _ => None,
    }
}

/// One object's faces of the drawing: loops in page mm and a colour.
#[derive(Clone, Debug, PartialEq)]
pub struct FacePath {
    pub loops: Vec<Vec<[f64; 2]>>,
    pub color: String,
}
/// The drawing's faces of one object (`faces`), or its section fill (`fills`, with a hatch).
#[derive(Clone, Debug, PartialEq)]
pub struct ObjFaces {
    pub obj: f64,
    pub name: String,
    pub paths: Vec<FacePath>,
    pub kind: Option<String>,
    pub hatch_color: Option<String>,
    pub hatch: Vec<[f64; 4]>,
}
/// An object's shadow on the ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    pub obj: f64,
    pub name: String,
    pub loops: Vec<Vec<[f64; 2]>>,
}
/// An object's line pieces of one kind.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjLines {
    pub obj: f64,
    pub name: String,
    pub segs: Vec<[f64; 4]>,
}
/// The layers' names.
#[derive(Clone, Debug, PartialEq)]
pub struct Labels {
    pub ground: String,
    pub faces: String,
    pub fill: String,
    pub edges: String,
    pub outline: String,
    pub cut: String,
    pub hidden: String,
}
/// The pens of the four kinds of line.
#[derive(Clone, Debug, PartialEq)]
pub struct Pens {
    /// The colour of a plain section fill (`pens.fill.color`).
    pub fill_color: String,
    pub crease: Pen,
    pub outline: Pen,
    pub cut: Pen,
    pub hidden: Pen,
}
/// The drawing as plain data in page mm.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    /// 1:N of a parallel view (0 for a perspective view: not a scale).
    pub scale: f64,
    pub width: f64,
    pub height: f64,
    pub labels: Labels,
    pub pens: Pens,
    pub shadows: Vec<Shadow>,
    pub shadow_opacity: f64,
    pub faces: Vec<ObjFaces>,
    pub fills: Vec<ObjFaces>,
    pub crease: Vec<ObjLines>,
    pub outline: Vec<ObjLines>,
    pub cut: Vec<ObjLines>,
    pub hidden: Vec<ObjLines>,
}

fn esc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' => {}
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}
/// `num(v)` = `String(Math.round(v * 100) / 100 || 0)`.
fn num(v: f64) -> String {
    let r = js::round(v * 100.0) / 100.0;
    js::num_str(if r.is_nan() || r == 0.0 { 0.0 } else { r })
}
/// `num(v * 100) / 100` (the text of num, divided: a number).
fn num100(v: f64) -> String {
    let n: f64 = num(v * 100.0).parse().unwrap_or(f64::NAN);
    js::num_str(n / 100.0)
}

/// `writeSvg(dw, title)`: the drawing as an SVG with one layer per kind of thing, each holding one group per object.
pub fn write_svg(dw: &Drawing, title: &str) -> String {
    let id = |s: &str, i: f64| {
        let mut t = String::new();
        let mut run = false;
        for c in s.chars() {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                t.push(c);
                run = false;
            } else if !run {
                t.push('_');
                run = true;
            }
        }
        let t = t.trim_matches('_');
        format!("{}-{}", js::slice16(t, 60), js::num_str(i))
    };
    let pt = |v: &[f64; 2]| format!("{} {}", num(v[0]), num(v[1]));
    let line_d =
        |segs: &[[f64; 4]]| segs.iter().map(|s| format!("M{} {}L{} {}", num(s[0]), num(s[1]), num(s[2]), num(s[3]))).collect::<String>();
    let loop_d = |loops: &[Vec<[f64; 2]>]| {
        loops.iter().map(|lp| format!("M{}Z", lp.iter().map(pt).collect::<Vec<_>>().join("L"))).collect::<String>()
    };
    let layer = |lid: &str, name: &str, inner: &str, extra: &str| {
        format!("<g id=\"{lid}\" data-name=\"{n}\" inkscape:groupmode=\"layer\" inkscape:label=\"{n}\"{extra}>{inner}</g>", n = esc(name))
    };
    let group =
        |lid: &str, obj: f64, name: &str, inner: &str| format!("<g id=\"{}\" data-name=\"{}\">{inner}</g>", id(lid, obj), esc(name));
    let face_path = |p: &FacePath| {
        format!("<path d=\"{}\" fill=\"{c}\" stroke=\"{c}\" stroke-width=\"0.05\" fill-rule=\"evenodd\"/>", loop_d(&p.loops), c = p.color)
    };
    let mut parts: Vec<String> = Vec::new();
    if !dw.shadows.is_empty() {
        let inner: String =
            dw.shadows.iter().map(|g| group("shadow", g.obj, &g.name, &format!("<path d=\"{}\"/>", loop_d(&g.loops)))).collect();
        parts.push(layer(
            "shadows-ground",
            &dw.labels.ground,
            &inner,
            &format!(" fill=\"#000000\" fill-opacity=\"{}\" stroke=\"none\"", num100(dw.shadow_opacity)),
        ));
    }
    let faces: String =
        dw.faces.iter().map(|g| group("faces", g.obj, &g.name, &g.paths.iter().map(face_path).collect::<String>())).collect();
    parts.push(layer("faces", &dw.labels.faces, &faces, ""));
    if !dw.fills.is_empty() {
        let inner: String = dw
            .fills
            .iter()
            .map(|g| {
                let mut s: String = g.paths.iter().map(face_path).collect();
                if !g.hatch.is_empty() {
                    s.push_str(&format!(
                        "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"0.13\" data-hatch=\"{}\"/>",
                        line_d(&g.hatch),
                        g.hatch_color.as_deref().unwrap_or("null"),
                        g.kind.as_deref().unwrap_or("null")
                    ));
                }
                group("fill", g.obj, &g.name, &s)
            })
            .collect();
        parts.push(layer("fill", &dw.labels.fill, &inner, ""));
    }
    let mut line_layer = |lid: &str, name: &str, pen: &Pen, lines: &[ObjLines], hidden_attr: &str| {
        let dash = dash_of(pen);
        let inner: String = lines
            .iter()
            .filter(|g| !g.segs.is_empty())
            .map(|g| group(lid, g.obj, &g.name, &format!("<path d=\"{}\"{hidden_attr}/>", line_d(&g.segs))))
            .collect();
        if !inner.is_empty() {
            let da = dash.map_or(String::new(), |d| format!(" stroke-dasharray=\"{} {}\"", num(d[0]), num(d[1])));
            parts.push(layer(
                lid,
                name,
                &inner,
                &format!(
                    " fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"{da} stroke-linecap=\"{}\" stroke-linejoin=\"round\"",
                    pen.color,
                    num100(pen.w),
                    if pen.style == "dashed" { "butt" } else { "round" }
                ),
            ));
        }
    };
    line_layer("edges", &dw.labels.edges, &dw.pens.crease, &dw.crease, "");
    line_layer("outline", &dw.labels.outline, &dw.pens.outline, &dw.outline, "");
    line_layer("cut", &dw.labels.cut, &dw.pens.cut, &dw.cut, "");
    line_layer("hidden", &dw.labels.hidden, &dw.pens.hidden, &dw.hidden, " data-hidden=\"1\"");
    let mut out: Vec<String> = vec![
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>".into(),
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:inkscape=\"http://www.inkscape.org/namespaces/inkscape\" version=\"1.1\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">",
            w = num(dw.width),
            h = num(dw.height)
        ),
        format!("<title>{}</title>", esc(title)),
    ];
    out.extend(parts);
    out.push("</svg>".into());
    out.push(String::new());
    out.join("\n")
}

/// `countFaces(model)`: the number of polygons the view would hold (for the large-file warning).
pub fn count_faces(model: &cc_m3d::Model) -> usize {
    let mut n = 0;
    crate::meshimp::world_faces_shown(model, false, &mut |_, _| n += 1);
    n
}

// ---------------------------------------------------------------------------------------------------------------
// viewSvg

use crate::view_cut::{Plane, cut_polys};
use crate::view_hatch::{Family, HATCH_PAPER, dominant_material, hatch_segments, plane_axes, triangles_area};
use cc_m3d::vec::{cross as vcross, norm as vnorm};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

/// `PAGES`: the paper sizes of the page option, short side first, in mm.
fn page_size(name: &str) -> [f64; 2] {
    match name {
        "a3" => [297.0, 420.0],
        "a2" => [420.0, 594.0],
        "a1" => [594.0, 841.0],
        "letter" => [215.9, 279.4],
        _ => [210.0, 297.0],
    }
}
const DEFAULT_COLOUR: [f64; 3] = [200.0, 196.0, 188.0];
const RASTER: f64 = 1400.0;

/// The camera of a view (`cam.toJSON()`): where it stands, what it looks at, how wide, whether it is perspective, its up.
#[derive(Clone, Debug)]
pub struct CamJson {
    pub eye: P3,
    pub target: P3,
    pub fov: f64,
    pub persp: bool,
    pub up: Option<P3>,
}

/// A hatch the caller picks for a cut material: its kind, colour, scale and (for an add-on's pattern) lines.
#[derive(Clone, Debug)]
pub struct HatchSpec {
    pub kind: String,
    pub color: String,
    pub scale: f64,
    pub lines: Option<Vec<Family>>,
}

/// `hatch(matId)`: the hatch a material's section cap gets.
pub type HatchFn<'a> = dyn Fn(Option<&str>) -> Option<HatchSpec> + 'a;

/// The options of `viewSvg`.
pub struct ViewOpts<'a> {
    pub scale: f64,
    pub page: String,
    pub edge_width: f64,
    pub outline_width: f64,
    pub planes: Vec<Plane>,
    /// `hatch(matId)`
    pub hatch: Option<&'a HatchFn<'a>>,
    /// the pens from a file or a dialog (checked by `clean_pens`); None = the defaults with the two edge widths
    pub pens: Option<Value>,
    pub hidden: String,
    pub shadows: bool,
    pub sun: Option<Vec<f64>>,
    pub shade: bool,
    pub hard_angle: f64,
    pub shadow_opacity: f64,
    pub labels: Labels,
    pub root_name: Option<String>,
    pub title: String,
    pub white: bool,
    /// `cancel()`: asked at each step; true stops with the error `view-svg.cancel`
    pub cancel: Option<&'a dyn Fn() -> bool>,
}

impl Default for ViewOpts<'_> {
    fn default() -> Self {
        ViewOpts {
            scale: 10.0,
            page: "auto".into(),
            edge_width: 0.25,
            outline_width: 0.7,
            planes: Vec::new(),
            hatch: None,
            pens: None,
            hidden: "none".into(),
            shadows: false,
            sun: None,
            shade: true,
            hard_angle: 30.0,
            shadow_opacity: 0.3,
            labels: Labels {
                ground: "Shadows on the ground".into(),
                faces: "Faces".into(),
                fill: "Section fill".into(),
                edges: "Edges".into(),
                outline: "Outline".into(),
                cut: "Section cut".into(),
                hidden: "Hidden edges".into(),
            },
            root_name: None,
            title: String::new(),
            white: false,
            cancel: None,
        }
    }
}

/// What `viewSvg` says about the picture (`info`).
#[derive(Clone, Debug, PartialEq)]
pub struct ViewInfo {
    pub faces: usize,
    pub merged: usize,
    pub visible: usize,
    pub hidden_faces: usize,
    pub objects: usize,
    pub width: f64,
    pub height: f64,
    /// 1:N of a parallel view (None: perspective)
    pub scale: Option<f64>,
    pub cycles: usize,
    pub behind: usize,
    pub warnings: Vec<String>,
    pub page_name: String,
    pub cut: usize,
}

/// The result: the SVG ("" when nothing shows), the drawing as data and the info.
#[derive(Clone, Debug)]
pub struct ViewSvgOut {
    pub svg: String,
    pub drawing: Option<Drawing>,
    pub info: ViewInfo,
}

/// `cleanPens(j)` of view-pens.js (`DEFAULT_PENS` for what is missing or wrong).
pub fn clean_pens(j: Option<&Value>) -> Pens {
    let ok_hex = |s: &str| s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit());
    let one = |k: &str, dw: f64, ds: &str, dc: &str| -> Pen {
        let p = j.and_then(|j| j.get(k));
        let w = p.and_then(|p| p.get("w")).and_then(Value::as_f64).filter(|w| w.is_finite() && *w > 0.0);
        let style = p.and_then(|p| p.get("style")).and_then(Value::as_str).filter(|s| matches!(*s, "solid" | "dashed" | "dotted"));
        let color = p.and_then(|p| p.get("color")).and_then(Value::as_str).filter(|c| ok_hex(c));
        Pen {
            w: w.map_or(dw, |w| js::min(10.0, js::max(0.01, js::round(w * 1000.0) / 1000.0))),
            style: style.unwrap_or(ds).to_string(),
            color: color.map_or_else(|| dc.to_string(), str::to_ascii_lowercase),
        }
    };
    let fill = j.and_then(|j| j.get("fill")).and_then(|f| f.get("color")).and_then(Value::as_str).filter(|c| ok_hex(c));
    Pens {
        fill_color: fill.map_or_else(|| "#6b7078".to_string(), str::to_ascii_lowercase),
        cut: one("cut", 1.0, "solid", "#000000"),
        outline: one("outline", 0.7, "solid", "#000000"),
        crease: one("crease", 0.25, "solid", "#333333"),
        hidden: one("hidden", 0.18, "dashed", "#555555"),
    }
}

/// `String(Math.round(v * 100) / 100 || 0)`.
fn hex2(v: f64) -> String {
    if v.is_nan() { "NaN".into() } else { format!("{:02x}", v as u32) }
}

/// `materialOf(d, inherited)`: the material that covers most of a definition's face area (`mat:<id>`) or none.
fn material_of(d: &cc_m3d::def::Def, inherited: Option<&str>) -> Option<String> {
    let mut groups: Vec<(Option<String>, f64)> = Vec::new();
    let mut add = |paint: Option<&str>, pts: &[P3]| {
        let mut flat: Vec<f64> = Vec::new();
        for i in 1..pts.len().saturating_sub(1) {
            flat.extend_from_slice(&pts[0]);
            flat.extend_from_slice(&pts[i]);
            flat.extend_from_slice(&pts[i + 1]);
        }
        let id = paint.filter(|p| !p.is_empty()).or(inherited.filter(|p| !p.is_empty())).map(str::to_string);
        let a = triangles_area(&flat);
        match groups.iter_mut().find(|(k, _)| *k == id) {
            Some(g) => g.1 += a,
            None => groups.push((id, a)),
        }
    };
    if let Some(m) = &d.mesh {
        for f in 0..i32::try_from(m.nf).unwrap_or(0) {
            if m.face_flag(f, cc_m3d::mesh_ws::FL_DEAD) {
                continue;
            }
            let cs = m.face_corners(f);
            let pts: Vec<P3> = cs.iter().map(|h| m.pos(m.half_edge_vertex(*h))).collect();
            add(m.face_paint(f).as_deref(), &pts);
        }
    } else {
        for (_, f) in d.faces.iter() {
            let pts: Vec<P3> = f.loops.first().map(|l| l.iter().map(|v| d.v(*v)).collect()).unwrap_or_default();
            add(f.color.as_deref(), &pts);
        }
    }
    dominant_material(&groups)
}

/// One object of the view: its name and, for the hatch of its cut, its material.
struct Obj {
    name: String,
    mat: Option<String>,
}

/// `triangles(pts, n)`: a polygon as triangles (earcut on the plane's two widest axes; a fan when it gives none).
fn triangles(pts: &[P3], n: P3) -> Vec<[P3; 3]> {
    let ax = if n[0].abs() >= n[1].abs() && n[0].abs() >= n[2].abs() {
        0
    } else if n[1].abs() >= n[2].abs() {
        1
    } else {
        2
    };
    let (u, v) = match ax {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let mut flat: Vec<f64> = Vec::with_capacity(pts.len() * 2);
    for p in pts {
        flat.push(p[u]);
        flat.push(p[v]);
    }
    let mut idx: Vec<usize> = if pts.len() == 3 { vec![0, 1, 2] } else { cc_m3d::earcut::earcut(&flat, &[]) };
    if idx.is_empty() {
        for i in 1..pts.len().saturating_sub(1) {
            idx.extend_from_slice(&[0, i, i + 1]);
        }
    }
    let mut out = Vec::new();
    for k in idx.as_chunks::<3>().0 {
        if let (Some(a), Some(b), Some(c)) = (pts.get(k[0]), pts.get(k[1]), pts.get(k[2])) {
            out.push([*a, *b, *c]);
        }
    }
    out
}

/// A face of the view: the merged face, its corners projected, the farthest depth and its number.
struct PFace {
    f: MergedFace,
    p: Vec<Vec<P3>>,
    far: f64,
    id: usize,
}

/// An edge of the view and the polygons next to it.
struct VEdge {
    obj: usize,
    a: P3,
    b: P3,
    adj: Vec<usize>,
    closed: bool,
}

/// The visible and hidden stretches of the edges of one object, in page mm.
#[derive(Default)]
struct Paths {
    v: Vec<[f64; 4]>,
    h: Vec<[f64; 4]>,
}

/// `viewSvg(model, camJson, opts)`: the view of the model as an SVG with layers, and the drawing as data. Errors: `view-svg.cancel`.
#[allow(clippy::too_many_lines)]
pub fn view_svg(model: &cc_m3d::Model, cam: &CamJson, o: &ViewOpts<'_>) -> Result<ViewSvgOut, String> {
    let pens = clean_pens(Some(&match &o.pens {
        Some(p) => p.clone(),
        None => serde_json::json!({
            "cut": {"w": 1, "style": "solid", "color": "#000000"},
            "outline": {"w": o.outline_width, "style": "solid", "color": "#000000"},
            "crease": {"w": o.edge_width, "style": "solid", "color": "#333333"},
            "hidden": {"w": 0.18, "style": "dashed", "color": "#555555"},
            "fill": {"color": "#6b7078"},
        }),
    }));
    let planes = &o.planes;
    let mut warnings: Vec<String> = Vec::new();
    let step = || -> Result<(), String> { if o.cancel.is_some_and(|c| c()) { Err("view-svg.cancel".to_string()) } else { Ok(()) } };
    // the camera: axes (x right, y up, z toward the eye)
    let persp = cam.persp;
    let az = vnorm([cam.eye[0] - cam.target[0], cam.eye[1] - cam.target[1], cam.eye[2] - cam.target[2]]);
    let mut axx = vcross(cam.up.unwrap_or([0.0, 0.0, 1.0]), az);
    if js::hypot3(axx[0], axx[1], axx[2]) < 1e-9 {
        axx = [1.0, 0.0, 0.0];
    }
    let axx = vnorm(axx);
    let axy = vcross(az, axx);
    let (eye, tg) = (cam.eye, cam.target);
    let th = crate::jsx::tan((cam.fov * std::f64::consts::PI) / 360.0);
    // ---- the polygons, merged ----
    let want_mat = !planes.is_empty() && o.hatch.is_some();
    let mut objs: Vec<Obj> = Vec::new();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    let mut raw: Vec<CutPoly> = Vec::new();
    {
        let cur = std::cell::Cell::new(0usize);
        let objs_c = std::cell::RefCell::new(&mut objs);
        let by_key_c = std::cell::RefCell::new(&mut by_key);
        let root_name = o.root_name.clone().unwrap_or_default();
        crate::meshimp::world_faces_shown_with(
            model,
            false,
            &mut |d, path, pc| {
                let mut key = d.id.clone();
                key.push('|');
                key.push_str(&path.iter().map(|x| js::num_str(*x)).collect::<Vec<_>>().join("."));
                let mut bk = by_key_c.borrow_mut();
                let mut ob = objs_c.borrow_mut();
                let idx = match bk.get(&key) {
                    Some(i) => *i,
                    None => {
                        let name = if !d.name.is_empty() {
                            d.name.clone()
                        } else if !root_name.is_empty() {
                            root_name.clone()
                        } else {
                            "Model".to_string()
                        };
                        ob.push(Obj { name, mat: if want_mat { material_of(d, pc) } else { None } });
                        bk.insert(key, ob.len() - 1);
                        ob.len() - 1
                    }
                };
                cur.set(idx);
            },
            &mut |corners, _path| {
                if corners.len() >= 3 {
                    raw.push(CutPoly::new(cur.get() as f64, corners.iter().map(|c| c.pos).collect(), corners[0].col));
                }
            },
        );
    }
    let polys = cut_polys(&raw, planes);
    let empty = |behind: usize, w: Vec<String>| ViewSvgOut {
        svg: String::new(),
        drawing: None,
        info: ViewInfo {
            faces: 0,
            merged: 0,
            visible: 0,
            hidden_faces: 0,
            objects: 0,
            width: 0.0,
            height: 0.0,
            scale: Some(o.scale),
            cycles: 0,
            behind,
            warnings: w,
            page_name: String::new(),
            cut: 0,
        },
    };
    if polys.is_empty() {
        return Ok(empty(0, vec!["empty".into()]));
    }
    step()?;
    let (faces, pinfo) = merge_faces(&polys);
    let mut behind = 0usize;
    let proj = |p: P3| -> Option<P3> {
        if !persp {
            let w = [p[0] - tg[0], p[1] - tg[1], p[2] - tg[2]];
            return Some([dot(w, axx), dot(w, axy), -dot(w, az)]);
        }
        let w = [p[0] - eye[0], p[1] - eye[1], p[2] - eye[2]];
        let cz = -dot(w, az);
        if cz < 1e-6 {
            return None;
        }
        Some([dot(w, axx) / cz / th, dot(w, axy) / cz / th, cz])
    };
    let to_eye = |p: P3| -> P3 { if persp { unit([eye[0] - p[0], eye[1] - p[1], eye[2] - p[2]]) } else { az } };
    let mut ff: Vec<PFace> = Vec::new();
    for f in &faces {
        let loops: Vec<Vec<Option<P3>>> = f.loops.iter().map(|lp| lp.iter().map(|p| proj(*p)).collect()).collect();
        if loops.iter().any(|lp| lp.iter().any(Option::is_none)) {
            behind += 1;
            continue;
        }
        let p: Vec<Vec<P3>> = loops.into_iter().map(|lp| lp.into_iter().flatten().collect()).collect();
        let mut far = f64::NEG_INFINITY;
        for lp in &p {
            for v in lp {
                far = js::max(far, v[2]);
            }
        }
        let id = ff.len();
        ff.push(PFace { f: f.clone(), p, far, id });
    }
    if behind > 0 {
        warnings.push("behind".into());
    }
    step()?;
    // ---- the extent of the picture (faces and, later, shadows) ----
    let mut bb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let (mut zmin, mut zmax) = (f64::INFINITY, f64::NEG_INFINITY);
    let grow = |bb: &mut [f64; 4], v: &[f64]| {
        bb[0] = js::min(bb[0], v[0]);
        bb[1] = js::min(bb[1], v[1]);
        bb[2] = js::max(bb[2], v[0]);
        bb[3] = js::max(bb[3], v[1]);
    };
    for f in &ff {
        for lp in &f.p {
            for v in lp {
                grow(&mut bb, v);
                zmin = js::min(zmin, v[2]);
                zmax = js::max(zmax, v[2]);
            }
        }
    }
    // ---- shadows on the ground (the plane z = 0) from the sun ----
    let sun: Option<P3> = o.sun.as_ref().filter(|s| s.len() == 3).map(|s| unit([s[0], s[1], s[2]]));
    let mut shadow_paths: BTreeMap<usize, Vec<Vec<[f64; 3]>>> = BTreeMap::new();
    if o.shadows {
        match sun.filter(|s| !(s[2] < 0.02)) {
            None => warnings.push("sun_down".into()),
            Some(sun) => {
                for (i, p) in polys.iter().enumerate() {
                    if !pinfo[i].ok || p.pts.iter().all(|v| v[2] <= 1e-9) {
                        continue;
                    }
                    let mut lp: Vec<P3> = Vec::new();
                    let mut bad = false;
                    for v in &p.pts {
                        let t = v[2] / sun[2];
                        match proj([v[0] - sun[0] * t, v[1] - sun[1] * t, 0.0]) {
                            Some(pr) => lp.push(pr),
                            None => {
                                bad = true;
                                break;
                            }
                        }
                    }
                    if bad {
                        continue;
                    }
                    let mut area = 0.0;
                    for k in 0..lp.len() {
                        let (a, b) = (lp[k], lp[(k + 1) % lp.len()]);
                        area += a[0] * b[1] - b[0] * a[1];
                    }
                    if area.abs() < 1e-14 {
                        continue;
                    }
                    if area < 0.0 {
                        lp.reverse();
                    }
                    for v in &lp {
                        grow(&mut bb, v);
                    }
                    shadow_paths.entry(p.obj as usize).or_default().push(lp);
                }
            }
        }
    }
    if !bb[0].is_finite() {
        let mut w = vec!["empty".to_string()];
        w.extend(warnings);
        return Ok(empty(behind, w));
    }
    step()?;
    // ---- the depth image ----
    let span_x = js::max(bb[2] - bb[0], 1e-9);
    let span_y = js::max(bb[3] - bb[1], 1e-9);
    let rs = (RASTER - 4.0) / js::max(span_x, span_y);
    let (wd, ht) = ((span_x * rs).ceil() + 4.0, (span_y * rs).ceil() + 4.0);
    let (wi, hi) = (wd as usize, ht as usize);
    let mut zbuf = vec![f64::INFINITY; wi * hi];
    let mut ids = vec![-1i32; wi * hi];
    let pix = |v: P3| -> P3 { [(v[0] - bb[0]) * rs + 2.0, (bb[3] - v[1]) * rs + 2.0, v[2]] };
    let range = js::max(zmax - zmin, 1e-9);
    let raster_tri = |a: P3, b: P3, c: P3, fun: &mut dyn FnMut(usize, f64)| {
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-12 {
            return;
        }
        let x0 = js::max(0.0, (js::min(js::min(a[0], b[0]), c[0]) - 0.5).floor());
        let x1 = js::min(wd - 1.0, (js::max(js::max(a[0], b[0]), c[0]) + 0.5).ceil());
        let y0 = js::max(0.0, (js::min(js::min(a[1], b[1]), c[1]) - 0.5).floor());
        let y1 = js::min(ht - 1.0, (js::max(js::max(a[1], b[1]), c[1]) + 0.5).ceil());
        let q = |z: f64| if persp { 1.0 / z } else { z };
        let (qa, qb, qc) = (q(a[2]), q(b[2]), q(c[2]));
        let mut y = y0;
        while y <= y1 {
            let mut x = x0;
            while x <= x1 {
                let (px, py) = (x + 0.5, y + 0.5);
                let w0 = ((b[0] - px) * (c[1] - py) - (b[1] - py) * (c[0] - px)) / area;
                let w1 = ((c[0] - px) * (a[1] - py) - (c[1] - py) * (a[0] - px)) / area;
                let w2 = 1.0 - w0 - w1;
                if !(w0 < -1e-7 || w1 < -1e-7 || w2 < -1e-7) {
                    let iq = w0 * qa + w1 * qb + w2 * qc;
                    fun((y as usize) * wi + x as usize, if persp { 1.0 / iq } else { iq });
                }
                x += 1.0;
            }
            y += 1.0;
        }
    };
    let tris: Vec<Vec<[P3; 3]>> = ff
        .iter()
        .map(|f| {
            let mut out = Vec::new();
            for mi in &f.f.members {
                for t in triangles(&polys[*mi].pts, pinfo[*mi].n) {
                    out.push(t.map(|p| pix(proj(p).unwrap_or([0.0, 0.0, 1.0]))));
                }
            }
            out
        })
        .collect();
    let mut work = 0usize;
    for f in &ff {
        for t in &tris[f.id] {
            raster_tri(t[0], t[1], t[2], &mut |i, d| {
                if d < zbuf[i] {
                    zbuf[i] = d;
                    ids[i] = f.id as i32;
                }
            });
        }
        work += 1;
        if work % 200 == 0 {
            step()?;
        }
    }
    let mut seen = vec![false; ff.len()];
    for i in &ids {
        if *i >= 0 {
            seen[*i as usize] = true;
        }
    }
    // what lies behind what: where a face is covered by the face that shows, it is drawn first
    let mut rel: Vec<usize> = Vec::new();
    let mut rel_set: HashSet<usize> = HashSet::new();
    let eps = range * 1e-7;
    work = 0;
    let nf = ff.len();
    for f in &ff {
        if seen[f.id] {
            for t in &tris[f.id] {
                raster_tri(t[0], t[1], t[2], &mut |i, d| {
                    let w = ids[i];
                    if w >= 0 && w as usize != f.id && d > zbuf[i] + eps && rel_set.insert(f.id * nf + w as usize) {
                        rel.push(f.id * nf + w as usize);
                    }
                });
            }
        }
        work += 1;
        if work % 200 == 0 {
            step()?;
        }
    }
    let vis: Vec<usize> = (0..nf).filter(|i| seen[*i]).collect();
    // faces: objects back to front, inside each the faces back to front
    let mut face_edges: Vec<(usize, usize)> = Vec::new();
    let mut obj_edges: Vec<usize> = Vec::new();
    let mut obj_set: HashSet<usize> = HashSet::new();
    let no = objs.len();
    for k in &rel {
        let (a, b) = (k / nf, k % nf);
        let (oa, ob) = (ff[a].f.obj as usize, ff[b].f.obj as usize);
        if oa == ob {
            face_edges.push((a, b));
        } else if obj_set.insert(oa * no + ob) {
            obj_edges.push(oa * no + ob);
        }
    }
    let mut obj_far = vec![f64::NEG_INFINITY; no];
    for i in &vis {
        let o_i = ff[*i].f.obj as usize;
        obj_far[o_i] = js::max(obj_far[o_i], ff[*i].far);
    }
    let far_f: Vec<f64> = ff.iter().map(|f| f.far).collect();
    let (ord, cyc1) = topo_order(nf, &face_edges, &far_f);
    let mut rank = vec![0usize; nf];
    for (i, id) in ord.iter().enumerate() {
        rank[*id] = i;
    }
    let obj_edges_p: Vec<(usize, usize)> = obj_edges.iter().map(|k| (k / no, k % no)).collect();
    let (obj_ord, cyc2) = topo_order(no, &obj_edges_p, &obj_far);
    let cycles = cyc1 + cyc2;
    step()?;
    // ---- edges: hard edges, silhouettes, free edges ----
    let cos_hard = crate::jsx::cos((o.hard_angle * std::f64::consts::PI) / 180.0);
    let mut face_of = vec![-1i64; polys.len()];
    for (fi, f) in faces.iter().enumerate() {
        for mi in &f.members {
            face_of[*mi] = fi as i64;
        }
    }
    let mut emap: Vec<VEdge> = Vec::new();
    let mut emap_ix: HashMap<String, usize> = HashMap::new();
    let on_same_cut = |a: P3, b: P3| planes.iter().any(|pl| (dot(pl.n, a) - pl.d).abs() <= 1e-6 && (dot(pl.n, b) - pl.d).abs() <= 1e-6);
    for (i, p) in polys.iter().enumerate() {
        if face_of[i] < 0 || p.cap.is_some() {
            continue;
        }
        let n = p.pts.len();
        for k in 0..n {
            let (a, b) = (p.pts[k], p.pts[(k + 1) % n]);
            let (ka, kb) = (vk(a), vk(b));
            if ka == kb {
                continue;
            }
            let key = format!("{}#{}", js::num_str(p.obj), if ka < kb { format!("{ka}>{kb}") } else { format!("{kb}>{ka}") });
            let ix = *emap_ix.entry(key).or_insert_with(|| {
                emap.push(VEdge { obj: p.obj as usize, a, b, adj: Vec::new(), closed: p.closed });
                emap.len() - 1
            });
            emap[ix].adj.push(i);
        }
    }
    let mut hard_l: BTreeMap<usize, Vec<(P3, P3)>> = BTreeMap::new();
    let mut outline_l: BTreeMap<usize, Vec<(P3, P3)>> = BTreeMap::new();
    let mut cut_l: BTreeMap<usize, Vec<(P3, P3)>> = BTreeMap::new();
    // the cut lines: the outline of every cap (each edge met once, or one way more than the other)
    if !planes.is_empty() {
        let mut caps: Vec<(usize, P3, P3, i64)> = Vec::new();
        let mut cap_ix: HashMap<String, usize> = HashMap::new();
        for p in &polys {
            let Some(cap) = p.cap else { continue };
            for k in 0..p.pts.len() {
                let (a, b) = (p.pts[k], p.pts[(k + 1) % p.pts.len()]);
                let (ka, kb) = (vk(a), vk(b));
                if ka == kb {
                    continue;
                }
                let key = format!("{}#{}#{}", js::num_str(p.obj), cap, if ka < kb { format!("{ka}>{kb}") } else { format!("{kb}>{ka}") });
                let ix = *cap_ix.entry(key).or_insert_with(|| {
                    caps.push((p.obj as usize, a, b, 0));
                    caps.len() - 1
                });
                caps[ix].3 += if ka < kb { 1 } else { -1 };
            }
        }
        for (obj, a, b, net) in caps {
            if net != 0 {
                cut_l.entry(obj).or_default().push((a, b));
            }
        }
    }
    for e in &emap {
        let fs: HashSet<i64> = e.adj.iter().map(|i| face_of[*i]).collect();
        let cls: &mut BTreeMap<usize, Vec<(P3, P3)>>;
        if e.adj.len() >= 2 && fs.len() == 1 {
            continue;
        }
        if e.adj.len() == 1 && e.closed && !planes.is_empty() && on_same_cut(e.a, e.b) {
            continue;
        }
        if e.adj.len() == 1 {
            cls = &mut outline_l;
        } else {
            let mid = [(e.a[0] + e.b[0]) / 2.0, (e.a[1] + e.b[1]) / 2.0, (e.a[2] + e.b[2]) / 2.0];
            let te = to_eye(mid);
            let sg: Vec<f64> = e.adj.iter().map(|i| sign(dot(pinfo[*i].n, te))).collect();
            let front = sg.iter().any(|s| *s > 0.0);
            let back = sg.iter().any(|s| *s < 0.0);
            let mut min_dot = 1.0;
            for x in 0..e.adj.len() {
                for y in x + 1..e.adj.len() {
                    min_dot = js::min(min_dot, dot(pinfo[e.adj[x]].n, pinfo[e.adj[y]].n));
                }
            }
            if front && back {
                cls = &mut outline_l;
            } else if min_dot < cos_hard {
                cls = &mut hard_l;
            } else {
                continue;
            }
        }
        cls.entry(e.obj).or_default().push((e.a, e.b));
    }
    step()?;
    // ---- the picture's page and mapping ----
    let margin = 10.0;
    let (k, pw, ph);
    let mut page_name = "auto".to_string();
    if persp {
        // perspective: fitted to the page, at most 250 mm on the long side when the page is automatic
        if o.page == "auto" {
            let m = 250.0 / js::max(span_x, span_y);
            k = m;
            pw = span_x * k + 2.0 * margin;
            ph = span_y * k + 2.0 * margin;
        } else {
            let [a, b] = page_size(&o.page);
            let land = span_x >= span_y;
            pw = if land { b } else { a };
            ph = if land { a } else { b };
            k = js::min((pw - 2.0 * margin) / span_x, (ph - 2.0 * margin) / span_y);
            page_name = o.page.clone();
        }
    } else {
        k = 1000.0 / o.scale;
        if o.page == "auto" {
            pw = span_x * k + 2.0 * margin;
            ph = span_y * k + 2.0 * margin;
        } else {
            let [a, b] = page_size(&o.page);
            let land = span_x >= span_y;
            pw = if land { b } else { a };
            ph = if land { a } else { b };
            page_name = o.page.clone();
            if span_x * k > pw - 2.0 * margin + 1e-6 || span_y * k > ph - 2.0 * margin + 1e-6 {
                warnings.push("too_big".into());
            }
        }
    }
    let (cx, cy) = ((bb[0] + bb[2]) / 2.0, (bb[1] + bb[3]) / 2.0);
    let mx = |x: f64| pw / 2.0 + (x - cx) * k;
    let my = |y: f64| ph / 2.0 - (y - cy) * k;
    // ---- visible stretches of the edges ----
    let tol = range * 1.5e-3 + 1e-9;
    let z3 = |ix: f64, iy: f64| -> f64 {
        let mut m = f64::NEG_INFINITY;
        for dy in [-1.0, 0.0, 1.0] {
            for dx in [-1.0, 0.0, 1.0] {
                let (x, y) = (ix + dx, iy + dy);
                if x.is_nan() || y.is_nan() || x < 0.0 || y < 0.0 || x >= wd || y >= ht {
                    continue;
                }
                let z = zbuf[(y as usize) * wi + x as usize];
                if z > m {
                    m = z;
                }
            }
        }
        m
    };
    let stretches = |a3: P3, b3: P3| -> Paths {
        let (Some(a), Some(b)) = (proj(a3), proj(b3)) else { return Paths::default() };
        let (pa, pb) = (pix(a), pix(b));
        let n = js::max(2.0, js::min(4000.0, js::hypot(&[pb[0] - pa[0], pb[1] - pa[1]]).ceil() + 1.0));
        let mut vis_r: Vec<[f64; 2]> = Vec::new();
        let mut hid_r: Vec<[f64; 2]> = Vec::new();
        let mut run_start = 0.0;
        let mut run_vis: Option<bool> = None;
        let at = |t: f64| -> P3 {
            let p3 = [a3[0] + (b3[0] - a3[0]) * t, a3[1] + (b3[1] - a3[1]) * t, a3[2] + (b3[2] - a3[2]) * t];
            proj(p3).unwrap_or([0.0, 0.0, 1.0])
        };
        let flush = |run_vis: Option<bool>, run_start: f64, i1: f64, vis_r: &mut Vec<[f64; 2]>, hid_r: &mut Vec<[f64; 2]>| {
            let Some(rv) = run_vis else { return };
            let (t0, t1) = (run_start / (n - 1.0), i1 / (n - 1.0));
            if i1 - run_start < 1.0 && n > 2.0 {
                return;
            }
            if rv { vis_r.push([t0, t1]) } else { hid_r.push([t0, t1]) }
        };
        let mut i = 0.0;
        while i < n {
            let v = at(i / (n - 1.0));
            let px = pix(v);
            let visible = v[2] <= z3(px[0].floor(), px[1].floor()) + tol;
            match run_vis {
                None => {
                    run_vis = Some(visible);
                    run_start = i;
                }
                Some(rv) if rv != visible => {
                    flush(run_vis, run_start, i - 1.0, &mut vis_r, &mut hid_r);
                    run_vis = Some(visible);
                    run_start = i;
                }
                _ => {}
            }
            i += 1.0;
        }
        flush(run_vis, run_start, n - 1.0, &mut vis_r, &mut hid_r);
        let seg = |r: &[f64; 2]| {
            let (p0, p1) = (at(r[0]), at(r[1]));
            [mx(p0[0]), my(p0[1]), mx(p1[0]), my(p1[1])]
        };
        Paths { v: vis_r.iter().map(seg).collect(), h: hid_r.iter().map(seg).collect() }
    };
    let paths_for = |map: &BTreeMap<usize, Vec<(P3, P3)>>, with_hidden: bool| -> BTreeMap<usize, Paths> {
        let mut out = BTreeMap::new();
        for (oi, list) in map {
            let mut p = Paths::default();
            for (a, b) in list {
                let s = stretches(*a, *b);
                p.v.extend(s.v);
                if with_hidden {
                    p.h.extend(s.h);
                }
            }
            if !p.v.is_empty() || !p.h.is_empty() {
                out.insert(*oi, p);
            }
        }
        out
    };
    let dashed = o.hidden == "dashed";
    let hard_p = paths_for(&hard_l, dashed);
    let out_p = paths_for(&outline_l, dashed);
    let cut_p = paths_for(&cut_l, dashed);
    step()?;
    // ---- the drawing as data (page millimetres, y down) ----
    let shade_color = |f: &PFace| -> String {
        if o.white {
            return "#ffffff".into();
        }
        let c = f.f.col.unwrap_or(DEFAULT_COLOUR);
        let mut s = 1.0;
        if o.shade {
            let te = to_eye(f.f.loops[0][0]);
            let nn = if dot(f.f.n, te) < 0.0 { [-f.f.n[0], -f.f.n[1], -f.f.n[2]] } else { f.f.n };
            let lv = sun.unwrap_or_else(|| unit([0.45, -0.75, 1.0]));
            s = 0.55 + 0.45 * js::max(0.0, dot(nn, lv));
        }
        let mut out = String::from("#");
        for v in c {
            out.push_str(&hex2(js::max(0.0, js::min(255.0, js::round(v * s)))));
        }
        out
    };
    let mm = |lp: &Vec<P3>| -> Vec<[f64; 2]> { lp.iter().map(|v| [mx(v[0]), my(v[1])]).collect() };
    let mut drawing = Drawing {
        scale: if persp { 0.0 } else { o.scale },
        width: pw,
        height: ph,
        labels: o.labels.clone(),
        pens: pens.clone(),
        shadows: Vec::new(),
        shadow_opacity: o.shadow_opacity,
        faces: Vec::new(),
        fills: Vec::new(),
        crease: Vec::new(),
        outline: Vec::new(),
        cut: Vec::new(),
        hidden: Vec::new(),
    };
    for (i, ob) in objs.iter().enumerate() {
        if let Some(sp) = shadow_paths.get(&i) {
            drawing.shadows.push(Shadow { obj: i as f64, name: ob.name.clone(), loops: sp.iter().map(mm).collect() });
        }
    }
    let mut by_obj: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut cap_obj: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut sorted = vis.clone();
    sorted.sort_by_key(|i| rank[*i]);
    for i in sorted {
        let f = &ff[i];
        // a cap is in front of everything behind its plane, or facing away and covered; so the fills go over the faces
        if f.f.cap.is_some() && dot(f.f.n, to_eye(f.f.loops[0][0])) <= 1e-9 {
            continue;
        }
        let to = if f.f.cap.is_some() { &mut cap_obj } else { &mut by_obj };
        to.entry(f.f.obj as usize).or_default().push(i);
    }
    for oi in &obj_ord {
        if let Some(list) = by_obj.get(oi) {
            drawing.faces.push(ObjFaces {
                obj: *oi as f64,
                name: objs[*oi].name.clone(),
                paths: list.iter().map(|i| FacePath { loops: ff[*i].p.iter().map(mm).collect(), color: shade_color(&ff[*i]) }).collect(),
                kind: None,
                hatch_color: None,
                hatch: Vec::new(),
            });
        }
    }
    for oi in &obj_ord {
        let Some(list) = cap_obj.get(oi) else { continue };
        let h = o.hatch.and_then(|hf| hf(objs[*oi].mat.as_deref()));
        let color = match &h {
            None => pens.fill_color.clone(),
            Some(h) if h.kind == "solid" => h.color.clone(),
            Some(_) => HATCH_PAPER.to_string(),
        };
        let mut hatch: Vec<[f64; 4]> = Vec::new();
        if let Some(h) = h.as_ref().filter(|h| h.kind != "solid") {
            for i in list {
                let f = &ff[*i];
                let (ex, ey) = plane_axes(f.f.n);
                let d = dot(f.f.n, f.f.loops[0][0]);
                let to3 = |[u, v]: [f64; 2]| -> P3 { [0, 1, 2].map(|c| ex[c] * u + ey[c] * v + f.f.n[c] * d) };
                let loops2: Vec<Vec<[f64; 2]>> =
                    f.f.loops.iter().map(|lp| lp.iter().map(|p| [dot(*p, ex), dot(*p, ey)]).collect()).collect();
                for [a, b] in hatch_segments(&h.kind, &loops2, h.scale, h.lines.as_deref()) {
                    hatch.extend(stretches(to3(a), to3(b)).v);
                }
            }
        }
        drawing.fills.push(ObjFaces {
            obj: *oi as f64,
            name: objs[*oi].name.clone(),
            paths: list.iter().map(|i| FacePath { loops: ff[*i].p.iter().map(mm).collect(), color: color.clone() }).collect(),
            kind: h.as_ref().map(|h| h.kind.clone()),
            hatch_color: h.as_ref().map(|h| h.color.clone()),
            hatch,
        });
    }
    let lines_of = |map: &BTreeMap<usize, Paths>| -> Vec<ObjLines> {
        obj_ord
            .iter()
            .filter_map(|oi| map.get(oi).map(|p| ObjLines { obj: *oi as f64, name: objs[*oi].name.clone(), segs: p.v.clone() }))
            .collect()
    };
    drawing.crease = lines_of(&hard_p);
    drawing.outline = lines_of(&out_p);
    drawing.cut = lines_of(&cut_p);
    for oi in &obj_ord {
        let segs: Vec<[f64; 4]> =
            [&hard_p, &out_p, &cut_p].iter().flat_map(|m| m.get(oi).map(|p| p.h.clone()).unwrap_or_default()).collect();
        if !segs.is_empty() {
            drawing.hidden.push(ObjLines { obj: *oi as f64, name: objs[*oi].name.clone(), segs });
        }
    }
    // ---- the SVG ----
    let svg = write_svg(&drawing, &o.title);
    let info = ViewInfo {
        faces: polys.len(),
        merged: faces.len(),
        visible: vis.len(),
        hidden_faces: nf - vis.len(),
        objects: objs.len(),
        width: pw,
        height: ph,
        scale: if persp { None } else { Some(o.scale) },
        cycles,
        behind,
        warnings,
        page_name,
        cut: drawing.fills.len(),
    };
    Ok(ViewSvgOut { svg, drawing: Some(drawing), info })
}

/// `Math.sign(x)` (NaN stays NaN).
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}
