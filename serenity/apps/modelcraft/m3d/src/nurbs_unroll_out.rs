//! nurbs/unroll-out.js — the flat piece of Unroll as files at 1:1 in the document unit: DXF (R12 text; layers CUT, FOLD, MARK, and VALLEY /
//! BEND when there is something on them), SVG (the unit stated in the file) and a tiled PDF (sheet size and page overlap, a cross at each
//! corner of the trim box, the page label and a 100-unit check ruler). ASCII text out, like the JS. Ported from
//! `modelcraft-v0.17.0/app/nurbs/unroll-out.js`: `flat_items`, `to_dxf`, `to_svg`, `to_pdf_tiled`.

use crate::js;

type P2 = [f64; 2];

/// Sheet sizes in mm, portrait (JS `PAPERS`).
pub const PAPERS: [(&str, [f64; 2]); 6] = [
    ("A3", [297.0, 420.0]),
    ("A4", [210.0, 297.0]),
    ("A5", [148.0, 210.0]),
    ("A6", [105.0, 148.0]),
    ("A7", [74.0, 105.0]),
    ("Letter", [215.9, 279.4]),
];

fn mm_of(unit: &str) -> f64 {
    match unit {
        "mm" => 1.0,
        "cm" => 10.0,
        "m" => 1000.0,
        "in" => 25.4,
        "ft" => 304.8,
        _ => 1.0,
    }
}
fn insunits(unit: &str) -> i32 {
    match unit {
        "mm" => 4,
        "cm" => 5,
        "m" => 6,
        "in" => 1,
        "ft" => 2,
        _ => 0,
    }
}

/// `+x.toFixed(6)` as text; 0 under 1e-12.
fn f(x: f64) -> String {
    if x.abs() < 1e-12 {
        return "0".to_string();
    }
    js::num_str(js::str_num(&js::to_fixed(x, 6)))
}

#[derive(Debug, Clone, Default)]
pub struct CutLine {
    pub pts: Vec<P2>,
    pub closed: bool,
}
#[derive(Debug, Clone, Default)]
pub struct Text {
    pub at: P2,
    pub h: f64,
    pub text: String,
}
/// `report.unroll.geometry`: a net of a whole body (`net`) has its own lines; a single piece has an outline, holes, rulings and curves.
#[derive(Debug, Clone, Default)]
pub struct Geometry {
    pub net: bool,
    pub cut: Vec<CutLine>,
    pub fold: Vec<Vec<P2>>,
    pub valley: Vec<Vec<P2>>,
    pub bend: Vec<Vec<P2>>,
    pub texts: Vec<Text>,
    pub outline: Option<Vec<P2>>,
    pub holes: Vec<Vec<P2>>,
    pub rulings: Vec<Vec<P2>>,
    pub curves: Vec<Vec<P2>>,
}
#[derive(Debug, Clone, Default)]
pub struct Flat {
    pub cut: Vec<CutLine>,
    pub fold: Vec<Vec<P2>>,
    pub valley: Vec<Vec<P2>>,
    pub bend: Vec<Vec<P2>>,
    pub mark: Vec<Vec<P2>>,
    pub texts: Vec<Text>,
}

pub fn flat_items(g: &Geometry) -> Flat {
    if g.net {
        return Flat {
            cut: g.cut.iter().filter(|l| l.pts.len() > 1).cloned().collect(),
            fold: g.fold.clone(),
            valley: g.valley.clone(),
            bend: g.bend.clone(),
            mark: Vec::new(),
            texts: g.texts.clone(),
        };
    }
    let mut all: Vec<&Vec<P2>> = Vec::new();
    if let Some(o) = &g.outline {
        all.push(o);
    }
    all.extend(g.holes.iter());
    // JS: [outline, ...holes].filter(l => l && l.length > 2): an absent outline drops out
    Flat {
        cut: all.into_iter().filter(|l| l.len() > 2).map(|l| CutLine { pts: l.clone(), closed: true }).collect(),
        fold: g.rulings.clone(),
        valley: Vec::new(),
        bend: Vec::new(),
        mark: g.curves.iter().filter(|l| l.len() > 1).cloned().collect(),
        texts: Vec::new(),
    }
}

