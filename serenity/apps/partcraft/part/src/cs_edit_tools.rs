//! cs-edit-tools.js (0.4 P7): the script editor's code folding, call signature and fold markers, as pure functions (DOM-free).
//!
//! Ported: [`block_words`], [`fold_blocks`] (block opener line to its closing line, `craft` and `lua`), [`signature_at`] (the call the caret
//! stands inside), the fold markers ([`fold_marker`], [`markers_in`], [`strip_markers`], [`expand_folds`]).
//! NOT ported: `queryRe`, `replaceMatch` (and `findAll`, `replaceAll` that stand on them): the find box takes the person's own JavaScript
//! regular expression (lookbehind, `u` flag, `$1` groups), and the tree has no regular-expression engine of that dialect.
//! Offsets (`at`, `len`, `pos`) are UTF-16 units, as in the JS.

use crate::js;
use std::collections::HashMap;

/// `FOLD_OPEN`.
pub const FOLD_OPEN: char = '\u{2063}';
/// `FOLD_CLOSE`.
pub const FOLD_CLOSE: char = '\u{2064}';
const DIGITS: [char; 4] = ['\u{200b}', '\u{200c}', '\u{200d}', '\u{2060}'];

fn is_mark_char(c: char) -> bool {
    c == FOLD_OPEN || c == FOLD_CLOSE || DIGITS.contains(&c)
}
fn is_word(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A word of a line that may open or close a block, with the brackets open before it.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockWord {
    /// The word.
    pub w: String,
    /// Brackets open before it.
    pub depth: usize,
}

/// `blockWords(line, lang, state)`: the block words of one line, outside strings and comments. `state.block` carries an open block comment
/// from one line to the next.
pub fn block_words(line: &str, lang: &str, block: &mut bool) -> Vec<BlockWord> {
    let lua = lang == "lua";
    let ch: Vec<char> = line.chars().collect();
    let n = ch.len();
    let mut out = Vec::new();
    let (mut depth, mut i) = (0usize, 0usize);
    let mut prev = '\0';
    let starts = |i: usize, s: &str| s.chars().enumerate().all(|(k, c)| ch.get(i + k) == Some(&c));
    let find = |from: usize, s: &str| -> Option<usize> { (from..n).find(|j| starts(*j, s)) };
    if *block {
        let e = if lua {
            find(0, "]]")
        } else if js::trim(line) == "%}" {
            Some(0)
        } else {
            None
        };
        let Some(e) = e else { return out };
        *block = false;
        i = if lua { e + 2 } else { n };
    }
    while i < n {
        let c = ch[i];
        if !lua && c == '%' {
            if js::trim(line) == "%{" {
                *block = true;
            }
            break;
        }
        if lua && starts(i, "--") {
            if starts(i, "--[[") {
                match find(i + 4, "]]") {
                    None => {
                        *block = true;
                        break;
                    }
                    Some(e) => {
                        i = e + 2;
                        continue;
                    }
                }
            }
            break;
        }
        let transpose = !lua && c == '\'' && (prev.is_ascii_alphanumeric() || matches!(prev, '_' | ')' | ']' | '.' | '\'' | '}'));
        if (c == '"' || c == '\'') && !transpose {
            let mut j = i + 1;
            while j < n && ch[j] != c {
                if ch[j] == '\\' && c == '"' {
                    j += 1;
                }
                j += 1;
            }
            i = j + 1;
            prev = '"';
            continue;
        }
        if matches!(c, '(' | '[' | '{') {
            depth += 1;
        } else if matches!(c, ')' | ']' | '}') {
            depth = depth.saturating_sub(1);
        }
        if (c.is_ascii_alphabetic() || c == '_') && !is_word(if i > 0 { ch.get(i - 1).copied() } else { None }) {
            let w: String = ch[i..].iter().take(64).take_while(|x| x.is_ascii_alphanumeric() || **x == '_').collect();
            let l = w.chars().count();
            out.push(BlockWord { w, depth });
            i += l;
            prev = 'a';
            continue;
        }
        if c != ' ' && c != '\t' {
            prev = c;
        }
        i += 1;
    }
    out
}

/// A foldable block: the opener line and its closing line (0-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fold {
    /// The opening line.
    pub start: usize,
    /// The closing line.
    pub end: usize,
}

