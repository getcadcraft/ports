//! doc-odt.js (BimCraft 0.17.0, MW.1477): a document's blocks as an OpenDocument text file, `.odt`. No library: the package is written from the
//! OASIS OpenDocument 1.2 description with `bcf::zip`'s stored entries: `mimetype` first, then `META-INF/manifest.xml`, `content.xml`,
//! `styles.xml`, `meta.xml` and `Pictures/…` for any picture. The blocks are the JSON the JavaScript takes: `h`, `p`, `quote`, `hr`, `pagebreak`,
//! `ul`, `ol`, `table`, `image`; anything else is written as its plain text. Picture bytes are `{ "$u8": [numbers] }` (a `Uint8Array`).
//!
//! Where the JavaScript throws (a block that is `null`, runs that are not a list, a picture field that is not a byte list), the functions
//! return `Err` with the JavaScript's reason. Paper names other than `a4` and `letter` give A4 (the JavaScript also reads a few names
//! of `Object.prototype` there, which a person cannot type into a paper menu).

use serde_json::Value as J;

use crate::bcf;
use crate::js;
use crate::jsv::{self, sstr, sval};

pub const ODT_MIME: &str = "application/vnd.oasis.opendocument.text";
const MARGIN: f64 = 2.0; // cm, as the .docx (1134 twips) and the PDF (20 mm)
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";

