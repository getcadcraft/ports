//! mtext-edit.js (0.17.0): the pure half of the formatted text editor of MTEXT / TEXTEDIT. What the editor returns is the MTEXT
//! string (`mt`: runs in `{\fFont|b1|i0;\C...;\H1.5x;text}` groups, `\P` for a new line) and the plain text (`s`).
//!
//!   [`runs_to_mtext`]  runs ({ text } | { para } | { stack: "a/b" } with a style) -> `{ s, mt }`
//!   [`lead_codes`]     the codes in front of a formatted text that set the whole of it (`\pxqc;`...)
//!   [`lead_align`] / [`drop_align`]  the paragraph alignment those codes set, and them without it
//!
//! Not ported (they need a browser's DOM): `buildRuns` (reads a contenteditable box's computed styles), `fillBox` (writes the box),
//! `formatBar` (the tool bar).

use crate::font::font_name;
use crate::ix::{at, sl};
use crate::mtext::{TokKind, tokenize};
use cc_cad::js;

/// A run's colour: `#rrggbb` (picked in the editor) or an index colour the text had (`\C7`: kept as it was, not turned into RGB).
#[derive(Clone, Debug, PartialEq)]
pub enum RunColor {
    Hex(String),
    Aci(f64),
}
/// A run's style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunStyle {
    pub font: Option<String>,
    pub b: bool,
    pub i: bool,
    pub u: bool,
    pub k: bool,
    pub color: Option<RunColor>,
    pub rel: Option<f64>,
}
/// One run of the editor's box.
#[derive(Clone, Debug, PartialEq)]
pub enum EditRun {
    Text(String, RunStyle),
    Para,
    Stack(String, RunStyle),
}
/// `runsToMtext(runs, base)`'s base: the object's own font, and the lead codes to put back in front.
#[derive(Clone, Debug, Default)]
pub struct EditBase {
    pub font: Option<String>,
    pub lead: Option<String>,
}

fn esc_text(s: &str) -> String {
    s.replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}")
}
// #rrggbb -> 0xBBGGRR (the \c code); parseInt's reading of what is not a number is NaN, which `& 255` makes 0
fn bgr(hex: &str) -> i64 {
    let t: String = hex.chars().skip(1).collect();
    let t = t.trim_start();
    let t = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")).unwrap_or(t);
    let d: String = t.chars().take_while(char::is_ascii_hexdigit).collect();
    let n = if d.is_empty() { 0.0 } else { d.chars().fold(0.0f64, |a, c| a * 16.0 + f64::from(c.to_digit(16).unwrap_or(0))) };
    // JS bit operators work on the number modulo 2^32
    let n = (n % 4294967296.0) as u32 as i64;
    ((n & 255) << 16) | (n & 0xff00) | (n >> 16)
}
fn color_key(c: &Option<RunColor>) -> Option<String> {
    c.as_ref().map(|c| match c {
        RunColor::Hex(h) => h.clone(),
        RunColor::Aci(a) => format!("aci{}", js::num_to_string(*a)),
    })
}
fn rel_of(s: &RunStyle) -> f64 {
    s.rel.filter(|r| *r != 0.0 && !r.is_nan()).unwrap_or(1.0)
}
fn same_style(a: &RunStyle, b: &RunStyle) -> bool {
    let f = |s: &RunStyle| s.font.clone().filter(|f| !f.is_empty());
    f(a) == f(b)
        && a.b == b.b
        && a.i == b.i
        && a.u == b.u
        && a.k == b.k
        && color_key(&a.color) == color_key(&b.color)
        && rel_of(a) == rel_of(b)
}

/// `leadCodes(mt)`: the codes a formatted text opens with that set the whole of it and that the editor has no box for: the
/// paragraph (`\pxqc;`: its alignment, indents, tab stops), the width factor, the tracking, the oblique, the attachment (`\A`).
pub fn lead_codes(mt: &str) -> String {
    let mut out = String::new();
    for t in tokenize(mt) {
        match t.kind {
            TokKind::Open => continue,
            TokKind::Code => {
                // /^\\[pAWTQ]./ : `.` is any character but a line end
                let mut c = t.src.chars();
                if c.next() == Some('\\')
                    && c.next().is_some_and(|x| matches!(x, 'p' | 'A' | 'W' | 'T' | 'Q'))
                    && c.next().is_some_and(|x| !matches!(x, '\n' | '\r' | '\u{2028}' | '\u{2029}'))
                {
                    out.push_str(&t.src);
                }
            }
            _ => break,
        }
    }
    out
}

