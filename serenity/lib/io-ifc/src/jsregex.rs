//! A small backtracking engine for JavaScript regular expressions: the `/re/flags` text a person types into a filter
//! (the fix-ups' name, class and property filters). The syntax is ECMAScript's, Annex B (web) forms included: character
//! classes and the class escapes `\d \w \s`, groups (capturing, `(?:)`, named `(?<n>)`), back-references (`\1`,
//! `\k<n>`), greedy and lazy quantifiers (`* + ? {n} {n,} {n,m}`), lookahead and lookbehind (`(?= (?! (?<= (?<!`),
//! anchors, and the flags `d g i m s u y`. Matching is over UTF-16 code units (code points with `u`), as in JS.
//!
//! A hostile pattern cannot hang the program: every executed instruction counts as a step and a run that passes
//! [`JsRegExp::step_limit`] (default [`DEFAULT_STEP_LIMIT`]) ends in [`ReError::Limit`]; the backtrack stack and the
//! compiled program are bounded too ([`ReError::TooLarge`]). The JS would run such a pattern for minutes or forever.
//!
//! Not supported (reported as a syntax error, where the JS accepts the pattern): `\p{…}` / `\P{…}` property escapes and
//! the `v` flag. Case-insensitive matching uses Rust's Unicode case tables: `Canonicalize` is exact for the characters
//! where JS and Rust agree on single-character upper-casing (all of ASCII, Latin-1, Greek, Cyrillic); the `u`-flag simple
//! case folding is approximated by lower-casing.

use std::cell::Cell;

/// Steps (executed instructions) one `exec` may take before it gives up.
pub const DEFAULT_STEP_LIMIT: u64 = 20_000_000;
/// Longest compiled program (a `{1000}` quantifier repeats its body: this bounds the copies).
const MAX_PROG: usize = 250_000;
/// Deepest backtrack stack.
const MAX_FRAMES: usize = 2_000_000;
/// Deepest nesting of groups in a pattern.
const MAX_NEST: usize = 400;
const UNDEF: usize = usize::MAX;

/// Why a pattern did not compile or a run stopped.
#[derive(Clone, Debug, PartialEq)]
pub enum ReError {
    /// the V8 text: `Invalid regular expression: /src/flags: message`
    Syntax(String),
    /// the compiled program would be too large
    TooLarge,
    /// the step or memory limit of a run was reached
    Limit,
}

impl std::fmt::Display for ReError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReError::Syntax(s) => f.write_str(s),
            ReError::TooLarge => f.write_str("Regular expression too large"),
            ReError::Limit => f.write_str("Regular expression too complex: the step limit was reached"),
        }
    }
}
impl std::error::Error for ReError {}

// ------------------------------------------------------------------------------------------------ characters

fn is_line_term(c: u32) -> bool {
    matches!(c, 0x0A | 0x0D | 0x2028 | 0x2029)
}
fn is_digit(c: u32) -> bool {
    (0x30..=0x39).contains(&c)
}
fn is_word(c: u32) -> bool {
    is_digit(c) || (0x41..=0x5A).contains(&c) || (0x61..=0x7A).contains(&c) || c == 0x5F
}
fn is_space(c: u32) -> bool {
    matches!(c, 0x09..=0x0D | 0x20 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF)
}
fn esc_has(k: char, c: u32, wide: bool) -> bool {
    match k {
        'd' => is_digit(c),
        // with `u` and `i` together \w also holds U+017F and U+212A (their case folds are ASCII letters)
        'w' => is_word(c) || (wide && (c == 0x17F || c == 0x212A)),
        _ => is_space(c),
    }
}

