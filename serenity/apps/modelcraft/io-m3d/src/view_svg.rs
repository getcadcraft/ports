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
