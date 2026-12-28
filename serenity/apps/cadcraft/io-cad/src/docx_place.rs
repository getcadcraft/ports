//! docx-place.js (0.17.0): [`default_width`] and [`place_docx`], the blocks of a text document (docx_read) as drawing objects
//! flowing down from a point: text (paragraphs grouped into text objects with their runs as MTEXT), pictures (raster files).
//!
//! Not ported here: tables (`table()` stands on tables.js and tables-cad.js, which have no Rust port in this tree: a table block
//! is counted in `left.tables_blocked` and not drawn) and Windows metafile pictures (`.emf` / `.wmf`: counted in `left.pictures`).

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

use crate::docx_read::{Block as DBlock, Docx, Para};
use cc_cad::pictures::{add_picture, picture_key};
use cc_cad::{Doc, DocError, Entity};
use cc_cad::{js, kindlayers};
use cc_cad_geom::font::font_name;
use cc_cad_geom::mtext_edit::{EditBase, EditRun, RunColor, RunStyle, runs_to_mtext};
use cc_cad_geom::text_layout::{TextHooks, TextIn, text_layout_in};
use cc_cad_geom::textstyles::{STANDARD, find_name};
use serde_json::{Value, json};

/// One point in millimetres (`PT_MM`).
pub const PT_MM: f64 = 25.4 / 72.0;

/// `Number.prototype.toPrecision(p)` followed by `+`: the value rounded to p significant digits, half up on the exact value.
pub fn to_precision_number(x: f64, p: usize) -> f64 {
    if !x.is_finite() || x == 0.0 || p == 0 {
        return x;
    }
    let s = format!("{:.60e}", x.abs());
    let Some((mant, exp)) = s.split_once('e') else { return x };
    let Ok(mut exp) = exp.parse::<i32>() else { return x };
    let mut digits: Vec<u8> = mant.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    let up = digits.get(p).is_some_and(|d| *d >= 5);
    digits.truncate(p);
    if up {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, 1);
                digits.truncate(p);
                exp += 1;
                break;
            }
            i -= 1;
            match digits.get_mut(i) {
                Some(d) if *d == 9 => *d = 0,
                Some(d) => {
                    *d += 1;
                    break;
                }
                None => break,
            }
        }
    }
    let text: String = digits.iter().map(|d| char::from(b'0' + d)).collect();
    let (head, tail) = text.split_at(1.min(text.len()));
    let v: f64 = format!("{head}.{tail}0e{exp}").parse().unwrap_or(x.abs());
    if x < 0.0 { -v } else { v }
}

/// `defaultWidth(data, h)`: the default column width (drawing units) for a text height: the document's text width (`text_width_mm`)
/// in the same proportion as the body text (`body_pt`) is to `h`.
pub fn default_width(text_width_mm: f64, body_pt: f64, h: f64) -> f64 {
    to_precision_number(text_width_mm * (h / (body_pt * PT_MM)), 4)
}

const SUP: [(char, char); 14] = [
    ('0', '\u{2070}'),
    ('1', '\u{b9}'),
    ('2', '\u{b2}'),
    ('3', '\u{b3}'),
    ('4', '\u{2074}'),
    ('5', '\u{2075}'),
    ('6', '\u{2076}'),
    ('7', '\u{2077}'),
    ('8', '\u{2078}'),
    ('9', '\u{2079}'),
    ('+', '\u{207a}'),
    ('-', '\u{207b}'),
    ('(', '\u{207d}'),
    (')', '\u{207e}'),
];
const SUP_N: (char, char) = ('n', '\u{207f}');
const SUB: [(char, char); 13] = [
    ('0', '\u{2080}'),
    ('1', '\u{2081}'),
    ('2', '\u{2082}'),
    ('3', '\u{2083}'),
    ('4', '\u{2084}'),
    ('5', '\u{2085}'),
    ('6', '\u{2086}'),
    ('7', '\u{2087}'),
    ('8', '\u{2088}'),
    ('9', '\u{2089}'),
    ('+', '\u{208a}'),
    ('-', '\u{208b}'),
    ('(', '\u{208d}'),
];
const SUB_CLOSE: (char, char) = (')', '\u{208e}');
fn mapped(s: &str, sup: bool) -> Option<String> {
    if s.is_empty() {
        return None;
    }
    let find = |c: char| -> Option<char> {
        if sup {
            SUP.iter().chain(core::iter::once(&SUP_N)).find(|(k, _)| *k == c).map(|(_, v)| *v)
        } else {
            SUB.iter().chain(core::iter::once(&SUB_CLOSE)).find(|(k, _)| *k == c).map(|(_, v)| *v)
        }
    };
    s.chars().map(find).collect()
}
fn r4(v: f64) -> f64 {
    js::round(v * 1e4) / 1e4
}
fn esc_plain(s: &str) -> String {
    s.replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}").replace('\n', "\\P")
}
fn is_empty_para(b: &DBlock) -> bool {
    matches!(b, DBlock::Para(p) if p.list.is_none() && !p.runs.iter().any(|r| !js::trim(&r.text).is_empty()))
}