fn single(mut it: impl Iterator<Item = char>) -> Option<char> {
    let a = it.next()?;
    if it.next().is_some() { None } else { Some(a) }
}
/// `Canonicalize(ch)` (non-unicode: upper case when that is one character and does not map non-ASCII onto ASCII;
/// unicode: lower case approximates simple case folding).
fn canon(c: u32, unicode: bool) -> u32 {
    let Some(ch) = char::from_u32(c) else { return c };
    if unicode {
        // simple case folding: lower case of the upper case where both are one character
        let up = single(ch.to_uppercase()).unwrap_or(ch);
        let f = single(up.to_lowercase()).map_or(c, u32::from);
        // only U+017F and U+212A fold onto ASCII letters
        return if c >= 128 && f < 128 && c != 0x17F && c != 0x212A { c } else { f };
    }
    match single(ch.to_uppercase()) {
        Some(u) if !(c >= 128 && u32::from(u) < 128) => u32::from(u),
        _ => c,
    }
}
/// Characters that canonicalize like `c` (c itself, its upper and lower case, and their cases in turn).
fn variants(c: u32, unicode: bool) -> [u32; 6] {
    let k = canon(c, unicode);
    let mut out = [c, k, c, k, c, k];
    if let Some(ch) = char::from_u32(c) {
        let low = single(ch.to_lowercase());
        let up = single(ch.to_uppercase());
        if let Some(l) = low {
            out[2] = u32::from(l);
            if let Some(u) = single(l.to_uppercase()) {
                out[4] = u32::from(u);
            }
        }
        if let Some(u) = up {
            out[3] = u32::from(u);
            if let Some(l) = single(u.to_lowercase()) {
                out[5] = u32::from(l);
            }
        }
    }
    for v in &mut out {
        if canon(*v, unicode) != k {
            *v = c;
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------ syntax tree

#[derive(Clone, Debug, Default)]
struct Class {
    ranges: Vec<(u32, u32)>,
    /// `\d \w \s` (and their negations) inside the class
    escapes: Vec<(char, bool)>,
    negate: bool,
}

impl Class {
    fn has(&self, c: u32, wide: bool) -> bool {
        self.ranges.iter().any(|(lo, hi)| *lo <= c && c <= *hi) || self.escapes.iter().any(|(k, neg)| esc_has(*k, c, wide) != *neg)
    }
    fn matches(&self, c: u32, icase: bool, unicode: bool) -> bool {
        let wide = icase && unicode;
        let found = if icase { variants(c, unicode).iter().any(|v| self.has(*v, wide)) } else { self.has(c, false) };
        found != self.negate
    }
}

#[derive(Clone, Debug)]
enum Node {
    Empty,
    Char(u32),
    Any,
    Class(usize),
    Seq(Vec<Node>),
    Alt(Vec<Node>),
    Group(usize, Box<Node>),
    Rep { node: Box<Node>, min: u32, max: Option<u32>, greedy: bool },
    Bol,
    Eol,
    WordB(bool),
    Backref(Vec<usize>),
    Look { behind: bool, neg: bool, node: Box<Node> },
}

// ------------------------------------------------------------------------------------------------ parser

struct Parser {
    p: Vec<u32>,
    i: usize,
    unicode: bool,
    total_groups: usize,
    names: Vec<(String, usize)>,
    next_group: usize,
    classes: Vec<Class>,
    nest: usize,
    /// the (disjunction, alternative) path to where the parser is, and that of each named group
    path: Vec<(usize, usize)>,
    disjunctions: usize,
    group_paths: Vec<(usize, Vec<(usize, usize)>)>,
}

type PR<T> = Result<T, String>;

fn hexv(c: u32) -> Option<u32> {
    char::from_u32(c).and_then(|c| c.to_digit(16))
}

impl Parser {
    fn peek(&self) -> Option<u32> {
        self.p.get(self.i).copied()
    }
    fn peek_n(&self, n: usize) -> Option<u32> {
        self.p.get(self.i.saturating_add(n)).copied()
    }
    fn bump(&mut self) -> Option<u32> {
        let c = self.peek();
        self.i = self.i.saturating_add(1);
        c
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(u32::from(c)) {
            self.i = self.i.saturating_add(1);
            true
        } else {
            false
        }
    }
    fn is(&self, c: char) -> bool {
        self.peek() == Some(u32::from(c))
    }

    /// Count the capture groups and collect the group names before parsing (back-references may name later groups).
    fn prescan(&mut self) -> PR<()> {
        let mut i = 0usize;
        let mut in_class = false;
        let mut n = 0usize;
        while let Some(&c) = self.p.get(i) {
            if c == u32::from('\\') {
                i = i.saturating_add(2);
                continue;
            }
            if in_class {
                if c == u32::from(']') {
                    in_class = false;
                }
            } else if c == u32::from('[') {
                in_class = true;
            } else if c == u32::from('(') {
                if self.p.get(i.saturating_add(1)) == Some(&u32::from('?')) {
                    if self.p.get(i.saturating_add(2)) == Some(&u32::from('<'))
                        && !matches!(self.p.get(i.saturating_add(3)), Some(&e) if e == u32::from('=') || e == u32::from('!'))
                    {
                        n = n.saturating_add(1);
                        let mut j = i.saturating_add(3);
                        let mut name = String::new();
                        loop {
                            match self.p.get(j) {
                                Some(&g) if g == u32::from('>') => break,
                                Some(&g) => name.push(char::from_u32(g).unwrap_or('\u{FFFD}')),
                                None => return Err("Invalid capture group name".into()),
                            }
                            j = j.saturating_add(1);
                        }
                        if !valid_name(&name) {
                            return Err("Invalid capture group name".into());
                        }
                        self.names.push((name, n));
                    }
                } else {
                    n = n.saturating_add(1);
                }
            }
            i = i.saturating_add(1);
        }
        self.total_groups = n;
        Ok(())
    }

    fn disjunction(&mut self) -> PR<Node> {
        self.nest = self.nest.saturating_add(1);
        if self.nest > MAX_NEST {
            return Err("Regular expression too large".into());
        }
        self.disjunctions = self.disjunctions.saturating_add(1);
        let id = self.disjunctions;
        self.path.push((id, 0));
        let mut alts = vec![self.alternative()?];
        while self.eat('|') {
            if let Some(last) = self.path.last_mut() {
                last.1 = last.1.saturating_add(1);
            }
            alts.push(self.alternative()?);
        }
        self.path.pop();
        self.nest = self.nest.saturating_sub(1);
        Ok(if alts.len() == 1 { alts.pop().unwrap_or(Node::Empty) } else { Node::Alt(alts) })
    }

    fn alternative(&mut self) -> PR<Node> {
        let mut seq: Vec<Node> = Vec::new();
        while let Some(c) = self.peek() {
            if c == u32::from('|') || c == u32::from(')') {
                break;
            }
            seq.push(self.term()?);
        }
        Ok(match seq.len() {
            0 => Node::Empty,
            1 => seq.pop().unwrap_or(Node::Empty),
            _ => Node::Seq(seq),
        })
    }

    /// `{n}`, `{n,}`, `{n,m}` at the cursor → (min, max) and the cursor moved; None (cursor kept) when it is not one.
    fn braces(&mut self) -> Option<(u32, Option<u32>)> {
        let save = self.i;
        if !self.eat('{') {
            return None;
        }
        let num = |s: &mut Parser| -> Option<u32> {
            let mut v: Option<u32> = None;
            while let Some(c) = s.peek().filter(|c| is_digit(*c)) {
                let d = c.saturating_sub(0x30);
                v = Some(v.unwrap_or(0).saturating_mul(10).saturating_add(d).min(0x7FFF_FFFF));
                s.i = s.i.saturating_add(1);
            }
            v
        };
        let Some(min) = num(self) else {
            self.i = save;
            return None;
        };
        let max = if self.eat(',') {
            if self.is('}') {
                None
            } else {
                match num(self) {
                    Some(m) => Some(m),
                    None => {
                        self.i = save;
                        return None;
                    }
                }
            }
        } else {
            Some(min)
        };
        if !self.eat('}') {
            self.i = save;
            return None;
        }
        Some((min, max))
    }

    fn term(&mut self) -> PR<Node> {
        let Some(c) = self.peek() else { return Ok(Node::Empty) };
        let ch = char::from_u32(c).unwrap_or('\u{FFFD}');
        // assertions
        let mut quantifiable = true;
        let atom = match ch {
            '^' => {
                self.i = self.i.saturating_add(1);
                quantifiable = false;
                Node::Bol
            }
            '$' => {
                self.i = self.i.saturating_add(1);
                quantifiable = false;
                Node::Eol
            }
            '(' => {
                self.i = self.i.saturating_add(1);
                self.group(&mut quantifiable)?
            }
            '*' | '+' | '?' => return Err("Nothing to repeat".into()),
            '{' => {
                if self.unicode {
                    return Err("Nothing to repeat".into());
                }
                let save = self.i;
                if self.braces().is_some() {
                    return Err("Nothing to repeat".into());
                }
                self.i = save.saturating_add(1);
                Node::Char(c)
            }
            '}' | ']' => {
                if self.unicode {
                    return Err("Lone quantifier brackets".into());
                }
                self.i = self.i.saturating_add(1);
                Node::Char(c)
            }
            '.' => {
                self.i = self.i.saturating_add(1);
                Node::Any
            }
            '[' => {
                self.i = self.i.saturating_add(1);
                self.class()?
            }
            '\\' => {
                self.i = self.i.saturating_add(1);
                self.atom_escape(&mut quantifiable)?
            }
            _ => {
                self.i = self.i.saturating_add(1);
                Node::Char(c)
            }
        };
        // quantifier
        let q = match self.peek().and_then(char::from_u32) {
            Some('*') => {
                self.i = self.i.saturating_add(1);
                Some((0, None))
            }
            Some('+') => {
                self.i = self.i.saturating_add(1);
                Some((1, None))
            }
            Some('?') => {
                self.i = self.i.saturating_add(1);
                Some((0, Some(1)))
            }
            Some('{') => match self.braces() {
                Some(q) => Some(q),
                None if self.unicode => return Err("Incomplete quantifier".into()),
                None => None,
            },
            _ => None,
        };
        let Some((min, max)) = q else { return Ok(atom) };
        if !quantifiable {
            return Err(if matches!(atom, Node::Look { .. }) { "Invalid quantifier" } else { "Nothing to repeat" }.into());
        }
        if max.is_some_and(|m| m < min) {
            return Err("numbers out of order in {} quantifier".into());
        }
        let greedy = !self.eat('?');
        Ok(Node::Rep { node: Box::new(atom), min, max, greedy })
    }

    fn group(&mut self, quantifiable: &mut bool) -> PR<Node> {
        let node;
        if self.eat('?') {
            match self.bump().and_then(char::from_u32) {
                Some(':') => {
                    node = self.disjunction()?;
                }
                Some('=') | Some('!') => {
                    let neg = self.p.get(self.i.saturating_sub(1)) == Some(&u32::from('!'));
                    *quantifiable = !self.unicode;
                    let inner = self.disjunction()?;
                    self.close()?;
                    return Ok(Node::Look { behind: false, neg, node: Box::new(inner) });
                }
                Some('<') => {
                    if self.is('=') || self.is('!') {
                        let neg = self.is('!');
                        self.i = self.i.saturating_add(1);
                        *quantifiable = false;
                        let inner = self.disjunction()?;
                        self.close()?;
                        return Ok(Node::Look { behind: true, neg, node: Box::new(inner) });
                    }
                    // a named group: the prescan found its number
                    let mut name = String::new();
                    loop {
                        match self.bump() {
                            Some(g) if g == u32::from('>') => break,
                            Some(g) => name.push(char::from_u32(g).unwrap_or('\u{FFFD}')),
                            None => return Err("Invalid capture group name".into()),
                        }
                    }
                    self.next_group = self.next_group.saturating_add(1);
                    let idx = self.next_group;
                    if !valid_name(&name) {
                        return Err("Invalid capture group name".into());
                    }
                    // the same name twice is allowed only where the two groups cannot both take part (different alternatives)
                    for (n, other) in self.names.clone() {
                        if n == name
                            && other < idx
                            && let Some((_, p)) = self.group_paths.iter().find(|(g, _)| *g == other)
                            && !p.iter().any(|(d, a)| self.path.iter().any(|(d2, a2)| d == d2 && a != a2))
                        {
                            return Err("Duplicate capture group name".into());
                        }
                    }
                    self.group_paths.push((idx, self.path.clone()));
                    let inner = self.disjunction()?;
                    self.close()?;
                    return Ok(Node::Group(idx, Box::new(inner)));
                }
                _ => return Err("Invalid group".into()),
            }
            self.close()?;
            return Ok(node);
        }
        self.next_group = self.next_group.saturating_add(1);
        let idx = self.next_group;
        let inner = self.disjunction()?;
        self.close()?;
        Ok(Node::Group(idx, Box::new(inner)))
    }

    fn close(&mut self) -> PR<()> {
        self.nest = self.nest.saturating_sub(1);
        if self.eat(')') { Ok(()) } else { Err("Unterminated group".into()) }
    }

    fn add_class(&mut self, c: Class) -> Node {
        self.classes.push(c);
        Node::Class(self.classes.len().saturating_sub(1))
    }

    fn atom_escape(&mut self, quantifiable: &mut bool) -> PR<Node> {
        let Some(c) = self.bump() else { return Err("\\ at end of pattern".into()) };
        let ch = char::from_u32(c).unwrap_or('\u{FFFD}');
        Ok(match ch {
            'b' => {
                *quantifiable = false;
                Node::WordB(true)
            }
            'B' => {
                *quantifiable = false;
                Node::WordB(false)
            }
            'd' | 'w' | 's' | 'D' | 'W' | 'S' => {
                let k = ch.to_ascii_lowercase();
                self.add_class(Class { ranges: vec![], escapes: vec![(k, ch.is_ascii_uppercase())], negate: false })
            }
            'p' | 'P' if self.unicode => return Err("Invalid property name".into()),
            '1'..='9' => {
                // a decimal escape: a back-reference when that group exists, else (Annex B) an octal escape / identity
                let mut j = self.i;
                let mut v = c.saturating_sub(0x30) as usize;
                while let Some(d) = self.p.get(j).copied().filter(|d| is_digit(*d)) {
                    v = v.saturating_mul(10).saturating_add(d.saturating_sub(0x30) as usize);
                    j = j.saturating_add(1);
                    if v > 100_000 {
                        break;
                    }
                }
                if v <= self.total_groups {
                    self.i = j;
                    Node::Backref(vec![v])
                } else if self.unicode {
                    return Err("Invalid escape".into());
                } else if ch >= '8' {
                    Node::Char(c)
                } else {
                    self.i = self.i.saturating_sub(1);
                    Node::Char(self.legacy_octal())
                }
            }
            '0' => {
                if self.peek().is_some_and(is_digit) {
                    if self.unicode {
                        return Err("Invalid decimal escape".into());
                    }
                    self.i = self.i.saturating_sub(1);
                    Node::Char(self.legacy_octal())
                } else {
                    Node::Char(0)
                }
            }
            'k' => {
                if self.unicode || !self.names.is_empty() {
                    if !self.eat('<') {
                        return Err("Invalid named reference".into());
                    }
                    let mut name = String::new();
                    loop {
                        match self.bump() {
                            Some(g) if g == u32::from('>') => break,
                            Some(g) => name.push(char::from_u32(g).unwrap_or('\u{FFFD}')),
                            None => return Err("Invalid named reference".into()),
                        }
                    }
                    let idxs: Vec<usize> = self.names.iter().filter(|(n, _)| *n == name).map(|(_, i)| *i).collect();
                    if idxs.is_empty() {
                        return Err(if self.names.is_empty() { "Invalid escape" } else { "Invalid named capture referenced" }.into());
                    }
                    Node::Backref(idxs)
                } else {
                    Node::Char(c)
                }
            }
            _ => Node::Char(self.char_escape(c, false)?),
        })
    }

    /// `\0`-style legacy octal escape: up to three digits, value ≤ 0o377. The cursor is on the first digit.
    fn legacy_octal(&mut self) -> u32 {
        let mut v = 0u32;
        let mut n = 0u32;
        while n < 3 {
            let Some(d) = self.peek().filter(|d| (0x30..=0x37).contains(d)) else { break };
            let nv = v.saturating_mul(8).saturating_add(d.saturating_sub(0x30));
            if nv > 0o377 {
                break;
            }
            v = nv;
            self.i = self.i.saturating_add(1);
            n = n.saturating_add(1);
        }
        v
    }

    /// The character an escape letter stands for (`c` is the char after the backslash, already consumed).
    fn char_escape(&mut self, c: u32, in_class: bool) -> PR<u32> {
        let ch = char::from_u32(c).unwrap_or('\u{FFFD}');
        Ok(match ch {
            'f' => 0x0C,
            'n' => 0x0A,
            'r' => 0x0D,
            't' => 0x09,
            'v' => 0x0B,
            'c' => {
                let l = self.peek().and_then(char::from_u32);
                match l {
                    Some(l) if l.is_ascii_alphabetic() => {
                        self.i = self.i.saturating_add(1);
                        u32::from(l) % 32
                    }
                    Some(l) if in_class && !self.unicode && (l.is_ascii_digit() || l == '_') => {
                        self.i = self.i.saturating_add(1);
                        u32::from(l) % 32
                    }
                    _ if self.unicode => return Err("Invalid Unicode escape".into()),
                    _ => {
                        // Annex B: the backslash stands for itself and the `c` is read again
                        self.i = self.i.saturating_sub(1);
                        0x5C
                    }
                }
            }
            'x' => {
                let (a, b) = (self.peek().and_then(hexv), self.peek_n(1).and_then(hexv));
                match (a, b) {
                    (Some(a), Some(b)) => {
                        self.i = self.i.saturating_add(2);
                        a.saturating_mul(16).saturating_add(b)
                    }
                    _ if self.unicode => return Err("Invalid escape".into()),
                    _ => c,
                }
            }
            'u' => match self.unicode_escape()? {
                Some(v) => v,
                None => c,
            },
            '0' => 0,
            _ => {
                if self.unicode {
                    if "^$\\.*+?()[]{}|/".contains(ch) || (in_class && ch == '-') {
                        c
                    } else {
                        return Err("Invalid escape".into());
                    }
                } else {
                    c
                }
            }
        })
    }

    /// After `\u`: `XXXX`, a surrogate pair `XXXX\uXXXX` (unicode), or `{X…}` (unicode). None = not an escape (non-unicode: `u`).
    fn unicode_escape(&mut self) -> PR<Option<u32>> {
        let hex4 = |s: &Parser, at: usize| -> Option<u32> {
            let mut v = 0u32;
            for k in 0..4 {
                v = v.saturating_mul(16).saturating_add(s.p.get(at.saturating_add(k)).copied().and_then(hexv)?);
            }
            Some(v)
        };
        if self.unicode && self.is('{') {
            let mut j = self.i.saturating_add(1);
            let mut v = 0u32;
            let mut any = false;
            while let Some(d) = self.p.get(j).copied().and_then(hexv) {
                v = v.saturating_mul(16).saturating_add(d);
                any = true;
                j = j.saturating_add(1);
                if v > 0x10FFFF {
                    return Err("Invalid Unicode escape".into());
                }
            }
            if !any || self.p.get(j) != Some(&u32::from('}')) {
                return Err("Invalid Unicode escape".into());
            }
            self.i = j.saturating_add(1);
            return Ok(Some(v));
        }
        match hex4(self, self.i) {
            Some(hi) => {
                self.i = self.i.saturating_add(4);
                if self.unicode
                    && (0xD800..0xDC00).contains(&hi)
                    && self.p.get(self.i) == Some(&u32::from('\\'))
                    && self.p.get(self.i.saturating_add(1)) == Some(&u32::from('u'))
                    && let Some(lo) = hex4(self, self.i.saturating_add(2))
                    && (0xDC00..0xE000).contains(&lo)
                {
                    self.i = self.i.saturating_add(6);
                    return Ok(Some(
                        0x10000u32
                            .saturating_add((hi.saturating_sub(0xD800)).saturating_mul(0x400))
                            .saturating_add(lo.saturating_sub(0xDC00)),
                    ));
                }
                Ok(Some(hi))
            }
            None if self.unicode => Err("Invalid Unicode escape".into()),
            None => Ok(None),
        }
    }

    fn class(&mut self) -> PR<Node> {
        let mut cls = Class { negate: self.eat('^'), ..Class::default() };
        loop {
            let Some(c) = self.peek() else { return Err("Unterminated character class".into()) };
            if c == u32::from(']') {
                self.i = self.i.saturating_add(1);
                break;
            }
            let a = self.class_atom()?;
            if self.is('-') && self.peek_n(1).is_some_and(|n| n != u32::from(']')) {
                // a possible range
                let save = self.i;
                self.i = self.i.saturating_add(1);
                let b = self.class_atom()?;
                match (&a, &b) {
                    (ClassAtom::Ch(x), ClassAtom::Ch(y)) => {
                        if x > y {
                            return Err("Range out of order in character class".into());
                        }
                        cls.ranges.push((*x, *y));
                        continue;
                    }
                    _ if self.unicode => return Err("Invalid character class".into()),
                    _ => {
                        // Annex B: a class escape on either side: both ends and the '-' are members
                        self.i = save;
                    }
                }
            }
            match a {
                ClassAtom::Ch(x) => cls.ranges.push((x, x)),
                ClassAtom::Esc(k, neg) => cls.escapes.push((k, neg)),
            }
        }
        Ok(self.add_class(cls))
    }

    fn class_atom(&mut self) -> PR<ClassAtom> {
        let Some(c) = self.bump() else { return Err("Unterminated character class".into()) };
        if c != u32::from('\\') {
            return Ok(ClassAtom::Ch(c));
        }
        let Some(e) = self.bump() else { return Err("\\ at end of pattern".into()) };
        let ch = char::from_u32(e).unwrap_or('\u{FFFD}');
        Ok(match ch {
            'd' | 'w' | 's' | 'D' | 'W' | 'S' => ClassAtom::Esc(ch.to_ascii_lowercase(), ch.is_ascii_uppercase()),
            'p' | 'P' if self.unicode => return Err("Invalid property name".into()),
            'b' => ClassAtom::Ch(0x08),
            '-' if self.unicode => ClassAtom::Ch(e),
            'B' if self.unicode => return Err("Invalid escape".into()),
            '0'..='7' if !self.unicode || (ch == '0' && !self.peek().is_some_and(is_digit)) => {
                if ch == '0' && !self.peek().is_some_and(is_digit) {
                    ClassAtom::Ch(0)
                } else {
                    self.i = self.i.saturating_sub(1);
                    ClassAtom::Ch(self.legacy_octal())
                }
            }
            '1'..='9' if self.unicode => return Err("Invalid class escape".into()),
            'k' if self.unicode || !self.names.is_empty() => return Err("Invalid escape".into()),
            _ => ClassAtom::Ch(self.char_escape(e, true)?),
        })
    }
}

enum ClassAtom {
    Ch(u32),
    Esc(char, bool),
}

fn valid_name(n: &str) -> bool {
    let mut it = n.chars();
    let ok0 = it.next().is_some_and(|c| c == '$' || c == '_' || c.is_alphabetic());
    ok0 && it.all(|c| c == '$' || c == '_' || c.is_alphanumeric() || c == '\u{200C}' || c == '\u{200D}')
}

// ------------------------------------------------------------------------------------------------ program

#[derive(Clone, Debug)]
enum Inst {
    Char {
        c: u32,
        canon: u32,
        back: bool,
    },
    Any {
        back: bool,
    },
    Class {
        idx: usize,
        back: bool,
    },
    Bol,
    Eol,
    WordB(bool),
    Save(usize),
    Split(usize, usize),
    Jmp(usize),
    /// forget the captures of groups from..=to
    Clear(usize, usize),
    RegSet(usize),
    EmptyCheck(usize),
    Backref {
        ns: Vec<usize>,
        back: bool,
    },
    /// a lookaround whose sub-program follows; the main program goes on at `end`
    Look {
        neg: bool,
        end: usize,
    },
    LookEnd,
    Match,
}

struct Compiler<'a> {
    out: Vec<Inst>,
    regs: usize,
    icase: bool,
    unicode: bool,
    classes: &'a [Class],
}

fn group_range(n: &Node) -> Option<(usize, usize)> {
    fn walk(n: &Node, lo: &mut usize, hi: &mut usize) {
        match n {
            Node::Group(i, b) => {
                *lo = (*lo).min(*i);
                *hi = (*hi).max(*i);
                walk(b, lo, hi);
            }
            Node::Seq(v) | Node::Alt(v) => v.iter().for_each(|x| walk(x, lo, hi)),
            Node::Rep { node, .. } | Node::Look { node, .. } => walk(node, lo, hi),
            _ => {}
        }
    }
    let (mut lo, mut hi) = (usize::MAX, 0usize);
    walk(n, &mut lo, &mut hi);
    if lo == usize::MAX { None } else { Some((lo, hi)) }
}

impl Compiler<'_> {
    fn emit(&mut self, i: Inst) -> Result<usize, ReError> {
        if self.out.len() >= MAX_PROG {
            return Err(ReError::TooLarge);
        }
        self.out.push(i);
        Ok(self.out.len().saturating_sub(1))
    }
    fn here(&self) -> usize {
        self.out.len()
    }
    fn patch(&mut self, at: usize, to: usize) {
        if let Some(i) = self.out.get_mut(at) {
            match i {
                Inst::Split(a, b) => {
                    if *a == usize::MAX {
                        *a = to;
                    }
                    if *b == usize::MAX {
                        *b = to;
                    }
                }
                Inst::Jmp(t) => *t = to,
                Inst::Look { end, .. } => *end = to,
                _ => {}
            }
        }
    }

    fn node(&mut self, n: &Node, back: bool) -> Result<(), ReError> {
        match n {
            Node::Empty => {}
            Node::Char(c) => {
                let canon = if self.icase { canon(*c, self.unicode) } else { *c };
                self.emit(Inst::Char { c: *c, canon, back })?;
            }
            Node::Any => {
                self.emit(Inst::Any { back })?;
            }
            Node::Class(i) => {
                self.emit(Inst::Class { idx: *i, back })?;
            }
            Node::Seq(v) => {
                if back {
                    for x in v.iter().rev() {
                        self.node(x, back)?;
                    }
                } else {
                    for x in v {
                        self.node(x, back)?;
                    }
                }
            }
            Node::Alt(v) => {
                let mut jumps = Vec::new();
                for (k, x) in v.iter().enumerate() {
                    if k.saturating_add(1) < v.len() {
                        let split = self.emit(Inst::Split(self.here().saturating_add(1), usize::MAX))?;
                        self.node(x, back)?;
                        jumps.push(self.emit(Inst::Jmp(usize::MAX))?);
                        let next = self.here();
                        self.patch(split, next);
                    } else {
                        self.node(x, back)?;
                    }
                }
                let end = self.here();
                for j in jumps {
                    self.patch(j, end);
                }
            }
            Node::Group(i, b) => {
                let (first, second) = if back {
                    (i.saturating_mul(2).saturating_add(1), i.saturating_mul(2))
                } else {
                    (i.saturating_mul(2), i.saturating_mul(2).saturating_add(1))
                };
                self.emit(Inst::Save(first))?;
                self.node(b, back)?;
                self.emit(Inst::Save(second))?;
            }
            Node::Bol => {
                self.emit(Inst::Bol)?;
            }
            Node::Eol => {
                self.emit(Inst::Eol)?;
            }
            Node::WordB(w) => {
                self.emit(Inst::WordB(*w))?;
            }
            Node::Backref(ns) => {
                self.emit(Inst::Backref { ns: ns.clone(), back })?;
            }
            Node::Look { behind, neg, node } => {
                let at = self.emit(Inst::Look { neg: *neg, end: usize::MAX })?;
                self.node(node, *behind)?;
                self.emit(Inst::LookEnd)?;
                let end = self.here();
                self.patch(at, end);
            }
            Node::Rep { node, min, max, greedy } => self.rep(node, *min, *max, *greedy, back)?,
        }
        Ok(())
    }

    fn iteration(&mut self, node: &Node, back: bool, reg: Option<usize>) -> Result<(), ReError> {
        if let Some(r) = reg {
            self.emit(Inst::RegSet(r))?;
        }
        if let Some((lo, hi)) = group_range(node) {
            self.emit(Inst::Clear(lo, hi))?;
        }
        self.node(node, back)?;
        if let Some(r) = reg {
            self.emit(Inst::EmptyCheck(r))?;
        }
        Ok(())
    }

    fn rep(&mut self, node: &Node, min: u32, max: Option<u32>, greedy: bool, back: bool) -> Result<(), ReError> {
        if matches!(max, Some(0)) {
            return Ok(());
        }
        for _ in 0..min {
            self.iteration(node, back, None)?;
        }
        let split = |c: &mut Compiler<'_>, skip_to_end: bool| -> Result<usize, ReError> {
            let body = c.here().saturating_add(1);
            // Split(a, b): try a first
            let _ = skip_to_end;
            if greedy { c.emit(Inst::Split(body, usize::MAX)) } else { c.emit(Inst::Split(usize::MAX, body)) }
        };
        match max {
            None => {
                let top = self.here();
                let sp = split(self, true)?;
                let r = self.regs;
                self.regs = self.regs.saturating_add(1);
                self.iteration(node, back, Some(r))?;
                self.emit(Inst::Jmp(top))?;
                let end = self.here();
                self.patch(sp, end);
            }
            Some(m) => {
                let extra = m.saturating_sub(min);
                let mut splits = Vec::new();
                for _ in 0..extra {
                    let sp = split(self, true)?;
                    splits.push(sp);
                    let r = self.regs;
                    self.regs = self.regs.saturating_add(1);
                    self.iteration(node, back, Some(r))?;
                }
                let end = self.here();
                for sp in splits {
                    self.patch(sp, end);
                }
            }
        }
        Ok(())
    }
}

