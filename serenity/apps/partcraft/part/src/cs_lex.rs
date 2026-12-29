//! cs-lex.js (0.17.0) — the CraftScript lexer (MATLAB-like syntax). `lex(source, file)` gives tokens
//! `{ type, value, line, col, space }` with type num | str | id | kw | op | nl | eof.
//!
//! Inside `[ ]` and `{ }` whitespace separates elements and newlines separate rows, as in MATLAB: the lexer inserts `,` and `;`
//! tokens there (marked `auto`). `'` is a transpose after a value (no space, or outside brackets) and a string start otherwise.
//! Comments: `%` to the end of the line, `%{ … %}` blocks (on lines of their own, nestable); `...` continues a line.
//!
//! The source is read in UTF-16 units, as the JS does: columns count units. A character outside the BMP that the lexer refuses
//! (`script.lex.bad_char`) names a lone surrogate in the JS; here it is U+FFFD.

use crate::i18n::{F, t};
use crate::js;

pub const KEYWORDS: [&str; 18] = [
    "if",
    "elseif",
    "else",
    "end",
    "for",
    "parfor",
    "while",
    "break",
    "continue",
    "switch",
    "case",
    "otherwise",
    "try",
    "catch",
    "function",
    "return",
    "global",
    "persistent",
];
const OPS2: [&str; 12] = ["==", "~=", "!=", "<=", ">=", "&&", "||", ".*", "./", ".\\", ".^", ".'"];
const OPS1: &str = "+-*/\\^<>=&|~!()[]{},;:.@'";

pub fn is_keyword(w: &str) -> bool {
    KEYWORDS.contains(&w)
}