// every `\p...;` in `s`: (start, end, the text between)
fn p_codes(s: &[char]) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < s.len() {
        if at(s, i) == '\\' && at(s, i + 1) == 'p' {
            if let Some(off) = s.get(i + 2..).unwrap_or(&[]).iter().position(|c| *c == ';') {
                let j = i + 2 + off;
                out.push((i, j + 1, sl(s, i + 2, j).iter().collect()));
                i = j + 1;
                continue;
            }
            break;
        }
        i += 1;
    }
    out
}
fn is_q(p: &str) -> bool {
    let c: Vec<char> = p.chars().collect();
    c.len() == 2 && at(&c, 0) == 'q' && matches!(at(&c, 1), 'l' | 'c' | 'r' | 'j' | 'd')
}
/// `leadAlign(lead)`: the paragraph alignment the lead codes set: "center", "right", "left" or None.
pub fn lead_align(lead: &str) -> Option<&'static str> {
    let s: Vec<char> = lead.chars().collect();
    let mut a = None;
    for (_, _, v) in p_codes(&s) {
        let c: Vec<char> = v.chars().collect();
        // /(?:^|,|x)q([lcrjd])/ : the first q that opens the value or follows a comma or an x
        let q = (0..c.len().saturating_sub(1)).find(|&j| {
            at(&c, j) == 'q'
                && matches!(at(&c, j + 1), 'l' | 'c' | 'r' | 'j' | 'd')
                && (j == 0 || at(&c, j - 1) == ',' || at(&c, j - 1) == 'x')
        });
        if let Some(j) = q {
            a = Some(match at(&c, j + 1) {
                'c' => "center",
                'r' => "right",
                _ => "left",
            });
        }
    }
    a
}
/// `dropAlign(lead)`: the lead codes without their paragraph alignment (the person chose another in the editor).
pub fn drop_align(lead: &str) -> String {
    let s: Vec<char> = lead.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    for (a, b, v) in p_codes(&s) {
        out.extend(sl(&s, at, a));
        let x = v.starts_with('x');
        let body = if x { &v[1..] } else { &v[..] };
        let parts: Vec<&str> = body.split(',').filter(|p| !p.is_empty() && !is_q(p)).collect();
        if !parts.is_empty() {
            out.push_str("\\p");
            if x {
                out.push('x');
            }
            out.push_str(&parts.join(","));
            out.push(';');
        }
        at = b;
    }
    out.extend(s.get(at..).unwrap_or(&[]));
    out
}

/// The result of [`runs_to_mtext`]: `mt` is None when nothing in it is formatted (the object stays plain text).
#[derive(Clone, Debug, PartialEq)]
pub struct MtextOut {
    pub s: String,
    pub mt: Option<String>,
}
/// `runsToMtext(runs, base)`: runs -> the MTEXT string and the plain text.
pub fn runs_to_mtext(runs: &[EditRun], base: &EditBase) -> MtextOut {
    let base_font = font_name(base.font.as_deref().unwrap_or(""));
    let mut s = String::new();
    let lead = base.lead.clone().unwrap_or_default();
    let mut rich = !lead.is_empty();
    let mut mt = lead;
    let mut merged: Vec<EditRun> = Vec::new();
    for r in runs {
        // neighbours in one style are one run
        if let (EditRun::Text(t, st), Some(EditRun::Text(lt, lst))) = (r, merged.last_mut())
            && same_style(lst, st)
        {
            lt.push_str(t);
            continue;
        }
        merged.push(r.clone());
    }
    for r in &merged {
        let st = match r {
            EditRun::Para => {
                s.push('\n');
                mt.push_str("\\P");
                continue;
            }
            EditRun::Text(_, st) | EditRun::Stack(_, st) => st,
        };
        let font = font_name(st.font.as_deref().unwrap_or(""));
        let mut codes = String::new();
        if font != base_font || st.b || st.i {
            codes.push_str(&format!(
                "\\f{}|b{}|i{};",
                font.clone().or(base_font.clone()).unwrap_or_else(|| "Arial".to_string()),
                u8::from(st.b),
                u8::from(st.i)
            ));
        }
        match &st.color {
            Some(RunColor::Aci(a)) => codes.push_str(&format!("\\C{};", js::num_to_string(*a))),
            Some(RunColor::Hex(h)) if !h.is_empty() => codes.push_str(&format!("\\c{};", bgr(h))),
            _ => {}
        }
        if let Some(rel) = st.rel.filter(|r| *r != 0.0 && !r.is_nan())
            && (rel - 1.0).abs() > 0.005
        {
            let v: f64 = js::to_fixed(rel, 3).parse().unwrap_or(rel);
            codes.push_str(&format!("\\H{}x;", js::num_to_string(v)));
        }
        if st.u {
            codes.push_str("\\L");
        }
        if st.k {
            codes.push_str("\\K");
        }
        match r {
            EditRun::Stack(stack, _) => {
                let mut it = stack.split('/');
                let n = it.next().unwrap_or("");
                let d = it.next().unwrap_or("undefined");
                s.push_str(&format!("{n}/{d}"));
                if !codes.is_empty() {
                    mt.push('{');
                    mt.push_str(&codes);
                }
                mt.push_str(&format!("\\S{n}/{d};"));
                if !codes.is_empty() {
                    mt.push('}');
                }
                rich = true;
            }
            EditRun::Text(text, _) => {
                // the plain text reads a tab as a blank, as mtext.js does; the mt keeps the tab
                s.push_str(&text.replace('\t', " "));
                let body = text.split('\n').map(esc_text).collect::<Vec<_>>().join("\\P");
                if text.contains('\t') {
                    rich = true;
                }
                if codes.is_empty() {
                    mt.push_str(&body);
                } else {
                    mt.push('{');
                    mt.push_str(&codes);
                    mt.push_str(&body);
                    mt.push('}');
                    rich = true;
                }
            }
            EditRun::Para => {}
        }
    }
    MtextOut { s, mt: if rich { Some(mt) } else { None } }
}