/// `placeDocx`'s options (`opts`): `at` the top-left point; `h` the body text height (drawing units, 0 = 2.5); `width` the column
/// width (0 = the document's own); `per_para` one object for each paragraph; `side` a page break starts a new column; what to
/// bring: `text`, `tables`, `pictures`, `headers`, `footnotes`, `textboxes`.
#[derive(Clone, Debug)]
pub struct PlaceOpts {
    pub at: (f64, f64),
    pub h: f64,
    pub width: f64,
    pub per_para: bool,
    pub side: bool,
    pub text: bool,
    pub tables: bool,
    pub pictures: bool,
    pub headers: bool,
    pub footnotes: bool,
    pub textboxes: bool,
    pub stem: Option<String>,
}
impl Default for PlaceOpts {
    fn default() -> Self {
        PlaceOpts {
            at: (0.0, 0.0),
            h: 0.0,
            width: 0.0,
            per_para: false,
            side: false,
            text: true,
            tables: true,
            pictures: true,
            headers: false,
            footnotes: false,
            textboxes: false,
            stem: None,
        }
    }
}
/// What was made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Made {
    pub text: usize,
    pub tables: usize,
    pub pictures: usize,
    pub page_breaks: usize,
}
/// What was not brought in. `tables_blocked` counts table blocks that were not drawn (see the module note); the rest are the
/// JS's `left`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Left {
    pub pictures: usize,
    pub unsupported: usize,
    pub table_cut: usize,
    pub tables_blocked: usize,
}
/// `placeDocx`'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub ids: Vec<u64>,
    pub made: Made,
    pub left: Left,
    pub height: f64,
    pub width: f64,
}

