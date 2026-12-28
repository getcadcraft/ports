//! report/bidi.js (the copy cadcraft 0.17.0 ships): the right-to-left helpers drawing text uses (bidi-text.js stands on them). The
//! Arabic joiner (`shape_arabic`) and the implicit rules of the Unicode Bidirectional Algorithm (UAX #9: W1-W7, N0 for the common
//! brackets, N1-N2, I1-I2, L1-L2, L4 mirroring), as the JS file writes them:
//!   [`first_strong`], [`bidi_levels`], [`visual_line`], [`shape_arabic`], [`reorder_by_level`], [`joins_across`], [`bidi_class`].
//! The stored string never changes: these only say how to draw it. Explicit direction controls (embeddings, overrides, isolates)
//! are dropped, not obeyed. `bidiLine` (the report PDF's line algorithm) is not used by cadcraft and is not ported here.
//! The Unicode categories the JS reads through `\p{..}` come from [`crate::ucat`].

use crate::ix::{at, put, sl};
use crate::ucat;
use std::collections::HashMap;
use std::sync::OnceLock;

pub fn is_rtl_code(c: u32) -> bool {
    (0x0590..=0x08FF).contains(&c) || (0xFB1D..=0xFDFF).contains(&c) || (0xFE70..=0xFEFF).contains(&c)
}
pub fn has_rtl(s: &str) -> bool {
    s.chars().any(|c| is_rtl_code(u32::from(c)))
}