// ------------------------------------------------------------------------------------------------ the regular expression

/// One match: `caps[0]` is the whole match; a group that did not take part is `None`. Positions are UTF-16 units.
#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub index: usize,
    pub end: usize,
    pub caps: Vec<Option<(usize, usize)>>,
}

/// A compiled `RegExp` (with its `lastIndex`).
#[derive(Debug)]
pub struct JsRegExp {
    pub source: String,
    pub flags: String,
    pub global: bool,
    pub ignore_case: bool,
    pub multiline: bool,
    pub dot_all: bool,
    pub unicode: bool,
    pub sticky: bool,
    /// the `lastIndex` property
    pub last_index: Cell<usize>,
    /// steps one `exec` may take
    pub step_limit: u64,
    names: Vec<(String, usize)>,
    ngroups: usize,
    classes: Vec<Class>,
    prog: Vec<Inst>,
    nregs: usize,
}

enum Fr {
    Br(usize, usize),
    Cap(usize, usize),
    Reg(usize, usize),
}

struct Vm<'a> {
    re: &'a JsRegExp,
    input: &'a [u16],
    caps: Vec<usize>,
    regs: Vec<usize>,
    steps: u64,
}

impl JsRegExp {
    /// `new RegExp(source, flags)`.
    pub fn new(source: &str, flags: &str) -> Result<JsRegExp, ReError> {
        let bad_flags = || ReError::Syntax(format!("Invalid flags supplied to RegExp constructor '{flags}'"));
        let mut seen = String::new();
        for f in flags.chars() {
            if !"dgimsuvy".contains(f) || seen.contains(f) || f == 'v' {
                return Err(bad_flags());
            }
            seen.push(f);
        }
        let has = |c: char| flags.contains(c);
        let unicode = has('u');
        let units: Vec<u16> = source.encode_utf16().collect();
        let p: Vec<u32> = if unicode {
            char::decode_utf16(units.iter().copied()).map(|r| r.map_or_else(|e| u32::from(e.unpaired_surrogate()), u32::from)).collect()
        } else {
            units.iter().map(|u| u32::from(*u)).collect()
        };
        let canon_flags: String = "dgimsuvy".chars().filter(|c| flags.contains(*c)).collect();
        let syntax = |m: &str| ReError::Syntax(format!("Invalid regular expression: /{source}/{canon_flags}: {m}"));
        let mut ps = Parser {
            p,
            i: 0,
            unicode,
            total_groups: 0,
            names: Vec::new(),
            next_group: 0,
            classes: Vec::new(),
            nest: 0,
            path: Vec::new(),
            disjunctions: 0,
            group_paths: Vec::new(),
        };
        ps.prescan().map_err(|m| syntax(&m))?;
        let root = ps.disjunction().map_err(|m| if m == "Regular expression too large" { ReError::TooLarge } else { syntax(&m) })?;
        if ps.i < ps.p.len() {
            return Err(syntax("Unmatched ')'"));
        }
        let ngroups = ps.total_groups;
        let mut c = Compiler { out: Vec::new(), regs: 0, icase: has('i'), unicode, classes: &ps.classes };
        c.emit(Inst::Save(0))?;
        c.node(&root, false)?;
        c.emit(Inst::Save(1))?;
        c.emit(Inst::Match)?;
        let (prog, nregs) = (c.out, c.regs);
        let _ = c.classes;
        Ok(JsRegExp {
            source: source.to_string(),
            flags: flags.to_string(),
            global: has('g'),
            ignore_case: has('i'),
            multiline: has('m'),
            dot_all: has('s'),
            unicode,
            sticky: has('y'),
            last_index: Cell::new(0),
            step_limit: DEFAULT_STEP_LIMIT,
            names: ps.names,
            ngroups,
            classes: ps.classes,
            prog,
            nregs,
        })
    }