struct St<'a> {
    o: &'a PlaceOpts,
    data: &'a Docx,
    h: f64,
    width: f64,
    u: f64,
    x: f64,
    y: f64,
    lowest: f64,
    pending: f64,
    started: bool,
    columns: usize,
    made: Made,
    left: Left,
    ids: Vec<u64>,
    group: Vec<Para>,
    names: Vec<(Vec<u8>, String)>,
}
impl St<'_> {
    fn size_h(&self, pt: f64) -> f64 {
        self.h * (pt / self.data.body_pt)
    }
    /// Space before the next object: the larger of what the last block asked after it and this one before it.
    fn gap_for(&mut self, before: f64) -> f64 {
        if !self.started {
            return 0.0;
        }
        let g = self.pending.max(before * self.u).max(self.h * 0.6);
        self.pending = 0.0;
        g
    }
    fn placed(&mut self, height: f64, after: f64) {
        self.y -= height;
        self.lowest = self.lowest.min(self.y);
        self.started = true;
        self.pending = after * self.u;
    }
    fn style_name(&self, doc: &mut Doc, font: Option<&str>) -> Result<Vec<(&'static str, Value)>, DocError> {
        let Some(f) = font_name(font.unwrap_or("")) else { return Ok(Vec::new()) };
        let mut name = find_name(doc, Some(&f));
        if name.is_none() {
            let cleaned: String =
                f.chars().filter(|c| !matches!(c, '<' | '>' | '/' | '\\' | '"' | ':' | ';' | '?' | '*' | '|' | ',' | '=' | '`')).collect();
            let clean = if js::trim(&cleaned).is_empty() { STANDARD.to_string() } else { js::trim(&cleaned).to_string() };
            name = find_name(doc, Some(&clean));
            if name.is_none() {
                doc.set_style(cc_cad::doc::StyleTable::TextStyles, &clean, Some(&json!({ "font": f, "h": 0, "wf": 1, "obl": 0 })))?;
                name = Some(clean);
            }
        }
        Ok(if name.as_deref() == Some(STANDARD) { vec![("font", json!(f))] } else { vec![("style", json!(name)), ("font", json!(f))] })
    }

    /// A group of paragraphs -> one paragraph text object.
    fn text_object(&self, doc: &mut Doc, paras: &[Para]) -> Result<Value, DocError> {
        let mut tally: Vec<(f64, usize)> = Vec::new();
        for p in paras {
            for r in &p.runs {
                let n = r.text.encode_utf16().count();
                match tally.iter_mut().find(|t| t.0 == r.size) {
                    Some(t) => t.1 += n,
                    None => tally.push((r.size, n)),
                }
            }
        }
        tally.sort_by_key(|t| core::cmp::Reverse(t.1));
        let top = tally.first().map(|t| t.0);
        let first_size = paras.first().and_then(|p| p.size).filter(|s| *s != 0.0);
        let base_pt =
            if self.o.per_para { top.filter(|t| *t != 0.0).or(first_size).unwrap_or(self.data.body_pt) } else { self.data.body_pt };
        let th = self.size_h(base_pt);
        let base = font_name(self.data.font.as_deref().unwrap_or(""));
        let (mut s, mut mt, mut rich, mut lead) = (String::new(), String::new(), false, String::new());
        for (i, p) in paras.iter().enumerate() {
            let mut runs: Vec<EditRun> = Vec::new();
            if let Some(l) = &p.list {
                let size = p.runs.first().map(|r| r.size).unwrap_or_else(|| p.size.filter(|s| *s != 0.0).unwrap_or(self.data.body_pt));
                runs.push(EditRun::Text(
                    format!("{}\t", l.label),
                    RunStyle { font: base.clone(), rel: Some(size / base_pt), ..RunStyle::default() },
                ));
            }
            for r in &p.runs {
                let mut text = r.text.clone();
                let mut rel = r.size / base_pt;
                if let Some(va) = &r.va {
                    match mapped(&text, va == "super") {
                        Some(m) => text = m,
                        None => rel *= 0.7,
                    }
                }
                for (k, part) in text.split('\n').enumerate() {
                    if k > 0 {
                        runs.push(EditRun::Para);
                    }
                    if !part.is_empty() {
                        runs.push(EditRun::Text(
                            part.to_string(),
                            RunStyle {
                                font: font_name(r.font.as_deref().unwrap_or("")).or_else(|| base.clone()),
                                b: r.b,
                                i: r.i,
                                u: r.u,
                                k: r.k,
                                color: r.color.clone().map(RunColor::Hex),
                                rel: Some(rel),
                            },
                        ));
                    }
                }
            }
            // the paragraph's indents (in text heights: \px) and alignment, written whenever they differ from the paragraph before
            let mut l = r4(p.left.max(0.0) * self.u / th);
            let mut first = r4(p.first * self.u / th);
            let mut tab: Option<f64> = None;
            if let Some(li) = &p.list {
                let hang = if first < 0.0 { -first } else { r4((li.label.encode_utf16().count() as f64 * 0.8 + 0.6).max(1.5)) };
                l = l.max(hang);
                first = -hang;
                tab = Some(l);
            }
            if first < -l {
                first = -l;
            }
            let q = match p.align.as_str() {
                "center" => 'c',
                "right" => 'r',
                _ => 'l',
            };
            let tab_on = tab.is_some_and(|t| t != 0.0 && !t.is_nan());
            let code = if l != 0.0 || first != 0.0 || q != 'l' || tab_on {
                format!(
                    "\\pxi{},l{},q{}{};",
                    js::num_to_string(first),
                    js::num_to_string(l),
                    q,
                    if tab_on { format!(",t{}", js::num_to_string(tab.unwrap_or(0.0))) } else { String::new() }
                )
            } else {
                String::new()
            };
            let full = if !code.is_empty() {
                code
            } else if !lead.is_empty() {
                "\\pxi0,l0,ql;".to_string()
            } else {
                String::new()
            };
            let part = runs_to_mtext(&runs, &EditBase { font: base.clone(), lead: None });
            if i > 0 {
                s.push('\n');
                mt.push_str("\\P");
            }
            s.push_str(&part.s);
            if full != lead && !full.is_empty() {
                mt.push_str(&full);
                rich = true;
            }
            match &part.mt {
                Some(m) => {
                    mt.push_str(m);
                    rich = true;
                }
                None => mt.push_str(&esc_plain(&part.s)),
            }
            lead = full;
        }
        let sn = self.style_name(doc, base.as_deref())?;
        let mut e = serde_json::Map::new();
        let kv: Vec<(&str, Value)> = vec![
            ("type", json!("text")),
            ("layer", json!(kindlayers::layer_for_new(doc, Some("text"), None))),
            ("color", doc.current.color.to_value()),
            ("x", cc_cad::num(self.x)),
            ("y", json!(0)),
            ("h", cc_cad::num(th)),
            ("rot", json!(0)),
            ("s", json!(s)),
            ("ha", json!("left")),
            ("va", json!("top")),
            ("wf", json!(1)),
            ("ww", cc_cad::num(self.width)),
        ];
        for (k, v) in kv {
            e.insert(k.into(), v);
        }
        let (lt, lw) = doc.current_style();
        if let Some(lt) = lt {
            e.insert("lt".into(), json!(lt));
        }
        if let Some(lw) = lw {
            e.insert("lw".into(), cc_cad::num(lw));
        }
        for (k, v) in sn {
            e.insert(k.into(), v);
        }
        if rich {
            e.insert("mt".into(), json!(mt));
        }
        Ok(Value::Object(e))
    }

    fn flush(&mut self, doc: &mut Doc) -> Result<(), DocError> {
        // blank lines at either end are room, not text
        let (mut lead, mut trail) = (0.0, 0.0);
        let mut group = std::mem::take(&mut self.group);
        while group.first().is_some_and(|p| is_empty_para(&DBlock::Para(p.clone()))) {
            let p = group.remove(0);
            lead += self.size_h(p.size.filter(|s| *s != 0.0).unwrap_or(self.data.body_pt)) * 1.4;
        }
        while group.last().is_some_and(|p| is_empty_para(&DBlock::Para(p.clone()))) {
            let p = group.pop();
            trail += self.size_h(p.and_then(|p| p.size).filter(|s| *s != 0.0).unwrap_or(self.data.body_pt)) * 1.4;
        }
        if lead != 0.0 {
            self.pending = self.pending.max(lead);
        }
        if !group.is_empty() && self.o.text {
            let mut e = self.text_object(doc, &group)?;
            let before = group.first().map_or(0.0, |p| p.before);
            self.y -= self.gap_for(before);
            if let Some(m) = e.as_object_mut() {
                m.insert("y".into(), cc_cad::num(self.y));
            }
            let ent = Entity::from_value(&e);
            let lay = match TextIn::from_entity(&ent) {
                Some(t) => text_layout_in(&t, &TextHooks::default()).bx.get(3).copied().unwrap_or(0.0),
                None => 0.0,
            };
            let added = doc.add(ent)?;
            self.ids.push(added.id.unwrap_or(0));
            self.made.text += 1;
            let after = group.last().map_or(0.0, |p| p.after);
            self.placed(lay, after);
        }
        if trail != 0.0 {
            self.pending = self.pending.max(trail);
        }
        Ok(())
    }

    fn picture_name(&mut self, doc: &Doc, name: &str, bytes: &[u8]) -> String {
        if let Some((_, n)) = self.names.iter().find(|(b, _)| b == bytes) {
            return n.clone();
        }
        let stem: String = {
            let raw = self.o.stem.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "document".into());
            let mut out = String::new();
            let mut in_run = false;
            for c in raw.chars() {
                if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                    if !in_run {
                        out.push('-');
                    }
                    in_run = true;
                } else {
                    in_run = false;
                    out.push(c);
                }
            }
            js::slice16(&out, 40)
        };
        let mut n = candidate(&stem, 1, name);
        let mut k = 2;
        while let Some(rec) = doc.pictures.get(&picture_key(&n)) {
            if rec.bytes.as_ref() == bytes {
                break;
            }
            n = candidate(&stem, k, name);
            k += 1;
        }
        self.names.push((bytes.to_vec(), n.clone()));
        n
    }
    fn picture(&mut self, doc: &mut Doc, b: &crate::docx_read::Picture) -> Result<(), DocError> {
        let Some(bytes) = &b.bytes else {
            self.left.pictures += 1;
            return Ok(());
        };
        let lname = b.name.to_lowercase();
        if lname.ends_with(".emf") || lname.ends_with(".wmf") {
            self.left.pictures += 1;
            return Ok(());
        }
        let key = self.picture_name(doc, &b.name, bytes);
        let rec = match add_picture(&mut doc.pictures, &key, bytes) {
            Ok(r) => r,
            Err(_) => {
                self.left.pictures += 1;
                return Ok(());
            }
        };
        doc.picture_version = doc.picture_version.saturating_add(1);
        let (rw, rh) = (f64::from(rec.w), f64::from(rec.h));
        let (mut w, mut h) = (b.w * self.u, b.h * self.u);
        if !(w > 0.0 && h > 0.0) {
            w = self.width.min(rw * (25.4 / 96.0) * self.u);
            h = w * rh / rw;
        }
        let k = if w > self.width { self.width / w } else { 1.0 };
        w *= k;
        h *= k;
        self.y -= self.gap_for(0.0);
        let mut n = 1;
        while doc.blocks.contains_key(&format!("*I{n}")) {
            n += 1;
        }
        let name = format!("*I{n}");
        let pic = json!({ "file": rec.name, "x": 0, "y": 0, "ux": cc_cad::num(w / rw), "uy": 0, "vx": 0, "vy": cc_cad::num(h / rh), "w": rec.w, "h": rec.h });
        let blk = cc_cad::Block::from_value(&crate::small::picture_block_json(&name, &pic, None));
        doc.define_block(&blk)?;
        let ins = Entity::from_value(
            &json!({ "type": "insert", "layer": kindlayers::layer_for_new(doc, Some("picture"), None), "color": null, "block": name, "x": cc_cad::num(self.x), "y": cc_cad::num(self.y - h), "sx": 1, "sy": 1, "rot": 0 }),
        );
        let added = doc.add(ins)?;
        self.ids.push(added.id.unwrap_or(0));
        self.made.pictures += 1;
        self.placed(h, 0.0);
        Ok(())
    }
}
fn candidate(stem: &str, n: usize, name: &str) -> String {
    if n == 1 { format!("{stem}-{name}") } else { format!("{stem}-{n}-{name}") }
}

