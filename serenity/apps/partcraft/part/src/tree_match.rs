//! tree-match.js (0.14 MW.386, as 0.17.0 ships it): the matcher of the tree's search box. DOM-free, no regular expressions: the typed
//! text is never turned into one. Words are split at spaces; every word must match some field. A word with `*` or `?` is a pattern over
//! the WHOLE field (`*` any run, `?` one character); a word with neither is found as a piece of a field. `\*` and `\?` mean the
//! character itself, `\\` a backslash. Case ignored, accents folded.

use unicode_normalization::UnicodeNormalization;

/// `fold(s)`: lower case, accents folded (é → e), so "Ecrou" finds "Écrou".
pub fn fold(s: &str) -> String {
    s.nfd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect::<String>().to_lowercase()
}

#[derive(Clone, Copy, PartialEq)]
enum Tok {
    Lit(u32),
    Any,
    One,
}

/// `tokens(word)`: the tokens of a word (over its UTF-16 code units, as the JS), or `None` when it has no wildcard.
fn tokens(word: &str) -> Option<Vec<Tok>> {
    let w: Vec<u16> = word.encode_utf16().collect();
    let mut out: Vec<Tok> = Vec::new();
    let mut wild = false;
    let mut i = 0;
    while i < w.len() {
        let c = w.get(i).copied().unwrap_or(0);
        let next = w.get(i + 1).copied();
        if c == u16::from(b'\\') && matches!(next, Some(n) if n == u16::from(b'*') || n == u16::from(b'?') || n == u16::from(b'\\')) {
            out.push(Tok::Lit(u32::from(next.unwrap_or(0))));
            i += 2;
            continue;
        }
        if c == u16::from(b'*') {
            wild = true;
            if out.last() != Some(&Tok::Any) {
                out.push(Tok::Any);
            }
        } else if c == u16::from(b'?') {
            wild = true;
            out.push(Tok::One);
        } else {
            out.push(Tok::Lit(u32::from(c)));
        }
        i += 1;
    }
    wild.then_some(out)
}

/// `fits(tk, s)`: does the whole of `s` fit the tokens? Greedy with one backtrack point.
fn fits(tk: &[Tok], s: &str) -> bool {
    let chars: Vec<u32> = s.chars().map(u32::from).collect();
    let (mut i, mut j, mut star, mut mark) = (0usize, 0usize, None::<usize>, 0usize);
    while j < chars.len() {
        let k = tk.get(i).copied();
        let c = chars.get(j).copied();
        match k {
            Some(Tok::Any) => {
                star = Some(i);
                i += 1;
                mark = j;
            }
            Some(Tok::One) => {
                i += 1;
                j += 1;
            }
            Some(Tok::Lit(l)) if Some(l) == c => {
                i += 1;
                j += 1;
            }
            _ => match star {
                Some(st) => {
                    i = st + 1;
                    mark += 1;
                    j = mark;
                }
                None => return false,
            },
        }
    }
    while tk.get(i) == Some(&Tok::Any) {
        i += 1;
    }
    i == tk.len()
}

/// `plain(w)`: the literal text of a word without wildcards, with the escapes taken off.
fn plain(w: &str) -> String {
    let cs: Vec<char> = w.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs.get(i).copied().unwrap_or(' ');
        if c == '\\' && matches!(cs.get(i + 1), Some('*' | '?' | '\\')) {
            out.push(cs.get(i + 1).copied().unwrap_or(' '));
            i += 2;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

enum Test {
    Pattern(Vec<Tok>),
    Piece(String),
}

/// What `compile(text)` returns when something was typed.
pub struct Matcher {
    tests: Vec<Test>,
}
impl Matcher {
    /// The compiled function: every word must match some field (a `None` or empty field is left out).
    pub fn matches(&self, fields: &[Option<String>]) -> bool {
        let fs: Vec<String> = fields.iter().flatten().filter(|x| !x.is_empty()).map(|x| fold(x)).collect();
        self.tests.iter().all(|t| {
            fs.iter().any(|f| match t {
                Test::Pattern(tk) => fits(tk, f),
                Test::Piece(p) => f.contains(p.as_str()),
            })
        })
    }
}

/// `compile(text)`: `None` when nothing was typed.
pub fn compile(text: &str) -> Option<Matcher> {
    let folded = fold(text);
    let words: Vec<&str> = folded.split(' ').filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return None;
    }
    Some(Matcher { tests: words.iter().map(|w| tokens(w).map_or_else(|| Test::Piece(plain(w)), Test::Pattern)).collect() })
}