    /// The number of capture groups.
    pub fn group_count(&self) -> usize {
        self.ngroups
    }
    /// Group names with their numbers.
    pub fn group_names(&self) -> &[(String, usize)] {
        &self.names
    }

    /// Search `input` from `start` (a sticky expression only tries `start`): the first match, as `RegExpBuiltinExec`
    /// finds it without touching `lastIndex`.
    pub fn find_at(&self, input: &[u16], start: usize) -> Result<Option<Match>, ReError> {
        let mut vm = Vm {
            re: self,
            input,
            caps: vec![UNDEF; self.ngroups.saturating_add(1).saturating_mul(2)],
            regs: vec![UNDEF; self.nregs],
            steps: 0,
        };
        let mut s = start;
        loop {
            if s > input.len() {
                return Ok(None);
            }
            for c in vm.caps.iter_mut() {
                *c = UNDEF;
            }
            if let Some(end) = vm.run(0, s, 0)?.map(|r| r.0) {
                let mut caps = Vec::with_capacity(self.ngroups.saturating_add(1));
                for g in 0..=self.ngroups {
                    let (a, b) = (
                        vm.caps.get(g.saturating_mul(2)).copied().unwrap_or(UNDEF),
                        vm.caps.get(g.saturating_mul(2).saturating_add(1)).copied().unwrap_or(UNDEF),
                    );
                    caps.push(if a == UNDEF || b == UNDEF { None } else { Some((a.min(b), a.max(b))) });
                }
                let _ = end;
                let (index, e) = caps.first().copied().flatten().unwrap_or((s, end));
                return Ok(Some(Match { index, end: e, caps }));
            }
            if self.sticky {
                return Ok(None);
            }
            s = s.saturating_add(1);
            if self.unicode
                && input.get(s.saturating_sub(1)).is_some_and(|u| (0xD800..0xDC00).contains(u))
                && input.get(s).is_some_and(|u| (0xDC00..0xE000).contains(u))
            {
                s = s.saturating_add(1);
            }
        }
    }

