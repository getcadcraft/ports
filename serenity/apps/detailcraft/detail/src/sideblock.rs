//! sideblock.js — the title block down the right side of the sheet, as the U.S. National CAD Standard has it. Paper mm. The
//! drawing is a list of [`Op`]s (a line or text), what the JS hands to its `P` and `T` callbacks.

use crate::js::{max, to_js_string, truthy};
use crate::pdf::text_width;
use serde_json::Value;

/// A sheet and the width of the strip taken from it for the block (`withStrip`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strip {
    pub w: f64,
    pub h: f64,
    pub strip: f64,
}

/// One thing the block draws.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// a line through points with a pen width, closed or not
    P { pts: Vec<[f64; 2]>, w: f64, closed: bool },
    /// text at a place with a height
    T { s: String, x: f64, y: f64, h: f64, bold: bool },
}

/// `withStrip(p, block)`: the sheet with room on its right for a title block down the side: `w` is what is left for the drawing,
/// `strip` the width taken. `block` 'corner' (or a sheet under 400 mm wide, which has no room for it) leaves the sheet as it is.
pub fn with_strip(w: f64, h: f64, block: &str) -> Strip {
    let strip = if block == "side" && w >= 400.0 { if w > 500.0 { 80.0 } else { 62.0 } } else { 0.0 };
    if strip != 0.0 { Strip { w: w - strip, h, strip } } else { Strip { w, h, strip: 0.0 } }
}

/// What a regular expression's `\\s` takes for a space.
fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n'
            | '\u{b}'
            | '\u{c}'
            | '\r'
            | ' '
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    ) || ('\u{2000}'..='\u{200a}').contains(&c)
}

fn units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn from_units(u: &[u16]) -> String {
    String::from_utf16_lossy(u)
}

