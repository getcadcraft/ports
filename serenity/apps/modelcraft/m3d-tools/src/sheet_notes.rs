//! sheet-notes.js — what explains a view on a sheet: chains of dimensions, detail callouts, notes with leaders and section
//! marks, drawn in paper millimeters (y down) as SVG text. The geometry and the drawing are here; `viewMap` (which needs a
//! scene's camera and the picture's extent from sheet-views.js, `resolveSource` and `extent`), `viewSection`, `sectionPlace`,
//! `notesLow` and `notesSvg` (which walk a sheet set that this crate does not have) are not. The caller gives the map of
//! the view ([`ViewMap`]) and the anchors' points as they stand now.

use cc_m3d::jsmath::JsMath;
use cc_m3d::model::Section;

type P3 = [f64; 3];

/// `CAP` of annoscale.js: capital height / font size of the sheet font (Helvetica).
pub const CAP: f64 = 0.718;

/// A note's text style: {text (mm, the height of a capital), end ('arrow' | 'tick' | 'dot'), size (mm)}.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub text: f64,
    pub end: String,
    pub size: f64,
}

/// A parallel, to-scale view as a map between the model and the paper.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewMap {
    /// paper mm per model meter
    pub k: f64,
    /// the view's centre on the page (mm)
    pub x: f64,
    pub y: f64,
    /// its size (mm)
    pub w: f64,
    pub h: f64,
    /// the picture's centre on the view plane (meters)
    pub ext: [f64; 2],
    /// the camera's axes (right, up, towards the eye)
    pub ax: [P3; 3],
    pub target: P3,
}
impl ViewMap {
    /// `map.toPage(p)`.
    pub fn to_page(&self, p: P3) -> [f64; 2] {
        let w = sub(p, self.target);
        let (xx, yy) = (dot(w, self.ax[0]), dot(w, self.ax[1]));
        [self.x + (xx - self.ext[0]) * self.k, self.y - (yy - self.ext[1]) * self.k]
    }
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
/// `f(v)`: a number as the markup writes it (three decimals, no -0).
fn f(v: f64) -> String {
    let r = cc_m3d::js::round(v * 1000.0) / 1000.0;
    cc_m3d::js::num_str(if r == 0.0 || r.is_nan() { 0.0 } else { r })
}
/// `esc(s)`: markup-safe text (control characters become spaces).
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{0}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => o.push(' '),
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c => o.push(c),
        }
    }
    o
}

/// `sectionCode(name)`: the letter a section goes by: a short name as it is, else the short last word of it, else the whole name.
pub fn section_code(name: &str) -> String {
    let s = cc_m3d::js::trim(name);
    if s.encode_utf16().count() <= 4 {
        return s.to_string();
    }
    // /\s(\S{1,4})$/
    if let Some(i) = s.rfind(|c: char| cc_m3d::js::is_ws(c)) {
        let w = &s[i..];
        let last = w.chars().next().map_or(0, char::len_utf8);
        let word = &w[last..];
        let n = word.encode_utf16().count();
        if (1..=4).contains(&n) && !word.chars().any(cc_m3d::js::is_ws) {
            return word.to_string();
        }
    }
    s.to_string()
}

/// One callout of a sheet set, numbered in order.
#[derive(Clone, Debug, PartialEq)]
pub struct CalloutRef {
    pub n: usize,
    pub sheet: String,
    pub note: String,
    pub target: String,
}
/// What `callouts` reads of a sheet: its id and its notes' (kind, id, target).
#[derive(Clone, Debug, PartialEq)]
pub struct SheetNotes {
    pub id: String,
    pub notes: Vec<(String, String, String)>,
}
/// `callouts(sheets)`: every callout of the set in order, with its number.
pub fn callouts(sheets: &[SheetNotes]) -> Vec<CalloutRef> {
    let mut out = Vec::new();
    for s in sheets {
        for (kind, id, target) in &s.notes {
            if kind == "callout" {
                out.push(CalloutRef { n: out.len() + 1, sheet: s.id.clone(), note: id.clone(), target: target.clone() });
            }
        }
    }
    out
}
/// `calloutOf(sheets, sheet, viewId)`: the callout that a detail view belongs to.
pub fn callout_of(sheets: &[SheetNotes], sheet: &str, view_id: &str) -> Option<CalloutRef> {
    callouts(sheets).into_iter().find(|c| c.sheet == sheet && c.target == view_id)
}