fn ns() -> String {
    let mut s = String::new();
    for p in [
        "office:office",
        "style:style",
        "text:text",
        "table:table",
        "draw:drawing",
        "fo:xsl-fo-compatible",
        "svg:svg-compatible",
        "meta:meta",
    ] {
        if let Some((a, urn)) = p.split_once(':') {
            if !s.is_empty() {
                s.push(' ');
            }
            s.push_str(&format!("xmlns:{a}=\"urn:oasis:names:tc:opendocument:xmlns:{urn}:1.0\""));
        }
    }
    s.push_str(" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"");
    s
}

/// Text for XML: the five entities, and characters XML 1.0 does not allow dropped.
pub fn x(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let u = u32::from(c);
        let ok = matches!(u, 9 | 10 | 13) || (0x20..=0xD7FF).contains(&u) || (0xE000..=0xFFFD).contains(&u) || u >= 0x10000;
        if !ok {
            continue;
        }
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn paper_size(paper: &str) -> [f64; 2] {
    if paper == "letter" { [21.59, 27.94] } else { [21.0, 29.7] }
}

/// What a run starts from: `{ b: true }` for a header cell, `{ i: true }` for a quote, nothing otherwise.
#[derive(Clone, Copy, Default)]
pub struct Base {
    pub b: bool,
    pub i: bool,
}

struct RunStyle {
    s: String,
    b: bool,
    i: bool,
    u: bool,
    code: bool,
    href: Option<String>,
}

fn flag(r: &J, k: &str, base: bool) -> bool {
    match jsv::get(r, k) {
        Some(v) => jsv::truthy(Some(v)),
        None => base,
    }
}

fn runs_of(runs: Option<&J>, base: Base) -> Result<Vec<RunStyle>, String> {
    let list: &[J] = match runs {
        None | Some(J::Null) => &[],
        Some(J::Array(a)) => a,
        Some(J::Bool(false)) => &[],
        Some(J::Number(n)) if n.as_f64().is_some_and(|v| v == 0.0 || v.is_nan()) => &[],
        Some(J::String(s)) if s.is_empty() => &[],
        Some(_) => return Err("(runs || []).map is not a function".into()),
    };
    let mut out = Vec::new();
    for r in list {
        let s = match jsv::get(r, "s") {
            None | Some(J::Null) => String::new(),
            Some(v) => sval(Some(v)),
        };
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        if s.is_empty() {
            continue;
        }
        let href = match jsv::get(r, "href") {
            Some(h) if jsv::truthy(Some(h)) => Some(sval(Some(h))),
            _ => None,
        };
        out.push(RunStyle {
            s,
            b: flag(r, "b", base.b),
            i: flag(r, "i", base.i),
            u: flag(r, "u", false),
            code: flag(r, "code", false),
            href,
        });
    }
    Ok(out)
}

fn is_link(h: &str) -> bool {
    let l = js::lower(h);
    l.starts_with("http:") || l.starts_with("https:") || l.starts_with("mailto:")
}

/// `inlineXml(runs, base)`: the runs of one paragraph. OpenDocument collapses white space, so the second and later spaces of a run (and a space
/// that starts or ends the paragraph) are `<text:s/>`; a tab is `<text:tab/>` and a new line `<text:line-break/>`.
pub fn inline_xml(runs: Option<&J>, base: Base) -> Result<String, String> {
    let list = runs_of(runs, base)?;
    let mut space = true;
    let mut all = String::new();
    let count = list.len();
    for (idx, r) in list.iter().enumerate() {
        let mut out = String::new();
        let mut text = String::new();
        let mut n = 0usize;
        let last = idx + 1 == count;
        let chars: Vec<char> = r.s.chars().collect();
        let total = chars.len();
        let flush_text = |out: &mut String, text: &mut String| {
            out.push_str(&x(text));
            text.clear();
        };
        let flush_spaces = |out: &mut String, text: &mut String, n: &mut usize| {
            if *n > 0 {
                flush_text(out, text);
                if *n > 1 {
                    out.push_str(&format!("<text:s text:c=\"{n}\"/>"));
                } else {
                    out.push_str("<text:s/>");
                }
                *n = 0;
            }
        };
        for (k, &c) in chars.iter().enumerate() {
            if c == ' ' {
                if space || (last && k + 1 == total) {
                    n += 1;
                } else {
                    text.push(' ');
                    space = true;
                }
                continue;
            }
            flush_spaces(&mut out, &mut text, &mut n);
            if c == '\t' {
                flush_text(&mut out, &mut text);
                out.push_str("<text:tab/>");
                space = false;
            } else if c == '\n' {
                flush_text(&mut out, &mut text);
                out.push_str("<text:line-break/>");
                space = true;
            } else {
                text.push(c);
                space = false;
            }
        }
        flush_spaces(&mut out, &mut text, &mut n);
        flush_text(&mut out, &mut text);
        let style = format!(
            "{}{}{}{}",
            if r.b { "B" } else { "" },
            if r.i { "I" } else { "" },
            if r.u { "U" } else { "" },
            if r.code { "C" } else { "" }
        );
        if !style.is_empty() {
            out = format!("<text:span text:style-name=\"T{style}\">{out}</text:span>");
        }
        if let Some(h) = &r.href {
            if is_link(h) {
                out = format!("<text:a xlink:type=\"simple\" xlink:href=\"{}\">{out}</text:a>", x(h));
            }
        }
        all.push_str(&out);
    }
    Ok(all)
}

fn para(inner: &str, style: &str) -> String {
    format!("<text:p text:style-name=\"{style}\">{inner}</text:p>")
}

/// `listXml(b, nested)`: a list and its nested lists.
pub fn list_xml(b: &J, nested: bool) -> Result<String, String> {
    let items: &[J] = match jsv::get(b, "items") {
        Some(J::Array(a)) => a,
        Some(v) if jsv::truthy(Some(v)) => return Err("(b.items || []).map is not a function".into()),
        _ => &[],
    };
    let mut inner = String::new();
    for it in items {
        let (runs, sub): (Option<&J>, String) = match it {
            J::Array(_) => (Some(it), String::new()),
            J::Null => (None, String::new()),
            _ => {
                let sub = match jsv::get(it, "sub") {
                    Some(s) if jsv::truthy(Some(s)) => list_xml(s, true)?,
                    _ => String::new(),
                };
                (jsv::get(it, "runs"), sub)
            }
        };
        inner.push_str("<text:list-item>");
        inner.push_str(&para(&inline_xml(runs, Base::default())?, "ListItem"));
        inner.push_str(&sub);
        inner.push_str("</text:list-item>");
    }
    if inner.is_empty() {
        return Ok(String::new());
    }
    let style = if nested {
        String::new()
    } else {
        format!(" text:style-name=\"{}\"", if jsv::get(b, "t") == Some(&J::String("ol".into())) { "LNumber" } else { "LBullet" })
    };
    Ok(format!("<text:list{style}>{inner}</text:list>"))
}

fn len_of_row(r: &J) -> Result<usize, String> {
    match r {
        J::Array(a) => Ok(a.len()),
        J::String(s) => Ok(js::len16(s)),
        _ => Err("a table row that is not a list".into()),
    }
}

/// `a + j` in JavaScript for the column of a merge (a string joins, a number adds), as the text that goes into the key.
fn plus_text(a: Option<&J>, j: usize) -> String {
    match a {
        Some(J::String(s)) => format!("{s}{j}"),
        Some(J::Array(_) | J::Object(_)) => format!("{}{j}", sval(a)),
        other => js::num_str(jsv::num(other) + j as f64),
    }
}

/// `tableXml(b, n, width)`: `(styles, xml)` of a table.
pub fn table_xml(b: &J, n: usize, width: f64) -> Result<(String, String), String> {
    let take = |k: &str| -> Result<Vec<J>, String> {
        match jsv::get(b, k) {
            Some(J::Array(a)) => Ok(a.clone()),
            Some(J::String(s)) if k == "rows" => Ok(s.chars().map(|c| J::String(c.to_string())).collect()),
            Some(v) if jsv::truthy(Some(v)) && k == "rows" => Err("b.rows is not iterable".into()),
            Some(v) if jsv::truthy(Some(v)) => Ok(vec![]),
            _ => Ok(vec![]),
        }
    };
    let head = match jsv::get(b, "head") {
        Some(J::Array(a)) => J::Array(a.clone()),
        Some(v) if jsv::truthy(Some(v)) => v.clone(),
        _ => J::Array(vec![]),
    };
    let mut all: Vec<J> = vec![head];
    all.extend(take("rows")?);
    let mut cols = 1usize;
    for r in &all {
        cols = cols.max(len_of_row(r)?);
    }
    let mut covered: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut spans: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
    let span_list: &[J] = match jsv::get(b, "spans") {
        Some(J::Array(a)) => a,
        Some(v) if jsv::truthy(Some(v)) => return Err("b.spans is not iterable".into()),
        _ => &[],
    };
    for s in span_list {
        if s.is_null() {
            return Err("Cannot read properties of null (reading 'c')".into());
        }
        let wide = js::min(cols as f64 - jsv::num(jsv::get(s, "c")), jsv::num(jsv::get(s, "cols")));
        let key = format!("{}:{}", sstr(jsv::get(s, "r")), sstr(jsv::get(s, "c")));
        if !(wide > 1.0) || covered.contains(&key) {
            continue;
        }
        spans.insert(key, wide);
        let mut j = 1usize;
        while (j as f64) < wide {
            covered.insert(format!("{}:{}", sstr(jsv::get(s, "r")), plus_text(jsv::get(s, "c"), j)));
            j += 1;
        }
    }
    let align_at = |j: usize| -> Option<String> {
        match jsv::get(b, "align") {
            Some(J::Array(a)) => a.get(j).and_then(|v| if let J::String(s) = v { Some(s.clone()) } else { None }),
            Some(J::String(s)) => s.chars().nth(j).map(|c| c.to_string()),
            _ => None,
        }
    };
    let row = |cells: &J, i: usize| -> Result<String, String> {
        let head_row = i == 0;
        let mut out = String::from("<table:table-row>");
        for j in 0..cols {
            if covered.contains(&format!("{i}:{j}")) {
                out.push_str("<table:covered-table-cell/>");
                continue;
            }
            let a = align_at(j);
            let al = if a.as_deref() == Some("c") {
                "C"
            } else if !head_row && a.as_deref() == Some("r") {
                "R"
            } else {
                "L"
            };
            let wide = spans.get(&format!("{i}:{j}"));
            let cell = match cells {
                J::Array(a) => a.get(j),
                J::String(s) if s.chars().nth(j).is_some() => return Err("(runs || []).map is not a function".into()),
                _ => None,
            };
            out.push_str(&format!(
                "<table:table-cell table:style-name=\"Cell\" office:value-type=\"string\"{}>",
                wide.map_or(String::new(), |w| format!(" table:number-columns-spanned=\"{}\"", js::num_str(*w)))
            ));
            out.push_str(&para(&inline_xml(cell, Base { b: head_row, i: false })?, &format!("Cell{al}")));
            out.push_str("</table:table-cell>");
        }
        out.push_str("</table:table-row>");
        Ok(out)
    };
    let styles = format!(
        "<style:style style:name=\"Table{n}\" style:family=\"table\"><style:table-properties style:width=\"{}cm\" table:align=\"margins\"/></style:style><style:style style:name=\"Table{n}.col\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"{}cm\"/></style:style>",
        js::to_fixed(width, 3),
        js::to_fixed(width / cols as f64, 3)
    );
    let mut xml = format!(
        "<table:table table:name=\"Table{n}\" table:style-name=\"Table{n}\"><table:table-column table:style-name=\"Table{n}.col\" table:number-columns-repeated=\"{cols}\"/><table:table-header-rows>"
    );
    xml.push_str(&row(&all[0], 0)?);
    xml.push_str("</table:table-header-rows>");
    for (i, r) in all.iter().enumerate().skip(1) {
        xml.push_str(&row(r, i)?);
    }
    xml.push_str("</table:table>");
    Ok((styles, xml))
}

/// A picture found by [`picture_info`]: media type, file extension, size in pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub media: &'static str,
    pub ext: &'static str,
    pub w: f64,
    pub h: f64,
}

/// The bytes of a `{ "$u8": [...] }` value.
fn bytes_of(v: &J) -> Option<Vec<u8>> {
    let a = jsv::get(v, "$u8")?.as_array()?;
    Some(a.iter().map(|n| (jsv::num(Some(n)) as i64 & 255) as u8).collect())
}

/// `pictureInfo(d)`: PNG or JPEG: type, extension and size in pixels, or None.
pub fn picture_info(d: Option<&J>) -> Result<Option<Picture>, String> {
    let Some(v) = d.filter(|v| jsv::truthy(Some(v))) else {
        return Ok(None);
    };
    let Some(d) = bytes_of(v) else {
        let short = match v {
            J::Array(a) => a.len() < 24,
            J::String(s) => js::len16(s) < 24,
            _ => false,
        };
        return if short { Ok(None) } else { Err("Cannot read properties of undefined (reading 'byteLength')".into()) };
    };
    if d.len() < 24 {
        return Ok(None);
    }
    let be32 = |p: usize| d.get(p..p + 4).map_or(0.0, |s| f64::from(u32::from_be_bytes([s[0], s[1], s[2], s[3]])));
    let be16 = |p: usize| d.get(p..p + 2).map_or(0.0, |s| f64::from(u16::from_be_bytes([s[0], s[1]])));
    if d[..4] == [0x89, 0x50, 0x4e, 0x47] {
        return Ok(Some(Picture { media: "image/png", ext: "png", w: be32(16), h: be32(20) }));
    }
    if d[0] == 0xff && d[1] == 0xd8 {
        let mut p = 2usize;
        while p + 9 < d.len() {
            if d[p] != 0xff {
                return Ok(None);
            }
            let m = d[p + 1];
            if m == 0xff {
                p += 1;
                continue;
            }
            if (0xc0..=0xcf).contains(&m) && m != 0xc4 && m != 0xc8 && m != 0xcc {
                return Ok(Some(Picture { media: "image/jpeg", ext: "jpg", w: be16(p + 7), h: be16(p + 5) }));
            }
            p += 2 + be16(p + 2) as usize;
        }
    }
    Ok(None)
}

/// `plain(v)`: the plain text a block of an unknown kind holds.
pub fn plain(v: &J) -> String {
    match v {
        J::Null => String::new(),
        J::String(s) => s.clone(),
        J::Array(a) => {
            let every = a.iter().all(|r| matches!(jsv::get(r, "s"), Some(J::String(_))));
            a.iter().map(plain).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(if every { "" } else { " " })
        }
        J::Object(m) => {
            if m.contains_key("$u8") {
                return String::new();
            }
            if let Some(J::String(s)) = m.get("s") {
                return s.clone();
            }
            m.iter().filter(|(k, _)| k.as_str() != "t").map(|(_, y)| plain(y)).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
        }
        other => sval(Some(other)),
    }
}

struct PictureFile {
    name: String,
    data: Vec<u8>,
    media: &'static str,
}

struct Body {
    xml: String,
    styles: String,
    pictures: Vec<PictureFile>,
}

fn body(blocks: &[J], width: f64) -> Result<Body, String> {
    let mut out: Vec<String> = Vec::new();
    let mut styles: Vec<String> = Vec::new();
    let mut pictures: Vec<PictureFile> = Vec::new();
    let mut tables = 0usize;
    let mut break_next = false;
    for b in blocks {
        if b.is_null() {
            return Err("Cannot read properties of null (reading 't')".into());
        }
        let t = match jsv::get(b, "t") {
            Some(J::String(s)) => s.as_str(),
            _ => "",
        };
        if t == "pagebreak" {
            if break_next {
                out.push(para("", "PageBreak"));
            }
            break_next = true;
            continue;
        }
        if break_next {
            out.push(para("", "PageBreak"));
            break_next = false;
        }
        let runs = jsv::get(b, "runs");
        let image_info = if t == "image" { picture_info(jsv::get(b, "data"))? } else { None };
        if t == "h" {
            let lv = jsv::get(b, "level");
            let level = if jsv::truthy(lv) { jsv::num(lv) } else { 1.0 };
            let n = js::min(4.0, js::max(1.0, level));
            out.push(format!(
                "<text:h text:style-name=\"Heading_20_{0}\" text:outline-level=\"{0}\">{1}</text:h>",
                js::num_str(n),
                inline_xml(runs, Base::default())?
            ));
        } else if t == "p" {
            out.push(para(&inline_xml(runs, Base::default())?, "Standard"));
        } else if t == "quote" {
            out.push(para(&inline_xml(runs, Base { b: false, i: true })?, "Quote"));
        } else if t == "hr" {
            out.push(para("", "Rule"));
        } else if t == "ul" || t == "ol" {
            out.push(list_xml(b, false)?);
        } else if t == "table" {
            tables += 1;
            let (st, xml) = table_xml(b, tables, width)?;
            styles.push(st);
            out.push(xml);
            out.push(para("", "Standard"));
        } else if let Some(info) = image_info {
            let data = jsv::get(b, "data").and_then(bytes_of).unwrap_or_default();
            let name = format!("Pictures/image{}.{}", pictures.len() + 1, info.ext);
            pictures.push(PictureFile { name: name.clone(), data, media: info.media });
            // the size asked for, else 96 pixels to the inch; never wider than the text
            let bw = jsv::get(b, "width");
            let bh = jsv::get(b, "height");
            let ask_w = jsv::num(bw) > 0.0;
            let mut w = if ask_w { jsv::num(bw) } else { info.w * 2.54 / 96.0 };
            let mut w_raw = ask_w && !matches!(bw, Some(J::Number(_)));
            let ratio = {
                let r = info.h / info.w;
                if r == 0.0 || r.is_nan() { 1.0 } else { r }
            };
            let ask_h = jsv::num(bh) > 0.0;
            let mut h = if ask_h { jsv::num(bh) } else { w * ratio };
            let mut h_raw = ask_h && !matches!(bh, Some(J::Number(_)));
            if w > width {
                h *= width / w;
                h_raw = false;
                w = width;
                w_raw = false;
            }
            if w_raw || h_raw {
                return Err("w.toFixed is not a function".into());
            }
            let alt = match jsv::get(b, "alt") {
                Some(a) if jsv::truthy(Some(a)) => format!("<svg:title>{}</svg:title>", x(&sval(Some(a)))),
                _ => String::new(),
            };
            out.push(para(
                &format!(
                    "<draw:frame draw:name=\"Picture{}\" draw:style-name=\"Frame\" text:anchor-type=\"as-char\" svg:width=\"{}cm\" svg:height=\"{}cm\"><draw:image xlink:href=\"{name}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>{alt}</draw:frame>",
                    pictures.len(),
                    js::to_fixed(w, 3),
                    js::to_fixed(h, 3)
                ),
                "Standard",
            ));
        } else {
            let s = if t == "image" {
                match jsv::get(b, "alt") {
                    Some(a) if jsv::truthy(Some(a)) => sval(Some(a)),
                    _ => String::new(),
                }
            } else {
                plain(b)
            };
            if !s.is_empty() {
                out.push(para(&inline_xml(Some(&J::Array(vec![serde_json::json!({ "s": s })])), Base::default())?, "Standard"));
            }
        }
    }
    if break_next {
        out.push(para("", "PageBreak"));
    }
    Ok(Body { xml: out.concat(), styles: styles.concat(), pictures })
}

fn pt(n: f64) -> String {
    format!("{}pt", js::num_str(n))
}

/// `paraStyle(name, pp, tp, extra)`: a paragraph style built on Standard.
pub fn para_style(name: &str, pp: &str, tp: &str, extra: &str) -> String {
    format!(
        "<style:style style:name=\"{name}\" style:family=\"paragraph\" style:parent-style-name=\"Standard\"{extra}>{}{}</style:style>",
        if pp.is_empty() { String::new() } else { format!("<style:paragraph-properties {pp}/>") },
        if tp.is_empty() { String::new() } else { format!("<style:text-properties {tp}/>") }
    )
}

const BOLD: &str = "fo:font-weight=\"bold\" style:font-weight-asian=\"bold\" style:font-weight-complex=\"bold\"";
fn size(n: f64) -> String {
    format!("fo:font-size=\"{0}\" style:font-size-asian=\"{0}\" style:font-size-complex=\"{0}\"", pt(n))
}

/// `listStyle(name, numbered)`: ten levels of bullets or numbers.
pub fn list_style(name: &str, numbered: bool) -> String {
    let mut levels = String::new();
    for l in 1..=10usize {
        let left = js::to_fixed(l as f64, 2);
        let align = format!(
            "<style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"><style:list-level-label-alignment text:label-followed-by=\"listtab\" text:list-tab-stop-position=\"{left}cm\" fo:text-indent=\"-0.75cm\" fo:margin-left=\"{left}cm\"/></style:list-level-properties>"
        );
        if numbered {
            levels.push_str(&format!("<text:list-level-style-number text:level=\"{l}\" style:num-format=\"1\" style:num-suffix=\".\">{align}</text:list-level-style-number>"));
        } else {
            levels.push_str(&format!(
                "<text:list-level-style-bullet text:level=\"{l}\" text:bullet-char=\"{}\">{align}</text:list-level-style-bullet>",
                if l % 2 == 1 { '•' } else { '◦' }
            ));
        }
    }
    format!("<text:list-style style:name=\"{name}\">{levels}</text:list-style>")
}

pub fn styles_xml(paper: &str) -> String {
    let [w, h] = paper_size(paper);
    let mut headings = String::new();
    for n in 1..=4usize {
        headings.push_str(&format!(
            "<style:style style:name=\"Heading_20_{n}\" style:display-name=\"Heading {n}\" style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:next-style-name=\"Standard\" style:default-outline-level=\"{n}\"><style:paragraph-properties fo:margin-top=\"{}\" fo:margin-bottom=\"{}\" fo:keep-with-next=\"always\"/><style:text-properties {BOLD} {}/></style:style>",
            pt([0.0, 18.0, 14.0, 10.0, 8.0][n]),
            pt([0.0, 8.0, 6.0, 4.0, 3.0][n]),
            size([0.0, 18.0, 14.0, 12.0, 11.0][n])
        ));
    }
    format!(
        "{HEAD}<office:document-styles {} office:version=\"1.2\"><office:styles><style:default-style style:family=\"paragraph\"><style:paragraph-properties fo:margin-top=\"0pt\" fo:margin-bottom=\"6pt\" fo:line-height=\"110%\"/><style:text-properties style:font-name=\"Calibri\" fo:font-family=\"Calibri\" {} fo:language=\"en\" fo:country=\"US\"/></style:default-style><style:style style:name=\"Standard\" style:family=\"paragraph\" style:class=\"text\"/>{headings}{}{}</office:styles><office:automatic-styles><style:page-layout style:name=\"Page\"><style:page-layout-properties fo:page-width=\"{}cm\" fo:page-height=\"{}cm\" style:print-orientation=\"portrait\" fo:margin-top=\"{m}cm\" fo:margin-bottom=\"{m}cm\" fo:margin-left=\"{m}cm\" fo:margin-right=\"{m}cm\"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name=\"Standard\" style:page-layout-name=\"Page\"/></office:master-styles></office:document-styles>",
        ns(),
        size(10.5),
        list_style("LBullet", false),
        list_style("LNumber", true),
        js::num_str(w),
        js::num_str(h),
        m = js::num_str(MARGIN)
    )
}

const FONTS: &str = "<office:font-face-decls><style:font-face style:name=\"Calibri\" svg:font-family=\"Calibri\" style:font-family-generic=\"swiss\"/><style:font-face style:name=\"Courier New\" svg:font-family=\"&apos;Courier New&apos;\" style:font-family-generic=\"modern\" style:font-pitch=\"fixed\"/></office:font-face-decls>";

/// `contentStyles()`: the automatic styles of content.xml.
pub fn content_styles() -> String {
    let cell = "fo:margin-top=\"0pt\" fo:margin-bottom=\"0pt\"";
    let mut out = String::new();
    out.push_str(&para_style("ListItem", "fo:margin-bottom=\"3pt\"", "", ""));
    out.push_str(&para_style("Quote", "fo:margin-left=\"1cm\"", "", ""));
    out.push_str(&para_style("Rule", "fo:border-bottom=\"0.75pt solid #000000\" fo:padding-bottom=\"1pt\"", "", ""));
    out.push_str(&para_style("PageBreak", "fo:break-before=\"page\" fo:margin-bottom=\"0pt\"", "", ""));
    out.push_str(&para_style("CellL", cell, "", ""));
    out.push_str(&para_style("CellC", &format!("{cell} fo:text-align=\"center\""), "", ""));
    out.push_str(&para_style("CellR", &format!("{cell} fo:text-align=\"end\""), "", ""));
    out.push_str("<style:style style:name=\"Cell\" style:family=\"table-cell\"><style:table-cell-properties fo:border=\"0.5pt solid #808080\" fo:padding-left=\"0.14cm\" fo:padding-right=\"0.14cm\" fo:padding-top=\"0cm\" fo:padding-bottom=\"0cm\"/></style:style>");
    out.push_str("<style:style style:name=\"Frame\" style:family=\"graphic\"><style:graphic-properties style:vertical-pos=\"top\" style:vertical-rel=\"baseline\"/></style:style>");
    // one text style for each mix of bold, italic, underline and code
    for m in 1..16usize {
        let on: Vec<&str> = ["B", "I", "U", "C"].iter().enumerate().filter(|(k, _)| m & (1 << k) != 0).map(|(_, s)| *s).collect();
        let mut tp: Vec<&str> = Vec::new();
        if on.contains(&"B") {
            tp.push(BOLD);
        }
        if on.contains(&"I") {
            tp.push("fo:font-style=\"italic\" style:font-style-asian=\"italic\" style:font-style-complex=\"italic\"");
        }
        if on.contains(&"U") {
            tp.push("style:text-underline-style=\"solid\" style:text-underline-width=\"auto\" style:text-underline-color=\"font-color\"");
        }
        if on.contains(&"C") {
            tp.push("style:font-name=\"Courier New\"");
        }
        out.push_str(&format!(
            "<style:style style:name=\"T{}\" style:family=\"text\"><style:text-properties {}/></style:style>",
            on.concat(),
            tp.join(" ")
        ));
    }
    out
}

/// The files of the package before they are zipped: `(name, bytes)` in order. `created_iso` is the creation time as `toISOString()` gives it.
pub fn odt_entries(blocks: &[J], title: &str, creator: &str, created_iso: &str, paper: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    let when = match created_iso.len().checked_sub(5) {
        Some(at)
            if created_iso.is_char_boundary(at)
                && created_iso.ends_with('Z')
                && created_iso[at..created_iso.len() - 1].starts_with('.')
                && created_iso[at + 1..created_iso.len() - 1].bytes().all(|c| c.is_ascii_digit()) =>
        {
            format!("{}Z", &created_iso[..at])
        }
        _ => created_iso.to_string(),
    };
    let pw = paper_size(paper)[0];
    let b = body(blocks, pw - 2.0 * MARGIN)?;
    let content = format!(
        "{HEAD}<office:document-content {} office:version=\"1.2\">{FONTS}<office:automatic-styles>{}{}</office:automatic-styles><office:body><office:text>{}</office:text></office:body></office:document-content>",
        ns(),
        content_styles(),
        b.styles,
        b.xml
    );
    let meta = format!(
        "{HEAD}<office:document-meta {} office:version=\"1.2\"><office:meta><meta:generator>BimCraft</meta:generator><dc:title>{}</dc:title><meta:initial-creator>{}</meta:initial-creator><dc:creator>{}</dc:creator><meta:creation-date>{when}</meta:creation-date><dc:date>{when}</dc:date></office:meta></office:document-meta>",
        ns(),
        x(title),
        x(creator),
        x(creator)
    );
    let mut parts: Vec<(String, &str, Vec<u8>)> = vec![
        ("content.xml".into(), "text/xml", content.into_bytes()),
        ("styles.xml".into(), "text/xml", styles_xml(paper).into_bytes()),
        ("meta.xml".into(), "text/xml", meta.into_bytes()),
    ];
    for p in b.pictures {
        parts.push((p.name, p.media, p.data));
    }
    let entry = |path: &str, ty: &str, extra: &str| {
        format!("<manifest:file-entry manifest:full-path=\"{path}\" manifest:media-type=\"{ty}\"{extra}/>")
    };
    let manifest = format!(
        "{HEAD}<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\">{}{}</manifest:manifest>",
        entry("/", ODT_MIME, " manifest:version=\"1.2\""),
        parts.iter().map(|(n, t, _)| entry(n, t, "")).collect::<String>()
    );
    let mut out: Vec<(String, Vec<u8>)> =
        vec![("mimetype".into(), ODT_MIME.as_bytes().to_vec()), ("META-INF/manifest.xml".into(), manifest.into_bytes())];
    out.extend(parts.into_iter().map(|(n, _, d)| (n, d)));
    Ok(out)
}

/// `docOdt(blocks, { title, creator, created, paper })`: the `.odt` bytes.
pub fn doc_odt(blocks: &[J], title: &str, creator: &str, created_iso: &str, paper: &str) -> Result<Vec<u8>, String> {
    Ok(bcf::zip(&odt_entries(blocks, title, creator, created_iso, paper)?))
}