// letter -> [isolated, final, initial, medial]; two forms = joins only to the letter before it
fn forms() -> &'static HashMap<u32, Vec<u32>> {
    static F: OnceLock<HashMap<u32, Vec<u32>>> = OnceLock::new();
    F.get_or_init(|| {
        let mut m: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut at = 0xFE80u32;
        #[rustfmt::skip]
        let first: [(u32, u32); 36] = [(0x621, 1), (0x622, 2), (0x623, 2), (0x624, 2), (0x625, 2), (0x626, 4), (0x627, 2), (0x628, 4), (0x629, 2), (0x62A, 4), (0x62B, 4), (0x62C, 4), (0x62D, 4), (0x62E, 4), (0x62F, 2), (0x630, 2), (0x631, 2), (0x632, 2), (0x633, 4), (0x634, 4), (0x635, 4), (0x636, 4), (0x637, 4), (0x638, 4), (0x639, 4), (0x63A, 4), (0x641, 4), (0x642, 4), (0x643, 4), (0x644, 4), (0x645, 4), (0x646, 4), (0x647, 4), (0x648, 2), (0x649, 2), (0x64A, 4)];
        for (cp, n) in first {
            m.insert(cp, (0..n).map(|i| at + i).collect());
            at += n;
        }
        #[rustfmt::skip]
        let more: &[(u32, u32, u32)] = &[
            (0x67E, 0xFB56, 4), (0x686, 0xFB7A, 4), (0x698, 0xFB8A, 2), (0x6A4, 0xFB6A, 4), (0x6A9, 0xFB8E, 4), (0x6AF, 0xFB92, 4), (0x6CC, 0xFBFC, 4),
            (0x671, 0xFB50, 2), (0x679, 0xFB66, 4), (0x67A, 0xFB5E, 4), (0x67B, 0xFB52, 4), (0x67F, 0xFB62, 4), (0x680, 0xFB5A, 4), (0x683, 0xFB76, 4), (0x684, 0xFB72, 4),
            (0x687, 0xFB7E, 4), (0x688, 0xFB88, 2), (0x68C, 0xFB84, 2), (0x68D, 0xFB82, 2), (0x68E, 0xFB86, 2), (0x691, 0xFB8C, 2), (0x6A6, 0xFB6E, 4), (0x6AD, 0xFBD3, 4), (0x6B1, 0xFB9A, 4),
            (0x6B3, 0xFB96, 4), (0x6BA, 0xFB9E, 2), (0x6BB, 0xFBA0, 4), (0x6BE, 0xFBAA, 4), (0x6C0, 0xFBA4, 2), (0x6C1, 0xFBA6, 4), (0x6C5, 0xFBE0, 2), (0x6C6, 0xFBD9, 2), (0x6C7, 0xFBD7, 2),
            (0x6C8, 0xFBDB, 2), (0x6C9, 0xFBE2, 2), (0x6CB, 0xFBDE, 2), (0x6D0, 0xFBE4, 4), (0x6D2, 0xFBAE, 2), (0x6D3, 0xFBB0, 2),
        ];
        for &(cp, f, n) in more {
            m.insert(cp, (0..n).map(|i| f + i).collect());
        }
        m
    })
}
fn nearest(c: u32) -> Option<u32> {
    Some(match c {
        0x6C1 => 0x647,
        0x6C0 => 0x629,
        0x6C3 => 0x629,
        0x6D2 => 0x6CC,
        0x6D3 => 0x626,
        0x6BA => 0x646,
        0x6BE => 0x647,
        0x6D5 => 0x647,
        0x6D4 => 0x2D,
        _ => return None,
    })
}
fn joiner(c: u32) -> bool {
    c == 0x640 || c == 0x200D
}
const LAM: u32 = 0x644;
fn lam_alef(c: u32) -> Option<u32> {
    Some(match c {
        0x622 => 0xFEF5,
        0x623 => 0xFEF7,
        0x625 => 0xFEF9,
        0x627 => 0xFEFB,
        _ => return None,
    })
}
fn is_mark_ar(c: u32) -> bool {
    (0x64B..=0x65F).contains(&c)
        || c == 0x670
        || (0x610..=0x61A).contains(&c)
        || (0x6D6..=0x6DC).contains(&c)
        || (0x6DF..=0x6E4).contains(&c)
        || c == 0x6E7
        || c == 0x6E8
        || (0x6EA..=0x6ED).contains(&c)
        || ((0x8D3..=0x8FF).contains(&c) && c != 0x8E2)
}
fn nforms(c: u32) -> usize {
    forms().get(&c).map_or(0, Vec::len)
}
fn joins_next(c: u32) -> bool {
    joiner(c) || nforms(c) == 4
}
fn joins_prev(c: u32) -> bool {
    joiner(c) || nforms(c) >= 2
}
/// Do two letters join when the first is followed by the second (marks between them aside)?
pub fn joins_across(a: u32, b: u32) -> bool {
    joins_next(a) && joins_prev(b)
}