/// `foldBlocks(lines, lang)`: block opener line to its closing line (`start < end - 1`: something to hide). `craft`: if for while switch try
/// function parfor ... end ('end' inside brackets is indexing); `lua`: function do if repeat ... end / until.
pub fn fold_blocks(lines: &[String], lang: &str) -> Vec<Fold> {
    if lang == "python" {
        return Vec::new();
    }
    let l = if lang == "lua" { "lua" } else { "craft" };
    let opens: &[&str] =
        if l == "lua" { &["function", "do", "if", "repeat"] } else { &["if", "for", "while", "switch", "try", "function", "parfor"] };
    let closes: &[&str] = if l == "lua" { &["end", "until"] } else { &["end"] };
    let (mut stack, mut out) = (Vec::new(), Vec::new());
    let mut block = false;
    for (li, line) in lines.iter().enumerate() {
        for bw in block_words(line, l, &mut block) {
            if bw.depth > 0 {
                continue;
            }
            if opens.contains(&bw.w.as_str()) {
                stack.push(li);
            } else if closes.contains(&bw.w.as_str()) {
                if let Some(s) = stack.pop() {
                    if li - s > 1 {
                        out.push(Fold { start: s, end: li });
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    out
}

/// `stripMarkers(text)`: the text without any fold marker character.
pub fn strip_markers(text: &str) -> String {
    text.chars().filter(|c| !is_mark_char(*c)).collect()
}

/// `foldMarker(id)`: a marker for a fold id (the id in base 4 of zero-width characters between the open and close marks).
pub fn fold_marker(id: u64) -> String {
    let mut digits = Vec::new();
    let mut n = id;
    loop {
        digits.push(DIGITS[(n % 4) as usize]);
        n /= 4;
        if n == 0 {
            break;
        }
    }
    std::iter::once(FOLD_OPEN).chain(digits.into_iter().rev()).chain(std::iter::once(FOLD_CLOSE)).collect()
}

/// A marker found in a text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marker {
    /// The fold id.
    pub id: f64,
    /// Where it starts (UTF-16 units).
    pub at: usize,
    /// Its length (UTF-16 units).
    pub len: usize,
}

fn markers_u16(t: &[u16]) -> Vec<Marker> {
    let open = FOLD_OPEN as u16;
    let close = FOLD_CLOSE as u16;
    let dig: Vec<u16> = DIGITS.iter().map(|c| *c as u16).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < t.len() {
        if t[i] == open {
            let mut j = i + 1;
            let mut id = 0.0;
            while j < t.len() && dig.contains(&t[j]) {
                id = id * 4.0 + dig.iter().position(|d| *d == t[j]).unwrap_or(0) as f64;
                j += 1;
            }
            if j > i + 1 && t.get(j) == Some(&close) {
                out.push(Marker { id, at: i, len: j + 1 - i });
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}
/// `markersIn(text)`: every marker with its id and place.
pub fn markers_in(text: &str) -> Vec<Marker> {
    markers_u16(&text.encode_utf16().collect::<Vec<u16>>())
}

/// `expandFolds(text, hidden)`: the full text: every marker removed, its folded lines put back after the end of its line (folds inside folds too).
pub fn expand_folds(text: &str, hidden: &HashMap<u64, String>) -> String {
    let mut t: Vec<u16> = text.encode_utf16().collect();
    for _ in 0..10_000 {
        let found = markers_u16(&t).into_iter().find_map(|m| {
            let key = if m.id.fract() == 0.0 && m.id >= 0.0 && m.id < 1.8e19 { Some(m.id as u64) } else { None };
            key.and_then(|k| hidden.get(&k)).map(|h| (m, h))
        });
        let Some((m, h)) = found else { break };
        let after = &t[m.at + m.len..];
        let eol = after.iter().position(|u| *u == 10);
        let (rest, tail) = match eol {
            Some(e) => (&after[..e], &after[e..]),
            None => (after, &after[after.len()..]),
        };
        let mut next: Vec<u16> = t[..m.at].to_vec();
        next.extend_from_slice(rest);
        next.push(10);
        next.extend(h.encode_utf16());
        next.extend_from_slice(tail);
        t = next;
    }
    strip_markers(&String::from_utf16_lossy(&t))
}

fn is_line_end(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// The text with the string literals (`"..."`, `'...'`, `` `...` ``) replaced by `0` and the `//` comments cut off.
fn plain_text(s: &str) -> String {
    let ch: Vec<char> = s.chars().collect();
    let n = ch.len();
    let mut out = String::new();
    let mut i = 0;
    while i < n {
        let c = ch[i];
        if c == '"' || c == '\'' || c == '`' {
            // /"(?:[^"\\\n]|\\.)*"/ (a back quote also takes newlines)
            let mut j = i + 1;
            let mut ok = false;
            while j < n {
                let d = ch[j];
                if d == c {
                    ok = true;
                    break;
                }
                if d == '\\' {
                    if j + 1 < n && !is_line_end(ch[j + 1]) {
                        j += 2;
                        continue;
                    }
                    break;
                }
                if d == '\n' && c != '`' {
                    break;
                }
                j += 1;
            }
            if ok {
                out.push('0');
                i = j + 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    // .replace(/\/\/.*$/gm, '')
    let ch: Vec<char> = out.chars().collect();
    let mut res = String::new();
    let mut i = 0;
    while i < ch.len() {
        if ch[i] == '/' && ch.get(i + 1) == Some(&'/') {
            while i < ch.len() && !is_line_end(ch[i]) {
                i += 1;
            }
            continue;
        }
        res.push(ch[i]);
        i += 1;
    }
    res
}

/// `signatureAt(text, pos)`: the call the caret stands inside (the tool's name), looking back a short way; brackets in texts are skipped.
pub fn signature_at(text: &str, pos: usize) -> Option<String> {
    let u: Vec<u16> = text.encode_utf16().collect();
    let end = pos.min(u.len());
    let start = pos.saturating_sub(2000).min(end);
    let s = plain_text(&strip_markers(&String::from_utf16_lossy(&u[start..end])));
    let ch: Vec<char> = s.chars().collect();
    let mut depth = 0usize;
    for i in (0..ch.len()).rev() {
        let c = ch[i];
        if matches!(c, ')' | ']' | '}') {
            depth += 1;
        } else if matches!(c, '(' | '[' | '{') {
            if depth > 0 {
                depth -= 1;
                continue;
            }
            if c != '(' {
                continue;
            }
            // /([A-Za-z_]\w*)\s*$/ on what stands before the bracket
            let mut e = i;
            while e > 0 && js::is_ws(ch[e - 1]) {
                e -= 1;
            }
            let mut b = e;
            while b > 0 && (ch[b - 1].is_ascii_alphanumeric() || ch[b - 1] == '_') {
                b -= 1;
            }
            let first = (b..e).find(|k| ch[*k].is_ascii_alphabetic() || ch[*k] == '_');
            return first.map(|f| ch[f..e].iter().collect());
        } else if c == ';' && depth == 0 {
            return None;
        }
    }
    None
}