/// `placeDocx(doc, data, opts)`: the blocks of a document as drawing objects flowing down from `at`, in one undo step on the
/// current layer ("DOCXIN").
pub fn place_docx(doc: &mut Doc, data: &Docx, opts: &PlaceOpts) -> Result<Placed, DocError> {
    let h = if opts.h > 0.0 { opts.h } else { 2.5 };
    let width = if opts.width > 0.0 { opts.width } else { default_width(data.text_width_mm, data.body_pt, h) };
    let u = h / (data.body_pt * PT_MM);
    let mut st = St {
        o: opts,
        data,
        h,
        width,
        u,
        x: opts.at.0,
        y: opts.at.1,
        lowest: opts.at.1,
        pending: 0.0,
        started: false,
        columns: 0,
        made: Made::default(),
        left: Left::default(),
        ids: Vec::new(),
        group: Vec::new(),
        names: Vec::new(),
    };
    let mut blocks: Vec<&DBlock> = Vec::new();
    if opts.headers {
        blocks.extend(&data.headers);
    }
    blocks.extend(&data.blocks);
    if opts.textboxes {
        blocks.extend(&data.textboxes);
    }
    if opts.footnotes {
        blocks.extend(&data.footnotes);
    }
    if opts.headers {
        blocks.extend(&data.footers);
    }
    doc.change("DOCXIN", |d| {
        for b in blocks {
            match b {
                DBlock::Para(p) => {
                    if st.o.per_para && !st.group.is_empty() {
                        st.flush(d)?;
                    }
                    st.group.push(p.clone());
                }
                DBlock::PageBreak => {
                    st.flush(d)?;
                    if !st.started {
                        continue;
                    }
                    st.made.page_breaks += 1;
                    if st.o.side {
                        st.columns += 1;
                        st.x = st.o.at.0 + st.columns as f64 * (st.width + 4.0 * st.h);
                        st.y = st.o.at.1;
                        st.pending = 0.0;
                        st.started = false;
                    } else {
                        st.pending = st.h * 3.0;
                    }
                }
                DBlock::Table(_) => {
                    st.flush(d)?;
                    if st.o.tables {
                        st.left.tables_blocked += 1;
                    }
                }
                DBlock::Picture(p) => {
                    if st.o.pictures {
                        st.flush(d)?;
                        st.picture(d, p)?;
                    }
                }
            }
        }
        st.flush(d)
    })?;
    Ok(Placed {
        ids: st.ids,
        made: st.made,
        left: st.left,
        height: opts.at.1 - st.lowest,
        width: st.columns as f64 * (st.width + 4.0 * st.h) + st.width,
    })
}