/// `shapeArabic(s, o)`: Arabic letters -> their joined presentation forms (and lam-alef ligatures), still in reading order.
/// `has(codePoint)`: false when the font has no such glyph; `before` / `after`: the text around `s` on its line, read for joining only.
pub fn shape_arabic(s: &str, has: Option<&dyn Fn(u32) -> bool>, before: &str, after: &str) -> String {
    if !s.chars().any(|c| {
        let c = u32::from(c);
        (0x0621..=0x06FF).contains(&c) || (0x08A0..=0x08FF).contains(&c)
    }) {
        return s.to_string();
    }
    let pre: Vec<u32> = before.chars().map(u32::from).collect();
    let own: Vec<u32> = s.chars().map(u32::from).collect();
    let post: Vec<u32> = after.chars().map(u32::from).collect();
    let (from, to) = (pre.len(), pre.len() + own.len());
    let mut cs = pre;
    cs.extend(own);
    cs.extend(post);
    let mut out: Vec<u32> = Vec::new();
    let near = |i: usize, by: i64| -> i64 {
        let mut j = i as i64 + by;
        while j >= 0 && (j as usize) < cs.len() && is_mark_ar(at(&cs, j as usize)) {
            j += by;
        }
        if j >= 0 && (j as usize) < cs.len() { j } else { -1 }
    };
    let hs = |c: u32| has.is_none_or(|h| h(c));
    let mut i = from;
    while i < to {
        let c = at(&cs, i);
        let Some(f) = forms().get(&c) else {
            let alt = nearest(c);
            out.push(match alt {
                Some(a) if has.is_some_and(|h| !h(c)) && hs(a) => a,
                _ => c,
            });
            i += 1;
            continue;
        };
        let (p, n) = (near(i, -1), near(i, 1));
        let from_prev = p >= 0 && joins_next(at(&cs, p as usize)) && joins_prev(c);
        if c == LAM
            && n >= 0
            && (n as usize) < to
            && let Some(la) = lam_alef(at(&cs, n as usize))
        {
            let g = la + u32::from(from_prev);
            if hs(g) {
                out.push(g);
                for k in i + 1..n as usize {
                    out.push(at(&cs, k));
                }
                i = n as usize + 1;
                continue;
            }
        }
        let to_next = n >= 0 && joins_next(c) && joins_prev(at(&cs, n as usize));
        let pick = |ff: &[u32]| -> u32 {
            let form = if from_prev {
                if to_next && ff.len() == 4 { 3 } else { 1 }
            } else if to_next && ff.len() == 4 {
                2
            } else {
                0
            };
            ff.get(form).or_else(|| ff.first()).copied().unwrap_or(c)
        };
        let mut g = pick(f);
        if let Some(h) = has.filter(|h| !h(g)) {
            let alt = nearest(c);
            let af = alt.and_then(|a| forms().get(&a));
            let cand = af.map(|af| if f.len() == 2 { pick(sl(af, 0, 2.min(af.len()))) } else { pick(af) });
            g = match cand {
                Some(x) if h(x) => x,
                _ if h(c) => c,
                _ => match alt {
                    Some(a) if h(a) => a,
                    _ => c,
                },
            };
        }
        out.push(g);
        i += 1;
    }
    out.iter().filter_map(|c| char::from_u32(*c)).collect()
}

fn mirror(c: char) -> Option<char> {
    Some(match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        '‹' => '›',
        '›' => '‹',
        '≤' => '≥',
        '≥' => '≤',
        _ => return None,
    })
}

/// The bidirectional classes the implicit rules use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bc {
    L,
    R,
    AL,
    EN,
    ES,
    ET,
    AN,
    CS,
    NSM,
    BN,
    B,
    S,
    WS,
    #[default]
    ON,
}
impl Bc {
    pub fn name(self) -> &'static str {
        match self {
            Bc::L => "L",
            Bc::R => "R",
            Bc::AL => "AL",
            Bc::EN => "EN",
            Bc::ES => "ES",
            Bc::ET => "ET",
            Bc::AN => "AN",
            Bc::CS => "CS",
            Bc::NSM => "NSM",
            Bc::BN => "BN",
            Bc::B => "B",
            Bc::S => "S",
            Bc::WS => "WS",
            Bc::ON => "ON",
        }
    }
}