fn at(l: &[P2], i: usize) -> P2 {
    l.get(i).copied().unwrap_or([f64::NAN, f64::NAN])
}

pub fn to_dxf(g: &Geometry, unit: &str) -> String {
    let it = flat_items(g);
    let mut o: Vec<String> = Vec::new();
    let mut w = |code: i64, v: &str| {
        o.push(code.to_string());
        o.push(v.to_string());
    };
    w(0, "SECTION");
    w(2, "HEADER");
    w(9, "$ACADVER");
    w(1, "AC1009");
    w(9, "$INSUNITS");
    w(70, &insunits(unit).to_string());
    w(0, "ENDSEC");
    let mut layers: Vec<(&str, i32)> = vec![("CUT", 7), ("FOLD", 5), ("MARK", 8)];
    if !it.valley.is_empty() {
        layers.push(("VALLEY", 1));
    }
    if !it.bend.is_empty() {
        layers.push(("BEND", 9));
    }
    w(0, "SECTION");
    w(2, "TABLES");
    w(0, "TABLE");
    w(2, "LAYER");
    w(70, &layers.len().to_string());
    for (n, c) in &layers {
        w(0, "LAYER");
        w(2, n);
        w(70, "0");
        w(62, &c.to_string());
        w(6, "CONTINUOUS");
    }
    w(0, "ENDTAB");
    w(0, "ENDSEC");
    w(0, "SECTION");
    w(2, "ENTITIES");
    let poly = |w: &mut dyn FnMut(i64, &str), layer: &str, pts: &[P2], closed: bool| {
        w(0, "POLYLINE");
        w(8, layer);
        w(66, "1");
        w(70, if closed { "1" } else { "0" });
        let n = pts.len();
        let drop_last = closed && n > 1 && pts[0][0] == pts[n - 1][0] && pts[0][1] == pts[n - 1][1];
        let use_n = if drop_last { n - 1 } else { n };
        for p in &pts[..use_n] {
            w(0, "VERTEX");
            w(8, layer);
            w(10, &f(p[0]));
            w(20, &f(p[1]));
            w(30, "0");
        }
        w(0, "SEQEND");
        w(8, layer);
    };
    for l in &it.cut {
        poly(&mut w, "CUT", &l.pts, l.closed);
    }
    for (layer, list) in [("FOLD", &it.fold), ("VALLEY", &it.valley), ("BEND", &it.bend)] {
        for s in list {
            let (a, b) = (at(s, 0), at(s, 1));
            w(0, "LINE");
            w(8, layer);
            w(10, &f(a[0]));
            w(20, &f(a[1]));
            w(30, "0");
            w(11, &f(b[0]));
            w(21, &f(b[1]));
            w(31, "0");
        }
    }
    for t in &it.texts {
        w(0, "TEXT");
        w(8, "MARK");
        w(10, &f(t.at[0]));
        w(20, &f(t.at[1]));
        w(30, "0");
        w(40, &f(t.h));
        w(1, &t.text);
        w(72, "1");
        w(73, "2");
        w(11, &f(t.at[0]));
        w(21, &f(t.at[1]));
        w(31, "0");
    }
    for l in &it.mark {
        poly(&mut w, "MARK", l, false);
    }
    w(0, "ENDSEC");
    w(0, "EOF");
    o.join("\n") + "\n"
}