/// `wrapText(s, h, w, bold, width)`: text cut into lines no wider than w; a word too long for a line is cut (at UTF-16 units, as the
/// JS does; a cut inside a surrogate pair is written as the replacement character).
pub fn wrap_text(s: &str, h: f64, w: f64, bold: bool, width: &dyn Fn(&str, f64, bool) -> f64) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in s.split(is_space).filter(|x| !x.is_empty()) {
        if !line.is_empty() && width(&format!("{line} {word}"), h, bold) <= w {
            line = format!("{line} {word}");
            continue;
        }
        if !line.is_empty() {
            out.push(std::mem::take(&mut line));
        }
        let mut wu = units(word);
        while width(&from_units(&wu), h, bold) > w && wu.len() > 1 {
            let mut n = wu.len() - 1;
            while n > 1 && width(&from_units(&wu[..n]), h, bold) > w {
                n -= 1;
            }
            out.push(from_units(&wu[..n]));
            wu = wu[n..].to_vec();
        }
        line = from_units(&wu);
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

fn broad(c: char) -> Option<f64> {
    const G1: &str = "ЖШЩЮЉЊҖҤҴҼҾӁӍӔӜӸԂԄԈԊԜ";
    const G2: &str = "МФЪЫЂЋΜΦΨΈΉΌΎΏфшщыюљњωώҧӕӹԃԅԉԋԝ";
    const G3: &str = "жмπφψσъҗҥҵҽҿӂӎӝԏ";
    if G1.contains(c) {
        Some(1060.0)
    } else if G2.contains(c) {
        Some(940.0)
    } else if G3.contains(c) {
        Some(730.0)
    } else if c == 'Ҧ' || ('\u{3d0}'..='\u{3ff}').contains(&c) || ('\u{460}'..='\u{489}').contains(&c) {
        Some(1340.0)
    } else {
        None
    }
}

/// `safeWidth(s, h, bold)`: `textWidth` for words people typed: not narrower than they print in modern Greek and in Cyrillic.
pub fn safe_width(s: &str, h: f64, bold: bool) -> f64 {
    let mut more = 0.0;
    for ch in s.chars() {
        if !('\u{370}'..='\u{52f}').contains(&ch) {
            continue;
        }
        let lower = ch.to_lowercase().eq(std::iter::once(ch));
        more += broad(ch).unwrap_or(if lower { 610.0 } else { 780.0 }) - 556.0;
    }
    text_width(s, h, bold) + more / 1000.0 * h * if bold { 1.05 } else { 1.0 }
}

/// `fitText(s, h, room, bold)`: [text, height] no wider than room: written smaller, down to 1.5 mm, then cut short.
pub fn fit_text(s: &str, h: f64, room: f64, bold: bool) -> (String, f64) {
    let mut st = s.to_string();
    let mut k = h;
    while k > 1.5 && safe_width(&st, k, bold) > room {
        k = max(1.5, k - 0.1);
    }
    if safe_width(&st, k, bold) > room {
        let mut chars: Vec<char> = st.chars().collect();
        let cut = |c: &[char]| format!("{}…", c.iter().collect::<String>());
        while chars.len() > 1 && safe_width(&cut(&chars), k, bold) > room {
            chars.pop();
        }
        st = cut(&chars);
    }
    (st, k)
}

fn text_of(v: Option<&Value>) -> String {
    match v {
        Some(x) if truthy(Some(x)) => to_js_string(x),
        _ => String::new(),
    }
}
fn plain(v: Option<&Value>) -> String {
    v.map_or_else(|| "undefined".to_string(), to_js_string)
}

/// `sideBlock({ P, T }, sheet, o)`: draws the block in the sheet's strip. `o` = { office, title, sub, project: [lines], status, revs:
/// [{ rev, date, note }] (latest last), sign, rows: [[label, value]], number: [label, value] }. `words` gives a catalog word of the
/// app's language (`t(key)`); `ftin` whether the sheet's units are feet and inches. From the top: office, project, title, status,
/// revisions; from the bottom: the drawing number, the rows two by two, the signatures.
pub fn side_block(sheet: &Strip, o: &Value, words: &dyn Fn(&str) -> String, ftin: bool) -> Result<Vec<Op>, String> {
    let (x0, x1, y0, y1) = (sheet.w - 10.0, sheet.w + sheet.strip - 10.0, 10.0, sheet.h - 10.0);
    let (w, mid) = (x1 - x0, (x0 + x1) / 2.0);
    let mut ops: Vec<Op> = Vec::new();
    macro_rules! p {
        ($pts:expr, $w:expr) => {
            ops.push(Op::P { pts: $pts, w: $w, closed: false })
        };
    }
    macro_rules! tx {
        ($s:expr, $x:expr, $y:expr, $h:expr, $b:expr) => {
            ops.push(Op::T { s: $s, x: $x, y: $y, h: $h, bold: $b })
        };
    }
    macro_rules! line {
        ($y:expr) => {
            p!(vec![[x0, $y], [x1, $y]], 0.18)
        };
        ($y:expr, $w:expr) => {
            p!(vec![[x0, $y], [x1, $y]], $w)
        };
    }
    macro_rules! label {
        ($s:expr, $x:expr, $y:expr) => {
            tx!($s, $x + 1.5, $y - 2.8, 1.8, false)
        };
    }
    // a long value is written smaller, not over its neighbor
    fn fitted(ops: &mut Vec<Op>, s: &str, x: f64, y: f64, room: f64, h: f64, bold: bool) {
        let mut k = h;
        while k > 1.5 && text_width(s, k, bold) > room {
            k -= 0.1;
        }
        ops.push(Op::T { s: s.to_string(), x, y, h: k, bold });
    }
    let tw = |s: &str, h: f64, b: bool| text_width(s, h, b);
    let sw = |s: &str, h: f64, b: bool| safe_width(s, h, b);
    ops.push(Op::P { pts: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]], w: 0.5, closed: true });
    // from the bottom
    let foot = wrap_text(&words(if ftin { "sheet.tb.footer.ft" } else { "sheet.tb.footer" }), 1.6, w - 3.0, false, &tw);
    for (i, l) in foot.iter().enumerate() {
        tx!(l.clone(), x0 + 1.5, y0 + 1.2 + 2.1 * (foot.len() - 1 - i) as f64, 1.6, false);
    }
    let mut y = y0 + 1.9 + 2.1 * foot.len() as f64;
    line!(y);
    let number = o.get("number").ok_or("number")?;
    label!(plain(number.get(0)), x0, y + 13.0);
    fitted(&mut ops, &plain(number.get(1)), x0 + 1.5, y + 2.8, w - 3.0, 5.5, true);
    y += 13.0;
    line!(y, 0.35);
    let rows: Vec<Value> = o.get("rows").and_then(Value::as_array).cloned().ok_or("rows")?;
    let n = rows.len() as i64;
    let mut i = n - 1 - (n - 1) % 2;
    while i >= 0 {
        let pair: Vec<&Value> = rows.iter().skip(i as usize).take(2).collect();
        for (j, r) in pair.iter().enumerate() {
            let x = if j > 0 { mid } else { x0 };
            let r = r.as_array().ok_or("row")?;
            label!(plain(r.first()), x, y + 8.5);
            let room = (if pair.len() == 1 { w } else { w / 2.0 }) - 3.0;
            fitted(&mut ops, &text_of(r.get(1)), x + 1.5, y + 1.6, room, 2.5, false);
        }
        if pair.len() == 2 {
            p!(vec![[mid, y], [mid, y + 8.5]], 0.18);
        }
        y += 8.5;
        line!(y);
        i -= 2;
    }
    let office = o.get("office").filter(|v| !v.is_null());
    for k in ["approved", "checked", "drawn"] {
        // name and date, signed by people
        let who = if k == "drawn" { o.get("sign") } else { None };
        label!(words(&format!("sheet.side.{k}")), x0, y + 9.0);
        if let Some(who) = who.filter(|v| truthy(Some(*v))) {
            fitted(&mut ops, &to_js_string(who), x0 + 1.5, y + 1.6, w * 0.65 - 3.0, 2.5, false);
        } else if k == "drawn"
            && let Some(by) = office.and_then(|f| f.get("drawnBy")).filter(|v| truthy(Some(*v)))
        {
            // the office's, never over the date
            let (name, h) = fit_text(&to_js_string(by), 2.5, w * 0.65 - 3.0, false);
            tx!(name, x0 + 1.5, y + 1.6, h, false);
        }
        label!(words("sheet.tb.date"), x0 + w * 0.65, y + 9.0);
        p!(vec![[x0 + w * 0.65, y], [x0 + w * 0.65, y + 9.0]], 0.18);
        y += 9.0;
        line!(y);
    }
    // from the top
    let mut top = y1 - 5.0;
    macro_rules! put {
        ($lines:expr, $h:expr, $bold:expr) => {
            for s in $lines {
                if top - $h < y + 8.0 {
                    break;
                }
                tx!(s, x0 + 2.0, top - $h * 0.7, $h, $bold);
                top -= $h * 1.5;
            }
        };
    }
    if let Some(of) = office {
        let name = of.get("name");
        let address: Option<&Vec<Value>> = of.get("address").and_then(Value::as_array);
        let has = truthy(name) || address.ok_or("address")?.len() > 0;
        if has {
            let nm = text_of(name);
            put!(wrap_text(&nm, 3.2, (w - 4.0) / 1.1, true, &sw), 3.2, true);
            for s in address.ok_or("address")? {
                put!(wrap_text(&to_js_string(s), 2.2, w - 4.0, false, &sw), 2.2, false);
            }
            top -= 1.0;
            line!(top);
            top -= 4.0;
        }
    }
    let project = o.get("project").and_then(Value::as_array).cloned().unwrap_or_default();
    for (i, s) in project.iter().enumerate() {
        let h = if i > 0 { 2.2 } else { 3.2 };
        put!(wrap_text(&to_js_string(s), h, w - 4.0, i == 0, &tw), h, i == 0);
    }
    if !project.is_empty() {
        top -= 1.0;
        line!(top);
        top -= 4.0;
    }
    put!(wrap_text(&text_of(o.get("title")), 3.6, w - 4.0, true, &tw), 3.6, true);
    if truthy(o.get("sub")) {
        put!(wrap_text(&text_of(o.get("sub")), 2.2, w - 4.0, false, &tw), 2.2, false);
    }
    top -= 1.0;
    line!(top);
    if truthy(o.get("status")) {
        label!(words("sheet.side.status"), x0, top);
        top -= 4.5;
        put!(wrap_text(&text_of(o.get("status")), 2.6, w - 4.0, true, &tw), 2.6, true);
        top -= 1.0;
        line!(top);
    }
    if let Some(revs) = o.get("revs").filter(|v| truthy(Some(*v))) {
        let (c1, c2, head) = (x0 + 9.0, x0 + 26.0, top);
        top -= 4.6;
        for (s, x) in [(words("dwg.rev.rev"), x0), (words("dwg.rev.date"), c1), (words("dwg.rev.desc"), c2)] {
            tx!(s, x + 1.5, top + 1.4, 1.8, true);
        }
        line!(top);
        for r in revs.as_array().ok_or("revs")?.iter().rev() {
            let note = wrap_text(&text_of(r.get("note")), 1.9, x1 - c2 - 3.0, false, &tw);
            let h = max(1.0, note.len() as f64) * 2.9 + 1.8;
            if top - h < y + 2.0 {
                break;
            }
            tx!(plain(r.get("rev")), x0 + 1.5, top - 3.3, 2.1, true);
            tx!(plain(r.get("date")), c1 + 1.0, top - 3.3, 1.8, false);
            for (i, s) in note.into_iter().enumerate() {
                tx!(s, c2 + 1.5, top - 3.3 - 2.9 * i as f64, 1.9, false);
            }
            top -= h;
            line!(top);
        }
        for x in [c1, c2] {
            p!(vec![[x, head], [x, top]], 0.18);
        }
    }
    Ok(ops)
}