/// The bidirectional class of a code point: L R AL EN ES ET AN CS NSM BN B S WS ON.
pub fn bidi_class(c: u32) -> Bc {
    let r = |a: u32, b: u32| (a..=b).contains(&c);
    if c < 0x80 {
        if r(0x30, 0x39) {
            return Bc::EN;
        }
        if r(0x41, 0x5A) || r(0x61, 0x7A) {
            return Bc::L;
        }
        if c == 0x20 || c == 0x0C {
            return Bc::WS;
        }
        if c == 0x09 || c == 0x0B || c == 0x1F {
            return Bc::S;
        }
        if c == 0x0A || c == 0x0D || r(0x1C, 0x1E) {
            return Bc::B;
        }
        if c == 0x2B || c == 0x2D {
            return Bc::ES;
        }
        if c == 0x23 || c == 0x24 || c == 0x25 {
            return Bc::ET;
        }
        if c == 0x2C || c == 0x2E || c == 0x2F || c == 0x3A {
            return Bc::CS;
        }
        return if c < 0x20 || c == 0x7F { Bc::BN } else { Bc::ON };
    }
    if c == 0x200E {
        return Bc::L;
    }
    if c == 0x200F {
        return Bc::R;
    }
    if c == 0x061C {
        return Bc::AL;
    }
    if r(0x200B, 0x200D) || r(0x202A, 0x202E) || r(0x2060, 0x2069) || c == 0xFEFF || c == 0xAD {
        return Bc::BN;
    }
    if r(0x0590, 0x05FF) {
        return if r(0x0591, 0x05BD) || c == 0x05BF || c == 0x05C1 || c == 0x05C2 || c == 0x05C4 || c == 0x05C5 || c == 0x05C7 {
            Bc::NSM
        } else {
            Bc::R
        };
    }
    if r(0x0600, 0x07BF) {
        if c <= 0x0605 || c == 0x06DD || r(0x0660, 0x0669) || c == 0x066B || c == 0x066C {
            return Bc::AN;
        }
        if c == 0x0606 || c == 0x0607 || c == 0x060E || c == 0x060F || c == 0x06DE || c == 0x06E9 {
            return Bc::ON;
        }
        if c == 0x0609 || c == 0x060A || c == 0x066A {
            return Bc::ET;
        }
        if c == 0x060C {
            return Bc::CS;
        }
        if r(0x06F0, 0x06F9) {
            return Bc::EN;
        }
        if r(0x0610, 0x061A)
            || r(0x064B, 0x065F)
            || c == 0x0670
            || r(0x06D6, 0x06DC)
            || r(0x06DF, 0x06E4)
            || c == 0x06E7
            || c == 0x06E8
            || r(0x06EA, 0x06ED)
            || c == 0x0711
            || r(0x0730, 0x074A)
            || r(0x07A6, 0x07B0)
        {
            return Bc::NSM;
        }
        return Bc::AL;
    }
    if r(0x07C0, 0x085F) {
        let nsm = r(0x07EB, 0x07F3) || c == 0x07FD || (r(0x0816, 0x082D) && c != 0x081A && c != 0x0824 && c != 0x0828) || r(0x0859, 0x085B);
        return if nsm { Bc::NSM } else { Bc::R };
    }
    if r(0x0860, 0x08FF) {
        return if c == 0x08E2 {
            Bc::AN
        } else if c >= 0x08D3 || r(0x0898, 0x089F) {
            Bc::NSM
        } else {
            Bc::AL
        };
    }
    if r(0xFB1D, 0xFB4F) {
        return if c == 0xFB1E {
            Bc::NSM
        } else if c == 0xFB29 {
            Bc::ES
        } else {
            Bc::R
        };
    }
    if r(0xFB50, 0xFDFF) {
        return if c == 0xFD3E || c == 0xFD3F { Bc::ON } else { Bc::AL };
    }
    if r(0xFE70, 0xFEFE) {
        return Bc::AL;
    }
    if c == 0xA0 || c == 0x202F || c == 0x2044 {
        return Bc::CS;
    }
    if r(0xA2, 0xA5) || c == 0xB0 || c == 0xB1 || r(0x2030, 0x2034) || r(0x20A0, 0x20CF) || c == 0x2213 {
        return Bc::ET;
    }
    if c == 0xB2 || c == 0xB3 || c == 0xB9 || c == 0x2070 || r(0x2074, 0x2079) || r(0x2080, 0x2089) || r(0xFF10, 0xFF19) {
        return Bc::EN;
    }
    if c == 0x2212 || c == 0x207A || c == 0x207B || c == 0x208A || c == 0x208B {
        return Bc::ES;
    }
    if r(0x2000, 0x200A) || c == 0x2028 || c == 0x205F || c == 0x3000 || c == 0x1680 {
        return Bc::WS;
    }
    if c == 0x2029 || c == 0x85 {
        return Bc::B;
    }
    if ucat::is_mn_me(c) {
        return Bc::NSM;
    }
    if ucat::is_letter(c) {
        return Bc::L;
    }
    if ucat::is_psz(c) {
        return Bc::ON;
    }
    Bc::L
}