/// `chainDir(axis, P)`: the direction of a chain's line on paper.
pub fn chain_dir(axis: &str, p: &[[f64; 2]]) -> [f64; 2] {
    if axis == "y" {
        return [0.0, 1.0];
    }
    if axis == "aligned" && p.len() >= 2 {
        let (dx, dy) = (p[1][0] - p[0][0], p[1][1] - p[0][1]);
        let l = dx.hypot(dy);
        if l > 1e-9 {
            return [dx / l, dy / l];
        }
    }
    [1.0, 0.0]
}

/// A chain's line and lengths.
#[derive(Clone, Debug, PartialEq)]
pub struct ChainGeometry {
    /// the points on paper
    pub pts: Vec<[f64; 2]>,
    /// their feet on the line, in order along it
    pub on: Vec<[f64; 2]>,
    pub u: [f64; 2],
    pub n: [f64; 2],
    /// model meters between neighbors
    pub lengths: Vec<f64>,
}
/// `chainGeometry(model, map, note)` with the anchors' points `pts` (as `anchorAt` gives them).
pub fn chain_geometry(map: &ViewMap, pts: &[P3], axis: &str, off: f64) -> ChainGeometry {
    let p: Vec<[f64; 2]> = pts.iter().map(|a| map.to_page(*a)).collect();
    let u = chain_dir(axis, &p);
    let n = [-u[1], u[0]];
    let o = p.first().copied().unwrap_or([f64::NAN, f64::NAN]);
    let mut rows: Vec<([f64; 2], f64)> = p.iter().map(|q| (*q, (q[0] - o[0]) * u[0] + (q[1] - o[1]) * u[1])).collect();
    rows.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(core::cmp::Ordering::Equal));
    let on = rows.iter().map(|r| [o[0] + u[0] * r.1 + n[0] * off, o[1] + u[1] * r.1 + n[1] * off]).collect();
    let lengths = (1..rows.len()).map(|i| (rows[i].1 - rows[i - 1].1) / map.k).collect();
    ChainGeometry { pts: rows.iter().map(|r| r.0).collect(), on, u, n, lengths }
}

/// `chainOffset(map, anchors, axis, model, gap)`: a first offset that puts the line `gap` mm outside the points, on the side
/// away from the view's middle.
pub fn chain_offset(map: &ViewMap, pts: &[P3], axis: &str, gap: f64) -> f64 {
    let p: Vec<[f64; 2]> = pts.iter().map(|a| map.to_page(*a)).collect();
    let u = chain_dir(axis, &p);
    let n = [-u[1], u[0]];
    let o = p.first().copied().unwrap_or([f64::NAN, f64::NAN]);
    let d: Vec<f64> = p.iter().map(|q| (q[0] - o[0]) * n[0] + (q[1] - o[1]) * n[1]).collect();
    let mid = (map.x - o[0]) * n[0] + (map.y - o[1]) * n[1];
    let away = d.iter().sum::<f64>() / d.len() as f64 >= mid;
    let big = d.iter().copied().fold(f64::NEG_INFINITY, cc_m3d::js::max) + gap;
    let small = d.iter().copied().fold(f64::INFINITY, cc_m3d::js::min) - gap;
    cc_m3d::js::round((if away { big } else { small }) * 10.0) / 10.0
}

