//! io/view-pdf.js (0.16): a line drawing of the view (view-svg.js's `drawing`) as a one-page vector PDF. The page is the
//! drawing's page in millimetres, so a parallel view at 1:N measures true at 100 % print size. Our own writer, no library. 64-bit.
//!
//! Errors are the JavaScript's own TypeError text where it would throw: a hatch without a colour.

use crate::formats_small::parse_int16;
use crate::view_svg::{Drawing, dash_of};
use cc_m3d::js;

const PT: f64 = 72.0 / 25.4;

fn f(v: f64) -> String {
    let r = js::round(v * 1000.0) / 1000.0;
    js::num_str(if r.is_nan() || r == 0.0 { 0.0 } else { r })
}
fn rgb(hex: &str) -> String {
    let u: Vec<u16> = hex.encode_utf16().collect();
    [1usize, 3, 5]
        .iter()
        .map(|k| {
            let part = String::from_utf16_lossy(u.get(*k..(*k + 2).min(u.len())).unwrap_or(&[]));
            f(parse_int16(&part) / 255.0)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `drawingPdf(drawing, { caption })`.
pub fn drawing_pdf(dw: &Drawing, caption: &str) -> Result<Vec<u8>, String> {
    let (w, h) = (dw.width * PT, dw.height * PT);
    let xs = |x: f64| f(x * PT);
    let ys = |y: f64| f(h - y * PT);
    let mut out: Vec<String> = vec!["1 J 1 j".into()];
    let loops = |out: &mut Vec<String>, ls: &[Vec<[f64; 2]>]| {
        for lp in ls {
            for (i, p) in lp.iter().enumerate() {
                out.push(format!("{} {}{}", xs(p[0]), ys(p[1]), if i > 0 { " l" } else { " m" }));
            }
            out.push("h".into());
        }
    };
    let fill = |out: &mut Vec<String>, p: &crate::view_svg::FacePath| {
        out.push(format!("{} rg {} RG {} w", rgb(&p.color), rgb(&p.color), f(0.05 * PT)));
        loops(out, &p.loops);
        out.push("B*".into());
    };
    let stroke = |out: &mut Vec<String>, segs: &[[f64; 4]]| {
        for s in segs {
            out.push(format!("{} {} m {} {} l", xs(s[0]), ys(s[1]), xs(s[2]), ys(s[3])));
        }
        out.push("S".into());
    };
    if !dw.shadows.is_empty() {
        out.push("q /Sh gs 0 0 0 rg".into());
        for g in &dw.shadows {
            loops(&mut out, &g.loops);
            out.push("f".into());
        }
        out.push("Q".into());
    }
    for g in &dw.faces {
        for p in &g.paths {
            fill(&mut out, p);
        }
    }
    for g in &dw.fills {
        for p in &g.paths {
            fill(&mut out, p);
        }
        if !g.hatch.is_empty() {
            let Some(hc) = g.hatch_color.as_deref() else { return Err("Cannot read properties of null (reading 'slice')".into()) };
            out.push(format!("{} RG {} w", rgb(hc), f(0.13 * PT)));
            stroke(&mut out, &g.hatch);
        }
    }
    for (pen, lines) in
        [(&dw.pens.crease, &dw.crease), (&dw.pens.outline, &dw.outline), (&dw.pens.cut, &dw.cut), (&dw.pens.hidden, &dw.hidden)]
    {
        let groups: Vec<_> = lines.iter().filter(|g| !g.segs.is_empty()).collect();
        if groups.is_empty() {
            continue;
        }
        let dash = dash_of(pen);
        let da = dash.map_or(String::new(), |d| {
            format!(" [{} {}] 0 d{}", f(d[0] * PT), f(d[1] * PT), if pen.style == "dashed" { " 0 J" } else { "" })
        });
        out.push(format!("q {} RG {} w{da}", rgb(&pen.color), f(pen.w * PT)));
        for g in groups {
            stroke(&mut out, &g.segs);
        }
        out.push("Q".into());
    }
    if !caption.is_empty() {
        let mut text = String::new();
        for u in caption.encode_utf16() {
            let c =
                if (0x20..=0x7e).contains(&u) || (0xa0..=0xff).contains(&u) { char::from_u32(u32::from(u)).unwrap_or('?') } else { '?' };
            if matches!(c, '\\' | '(' | ')') {
                text.push('\\');
            }
            text.push(c);
        }
        out.push(format!("0 0 0 rg BT /F1 8 Tf {} {} Td ({text}) Tj ET", f(10.0 * PT), f(3.5 * PT)));
    }
    let enc = |s: &str| -> Vec<u8> { s.encode_utf16().map(|u| (u & 0xff) as u8).collect() };
    let content = enc(&out.join("\n"));
    let mut bytes: Vec<u8> = Vec::new();
    let mut offsets = [0usize; 6];
    let mut obj = |bytes: &mut Vec<u8>, n: usize, head: &str, stream: Option<&[u8]>| {
        offsets[n] = bytes.len();
        bytes.extend(enc(&format!("{n} 0 obj\n{head}\n")));
        if let Some(s) = stream {
            bytes.extend(enc("stream\n"));
            bytes.extend_from_slice(s);
            bytes.extend(enc("\nendstream\n"));
        }
        bytes.extend(enc("endobj\n"));
    };
    bytes.extend(enc("%PDF-1.4\n%\u{e2}\u{e3}\u{cf}\u{d3}\n"));
    obj(&mut bytes, 1, "<< /Type /Catalog /Pages 2 0 R >>", None);
    obj(&mut bytes, 2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", None);
    obj(
        &mut bytes,
        3,
        &format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 4 0 R >> /ExtGState << /Sh << /ca {} >> >> >> /Contents 5 0 R >>",
            f(w),
            f(h),
            f(dw.shadow_opacity)
        ),
        None,
    );
    obj(&mut bytes, 4, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>", None);
    obj(&mut bytes, 5, &format!("<< /Length {} >>", content.len()), Some(&content));
    let xref = bytes.len();
    let mut x = String::from("xref\n0 6\n0000000000 65535 f \n");
    for off in offsets.iter().skip(1) {
        x.push_str(&format!("{off:010} 00000 n \n"));
    }
    bytes.extend(enc(&format!("{x}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n")));
    Ok(bytes)
}