/// The paragraph direction by its first strong character (P2-P3): `Some(true)` right to left, `Some(false)` left to right, None when
/// the text has none.
pub fn first_strong(s: &str) -> Option<bool> {
    for ch in s.chars() {
        match bidi_class(u32::from(ch)) {
            Bc::L => return Some(false),
            Bc::R | Bc::AL => return Some(true),
            _ => {}
        }
    }
    None
}

fn strong_of(t: Bc) -> Option<Bc> {
    match t {
        Bc::L => Some(Bc::L),
        Bc::R | Bc::EN | Bc::AN => Some(Bc::R),
        _ => None,
    }
}

/// Resolved embedding levels of the code points `cps` (one paragraph, no explicit controls): (levels, base, original classes).
pub fn levels_of_cps(cps: &[u32], dir: Option<&str>) -> (Vec<u32>, u32, Vec<Bc>) {
    let orig: Vec<Bc> = cps.iter().map(|c| bidi_class(*c)).collect();
    let n = cps.len();
    let mut base: i32 = match dir {
        Some("rtl") => 1,
        Some("ltr") => 0,
        _ => -1,
    };
    if base < 0 {
        base = 0;
        for t in &orig {
            if *t == Bc::L {
                break;
            }
            if *t == Bc::R || *t == Bc::AL {
                base = 1;
                break;
            }
        }
    }
    let base = base as u32;
    let e = if base == 1 { Bc::R } else { Bc::L };
    let idx: Vec<usize> = (0..n).filter(|i| at(&orig, *i) != Bc::BN).collect();
    let m = idx.len();
    let mut t: Vec<Bc> = idx.iter().map(|i| at(&orig, *i)).collect();
    // W1
    let mut prev = e;
    for k in 0..m {
        if at(&t, k) == Bc::NSM {
            let w_ = prev;
            put(&mut t, k, w_);
        }
        prev = at(&t, k);
    }
    // W2, W3
    let mut last = e;
    for k in 0..m {
        let x = at(&t, k);
        if matches!(x, Bc::L | Bc::R | Bc::AL) {
            last = x;
        } else if x == Bc::EN && last == Bc::AL {
            let w_ = Bc::AN;
            put(&mut t, k, w_);
        }
    }
    for x in t.iter_mut() {
        if *x == Bc::AL {
            *x = Bc::R;
        }
    }
    // W4
    for k in 1..m.saturating_sub(1) {
        if at(&t, k) == Bc::ES && at(&t, k - 1) == Bc::EN && at(&t, k + 1) == Bc::EN {
            let w_ = Bc::EN;
            put(&mut t, k, w_);
        } else if at(&t, k) == Bc::CS && at(&t, k - 1) == at(&t, k + 1) && (at(&t, k - 1) == Bc::EN || at(&t, k - 1) == Bc::AN) {
            let w_ = at(&t, k - 1);
            put(&mut t, k, w_);
        }
    }
    // W5
    let mut k = 0;
    while k < m {
        if at(&t, k) != Bc::ET {
            k += 1;
            continue;
        }
        let mut z = k;
        while z + 1 < m && at(&t, z + 1) == Bc::ET {
            z += 1;
        }
        if (k > 0 && at(&t, k - 1) == Bc::EN) || (z + 1 < m && at(&t, z + 1) == Bc::EN) {
            for q in k..=z {
                let w_ = Bc::EN;
                put(&mut t, q, w_);
            }
        }
        k = z + 1;
    }
    // W6, W7
    for x in t.iter_mut() {
        if matches!(*x, Bc::ES | Bc::ET | Bc::CS) {
            *x = Bc::ON;
        }
    }
    let mut last = e;
    for k in 0..m {
        let x = at(&t, k);
        if x == Bc::L || x == Bc::R {
            last = x;
        } else if x == Bc::EN && last == Bc::L {
            let w_ = Bc::L;
            put(&mut t, k, w_);
        }
    }
    // N0
    let open = |c: char| match c {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        _ => None,
    };
    let close_of = |c: char| match c {
        ')' => Some('('),
        ']' => Some('['),
        '}' => Some('{'),
        _ => None,
    };
    let mut stack: Vec<(usize, char)> = Vec::new();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for k in 0..m {
        if at(&t, k) != Bc::ON {
            continue;
        }
        let ch = char::from_u32(at(cps, at(&idx, k))).unwrap_or('\u{fffd}');
        if open(ch).is_some() {
            if stack.len() < 63 {
                stack.push((k, ch));
            } else {
                break;
            }
        } else if let Some(o) = close_of(ch) {
            for q in (0..stack.len()).rev() {
                if at(&stack, q).1 == o {
                    pairs.push((at(&stack, q).0, k));
                    stack.truncate(q);
                    break;
                }
            }
        }
    }
    pairs.sort_by_key(|p| p.0);
    for (a, b) in pairs {
        let (mut same, mut other) = (false, false);
        for k in a + 1..b {
            let s = strong_of(at(&t, k));
            if s == Some(e) {
                same = true;
                break;
            }
            if s.is_some() {
                other = true;
            }
        }
        let mut set = None;
        if same {
            set = Some(e);
        } else if other {
            let mut ctx = e;
            for k in (0..a).rev() {
                if let Some(s) = strong_of(at(&t, k)) {
                    ctx = s;
                    break;
                }
            }
            set = Some(if ctx != e { ctx } else { e });
        }
        if let Some(s) = set {
            let w_ = s;
            put(&mut t, a, w_);
            let w_ = s;
            put(&mut t, b, w_);
        }
    }
    // N1 / N2
    let ni = |x: Bc| matches!(x, Bc::B | Bc::S | Bc::WS | Bc::ON);
    let mut k = 0;
    while k < m {
        if !ni(at(&t, k)) {
            k += 1;
            continue;
        }
        let mut z = k;
        while z + 1 < m && ni(at(&t, z + 1)) {
            z += 1;
        }
        let before = if k > 0 { strong_of(at(&t, k - 1)).unwrap_or(e) } else { e };
        let after = if z + 1 < m { strong_of(at(&t, z + 1)).unwrap_or(e) } else { e };
        let set = if before == after { before } else { e };
        for q in k..=z {
            let w_ = set;
            put(&mut t, q, w_);
        }
        k = z + 1;
    }
    // I1 / I2
    let mut levels = vec![base; n];
    for k in 0..m {
        let x = at(&t, k);
        let lv = if base == 1 {
            if x == Bc::R { 1 } else { 2 }
        } else if x == Bc::R {
            1
        } else if x == Bc::L {
            0
        } else {
            2
        };
        put(&mut levels, at(&idx, k), lv);
    }
    for i in 0..n {
        if at(&orig, i) == Bc::BN {
            let w_ = if i > 0 { at(&levels, i - 1) } else { base };
            put(&mut levels, i, w_);
        }
    }
    // L1
    let mut tail = true;
    for i in (0..n).rev() {
        let x = at(&orig, i);
        if x == Bc::B || x == Bc::S {
            let w_ = base;
            put(&mut levels, i, w_);
            tail = true;
        } else if tail && (x == Bc::WS || x == Bc::BN) {
            let w_ = base;
            put(&mut levels, i, w_);
        } else {
            tail = false;
        }
    }
    (levels, base, orig)
}