pub fn to_svg(g: &Geometry, unit: &str) -> String {
    let it = flat_items(g);
    let pad = 1.0;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut lists: Vec<&Vec<P2>> = it.cut.iter().map(|c| &c.pts).collect();
    lists.extend(it.mark.iter());
    lists.extend(it.fold.iter());
    lists.extend(it.valley.iter());
    lists.extend(it.bend.iter());
    for l in lists {
        for p in l {
            x0 = js::min(x0, p[0]);
            y0 = js::min(y0, p[1]);
            x1 = js::max(x1, p[0]);
            y1 = js::max(y1, p[1]);
        }
    }
    if !(x1 >= x0) {
        x0 = 0.0;
        y0 = 0.0;
        x1 = 1.0;
        y1 = 1.0;
    }
    let (ww, hh) = (x1 - x0 + 2.0 * pad, y1 - y0 + 2.0 * pad);
    let xx = |x: f64| f(x - x0 + pad);
    let yy = |y: f64| f(y1 - y + pad);
    let path = |l: &[P2], closed: bool| -> String {
        let body: Vec<String> = l.iter().map(|p| format!("{} {}", xx(p[0]), yy(p[1]))).collect();
        format!("M{}{}", body.join(" L"), if closed { " Z" } else { "" })
    };
    let mut out: Vec<String> = vec![
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>".to_string(),
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}{unit}\" height=\"{}{unit}\" viewBox=\"0 0 {} {}\" data-unit=\"{unit}\">",
            f(ww),
            f(hh),
            f(ww),
            f(hh)
        ),
        format!("<desc>Flat piece at 1:1. One drawing unit is 1 {unit}.</desc>"),
        "<g id=\"CUT\" fill=\"none\" stroke=\"#000000\" stroke-width=\"0.25\">".to_string(),
    ];
    out.extend(it.cut.iter().map(|l| format!("<path d=\"{}\"/>", path(&l.pts, l.closed))));
    out.push("</g>".to_string());
    out.push("<g id=\"FOLD\" fill=\"none\" stroke=\"#0057b8\" stroke-width=\"0.2\" stroke-dasharray=\"3 1.5\">".to_string());
    out.extend(it.fold.iter().map(|s| format!("<path d=\"{}\"/>", path(s, false))));
    out.push("</g>".to_string());
    if !it.valley.is_empty() {
        out.push("<g id=\"VALLEY\" fill=\"none\" stroke=\"#c0392b\" stroke-width=\"0.2\" stroke-dasharray=\"4 1 1 1\">".to_string());
        out.extend(it.valley.iter().map(|s| format!("<path d=\"{}\"/>", path(s, false))));
        out.push("</g>".to_string());
    }
    if !it.bend.is_empty() {
        out.push("<g id=\"BEND\" fill=\"none\" stroke=\"#9a9a9a\" stroke-width=\"0.12\">".to_string());
        out.extend(it.bend.iter().map(|s| format!("<path d=\"{}\"/>", path(s, false))));
        out.push("</g>".to_string());
    }
    out.push("<g id=\"MARK\" fill=\"none\" stroke=\"#808080\" stroke-width=\"0.2\">".to_string());
    out.extend(it.mark.iter().map(|l| format!("<path d=\"{}\"/>", path(l, false))));
    for t in &it.texts {
        let text: String = t.text.chars().filter(|c| !matches!(c, '<' | '&' | '>')).collect();
        out.push(format!(
            "<text x=\"{}\" y=\"{}\" font-family=\"sans-serif\" font-size=\"{}\" fill=\"#404040\" stroke=\"none\" text-anchor=\"middle\" dominant-baseline=\"central\">{}</text>",
            xx(t.at[0]),
            yy(t.at[1]),
            f(t.h),
            text
        ));
    }
    out.push("</g>".to_string());
    out.push("</svg>".to_string());
    out.join("\n") + "\n"
}

/// The sheet: a name in `PAPERS` (an unknown one is A4) or its own width and height in mm.
#[derive(Debug, Clone)]
pub enum Paper {
    Name(String),
    Size([f64; 2]),
}
#[derive(Debug, Clone)]
pub struct PdfOpts {
    pub unit: String,
    pub paper: Paper,
    pub overlap: f64,
    pub margin: f64,
}
impl Default for PdfOpts {
    fn default() -> Self {
        PdfOpts { unit: "mm".to_string(), paper: Paper::Name("A4".to_string()), overlap: 10.0, margin: 10.0 }
    }
}
#[derive(Debug, Clone)]
pub struct PdfOut {
    pub text: String,
    pub pages: usize,
    pub cols: f64,
    pub rows: f64,
    pub paper: String,
}

struct Plan {
    w: f64,
    h: f64,
    pw: f64,
    ph: f64,
    ov: f64,
    cols: f64,
    rows: f64,
    sx: f64,
    sy: f64,
}

fn utf16(s: &str) -> usize {
    s.encode_utf16().count()
}