    /// `re.exec(input)` with the `lastIndex` rules (global / sticky read it and write it).
    pub fn exec(&self, input: &[u16]) -> Result<Option<Match>, ReError> {
        let gs = self.global || self.sticky;
        let li = if gs { self.last_index.get() } else { 0 };
        if li > input.len() {
            if gs {
                self.last_index.set(0);
            }
            return Ok(None);
        }
        match self.find_at(input, li)? {
            Some(m) => {
                if gs {
                    self.last_index.set(m.end);
                }
                Ok(Some(m))
            }
            None => {
                if gs {
                    self.last_index.set(0);
                }
                Ok(None)
            }
        }
    }

    /// `re.test(input)` (moves `lastIndex` of a global or sticky expression, as the JS does).
    pub fn test(&self, input: &[u16]) -> Result<bool, ReError> {
        Ok(self.exec(input)?.is_some())
    }

    /// `re.test(text)` for a Rust string.
    pub fn test_str(&self, text: &str) -> Result<bool, ReError> {
        let u: Vec<u16> = text.encode_utf16().collect();
        self.test(&u)
    }
}

impl Vm<'_> {
    fn read(&self, pos: usize, back: bool) -> Option<(u32, usize)> {
        let unit = |i: usize| self.input.get(i).map(|u| u32::from(*u));
        if back {
            let i = pos.checked_sub(1)?;
            let u = unit(i)?;
            if self.re.unicode
                && (0xDC00..0xE000).contains(&u)
                && let Some(h) = i.checked_sub(1).and_then(unit).filter(|h| (0xD800..0xDC00).contains(h))
            {
                return Some((
                    0x10000u32.saturating_add(h.saturating_sub(0xD800).saturating_mul(0x400)).saturating_add(u.saturating_sub(0xDC00)),
                    i.saturating_sub(1),
                ));
            }
            Some((u, i))
        } else {
            let u = unit(pos)?;
            if self.re.unicode
                && (0xD800..0xDC00).contains(&u)
                && let Some(l) = unit(pos.saturating_add(1)).filter(|l| (0xDC00..0xE000).contains(l))
            {
                return Some((
                    0x10000u32.saturating_add(u.saturating_sub(0xD800).saturating_mul(0x400)).saturating_add(l.saturating_sub(0xDC00)),
                    pos.saturating_add(2),
                ));
            }
            Some((u, pos.saturating_add(1)))
        }
    }

    fn word_at(&self, pos: usize) -> bool {
        self.input.get(pos).is_some_and(|u| {
            let c = u32::from(*u);
            esc_has('w', c, self.re.unicode && self.re.ignore_case)
        })
    }

    /// Run the program from `pc` at `pos`: the position where it reached `Match` / `LookEnd`, with the capture and
    /// register undo frames left on the stack (for a lookaround to hand to its caller).
    fn run(&mut self, pc0: usize, pos0: usize, depth: usize) -> Result<Option<(usize, Vec<Fr>)>, ReError> {
        let re = self.re;
        let mut stack: Vec<Fr> = Vec::new();
        let (mut pc, mut pos) = (pc0, pos0);
        loop {
            self.steps = self.steps.saturating_add(1);
            if self.steps > re.step_limit || stack.len() > MAX_FRAMES || depth > MAX_NEST {
                return Err(ReError::Limit);
            }
            let mut ok = true;
            match re.prog.get(pc) {
                None => ok = false,
                Some(Inst::Char { c, canon: k, back }) => match self.read(pos, *back) {
                    Some((x, np)) if x == *c || (re.ignore_case && canon(x, re.unicode) == *k) => {
                        pos = np;
                        pc = pc.saturating_add(1);
                    }
                    _ => ok = false,
                },
                Some(Inst::Any { back }) => match self.read(pos, *back) {
                    Some((x, np)) if re.dot_all || !is_line_term(x) => {
                        pos = np;
                        pc = pc.saturating_add(1);
                    }
                    _ => ok = false,
                },
                Some(Inst::Class { idx, back }) => match (self.read(pos, *back), re.classes.get(*idx)) {
                    (Some((x, np)), Some(cls)) if cls.matches(x, re.ignore_case, re.unicode) => {
                        pos = np;
                        pc = pc.saturating_add(1);
                    }
                    _ => ok = false,
                },
                Some(Inst::Bol) => {
                    let prev = pos.checked_sub(1).and_then(|p| self.input.get(p)).map(|u| u32::from(*u));
                    if pos == 0 || (re.multiline && prev.is_some_and(is_line_term)) {
                        pc = pc.saturating_add(1);
                    } else {
                        ok = false;
                    }
                }
                Some(Inst::Eol) => {
                    let cur = self.input.get(pos).map(|u| u32::from(*u));
                    if pos == self.input.len() || (re.multiline && cur.is_some_and(is_line_term)) {
                        pc = pc.saturating_add(1);
                    } else {
                        ok = false;
                    }
                }
                Some(Inst::WordB(want)) => {
                    let a = pos.checked_sub(1).is_some_and(|p| self.word_at(p));
                    let b = self.word_at(pos);
                    if (a != b) == *want {
                        pc = pc.saturating_add(1);
                    } else {
                        ok = false;
                    }
                }
                Some(Inst::Save(n)) => {
                    let old = self.caps.get(*n).copied().unwrap_or(UNDEF);
                    if let Some(slot) = self.caps.get_mut(*n) {
                        *slot = pos;
                    }
                    stack.push(Fr::Cap(*n, old));
                    pc = pc.saturating_add(1);
                }
                Some(Inst::Split(a, b)) => {
                    stack.push(Fr::Br(*b, pos));
                    pc = *a;
                }
                Some(Inst::Jmp(t)) => pc = *t,
                Some(Inst::Clear(lo, hi)) => {
                    for g in *lo..=*hi {
                        for k in [g.saturating_mul(2), g.saturating_mul(2).saturating_add(1)] {
                            let old = self.caps.get(k).copied().unwrap_or(UNDEF);
                            if old != UNDEF {
                                if let Some(slot) = self.caps.get_mut(k) {
                                    *slot = UNDEF;
                                }
                                stack.push(Fr::Cap(k, old));
                            }
                        }
                    }
                    pc = pc.saturating_add(1);
                }
                Some(Inst::RegSet(r)) => {
                    let old = self.regs.get(*r).copied().unwrap_or(UNDEF);
                    if let Some(slot) = self.regs.get_mut(*r) {
                        *slot = pos;
                    }
                    stack.push(Fr::Reg(*r, old));
                    pc = pc.saturating_add(1);
                }
                Some(Inst::EmptyCheck(r)) => {
                    if self.regs.get(*r).copied() == Some(pos) {
                        ok = false;
                    } else {
                        pc = pc.saturating_add(1);
                    }
                }
                Some(Inst::Backref { ns, back }) => {
                    let cap = |n: usize| {
                        (
                            self.caps.get(n.saturating_mul(2)).copied().unwrap_or(UNDEF),
                            self.caps.get(n.saturating_mul(2).saturating_add(1)).copied().unwrap_or(UNDEF),
                        )
                    };
                    let (a, b) = ns.iter().map(|n| cap(*n)).find(|(a, b)| *a != UNDEF && *b != UNDEF).unwrap_or((UNDEF, UNDEF));
                    if a == UNDEF || b == UNDEF {
                        pc = pc.saturating_add(1);
                    } else {
                        let (lo, hi) = (a.min(b), a.max(b));
                        let len = hi.saturating_sub(lo);
                        let same = |x: u16, y: u16| {
                            x == y || (re.ignore_case && canon(u32::from(x), re.unicode) == canon(u32::from(y), re.unicode))
                        };
                        let (start, end) = if *back { (pos.checked_sub(len), pos) } else { (Some(pos), pos.saturating_add(len)) };
                        match start {
                            Some(st) if end <= self.input.len() => {
                                let want = self.input.get(lo..hi).unwrap_or(&[]);
                                let have = self.input.get(st..st.saturating_add(len)).unwrap_or(&[]);
                                if want.len() == len && have.len() == len && want.iter().zip(have).all(|(x, y)| same(*x, *y)) {
                                    pos = if *back { st } else { end };
                                    pc = pc.saturating_add(1);
                                } else {
                                    ok = false;
                                }
                            }
                            _ => ok = false,
                        }
                    }
                }
                Some(Inst::Look { neg, end }) => {
                    let sub = self.run(pc.saturating_add(1), pos, depth.saturating_add(1))?;
                    match (sub, *neg) {
                        (Some((_, mut undo)), true) => {
                            // the lookaround matched: undo what it set, then fail
                            while let Some(f) = undo.pop() {
                                match f {
                                    Fr::Cap(i, old) => {
                                        if let Some(s) = self.caps.get_mut(i) {
                                            *s = old;
                                        }
                                    }
                                    Fr::Reg(i, old) => {
                                        if let Some(s) = self.regs.get_mut(i) {
                                            *s = old;
                                        }
                                    }
                                    Fr::Br(..) => {}
                                }
                            }
                            ok = false;
                        }
                        (None, true) => pc = *end,
                        (Some((_, undo)), false) => {
                            stack.extend(undo);
                            pc = *end;
                        }
                        (None, false) => ok = false,
                    }
                }
                Some(Inst::LookEnd) | Some(Inst::Match) => {
                    let undo: Vec<Fr> = stack.into_iter().filter(|f| !matches!(f, Fr::Br(..))).collect();
                    return Ok(Some((pos, undo)));
                }
            }
            if !ok {
                loop {
                    self.steps = self.steps.saturating_add(1);
                    if self.steps > re.step_limit {
                        return Err(ReError::Limit);
                    }
                    match stack.pop() {
                        None => return Ok(None),
                        Some(Fr::Cap(i, old)) => {
                            if let Some(s) = self.caps.get_mut(i) {
                                *s = old;
                            }
                        }
                        Some(Fr::Reg(i, old)) => {
                            if let Some(s) = self.regs.get_mut(i) {
                                *s = old;
                            }
                        }
                        Some(Fr::Br(p, q)) => {
                            pc = p;
                            pos = q;
                            break;
                        }
                    }
                }
            }
        }
    }
}