/// Embedding levels of a line, one per UTF-16 unit of `s`: (levels, base level, the line reads right to left).
pub fn bidi_levels(s: &str, dir: Option<&str>) -> (Vec<u32>, u32, bool) {
    let cps: Vec<u32> = s.chars().map(u32::from).collect();
    let (lv, base, _) = levels_of_cps(&cps, dir);
    let mut out = Vec::new();
    for (i, c) in cps.iter().enumerate() {
        out.push(at(&lv, i));
        if *c > 0xFFFF {
            out.push(at(&lv, i));
        }
    }
    (out, base, base == 1)
}

/// Reorder items that carry a level (L2): from the highest level down to the lowest odd one, each stretch at or above it is reversed.
pub fn reorder_by_level<T: Clone>(items: &[T], level: impl Fn(&T) -> u32) -> Vec<T> {
    let mut out = items.to_vec();
    let (mut hi, mut lo) = (0u32, 99u32);
    for it in &out {
        let l = level(it);
        if l > hi {
            hi = l;
        }
        if l % 2 == 1 && l < lo {
            lo = l;
        }
    }
    let mut lv = hi;
    while lv >= lo && lv >= 1 {
        let mut i = 0;
        while i < out.len() {
            if out.get(i).is_none_or(|x| level(x) < lv) {
                i += 1;
                continue;
            }
            let mut j = i;
            while out.get(j + 1).is_some_and(|x| level(x) >= lv) {
                j += 1;
            }
            if let Some(part) = out.get_mut(i..=j) {
                part.reverse();
            }
            i = j + 1;
        }
        lv -= 1;
    }
    out
}

