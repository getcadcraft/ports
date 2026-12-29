//! classify-propose.js, the small rules that stand on text alone: a proposal's key and its split, the text a file or an assistant
//! gives (`plain`) and a dictionary address (`address`). The reading and writing of the proposals stands on classify-model.js and
//! classify/classify.js, which this crate does not hold (see the ledger).

use crate::js::slice16;

/// JavaScript's `\s`
fn js_space(c: char) -> bool {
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
/// `plain(s, n)`: no control characters, runs of white space as one space, trimmed, at most `n` UTF-16 units
pub fn plain(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in s.chars() {
        let c = if c <= '\u{1f}' || c == '\u{7f}' { ' ' } else { c };
        if js_space(c) {
            gap = true;
        } else {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    slice16(&out, n)
}
/// `address(s)`: an https address of at most 255 units with no space, angle bracket, quote or backslash; else empty
pub fn address(s: &str) -> String {
    let u = crate::js::trim(s);
    let ok = u.strip_prefix("https://").is_some_and(|rest| {
        let n = crate::js::len16(rest);
        (1..=500).contains(&n) && !rest.chars().any(|c| js_space(c) || matches!(c, '<' | '>' | '"' | '\'' | '\\'))
    });
    if ok { slice16(u, 255) } else { String::new() }
}
/// `proposalKey(p)`: `system|guid`
pub fn proposal_key(system: &str, guid: &str) -> String {
    format!("{system}|{guid}")
}
/// `splitKey(k)`: (system, guid), or None for a key without a bar
pub fn split_key(k: &str) -> Option<(String, String)> {
    k.find('|').map(|i| (k[..i].to_string(), k[i + 1..].to_string()))
}