/// `new CsError(message, { line, col, file })`.
#[derive(Debug, Clone, PartialEq)]
pub struct CsError {
    pub message: String,
    pub line: usize,
    pub col: usize,
    pub file: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokType {
    Num,
    Str,
    Id,
    Kw,
    Op,
    Nl,
    Eof,
}

impl TokType {
    pub fn name(&self) -> &'static str {
        match self {
            TokType::Num => "num",
            TokType::Str => "str",
            TokType::Id => "id",
            TokType::Kw => "kw",
            TokType::Op => "op",
            TokType::Nl => "nl",
            TokType::Eof => "eof",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokValue {
    Num(f64),
    Text(String),
    Null,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokType,
    pub value: TokValue,
    pub line: usize,
    pub col: usize,
    pub space: bool,
    /// An inserted `,` or `;` (inside brackets).
    pub auto: bool,
}

impl Token {
    fn text(&self) -> Option<&str> {
        match &self.value {
            TokValue::Text(s) => Some(s),
            _ => None,
        }
    }
    fn is_op(&self, v: &str) -> bool {
        self.kind == TokType::Op && self.text() == Some(v)
    }
}

fn is_digit(c: Option<u16>) -> bool {
    c.is_some_and(|c| (0x30..=0x39).contains(&c))
}
fn is_id_start(c: Option<u16>) -> bool {
    c.is_some_and(|c| (0x61..=0x7a).contains(&c) || (0x41..=0x5a).contains(&c) || c == 0x5f)
}
fn is_id_char(c: Option<u16>) -> bool {
    is_id_start(c) || is_digit(c)
}

/// Does this token end a value (so a following `'` is a transpose / whitespace may separate elements)?
pub fn ends_value(tok: Option<&Token>) -> bool {
    let Some(tok) = tok else { return false };
    match tok.kind {
        TokType::Num | TokType::Str | TokType::Id => true,
        TokType::Kw => tok.text() == Some("end"),
        TokType::Op => matches!(tok.text(), Some(")" | "]" | "}" | "'" | ".'")),
        _ => false,
    }
}

fn s16(s: &[u16]) -> String {
    String::from_utf16_lossy(s)
}

pub fn lex(src: &str, file: Option<&str>) -> Result<Vec<Token>, CsError> {
    let src: Vec<u16> = src.encode_utf16().collect();
    let n = src.len();
    let at = |k: usize| src.get(k).copied();
    let mut toks: Vec<Token> = Vec::new();
    let mut stack: Vec<char> = Vec::new();
    let (mut i, mut line, mut line_start) = (0usize, 1usize, 0usize);
    let mut space = false;
    let mk = |msg: String, l: usize, c: usize| CsError { message: msg, line: l, col: c, file: file.map(str::to_string) };
    let in_matrix = |stack: &Vec<char>| stack.last().is_some_and(|c| *c != '(');
    let tok =
        |kind: TokType, value: TokValue, line: usize, col: usize, space: bool, auto: bool| Token { kind, value, line, col, space, auto };

    // `push(type, value, l, c, space)`, with `i` the position just after the token
    fn push(toks: &mut Vec<Token>, stack: &[char], src: &[u16], i: usize, kind: TokType, value: TokValue, l: usize, c: usize, space: bool) {
        let in_matrix = stack.last().is_some_and(|c| *c != '(');
        if space && in_matrix && ends_value(toks.last()) {
            let next = src.get(i).copied();
            let sep = match kind {
                TokType::Num | TokType::Str | TokType::Id => true,
                TokType::Kw => matches!(&value, TokValue::Text(v) if v == "end"),
                TokType::Op => match &value {
                    TokValue::Text(v) => match v.as_str() {
                        "(" | "[" | "{" | "@" | "~" | "!" => true,
                        "+" | "-" => next.is_some_and(|x| x != 0x20 && x != 0x09),
                        _ => false,
                    },
                    _ => false,
                },
                _ => false,
            };
            if sep {
                toks.push(Token { kind: TokType::Op, value: TokValue::Text(",".into()), line: l, col: c, space: true, auto: true });
            }
        }
        toks.push(Token { kind, value, line: l, col: c, space, auto: false });
    }

    while i < n {
        let c = src[i];
        let col = i - line_start + 1;
        if matches!(c, 0x20 | 0x09 | 0x0d | 0x0c | 0x0b) {
            i += 1;
            space = true;
            continue;
        }
        if c == 0x0a {
            if in_matrix(&stack) {
                let last = toks.last();
                let skip = last.is_some_and(|t| t.kind == TokType::Op && matches!(t.text(), Some(";" | "[" | "{" | ",")));
                if last.is_some() && !skip {
                    toks.push(tok(TokType::Op, TokValue::Text(";".into()), line, col, space, true));
                }
            } else if stack.is_empty() {
                toks.push(tok(TokType::Nl, TokValue::Text("\n".into()), line, col, space, false));
            }
            i += 1;
            line += 1;
            line_start = i;
            space = false;
            continue;
        }
        // comments
        if c == 0x25 {
            if at(i + 1) == Some(0x7b) && {
                let mut a = i;
                while a > 0 && src[a - 1] != 0x0a {
                    a -= 1;
                }
                let mut b = i;
                while b < n && src[b] != 0x0a {
                    b += 1;
                }
                js::trim(&s16(&src[a..b])) == "%{"
            } {
                let (mut depth, mut j) = (0i64, i);
                let start_line = line;
                loop {
                    let mut e = j;
                    while e < n && src[e] != 0x0a {
                        e += 1;
                    }
                    let tk = s16(&src[j..e]);
                    let tk = js::trim(&tk);
                    if tk == "%{" {
                        depth += 1;
                    } else if tk == "%}" {
                        depth -= 1;
                    }
                    j = e;
                    if depth == 0 {
                        break;
                    }
                    if j >= n {
                        return Err(mk(t("script.lex.block_comment", &[]), start_line, col));
                    }
                    j += 1;
                    line += 1;
                    line_start = j;
                }
                i = j;
                continue;
            }
            while i < n && src[i] != 0x0a {
                i += 1;
            }
            continue;
        }
        // continuation
        if c == 0x2e && at(i + 1) == Some(0x2e) && at(i + 2) == Some(0x2e) {
            while i < n && src[i] != 0x0a {
                i += 1;
            }
            if i < n {
                i += 1;
                line += 1;
                line_start = i;
            }
            space = true;
            continue;
        }
        // numbers
        if is_digit(Some(c)) || (c == 0x2e && is_digit(at(i + 1))) {
            let mut j = i;
            while is_digit(at(j)) {
                j += 1;
            }
            let after = at(j + 1).unwrap_or(0x20);
            if at(j) == Some(0x2e)
                && !matches!(after, 0x2a | 0x2f | 0x5c | 0x5e | 0x27)
                && !(at(j + 1) == Some(0x2e) && at(j + 2) == Some(0x2e))
            {
                j += 1;
                while is_digit(at(j)) {
                    j += 1;
                }
            }
            if matches!(at(j), Some(0x65 | 0x45))
                && (is_digit(at(j + 1)) || (matches!(at(j + 1), Some(0x2b | 0x2d)) && is_digit(at(j + 2))))
            {
                j += 2;
                while is_digit(at(j)) {
                    j += 1;
                }
            }
            if matches!(at(j), Some(0x69 | 0x6a)) && !is_id_char(Some(at(j + 1).unwrap_or(0x20))) {
                return Err(mk(t("script.lex.complex", &[]), line, i - line_start + 1));
            }
            if is_id_start(Some(at(j).unwrap_or(0x20))) {
                let text = s16(&src[i..(j + 1).min(n)]);
                return Err(mk(t("script.lex.bad_number", &[("text", F::from(text))]), line, i - line_start + 1));
            }
            let text = s16(&src[i..j]);
            i = j;
            push(&mut toks, &stack, &src, i, TokType::Num, TokValue::Num(js::str_num(&text)), line, col, space);
            space = false;
            continue;
        }
        // names and keywords
        if is_id_start(Some(c)) {
            let mut j = i + 1;
            while j < n && is_id_char(at(j)) {
                j += 1;
            }
            let w = s16(&src[i..j]);
            i = j;
            let kind = if is_keyword(&w) { TokType::Kw } else { TokType::Id };
            push(&mut toks, &stack, &src, i, kind, TokValue::Text(w), line, col, space);
            space = false;
            continue;
        }
        // strings vs transpose
        if c == 0x27 {
            let prev = toks.last();
            let transpose = ends_value(prev) && !(space && in_matrix(&stack)) && !prev.is_some_and(|p| p.kind == TokType::Op && p.auto);
            if transpose {
                i += 1;
                push(&mut toks, &stack, &src, i, TokType::Op, TokValue::Text("'".into()), line, col, space);
                space = false;
                continue;
            }
            let (mut j, mut s) = (i + 1, Vec::<u16>::new());
            loop {
                if j >= n || src[j] == 0x0a {
                    return Err(mk(t("script.lex.open_quote_single", &[]), line, col));
                }
                if src[j] == 0x27 {
                    if at(j + 1) == Some(0x27) {
                        s.push(0x27);
                        j += 2;
                        continue;
                    }
                    break;
                }
                s.push(src[j]);
                j += 1;
            }
            i = j + 1;
            push(&mut toks, &stack, &src, i, TokType::Str, TokValue::Text(s16(&s)), line, col, space);
            space = false;
            continue;
        }
        if c == 0x22 {
            let (mut j, mut s) = (i + 1, Vec::<u16>::new());
            loop {
                if j >= n || src[j] == 0x0a {
                    return Err(mk(t("script.lex.open_quote_double", &[]), line, col));
                }
                if src[j] == 0x22 {
                    if at(j + 1) == Some(0x22) {
                        s.push(0x22);
                        j += 2;
                        continue;
                    }
                    break;
                }
                s.push(src[j]);
                j += 1;
            }
            i = j + 1;
            push(&mut toks, &stack, &src, i, TokType::Str, TokValue::Text(s16(&s)), line, col, space);
            space = false;
            continue;
        }
        // operators
        let mut op: Option<String> = None;
        for o in OPS2 {
            let u: Vec<u16> = o.encode_utf16().collect();
            if src[i..].starts_with(&u) {
                op = Some(o.to_string());
                break;
            }
        }
        if op.is_none() {
            if let Some(ch) = char::from_u32(u32::from(c)).filter(|ch| OPS1.contains(*ch)) {
                op = Some(ch.to_string());
            }
        }
        let Some(op) = op else {
            return Err(mk(t("script.lex.bad_char", &[("char", F::from(s16(&[c])))]), line, i - line_start + 1));
        };
        i += op.len();
        if matches!(op.as_str(), "(" | "[" | "{") {
            push(&mut toks, &stack, &src, i, TokType::Op, TokValue::Text(op.clone()), line, col, space);
            stack.push(op.chars().next().unwrap_or('('));
            space = false;
            continue;
        }
        if matches!(op.as_str(), ")" | "]" | "}") {
            let want = match op.as_str() {
                ")" => '(',
                "]" => '[',
                _ => '{',
            };
            while toks.last().is_some_and(|l| l.auto) && op != ")" {
                toks.pop();
            }
            if stack.last() != Some(&want) {
                let msg = match stack.last() {
                    Some(top) => {
                        let w = match top {
                            '(' => ")",
                            '[' => "]",
                            _ => "}",
                        };
                        t("script.lex.expected_close", &[("want", F::from(w)), ("got", F::from(op.as_str()))])
                    }
                    None => t("script.lex.no_open", &[("op", F::from(op.as_str()))]),
                };
                return Err(mk(msg, line, i - line_start + 1));
            }
            stack.pop();
            push(&mut toks, &stack, &src, i, TokType::Op, TokValue::Text(op.clone()), line, col, space);
            space = false;
            continue;
        }
        let v = match op.as_str() {
            "!=" => "~=".to_string(),
            "!" => "~".to_string(),
            o => o.to_string(),
        };
        push(&mut toks, &stack, &src, i, TokType::Op, TokValue::Text(v), line, col, space);
        space = false;
    }
    if let Some(top) = stack.last() {
        let open = toks.iter().rev().find(|tk| tk.kind == TokType::Op && tk.text() == Some(top.to_string().as_str()));
        return Err(mk(
            t("script.lex.never_closed", &[("op", F::from(top.to_string()))]),
            open.map_or(line, |o| o.line),
            open.map_or(1, |o| o.col),
        ));
    }
    toks.push(tok(TokType::Nl, TokValue::Text("\n".into()), line, i - line_start + 1, false, false));
    toks.push(tok(TokType::Eof, TokValue::Null, line, i - line_start + 1, false, false));
    Ok(toks)
}