/// Options of [`visual_line`].
#[derive(Default)]
pub struct VisualOpts<'a> {
    /// "rtl" | "ltr" | None
    pub dir: Option<&'a str>,
    /// `shape: false` leaves the letters unjoined
    pub no_shape: bool,
    pub has: Option<&'a dyn Fn(u32) -> bool>,
    pub before: &'a str,
    pub after: &'a str,
}
/// The result of [`visual_line`]: the text, whether the line reads right to left, and stretches of one level (text, level).
#[derive(Clone, Debug, PartialEq)]
pub struct Visual {
    pub text: String,
    pub rtl: bool,
    pub pieces: Vec<(String, u32)>,
}
/// A line of text in the order to draw it left to right (joined, ordered; a mark stays after its letter, brackets in right-to-left
/// stretches are mirrored, direction controls are dropped).
pub fn visual_line(s: &str, o: &VisualOpts) -> Visual {
    if o.dir.is_none() && !has_rtl(s) {
        return Visual { text: s.to_string(), rtl: false, pieces: if s.is_empty() { Vec::new() } else { vec![(s.to_string(), 0)] } };
    }
    let shaped = if o.no_shape { s.to_string() } else { shape_arabic(s, o.has, o.before, o.after) };
    let cps: Vec<u32> = shaped.chars().map(u32::from).collect();
    let (levels, base, types) = levels_of_cps(&cps, o.dir);
    let mut units: Vec<(String, u32)> = Vec::new();
    for i in 0..cps.len() {
        let t = at(&types, i);
        if t == Bc::BN {
            continue;
        }
        let ch = char::from_u32(at(&cps, i)).unwrap_or('\u{fffd}');
        if t == Bc::NSM
            && let Some(last) = units.last_mut()
        {
            last.0.push(ch);
            continue;
        }
        units.push((ch.to_string(), at(&levels, i)));
    }
    for u in units.iter_mut() {
        if u.1 % 2 == 1
            && let Some(first) = u.0.chars().next()
            && let Some(m) = mirror(first)
        {
            u.0 = format!("{m}{}", u.0.get(first.len_utf8()..).unwrap_or(""));
        }
    }
    let vis = reorder_by_level(&units, |u| u.1);
    let mut pieces: Vec<(String, u32)> = Vec::new();
    for u in &vis {
        match pieces.last_mut() {
            Some(l) if l.1 == u.1 => l.0.push_str(&u.0),
            _ => pieces.push((u.0.clone(), u.1)),
        }
    }
    Visual { text: vis.iter().map(|u| u.0.as_str()).collect(), rtl: base == 1, pieces }
}