pub fn to_pdf_tiled(g: &Geometry, o: &PdfOpts) -> PdfOut {
    let k = mm_of(&o.unit);
    let (overlap, margin) = (o.overlap, o.margin);
    let it = flat_items(g);
    let mut segs: Vec<(P2, P2, u8)> = Vec::new(); // style: 0 cut 1 fold 2 valley 3 bend 4 mark
    let sc = |p: &P2| [p[0] * k, p[1] * k];
    let mut lines: Vec<(&[P2], bool, u8)> = Vec::new();
    for a in &it.cut {
        lines.push((&a.pts, a.closed, 0));
    }
    for (list, st) in [(&it.fold, 1u8), (&it.valley, 2), (&it.bend, 3), (&it.mark, 4)] {
        for a in list {
            lines.push((a, false, st));
        }
    }
    for (l, closed, st) in lines {
        let pts: Vec<P2> = l.iter().map(sc).collect();
        let n = pts.len() as i64 - if closed { 0 } else { 1 };
        for i in 0..n.max(0) as usize {
            segs.push((pts[i], pts[(i + 1) % pts.len()], st));
        }
    }
    let (mut x1, mut y1) = (0.0f64, 0.0f64);
    for s in &segs {
        for p in [s.0, s.1] {
            x1 = js::max(x1, p[0]);
            y1 = js::max(y1, p[1]);
        }
    }
    let (base, mut paper_name) = match &o.paper {
        Paper::Size(a) => (*a, format!("{}x{}", js::num_str(a[0]), js::num_str(a[1]))),
        Paper::Name(n) => (PAPERS.iter().find(|(k2, _)| k2 == n).map_or([210.0, 297.0], |(_, v)| *v), n.clone()),
    };
    let plan = |w: f64, h: f64| -> Plan {
        let (pw, ph) = (w - 2.0 * margin, h - 2.0 * margin);
        let ov = js::min(overlap, js::min(pw, ph) / 2.0);
        let (sx, sy) = (pw - ov, ph - ov);
        Plan {
            w,
            h,
            pw,
            ph,
            ov,
            cols: if x1 <= pw + 1e-9 { 1.0 } else { ((x1 - ov) / sx - 1e-9).ceil() },
            rows: if y1 <= ph + 1e-9 { 1.0 } else { ((y1 - ov) / sy - 1e-9).ceil() },
            sx,
            sy,
        }
    };
    let (a, b) = (plan(base[0], base[1]), plan(base[1], base[0]));
    let p = if a.cols * a.rows <= b.cols * b.rows { a } else { b };
    let letter = |r: usize| -> String {
        let mut s = String::new();
        let mut n = r as i64;
        while n >= 0 {
            s.insert(0, char::from(65 + (n % 26) as u8));
            n = n / 26 - 1;
        }
        s
    };
    let pt = 72.0 / 25.4;
    struct Pg {
        content: String,
    }
    let mut pages: Vec<Pg> = Vec::new();
    let mut r = 0usize;
    while (r as f64) < p.rows {
        let mut c = 0usize;
        while (c as f64) < p.cols {
            let bx0 = c as f64 * p.sx;
            let ry = (p.rows - 1.0 - r as f64) * p.sy;
            let (bx_0, by_0, bx_1, by_1) = (bx0, ry, bx0 + p.pw, ry + p.ph);
            let mine: Vec<&(P2, P2, u8)> = segs
                .iter()
                .filter(|s| {
                    js::max(s.0[0], s.1[0]) >= bx_0 - 1e-9
                        && js::min(s.0[0], s.1[0]) <= bx_1 + 1e-9
                        && js::max(s.0[1], s.1[1]) >= by_0 - 1e-9
                        && js::min(s.0[1], s.1[1]) <= by_1 + 1e-9
                })
                .collect();
            if mine.is_empty() {
                c += 1;
                continue;
            }
            let xx = |x: f64| f((margin + x - bx_0) * pt);
            let yy = |y: f64| f((margin + y - by_0) * pt);
            let mut o2: Vec<String> = Vec::new();
            o2.push(format!("q {} {} {} {} re W n", f(margin * pt), f(margin * pt), f(p.pw * pt), f(p.ph * pt)));
            for (style, col, dash) in [
                (0u8, "0 0 0 RG 0.7 w", "[] 0 d"),
                (1, "0 0.34 0.72 RG 0.5 w", "[6 3] 0 d"),
                (2, "0.75 0.22 0.17 RG 0.5 w", "[8 2 2 2] 0 d"),
                (3, "0.6 0.6 0.6 RG 0.3 w", "[] 0 d"),
                (4, "0.5 0.5 0.5 RG 0.5 w", "[] 0 d"),
            ] {
                o2.push(col.to_string());
                o2.push(dash.to_string());
                for s in mine.iter().filter(|m| m.2 == style) {
                    o2.push(format!("{} {} m {} {} l S", xx(s.0[0]), yy(s.0[1]), xx(s.1[0]), yy(s.1[1])));
                }
            }
            for t in &it.texts {
                let (x, y, size) = (t.at[0] * k, t.at[1] * k, t.h * k * pt);
                // JS: `x < box.x0 || x > box.x1 || ...`: a NaN is not skipped
                if x < bx_0 || x > bx_1 || y < by_0 || y > by_1 {
                    continue;
                }
                let text: String = t.text.chars().filter(|c| !matches!(c, '(' | ')' | '\\')).collect();
                o2.push(format!(
                    "BT /F1 {} Tf 0.25 g {} {} Td ({}) Tj ET 0 g",
                    f(size),
                    f((margin + x - bx_0) * pt - size * 0.28 * utf16(&t.text) as f64),
                    f((margin + y - by_0) * pt - size * 0.35),
                    text
                ));
            }
            o2.push("Q".to_string());
            o2.push("0 0 0 RG 0.5 w [] 0 d".to_string());
            for (cx, cy) in [(margin, margin), (margin + p.pw, margin), (margin, margin + p.ph), (margin + p.pw, margin + p.ph)] {
                let (cx, cy) = (cx * pt, cy * pt);
                let l = 5.0 * pt;
                o2.push(format!(
                    "{} {} m {} {} l S {} {} m {} {} l S",
                    f(cx - l),
                    f(cy),
                    f(cx + l),
                    f(cy),
                    f(cx),
                    f(cy - l),
                    f(cx),
                    f(cy + l)
                ));
            }
            let label = format!(
                "{}{} - page {} - {} x {} - 1:1 {} - overlap {}",
                letter(r),
                c + 1,
                pages.len() + 1,
                js::num_str(p.cols),
                js::num_str(p.rows),
                paper_name,
                js::num_str(p.ov)
            );
            o2.push(format!("BT /F1 7 Tf {} {} Td ({}) Tj ET", f(margin * pt), f((p.h - margin / 2.0) * pt - 2.0), label));
            o2.push(format!(
                "{} {} m {} {} l S BT /F1 6 Tf {} {} Td (100 mm) Tj ET",
                f(margin * pt),
                f(margin * pt / 2.0),
                f((margin + 100.0) * pt),
                f(margin * pt / 2.0),
                f((margin + 102.0) * pt),
                f(margin * pt / 2.0 - 2.0)
            ));
            pages.push(Pg { content: o2.join("\n") });
            c += 1;
        }
        r += 1;
    }
    // the file: catalog 1, pages 2, font 3, then a page and a content stream for each page
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        String::new(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut kids: Vec<String> = Vec::new();
    for (i, pg) in pages.iter().enumerate() {
        let pid = 4 + i * 2;
        let cid = pid + 1;
        kids.push(format!("{pid} 0 R"));
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R >> >> /Contents {cid} 0 R >>",
            f(p.w * pt),
            f(p.h * pt)
        ));
        objs.push(format!("<< /Length {} >>\nstream\n{}\nendstream", utf16(&pg.content), pg.content));
    }
    objs[1] = format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), kids.len());
    let mut text = String::from("%PDF-1.4\n");
    let mut offs: Vec<usize> = Vec::new();
    for (i, body) in objs.iter().enumerate() {
        offs.push(utf16(&text));
        text.push_str(&format!("{} 0 obj\n{}\nendobj\n", i + 1, body));
    }
    let xref = utf16(&text);
    text.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
    for x in &offs {
        text.push_str(&format!("{x:010} 00000 n \n"));
    }
    text.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n", objs.len() + 1, xref));
    if p.w > base[0] {
        paper_name.push_str(" (landscape)");
    }
    PdfOut { text, pages: pages.len(), cols: p.cols, rows: p.rows, paper: paper_name }
}