// ---- drawing ----
const FONT: &str = "font-family=\"Helvetica, Arial, sans-serif\" fill=\"#000\" stroke=\"none\"";
fn text(x: f64, y: f64, s: &str, mm: f64, extra: &str) -> String {
    format!("<text x=\"{}\" y=\"{}\" font-size=\"{}\" {} text-anchor=\"middle\"{}>{}</text>", f(x), f(y), f(mm / CAP), FONT, extra, esc(s))
}
fn ln(a: [f64; 2], b: [f64; 2], w: f64) -> String {
    format!(
        "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#000\" stroke-width=\"{}\"/>",
        f(a[0]),
        f(a[1]),
        f(b[0]),
        f(b[1]),
        cc_m3d::js::num_str(w)
    )
}
fn poly(pts: &[[f64; 2]]) -> String {
    format!(
        "<polygon points=\"{}\" fill=\"#000\" stroke=\"none\"/>",
        pts.iter().map(|p| format!("{},{}", f(p[0]), f(p[1]))).collect::<Vec<_>>().join(" ")
    )
}
fn add(a: [f64; 2], d: [f64; 2], s: f64) -> [f64; 2] {
    [a[0] + d[0] * s, a[1] + d[1] * s]
}
/// `endMark(tip, d, style)`: the mark at the end of a line: `tip` = the point, `d` = unit vector from the line out to the tip.
pub fn end_mark(tip: [f64; 2], d: [f64; 2], style: &Style) -> String {
    let (s, n) = (style.size, [-d[1], d[0]]);
    if style.end == "dot" {
        return format!("<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"#000\"/>", f(tip[0]), f(tip[1]), f(s / 4.0));
    }
    if style.end == "tick" {
        return ln(add(add(tip, d, s / 2.8), n, s / 2.8), add(add(tip, d, -s / 2.8), n, -s / 2.8), 0.35);
    }
    poly(&[tip, add(add(tip, d, -s), n, s / 5.0), add(add(tip, d, -s), n, -s / 5.0)])
}
/// `chainSvg(model, map, note, style, fmt)`; `fmt` = a length in meters as text.
pub fn chain_svg(map: &ViewMap, id: &str, pts: &[P3], axis: &str, off: f64, style: &Style, fmt: &dyn Fn(f64) -> String) -> String {
    let g = chain_geometry(map, pts, axis, off);
    let mut out = String::new();
    for (i, q) in g.on.iter().enumerate() {
        let p = g.pts[i];
        let l = (q[0] - p[0]).hypot(q[1] - p[1]);
        if l > 1.5 {
            let d = [(q[0] - p[0]) / l, (q[1] - p[1]) / l];
            out += &ln(add(p, d, 1.0), add(*q, d, 1.2), 0.18);
        }
    }
    if let (Some(a), Some(b)) = (g.on.first(), g.on.last()) {
        out += &ln(*a, *b, 0.18);
    }
    let mut angle = g.u[1].jatan2(g.u[0]) * 180.0 / core::f64::consts::PI;
    if angle > 89.999 || angle <= -90.001 {
        angle -= 180.0
            * if angle > 0.0 {
                1.0
            } else if angle < 0.0 {
                -1.0
            } else {
                angle
            };
    }
    let rad = angle * core::f64::consts::PI / 180.0;
    let up = [rad.jsin(), -rad.jcos()];
    for (i, m) in g.lengths.iter().enumerate() {
        let (a, b) = (g.on[i], g.on[i + 1]);
        let c = add([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], up, 0.8);
        out += &format!(
            "<g data-length=\"{}\">{}</g>",
            f(*m),
            text(c[0], c[1], &fmt(*m), style.text, &format!(" transform=\"rotate({} {} {})\"", f(angle), f(c[0]), f(c[1])))
        );
    }
    for (i, q) in g.on.iter().enumerate() {
        if i > 0 {
            out += &end_mark(*q, g.u, style);
        }
        if style.end == "arrow" && i < g.on.len() - 1 {
            out += &end_mark(*q, [-g.u[0], -g.u[1]], style);
        }
        if style.end != "arrow" && i == 0 {
            out += &end_mark(*q, g.u, style);
        }
    }
    format!("<g data-note=\"{}\" data-kind=\"chain\">{}</g>", esc(id), out)
}
/// `bubble(c, r, upper, lower, mm)`: a circle split by a line: the upper word over the lower one.
pub fn bubble(c: [f64; 2], r: f64, upper: &str, lower: &str, mm: f64) -> String {
    let fit = |s: &str, size: f64| {
        if s.encode_utf16().count() as f64 * size * 0.8 > r * 1.8 {
            format!(" textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\"", f(r * 1.7))
        } else {
            String::new()
        }
    };
    let small = mm * 0.75;
    format!(
        "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"#fff\" stroke=\"#000\" stroke-width=\"0.35\"/>{}<g data-mark=\"code\">{}</g><g data-mark=\"sheet\">{}</g>",
        f(c[0]),
        f(c[1]),
        f(r),
        ln([c[0] - r, c[1]], [c[0] + r, c[1]], 0.18),
        text(c[0], c[1] - 0.8, upper, mm, &fit(upper, mm)),
        text(c[0], c[1] + small + 0.8, lower, small, &fit(lower, small))
    )
}
/// `bubbleR(style)`.
pub fn bubble_r(style: &Style) -> f64 {
    cc_m3d::js::max(4.0, style.text * 2.0)
}
/// `calloutSvg(model, map, note, style, number, sheetNo)`: `at` = the anchor's point, `r` = the radius in meters.
pub fn callout_svg(map: &ViewMap, id: &str, at: P3, r: f64, style: &Style, number: &str, sheet_no: &str) -> String {
    let c = map.to_page(at);
    let (r, br) = (r * map.k, bubble_r(style));
    let d = [core::f64::consts::FRAC_1_SQRT_2, -core::f64::consts::FRAC_1_SQRT_2];
    let (edge, a) = (add(c, d, r), add(c, d, r + br + 5.0));
    format!(
        "<g data-note=\"{}\" data-kind=\"callout\"><circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"none\" stroke=\"#000\" stroke-width=\"0.35\" stroke-dasharray=\"3 1.5\"/>{}{}</g>",
        esc(id),
        f(c[0]),
        f(c[1]),
        f(r),
        ln(edge, add(a, d, -br), 0.25),
        bubble(a, br, number, sheet_no, style.text)
    )
}
/// `noteSvg(model, map, note, style)`: a note with a leader: `at` = the anchor's point, (`dx`, `dy`) mm to the words.
pub fn note_svg(map: &ViewMap, id: &str, at: P3, dx: f64, dy: f64, words: &str, style: &Style) -> String {
    let p = map.to_page(at);
    let t = [p[0] + dx, p[1] + dy];
    let side = if dx >= 0.0 { 1.0 } else { -1.0 };
    let elbow = [t[0] - side * 2.0, t[1]];
    let l = (p[0] - elbow[0]).hypot(p[1] - elbow[1]);
    let mark = if l > 1e-6 {
        let st = Style { end: if style.end == "dot" { "dot".into() } else { "arrow".into() }, ..style.clone() };
        end_mark(p, [(p[0] - elbow[0]) / l, (p[1] - elbow[1]) / l], &st)
    } else {
        String::new()
    };
    format!(
        "<g data-note=\"{}\" data-kind=\"note\">{}{}{}<text x=\"{}\" y=\"{}\" font-size=\"{}\" {} text-anchor=\"{}\">{}</text></g>",
        esc(id),
        ln(p, elbow, 0.25),
        ln(elbow, t, 0.25),
        mark,
        f(t[0] + side * 0.8),
        f(t[1] + style.text / 2.0),
        f(style.text / CAP),
        FONT,
        if side > 0.0 { "start" } else { "end" },
        esc(words)
    )
}

/// A section plane a view sees edge on, as a line across it.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark<T> {
    pub id: f64,
    pub code: String,
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// the paper unit vector the arrows point along
    pub look: [f64; 2],
    pub place: Option<T>,
}
/// `sectionMarks(model, sheets, map, over)`: the model's section planes the view sees edge on; `place_of(id)` = where the
/// view of that section is placed.
pub fn section_marks<T>(sections: &[(f64, Section)], map: &ViewMap, over: f64, place_of: &dyn Fn(f64) -> Option<T>) -> Vec<Mark<T>> {
    let mut out = Vec::new();
    for (id, s) in sections {
        if dot(s.n, map.ax[2]).abs() > 0.02 {
            continue;
        }
        // in view coordinates (X right, Y up, about the target) the plane is the line a·X + b·Y = c
        let (a, b) = (dot(s.n, map.ax[0]), dot(s.n, map.ax[1]));
        let c = dot(s.n, sub(s.p, map.target));
        let l = a.hypot(b);
        if l < 1e-9 {
            continue;
        }
        let o = [(a * c) / (l * l), (b * c) / (l * l)];
        let d = [-b / l, a / l];
        let half = [(map.w / 2.0 + over) / map.k, (map.h / 2.0 + over) / map.k];
        let mid = map.ext;
        let (mut t0, mut t1, mut hit) = (f64::NEG_INFINITY, f64::INFINITY, true);
        for i in 0..2 {
            if d[i].abs() < 1e-12 {
                if (o[i] - mid[i]).abs() > half[i] {
                    hit = false;
                }
                continue;
            }
            let x = (mid[i] - half[i] - o[i]) / d[i];
            let y = (mid[i] + half[i] - o[i]) / d[i];
            t0 = cc_m3d::js::max(t0, cc_m3d::js::min(x, y));
            t1 = cc_m3d::js::min(t1, cc_m3d::js::max(x, y));
        }
        if !hit || !(t1 > t0) {
            continue;
        }
        let page = |t: f64| [map.x + (o[0] + d[0] * t - map.ext[0]) * map.k, map.y - (o[1] + d[1] * t - map.ext[1]) * map.k];
        let (mut p, mut q) = (page(t0), page(t1));
        if p[0] > q[0] + 1e-9 || ((p[0] - q[0]).abs() <= 1e-9 && p[1] < q[1]) {
            core::mem::swap(&mut p, &mut q);
        }
        // the arrows point the way the section looks: at what is kept, against n
        out.push(Mark { id: *id, code: section_code(&s.name), a: p, b: q, look: [-a / l, b / l], place: place_of(*id) });
    }
    out
}
/// `markSvg(mark, style, sheetNo)`.
pub fn mark_svg<T>(mark: &Mark<T>, style: &Style, sheet_no: &str) -> String {
    let r = bubble_r(style);
    let l = (mark.b[0] - mark.a[0]).hypot(mark.b[1] - mark.a[1]);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    let u = [(mark.b[0] - mark.a[0]) / l, (mark.b[1] - mark.a[1]) / l];
    let mut out = format!(
        "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#000\" stroke-width=\"0.35\" stroke-dasharray=\"8 2 1.5 2\"/>",
        f(mark.a[0]),
        f(mark.a[1]),
        f(mark.b[0]),
        f(mark.b[1])
    );
    for (end, dir) in [(mark.a, -1.0), (mark.b, 1.0)] {
        let c = add(end, u, dir * r);
        let n = [-mark.look[1], mark.look[0]];
        out += &poly(&[add(c, mark.look, r * 1.7), add(add(c, n, r), mark.look, 0.0), add(add(c, n, -r), mark.look, 0.0)]);
        out += &bubble(c, r, &mark.code, sheet_no, style.text);
    }
    format!("<g data-section=\"{}\">{}</g>", cc_m3d::js::num_str(mark.id), out)
}
